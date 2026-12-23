//! Gel de valeurs : un thread de fond réécrit périodiquement les valeurs gelées.
//!
//! Une valeur gelée est soit à une adresse fixe, soit au bout d'une chaîne de pointeurs : dans
//! ce cas l'adresse est résolue de nouveau à chaque tour (l'objet peut changer de place).

use crate::platform::ProcessMemory;
use crate::pointer::BoundPointer;
use std::collections::BTreeMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;

pub const DEFAULT_INTERVAL: Duration = Duration::from_millis(100);

/// Où réécrire une valeur gelée.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum FreezeTarget {
    Address(usize),
    Pointer(BoundPointer),
}

impl FreezeTarget {
    fn address(&self, mem: &dyn ProcessMemory) -> crate::Result<usize> {
        match self {
            FreezeTarget::Address(a) => Ok(*a),
            FreezeTarget::Pointer(p) => p.address(mem),
        }
    }
}

struct State {
    frozen: BTreeMap<FreezeTarget, Vec<u8>>,
    interval: Duration,
    stop: bool,
    write_errors: u64,
    last_error: Option<String>,
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
}

fn lock(s: &Shared) -> MutexGuard<'_, State> {
    // Un thread ayant paniqué ne doit pas bloquer les autres : on reprend l'état.
    s.state.lock().unwrap_or_else(|e| e.into_inner())
}

/// Gestionnaire de gel. Le thread s'arrête proprement à la destruction.
pub struct FreezeManager {
    shared: Arc<Shared>,
    handle: Option<JoinHandle<()>>,
}

impl FreezeManager {
    pub fn new(mem: Arc<dyn ProcessMemory>) -> Self {
        Self::with_interval(mem, DEFAULT_INTERVAL)
    }

    pub fn with_interval(mem: Arc<dyn ProcessMemory>, interval: Duration) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                frozen: BTreeMap::new(),
                interval,
                stop: false,
                write_errors: 0,
                last_error: None,
            }),
            wake: Condvar::new(),
        });
        let worker = shared.clone();
        let handle = std::thread::Builder::new()
            .name("crust-freeze".into())
            .spawn(move || run(worker, mem))
            .ok();
        Self { shared, handle }
    }

    /// Gèle `bytes` à `address` (remplace une valeur déjà gelée à cette adresse).
    /// La valeur est écrite immédiatement au prochain tour du thread.
    pub fn freeze(&self, address: usize, bytes: Vec<u8>) {
        self.freeze_at(FreezeTarget::Address(address), bytes);
    }

    /// Gèle une adresse fixe ou un pointeur (résolu à chaque tour).
    pub fn freeze_at(&self, target: FreezeTarget, bytes: Vec<u8>) {
        lock(&self.shared).frozen.insert(target, bytes);
        self.shared.wake.notify_all();
    }

    /// Dégèle ; renvoie vrai si l'adresse était gelée.
    pub fn unfreeze(&self, address: usize) -> bool {
        self.unfreeze_at(&FreezeTarget::Address(address))
    }

    pub fn unfreeze_at(&self, target: &FreezeTarget) -> bool {
        lock(&self.shared).frozen.remove(target).is_some()
    }

    pub fn is_frozen_at(&self, target: &FreezeTarget) -> bool {
        lock(&self.shared).frozen.contains_key(target)
    }

    pub fn clear(&self) {
        lock(&self.shared).frozen.clear();
    }

    pub fn is_frozen(&self, address: usize) -> bool {
        self.is_frozen_at(&FreezeTarget::Address(address))
    }

    /// Valeur gelée à cette adresse.
    pub fn frozen_value(&self, address: usize) -> Option<Vec<u8>> {
        lock(&self.shared)
            .frozen
            .get(&FreezeTarget::Address(address))
            .cloned()
    }

    pub fn frozen_count(&self) -> usize {
        lock(&self.shared).frozen.len()
    }

    pub fn interval(&self) -> Duration {
        lock(&self.shared).interval
    }

    pub fn set_interval(&self, interval: Duration) {
        lock(&self.shared).interval = interval.max(Duration::from_millis(1));
        self.shared.wake.notify_all();
    }

    /// Nombre total d'écritures échouées (processus fermé, région protégée...).
    pub fn write_errors(&self) -> u64 {
        lock(&self.shared).write_errors
    }

    pub fn last_error(&self) -> Option<String> {
        lock(&self.shared).last_error.clone()
    }
}

fn run(shared: Arc<Shared>, mem: Arc<dyn ProcessMemory>) {
    loop {
        let snapshot: Vec<(FreezeTarget, Vec<u8>)> = {
            let st = lock(&shared);
            if st.stop {
                return;
            }
            st.frozen
                .iter()
                .map(|(a, v)| (a.clone(), v.clone()))
                .collect()
        };
        let mut errors = Vec::new();
        for (target, bytes) in &snapshot {
            let res = target
                .address(mem.as_ref())
                .and_then(|addr| mem.write(addr, bytes));
            if let Err(e) = res {
                errors.push(e.to_string());
            }
        }
        let mut st = lock(&shared);
        if !errors.is_empty() {
            st.write_errors += errors.len() as u64;
            st.last_error = errors.pop();
        }
        if st.stop {
            return;
        }
        let interval = st.interval;
        let (st, _) = shared
            .wake
            .wait_timeout(st, interval)
            .unwrap_or_else(|e| e.into_inner());
        if st.stop {
            return;
        }
    }
}

