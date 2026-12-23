//! Visionneuse mémoire : lecture d'une fenêtre d'octets qui tolère les zones illisibles,
//! interprétation des octets dans tous les types et analyse d'une adresse saisie
//! (`0x…`, `module`, `module+offset`, `adresse+offset`).

use crate::platform::{MemoryRegion, ProcessMemory, RegionState};
use crate::process::ModuleInfo;
use crate::value::{parse_address, Value, ValueType};
use crate::{Error, Result};

/// Taille d'une page : quand une lecture échoue, on saute à la page suivante.
pub const PAGE: usize = 0x1000;

/// Lit `len` octets à partir de `address`. Chaque octet illisible (zone non mappée, protégée,
/// région qui disparaît) vaut `None` au lieu de faire échouer toute la lecture : la vue
/// hexadécimale l'affiche `??`. Une seule lecture par page au plus.
pub fn read_masked(mem: &dyn ProcessMemory, address: usize, len: usize) -> Vec<Option<u8>> {
    let mut out = vec![None; len];
    let mut buf = vec![0u8; len];
    let mut pos = 0;
    while pos < len {
        let Some(addr) = address.checked_add(pos) else {
            break;
        };
        match mem.read(addr, &mut buf[pos..]) {
            Ok(n) if n > 0 => {
                for (o, b) in out[pos..pos + n].iter_mut().zip(&buf[pos..pos + n]) {
                    *o = Some(*b);
                }
                pos += n;
            }
            // Échec (ou rien lu) : le reste de la page est illisible.
            _ => {
                let next = (addr / PAGE + 1).saturating_mul(PAGE);
                pos += (next - addr).max(1);
            }
        }
    }
    out
}

/// La région validée (`MEM_COMMIT`) qui contient `address`, s'il y en a une.
pub fn region_at(regions: &[MemoryRegion], address: usize) -> Option<&MemoryRegion> {
    regions
        .iter()
        .find(|r| r.state == RegionState::Commit && address >= r.base && address - r.base < r.size)
}

/// Analyse une adresse saisie dans la barre « Aller à » :
/// `0x7FF6…` ou `7FF6…` (hexadécimal), `jeu.exe` (base du module), `jeu.exe+0x2A40`,
/// `0x1000+0x20`. Les noms de module sont insensibles à la casse.
pub fn parse_location(input: &str, modules: &[ModuleInfo]) -> Result<usize> {
    let t = input.trim();
    if t.is_empty() {
        return Err(Error::InvalidAddress("saisie vide".into()));
    }
    let base_of = |s: &str| -> Result<usize> {
        let s = s.trim();
        if let Some(m) = modules.iter().find(|m| m.name.eq_ignore_ascii_case(s)) {
            return Ok(m.base);
        }
        parse_address(s).map_err(|_| {
            if s.contains('.') {
                Error::InvalidAddress(format!("module introuvable : {s}"))
            } else {
                Error::InvalidAddress(s.to_string())
            }
        })
    };
    match t.rsplit_once('+') {
        Some((left, off)) => {
            let off = parse_address(off)?;
            base_of(left)?
                .checked_add(off)
                .ok_or_else(|| Error::InvalidAddress(t.to_string()))
        }
        None => base_of(t),
    }
}

/// Une interprétation de l'octet sélectionné (et des suivants) dans un type numérique.
#[derive(Debug, Clone, PartialEq)]
pub struct Interpretation {
    pub ty: ValueType,
    /// `None` si l'un des octets nécessaires est illisible ou hors de la fenêtre.
    pub value: Option<Value>,
}

/// Les types numériques proposés par l'inspecteur, dans l'ordre d'affichage.
pub const INSPECT_TYPES: [ValueType; 10] = [
    ValueType::I8,
    ValueType::U8,
    ValueType::I16,
    ValueType::U16,
    ValueType::I32,
    ValueType::U32,
    ValueType::I64,
    ValueType::U64,
    ValueType::F32,
    ValueType::F64,
];

/// Interprète `bytes` (à partir du premier) dans tous les types de `INSPECT_TYPES`,
/// petit-boutiste. Réutilise `Value::from_bytes`.
pub fn interpret(bytes: &[Option<u8>]) -> Vec<Interpretation> {
    INSPECT_TYPES
        .iter()
        .map(|&ty| {
            let value = bytes
                .get(..ty.size())
                .and_then(|s| s.iter().copied().collect::<Option<Vec<u8>>>())
                .and_then(|b| Value::from_bytes(ty, &b).ok());
            Interpretation { ty, value }
        })
        .collect()
}

