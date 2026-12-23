//! Données de démonstration : une fausse liste de processus, de modules et une fausse mémoire
//! (`DemoMemory`, qui implémente le trait `ProcessMemory` de `crust-core`). Elles alimentent
//! les scènes (`--scene`) et le mode `--demo`, pour que les captures ne dépendent d'aucun vrai
//! processus.

use crate::target::Attached;
use crust_core::platform::{MemoryRegion, ProcessMemory, Protection, RegionKind, RegionState};
use crust_core::process::{Arch, ModuleInfo, ProcessInfo};
use crust_core::value::Value;
use crust_core::{Error, Result};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

/// PID du faux `test-target.exe`.
pub const TARGET_PID: u32 = 4242;
/// Adresse de la « vie » (`i32`, 100) dans la fausse mémoire.
pub const HEALTH_ADDR: usize = 0x0000_01F4_A3C0_2A40;
/// Adresse de la « vitesse » (`f32`, 1.5).
pub const SPEED_ADDR: usize = 0x0000_01F4_A3C0_2A60;
/// Adresse de l'« or » (`i64`, 5000).
pub const GOLD_ADDR: usize = 0x0000_01F4_A3C0_2A80;
/// Adresse du « nom » (`"Hero"`, UTF-8).
pub const NAME_ADDR: usize = 0x0000_01F4_A3C0_2AA0;
/// Copie de la vie sur la pile (un deuxième candidat, comme dans un vrai programme).
pub const HEALTH_COPY_ADDR: usize = 0x0000_00A1_B5EF_C2A8;

// Chaîne de pointeurs, comme dans le vrai test-target :
// `test-target.exe+0x22A40` (pointeur global) → Game → Player → vie.
/// Base du faux `test-target.exe`.
pub const EXE_BASE: usize = 0x7FF6_1A2B_0000;
/// Décalage du pointeur global `GAME` dans `test-target.exe` (section `.data`).
pub const GAME_STATIC_OFFSET: usize = 0x22A40;
/// L'objet `Game` sur le tas (`player` à +0).
pub const GAME_ADDR: usize = 0x0000_01F4_A3C0_1E00;
/// L'objet `Player` sur le tas (`vie` à +0x18, `vitesse` à +0x20, `or` à +0x28).
pub const PLAYER_ADDR: usize = 0x0000_01F4_A3C0_2400;
/// Une variable de `ucrtbase.dll` qui pointe aussi vers le joueur (fausse piste réaliste).
pub const UCRT_STATIC: usize = 0x7FFC_87F1_0000 + 0xCD5F8;
/// Après le « redémarrage » simulé : nouveau joueur et nouvelle vie.
pub const PLAYER2_ADDR: usize = 0x0000_01F4_A3C0_6000;
pub const HEALTH2_ADDR: usize = 0x0000_01F4_A3C0_7A40;

const PAGE_RO: u32 = 0x02;
const PAGE_RW: u32 = 0x04;
const PAGE_WC: u32 = 0x08;
const PAGE_RX: u32 = 0x20;
const PAGE_RWX: u32 = 0x40;
const PAGE_NOACCESS: u32 = 0x01;
const PAGE_GUARD_RW: u32 = 0x104;

