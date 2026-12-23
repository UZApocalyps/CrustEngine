//! Liste des adresses gardées, sauvegarde JSON, adresses `module+offset` et pointeurs.

use crate::freeze::FreezeTarget;
use crate::platform::ProcessMemory;
use crate::pointer::{BoundPointer, PointerPath};
use crate::process::ModuleInfo;
use crate::scan::ScanEntry;
use crate::value::{parse_address, ScanType, ValueType};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};

/// Une adresse gardée.
#[derive(Debug, Clone, PartialEq)]
pub struct TableEntry {
    pub description: String,
    /// Adresse absolue courante. Pour un pointeur : dernière adresse résolue connue (indicative,
    /// 0 si jamais résolue) ; la vraie adresse est recalculée à chaque accès (`location`).
    pub address: usize,
    /// Type (jamais `AllInts`).
    pub ty: ScanType,
    /// Taille en octets de la valeur (utile pour les chaînes et suites d'octets).
    pub size: usize,
    pub frozen: bool,
    /// Valeur de gel telle que saisie.
    pub frozen_value: Option<String>,
    /// Si présent, l'entrée est un pointeur : l'adresse suit la chaîne à chaque lecture,
    /// écriture et gel.
    pub pointer: Option<BoundPointer>,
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
            pointer: None,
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
            pointer: None,
        }
    }

    /// Entrée pointeur (la valeur est au bout de la chaîne).
    pub fn pointer(description: &str, pointer: BoundPointer, ty: ScanType, size: usize) -> Self {
        Self {
            description: description.to_string(),
            address: 0,
            ty,
            size,
            frozen: false,
            frozen_value: None,
            pointer: Some(pointer),
        }
    }

    /// Adresse actuelle de la valeur (résout la chaîne pour un pointeur).
    pub fn location(&self, mem: &dyn ProcessMemory) -> Result<usize> {
        match &self.pointer {
            Some(p) => p.address(mem),
            None => Ok(self.address),
        }
    }

    /// Ce que le gel doit réécrire : une adresse fixe ou un pointeur résolu à chaque tour.
    pub fn freeze_target(&self) -> FreezeTarget {
        match &self.pointer {
            Some(p) => FreezeTarget::Pointer(p.clone()),
            None => FreezeTarget::Address(self.address),
        }
    }

    /// Lit la valeur actuelle (`size` octets).
    pub fn read(&self, mem: &dyn ProcessMemory) -> Result<Vec<u8>> {
        crate::process::read_bytes(mem, self.location(mem)?, self.size)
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
        mem.write(self.location(mem)?, &bytes)?;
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
    /// Chemin de pointeurs (`"jeu.exe"+0x10 -> +0x8`) ; absent pour une adresse simple.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pointer: Option<PointerPath>,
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
                    pointer: e.pointer.as_ref().map(|p| p.path.clone()),
                })
                .collect(),
        };
        serde_json::to_string_pretty(&file).map_err(|e| Error::InvalidFile(e.to_string()))
    }

    /// Charge depuis du JSON ; les entrées dont le module est introuvable sont
    /// ignorées et signalées dans `warnings`. Pointeurs lus en 64 bits (voir `from_json_with`).
    pub fn from_json(json: &str, modules: &[ModuleInfo]) -> Result<LoadReport> {
        Self::from_json_with(json, modules, 8)
    }

    /// Comme `from_json`, avec la taille des pointeurs du processus (4 en 32 bits).
    pub fn from_json_with(
        json: &str,
        modules: &[ModuleInfo],
        pointer_size: usize,
    ) -> Result<LoadReport> {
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
            let located = match &e.pointer {
                Some(path) => path.bind(modules, pointer_size).map(|p| (0, Some(p))),
                None => parse_module_address(&e.address, modules).map(|a| (a, None)),
            };
            match located {
                Ok((address, pointer)) => table.add(TableEntry {
                    description: e.description,
                    address,
                    ty,
                    size,
                    frozen: e.frozen,
                    frozen_value: e.frozen_value,
                    pointer,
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

    pub fn load_with(
        path: &std::path::Path,
        modules: &[ModuleInfo],
        pointer_size: usize,
    ) -> Result<LoadReport> {
        Self::from_json_with(&std::fs::read_to_string(path)?, modules, pointer_size)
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
            pointer: None,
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
    fn pointer_entries_follow_the_chain_and_survive_json() {
        use crate::mock::MockMemory;
        use crate::platform::RegionKind;
        let world = |module: usize, heap: usize| {
            let mem = MockMemory::from_regions(vec![
                (module, vec![0; 0x1000], 0x04, RegionKind::Image),
                (heap, vec![0; 0x1000], 0x04, RegionKind::Private),
            ]);
            mem.poke(module + 0x20, &((heap + 0x100) as u64).to_le_bytes())
                .unwrap();
            mem.poke(heap + 0x108, &((heap + 0x800) as u64).to_le_bytes())
                .unwrap();
            mem.poke(heap + 0x800, &77i32.to_le_bytes()).unwrap();
            mem
        };
        let mods = modules();
        let mem = world(0x40_0000, 0x10_0000);
        let path = PointerPath::parse("\"game.exe\"+0x20 -> +0x8 -> +0x0").unwrap();
        let e = TableEntry::pointer(
            "Vie",
            path.bind(&mods, 8).unwrap(),
            ScanType::Num(ValueType::I32),
            4,
        );
        assert_eq!(e.location(&mem).unwrap(), 0x10_0800);
        assert_eq!(e.format(&e.read(&mem).unwrap()), "77");
        e.write_input(&mem, "99").unwrap();
        assert_eq!(mem.peek(0x10_0800, 4).unwrap(), 99i32.to_le_bytes());
        assert!(matches!(e.freeze_target(), FreezeTarget::Pointer(_)));
        // L'objet change de place : la même entrée suit.
        mem.poke(0x10_0108, &0x10_0900u64.to_le_bytes()).unwrap();
        assert_eq!(e.location(&mem).unwrap(), 0x10_0900);
        // JSON : le chemin est enregistré, puis relu après « redémarrage » (module déplacé).
        let mut t = AddressTable::new();
        t.add(e);
        t.add(TableEntry::numeric("Simple", 0x40_0010, ValueType::I32));
        let json = t.to_json(&mods).unwrap();
        assert!(json.contains("\"pointer\""), "{json}");
        let mut moved = modules();
        moved[0].base = 0x50_0000;
        let mem2 = world(0x50_0000, 0x20_0000);
        let r = AddressTable::from_json(&json, &moved).unwrap();
        assert!(r.warnings.is_empty());
        let p = &r.table.entries[0];
        assert_eq!(p.pointer.as_ref().map(|b| b.base), Some(0x50_0020));
        assert_eq!(p.format(&p.read(&mem2).unwrap()), "77");
        assert!(r.table.entries[1].pointer.is_none());
        // Module du pointeur absent : avertissement ; 32 bits : taille transmise.
        assert_eq!(
            AddressTable::from_json(&json, &[]).unwrap().warnings.len(),
            2
        );
        let r32 = AddressTable::from_json_with(&json, &moved, 4).unwrap();
        assert_eq!(
            r32.table.entries[0]
                .pointer
                .as_ref()
                .map(|b| b.pointer_size),
            Some(4)
        );
        // Ancienne table (sans champ « pointer ») : toujours lisible.
        let old = r#"{"version":1,"entries":[{"description":"x","address":"game.exe+0x10","type":"i32"}]}"#;
        assert!(
            AddressTable::from_json(old, &mods).unwrap().table.entries[0]
                .pointer
                .is_none()
        );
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