impl Drop for FreezeManager {
    fn drop(&mut self) {
        lock(&self.shared).stop = true;
        self.shared.wake.notify_all();
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::MockMemory;
    use crate::value::Value;
    use std::time::Instant;

    fn wait_until(f: impl Fn() -> bool) -> bool {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(3) {
            if f() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    fn setup() -> (Arc<MockMemory>, FreezeManager) {
        let mem = Arc::new(MockMemory::single_rw(0x1000, 0x100));
        let fm = FreezeManager::with_interval(mem.clone(), Duration::from_millis(10));
        (mem, fm)
    }

    fn life(mem: &MockMemory) -> i32 {
        i32::from_le_bytes(mem.peek(0x1010, 4).unwrap().try_into().unwrap())
    }

    #[test]
    fn rewrites_frozen_value() {
        let (mem, fm) = setup();
        mem.poke_value(0x1010, &Value::I32(93)).unwrap();
        fm.freeze(0x1010, 100i32.to_le_bytes().to_vec());
        assert!(fm.is_frozen(0x1010));
        assert!(wait_until(|| life(&mem) == 100));
        // Le « jeu » perd des PV : la valeur revient.
        mem.poke_value(0x1010, &Value::I32(93)).unwrap();
        assert!(wait_until(|| life(&mem) == 100));
    }

    #[test]
    fn unfreeze_stops_writing() {
        let (mem, fm) = setup();
        fm.freeze(0x1010, 100i32.to_le_bytes().to_vec());
        assert!(wait_until(|| life(&mem) == 100));
        assert!(fm.unfreeze(0x1010));
        assert!(!fm.unfreeze(0x1010));
        std::thread::sleep(Duration::from_millis(40));
        mem.poke_value(0x1010, &Value::I32(5)).unwrap();
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(life(&mem), 5);
    }

    #[test]
    fn change_value_and_interval() {
        let (mem, fm) = setup();
        fm.freeze(0x1010, 100i32.to_le_bytes().to_vec());
        fm.freeze(0x1010, 50i32.to_le_bytes().to_vec());
        assert_eq!(fm.frozen_count(), 1);
        assert!(wait_until(|| life(&mem) == 50));
        assert_eq!(fm.frozen_value(0x1010), Some(50i32.to_le_bytes().to_vec()));
        fm.set_interval(Duration::from_millis(20));
        assert_eq!(fm.interval(), Duration::from_millis(20));
        fm.clear();
        assert_eq!(fm.frozen_count(), 0);
    }

    #[test]
    fn write_errors_are_counted_not_fatal() {
        let (_mem, fm) = setup();
        fm.freeze(0x9000, vec![1, 2, 3, 4]); // adresse non mappée
        assert!(wait_until(|| fm.write_errors() > 0));
        assert!(fm.last_error().is_some());
    }

    #[test]
    fn frozen_pointer_follows_the_object() {
        use crate::pointer::PointerPath;
        let (mem, fm) = setup();
        // [0x1000] -> objet ; la vie est à objet + 0x10.
        mem.poke(0x1000, &0x1080u64.to_le_bytes()).unwrap();
        let p = PointerPath::parse("0x1000 -> +0x10").unwrap();
        let target = FreezeTarget::Pointer(p.bind(&[], 8).unwrap());
        fm.freeze_at(target.clone(), 100i32.to_le_bytes().to_vec());
        assert!(fm.is_frozen_at(&target));
        let at = |a| i32::from_le_bytes(mem.peek(a, 4).unwrap().try_into().unwrap());
        assert!(wait_until(|| at(0x1090) == 100));
        // L'objet est déplacé : le gel écrit à la nouvelle adresse.
        mem.poke(0x1000, &0x10C0u64.to_le_bytes()).unwrap();
        assert!(wait_until(|| at(0x10D0) == 100));
        // Pointeur nul : erreur comptée, pas de panique.
        mem.poke(0x1000, &0u64.to_le_bytes()).unwrap();
        assert!(wait_until(|| fm.write_errors() > 0));
        assert!(fm.unfreeze_at(&target));
        assert!(!fm.is_frozen_at(&target));
    }

    #[test]
    fn drop_stops_thread_quickly() {
        let mem = Arc::new(MockMemory::single_rw(0x1000, 0x100));
        let fm = FreezeManager::with_interval(mem, Duration::from_secs(60));
        let t = Instant::now();
        drop(fm);
        assert!(t.elapsed() < Duration::from_secs(2));
    }
}
