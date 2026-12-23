//! État global de l'application, messages des tâches de fond et logique de tri / filtrage.
//!
//! Principe (Rune) : la vue est une fonction pure de cet état. L'état ne change qu'en réponse à
//! un événement (clic, touche) ou à un message d'une tâche de fond, reçu dans `poll`.

use crate::saved::Saved;
use crate::scanner::Scanner;
use crate::target::{Source, Target};
use crate::theme::ThemeChoice;
use crate::watch::{self, LiveSlots, Watch};
use crust_core::platform::{MemoryRegion, RegionKind};
use crust_core::process::{Arch, ModuleInfo, ProcessInfo};
use crust_core::region::{filter_regions, RegionFilter};
use crust_core::scan::ScanSession;
use crust_core::value::{parse_address, Value, ValueType};
use crust_core::Error;
use rune::{TextEdit, Tx, Waker};
use rune_kit::{SortDir, TableState};
use std::cmp::Ordering;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

/// Les outils de la barre latérale (seulement ceux qui existent déjà).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Nav {
    #[default]
    Scanner,
    Modules,
    Regions,
    Memory,
    Hex,
    Pointers,
}

impl Nav {
    pub const ALL: [Nav; 6] = [
        Nav::Scanner,
        Nav::Modules,
        Nav::Regions,
        Nav::Memory,
        Nav::Hex,
        Nav::Pointers,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Nav::Scanner => "Scanner",
            Nav::Modules => "Modules",
            Nav::Regions => "Régions",
            Nav::Memory => "Lire / écrire",
            Nav::Hex => "Mémoire",
            Nav::Pointers => "Pointeurs",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Nav::Scanner => "nav-scanner",
            Nav::Modules => "nav-modules",
            Nav::Regions => "nav-regions",
            Nav::Memory => "nav-memory",
            Nav::Hex => "nav-hex",
            Nav::Pointers => "nav-pointers",
        }
    }
}

/// Type de notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    Success,
    Info,
    Error,
}

/// Une notification (Toast) affichée en bas à droite.
#[derive(Debug, Clone)]
pub struct Notice {
    pub id: u64,
    pub kind: NoticeKind,
    pub title: String,
    pub body: Option<String>,
    /// Propose « Relancer en administrateur ».
    pub admin: bool,
    /// Instant (horloge de `poll`) où elle disparaît.
    pub expires: f64,
}

/// Erreur d'ouverture d'un processus, traduite pour l'utilisateur.
#[derive(Debug, Clone)]
pub struct AttachError {
    pub denied: bool,
    pub message: String,
}

/// Messages envoyés par les tâches de fond au thread d'interface.
pub enum Msg {
    Processes(Result<Vec<ProcessInfo>, String>),
    Attached {
        pid: u32,
        name: String,
        result: Result<Target, AttachError>,
    },
    Modules {
        generation: u64,
        result: Result<Vec<ModuleInfo>, String>,
    },
    Regions {
        generation: u64,
        result: Result<Vec<MemoryRegion>, String>,
    },
    /// Un scan est fini (ou annulé) : la session revient du thread.
    ScanDone {
        generation: u64,
        session: Box<ScanSession>,
        result: crust_core::Result<()>,
        elapsed: Duration,
        label: String,
    },
    /// Recherche ou filtrage de pointeurs terminé.
    Pointer(crate::pointers::PointerMsg),
}

/// Dialogue de choix du processus.
pub struct Picker {
    pub open: bool,
    pub loading: bool,
    pub all: Vec<ProcessInfo>,
    pub visible: Vec<usize>,
    pub query: TextEdit,
    pub table: TableState,
    pub error: Option<String>,
}

impl Default for Picker {
    fn default() -> Self {
        let mut table = TableState::new().key("process-table");
        table.set_sort("name", SortDir::Ascending);
        Picker {
            open: false,
            loading: false,
            all: Vec::new(),
            visible: Vec::new(),
            query: TextEdit::new(""),
            table,
            error: None,
        }
    }
}

impl Picker {
    pub fn refilter(&mut self) {
        self.visible = filter_processes(&self.all, &self.query.text, self.table.sort());
    }

