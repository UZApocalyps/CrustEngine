//! Scènes de démonstration (`--scene NOM`) : chaque écran important avec des données
//! factices, pour le rendre en PNG sans fenêtre (`--snap`) et sans vrai processus.

use crate::app::{App, Nav, Notice, NoticeKind};
use crate::demo::{self, DemoProcess};
use crate::target::{Source, Target};
use crate::theme::ThemeChoice;
use crate::watch;
use crust_core::value::ValueType;
use rune::TextEdit;
use std::sync::Arc;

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
];

/// Attache le faux `test-target.exe` et charge ses modules et régions (sans thread).
fn attach_demo(s: &mut App) {
    s.source = Source::Demo;
    let target: Target = Arc::new(DemoProcess::test_target());
    s.modules.all = target.modules().unwrap_or_default();
    s.modules.refilter();
    s.regions.all = target.regions().unwrap_or_default();
    s.regions.refilter();
    s.status = format!("Attaché à {} (PID {})", target.name(), target.pid());
    s.target = Some(target);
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
