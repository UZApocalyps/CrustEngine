//! API publique de haut niveau : processus, modules, lecture/écriture typée.

use crate::platform::ProcessMemory;
use crate::value::{Value, ValueType};
use crate::{Error, Result};
use std::fmt;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arch {
    X86,
    X64,
    Unknown,
}

impl fmt::Display for Arch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Arch::X86 => "32 bits",
            Arch::X64 => "64 bits",
            Arch::Unknown => "?",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub arch: Arch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleInfo {
    pub name: String,
    pub base: usize,
    pub size: usize,
    pub path: PathBuf,
}

/// Lit une valeur typée via n'importe quelle implémentation de `ProcessMemory`.
pub fn read_value(mem: &dyn ProcessMemory, address: usize, ty: ValueType) -> Result<Value> {
    let mut buf = vec![0u8; ty.size()];
    let n = mem.read(address, &mut buf)?;
    if n != buf.len() {
        return Err(Error::PartialRead {
            address,
            read: n,
            expected: buf.len(),
        });
    }
    Value::from_bytes(ty, &buf)
}

/// Écrit une valeur typée.
pub fn write_value(mem: &dyn ProcessMemory, address: usize, value: &Value) -> Result<()> {
    mem.write(address, &value.to_bytes())
}

/// Cherche un processus par nom (insensible à la casse) dans une liste.
/// Erreur s'il n'y en a aucun ou plusieurs.
pub fn find_by_name(list: &[ProcessInfo], name: &str) -> Result<u32> {
    let matches: Vec<&ProcessInfo> = list
        .iter()
        .filter(|p| {
            // Accepte le nom avec ou sans l'extension « .exe ».
            p.name.eq_ignore_ascii_case(name)
                || p.name.len() == name.len() + 4
                    && p.name.to_ascii_lowercase().ends_with(".exe")
                    && p.name
                        .get(..name.len())
                        .is_some_and(|stem| stem.eq_ignore_ascii_case(name))
        })
        .collect();
    match matches.as_slice() {
        [] => Err(Error::ProcessNotFound(name.to_string())),
        [one] => Ok(one.pid),
        many => Err(Error::AmbiguousProcess {
            name: name.to_string(),
            pids: many
                .iter()
                .map(|p| p.pid.to_string())
                .collect::<Vec<_>>()
                .join(", "),
        }),
    }
}

#[cfg(windows)]
pub use self::native::{list_processes, open_by_name, open_by_pid, Process};

#[cfg(windows)]
mod native {
    use super::*;
    use crate::platform::windows::{self, WindowsProcess};
    use crate::platform::MemoryRegion;

    pub fn list_processes() -> Result<Vec<ProcessInfo>> {
        windows::list_processes()
    }

    /// Processus ouvert (handle fermé automatiquement à la destruction).
    pub struct Process {
        inner: WindowsProcess,
        name: String,
    }

    pub fn open_by_pid(pid: u32) -> Result<Process> {
        let inner = WindowsProcess::open(pid)?;
        let name = list_processes()
            .ok()
            .and_then(|l| l.into_iter().find(|p| p.pid == pid))
            .map(|p| p.name)
            .unwrap_or_default();
        Ok(Process { inner, name })
    }

    pub fn open_by_name(name: &str) -> Result<Process> {
        let pid = find_by_name(&list_processes()?, name)?;
        open_by_pid(pid)
    }

    impl Process {
        pub fn pid(&self) -> u32 {
            self.inner.pid()
        }
        pub fn name(&self) -> &str {
            &self.name
        }
        pub fn arch(&self) -> Arch {
            self.inner.arch()
        }
        pub fn modules(&self) -> Result<Vec<ModuleInfo>> {
            self.inner.modules()
        }
        pub fn regions(&self) -> Result<Vec<MemoryRegion>> {
            self.inner.regions()
        }
        pub fn read_value(&self, address: usize, ty: ValueType) -> Result<Value> {
            read_value(&self.inner, address, ty)
        }
        pub fn write_value(&self, address: usize, value: &Value) -> Result<()> {
            write_value(&self.inner, address, value)
        }
        /// Accès au trait `ProcessMemory` (pour les futurs scans).
        pub fn memory(&self) -> &dyn ProcessMemory {
            &self.inner
        }
    }
}

#[cfg(test)]
pub(crate) mod mock {
    use crate::platform::*;
    use crate::{Error, Result};
    use std::sync::Mutex;

    /// Fausse mémoire : plusieurs régions avec contenu en RAM.
    pub struct MockMemory {
        regions: Mutex<Vec<(MemoryRegion, Vec<u8>)>>,
    }

