//! Outil « Pointeurs » : recherche de chaînes vers une adresse, filtrage après redémarrage,
//! enregistrement JSON et éditeur visuel de chaîne. Tout le travail mémoire est fait par
//! `crust-core` (`crust_core::pointer`) ; ici on prépare les options, on lance les tâches de
//! fond et on publie les valeurs live (adresse finale, valeur) sans reconstruire la vue.

use crate::app::{capitalize, human_size, thousands, App, Msg, Nav, NoticeKind};
use crate::target::Target;
use crust_core::memview::parse_location;
use crust_core::pointer::{
    filter_chains, parse_offset, pointer_size, scan_pointers, Base, Expected, PointerPath,
    PointerScanOptions, PointerScanResults, DEFAULT_MAX_DEPTH, DEFAULT_MAX_OFFSET,
};
use crust_core::process::{read_value, ModuleInfo};
use crust_core::scan::ScanControl;
use crust_core::table::TableEntry;
use crust_core::value::{parse_address, ScanType, ValueType};
use crust_core::Error;
use rune::{FileDialogOptions, Live, LiveText, TextEdit, Tx};
use rune_kit::{SortDir, TableState};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Profondeurs proposées.
pub const DEPTHS: [usize; 7] = [1, 2, 3, 4, 5, 6, 7];
/// Niveaux au plus dans l'éditeur de chaîne.
pub const MAX_LEVELS: usize = 10;
/// Emplacements live des lignes visibles du tableau (ligne `i` → emplacement `i % POOL`).
pub const POOL: usize = 96;

/// Messages des tâches de fond de l'outil.
pub enum PointerMsg {
    Scan {
        generation: u64,
        result: crust_core::Result<PointerScanResults>,
        elapsed: Duration,
    },
    Filter {
        generation: u64,
        result: crust_core::Result<Vec<PointerPath>>,
        label: String,
        elapsed: Duration,
    },
}

