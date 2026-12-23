//! Scènes de démonstration (`--scene NOM`) : chaque écran important avec des données
//! factices, pour le rendre en PNG sans fenêtre (`--snap`) et sans vrai processus.

use crate::app::{App, Nav, Notice, NoticeKind};
use crate::demo::{self, DemoProcess};
use crate::scanner::{LastScan, ModeKind, Running};
use crate::target::{Source, Target};
use crate::theme::ThemeChoice;
use crate::watch;
use crust_core::scan::ScanControl;
use crust_core::table::TableEntry;
use crust_core::value::{ScanType, Value, ValueType};
use rune::{Live, LiveText, TextEdit};
use std::sync::Arc;
use std::time::Duration;

/// Une scène : son nom et la fonction qui prépare l'état.
pub type Scene = (&'static str, fn(&mut App));

pub const SCENES: &[Scene] = &[
    ("vide", empty),
    ("vide-clair", empty_light),
    ("choix-processus", picker),
    ("choix-filtre", picker_filtered),
    ("acces-refuse", access_denied),
    ("modules", modules),
    ("modules-clair", modules_light),
    ("regions", regions),
    ("memoire", memory),
    ("memoire-clair", memory_light),
    ("scanner", scanner_empty),
    ("scanner-options", scanner_options),
    ("scanner-progres", scanner_progress),
    ("scanner-resultats", scanner_results),
    ("scanner-resultats-clair", scanner_results_light),
    ("scanner-historique", scanner_history),
    ("adresses-gardees", saved_addresses),
    ("adresses-gardees-clair", saved_addresses_light),
    ("memoire-hexa", hex_memory),
    ("memoire-hexa-clair", hex_memory_light),
    ("memoire-hexa-edition", hex_memory_edit),
    ("memoire-hexa-menu", hex_memory_menu),
    ("pointeurs", crate::pointers::scene_results),
    ("pointeurs-clair", crate::pointers::scene_results_light),
    ("pointeurs-recherche", crate::pointers::scene_running),
    ("pointeurs-filtre", crate::pointers::scene_filter),
    ("pointeurs-editeur", crate::pointers::scene_editor),
    ("pointeurs-gardes", crate::pointers::scene_saved),
];

/// Attache le faux `test-target.exe` et charge ses modules et régions (sans thread).
pub(crate) fn attach_demo(s: &mut App) {
    s.source = Source::Demo;
    let target: Target = Arc::new(DemoProcess::test_target());
    s.modules.all = target.modules().unwrap_or_default();
    s.modules.refilter();
    s.regions.all = target.regions().unwrap_or_default();
    s.regions.refilter();
    s.status = format!("Attaché à {} (PID {})", target.name(), target.pid());
    s.target = Some(target);
    s.scanner_attach();
    s.saved_attach();
    s.pointers_attach();
}

pub fn empty(s: &mut App) {
    s.source = Source::Demo;
    s.nav = Nav::Modules;
}

fn empty_light(s: &mut App) {
    empty(s);
    s.theme = ThemeChoice::Light;
}

pub fn picker(s: &mut App) {
    s.source = Source::Demo;
    s.picker.open = true;
    s.picker.all = demo::processes();
    s.picker
        .table
        .set_sort("name", rune_kit::SortDir::Descending);
    s.picker.refilter();
    s.picker.table.select(demo::TARGET_PID.to_string());
}

fn picker_filtered(s: &mut App) {
    picker(s);
    s.picker.query = TextEdit::new("steam");
    s.picker.query.focused = true;
    s.picker.table.set_sort("pid", rune_kit::SortDir::Ascending);
    s.picker.table.reset_selection();
    s.picker.refilter();
}

fn access_denied(s: &mut App) {
    picker(s);
    s.status = "Accès refusé à lsass.exe".into();
    s.notices.push(Notice {
        id: 1,
        kind: NoticeKind::Error,
        title: "Accès refusé à lsass.exe".into(),
        body: Some(
            "Windows protège ce processus (PID 904). Relancez CrustEngine en administrateur pour l'ouvrir."
                .into(),
        ),
        admin: true,
        expires: f64::INFINITY,
    });
}

pub fn modules(s: &mut App) {
    attach_demo(s);
    s.nav = Nav::Modules;
    let id = format!("{:x}", s.modules.all[0].base);
    s.modules.table.select(id);
}

fn modules_light(s: &mut App) {
    modules(s);
    s.theme = ThemeChoice::Light;
}

pub fn regions(s: &mut App) {
    attach_demo(s);
    s.nav = Nav::Regions;
    // Toutes les protections, pour montrer la variété (RX, R, RW…).
    s.regions.filter.writable_only = false;
    s.regions.filter.include_executable = true;
    s.regions.refilter();
}

pub fn memory(s: &mut App) {
    attach_demo(s);
    s.nav = Nav::Memory;
    s.memory.address = TextEdit::new(format!("0x{:X}", demo::HEALTH_ADDR));
    s.memory.ty = ValueType::I32;
    s.memory.new_value = TextEdit::new("999");
    s.memory.watching = Some((demo::HEALTH_ADDR, ValueType::I32));
    // Une lecture immédiate (sans thread) pour que la capture soit déterministe.
    if let Some(t) = &s.target {
        let mut last = None;
        watch::read_once(
            t,
            demo::HEALTH_ADDR,
            ValueType::I32,
            &s.memory.live,
            &mut last,
        );
    }
    s.status = format!("Lecture de 0x{:X} (i32)", demo::HEALTH_ADDR);
}

fn memory_light(s: &mut App) {
    memory(s);
    s.theme = ThemeChoice::Light;
}

// ---- scanner ------------------------------------------------------------------------------

/// Écrit une valeur dans la fausse mémoire (le « jeu » fait perdre des PV…).
fn poke(s: &App, address: usize, v: Value) {
    if let Some(t) = &s.target {
        let _ = crust_core::process::write_value(t.memory(), address, &v);
    }
}

/// Lance un scan tout de suite, sans thread, pour des captures déterministes.
fn scan_now(s: &mut App, mode: ModeKind, value: &str, elapsed_ms: u64) {
    s.scanner.mode = mode;
    s.scanner.value = TextEdit::new(value);
    let first = s.scanner.is_first();
    let scan_mode = mode.build(value, "");
    if first {
        if let (Ok(o), Some(session)) = (s.scanner.options(), s.scanner.session.as_mut()) {
            session.set_options(o);
        }
    }
    if let Some(session) = s.scanner.session.as_mut() {
        let ctl = ScanControl::new();
        let _ = if first {
            session.first_scan(&scan_mode, &ctl)
        } else {
            session.next_scan(&scan_mode, &ctl)
        };
    }
    s.scanner_refresh();
    s.scanner.last = Some(LastScan {
        elapsed: Duration::from_millis(elapsed_ms),
        label: scan_mode.label(),
    });
    s.status = format!(
        "{} : {} en {elapsed_ms} ms",
        scan_mode.label(),
        crate::scanner::results_label(s.scanner.rows.count).to_lowercase()
    );
}

/// Les valeurs actuelles des premières lignes, lues tout de suite.
fn prime(s: &App) {
    if let Some(t) = &s.target {
        s.scanner.rows.prime(t, 64);
    }
}

pub fn scanner_empty(s: &mut App) {
    attach_demo(s);
    s.nav = Nav::Scanner;
    s.scanner.value = TextEdit::new("100");
    s.scanner.value.focused = true;
}

fn scanner_options(s: &mut App) {
    attach_demo(s);
    s.nav = Nav::Scanner;
    s.scanner.ty = ScanType::Num(ValueType::F32);
    s.scanner.mode = ModeKind::Between;
    s.scanner.value = TextEdit::new("1.0");
    s.scanner.value2 = TextEdit::new("2.0");
    s.scanner.options_open = true;
    s.scanner.range_from = TextEdit::new("0x1F4A3B00000");
    s.scanner.range_to = TextEdit::new("0x1F4A4900000");
}

fn scanner_progress(s: &mut App) {
    attach_demo(s);
    s.nav = Nav::Scanner;
    s.scanner.value = TextEdit::new("100");
    // Un scan « en cours » figé à 62 % (la session est dans le thread, d'où `None`).
    s.scanner.session = None;
    let progress = Live::new(0.62);
    s.scanner.running = Some(Running {
        ctl: ScanControl::new(),
        progress,
        detail: LiveText::new("62 % · 3,1 Mio sur 5 Mio"),
        first: true,
        label: "Exacte 100".into(),
        cancelling: false,
    });
    s.status = "Premier scan : Exacte 100…".into();
}

pub fn scanner_results(s: &mut App) {
    attach_demo(s);
    s.nav = Nav::Scanner;
    scan_now(s, ModeKind::Exact, "100", 84);
    // La vie a déjà bougé dans le « jeu » : la colonne « valeur actuelle » le montre.
    poke(s, crate::demo::HEALTH_ADDR, Value::I32(93));
    prime(s);
    s.scanner.table.select("3");
}

fn scanner_results_light(s: &mut App) {
    scanner_results(s);
    s.theme = ThemeChoice::Light;
}

pub fn scanner_history(s: &mut App) {
    attach_demo(s);
    s.nav = Nav::Scanner;
    scan_now(s, ModeKind::Exact, "100", 91);
    poke(s, crate::demo::HEALTH_ADDR, Value::I32(93));
    poke(s, crate::demo::HEALTH_COPY_ADDR, Value::I32(93));
    scan_now(s, ModeKind::Decreased, "", 6);
    // Le jeu continue : la vie baisse encore, la colonne « valeur actuelle » suit.
    poke(s, crate::demo::HEALTH_ADDR, Value::I32(86));
    s.scanner.mode = ModeKind::Exact;
    s.scanner.value = TextEdit::new("86");
    prime(s);
    s.scanner.table.select("1");
}

fn saved_addresses(s: &mut App) {
    scanner_history(s);
    s.bottom_h = 236.0;
    let vie = TableEntry::numeric("Vie du joueur", crate::demo::HEALTH_ADDR, ValueType::I32);
    let ids = [
        s.keep_entry(vie),
        s.keep_entry(TableEntry::numeric(
            "Vitesse",
            crate::demo::SPEED_ADDR,
            ValueType::F32,
        )),
        s.keep_entry(TableEntry::numeric(
            "Or",
            crate::demo::GOLD_ADDR,
            ValueType::I64,
        )),
        s.keep_entry(TableEntry {
            description: "Nom du héros".into(),
            address: crate::demo::NAME_ADDR,
            ty: ScanType::Utf8,
            size: 4,
            frozen: false,
            frozen_value: None,
            pointer: None,
        }),
        s.keep_entry(TableEntry::numeric(
            "Copie de la vie (pile)",
            crate::demo::HEALTH_COPY_ADDR,
            ValueType::I32,
        )),
    ];
    // La vie gelée à 100 : on écrit 100 puis on gèle (comme à la main).
    poke(s, crate::demo::HEALTH_ADDR, Value::I32(100));
    let mut tx = rune::Tx::default();
    s.toggle_freeze(ids[0], &mut tx);
    s.saved_refresh_now();
    s.saved.table.select(ids[0].to_string());
    s.saved.focused = true;
}

fn saved_addresses_light(s: &mut App) {
    saved_addresses(s);
    s.theme = ThemeChoice::Light;
}

// ---- mémoire (vue hexadécimale) -----------------------------------------------------------

/// La vue Mémoire ouverte sur la vie de `test-target`, ses 4 octets sélectionnés.
pub fn hex_memory(s: &mut App) {
    attach_demo(s);
    let mut tx = rune::Tx::default();
    s.show_in_memory(crate::demo::HEALTH_ADDR, &mut tx);
    s.hex_set_cursor(crate::demo::HEALTH_ADDR + 3, true);
}

fn hex_memory_light(s: &mut App) {
    hex_memory(s);
    s.theme = ThemeChoice::Light;
    s.hex_sync_theme();
}

/// Édition en cours (premier chiffre tapé) pendant que le « jeu » change des valeurs.
fn hex_memory_edit(s: &mut App) {
    hex_memory(s);
    s.hex_set_cursor(crate::demo::SPEED_ADDR, false);
    poke(s, crate::demo::HEALTH_ADDR, Value::I32(93));
    poke(s, crate::demo::GOLD_ADDR, Value::I64(5250));
    s.hex_refresh_now();
    s.hex.nibble = Some(0x4);
    s.status = "Édition de 0x1F4A3C02A60 : tapez le second chiffre".into();
}

/// Clic droit sur un résultat du scanner : « Afficher en mémoire ».
fn hex_memory_menu(s: &mut App) {
    scanner_results(s);
    let addr = s
        .result_at(3)
        .map_or(crate::demo::HEALTH_ADDR, |e| e.address);
    s.hex.menu = Some((addr, rune::PointerPress { x: 372.0, y: 442.0 }));
}
