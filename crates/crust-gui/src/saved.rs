//! Les adresses gardées (panneau du bas) : valeurs live, gel, renommage, modification,
//! sauvegarde et chargement JSON. Le gel lui-même est fait par `crust-core` (`FreezeManager`).

use crate::app::{App, NoticeKind};
use crate::target::{shared_memory, Target};
use crust_core::freeze::FreezeManager;
use crust_core::table::{format_address, AddressTable, TableEntry};
use rune::{FileDialogOptions, Live, LiveText, TextEdit, Tx};
use rune_kit::TableState;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Intervalles de gel proposés (millisecondes).
pub const INTERVALS: [u64; 6] = [25, 50, 100, 250, 500, 1000];

/// Une adresse gardée, avec sa valeur live.
pub struct SavedRow {
    pub id: u64,
    pub entry: TableEntry,
    pub value: LiveText,
    pub flash: Live<f32>,
    /// Pour un pointeur : l'adresse résolue en direct (« 0x1F4… » ou « chaîne rompue »).
    pub resolved: LiveText,
}

/// Libellé court d'une entrée : chemin pour un pointeur, `module+offset` sinon.
pub fn entry_label(e: &TableEntry, modules: &[crust_core::process::ModuleInfo]) -> String {
    match &e.pointer {
        Some(p) => p.path.short(),
        None => format_address(e.address, modules),
    }
}

/// Le champ en cours de modification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditField {
    Description,
    Value,
}

pub struct Editing {
    pub id: u64,
    pub field: EditField,
    pub text: TextEdit,
}

/// Ce que lit le thread de rafraîchissement.
struct WatchItem {
    id: u64,
    entry: TableEntry,
    value: LiveText,
    flash: Live<f32>,
    resolved: LiveText,
}

struct Watcher {
    stop: Arc<AtomicBool>,
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub struct Saved {
    pub rows: Vec<SavedRow>,
    pub table: TableState,
    pub next_id: u64,
    pub editing: Option<Editing>,
    /// Le panneau a la main pour le clavier (Espace, Suppr, F2).
    pub focused: bool,
    pub interval_ms: u64,
    pub interval_open: bool,
    /// Champ de secours pour le lien d'édition (jamais affiché).
    pub scratch: TextEdit,
    freezer: Option<FreezeManager>,
    items: Arc<Mutex<Vec<WatchItem>>>,
    watcher: Option<Watcher>,
}

impl Default for Saved {
    fn default() -> Self {
        Saved {
            rows: Vec::new(),
            table: TableState::new().key("saved-table"),
            next_id: 1,
            editing: None,
            focused: false,
            interval_ms: crust_core::freeze::DEFAULT_INTERVAL.as_millis() as u64,
            interval_open: false,
            scratch: TextEdit::new(""),
            freezer: None,
            items: Arc::new(Mutex::new(Vec::new())),
            watcher: None,
        }
    }
}

impl Saved {
    pub fn row(&self, id: u64) -> Option<&SavedRow> {
        self.rows.iter().find(|r| r.id == id)
    }

    fn row_mut(&mut self, id: u64) -> Option<&mut SavedRow> {
        self.rows.iter_mut().find(|r| r.id == id)
    }

    /// La ligne sélectionnée.
    pub fn selected(&self) -> Option<u64> {
        let id = self.table.selected().next()?;
        id.parse().ok().filter(|i| self.row(*i).is_some())
    }

    pub fn frozen_count(&self) -> usize {
        self.rows.iter().filter(|r| r.entry.frozen).count()
    }

    /// Recopie la liste pour le thread de rafraîchissement.
    fn sync_watch(&self) {
        let mut items = self.items.lock().unwrap_or_else(|e| e.into_inner());
        *items = self
            .rows
            .iter()
            .map(|r| WatchItem {
                id: r.id,
                entry: r.entry.clone(),
                value: r.value.clone(),
                flash: r.flash.clone(),
                resolved: r.resolved.clone(),
            })
            .collect();
    }

    fn push(&mut self, entry: TableEntry) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.rows.push(SavedRow {
            id,
            entry,
            value: LiveText::new("—"),
            flash: Live::new(0.0),
            resolved: LiveText::new(""),
        });
        id
    }
}

