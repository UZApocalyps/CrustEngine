//! Démo de bout en bout du scanner sur `test-target` (Windows).
//!
//! `cargo run -p crust-core --example scan_demo -- <pid> [pause_secondes]`
//!
//! Un script externe envoie des commandes à `test-target` pendant les pauses :
//! 1. vie : scan exact 100 -> PAUSE (envoyer `1`) -> a diminué -> gel à 100
//!    -> PAUSE (envoyer `1`) -> la vie doit être revenue à 100 ;
//! 2. vitesse : valeur inconnue -> PAUSE (envoyer `3`) -> a augmenté -> exact 3.

#[cfg(windows)]
fn main() -> crust_core::Result<()> {
    use crust_core::freeze::FreezeManager;
    use crust_core::platform::ProcessMemory;
    use crust_core::process::open_by_pid;
    use crust_core::scan::{ScanControl, ScanMode, ScanOptions, ScanSession};
    use crust_core::table::{format_address, AddressTable, TableEntry};
    use crust_core::value::{ScanType, ValueType};
    use std::sync::Arc;
    use std::time::Duration;

    let mut args = std::env::args().skip(1);
    let pid: u32 = args
        .next()
        .and_then(|a| a.parse().ok())
        .ok_or_else(|| crust_core::Error::InvalidValue("usage : scan_demo <pid> [pause]".into()))?;
    let pause = Duration::from_secs(args.next().and_then(|a| a.parse().ok()).unwrap_or(4));

    let process = Arc::new(open_by_pid(pid)?);
    let modules = process.modules()?;
    let mem: Arc<dyn ProcessMemory> = process.clone();
    let ctl = ScanControl::new();
    let show = |s: &ScanSession| -> crust_core::Result<()> {
        println!("  {} résultat(s) [{}]", s.count(), s.history().join(" -> "));
        for e in s.page(0, 5)? {
            println!(
                "    {}  {} (avant : {})",
                format_address(e.address, &modules),
                e.value_string(),
                e.previous_string()
            );
        }
        Ok(())
    };

    println!("== Vie (i32) ==");
    let mut s = ScanSession::new(mem.clone(), ScanOptions::new(ScanType::Num(ValueType::I32)));
    s.first_scan(&ScanMode::Exact("100".into()), &ctl)?;
    show(&s)?;
    println!("PAUSE : envoyez `1` à test-target");
    std::thread::sleep(pause);
    s.next_scan(&ScanMode::Decreased, &ctl)?;
    show(&s)?;
    s.next_scan(&ScanMode::Exact("93".into()), &ctl)?;
    show(&s)?;
    // Plusieurs candidats (copie sur la pile, valeur dans le tas) : on les gèle tous,
    // comme on le ferait à la main en gardant toutes les adresses plausibles.
    let candidates = s.page(0, 10)?;
    let life = candidates.first().map(|e| e.address).ok_or_else(|| {
        crust_core::Error::InvalidScan("vie introuvable (test-target a-t-il reçu `1` ?)".into())
    })?;
    let mut table = AddressTable::new();
    let freeze = FreezeManager::new(mem.clone());
    for e in &candidates {
        let mut entry = TableEntry::numeric("Vie", e.address, ValueType::I32);
        entry.frozen = true;
        entry.frozen_value = Some("100".into());
        table.add(entry);
        freeze.freeze(e.address, ScanType::Num(ValueType::I32).encode("100")?);
    }
    println!("gel à 100 ; PAUSE : envoyez `1` puis `p` à test-target");
    std::thread::sleep(pause);
    let now = crust_core::process::read_value(&*mem, life, ValueType::I32)?;
    println!("valeur lue après perte de PV : {now}");
    println!("{}", table.to_json(&modules)?);
    freeze.clear();

    println!("== Vitesse (f32) ==");
    let mut s = ScanSession::new(mem.clone(), ScanOptions::new(ScanType::Num(ValueType::F32)));
    s.first_scan(&ScanMode::Unknown, &ctl)?;
    println!("  snapshot : {:?}", s.stage());
    println!("PAUSE : envoyez `3` à test-target");
    std::thread::sleep(pause);
    s.next_scan(&ScanMode::Increased, &ctl)?;
    show(&s)?;
    s.next_scan(&ScanMode::Exact("3".into()), &ctl)?;
    show(&s)?;
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Windows uniquement.");
}