/// Fausse liste de processus (nom, PID, architecture).
pub fn processes() -> Vec<ProcessInfo> {
    let list: &[(&str, u32, Arch)] = &[
        ("System", 4, Arch::Unknown),
        ("Registry", 132, Arch::Unknown),
        ("smss.exe", 512, Arch::X64),
        ("csrss.exe", 724, Arch::X64),
        ("wininit.exe", 812, Arch::X64),
        ("services.exe", 880, Arch::X64),
        ("lsass.exe", 904, Arch::X64),
        ("svchost.exe", 1032, Arch::X64),
        ("svchost.exe", 1096, Arch::X64),
        ("svchost.exe", 1388, Arch::X64),
        ("svchost.exe", 1764, Arch::X64),
        ("dwm.exe", 1240, Arch::X64),
        ("explorer.exe", 5120, Arch::X64),
        ("SearchHost.exe", 6312, Arch::X64),
        ("RuntimeBroker.exe", 6876, Arch::X64),
        ("ShellExperienceHost.exe", 7004, Arch::X64),
        ("firefox.exe", 8840, Arch::X64),
        ("firefox.exe", 9016, Arch::X64),
        ("Code.exe", 10212, Arch::X64),
        ("WindowsTerminal.exe", 11032, Arch::X64),
        ("OpenConsole.exe", 11040, Arch::X64),
        ("test-target.exe", TARGET_PID, Arch::X64),
        ("StarForge.exe", 12876, Arch::X64),
        ("PixelQuest.exe", 13404, Arch::X86),
        ("Steam.exe", 14220, Arch::X86),
        ("steamwebhelper.exe", 14388, Arch::X64),
        ("Discord.exe", 15112, Arch::X64),
        ("Spotify.exe", 15876, Arch::X64),
        ("audiodg.exe", 16020, Arch::X64),
        ("ctfmon.exe", 16544, Arch::X64),
        ("notepad.exe", 17208, Arch::X64),
        ("taskmgr.exe", 17932, Arch::X64),
    ];
    list.iter()
        .map(|&(name, pid, arch)| ProcessInfo {
            pid,
            name: name.to_string(),
            arch,
        })
        .collect()
}

/// Processus système protégés : l'ouverture échoue avec « accès refusé ».
fn protected(pid: u32) -> bool {
    matches!(pid, 4 | 132 | 512 | 724 | 812 | 880 | 904)
}

/// « Ouvre » un faux processus.
pub fn open(pid: u32) -> Result<DemoProcess> {
    let info = processes()
        .into_iter()
        .find(|p| p.pid == pid)
        .ok_or_else(|| Error::ProcessNotFound(pid.to_string()))?;
    if protected(pid) {
        return Err(Error::AccessDenied { pid });
    }
    Ok(DemoProcess {
        info,
        memory: DemoMemory::new(),
    })
}

/// Faux processus ouvert.
pub struct DemoProcess {
    info: ProcessInfo,
    memory: DemoMemory,
}

impl DemoProcess {
    /// Le faux `test-target.exe`, déjà ouvert (pour les scènes).
    pub fn test_target() -> DemoProcess {
        DemoProcess {
            info: ProcessInfo {
                pid: TARGET_PID,
                name: "test-target.exe".into(),
                arch: Arch::X64,
            },
            memory: DemoMemory::new(),
        }
    }
}

impl Attached for DemoProcess {
    fn pid(&self) -> u32 {
        self.info.pid
    }
    fn name(&self) -> &str {
        &self.info.name
    }
    fn arch(&self) -> Arch {
        self.info.arch
    }
    fn modules(&self) -> Result<Vec<ModuleInfo>> {
        Ok(modules(&self.info.name))
    }
    fn memory(&self) -> &dyn ProcessMemory {
        &self.memory
    }
}

