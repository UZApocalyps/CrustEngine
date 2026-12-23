//! Abstraction de l'accès à la mémoire d'un processus.

use crate::Result;

#[cfg(windows)]
pub mod windows;

/// Type de région (`MEM_IMAGE`, `MEM_MAPPED`, `MEM_PRIVATE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionKind {
    Image,
    Mapped,
    Private,
}

/// État de la région (`MEM_COMMIT`, ...).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionState {
    Commit,
    Reserve,
    Free,
}

/// Protection de la région, décodée en booléens ; `raw` garde la valeur brute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Protection {
    pub readable: bool,
    pub writable: bool,
    pub executable: bool,
    pub guard: bool,
    pub noaccess: bool,
    pub raw: u32,
}

impl Protection {
    const NOACCESS: u32 = 0x01;
    const READONLY: u32 = 0x02;
    const READWRITE: u32 = 0x04;
    const WRITECOPY: u32 = 0x08;
    const EXECUTE: u32 = 0x10;
    const EXECUTE_READ: u32 = 0x20;
    const EXECUTE_READWRITE: u32 = 0x40;
    const EXECUTE_WRITECOPY: u32 = 0x80;
    const GUARD: u32 = 0x100;

    /// Décode une valeur de protection Windows (`PAGE_*`).
    pub fn from_raw(raw: u32) -> Self {
        let base = raw & 0xFF;
        Self {
            readable: matches!(
                base,
                Self::READONLY
                    | Self::READWRITE
                    | Self::WRITECOPY
                    | Self::EXECUTE_READ
                    | Self::EXECUTE_READWRITE
                    | Self::EXECUTE_WRITECOPY
            ),
            writable: matches!(
                base,
                Self::READWRITE
                    | Self::WRITECOPY
                    | Self::EXECUTE_READWRITE
                    | Self::EXECUTE_WRITECOPY
            ),
            executable: matches!(
                base,
                Self::EXECUTE
                    | Self::EXECUTE_READ
                    | Self::EXECUTE_READWRITE
                    | Self::EXECUTE_WRITECOPY
            ),
            guard: raw & Self::GUARD != 0,
            noaccess: base == Self::NOACCESS,
            raw,
        }
    }

    /// Représentation courte type `RWX`, `R--`...
    pub fn short(&self) -> String {
        format!(
            "{}{}{}{}",
            if self.readable { 'R' } else { '-' },
            if self.writable { 'W' } else { '-' },
            if self.executable { 'X' } else { '-' },
            if self.guard { 'G' } else { '-' },
        )
    }
}

/// Une région contiguë de l'espace d'adresses d'un processus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryRegion {
    pub base: usize,
    pub size: usize,
    pub protection: Protection,
    pub state: RegionState,
    pub kind: RegionKind,
}

/// Accès à la mémoire d'un processus (réel ou simulé).
pub trait ProcessMemory: Send + Sync {
    fn regions(&self) -> Result<Vec<MemoryRegion>>;
    /// Lit des octets ; renvoie le nombre d'octets réellement lus.
    fn read(&self, address: usize, buf: &mut [u8]) -> Result<usize>;
    fn write(&self, address: usize, data: &[u8]) -> Result<()>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_protection() {
        let p = Protection::from_raw(0x04);
        assert!(p.readable && p.writable && !p.executable && !p.guard && !p.noaccess);
        let p = Protection::from_raw(0x20);
        assert!(p.readable && !p.writable && p.executable);
        let p = Protection::from_raw(0x104);
        assert!(p.guard && p.writable);
        let p = Protection::from_raw(0x01);
        assert!(p.noaccess && !p.readable);
        assert_eq!(Protection::from_raw(0x40).short(), "RWX-");
    }
}