/// Une recherche ou un filtrage en cours.
pub struct PtrRunning {
    pub ctl: Arc<ScanControl>,
    pub progress: Live<f32>,
    pub detail: LiveText,
    pub label: String,
    pub filter: bool,
    pub cancelling: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PtrTab {
    Search,
    Editor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterMode {
    Address,
    Value,
}

/// Valeurs live d'une ligne visible du tableau des chaînes.
pub struct PtrSlot {
    pub address: LiveText,
    pub value: LiveText,
    pub flash: Live<f32>,
    item: Mutex<Option<(usize, PointerPath)>>,
}

impl PtrSlot {
    fn new() -> Self {
        PtrSlot {
            address: LiveText::new(""),
            value: LiveText::new(""),
            flash: Live::new(0.0),
            item: Mutex::new(None),
        }
    }
}

/// Valeurs live d'un niveau de l'éditeur.
#[derive(Clone)]
pub struct LevelSlot {
    /// Adresse où le pointeur est lu.
    pub at: LiveText,
    /// Pointeur lu.
    pub read: LiveText,
    /// Adresse obtenue (pointeur + décalage).
    pub next: LiveText,
    /// Erreur de ce niveau (vide sinon).
    pub error: LiveText,
}

impl LevelSlot {
    fn new() -> Self {
        LevelSlot {
            at: LiveText::new(""),
            read: LiveText::new(""),
            next: LiveText::new(""),
            error: LiveText::new(""),
        }
    }

    fn clear(&self) {
        self.at.set("");
        self.read.set("");
        self.next.set("");
        self.error.set("");
    }
}

/// Valeurs live de l'éditeur de chaîne.
#[derive(Clone)]
pub struct EditorLive {
    pub base: LiveText,
    pub base_error: LiveText,
    pub levels: Arc<Vec<LevelSlot>>,
    pub final_addr: LiveText,
    pub value: LiveText,
    pub flash: Live<f32>,
}

impl Default for EditorLive {
    fn default() -> Self {
        EditorLive {
            base: LiveText::new(""),
            base_error: LiveText::new(""),
            levels: Arc::new((0..MAX_LEVELS).map(|_| LevelSlot::new()).collect()),
            final_addr: LiveText::new("—"),
            value: LiveText::new("—"),
            flash: Live::new(0.0),
        }
    }
}

/// L'éditeur visuel : base + décalages, chacun dans son champ.
pub struct ChainEditor {
    pub base: TextEdit,
    pub offsets: Vec<TextEdit>,
    /// Décalages invalides (même ordre que `offsets`).
    pub offset_errors: Vec<bool>,
    pub base_error: Option<String>,
    /// Le chemin valide actuellement affiché.
    pub path: Option<PointerPath>,
    pub live: EditorLive,
}

impl Default for ChainEditor {
    fn default() -> Self {
        ChainEditor {
            base: TextEdit::new(""),
            offsets: Vec::new(),
            offset_errors: Vec::new(),
            base_error: None,
            path: None,
            live: EditorLive::default(),
        }
    }
}

/// Ce que lit le thread live.
struct WatchState {
    slots: Arc<Vec<PtrSlot>>,
    editor: Option<PointerPath>,
    live: EditorLive,
    ty: ValueType,
}

struct Watcher {
    stop: Arc<AtomicBool>,
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub struct Pointers {
    pub tab: PtrTab,
    pub target: TextEdit,
    pub depth: usize,
    pub depth_open: bool,
    pub max_offset: TextEdit,
    pub negative: bool,
    pub ty: ValueType,
    pub ty_open: bool,
    pub error: Option<String>,
    pub running: Option<PtrRunning>,
    pub results: Option<PointerScanResults>,
    /// Nombre de chaînes avant le dernier filtrage (pour l'affichage).
    pub before_filter: Option<usize>,
    pub last: Option<String>,
    pub table: TableState,
    pub slots: Arc<Vec<PtrSlot>>,
    pub filter_open: bool,
    pub filter_mode: FilterMode,
    pub filter_input: TextEdit,
    pub filter_error: Option<String>,
    pub editor: ChainEditor,
    watch: Arc<Mutex<WatchState>>,
    watcher: Option<Watcher>,
}

fn new_slots() -> Arc<Vec<PtrSlot>> {
    Arc::new((0..POOL).map(|_| PtrSlot::new()).collect())
}

impl Default for Pointers {
    fn default() -> Self {
        let slots = new_slots();
        let editor = ChainEditor::default();
        let watch = Arc::new(Mutex::new(WatchState {
            slots: slots.clone(),
            editor: None,
            live: editor.live.clone(),
            ty: ValueType::I32,
        }));
        Pointers {
            tab: PtrTab::Search,
            target: TextEdit::new(""),
            depth: DEFAULT_MAX_DEPTH,
            depth_open: false,
            max_offset: TextEdit::new(format!("0x{DEFAULT_MAX_OFFSET:X}")),
            negative: false,
            ty: ValueType::I32,
            ty_open: false,
            error: None,
            running: None,
            results: None,
            before_filter: None,
            last: None,
            table: TableState::new().key("ptr-table"),
            slots,
            filter_open: false,
            filter_mode: FilterMode::Address,
            filter_input: TextEdit::new(""),
            filter_error: None,
            editor,
            watch,
            watcher: None,
        }
    }
}

impl Pointers {
    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    pub fn count(&self) -> usize {
        self.results.as_ref().map_or(0, |r| r.chains.len())
    }

    pub fn chain(&self, i: usize) -> Option<&PointerPath> {
        self.results.as_ref()?.chains.get(i)
    }

    /// La ligne sélectionnée du tableau.
    pub fn selected(&self) -> Option<usize> {
        self.table
            .selected()
            .next()
            .and_then(|id| id.parse().ok())
            .filter(|i| *i < self.count())
    }

    /// L'emplacement live de la ligne `i`, lié à sa chaîne.
    pub fn bind(&self, i: usize, chain: &PointerPath) -> &PtrSlot {
        let slot = &self.slots[i % POOL];
        let mut item = slot.item.lock().unwrap_or_else(|e| e.into_inner());
        if item.as_ref().map(|(r, _)| *r) != Some(i) {
            *item = Some((i, chain.clone()));
            slot.address.set_instant("…");
            slot.value.set_instant("…");
            slot.flash.snap(0.0);
        }
        slot
    }

    fn lock_watch(&self) -> std::sync::MutexGuard<'_, WatchState> {
        self.watch.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Nouveaux résultats (ou nouvel ordre) : les emplacements live repartent de zéro.
    fn reset_slots(&mut self) {
        self.slots = new_slots();
        self.lock_watch().slots = self.slots.clone();
    }
}

fn fmt_hex(a: usize) -> String {
    format!("0x{a:X}")
}

/// Une lecture du thread live : chaînes visibles et éditeur.
fn tick(target: &Target, modules: &[ModuleInfo], ps: usize, state: &WatchState) {
    let mem = target.memory();
    for slot in state.slots.iter() {
        let item = slot.item.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let Some((_, path)) = item else { continue };
        let (addr, value) = match path.resolve_address(mem, modules, ps) {
            Ok(a) => (
                fmt_hex(a),
                read_value(mem, a, state.ty).map_or("illisible".into(), |v| v.to_string()),
            ),
            Err(_) => ("chaîne rompue".to_string(), "—".to_string()),
        };
        let old = slot.value.get().to_string();
        if old != value && old != "…" && old != "—" && !old.is_empty() {
            slot.flash.pulse(1.0, 0.0, crate::watch::FLASH_HOLD);
        }
        slot.address.set(addr.as_str());
        slot.value.set(value.as_str());
    }
    let live = &state.live;
    let Some(path) = &state.editor else {
        return;
    };
    let r = path.resolve(mem, modules, ps);
    match (r.base, &r.error) {
        (Some(b), _) => {
            live.base.set(fmt_hex(b));
            live.base_error.set("");
        }
        (None, Some(e)) => {
            live.base.set("");
            live.base_error.set(capitalize(&e.message));
        }
        (None, None) => {}
    }
    for (k, slot) in live.levels.iter().enumerate() {
        match r.steps.get(k) {
            Some(st) => {
                slot.at.set(fmt_hex(st.at));
                slot.read.set(st.read.map_or("??".into(), fmt_hex));
                slot.next.set(st.next.map_or("—".into(), fmt_hex));
                let err = match &r.error {
                    Some(e) if e.level == k + 1 => capitalize(&e.message),
                    _ => String::new(),
                };
                slot.error.set(err);
            }
            None => slot.clear(),
        }
    }
    match r.result() {
        Ok(a) => {
            live.final_addr.set(fmt_hex(a));
            let v = read_value(mem, a, state.ty).map_or("illisible".into(), |v| v.to_string());
            let old = live.value.get().to_string();
            if old != v && old != "—" && old != "illisible" {
                live.flash.pulse(1.0, 0.0, crate::watch::FLASH_HOLD);
            }
            live.value.set(v.as_str());
        }
        Err(_) => {
            live.final_addr.set("—");
            live.value.set("—");
        }
    }
}

/// Thread live (~10 fois par seconde) ; relit les modules de temps en temps.
fn start_watcher(target: Target, watch: Arc<Mutex<WatchState>>) -> Option<Watcher> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let ps = pointer_size(target.arch());
    std::thread::Builder::new()
        .name("crust-pointers".into())
        .spawn(move || {
            let mut modules = target.modules().unwrap_or_default();
            let mut n = 0u32;
            while !flag.load(Ordering::Relaxed) {
                n += 1;
                if n.is_multiple_of(30) {
                    if let Ok(m) = target.modules() {
                        modules = m;
                    }
                }
                let snapshot = {
                    let w = watch.lock().unwrap_or_else(|e| e.into_inner());
                    WatchState {
                        slots: w.slots.clone(),
                        editor: w.editor.clone(),
                        live: w.live.clone(),
                        ty: w.ty,
                    }
                };
                tick(&target, &modules, ps, &snapshot);
                std::thread::sleep(crate::watch::PERIOD);
            }
        })
        .ok()
        .map(|_| Watcher { stop })
}

/// Publie l'avancement dans les valeurs live de la barre de progression.
fn publish(ctl: &ScanControl, filter: bool, progress: &Live<f32>, detail: &LiveText) {
    let f = ctl.fraction();
    progress.set(f);
    let (done, total) = (ctl.done(), ctl.total());
    if total == 0 {
        return;
    }
    let pct = (f * 100.0).floor() as u32;
    detail.set(if filter {
        format!(
            "{pct} % · {} sur {} chaînes",
            thousands(done as usize),
            thousands(total as usize)
        )
    } else {
        format!(
            "{pct} % · {} sur {}",
            human_size(done as usize),
            human_size(total as usize)
        )
    });
}

pub fn chains_label(n: usize) -> String {
    match n {
        0 => "Aucune chaîne".into(),
        1 => "1 chaîne".into(),
        n => format!("{} chaînes", thousands(n)),
    }
}

impl App {
    fn pointer_size(&self) -> usize {
        self.target.as_ref().map_or(8, |t| pointer_size(t.arch()))
    }

    /// Nouveau processus (ou détachement) : le thread live suit la nouvelle cible. Les résultats
    /// restent : c'est ce qui permet de filtrer après un redémarrage du programme.
    pub fn pointers_attach(&mut self) {
        let p = &mut self.pointers;
        p.watcher = None;
        if let Some(r) = &mut p.running {
            r.ctl.cancel();
        }
        p.running = None;
        p.reset_slots();
        if let Some(t) = &self.target {
            self.pointers.watcher = start_watcher(t.clone(), self.pointers.watch.clone());
        }
    }

    /// Clic droit « Rechercher les pointeurs » : ouvre l'outil avec l'adresse cible remplie.
    pub fn pointers_search_from(&mut self, address: usize) {
        self.nav = Nav::Pointers;
        let p = &mut self.pointers;
        p.tab = PtrTab::Search;
        p.target = TextEdit::new(fmt_hex(address));
        p.error = None;
        self.status = format!(
            "Recherche de pointeurs vers {} : lancez-la",
            fmt_hex(address)
        );
    }

    fn pointer_options(&self) -> Result<(usize, PointerScanOptions), String> {
        let p = &self.pointers;
        let text = p.target.text.trim();
        if text.is_empty() {
            return Err("Saisissez l'adresse cible (par ex. celle de la vie)".into());
        }
        let target =
            parse_location(text, &self.modules.all).map_err(|e| capitalize(&e.to_string()))?;
        let max_offset = parse_address(&p.max_offset.text)
            .map_err(|_| "Décalage maximal invalide : nombre hexadécimal, par ex. 0x1000")?;
        if max_offset == 0 {
            return Err("Le décalage maximal doit être supérieur à 0".into());
        }
        Ok((
            target,
            PointerScanOptions {
                max_depth: p.depth,
                max_offset,
                negative_offsets: p.negative,
                pointer_size: self.pointer_size(),
                ..PointerScanOptions::default()
            },
        ))
    }

    fn spawn_pointer_task(
        &mut self,
        tx: &mut Tx,
        label: String,
        filter: bool,
        work: impl FnOnce(&ScanControl) -> PointerMsg + Send + 'static,
    ) {
        let ctl = ScanControl::new();
        let progress = Live::new(0.0);
        let detail = LiveText::new("Préparation…");
        self.pointers.running = Some(PtrRunning {
            ctl: ctl.clone(),
            progress: progress.clone(),
            detail: detail.clone(),
            label,
            filter,
            cancelling: false,
        });
        let msg_tx = self.tx.clone();
        let waker = self.waker.clone();
        let spawned = std::thread::Builder::new()
            .name("crust-ptrscan".into())
            .spawn(move || {
                let done = AtomicBool::new(false);
                let msg = std::thread::scope(|scope| {
                    scope.spawn(|| {
                        while !done.load(Ordering::Relaxed) {
                            publish(&ctl, filter, &progress, &detail);
                            std::thread::sleep(Duration::from_millis(40));
                        }
                    });
                    let m = work(&ctl);
                    done.store(true, Ordering::Relaxed);
                    m
                });
                publish(&ctl, filter, &progress, &detail);
                let _ = msg_tx.send(Msg::Pointer(msg));
                if let Some(w) = waker {
                    w();
                }
            });
        if let Err(e) = spawned {
            self.pointers.running = None;
            self.notify(
                tx,
                NoticeKind::Error,
                "Tâche impossible",
                Some(format!("impossible de lancer le thread : {e}")),
            );
        }
    }

    /// « Rechercher » : lance la recherche de chaînes dans un thread de fond.
    pub fn start_pointer_scan(&mut self, tx: &mut Tx) {
        if self.pointers.is_running() {
            return;
        }
        let Some(target) = self.target.clone() else {
            return;
        };
        let (address, opts) = match self.pointer_options() {
            Ok(o) => o,
            Err(e) => {
                self.pointers.error = Some(e);
                return;
            }
        };
        self.pointers.error = None;
        self.pointers.depth_open = false;
        let generation = self.generation;
        let label = format!("vers {}", fmt_hex(address));
        self.status = format!("Recherche de pointeurs {label}…");
        self.spawn_pointer_task(tx, label, false, move |ctl| {
            let started = Instant::now();
            let result = target.modules().and_then(|modules| {
                scan_pointers(target.memory(), &modules, address, &opts, ctl).map(|mut r| {
                    r.process = target.name().to_string();
                    r
                })
            });
            PointerMsg::Scan {
                generation,
                result,
                elapsed: started.elapsed(),
            }
        });
    }

    /// « Filtrer » : garde les chaînes qui mènent encore à l'adresse ou à la valeur attendue.
    pub fn start_pointer_filter(&mut self, tx: &mut Tx) {
        if self.pointers.is_running() {
            return;
        }
        let (Some(target), Some(results)) = (self.target.clone(), self.pointers.results.as_ref())
        else {
            return;
        };
        let chains = results.chains.clone();
        let p = &self.pointers;
        let input = p.filter_input.text.trim().to_string();
        if input.is_empty() {
            self.pointers.filter_error = Some(match p.filter_mode {
                FilterMode::Address => "Saisissez la nouvelle adresse de la valeur".into(),
                FilterMode::Value => "Saisissez la valeur attendue".into(),
            });
            return;
        }
        let (expected, label) = match p.filter_mode {
            FilterMode::Address => match parse_location(&input, &self.modules.all) {
                Ok(a) => (Expected::Address(a), format!("adresse {}", fmt_hex(a))),
                Err(e) => {
                    self.pointers.filter_error = Some(capitalize(&e.to_string()));
                    return;
                }
            },
            FilterMode::Value => match ScanType::Num(p.ty).encode(&input) {
                Ok(b) => (Expected::Bytes(b), format!("valeur {input} ({})", p.ty)),
                Err(e) => {
                    self.pointers.filter_error = Some(capitalize(&e.to_string()));
                    return;
                }
            },
        };
        self.pointers.filter_error = None;
        let ps = self.pointer_size();
        let generation = self.generation;
        self.status = format!("Filtrage des chaînes : {label}…");
        self.spawn_pointer_task(tx, label.clone(), true, move |ctl| {
            let started = Instant::now();
            let result = target.modules().and_then(|modules| {
                filter_chains(&chains, target.memory(), &modules, ps, &expected, ctl)
            });
            PointerMsg::Filter {
                generation,
                result,
                label,
                elapsed: started.elapsed(),
            }
        });
    }

    pub fn cancel_pointer_task(&mut self) {
        if let Some(r) = &mut self.pointers.running {
            r.ctl.cancel();
            r.cancelling = true;
            self.status = "Annulation…".into();
        }
    }

    /// Résultat d'une tâche de fond (reçu dans `poll`).
    pub fn pointer_msg(&mut self, msg: PointerMsg, tx: &mut Tx) {
        match msg {
            PointerMsg::Scan {
                generation,
                result,
                elapsed,
            } => {
                if generation != self.generation {
                    return;
                }
                self.pointers.running = None;
                match result {
                    Ok(r) => {
                        let n = r.chains.len();
                        let summary = format!(
                            "{} en {}{}",
                            chains_label(n),
                            crate::scanner::human_duration(elapsed),
                            if r.truncated {
                                " (limite atteinte)"
                            } else {
                                ""
                            }
                        );
                        self.set_pointer_results(Some(r));
                        self.pointers.before_filter = None;
                        self.pointers.last = Some(summary.clone());
                        self.status = format!("Recherche de pointeurs : {summary}");
                        self.notify(tx, NoticeKind::Success, &chains_label(n), Some(summary));
                    }
                    Err(e) => self.pointer_task_failed(tx, e, "Recherche"),
                }
            }
            PointerMsg::Filter {
                generation,
                result,
                label,
                elapsed,
            } => {
                if generation != self.generation {
                    return;
                }
                self.pointers.running = None;
                match result {
                    Ok(kept) => {
                        let before = self.pointers.count();
                        let n = kept.len();
                        if let Some(r) = &mut self.pointers.results {
                            r.chains = kept;
                        }
                        let r = self.pointers.results.take();
                        self.set_pointer_results(r);
                        self.pointers.before_filter = Some(before);
                        let summary = format!(
                            "{} gardée(s) sur {} · {label} · {}",
                            thousands(n),
                            thousands(before),
                            crate::scanner::human_duration(elapsed)
                        );
                        self.pointers.last = Some(summary.clone());
                        self.status = format!("Filtrage : {summary}");
                        self.notify(
                            tx,
                            if n > 0 {
                                NoticeKind::Success
                            } else {
                                NoticeKind::Info
                            },
                            &format!("{} après filtrage", chains_label(n)),
                            Some(summary),
                        );
                    }
                    Err(e) => self.pointer_task_failed(tx, e, "Filtrage"),
                }
            }
        }
    }

    fn pointer_task_failed(&mut self, tx: &mut Tx, e: Error, what: &str) {
        match e {
            Error::Cancelled => {
                let title = if what == "Recherche" {
                    "Recherche annulée".to_string()
                } else {
                    format!("{what} annulé")
                };
                self.status = title.clone();
                self.notify(
                    tx,
                    NoticeKind::Info,
                    &title,
                    Some("Les chaînes précédentes sont conservées.".into()),
                );
            }
            e => {
                self.status = format!("{what} impossible");
                self.notify(
                    tx,
                    NoticeKind::Error,
                    &format!("{what} impossible"),
                    Some(capitalize(&e.to_string())),
                );
            }
        }
    }

    /// Remplace les résultats affichés (recherche, filtrage, chargement).
    pub fn set_pointer_results(&mut self, r: Option<PointerScanResults>) {
        let p = &mut self.pointers;
        p.results = r;
        p.table.reset_selection();
        if p.count() > 0 {
            p.table.select("0");
        }
        p.reset_slots();
    }

    /// Tri par profondeur (en-tête du tableau).
    pub fn sort_pointer_results(&mut self) {
        let dir = self
            .pointers
            .table
            .sort()
            .map_or(SortDir::Ascending, |(_, d)| d);
        if let Some(r) = &mut self.pointers.results {
            r.chains.sort_by(|a, b| {
                dir.apply((a.depth(), &a.base, &a.offsets).cmp(&(b.depth(), &b.base, &b.offsets)))
            });
        }
        self.pointers.reset_slots();
    }

    /// Change le type de la valeur affichée (et utilisée par « Garder » et le filtrage).
    pub fn set_pointer_type(&mut self, ty: ValueType) {
        self.pointers.ty = ty;
        self.pointers.lock_watch().ty = ty;
    }

    /// Ajoute une chaîne aux adresses gardées. Renvoie l'identifiant de la ligne.
    pub fn keep_pointer(&mut self, path: &PointerPath, tx: &mut Tx) -> Option<u64> {
        let ps = self.pointer_size();
        let ty = self.pointers.ty;
        if let Some(r) = self
            .saved
            .rows
            .iter()
            .find(|r| r.entry.pointer.as_ref().is_some_and(|p| p.path == *path))
        {
            let id = r.id;
            self.saved.table.reveal(id.to_string(), tx);
            self.status = format!("{} est déjà dans les adresses gardées", path.short());
            return Some(id);
        }
        match path.bind(&self.modules.all, ps) {
            Ok(bound) => {
                let mut entry =
                    TableEntry::pointer("Pointeur", bound, ScanType::Num(ty), ty.size());
                if let Some(t) = &self.target {
                    entry.address = entry.location(t.memory()).unwrap_or(0);
                }
                let id = self.keep_entry(entry);
                self.saved_refresh_now();
                self.saved.table.reveal(id.to_string(), tx);
                self.status = format!("Pointeur gardé : {} ({ty})", path.short());
                Some(id)
            }
            Err(e) => {
                self.notify(
                    tx,
                    NoticeKind::Error,
                    "Pointeur non gardé",
                    Some(capitalize(&e.to_string())),
                );
                None
            }
        }
    }

    pub fn keep_selected_pointer(&mut self, tx: &mut Tx) {
        if let Some(path) = self
            .pointers
            .selected()
            .and_then(|i| self.pointers.chain(i))
            .cloned()
        {
            self.keep_pointer(&path, tx);
        }
    }

    // ---- enregistrement -------------------------------------------------------------------

    pub fn ask_save_pointers(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Enregistrer les chaînes de pointeurs".into(),
            file_name: Some("pointeurs.json".into()),
            ..Default::default()
        }
        .filter("Pointeurs CrustEngine (JSON)", &["json"]);
        tx.save_file(options, |s: &mut App, result, tx: &mut Tx| match result {
            Ok(Some(path)) => s.save_pointers(&path, tx),
            Ok(None) => {}
            Err(e) => s.notify(
                tx,
                NoticeKind::Error,
                "Dialogue indisponible",
                Some(e.to_string()),
            ),
        });
    }

    pub fn save_pointers(&mut self, path: &Path, tx: &mut Tx) {
        let Some(r) = &self.pointers.results else {
            return;
        };
        let n = r.chains.len();
        match r.save(path) {
            Ok(()) => {
                self.status = format!("Chaînes enregistrées dans {}", path.display());
                self.notify(
                    tx,
                    NoticeKind::Success,
                    &format!("{} enregistrée(s)", chains_label(n)),
                    path.file_name().map(|f| f.to_string_lossy().into_owned()),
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

    pub fn ask_load_pointers(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Charger des chaînes de pointeurs".into(),
            ..Default::default()
        }
        .filter("Pointeurs CrustEngine (JSON)", &["json"]);
        tx.open_file(options, |s: &mut App, result, tx: &mut Tx| match result {
            Ok(Some(path)) => s.load_pointers(&path, tx),
            Ok(None) => {}
            Err(e) => s.notify(
                tx,
                NoticeKind::Error,
                "Dialogue indisponible",
                Some(e.to_string()),
            ),
        });
    }

    pub fn load_pointers(&mut self, path: &Path, tx: &mut Tx) {
        match PointerScanResults::load(path) {
            Ok(r) => {
                let n = r.chains.len();
                let from = if r.process.is_empty() {
                    String::new()
                } else {
                    format!(" (recherche faite dans {})", r.process)
                };
                self.pointers.tab = PtrTab::Search;
                self.pointers.target = TextEdit::new(fmt_hex(r.target));
                self.set_pointer_results(Some(r));
                self.pointers.before_filter = None;
                self.pointers.filter_open = true;
                self.pointers.last = Some(format!("{} chargée(s){from}", chains_label(n)));
                self.status = format!("{} chargée(s) depuis {}", chains_label(n), path.display());
                self.notify(
                    tx,
                    NoticeKind::Success,
                    &format!("{} chargée(s)", chains_label(n)),
                    Some("Filtrez-les par la nouvelle adresse ou la valeur attendue.".into()),
                );
            }
            Err(e) => self.notify(
                tx,
                NoticeKind::Error,
                "Chargement impossible",
                Some(capitalize(&e.to_string())),
            ),
        }
    }

    // ---- éditeur de chaîne ----------------------------------------------------------------

    /// Ouvre une chaîne dans l'éditeur.
    pub fn editor_load(&mut self, path: &PointerPath) {
        let ed = &mut self.pointers.editor;
        ed.base = TextEdit::new(base_text(&path.base));
        ed.offsets = path
            .offsets
            .iter()
            .map(|o| TextEdit::new(offset_text(*o)))
            .collect();
        self.pointers.tab = PtrTab::Editor;
        self.editor_sync();
    }

    pub fn editor_add_level(&mut self) {
        let ed = &mut self.pointers.editor;
        if ed.offsets.len() < MAX_LEVELS {
            let mut e = TextEdit::new("0");
            e.focused = true;
            e.set_selection(0, 1);
            ed.offsets.push(e);
        }
        self.editor_sync();
    }

    pub fn editor_remove_level(&mut self, i: usize) {
        let ed = &mut self.pointers.editor;
        if i < ed.offsets.len() {
            ed.offsets.remove(i);
        }
        self.editor_sync();
    }

    /// Relit les champs de l'éditeur (après chaque modification). Un chemin complet collé dans
    /// la base (`"jeu.exe"+0x10 -> +8`) est réparti dans les champs.
    pub fn editor_sync(&mut self) {
        let ed = &mut self.pointers.editor;
        let base_txt = ed.base.text.trim().to_string();
        if (base_txt.contains("->") || base_txt.contains('→')) && ed.offsets.is_empty() {
            if let Ok(p) = PointerPath::parse(&base_txt) {
                ed.base = TextEdit::new(base_text(&p.base));
                ed.offsets = p
                    .offsets
                    .iter()
                    .take(MAX_LEVELS)
                    .map(|o| TextEdit::new(offset_text(*o)))
                    .collect();
            }
        }
        ed.offset_errors = ed
            .offsets
            .iter()
            .map(|o| parse_offset(&o.text).is_err())
            .collect();
        let base = if ed.base.text.trim().is_empty() {
            Err("Saisissez la base : test-target.exe+0x1234 ou une adresse".to_string())
        } else {
            PointerPath::parse(ed.base.text.trim())
                .map(|p| p.base)
                .map_err(|e| capitalize(&e.to_string()))
        };
        ed.base_error = base.as_ref().err().cloned();
        let offsets: Option<Vec<i64>> = ed
            .offsets
            .iter()
            .map(|o| parse_offset(&o.text).ok())
            .collect();
        ed.path = match (base, offsets) {
            (Ok(b), Some(o)) => Some(PointerPath::new(b, o)),
            _ => None,
        };
        let path = ed.path.clone();
        if path.is_none() {
            let live = &ed.live;
            live.base.set("");
            live.base_error.set("");
            for l in live.levels.iter() {
                l.clear();
            }
            live.final_addr.set("—");
            live.value.set("—");
        }
        self.pointers.lock_watch().editor = path;
    }

    pub fn editor_keep(&mut self, tx: &mut Tx) {
        if let Some(p) = self.pointers.editor.path.clone() {
            self.keep_pointer(&p, tx);
        }
    }

    /// Lit tout de suite chaînes visibles et éditeur (scènes, tests), sans attendre le thread.
    pub fn pointers_refresh_now(&self) {
        let Some(t) = &self.target else {
            return;
        };
        let w = self.pointers.lock_watch();
        tick(t, &self.modules.all, self.pointer_size(), &w);
        // Pas d'animation sur une première lecture.
        for s in w.slots.iter() {
            s.address.set_instant(s.address.get().to_string());
            s.value.set_instant(s.value.get().to_string());
        }
    }
}

fn base_text(b: &Base) -> String {
    match b {
        Base::Module { name, offset } => format!("{name}+0x{offset:X}"),
        Base::Absolute(a) => format!("0x{a:X}"),
    }
}

fn offset_text(o: i64) -> String {
    if o < 0 {
        format!("-{:X}", o.unsigned_abs())
    } else {
        format!("{o:X}")
    }
}

// ---- scènes -------------------------------------------------------------------------------

/// Recherche faite tout de suite (sans thread) sur la fausse mémoire.
fn scan_now(s: &mut App) {
    s.nav = Nav::Pointers;
    s.pointers.target = TextEdit::new(fmt_hex(crate::demo::HEALTH_ADDR));
    let Some(t) = s.target.clone() else { return };
    let opts = PointerScanOptions {
        max_depth: s.pointers.depth,
        ..Default::default()
    };
    if let Ok(mut r) = scan_pointers(
        t.memory(),
        &s.modules.all,
        crate::demo::HEALTH_ADDR,
        &opts,
        &ScanControl::new(),
    ) {
        r.process = t.name().to_string();
        let n = r.chains.len();
        s.set_pointer_results(Some(r));
        s.pointers.last = Some(format!("{} en 0,41 s", chains_label(n)));
    }
}

/// La vraie chaîne du faux test-target (`GAME` → Game → Player → vie).
pub fn demo_chain() -> PointerPath {
    PointerPath::new(
        Base::Module {
            name: "test-target.exe".into(),
            offset: crate::demo::GAME_STATIC_OFFSET,
        },
        vec![0, 0x18, 0],
    )
}

fn select_chain(s: &mut App, chain: &PointerPath) {
    if let Some(i) = s
        .pointers
        .results
        .as_ref()
        .and_then(|r| r.chains.iter().position(|c| c == chain))
    {
        s.pointers.table.reset_selection();
        s.pointers.table.select(i.to_string());
    }
}

pub fn scene_results(s: &mut App) {
    crate::scenes::attach_demo(s);
    scan_now(s);
    select_chain(s, &demo_chain());
    s.status = format!(
        "Recherche de pointeurs : {} en 0,41 s",
        chains_label(s.pointers.count()).to_lowercase()
    );
    s.pointers_refresh_now();
}

pub fn scene_results_light(s: &mut App) {
    scene_results(s);
    s.theme = crate::theme::ThemeChoice::Light;
}

pub fn scene_running(s: &mut App) {
    crate::scenes::attach_demo(s);
    s.nav = Nav::Pointers;
    s.pointers.target = TextEdit::new(fmt_hex(crate::demo::HEALTH_ADDR));
    s.pointers.running = Some(PtrRunning {
        ctl: ScanControl::new(),
        progress: Live::new(0.64),
        detail: LiveText::new("64 % · 5,4 Mio sur 8,5 Mio"),
        label: format!("vers {}", fmt_hex(crate::demo::HEALTH_ADDR)),
        filter: false,
        cancelling: false,
    });
    s.status = format!(
        "Recherche de pointeurs vers {}…",
        fmt_hex(crate::demo::HEALTH_ADDR)
    );
}

pub fn scene_filter(s: &mut App) {
    scene_results(s);
    if let Some(t) = s.target.clone() {
        let _ = crate::demo::simulate_restart(t.memory());
    }
    let before = s.pointers.count();
    let kept: Vec<PointerPath> = s
        .pointers
        .results
        .as_ref()
        .map(|r| {
            r.chains
                .iter()
                .filter(|c| **c == demo_chain())
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    if let Some(r) = &mut s.pointers.results {
        r.chains = kept;
    }
    let r = s.pointers.results.take();
    s.set_pointer_results(r);
    s.pointers.before_filter = Some(before);
    s.pointers.filter_open = true;
    s.pointers.filter_mode = FilterMode::Value;
    s.pointers.filter_input = TextEdit::new("100");
    s.pointers.last = Some(format!(
        "1 gardée(s) sur {before} · valeur 100 (i32) · 3 ms"
    ));
    s.status = format!("Filtrage : 1 gardée(s) sur {before}");
    s.pointers_refresh_now();
}

pub fn scene_editor(s: &mut App) {
    crate::scenes::attach_demo(s);
    s.nav = Nav::Pointers;
    s.editor_load(&demo_chain());
    s.status = format!("Éditeur : {}", demo_chain().short());
    s.pointers_refresh_now();
}

pub fn scene_saved(s: &mut App) {
    scene_results(s);
    let mut tx = Tx::default();
    if let Some(id) = s.keep_pointer(&demo_chain(), &mut tx) {
        if let Some(r) = s.saved.rows.iter_mut().find(|r| r.id == id) {
            r.entry.description = "Vie (pointeur)".into();
        }
        s.toggle_freeze(id, &mut tx);
    }
    s.keep_entry(TableEntry::numeric(
        "Vie (adresse du tas)",
        crate::demo::HEALTH_ADDR,
        ValueType::I32,
    ));
    s.set_pointer_type(ValueType::F32);
    if let Some(id) = s.keep_pointer(
        &PointerPath::new(demo_chain().base, vec![0, 0x20, 0]),
        &mut tx,
    ) {
        if let Some(r) = s.saved.rows.iter_mut().find(|r| r.id == id) {
            r.entry.description = "Vitesse (pointeur)".into();
        }
    }
    s.set_pointer_type(ValueType::I32);
    s.bottom_h = 236.0;
    s.saved.table.reset_selection();
    s.saved.table.select("1");
    s.saved_refresh_now();
    s.status = "Pointeur gardé et gelé : test-target.exe+0x22A40 → 0 → 18 → 0".into();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;
    use rune::{Env, Runtime};

    fn runtime(scene: fn(&mut App)) -> Runtime<App> {
        let mut s = App::new(crate::target::Source::Demo);
        scene(&mut s);
        let mut rt = Runtime::new(s, crate::views::view, (1280.0, 800.0), Env::new(true, 1.0));
        rt.poll = Some(crate::poll);
        rt.on_key = Some(crate::on_key);
        rt.frame(0.0);
        rt
    }

    fn click(rt: &mut Runtime<App>, key: &str) {
        let (x, y) = rt
            .find(key)
            .unwrap_or_else(|| panic!("élément introuvable : {key}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
    }

    fn wait_until(rt: &mut Runtime<App>, done: impl Fn(&App) -> bool) {
        for _ in 0..4000 {
            rt.frame(1.0 / 60.0);
            if done(&rt.state) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("délai dépassé");
    }

    fn read_i32(rt: &Runtime<App>, addr: usize) -> i32 {
        let t = rt.state.target.clone().unwrap_or_else(|| panic!("cible"));
        match read_value(t.memory(), addr, ValueType::I32) {
            Ok(crust_core::value::Value::I32(v)) => v,
            other => panic!("lecture : {other:?}"),
        }
    }

    fn poke_i32(rt: &Runtime<App>, addr: usize, v: i32) {
        let t = rt.state.target.clone().unwrap_or_else(|| panic!("cible"));
        t.memory()
            .write(addr, &v.to_le_bytes())
            .unwrap_or_else(|e| panic!("{e}"));
    }

    fn attached(s: &mut App) {
        crate::scenes::attach_demo(s);
        s.pointers_attach();
        s.nav = Nav::Pointers;
    }

    #[test]
    fn search_results_keep_and_freeze_follows_the_restart() {
        let mut rt = runtime(attached);
        assert!(rt.find("ptr-empty").is_some());
        // Sans adresse : erreur dans le formulaire.
        click(&mut rt, "ptr-start");
        assert!(rt.state.pointers.error.is_some());
        rt.update(|s, _| s.pointers.target = TextEdit::new(fmt_hex(demo::HEALTH_ADDR)));
        click(&mut rt, "ptr-start");
        assert!(rt.state.pointers.is_running());
        assert!(rt.find("ptr-progress-track").is_some());
        wait_until(&mut rt, |s| !s.pointers.is_running());
        let chains = rt
            .state
            .pointers
            .results
            .clone()
            .unwrap_or_else(|| panic!("résultats"))
            .chains;
        assert!(chains.contains(&demo_chain()), "{chains:?}");
        assert!(chains.windows(2).all(|w| w[0].depth() <= w[1].depth()));
        assert!(rt.find("ptr-table").is_some());
        // Valeurs live des lignes visibles.
        rt.state.pointers_refresh_now();
        let i = chains.iter().position(|c| *c == demo_chain()).unwrap_or(0);
        assert_eq!(
            rt.state.pointers.slots[i % POOL].value.get().as_ref(),
            "100"
        );
        // Tri par profondeur décroissante puis retour.
        rt.update(|s, _| {
            s.pointers.table.set_sort("depth", SortDir::Descending);
            s.sort_pointer_results();
        });
        assert!(rt.state.pointers.chain(0).map(|c| c.depth()) >= Some(3));
        rt.update(|s, _| {
            s.pointers.table.set_sort("depth", SortDir::Ascending);
            s.sort_pointer_results();
        });
        // « Garder » la vraie chaîne, puis la geler.
        rt.update(|s, _| select_chain(s, &demo_chain()));
        rt.frame(1.0 / 60.0);
        click(&mut rt, "ptr-keep");
        assert_eq!(rt.state.saved.rows.len(), 1);
        let id = rt.state.saved.rows[0].id;
        assert!(rt.state.saved.rows[0].entry.pointer.is_some());
        assert_eq!(rt.state.saved.rows[0].value.get().as_ref(), "100");
        // Garder deux fois ne duplique pas.
        click(&mut rt, "ptr-keep");
        assert_eq!(rt.state.saved.rows.len(), 1);
        click(&mut rt, &format!("freeze-{id}"));
        assert!(rt.state.saved.rows[0].entry.frozen);
        poke_i32(&rt, demo::HEALTH_ADDR, 50);
        std::thread::sleep(Duration::from_millis(350));
        assert_eq!(
            read_i32(&rt, demo::HEALTH_ADDR),
            100,
            "le gel réécrit la vie"
        );
        // Le joueur change de place : le gel suit la chaîne.
        let t = rt.state.target.clone().unwrap_or_else(|| panic!("cible"));
        demo::simulate_restart(t.memory()).unwrap_or_else(|e| panic!("{e}"));
        poke_i32(&rt, demo::HEALTH2_ADDR, 42);
        std::thread::sleep(Duration::from_millis(350));
        assert_eq!(
            read_i32(&rt, demo::HEALTH2_ADDR),
            100,
            "le gel suit le pointeur"
        );
        assert_eq!(
            read_i32(&rt, demo::HEALTH_ADDR),
            0,
            "l'ancienne adresse n'est plus écrite"
        );
        assert!(rt.find(&format!("saved-ptr-{id}")).is_some());
        click(&mut rt, &format!("freeze-{id}"));
        assert!(!rt.state.saved.rows[0].entry.frozen);
    }

    #[test]
    fn cancelling_a_search_keeps_previous_results() {
        let mut rt = runtime(|s| {
            attached(s);
            s.pointers.target = TextEdit::new(fmt_hex(demo::HEALTH_ADDR));
        });
        rt.update(|s, tx| {
            s.start_pointer_scan(tx);
            s.cancel_pointer_task();
        });
        wait_until(&mut rt, |s| !s.pointers.is_running());
        assert!(rt.state.pointers.results.is_none());
        assert!(rt
            .state
            .notices
            .iter()
            .any(|n| n.title == "Recherche annulée"));
        // Échap annule aussi.
        rt.update(|s, tx| s.start_pointer_scan(tx));
        rt.key(rune::KeyEvent {
            key: rune::Key::Escape,
            mods: rune::Mods::default(),
        });
        wait_until(&mut rt, |s| !s.pointers.is_running());
        // On peut relancer.
        rt.update(|s, tx| s.start_pointer_scan(tx));
        wait_until(&mut rt, |s| !s.pointers.is_running());
        assert!(rt.state.pointers.count() > 0);
    }

    #[test]
    fn filter_after_restart_by_value_and_address() {
        let mut rt = runtime(scene_results);
        let before = rt.state.pointers.count();
        assert!(before > 1);
        // Enregistrer les chaînes, puis « redémarrer » le jeu et les recharger.
        let path = std::env::temp_dir().join(format!("crust-ptr-gui-{}.json", std::process::id()));
        click(&mut rt, "ptr-save");
        rt.resolve_file_dialog(Some(path.clone()))
            .unwrap_or_else(|e| panic!("{e}"));
        rt.frame(1.0 / 60.0);
        assert!(path.exists());
        let t = rt.state.target.clone().unwrap_or_else(|| panic!("cible"));
        demo::simulate_restart(t.memory()).unwrap_or_else(|e| panic!("{e}"));
        rt.update(|s, _| s.set_pointer_results(None));
        click(&mut rt, "ptr-load");
        rt.resolve_file_dialog(Some(path.clone()))
            .unwrap_or_else(|e| panic!("{e}"));
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.pointers.count(), before);
        assert!(rt.state.pointers.filter_open);
        assert!(rt.find("ptr-filter-bar").is_some());
        // Valeur attendue vide : erreur ; puis 100.
        rt.update(|s, _| s.pointers.filter_mode = FilterMode::Value);
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
        }
        click(&mut rt, "ptr-filter-go");
        assert!(rt.state.pointers.filter_error.is_some());
        rt.update(|s, _| s.pointers.filter_input = TextEdit::new("100"));
        click(&mut rt, "ptr-filter-go");
        wait_until(&mut rt, |s| !s.pointers.is_running());
        let kept = rt
            .state
            .pointers
            .results
            .clone()
            .unwrap_or_else(|| panic!("résultats"))
            .chains;
        assert_eq!(kept, vec![demo_chain()]);
        assert_eq!(rt.state.pointers.before_filter, Some(before));
        // Par adresse : la nouvelle vie.
        rt.update(|s, tx| {
            s.pointers.filter_mode = FilterMode::Address;
            s.pointers.filter_input = TextEdit::new(fmt_hex(demo::HEALTH2_ADDR));
            s.start_pointer_filter(tx);
        });
        wait_until(&mut rt, |s| !s.pointers.is_running());
        assert_eq!(rt.state.pointers.count(), 1);
        // Une adresse qui ne correspond à rien : plus aucune chaîne, l'état vide le dit.
        rt.update(|s, tx| {
            s.pointers.filter_input = TextEdit::new("0x10");
            s.start_pointer_filter(tx);
        });
        wait_until(&mut rt, |s| !s.pointers.is_running());
        assert_eq!(rt.state.pointers.count(), 0);
        assert!(rt.find("ptr-none").is_some());
        // Fichier invalide : notification.
        std::fs::write(&path, "{}").unwrap_or_else(|e| panic!("{e}"));
        rt.update(|s, tx| s.load_pointers(&path, tx));
        assert!(rt
            .state
            .notices
            .iter()
            .any(|n| n.title == "Chargement impossible"));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn chain_editor_shows_each_level_and_keeps() {
        let mut rt = runtime(scene_results);
        rt.update(|s, _| select_chain(s, &demo_chain()));
        rt.frame(1.0 / 60.0);
        click(&mut rt, "ptr-edit");
        assert_eq!(rt.state.pointers.tab, PtrTab::Editor);
        rt.state.pointers_refresh_now();
        rt.frame(1.0 / 60.0);
        let live = rt.state.pointers.editor.live.clone();
        assert_eq!(
            live.base.get().as_ref(),
            fmt_hex(demo::EXE_BASE + demo::GAME_STATIC_OFFSET)
        );
        assert_eq!(live.levels[0].read.get().as_ref(), fmt_hex(demo::GAME_ADDR));
        assert_eq!(
            live.levels[1].next.get().as_ref(),
            fmt_hex(demo::PLAYER_ADDR + 0x18)
        );
        assert_eq!(live.final_addr.get().as_ref(), fmt_hex(demo::HEALTH_ADDR));
        assert_eq!(live.value.get().as_ref(), "100");
        assert!(rt.find("ptr-level-2").is_some());
        // Ajouter un niveau : le dernier « 0 » lit la vie comme un pointeur → nul, erreur.
        click(&mut rt, "ptr-add-level");
        assert_eq!(rt.state.pointers.editor.offsets.len(), 4);
        rt.state.pointers_refresh_now();
        // Le nouveau niveau lit la vie comme si c'était un pointeur.
        assert_eq!(live.levels[3].at.get().as_ref(), fmt_hex(demo::HEALTH_ADDR));
        assert_ne!(live.final_addr.get().as_ref(), fmt_hex(demo::HEALTH_ADDR));
        click(&mut rt, "ptr-remove-3");
        assert_eq!(rt.state.pointers.editor.offsets.len(), 3);
        // Décalage invalide : signalé, rien n'est résolu.
        rt.update(|s, _| {
            s.pointers.editor.offsets[1] = TextEdit::new("zz");
            s.editor_sync();
        });
        assert_eq!(
            rt.state.pointers.editor.offset_errors,
            vec![false, true, false]
        );
        assert!(rt.state.pointers.editor.path.is_none());
        // Coller un chemin complet dans la base le répartit dans les champs.
        rt.update(|s, _| {
            s.pointers.editor.offsets.clear();
            s.pointers.editor.base = TextEdit::new(demo_chain().to_string());
            s.editor_sync();
        });
        assert_eq!(rt.state.pointers.editor.path, Some(demo_chain()));
        assert_eq!(rt.state.pointers.editor.offsets.len(), 3);
        // Module inconnu : erreur de base en direct.
        rt.update(|s, _| {
            s.pointers.editor.base = TextEdit::new("absent.dll+0x10");
            s.editor_sync();
        });
        rt.state.pointers_refresh_now();
        assert!(live.base_error.get().contains("introuvable"));
        rt.update(|s, _| s.editor_load(&demo_chain()));
        click(&mut rt, "ptr-editor-keep");
        assert_eq!(rt.state.saved.rows.len(), 1);
        assert_eq!(
            rt.state.saved.rows[0]
                .entry
                .pointer
                .as_ref()
                .map(|p| p.path.clone()),
            Some(demo_chain())
        );
    }

    #[test]
    fn right_click_on_an_address_opens_the_search() {
        let mut rt = runtime(crate::scenes::scanner_results);
        let e = rt.state.result_at(0).unwrap_or_else(|| panic!("résultat"));
        let key = format!("res-{:x}", e.address);
        let (x, y) = rt.find(&key).unwrap_or_else(|| panic!("{key}"));
        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
        }
        click(&mut rt, "menu-find-pointers");
        assert_eq!(rt.state.nav, Nav::Pointers);
        assert_eq!(rt.state.pointers.target.text, fmt_hex(e.address));
        // Raccourci Ctrl+6.
        rt.update(|s, _| s.nav = Nav::Scanner);
        rt.key(rune::KeyEvent {
            key: rune::Key::Command('6'),
            mods: rune::Mods::default(),
        });
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.nav, Nav::Pointers);
    }
}