    /// Le processus actuellement sélectionné dans la liste.
    pub fn selected(&self) -> Option<&ProcessInfo> {
        let id = self.table.selected().next()?;
        self.all.iter().find(|p| p.pid.to_string() == id)
    }
}

/// Vue Modules.
pub struct Modules {
    pub loading: bool,
    pub all: Vec<ModuleInfo>,
    pub visible: Vec<usize>,
    pub query: TextEdit,
    pub table: TableState,
    pub error: Option<String>,
}

impl Default for Modules {
    fn default() -> Self {
        let mut table = TableState::new().key("module-table");
        table.set_sort("base", SortDir::Ascending);
        Modules {
            loading: false,
            all: Vec::new(),
            visible: Vec::new(),
            query: TextEdit::new(""),
            table,
            error: None,
        }
    }
}

impl Modules {
    pub fn refilter(&mut self) {
        self.visible = filter_modules(&self.all, &self.query.text, self.table.sort());
    }
}

/// Vue Régions.
pub struct Regions {
    pub loading: bool,
    /// Toutes les régions renvoyées par `crust-core`.
    pub all: Vec<MemoryRegion>,
    /// Régions gardées par le filtre, dans l'ordre de tri.
    pub shown: Vec<MemoryRegion>,
    pub filter: RegionFilter,
    pub table: TableState,
    pub error: Option<String>,
}

impl Default for Regions {
    fn default() -> Self {
        let mut table = TableState::new().key("region-table");
        table.set_sort("base", SortDir::Ascending);
        Regions {
            loading: false,
            all: Vec::new(),
            shown: Vec::new(),
            filter: RegionFilter::default(),
            table,
            error: None,
        }
    }
}

impl Regions {
    pub fn refilter(&mut self) {
        let mut shown = filter_regions(&self.all, &self.filter);
        sort_regions(&mut shown, self.table.sort());
        self.shown = shown;
    }
}

/// Vue « Lire / écrire ».
pub struct MemoryRw {
    pub address: TextEdit,
    pub ty: ValueType,
    pub ty_open: bool,
    pub new_value: TextEdit,
    pub address_error: Option<String>,
    pub value_error: Option<String>,
    /// Adresse et type actuellement lus en direct.
    pub watching: Option<(usize, ValueType)>,
    pub watch: Option<Watch>,
    pub live: LiveSlots,
}

impl Default for MemoryRw {
    fn default() -> Self {
        MemoryRw {
            address: TextEdit::new(""),
            ty: ValueType::I32,
            ty_open: false,
            new_value: TextEdit::new(""),
            address_error: None,
            value_error: None,
            watching: None,
            watch: None,
            live: LiveSlots::default(),
        }
    }
}

/// L'état complet de la fenêtre.
pub struct App {
    pub theme: ThemeChoice,
    pub nav: Nav,
    pub source: Source,
    pub target: Option<Target>,
    /// PID en cours d'ouverture (attente affichée dans le dialogue).
    pub attaching: Option<u32>,
    /// Incrémenté à chaque attachement : les résultats périmés sont ignorés.
    pub generation: u64,
    pub picker: Picker,
    pub modules: Modules,
    pub regions: Regions,
    pub memory: MemoryRw,
    pub hex: crate::hexview::HexView,
    pub scanner: Scanner,
    pub saved: Saved,
    pub pointers: crate::pointers::Pointers,
    pub notices: Vec<Notice>,
    pub next_notice: u64,
    /// Message court de la barre d'état.
    pub status: String,
    /// Hauteur du panneau du bas (adresses gardées).
    pub bottom_h: f32,
    /// Horloge de `poll` (secondes depuis le lancement).
    pub now: f64,
    pub tx: Sender<Msg>,
    pub rx: Receiver<Msg>,
    pub waker: Option<Waker>,
    /// Lance la relance en administrateur (injectable : les tests mettent un faux lanceur).
    pub elevate: Elevator,
}

/// Lanceur de « Relancer en administrateur ». Seul le bouton du toast (clic humain) l'appelle.
pub type Elevator = fn() -> std::io::Result<()>;

