//! Le processus attaché, vu par l'interface : un vrai processus Windows (`crust-core`) ou le
//! processus de démonstration des scènes. L'interface ne fait qu'appeler ces méthodes ; toute la
//! logique mémoire reste dans `crust-core`.

use crust_core::platform::{MemoryRegion, ProcessMemory};
use crust_core::process::{Arch, ModuleInfo, ProcessInfo};
use crust_core::Result;
use std::sync::Arc;

/// Un processus ouvert, partagé entre le thread d'interface et les tâches de fond.
pub trait Attached: Send + Sync {
    fn pid(&self) -> u32;
    fn name(&self) -> &str;
    fn arch(&self) -> Arch;
    fn modules(&self) -> Result<Vec<ModuleInfo>>;
    fn memory(&self) -> &dyn ProcessMemory;

    fn regions(&self) -> Result<Vec<MemoryRegion>> {
        self.memory().regions()
    }
}

pub type Target = Arc<dyn Attached>;

/// D'où viennent les processus : Windows, ou les données factices de démonstration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    #[cfg_attr(not(windows), allow(dead_code))]
    System,
    Demo,
}

impl Source {
    pub fn list(self) -> Result<Vec<ProcessInfo>> {
        match self {
            #[cfg(windows)]
            Source::System => crust_core::process::list_processes(),
            #[cfg(not(windows))]
            Source::System => Err(crust_core::Error::Unsupported),
            Source::Demo => Ok(crate::demo::processes()),
        }
    }

    pub fn open(self, pid: u32) -> Result<Target> {
        match self {
            #[cfg(windows)]
            Source::System => Ok(Arc::new(crust_core::process::open_by_pid(pid)?)),
            #[cfg(not(windows))]
            Source::System => Err(crust_core::Error::Unsupported),
            Source::Demo => crate::demo::open(pid).map(|p| Arc::new(p) as Target),
        }
    }
}

#[cfg(windows)]
impl Attached for crust_core::process::Process {
    fn pid(&self) -> u32 {
        crust_core::process::Process::pid(self)
    }
    fn name(&self) -> &str {
        crust_core::process::Process::name(self)
    }
    fn arch(&self) -> Arch {
        crust_core::process::Process::arch(self)
    }
    fn modules(&self) -> Result<Vec<ModuleInfo>> {
        crust_core::process::Process::modules(self)
    }
    fn memory(&self) -> &dyn ProcessMemory {
        crust_core::process::Process::memory(self)
    }
}