/// Rafraîchit ~10 fois par seconde toutes les adresses gardées.
fn start_watcher(target: Target, items: Arc<Mutex<Vec<WatchItem>>>) -> Option<Watcher> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    std::thread::Builder::new()
        .name("crust-saved".into())
        .spawn(move || {
            let mut last: Vec<(u64, String)> = Vec::new();
            while !flag.load(Ordering::Relaxed) {
                let reads: Vec<(u64, String, LiveText, Live<f32>)> = {
                    let items = items.lock().unwrap_or_else(|e| e.into_inner());
                    items
                        .iter()
                        .map(|it| {
                            let text = read_text(&target, &it.entry, &it.resolved);
                            (it.id, text, it.value.clone(), it.flash.clone())
                        })
                        .collect()
                };
                let mut now = Vec::with_capacity(reads.len());
                for (id, text, value, flash) in reads {
                    if last.iter().any(|(a, t)| *a == id && *t != text) {
                        flash.pulse(1.0, 0.0, crate::watch::FLASH_HOLD);
                    }
                    value.set(text.as_str());
                    now.push((id, text));
                }
                last = now;
                std::thread::sleep(crate::watch::PERIOD);
            }
        })
        .ok()
        .map(|_| Watcher { stop })
}

/// Lit une entrée (en résolvant le pointeur) ; publie l'adresse résolue d'un pointeur.
fn read_text(target: &Target, entry: &TableEntry, resolved: &LiveText) -> String {
    let mem = target.memory();
    if entry.pointer.is_some() {
        match entry.location(mem) {
            Ok(a) => {
                resolved.set(format!("0x{a:X}"));
            }
            Err(_) => {
                resolved.set("chaîne rompue");
                return "—".into();
            }
        }
    }
    match entry.read(mem) {
        Ok(b) => entry.format(&b),
        Err(_) => "illisible".into(),
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

impl App {
    /// Nouveau processus : nouveau gel et nouveau rafraîchissement. Les adresses restent dans la
    /// liste mais plus rien n'est gelé (elles appartenaient peut-être à l'ancien processus).
    pub fn saved_attach(&mut self) {
        let sv = &mut self.saved;
        sv.freezer = None;
        sv.watcher = None;
        for r in &mut sv.rows {
            r.entry.frozen = false;
        }
        if let Some(t) = &self.target {
            sv.freezer = Some(FreezeManager::with_interval(
                shared_memory(t),
                Duration::from_millis(sv.interval_ms),
            ));
            sv.watcher = start_watcher(t.clone(), sv.items.clone());
        }
        sv.sync_watch();
    }

    /// Ajoute la ligne `i` des résultats aux adresses gardées (double-clic, Entrée, bouton).
    pub fn keep_result(&mut self, i: u64, tx: &mut Tx) {
        let Some(e) = self.result_at(i) else {
            return;
        };
        let addr = format_address(e.address, &self.modules.all);
        if let Some(r) = self.saved.rows.iter().find(|r| {
            r.entry.pointer.is_none() && r.entry.address == e.address && r.entry.ty == e.ty
        }) {
            let id = r.id.to_string();
            self.saved.table.reveal(id, tx);
            self.status = format!("{addr} est déjà dans les adresses gardées");
            return;
        }
        let entry = TableEntry::from_scan("Sans description", &e);
        let id = self.saved.push(entry);
        if let Some(r) = self.saved.row(id) {
            r.value.set(e.value_string());
        }
        self.saved.sync_watch();
        self.saved.table.reveal(id.to_string(), tx);
        self.status = format!("Adresse gardée : {addr} ({})", e.ty);
    }

    /// Lit tout de suite les valeurs gardées (scènes, tests), sans attendre le thread.
    pub fn saved_refresh_now(&self) {
        let Some(t) = &self.target else {
            return;
        };
        for r in &self.saved.rows {
            let text = read_text(t, &r.entry, &r.resolved);
            r.resolved.set_instant(r.resolved.get().to_string());
            r.value.set_instant(text);
        }
    }

    /// Ajoute une entrée déjà prête (scènes, tests).
    pub fn keep_entry(&mut self, entry: TableEntry) -> u64 {
        let id = self.saved.push(entry);
        self.saved.sync_watch();
        id
    }

    /// Gèle ou dégèle (case « geler », Espace).
    pub fn toggle_freeze(&mut self, id: u64, tx: &mut Tx) {
        let Some(row) = self.saved.row(id) else {
            return;
        };
        let entry = row.entry.clone();
        let Some(target) = self.target.clone() else {
            self.notify(
                tx,
                NoticeKind::Error,
                "Gel impossible",
                Some("Aucun processus attaché.".into()),
            );
            return;
        };
        if entry.frozen {
            if let Some(f) = &self.saved.freezer {
                f.unfreeze_at(&entry.freeze_target());
            }
            if let Some(r) = self.saved.row_mut(id) {
                r.entry.frozen = false;
                r.entry.frozen_value = None;
            }
            self.status = format!("Dégelée : {}", entry_label(&entry, &self.modules.all));
        } else {
            match entry.read(target.memory()) {
                Ok(bytes) => {
                    let text = entry.format(&bytes);
                    if let Some(f) = &self.saved.freezer {
                        f.freeze_at(entry.freeze_target(), bytes);
                    }
                    if let Some(r) = self.saved.row_mut(id) {
                        r.entry.frozen = true;
                        r.entry.frozen_value = Some(text.clone());
                    }
                    self.status = format!(
                        "Gelée à {text} : {}",
                        entry_label(&entry, &self.modules.all)
                    );
                }
                Err(e) => self.notify(
                    tx,
                    NoticeKind::Error,
                    "Gel impossible",
                    Some(capitalize(&e.to_string())),
                ),
            }
        }
        self.saved.sync_watch();
    }

    /// Retire une adresse (Suppr).
    pub fn remove_saved(&mut self, id: u64) {
        let Some(pos) = self.saved.rows.iter().position(|r| r.id == id) else {
            return;
        };
        let row = self.saved.rows.remove(pos);
        if row.entry.frozen {
            if let Some(f) = &self.saved.freezer {
                f.unfreeze_at(&row.entry.freeze_target());
            }
        }
        if self.saved.editing.as_ref().is_some_and(|e| e.id == id) {
            self.saved.editing = None;
        }
        self.saved.table.reset_selection();
        let next = self
            .saved
            .rows
            .get(pos)
            .or_else(|| self.saved.rows.last())
            .map(|r| r.id.to_string());
        if let Some(n) = next {
            self.saved.table.select(n);
        }
        self.saved.sync_watch();
        self.status = format!("Retirée : « {} »", row.entry.description);
    }

    /// Commence à modifier la description (F2) ou la valeur (double-clic).
    pub fn begin_edit(&mut self, id: u64, field: EditField) {
        let Some(row) = self.saved.row(id) else {
            return;
        };
        let text = match field {
            EditField::Description => row.entry.description.clone(),
            EditField::Value => {
                let v = row.value.get().to_string();
                if v == "—" || v == "illisible" {
                    String::new()
                } else {
                    v
                }
            }
        };
        let mut edit = TextEdit::new(text.clone());
        edit.set_selection(0, text.len());
        edit.focused = true;
        self.saved.table.select(id.to_string());
        self.saved.focused = true;
        self.saved.editing = Some(Editing {
            id,
            field,
            text: edit,
        });
    }

    pub fn cancel_edit(&mut self) {
        self.saved.editing = None;
    }

    /// Valide la modification en cours (Entrée).
    pub fn commit_edit(&mut self, tx: &mut Tx) {
        let Some(ed) = self.saved.editing.take() else {
            return;
        };
        let Some(entry) = self.saved.row(ed.id).map(|r| r.entry.clone()) else {
            return;
        };
        match ed.field {
            EditField::Description => {
                let d = ed.text.text.trim();
                let d = if d.is_empty() { "Sans description" } else { d };
                if let Some(r) = self.saved.row_mut(ed.id) {
                    r.entry.description = d.to_string();
                }
                self.status = format!("Renommée : « {d} »");
            }
            EditField::Value => {
                let Some(target) = self.target.clone() else {
                    return;
                };
                let input = ed.text.text.trim().to_string();
                match entry.write_input(target.memory(), &input) {
                    Ok(bytes) => {
                        let shown = entry.format(&bytes);
                        if entry.frozen {
                            if let Some(f) = &self.saved.freezer {
                                f.freeze_at(entry.freeze_target(), bytes);
                            }
                        }
                        if let Some(r) = self.saved.row_mut(ed.id) {
                            if r.entry.frozen {
                                r.entry.frozen_value = Some(shown.clone());
                            }
                            r.value.set(shown.as_str());
                        }
                        self.status =
                            format!("{} ← {shown}", entry_label(&entry, &self.modules.all));
                    }
                    Err(e) => {
                        self.notify(
                            tx,
                            NoticeKind::Error,
                            "Valeur non écrite",
                            Some(capitalize(&e.to_string())),
                        );
                        // On garde le champ ouvert pour corriger la saisie.
                        self.saved.editing = Some(ed);
                    }
                }
            }
        }
        self.saved.sync_watch();
    }

    pub fn set_freeze_interval(&mut self, ms: u64) {
        self.saved.interval_ms = ms;
        if let Some(f) = &self.saved.freezer {
            f.set_interval(Duration::from_millis(ms));
        }
        self.status = format!("Intervalle de gel : {ms} ms");
    }

    /// Les adresses gardées au format de `crust-core`.
    pub fn address_table(&self) -> AddressTable {
        AddressTable {
            entries: self.saved.rows.iter().map(|r| r.entry.clone()).collect(),
        }
    }

    /// « Enregistrer » : dialogue natif puis JSON (adresses en `module+offset`).
    pub fn ask_save_table(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Enregistrer les adresses gardées".into(),
            file_name: Some("adresses.json".into()),
            ..Default::default()
        }
        .filter("Adresses CrustEngine (JSON)", &["json"]);
        tx.save_file(options, |s: &mut App, result, tx: &mut Tx| match result {
            Ok(Some(path)) => s.save_table(&path, tx),
            Ok(None) => {}
            Err(e) => s.notify(
                tx,
                NoticeKind::Error,
                "Dialogue indisponible",
                Some(e.to_string()),
            ),
        });
    }

    pub fn save_table(&mut self, path: &Path, tx: &mut Tx) {
        match self.address_table().save(path, &self.modules.all) {
            Ok(()) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.status = format!("Adresses enregistrées dans {}", path.display());
                self.notify(
                    tx,
                    NoticeKind::Success,
                    &format!("{} adresse(s) enregistrée(s)", self.saved.rows.len()),
                    Some(name),
                );
            }
            Err(e) => self.notify(
                tx,
                NoticeKind::Error,
                "Enregistrement impossible",
                Some(capitalize(&e.to_string())),
            ),
        }
    }

    /// « Ouvrir » : dialogue natif puis chargement JSON.
    pub fn ask_load_table(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Charger des adresses gardées".into(),
            ..Default::default()
        }
        .filter("Adresses CrustEngine (JSON)", &["json"]);
        tx.open_file(options, |s: &mut App, result, tx: &mut Tx| match result {
            Ok(Some(path)) => s.load_table(&path, tx),
            Ok(None) => {}
            Err(e) => s.notify(
                tx,
                NoticeKind::Error,
                "Dialogue indisponible",
                Some(e.to_string()),
            ),
        });
    }

    /// Remplace la liste par le contenu du fichier ; les entrées gelées sont regelées à leur
    /// valeur enregistrée. Les entrées ignorées sont signalées dans une notification.
    pub fn load_table(&mut self, path: &Path, tx: &mut Tx) {
        let ps = self
            .target
            .as_ref()
            .map_or(8, |t| crust_core::pointer::pointer_size(t.arch()));
        let report = match AddressTable::load_with(path, &self.modules.all, ps) {
            Ok(r) => r,
            Err(e) => {
                self.notify(
                    tx,
                    NoticeKind::Error,
                    "Chargement impossible",
                    Some(capitalize(&e.to_string())),
                );
                return;
            }
        };
        if let Some(f) = &self.saved.freezer {
            f.clear();
        }
        self.saved.rows.clear();
        self.saved.editing = None;
        self.saved.table.reset_selection();
        let mut warnings = report.warnings;
        for mut entry in report.table.entries {
            let want = entry.frozen;
            entry.frozen = false;
            let id = self.saved.push(entry.clone());
            if !want {
                continue;
            }
            let value = entry.frozen_value.clone().unwrap_or_default();
            match (entry.encode(&value), &self.saved.freezer) {
                (Ok(bytes), Some(f)) => {
                    f.freeze_at(entry.freeze_target(), bytes);
                    if let Some(r) = self.saved.row_mut(id) {
                        r.entry.frozen = true;
                    }
                }
                (Ok(_), None) => warnings.push(format!(
                    "« {} » non gelée : aucun processus attaché",
                    entry.description
                )),
                (Err(e), _) => warnings.push(format!("« {} » non gelée : {e}", entry.description)),
            }
        }
        self.saved.sync_watch();
        let n = self.saved.rows.len();
        self.status = format!("{n} adresse(s) chargée(s) depuis {}", path.display());
        self.notify(
            tx,
            NoticeKind::Success,
            &format!("{n} adresse(s) chargée(s)"),
            path.file_name().map(|f| f.to_string_lossy().into_owned()),
        );
        if !warnings.is_empty() {
            let shown: Vec<String> = warnings.iter().take(3).cloned().collect();
            let more = warnings.len().saturating_sub(3);
            let mut body = shown.join("\n");
            if more > 0 {
                body.push_str(&format!("\n… et {more} autre(s)"));
            }
            self.notify(
                tx,
                NoticeKind::Error,
                &format!("{} entrée(s) à vérifier", warnings.len()),
                Some(body),
            );
        }
    }
}