impl Default for App {
    fn default() -> Self {
        App::new(default_source())
    }
}

/// `--demo` remplace les vrais processus par les données de démonstration.
fn default_source() -> Source {
    if cfg!(not(windows)) || rune::extra_args().iter().any(|a| a == "--demo") {
        Source::Demo
    } else {
        Source::System
    }
}

impl App {
    pub fn new(source: Source) -> App {
        let (tx, rx) = channel();
        App {
            theme: ThemeChoice::default(),
            nav: Nav::default(),
            source,
            target: None,
            attaching: None,
            generation: 0,
            picker: Picker::default(),
            modules: Modules::default(),
            regions: Regions::default(),
            memory: MemoryRw::default(),
            hex: crate::hexview::HexView::default(),
            scanner: Scanner::default(),
            saved: Saved::default(),
            pointers: crate::pointers::Pointers::default(),
            notices: Vec::new(),
            next_notice: 1,
            status: "Prêt".into(),
            bottom_h: crate::theme::layout::BOTTOM_H,
            now: 0.0,
            tx,
            rx,
            waker: None,
            elevate: if cfg!(test) {
                refuse_elevation
            } else {
                relaunch_as_admin
            },
        }
    }

    // ---- tâches de fond -------------------------------------------------------------------

    /// Lance `work` dans un thread ; son résultat revient par le canal, puis on réveille Rune.
    fn spawn(&self, name: &str, work: impl FnOnce() -> Msg + Send + 'static) {
        let tx = self.tx.clone();
        let waker = self.waker.clone();
        let res = std::thread::Builder::new()
            .name(format!("crust-{name}"))
            .spawn(move || {
                let _ = tx.send(work());
                if let Some(w) = waker {
                    w();
                }
            });
        if let Err(e) = res {
            let _ = self.tx.send(Msg::Processes(Err(format!(
                "impossible de lancer une tâche de fond : {e}"
            ))));
        }
    }

    /// Traite les messages en attente. Renvoie `true` si l'état a changé.
    pub fn drain(&mut self, tx: &mut Tx) -> bool {
        let mut changed = false;
        while let Ok(msg) = self.rx.try_recv() {
            self.handle(msg, tx);
            changed = true;
        }
        changed
    }

    pub fn handle(&mut self, msg: Msg, tx: &mut Tx) {
        match msg {
            Msg::Processes(result) => {
                self.picker.loading = false;
                match result {
                    Ok(list) => {
                        self.picker.error = None;
                        self.picker.all = list;
                        self.picker.refilter();
                    }
                    Err(e) => {
                        self.picker.error = Some(e.clone());
                        self.notify(
                            tx,
                            NoticeKind::Error,
                            "Liste des processus indisponible",
                            Some(e),
                        );
                    }
                }
            }
            Msg::Attached { pid, name, result } => {
                if self.attaching != Some(pid) {
                    return;
                }
                self.attaching = None;
                match result {
                    Ok(target) => self.attach(target, tx),
                    Err(e) if e.denied => {
                        self.status = format!("Accès refusé à {name}");
                        self.notify_admin(tx, &name, pid);
                    }
                    Err(e) => {
                        self.status = format!("Impossible d'ouvrir {name}");
                        self.notify(
                            tx,
                            NoticeKind::Error,
                            &format!("Impossible d'ouvrir {name}"),
                            Some(e.message),
                        );
                    }
                }
            }
            Msg::Modules { generation, result } => {
                if generation != self.generation {
                    return;
                }
                self.modules.loading = false;
                match result {
                    Ok(list) => {
                        self.modules.error = None;
                        self.modules.all = list;
                        self.modules.refilter();
                    }
                    Err(e) => {
                        self.modules.error = Some(e.clone());
                        self.notify(tx, NoticeKind::Error, "Modules illisibles", Some(e));
                    }
                }
            }
            Msg::Regions { generation, result } => {
                if generation != self.generation {
                    return;
                }
                self.regions.loading = false;
                match result {
                    Ok(list) => {
                        self.regions.error = None;
                        self.regions.all = list;
                        self.regions.refilter();
                    }
                    Err(e) => {
                        self.regions.error = Some(e.clone());
                        self.notify(tx, NoticeKind::Error, "Régions illisibles", Some(e));
                    }
                }
            }
            Msg::ScanDone {
                generation,
                session,
                result,
                elapsed,
                label,
            } => {
                if generation != self.generation {
                    return;
                }
                self.scan_done(tx, *session, result, elapsed, label);
            }
            Msg::Pointer(m) => self.pointer_msg(m, tx),
        }
    }

