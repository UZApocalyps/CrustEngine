//! Filtrage des régions mémoire.

use crate::platform::{MemoryRegion, RegionKind, RegionState};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionFilter {
    pub writable_only: bool,
    pub include_executable: bool,
    pub include_image: bool,
    pub include_mapped: bool,
    pub include_private: bool,
}

impl Default for RegionFilter {
    fn default() -> Self {
        Self {
            writable_only: true,
            include_executable: false,
            include_image: true,
            include_mapped: true,
            include_private: true,
        }
    }
}

/// Garde les régions validées (MEM_COMMIT, lisibles, sans GUARD ni NOACCESS)
/// et correspondant au filtre. Les régions exécutables sont exclues sauf si
/// `include_executable` est vrai.
pub fn filter_regions(regions: &[MemoryRegion], filter: &RegionFilter) -> Vec<MemoryRegion> {
    regions
        .iter()
        .filter(|r| {
            let p = &r.protection;
            r.state == RegionState::Commit
                && p.readable
                && !p.guard
                && !p.noaccess
                && (!filter.writable_only || p.writable)
                && (filter.include_executable || !p.executable)
                && match r.kind {
                    RegionKind::Image => filter.include_image,
                    RegionKind::Mapped => filter.include_mapped,
                    RegionKind::Private => filter.include_private,
                }
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::Protection;

    fn reg(base: usize, raw: u32, state: RegionState, kind: RegionKind) -> MemoryRegion {
        MemoryRegion {
            base,
            size: 0x1000,
            protection: Protection::from_raw(raw),
            state,
            kind,
        }
    }

    fn sample() -> Vec<MemoryRegion> {
        use RegionKind::*;
        use RegionState::*;
        vec![
            reg(0x1000, 0x04, Commit, Private),  // RW
            reg(0x2000, 0x02, Commit, Image),    // R
            reg(0x3000, 0x40, Commit, Private),  // RWX
            reg(0x4000, 0x20, Commit, Image),    // RX
            reg(0x5000, 0x104, Commit, Private), // guard
            reg(0x6000, 0x01, Commit, Private),  // noaccess
            reg(0x7000, 0x04, Reserve, Private), // non commit
            reg(0x8000, 0x04, Commit, Mapped),   // RW mapped
        ]
    }

    fn bases(v: &[MemoryRegion]) -> Vec<usize> {
        v.iter().map(|r| r.base).collect()
    }

    #[test]
    fn default_keeps_writable_non_exec() {
        let out = filter_regions(&sample(), &RegionFilter::default());
        assert_eq!(bases(&out), vec![0x1000, 0x8000]);
    }

    #[test]
    fn include_executable() {
        let f = RegionFilter {
            include_executable: true,
            ..Default::default()
        };
        assert_eq!(
            bases(&filter_regions(&sample(), &f)),
            vec![0x1000, 0x3000, 0x8000]
        );
    }

    #[test]
    fn all_protections() {
        let f = RegionFilter {
            writable_only: false,
            include_executable: true,
            ..Default::default()
        };
        assert_eq!(
            bases(&filter_regions(&sample(), &f)),
            vec![0x1000, 0x2000, 0x3000, 0x4000, 0x8000]
        );
    }

    #[test]
    fn kind_filters() {
        let f = RegionFilter {
            include_mapped: false,
            include_private: false,
            ..Default::default()
        };
        assert!(filter_regions(&sample(), &f).is_empty());
        let f = RegionFilter {
            include_private: false,
            ..Default::default()
        };
        assert_eq!(bases(&filter_regions(&sample(), &f)), vec![0x8000]);
    }
}