/// (nom, base, taille, dossier) des faux modules.
const MODULES: &[(&str, usize, usize, &str)] = &[
    (
        "ntdll.dll",
        0x7FFC_8A2D_0000,
        0x1F8000,
        r"C:\Windows\SYSTEM32",
    ),
    (
        "KERNEL32.DLL",
        0x7FFC_8907_0000,
        0xC4000,
        r"C:\Windows\System32",
    ),
    (
        "KERNELBASE.dll",
        0x7FFC_87A4_0000,
        0x3A7000,
        r"C:\Windows\System32",
    ),
    (
        "ucrtbase.dll",
        0x7FFC_87F1_0000,
        0x111000,
        r"C:\Windows\System32",
    ),
    (
        "VCRUNTIME140.dll",
        0x7FFC_6F1B_0000,
        0x1E000,
        r"C:\Windows\SYSTEM32",
    ),
    (
        "msvcp_win.dll",
        0x7FFC_8803_0000,
        0x9D000,
        r"C:\Windows\System32",
    ),
    (
        "advapi32.dll",
        0x7FFC_88C9_0000,
        0xB2000,
        r"C:\Windows\System32",
    ),
    (
        "msvcrt.dll",
        0x7FFC_8965_0000,
        0xA7000,
        r"C:\Windows\System32",
    ),
    (
        "sechost.dll",
        0x7FFC_8A07_0000,
        0xA0000,
        r"C:\Windows\System32",
    ),
    (
        "RPCRT4.dll",
        0x7FFC_8915_0000,
        0x116000,
        r"C:\Windows\System32",
    ),
    (
        "bcryptprimitives.dll",
        0x7FFC_8742_0000,
        0x82000,
        r"C:\Windows\System32",
    ),
    (
        "user32.dll",
        0x7FFC_88EF_0000,
        0x1AD000,
        r"C:\Windows\System32",
    ),
    (
        "win32u.dll",
        0x7FFC_8776_0000,
        0x26000,
        r"C:\Windows\System32",
    ),
    (
        "GDI32.dll",
        0x7FFC_8935_0000,
        0x29000,
        r"C:\Windows\System32",
    ),
    (
        "gdi32full.dll",
        0x7FFC_8779_0000,
        0x11B000,
        r"C:\Windows\System32",
    ),
    (
        "IMM32.DLL",
        0x7FFC_8925_0000,
        0x31000,
        r"C:\Windows\System32",
    ),
    (
        "combase.dll",
        0x7FFC_8846_0000,
        0x386000,
        r"C:\Windows\System32",
    ),
    (
        "kernel.appcore.dll",
        0x7FFC_8529_0000,
        0x13000,
        r"C:\Windows\SYSTEM32",
    ),
];

/// Faux modules : l'exécutable lui-même puis des DLL système.
pub fn modules(exe: &str) -> Vec<ModuleInfo> {
    let mut out = vec![ModuleInfo {
        name: exe.to_string(),
        base: 0x7FF6_1A2B_0000,
        size: 0x2C000,
        path: PathBuf::from(format!(r"A:\CrustEngine\target\debug\{exe}")),
    }];
    out.extend(MODULES.iter().map(|&(name, base, size, dir)| ModuleInfo {
        name: name.to_string(),
        base,
        size,
        path: PathBuf::from(format!(r"{dir}\{name}")),
    }));
    out
}

fn region(
    base: usize,
    size: usize,
    raw: u32,
    state: RegionState,
    kind: RegionKind,
) -> MemoryRegion {
    MemoryRegion {
        base,
        size,
        protection: Protection::from_raw(raw),
        state,
        kind,
    }
}

/// Faux espace d'adresses : sections d'images, tas, piles, fichiers mappés, réservations.
pub fn regions() -> Vec<MemoryRegion> {
    use RegionKind::*;
    use RegionState::*;
    let mut v = vec![
        region(0x7FFE_0000, 0x1000, PAGE_RO, Commit, Private),
        region(0x7FFE_F000, 0x1000, PAGE_RO, Commit, Private),
        // Pile du thread principal : garde puis zone utilisée.
        region(0x0000_00A1_B5E0_0000, 0xF8000, PAGE_RW, Reserve, Private),
        region(
            0x0000_00A1_B5EF_8000,
            0x3000,
            PAGE_GUARD_RW,
            Commit,
            Private,
        ),
        region(0x0000_00A1_B5EF_B000, 0x5000, PAGE_RW, Commit, Private),
        // Tas du processus (dont les valeurs de test-target).
        region(0x0000_01F4_A3B0_0000, 0x100000, PAGE_RW, Commit, Private),
        region(0x0000_01F4_A3C0_0000, 0x40000, PAGE_RW, Commit, Private),
        region(0x0000_01F4_A3C4_0000, 0xC0000, PAGE_RW, Reserve, Private),
        region(0x0000_01F4_A3E0_0000, 0x21000, PAGE_RO, Commit, Mapped),
        region(0x0000_01F4_A3F0_0000, 0x4000, PAGE_RO, Commit, Mapped),
        region(0x0000_01F4_A400_0000, 0x1A3000, PAGE_RO, Commit, Mapped),
        region(0x0000_01F4_A420_0000, 0x10000, PAGE_RW, Commit, Mapped),
        region(
            0x0000_01F4_A430_0000,
            0x2000,
            PAGE_NOACCESS,
            Commit,
            Private,
        ),
        region(0x0000_01F4_A440_0000, 0x80000, PAGE_RW, Commit, Private),
        region(0x0000_01F4_A450_0000, 0x10000, PAGE_RWX, Commit, Private),
        region(0x0000_01F4_A460_0000, 0x200000, PAGE_RW, Commit, Private),
        region(0x0000_01F4_A480_0000, 0x7000, PAGE_RW, Commit, Private),
        region(0x0000_7DF4_0000_0000, 0x1000, PAGE_RO, Commit, Mapped),
        region(0x0000_7DF4_0000_1000, 0x2000, PAGE_RW, Commit, Mapped),
    ];
    // Chaque module : en-tête, .text, .rdata, .data.
    for m in modules("test-target.exe") {
        let base = m.base;
        let text = (m.size / 2) & !0xFFF;
        let rdata = (m.size / 4) & !0xFFF;
        let data = m.size.saturating_sub(0x1000 + text + rdata);
        v.push(region(base, 0x1000, PAGE_RO, Commit, Image));
        v.push(region(base + 0x1000, text, PAGE_RX, Commit, Image));
        v.push(region(base + 0x1000 + text, rdata, PAGE_RO, Commit, Image));
        if data > 0 {
            let raw = if m.name.ends_with(".exe") {
                PAGE_RW
            } else {
                PAGE_WC
            };
            v.push(region(
                base + 0x1000 + text + rdata,
                data,
                raw,
                Commit,
                Image,
            ));
        }
    }
    v.sort_by_key(|r| r.base);
    v
}

