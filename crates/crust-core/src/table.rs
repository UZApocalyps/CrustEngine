//! Liste des adresses gardées, sauvegarde JSON, adresses `module+offset`.

use crate::platform::ProcessMemory;
use crate::process::ModuleInfo;
use crate::scan::ScanEntry;
use crate::value::{parse_address, ScanType, ValueType};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};

/// Une adresse gardée.
#[derive(Debug, Clone, PartialEq)]
pub struct TableEntry {
    pub description: String,
    /// Adresse absolue courante.
    pub address: usize,
    /// Type (jamais `AllInts`).
    pub ty: ScanType,
    /// Taille en octets de la valeur (utile pour les chaînes et suites d'octets).
    pub size: usize,
    pub frozen: bool,
    /// Valeur de gel telle que saisie.
    pub frozen_value: Option<String>,
}

impl TableEntry {
    /// Entrée numérique ; la taille est déduite du type.
    pub fn numeric(description: &str, address: usize, ty: ValueType) -> Self {
        Self {
            description: description.to_string(),
            address,
            ty: ScanType::Num(ty),
            size: ty.size(),
            frozen: false,
            frozen_value: None,
        }
    }

    /// Entrée créée à partir d'un résultat de scan.
    pub fn from_scan(description: &str, entry: &ScanEntry) -> Self {
        Self {
            description: description.to_string(),
            address: entry.address,
            ty: entry.ty,
            size: entry.value.len(),
            frozen: false,
            frozen_value: None,
        }
    }

    /// Lit la valeur actuelle (`size` octets).
    pub fn read(&self, mem: &dyn ProcessMemory) -> Result<Vec<u8>> {
        crate::process::read_bytes(mem, self.address, self.size)
    }

    /// Met en forme des octets lus selon le type de l'entrée.
    pub fn format(&self, bytes: &[u8]) -> String {
        self.ty.format(bytes)
    }

    /// Convertit une saisie en octets selon le type, sans rien écrire.
    pub fn encode(&self, input: &str) -> Result<Vec<u8>> {
        let bytes = self.ty.encode(input)?;
        if self.ty.is_text() && bytes.len() > self.size {
            return Err(Error::InvalidValue(format!(
                "trop long : {} octets pour une valeur de {} octets",
                bytes.len(),
                self.size
            )));
        }
        Ok(bytes)
    }

