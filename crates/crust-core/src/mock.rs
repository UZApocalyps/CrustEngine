//! Fausse mémoire de processus pour les tests (`feature = "mock"`).

use crate::platform::{MemoryRegion, ProcessMemory, Protection, RegionKind, RegionState};
use crate::value::Value;
use crate::{Error, Result};
use std::sync::Mutex;

struct MockRegion {
    info: MemoryRegion,
    data: Vec<u8>,
    /// Si faux, la région est listée mais toute lecture échoue.
    readable: bool,
}

/// Fausse mémoire : plusieurs régions avec contenu en RAM.
pub struct MockMemory {
    regions: Mutex<Vec<MockRegion>>,
}

impl Default for MockMemory {
    fn default() -> Self {
        Self::new()
    }
}

impl MockMemory {
    /// Trois régions de 4 Kio : RW privée (0x1000), R image (0x2000), RW mappée (0x10000).
    pub fn new() -> Self {
        let m = Self::empty();
        m.add_region(0x1000, vec![0; 0x1000], 0x04, RegionKind::Private);
        m.add_region(0x2000, vec![0; 0x1000], 0x02, RegionKind::Image);
        m.add_region(0x10000, vec![0; 0x1000], 0x04, RegionKind::Mapped);
        m
    }

    /// Mémoire sans aucune région.
    pub fn empty() -> Self {
        Self {
            regions: Mutex::new(Vec::new()),
        }
    }

    /// Construit depuis `(base, contenu, protection brute PAGE_*, type)`.
    pub fn from_regions(list: Vec<(usize, Vec<u8>, u32, RegionKind)>) -> Self {
        let m = Self::empty();
        for (base, data, raw, kind) in list {
            m.add_region(base, data, raw, kind);
        }
        m
    }

    /// Une seule région RW privée de `size` octets nuls.
    pub fn single_rw(base: usize, size: usize) -> Self {
        Self::from_regions(vec![(base, vec![0; size], 0x04, RegionKind::Private)])
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Vec<MockRegion>>> {
        self.regions.lock().map_err(|_| Error::Unsupported)
    }

    /// Ajoute (ou remplace) une région avec son contenu.
    pub fn add_region(&self, base: usize, data: Vec<u8>, raw_protection: u32, kind: RegionKind) {
        let Ok(mut g) = self.regions.lock() else {
            return;
        };
        g.retain(|r| r.info.base != base);
        g.push(MockRegion {
            info: MemoryRegion {
                base,
                size: data.len(),
                protection: Protection::from_raw(raw_protection),
                state: RegionState::Commit,
                kind,
            },
            data,
            readable: true,
        });
    }

    /// Fait disparaître une région (lectures suivantes en échec, plus listée).
    pub fn remove_region(&self, base: usize) {
        if let Ok(mut g) = self.regions.lock() {
            g.retain(|r| r.info.base != base);
        }
    }

    /// Rend une région illisible (elle reste listée) ou à nouveau lisible.
    pub fn set_readable(&self, base: usize, readable: bool) {
        if let Ok(mut g) = self.regions.lock() {
            for r in g.iter_mut().filter(|r| r.info.base == base) {
                r.readable = readable;
            }
        }
    }

    /// Écrit des octets sans tenir compte de la protection (préparation des tests).
    pub fn poke(&self, address: usize, bytes: &[u8]) -> Result<()> {
        let mut g = self.lock()?;
        for r in g.iter_mut() {
            let info = &r.info;
            if address >= info.base && address + bytes.len() <= info.base + info.size {
                let off = address - info.base;
                r.data[off..off + bytes.len()].copy_from_slice(bytes);
                return Ok(());
            }
        }
        Err(Error::WriteFailed {
            address,
            reason: "adresse non mappée".into(),
        })
    }

    /// Écrit une valeur typée sans tenir compte de la protection.
    pub fn poke_value(&self, address: usize, value: &Value) -> Result<()> {
        self.poke(address, &value.to_bytes())
    }

    /// Lit `len` octets directement (pour vérifier le résultat d'un test).
    pub fn peek(&self, address: usize, len: usize) -> Result<Vec<u8>> {
        let mut buf = vec![0u8; len];
        let n = self.read(address, &mut buf)?;
        buf.truncate(n);
        Ok(buf)
    }
}

impl ProcessMemory for MockMemory {
    fn regions(&self) -> Result<Vec<MemoryRegion>> {
        let g = self.lock()?;
        Ok(g.iter().map(|r| r.info.clone()).collect())
    }

    fn read(&self, address: usize, buf: &mut [u8]) -> Result<usize> {
        let g = self.lock()?;
        for r in g.iter() {
            let info = &r.info;
            if address >= info.base && address < info.base + info.size {
                if !r.readable {
                    return Err(Error::ReadFailed {
                        address,
                        reason: "région illisible".into(),
                    });
                }
                let off = address - info.base;
                let n = buf.len().min(info.size - off);
                buf[..n].copy_from_slice(&r.data[off..off + n]);
                return Ok(n);
            }
        }
        Err(Error::ReadFailed {
            address,
            reason: "adresse non mappée".into(),
        })
    }

    fn write(&self, address: usize, bytes: &[u8]) -> Result<()> {
        let mut g = self.lock()?;
        for r in g.iter_mut() {
            let info = &r.info;
            if address >= info.base && address < info.base + info.size {
                let off = address - info.base;
                if !info.protection.writable {
                    return Err(Error::WriteFailed {
                        address,
                        reason: "région en lecture seule".into(),
                    });
                }
                if bytes.len() > info.size - off {
                    return Err(Error::PartialWrite {
                        address,
                        written: info.size - off,
                        expected: bytes.len(),
                    });
                }
                r.data[off..off + bytes.len()].copy_from_slice(bytes);
                return Ok(());
            }
        }
        Err(Error::WriteFailed {
            address,
            reason: "adresse non mappée".into(),
        })
    }
}