    // ---- actions ---------------------------------------------------------------------------

    /// Ouvre le dialogue de choix et (re)charge la liste des processus.
    pub fn open_picker(&mut self, tx: &mut Tx) {
        self.picker.open = true;
        self.picker.query = TextEdit::new("");
        self.picker.query.focused = true;
        self.refresh_processes();
        tx.request_poll();
    }

    pub fn close_picker(&mut self) {
        self.picker.open = false;
    }

    pub fn refresh_processes(&mut self) {
        self.picker.loading = true;
        let source = self.source;
        self.spawn("processes", move || {
            Msg::Processes(source.list().map_err(|e| e.to_string()))
        });
    }

    /// Ouvre le processus `pid` en tâche de fond.
    pub fn request_attach(&mut self, pid: u32) {
        let Some(info) = self.picker.all.iter().find(|p| p.pid == pid) else {
            return;
        };
        let name = info.name.clone();
        self.attaching = Some(pid);
        self.status = format!("Ouverture de {name}…");
        let source = self.source;
        self.spawn("attach", move || {
            let result = source.open(pid).map_err(|e| AttachError {
                denied: matches!(e, Error::AccessDenied { .. }),
                message: e.to_string(),
            });
            Msg::Attached { pid, name, result }
        });
    }

    /// Le processus est ouvert : on ferme le dialogue et on charge modules et régions.
    pub fn attach(&mut self, target: Target, tx: &mut Tx) {
        self.generation += 1;
        self.memory.watch = None;
        self.memory.watching = None;
        self.memory.live = LiveSlots::default();
        self.hex_reset();
        self.modules.all.clear();
        self.modules.visible.clear();
        self.modules.table.reset_selection();
        self.regions.all.clear();
        self.regions.shown.clear();
        self.regions.table.reset_selection();
        self.picker.open = false;
        self.status = format!("Attaché à {} (PID {})", target.name(), target.pid());
        let title = format!("Attaché à {}", target.name());
        self.target = Some(target);
        self.scanner_attach();
        self.saved_attach();
        self.pointers_attach();
        self.notify(tx, NoticeKind::Success, &title, None);
        self.load_modules();
        self.load_regions();
    }

    pub fn detach(&mut self, tx: &mut Tx) {
        let Some(old) = self.target.take() else {
            return;
        };
        self.generation += 1;
        self.notify(
            tx,
            NoticeKind::Info,
            &format!("Détaché de {}", old.name()),
            None,
        );
        self.memory.watch = None;
        self.memory.watching = None;
        self.hex_reset();
        self.modules = Modules::default();
        self.regions = Regions {
            filter: self.regions.filter.clone(),
            ..Regions::default()
        };
        self.scanner_attach();
        self.saved_attach();
        self.pointers_attach();
        self.status = format!("Détaché de {}", old.name());
    }

    pub fn load_modules(&mut self) {
        let Some(target) = self.target.clone() else {
            return;
        };
        self.modules.loading = true;
        let generation = self.generation;
        self.spawn("modules", move || Msg::Modules {
            generation,
            result: target.modules().map_err(|e| e.to_string()),
        });
    }

    pub fn load_regions(&mut self) {
        let Some(target) = self.target.clone() else {
            return;
        };
        self.regions.loading = true;
        let generation = self.generation;
        self.spawn("regions", move || Msg::Regions {
            generation,
            result: target.regions().map_err(|e| e.to_string()),
        });
    }