/// Fausse mémoire : la liste de régions ci-dessus, des octets « bruit » déterministes et les
/// valeurs de `test-target` (vie, vitesse, or) écrites par-dessus.
pub struct DemoMemory {
    regions: Vec<MemoryRegion>,
    written: Mutex<HashMap<usize, u8>>,
}

impl Default for DemoMemory {
    fn default() -> Self {
        Self::new()
    }
}

impl DemoMemory {
    pub fn new() -> Self {
        let m = DemoMemory {
            regions: regions(),
            written: Mutex::new(HashMap::new()),
        };
        let mut w = m.written.lock().unwrap_or_else(|e| e.into_inner());
        for (addr, value) in [
            (HEALTH_ADDR, Value::I32(100)),
            (SPEED_ADDR, Value::F32(1.5)),
            (GOLD_ADDR, Value::I64(5000)),
            (HEALTH_COPY_ADDR, Value::I32(100)),
        ] {
            for (i, b) in value.to_bytes().into_iter().enumerate() {
                w.insert(addr + i, b);
            }
        }
        for (i, b) in b"Hero".iter().enumerate() {
            w.insert(NAME_ADDR + i, *b);
        }
        for (addr, ptr) in [
            (EXE_BASE + GAME_STATIC_OFFSET, GAME_ADDR),
            (GAME_ADDR, PLAYER_ADDR),
            (PLAYER_ADDR, NAME_ADDR),
            (PLAYER_ADDR + 0x8, 4),
            (PLAYER_ADDR + 0x10, 4),
            (PLAYER_ADDR + 0x18, HEALTH_ADDR),
            (PLAYER_ADDR + 0x20, SPEED_ADDR),
            (PLAYER_ADDR + 0x28, GOLD_ADDR),
            (UCRT_STATIC, PLAYER_ADDR),
        ] {
            for (i, b) in (ptr as u64).to_le_bytes().into_iter().enumerate() {
                w.insert(addr + i, b);
            }
        }
        drop(w);
        m
    }

    fn find(&self, address: usize) -> Option<&MemoryRegion> {
        self.regions.iter().find(|r| {
            r.state == RegionState::Commit && address >= r.base && address < r.base + r.size
        })
    }

    /// Octet « bruit » stable pour une adresse jamais écrite.
    fn noise(address: usize) -> u8 {
        let mut x = address as u64 ^ 0x9E37_79B9_7F4A_7C15;
        x ^= x >> 33;
        x = x.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
        x ^= x >> 29;
        // Beaucoup de zéros, comme dans une vraie mémoire.
        if x.is_multiple_of(3) {
            (x >> 8) as u8
        } else {
            0
        }
    }
}