    /// Analyse la saisie et l'écrit ; renvoie les octets écrits.
    pub fn write_input(&self, mem: &dyn ProcessMemory, input: &str) -> Result<Vec<u8>> {
        let bytes = self.encode(input)?;
        mem.write(self.address, &bytes)?;
        Ok(bytes)
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct AddressTable {
    pub entries: Vec<TableEntry>,
}

/// Résultat d'un chargement : la liste et les entrées ignorées.
#[derive(Debug)]
pub struct LoadReport {
    pub table: AddressTable,
    /// Entrées non résolues (module absent...), avec la raison.
    pub warnings: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct FileFormat {
    version: u32,
    entries: Vec<FileEntry>,
}

#[derive(Serialize, Deserialize)]
struct FileEntry {
    description: String,
    address: String,
    #[serde(rename = "type")]
    ty: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    size: Option<usize>,
    #[serde(default)]
    frozen: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    frozen_value: Option<String>,
}

/// Module contenant l'adresse, avec le décalage.
pub fn resolve_to_module(address: usize, modules: &[ModuleInfo]) -> Option<(&str, usize)> {
    modules
        .iter()
        .find(|m| address >= m.base && address - m.base < m.size)
        .map(|m| (m.name.as_str(), address - m.base))
}

/// `jeu.exe+0x1A2B` si l'adresse est dans un module, sinon `0x7ff...`.
pub fn format_address(address: usize, modules: &[ModuleInfo]) -> String {
    match resolve_to_module(address, modules) {
        Some((name, off)) => format!("{name}+{off:#x}"),
        None => format!("{address:#x}"),
    }
}

/// Inverse de `format_address` : accepte `module+offset` (module insensible à la
/// casse, offset hexadécimal) ou une adresse hexadécimale brute.
pub fn parse_module_address(s: &str, modules: &[ModuleInfo]) -> Result<usize> {
    let t = s.trim();
    if let Some((name, off)) = t.rsplit_once('+') {
        let name = name.trim();
        let m = modules
            .iter()
            .find(|m| m.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| Error::InvalidAddress(format!("module introuvable : {name}")))?;
        let off = parse_address(off)?;
        return m
            .base
            .checked_add(off)
            .ok_or_else(|| Error::InvalidAddress(s.to_string()));
    }
    parse_address(t)
}

impl AddressTable {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, entry: TableEntry) {
        self.entries.push(entry);
    }

    pub fn remove(&mut self, index: usize) -> Option<TableEntry> {
        (index < self.entries.len()).then(|| self.entries.remove(index))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Sérialise en JSON ; les adresses dans un module deviennent `module+offset`.
    pub fn to_json(&self, modules: &[ModuleInfo]) -> Result<String> {
        let file = FileFormat {
            version: 1,
            entries: self
                .entries
                .iter()
                .map(|e| FileEntry {
                    description: e.description.clone(),
                    address: format_address(e.address, modules),
                    ty: e.ty.name().to_string(),
                    size: e.ty.is_text().then_some(e.size),
                    frozen: e.frozen,
                    frozen_value: e.frozen_value.clone(),
                })
                .collect(),
        };
        serde_json::to_string_pretty(&file).map_err(|e| Error::InvalidFile(e.to_string()))
    }

    /// Charge depuis du JSON ; les entrées dont le module est introuvable sont
    /// ignorées et signalées dans `warnings`.
    pub fn from_json(json: &str, modules: &[ModuleInfo]) -> Result<LoadReport> {
        let file: FileFormat =
            serde_json::from_str(json).map_err(|e| Error::InvalidFile(e.to_string()))?;
        if file.version != 1 {
            return Err(Error::InvalidFile(format!(
                "version {} non supportée",
                file.version
            )));
        }
        let mut table = AddressTable::new();
        let mut warnings = Vec::new();
        for e in file.entries {
            let ty = ScanType::parse(&e.ty).map_err(|err| Error::InvalidFile(err.to_string()))?;
            let size = match ty {
                ScanType::Num(t) => t.size(),
                ScanType::AllInts => {
                    return Err(Error::InvalidFile("type « ints » invalide".into()))
                }
                _ => e.size.filter(|s| *s > 0).ok_or_else(|| {
                    Error::InvalidFile(format!("taille manquante : {}", e.address))
                })?,
            };
            match parse_module_address(&e.address, modules) {
                Ok(address) => table.add(TableEntry {
                    description: e.description,
                    address,
                    ty,
                    size,
                    frozen: e.frozen,
                    frozen_value: e.frozen_value,
                }),
                Err(err) => warnings.push(format!("« {} » ignorée : {err}", e.description)),
            }
        }
        Ok(LoadReport { table, warnings })
    }

    pub fn save(&self, path: &std::path::Path, modules: &[ModuleInfo]) -> Result<()> {
        std::fs::write(path, self.to_json(modules)?)?;
        Ok(())
    }

    pub fn load(path: &std::path::Path, modules: &[ModuleInfo]) -> Result<LoadReport> {
        Self::from_json(&std::fs::read_to_string(path)?, modules)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn modules() -> Vec<ModuleInfo> {
        let m = |name: &str, base, size| ModuleInfo {
            name: name.into(),
            base,
            size,
            path: PathBuf::new(),
        };
        vec![
            m("game.exe", 0x40_0000, 0x1000),
            m("lib.dll", 0x7000_0000, 0x200),
        ]
    }

    #[test]
    fn entry_read_write_and_from_scan() {
        use crate::mock::MockMemory;
        use crate::value::Value;
        let mem = MockMemory::single_rw(0x1000, 0x100);
        mem.poke_value(0x1010, &Value::I32(100)).unwrap();
        let e = TableEntry::numeric("vie", 0x1010, ValueType::I32);
        assert_eq!(e.format(&e.read(&mem).unwrap()), "100");
        assert_eq!(e.write_input(&mem, "999").unwrap(), 999i32.to_le_bytes());
        assert_eq!(e.format(&e.read(&mem).unwrap()), "999");
        assert!(e.write_input(&mem, "abc").is_err());
        // Lecture hors région : erreur, pas de panique.
        assert!(TableEntry::numeric("x", 0x5000, ValueType::I32)
            .read(&mem)
            .is_err());
        let scan = ScanEntry {
            address: 0x1020,
            ty: ScanType::Utf8,
            value: b"Hero".to_vec(),
            previous: b"Hero".to_vec(),
        };
        let t = TableEntry::from_scan("nom", &scan);
        assert_eq!((t.address, t.size, t.ty), (0x1020, 4, ScanType::Utf8));
        assert!(t.encode("Heroes").is_err());
        assert_eq!(t.encode("Ana").unwrap(), b"Ana");
    }

    #[test]
    fn module_offset_roundtrip() {
        let mods = modules();
        assert_eq!(
            resolve_to_module(0x40_0010, &mods),
            Some(("game.exe", 0x10))
        );
        assert_eq!(resolve_to_module(0x40_1000, &mods), None);
        assert_eq!(resolve_to_module(0x3F_FFFF, &mods), None);
        assert_eq!(format_address(0x7000_01FF, &mods), "lib.dll+0x1ff");
        assert_eq!(format_address(0x1234, &mods), "0x1234");
        assert_eq!(
            parse_module_address("GAME.EXE+0x10", &mods).unwrap(),
            0x40_0010
        );
        assert_eq!(
            parse_module_address("lib.dll+1ff", &mods).unwrap(),
            0x7000_01FF
        );
        assert_eq!(parse_module_address("0x1234", &mods).unwrap(), 0x1234);
        assert!(parse_module_address("absent.dll+0x1", &mods).is_err());
        assert!(parse_module_address("game.exe+zz", &mods).is_err());
    }

    #[test]
    fn json_roundtrip_with_relocation() {
        let mods = modules();
        let mut t = AddressTable::new();
        let mut life = TableEntry::numeric("Vie", 0x40_0020, ValueType::I32);
        life.frozen = true;
        life.frozen_value = Some("100".into());
        t.add(life);
        t.add(TableEntry::numeric("Heap", 0x1234_5678, ValueType::F32));
        t.add(TableEntry {
            description: "Nom".into(),
            address: 0x7000_0010,
            ty: ScanType::Utf16,
            size: 8,
            frozen: false,
            frozen_value: None,
        });
        let json = t.to_json(&mods).unwrap();
        assert!(json.contains("game.exe+0x20"));
        assert!(json.contains("0x12345678"));
        assert_eq!(AddressTable::from_json(&json, &mods).unwrap().table, t);

        // Le module est chargé ailleurs au prochain lancement.
        let mut moved = modules();
        moved[0].base = 0x50_0000;
        let loaded = AddressTable::from_json(&json, &moved).unwrap();
        assert!(loaded.warnings.is_empty());
        assert_eq!(loaded.table.entries[0].address, 0x50_0020);
        assert_eq!(loaded.table.entries[1].address, 0x1234_5678);
        assert!(loaded.table.entries[0].frozen);
    }

    #[test]
    fn missing_module_warns_and_bad_files_fail() {
        let mods = modules();
        let mut t = AddressTable::new();
        t.add(TableEntry::numeric("Vie", 0x40_0020, ValueType::I32));
        let json = t.to_json(&mods).unwrap();
        let r = AddressTable::from_json(&json, &[]).unwrap();
        assert!(r.table.is_empty());
        assert_eq!(r.warnings.len(), 1);
        assert!(AddressTable::from_json("pas du json", &mods).is_err());
        assert!(AddressTable::from_json(r#"{"version":9,"entries":[]}"#, &mods).is_err());
        assert!(AddressTable::from_json(
            r#"{"version":1,"entries":[{"description":"x","address":"0x1","type":"utf8"}]}"#,
            &mods
        )
        .is_err());
    }

    #[test]
    fn save_and_load_file() {
        let path = std::env::temp_dir().join(format!("crust-table-{}.json", std::process::id()));
        let mut t = AddressTable::new();
        t.add(TableEntry::numeric("Or", 0x99, ValueType::I64));
        t.save(&path, &[]).unwrap();
        let r = AddressTable::load(&path, &[]).unwrap();
        assert_eq!(r.table, t);
        let _ = std::fs::remove_file(&path);
        assert!(AddressTable::load(&path, &[]).is_err());
        assert_eq!(t.len(), 1);
    }
}