    /// Rafraîchit la vue active (F5).
    pub fn refresh_current(&mut self) {
        match self.nav {
            Nav::Modules => self.load_modules(),
            Nav::Regions => self.load_regions(),
            Nav::Hex => self.hex_publish(),
            Nav::Scanner | Nav::Memory | Nav::Pointers => {}
        }
    }

    /// « Lire » : analyse l'adresse et démarre la lecture en direct.
    pub fn start_watch(&mut self) {
        let Some(target) = self.target.clone() else {
            return;
        };
        match parse_address(&self.memory.address.text) {
            Ok(addr) => {
                self.memory.address_error = None;
                let ty = self.memory.ty;
                self.memory.live = LiveSlots::default();
                self.memory.live.status.set("Lecture…");
                self.memory.watch = watch::start(target, addr, ty, self.memory.live.clone());
                self.memory.watching = Some((addr, ty));
                self.status = format!("Lecture de 0x{addr:X} ({ty})");
            }
            Err(_) => {
                self.memory.address_error = Some(
                    "Adresse invalide : saisissez un nombre hexadécimal, par ex. 0x7FF6A1B2C3D0"
                        .into(),
                );
            }
        }
    }

    pub fn stop_watch(&mut self) {
        self.memory.watch = None;
        self.memory.watching = None;
        self.status = "Lecture arrêtée".into();
    }

    /// « Écrire » : analyse la saisie selon le type lu et l'écrit via `crust-core`.
    pub fn write_value(&mut self, tx: &mut Tx) {
        let (Some(target), Some((addr, ty))) = (self.target.clone(), self.memory.watching) else {
            return;
        };
        let value = match Value::parse(ty, &self.memory.new_value.text) {
            Ok(v) => v,
            Err(e) => {
                self.memory.value_error = Some(capitalize(&e.to_string()));
                return;
            }
        };
        self.memory.value_error = None;
        match crust_core::process::write_value(target.memory(), addr, &value) {
            Ok(()) => {
                self.status = format!("0x{addr:X} ← {value}");
                self.notify(
                    tx,
                    NoticeKind::Success,
                    &format!("Valeur écrite : {value}"),
                    Some(format!("à l'adresse 0x{addr:X} ({ty})")),
                );
            }
            Err(e) => {
                self.notify(
                    tx,
                    NoticeKind::Error,
                    "Écriture impossible",
                    Some(capitalize(&e.to_string())),
                );
            }
        }
    }

    pub fn set_region_filter(&mut self, f: impl FnOnce(&mut RegionFilter)) {
        f(&mut self.regions.filter);
        self.regions.refilter();
    }

    // ---- notifications ---------------------------------------------------------------------

    pub fn notify(&mut self, tx: &mut Tx, kind: NoticeKind, title: &str, body: Option<String>) {
        self.push_notice(tx, kind, title, body, false);
    }

    fn notify_admin(&mut self, tx: &mut Tx, name: &str, pid: u32) {
        self.push_notice(
            tx,
            NoticeKind::Error,
            &format!("Accès refusé à {name}"),
            Some(format!(
                "Windows protège ce processus (PID {pid}). Relancez CrustEngine en administrateur pour l'ouvrir."
            )),
            true,
        );
    }

    fn push_notice(
        &mut self,
        tx: &mut Tx,
        kind: NoticeKind,
        title: &str,
        body: Option<String>,
        admin: bool,
    ) {
        let life = match kind {
            NoticeKind::Error => 9.0,
            _ => 4.0,
        };
        self.notices.push(Notice {
            id: self.next_notice,
            kind,
            title: title.into(),
            body,
            admin,
            expires: self.now + life,
        });
        self.next_notice += 1;
        // Trois au plus à l'écran.
        let excess = self.notices.len().saturating_sub(3);
        self.notices.drain(..excess);
        tx.wake_after(Duration::from_secs_f64(life + 0.05));
    }

    pub fn dismiss(&mut self, id: u64) {
        self.notices.retain(|n| n.id != id);
    }