    impl MockMemory {
        pub fn new() -> Self {
            let mk = |base, raw, kind| {
                (
                    MemoryRegion {
                        base,
                        size: 0x1000,
                        protection: Protection::from_raw(raw),
                        state: RegionState::Commit,
                        kind,
                    },
                    vec![0u8; 0x1000],
                )
            };
            Self {
                regions: Mutex::new(vec![
                    mk(0x1000, 0x04, RegionKind::Private),
                    mk(0x2000, 0x02, RegionKind::Image),
                    mk(0x10000, 0x04, RegionKind::Mapped),
                ]),
            }
        }
    }

    impl ProcessMemory for MockMemory {
        fn regions(&self) -> Result<Vec<MemoryRegion>> {
            let g = self.regions.lock().map_err(|_| Error::Unsupported)?;
            Ok(g.iter().map(|(r, _)| r.clone()).collect())
        }

        fn read(&self, address: usize, buf: &mut [u8]) -> Result<usize> {
            let g = self.regions.lock().map_err(|_| Error::Unsupported)?;
            for (r, data) in g.iter() {
                if address >= r.base && address < r.base + r.size {
                    let off = address - r.base;
                    let n = buf.len().min(r.size - off);
                    buf[..n].copy_from_slice(&data[off..off + n]);
                    return Ok(n);
                }
            }
            Err(Error::ReadFailed {
                address,
                reason: "adresse non mappée".into(),
            })
        }

        fn write(&self, address: usize, bytes: &[u8]) -> Result<()> {
            let mut g = self.regions.lock().map_err(|_| Error::Unsupported)?;
            for (r, data) in g.iter_mut() {
                if address >= r.base && address < r.base + r.size {
                    let off = address - r.base;
                    if !r.protection.writable {
                        return Err(Error::WriteFailed {
                            address,
                            reason: "région en lecture seule".into(),
                        });
                    }
                    if bytes.len() > r.size - off {
                        return Err(Error::PartialWrite {
                            address,
                            written: r.size - off,
                            expected: bytes.len(),
                        });
                    }
                    data[off..off + bytes.len()].copy_from_slice(bytes);
                    return Ok(());
                }
            }
            Err(Error::WriteFailed {
                address,
                reason: "adresse non mappée".into(),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::mock::MockMemory;
    use super::*;
    use crate::region::{filter_regions, RegionFilter};

    #[test]
    fn write_then_read_roundtrip() {
        let m = MockMemory::new();
        write_value(&m, 0x1010, &Value::I32(999)).unwrap();
        assert_eq!(
            read_value(&m, 0x1010, ValueType::I32).unwrap(),
            Value::I32(999)
        );
        write_value(&m, 0x1020, &Value::F32(1.5)).unwrap();
        assert_eq!(
            read_value(&m, 0x1020, ValueType::F32).unwrap(),
            Value::F32(1.5)
        );
        write_value(&m, 0x10000, &Value::I64(-5)).unwrap();
        assert_eq!(
            read_value(&m, 0x10000, ValueType::I64).unwrap(),
            Value::I64(-5)
        );
    }

    #[test]
    fn read_unmapped_and_partial() {
        let m = MockMemory::new();
        assert!(read_value(&m, 0x5000, ValueType::I32).is_err());
        // À cheval sur la fin de région : lecture partielle.
        assert!(matches!(
            read_value(&m, 0x1FFE, ValueType::I32),
            Err(Error::PartialRead {
                read: 2,
                expected: 4,
                ..
            })
        ));
    }

    #[test]
    fn write_readonly_fails() {
        let m = MockMemory::new();
        assert!(write_value(&m, 0x2000, &Value::U8(1)).is_err());
        assert!(write_value(&m, 0x1FFE, &Value::I32(1)).is_err());
    }

    #[test]
    fn filter_on_mock() {
        let m = MockMemory::new();
        let out = filter_regions(&m.regions().unwrap(), &RegionFilter::default());
        assert_eq!(out.len(), 2);
    }

    fn pi(pid: u32, name: &str) -> ProcessInfo {
        ProcessInfo {
            pid,
            name: name.into(),
            arch: Arch::X64,
        }
    }

    #[test]
    fn find_by_name_cases() {
        let l = vec![
            pi(1, "a.exe"),
            pi(2, "Test.exe"),
            pi(3, "b.exe"),
            pi(4, "test.EXE"),
        ];
        assert!(matches!(
            find_by_name(&l, "zzz"),
            Err(Error::ProcessNotFound(_))
        ));
        assert_eq!(find_by_name(&l, "A.EXE").unwrap(), 1);
        assert_eq!(find_by_name(&l, "b").unwrap(), 3);
        assert!(find_by_name(&l, "b.ex").is_err());
        match find_by_name(&l, "test.exe") {
            Err(Error::AmbiguousProcess { pids, .. }) => assert_eq!(pids, "2, 4"),
            other => panic!("inattendu : {other:?}"),
        }
    }
}