impl ProcessMemory for DemoMemory {
    fn regions(&self) -> Result<Vec<MemoryRegion>> {
        Ok(self.regions.clone())
    }

    fn read(&self, address: usize, buf: &mut [u8]) -> Result<usize> {
        let r = self.find(address).ok_or_else(|| Error::ReadFailed {
            address,
            reason: "adresse non mappée".into(),
        })?;
        if !r.protection.readable || r.protection.guard {
            return Err(Error::ReadFailed {
                address,
                reason: "région illisible".into(),
            });
        }
        let n = buf.len().min(r.base + r.size - address);
        let w = self.written.lock().map_err(|_| Error::Unsupported)?;
        for (i, b) in buf.iter_mut().take(n).enumerate() {
            let a = address + i;
            *b = w.get(&a).copied().unwrap_or_else(|| Self::noise(a));
        }
        Ok(n)
    }

    fn write(&self, address: usize, data: &[u8]) -> Result<()> {
        let r = self.find(address).ok_or_else(|| Error::WriteFailed {
            address,
            reason: "adresse non mappée".into(),
        })?;
        if !r.protection.writable {
            return Err(Error::WriteFailed {
                address,
                reason: "région en lecture seule".into(),
            });
        }
        if data.len() > r.base + r.size - address {
            return Err(Error::PartialWrite {
                address,
                written: 0,
                expected: data.len(),
            });
        }
        let mut w = self.written.lock().map_err(|_| Error::Unsupported)?;
        for (i, b) in data.iter().enumerate() {
            w.insert(address + i, *b);
        }
        Ok(())
    }
}

/// « Redémarre » le faux jeu : le joueur et sa vie changent de place sur le tas (le pointeur
/// global, lui, reste au même décalage du module). L'ancienne vie est effacée.
pub fn simulate_restart(mem: &dyn ProcessMemory) -> Result<()> {
    let ptr = |a: usize| (a as u64).to_le_bytes();
    mem.write(PLAYER2_ADDR + 0x18, &ptr(HEALTH2_ADDR))?;
    mem.write(HEALTH2_ADDR, &100i32.to_le_bytes())?;
    mem.write(GAME_ADDR, &ptr(PLAYER2_ADDR))?;
    mem.write(PLAYER_ADDR + 0x18, &ptr(0))?;
    mem.write(HEALTH_ADDR, &0i32.to_le_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crust_core::process::{read_value, write_value};
    use crust_core::region::{filter_regions, RegionFilter};
    use crust_core::value::ValueType;

    #[test]
    fn demo_values_read_back() {
        let m = DemoMemory::new();
        assert_eq!(
            read_value(&m, HEALTH_ADDR, ValueType::I32).unwrap(),
            Value::I32(100)
        );
        assert_eq!(
            read_value(&m, SPEED_ADDR, ValueType::F32).unwrap(),
            Value::F32(1.5)
        );
        assert_eq!(
            read_value(&m, GOLD_ADDR, ValueType::I64).unwrap(),
            Value::I64(5000)
        );
        write_value(&m, HEALTH_ADDR, &Value::I32(999)).unwrap();
        assert_eq!(
            read_value(&m, HEALTH_ADDR, ValueType::I32).unwrap(),
            Value::I32(999)
        );
    }

    #[test]
    fn demo_memory_errors() {
        let m = DemoMemory::new();
        assert!(read_value(&m, 0x10, ValueType::I32).is_err());
        // Section .text d'un module : lecture seule.
        let text = modules("test-target.exe")[0].base + 0x1000;
        assert!(write_value(&m, text, &Value::U8(0x90)).is_err());
    }

    #[test]
    fn demo_open_and_filters() {
        assert!(matches!(open(904), Err(Error::AccessDenied { pid: 904 })));
        let p = open(TARGET_PID).unwrap();
        assert_eq!(p.name(), "test-target.exe");
        assert!(!p.modules().unwrap().is_empty());
        let all = p.regions().unwrap();
        let shown = filter_regions(&all, &RegionFilter::default());
        assert!(!shown.is_empty() && shown.len() < all.len());
    }
}