    /// Retire les notifications expirées. Renvoie `true` si la liste a changé.
    pub fn expire_notices(&mut self) -> bool {
        let before = self.notices.len();
        let now = self.now;
        self.notices.retain(|n| n.expires > now);
        before != self.notices.len()
    }
}

/// Lanceur des tests : ne lance jamais rien.
pub fn refuse_elevation() -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "relance en administrateur désactivée ici",
    ))
}

/// Peut-on relancer en administrateur ? Jamais sous `cargo test`, ni en mode sans fenêtre
/// (`--snap`, `--script`…) ou de scène (`--scene`), ni si l'exe courant n'est pas `crust-gui` :
/// relancer un binaire de test (élevé) relancerait les tests, et ainsi de suite.
fn elevation_allowed(exe: &std::path::Path, args: &[String], under_test: bool) -> bool {
    !under_test
        && exe
            .file_stem()
            .is_some_and(|s| s.eq_ignore_ascii_case("crust-gui"))
        && !args
            .iter()
            .any(|a| a == "--scene" || a.starts_with("--scene="))
}

/// « Relancer en administrateur » : demande l'élévation (UAC) via PowerShell, sans `unsafe`.
pub fn relaunch_as_admin() -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    let all: Vec<String> = std::env::args().skip(1).collect();
    // Garde : jamais de relance depuis les tests, les scènes ou un script (sinon boucle).
    let scripted = all
        .iter()
        .any(|a| matches!(a.as_str(), "--snap" | "--script"));
    if rune::is_headless() || scripted || !elevation_allowed(&exe, &all, cfg!(test)) {
        return refuse_elevation();
    }
    let args: Vec<String> = all
        .iter()
        .map(|a| format!("'{}'", a.replace('\'', "''")))
        .collect();
    let mut cmd = format!(
        "Start-Process -FilePath '{}' -Verb RunAs",
        exe.display().to_string().replace('\'', "''")
    );
    if !args.is_empty() {
        cmd.push_str(&format!(" -ArgumentList {}", args.join(",")));
    }
    std::process::Command::new("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &cmd])
        .spawn()
        .map(|_| ())
}

pub(crate) fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

// ---- tri et filtrage (fonctions pures, testées) ------------------------------------------

fn contains_ci(hay: &str, needle: &str) -> bool {
    hay.to_lowercase().contains(&needle.to_lowercase())
}

fn arch_rank(a: Arch) -> u8 {
    match a {
        Arch::X64 => 0,
        Arch::X86 => 1,
        Arch::Unknown => 2,
    }
}

fn apply(dir: SortDir, o: Ordering) -> Ordering {
    dir.apply(o)
}

/// Processus dont le nom contient `query` (insensible à la casse) ou dont le PID commence par
/// `query`, triés selon la colonne choisie. Renvoie des indices dans `all`.
pub fn filter_processes(
    all: &[ProcessInfo],
    query: &str,
    sort: Option<(&str, SortDir)>,
) -> Vec<usize> {
    let q = query.trim();
    let mut idx: Vec<usize> = (0..all.len())
        .filter(|&i| {
            let p = &all[i];
            q.is_empty() || contains_ci(&p.name, q) || p.pid.to_string().starts_with(q)
        })
        .collect();
    let (col, dir) = sort.unwrap_or(("name", SortDir::Ascending));
    idx.sort_by(|&a, &b| {
        let (a, b) = (&all[a], &all[b]);
        let o = match col {
            "pid" => a.pid.cmp(&b.pid),
            "arch" => arch_rank(a.arch).cmp(&arch_rank(b.arch)),
            _ => rune_kit::natural_cmp(&a.name.to_lowercase(), &b.name.to_lowercase()),
        };
        apply(dir, o.then(a.pid.cmp(&b.pid)))
    });
    idx
}