/// Chaîne UTF-8 lue à partir du premier octet : s'arrête au premier zéro, au premier octet
/// illisible ou après `max` caractères. Les séquences invalides deviennent `�`.
pub fn utf8_preview(bytes: &[Option<u8>], max: usize) -> String {
    let raw: Vec<u8> = bytes.iter().map_while(|b| b.filter(|&b| b != 0)).collect();
    String::from_utf8_lossy(&raw).chars().take(max).collect()
}

/// Chaîne UTF-16 (petit-boutiste) lue à partir du premier octet, mêmes règles qu'UTF-8.
pub fn utf16_preview(bytes: &[Option<u8>], max: usize) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map_while(|c| match (c[0], c[1]) {
            (Some(a), Some(b)) => Some(u16::from_le_bytes([a, b])),
            _ => None,
        })
        .take_while(|&u| u != 0)
        .collect();
    String::from_utf16_lossy(&units).chars().take(max).collect()
}

/// Octets en hexadécimal séparés par des espaces (`64 00 00 00`), `??` pour les illisibles.
pub fn hex_string(bytes: &[Option<u8>]) -> String {
    bytes
        .iter()
        .map(|b| match b {
            Some(b) => format!("{b:02X}"),
            None => "??".to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Remplace un chiffre hexadécimal (`nibble`, 0..=15) d'un octet : le chiffre de poids fort
/// (`high = true`) ou de poids faible.
pub fn set_nibble(byte: u8, nibble: u8, high: bool) -> u8 {
    let n = nibble & 0x0F;
    if high {
        (byte & 0x0F) | (n << 4)
    } else {
        (byte & 0xF0) | n
    }
}

/// Écrit un octet (édition au clavier de la vue hexadécimale).
pub fn write_byte(mem: &dyn ProcessMemory, address: usize, byte: u8) -> Result<()> {
    mem.write(address, &[byte])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::MockMemory;
    use crate::platform::{Protection, RegionKind};
    use std::path::PathBuf;

    fn two_regions() -> MockMemory {
        // 0x1000..0x2000 RW, 0x2000..0x3000 R, trou, 0x5000..0x6000 RW.
        let m = MockMemory::empty();
        m.add_region(0x1000, vec![0x11; 0x1000], 0x04, RegionKind::Private);
        m.add_region(0x2000, vec![0x22; 0x1000], 0x02, RegionKind::Image);
        m.add_region(0x5000, vec![0x55; 0x1000], 0x04, RegionKind::Private);
        m
    }

    #[test]
    fn read_straddling_two_regions() {
        let m = two_regions();
        let v = read_masked(&m, 0x1FFC, 8);
        assert_eq!(
            v,
            [0x11, 0x11, 0x11, 0x11, 0x22, 0x22, 0x22, 0x22].map(Some)
        );
    }

    #[test]
    fn unmapped_bytes_are_unknown() {
        let m = two_regions();
        // Fin de la région R puis trou non mappé, puis la région RW.
        let v = read_masked(&m, 0x2FFE, 0x2004);
        assert_eq!(v[0], Some(0x22));
        assert_eq!(v[1], Some(0x22));
        assert!(v[2..0x2002].iter().all(Option::is_none));
        assert_eq!(v[0x2002], Some(0x55));
        assert_eq!(v.len(), 0x2004);
        // Entièrement hors de toute région.
        assert!(read_masked(&m, 0x9000, 32).iter().all(Option::is_none));
        // Région listée mais illisible.
        m.set_readable(0x5000, false);
        assert!(read_masked(&m, 0x5000, 16).iter().all(Option::is_none));
        // Fin de l'espace d'adresses : pas de débordement.
        assert!(read_masked(&m, usize::MAX - 3, 8)
            .iter()
            .all(Option::is_none));
    }

    #[test]
    fn interpret_known_values() {
        let m = MockMemory::new();
        m.poke_value(0x1010, &Value::I32(100)).unwrap();
        let v = read_masked(&m, 0x1010, 16);
        let it = interpret(&v);
        let get = |ty| it.iter().find(|i| i.ty == ty).unwrap().value;
        assert_eq!(get(ValueType::I32), Some(Value::I32(100)));
        assert_eq!(get(ValueType::U8), Some(Value::U8(100)));
        assert_eq!(get(ValueType::I64), Some(Value::I64(100)));
        m.poke_value(0x1020, &Value::F32(1.5)).unwrap();
        let it = interpret(&read_masked(&m, 0x1020, 8));
        assert_eq!(it[8].value, Some(Value::F32(1.5)));
        m.poke_value(0x1020, &Value::I8(-2)).unwrap();
        let it = interpret(&read_masked(&m, 0x1020, 1));
        assert_eq!(it[0].value, Some(Value::I8(-2)));
        assert_eq!(it[1].value, Some(Value::U8(254)));
        // Pas assez d'octets pour i16 et plus.
        assert!(it[2..].iter().all(|i| i.value.is_none()));
        // Un octet inconnu suffit à rendre l'interprétation impossible.
        assert_eq!(interpret(&[Some(1), None, Some(0), Some(0)])[4].value, None);
    }

    #[test]
    fn string_previews() {
        let b: Vec<Option<u8>> = b"Hero\0xyz".iter().map(|&b| Some(b)).collect();
        assert_eq!(utf8_preview(&b, 32), "Hero");
        assert_eq!(utf8_preview(&b, 2), "He");
        let w: Vec<Option<u8>> = "Hé"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .chain([0, 0, 65, 0])
            .map(Some)
            .collect();
        assert_eq!(utf16_preview(&w, 32), "Hé");
        assert_eq!(utf8_preview(&[Some(b'a'), None, Some(b'b')], 8), "a");
        assert_eq!(utf16_preview(&[Some(b'a'), None], 8), "");
    }

    #[test]
    fn hex_and_nibbles() {
        assert_eq!(hex_string(&[Some(0x64), Some(0), None]), "64 00 ??");
        assert_eq!(set_nibble(0x64, 0x9, true), 0x94);
        assert_eq!(set_nibble(0x64, 0xF, false), 0x6F);
        let m = MockMemory::new();
        write_byte(&m, 0x1000, 0xAB).unwrap();
        assert_eq!(m.peek(0x1000, 1).unwrap(), [0xAB]);
        assert!(
            write_byte(&m, 0x2000, 1).is_err(),
            "région en lecture seule"
        );
    }

    fn modules() -> Vec<ModuleInfo> {
        vec![ModuleInfo {
            name: "jeu.exe".into(),
            base: 0x7FF6_0000_0000,
            size: 0x10000,
            path: PathBuf::from("jeu.exe"),
        }]
    }

    #[test]
    fn parse_locations() {
        let m = modules();
        assert_eq!(parse_location("0x1F4A3C02A40", &m).unwrap(), 0x1F4A3C02A40);
        assert_eq!(parse_location(" 1f4a3c02a40 ", &m).unwrap(), 0x1F4A3C02A40);
        assert_eq!(parse_location("JEU.EXE", &m).unwrap(), 0x7FF6_0000_0000);
        assert_eq!(
            parse_location("jeu.exe+0x2A40", &m).unwrap(),
            0x7FF6_0000_2A40
        );
        assert_eq!(
            parse_location("jeu.exe + 2A40", &m).unwrap(),
            0x7FF6_0000_2A40
        );
        assert_eq!(parse_location("0x1000+0x20", &m).unwrap(), 0x1020);
        assert!(parse_location("", &m).is_err());
        assert!(parse_location("absent.dll+0x10", &m).is_err());
        assert!(parse_location("zz", &m).is_err());
        assert!(parse_location("0xFFFFFFFFFFFFFFFF+1", &m).is_err());
    }

    #[test]
    fn region_lookup() {
        let regions = vec![
            MemoryRegion {
                base: 0x1000,
                size: 0x1000,
                protection: Protection::from_raw(0x04),
                state: RegionState::Commit,
                kind: RegionKind::Private,
            },
            MemoryRegion {
                base: 0x2000,
                size: 0x1000,
                protection: Protection::from_raw(0x04),
                state: RegionState::Reserve,
                kind: RegionKind::Private,
            },
        ];
        assert_eq!(region_at(&regions, 0x1FFF).map(|r| r.base), Some(0x1000));
        assert!(region_at(&regions, 0x2000).is_none(), "réservée seulement");
        assert!(region_at(&regions, 0x10).is_none());
    }
}