/// Modules dont le nom ou le chemin contient `query`, triés.
pub fn filter_modules(
    all: &[ModuleInfo],
    query: &str,
    sort: Option<(&str, SortDir)>,
) -> Vec<usize> {
    let q = query.trim();
    let mut idx: Vec<usize> = (0..all.len())
        .filter(|&i| {
            let m = &all[i];
            q.is_empty() || contains_ci(&m.name, q) || contains_ci(&m.path.to_string_lossy(), q)
        })
        .collect();
    let (col, dir) = sort.unwrap_or(("base", SortDir::Ascending));
    idx.sort_by(|&a, &b| {
        let (a, b) = (&all[a], &all[b]);
        let o = match col {
            "name" => rune_kit::natural_cmp(&a.name.to_lowercase(), &b.name.to_lowercase()),
            "size" => a.size.cmp(&b.size),
            "path" => a.path.cmp(&b.path),
            _ => a.base.cmp(&b.base),
        };
        apply(dir, o.then(a.base.cmp(&b.base)))
    });
    idx
}

fn kind_rank(k: RegionKind) -> u8 {
    match k {
        RegionKind::Image => 0,
        RegionKind::Mapped => 1,
        RegionKind::Private => 2,
    }
}

pub fn sort_regions(v: &mut [MemoryRegion], sort: Option<(&str, SortDir)>) {
    let (col, dir) = sort.unwrap_or(("base", SortDir::Ascending));
    v.sort_by(|a, b| {
        let o = match col {
            "size" => a.size.cmp(&b.size),
            "protection" => a.protection.short().cmp(&b.protection.short()),
            "kind" => kind_rank(a.kind).cmp(&kind_rank(b.kind)),
            _ => a.base.cmp(&b.base),
        };
        apply(dir, o.then(a.base.cmp(&b.base)))
    });
}

/// Taille lisible en français (« 4 Kio », « 1,5 Mio »).
pub fn human_size(bytes: usize) -> String {
    const UNITS: [&str; 4] = ["o", "Kio", "Mio", "Gio"];
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{bytes} o")
    } else if v >= 100.0 || (v - v.round()).abs() < 0.05 {
        format!("{:.0} {}", v, UNITS[u])
    } else {
        format!("{:.1} {}", v, UNITS[u]).replace('.', ",")
    }
}

/// Nombre avec séparateur de milliers français (espace fine insécable).
pub fn thousands(n: usize) -> String {
    let d = n.to_string();
    let mut out = String::new();
    for (i, ch) in d.chars().enumerate() {
        if i > 0 && (d.len() - i).is_multiple_of(3) {
            out.push('\u{202F}');
        }
        out.push(ch);
    }
    out
}

/// Adresse sur 16 chiffres hexadécimaux, groupés par 4 pour la lisibilité.
pub fn fmt_addr(a: usize) -> String {
    let h = format!("{a:016X}");
    format!("{}`{}", &h[..8], &h[8..])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;
    use std::path::PathBuf;

    fn procs() -> Vec<ProcessInfo> {
        let p = |pid, name: &str, arch| ProcessInfo {
            pid,
            name: name.into(),
            arch,
        };
        vec![
            p(300, "svchost.exe", Arch::X64),
            p(42, "Game.exe", Arch::X86),
            p(4242, "test-target.exe", Arch::X64),
            p(7, "alpha.exe", Arch::Unknown),
        ]
    }

    #[test]
    fn process_filter_by_name_and_pid() {
        let all = procs();
        let names = |v: Vec<usize>| {
            v.into_iter()
                .map(|i| all[i].name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(filter_processes(&all, "", None)),
            ["alpha.exe", "Game.exe", "svchost.exe", "test-target.exe"]
        );
        assert_eq!(names(filter_processes(&all, "GAME", None)), ["Game.exe"]);
        assert_eq!(
            names(filter_processes(&all, "42", None)),
            ["Game.exe", "test-target.exe"]
        );
        assert!(filter_processes(&all, "zzz", None).is_empty());
    }

    #[test]
    fn process_sort_columns() {
        let all = procs();
        let pids = |v: Vec<usize>| v.into_iter().map(|i| all[i].pid).collect::<Vec<_>>();
        assert_eq!(
            pids(filter_processes(
                &all,
                "",
                Some(("pid", SortDir::Ascending))
            )),
            [7, 42, 300, 4242]
        );
        assert_eq!(
            pids(filter_processes(
                &all,
                "",
                Some(("pid", SortDir::Descending))
            )),
            [4242, 300, 42, 7]
        );
        assert_eq!(
            pids(filter_processes(
                &all,
                "",
                Some(("arch", SortDir::Ascending))
            )),
            [300, 4242, 42, 7]
        );
    }

    #[test]
    fn module_filter_and_sort() {
        let m = |name: &str, base, size| ModuleInfo {
            name: name.into(),
            base,
            size,
            path: PathBuf::from(format!(r"C:\Windows\System32\{name}")),
        };
        let all = vec![
            m("ntdll.dll", 0x3000, 10),
            m("game.exe", 0x1000, 30),
            m("user32.dll", 0x2000, 20),
        ];
        assert_eq!(filter_modules(&all, "", None), [1, 2, 0]);
        assert_eq!(filter_modules(&all, "system32", None).len(), 3);
        assert_eq!(filter_modules(&all, "NTDLL", None), [0]);
        assert_eq!(
            filter_modules(&all, "", Some(("size", SortDir::Descending))),
            [1, 2, 0]
        );
        assert_eq!(
            filter_modules(&all, "", Some(("name", SortDir::Ascending))),
            [1, 0, 2]
        );
    }

    #[test]
    fn regions_filter_and_sort() {
        let mut r = Regions {
            all: demo::regions(),
            ..Regions::default()
        };
        r.refilter();
        assert!(r
            .shown
            .iter()
            .all(|x| x.protection.writable && !x.protection.executable));
        assert!(r.shown.windows(2).all(|w| w[0].base < w[1].base));
        let n = r.shown.len();
        r.filter.include_executable = true;
        r.filter.writable_only = false;
        r.refilter();
        assert!(r.shown.len() > n);
        r.table.set_sort("size", SortDir::Descending);
        r.refilter();
        assert!(r.shown.windows(2).all(|w| w[0].size >= w[1].size));
    }

    #[test]
    fn formatting_helpers() {
        assert_eq!(human_size(512), "512 o");
        assert_eq!(human_size(4096), "4 Kio");
        assert_eq!(human_size(1536 * 1024), "1,5 Mio");
        assert_eq!(thousands(1234567), "1\u{202F}234\u{202F}567");
        assert_eq!(thousands(12), "12");
        assert_eq!(fmt_addr(0x7FF6_1A2B_0000), "00007FF6`1A2B0000");
        assert_eq!(capitalize("adresse invalide"), "Adresse invalide");
    }

    #[test]
    fn state_transitions_without_window() {
        let mut s = App::new(Source::Demo);
        // Résultats d'une tâche de fond : la liste est filtrée et triée.
        s.picker.all = demo::processes();
        s.picker.query = TextEdit::new("target");
        s.picker.refilter();
        assert_eq!(s.picker.visible.len(), 1);
        // Expiration des notifications.
        s.notices.push(Notice {
            id: 1,
            kind: NoticeKind::Info,
            title: "x".into(),
            body: None,
            admin: false,
            expires: 1.0,
        });
        s.now = 0.5;
        assert!(!s.expire_notices());
        s.now = 1.5;
        assert!(s.expire_notices());
        assert!(s.notices.is_empty());
    }

    #[test]
    fn nav_labels_are_french() {
        assert_eq!(Nav::Regions.label(), "Régions");
        assert_eq!(Nav::ALL.len(), 6);
        assert_eq!(Nav::ALL[0], Nav::Scanner);
    }

    #[test]
    fn elevation_only_for_the_real_app() {
        let app = std::path::Path::new("x/crust-gui.exe");
        let none: Vec<String> = Vec::new();
        assert!(elevation_allowed(app, &none, false));
        assert!(!elevation_allowed(app, &none, true));
        let test_bin = std::path::Path::new("x/deps/crust_gui-f313f2684d7ebda0.exe");
        assert!(!elevation_allowed(test_bin, &none, false));
        assert!(!elevation_allowed(
            app,
            &["--scene".into(), "vide".into()],
            false
        ));
        assert!(!elevation_allowed(app, &["--scene=vide".into()], false));
    }
}
