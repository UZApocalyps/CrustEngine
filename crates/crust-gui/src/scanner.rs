//! État et actions du scanner. Toute la recherche se fait dans `crust-core` (`ScanSession`) ;
//! ici on ne fait que préparer les options, lancer le scan dans un thread de fond et présenter
//! les résultats page par page.

use crate::app::{human_size, thousands, App, Msg, NoticeKind};
use crate::target::{shared_memory, Target};
use crust_core::region::RegionFilter;
use crust_core::scan::{
    ScanControl, ScanEntry, ScanMode, ScanOptions, ScanResults, ScanSession, ScanStage,
};
use crust_core::value::{parse_address, ScanType, ValueType};
use crust_core::Error;
use rune::{Live, LiveText, TextEdit, Tx};
use rune_kit::TableState;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Type de comparaison choisi dans le formulaire (sans les valeurs saisies).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeKind {
    Exact,
    Between,
    Greater,
    Less,
    Unknown,
    Increased,
    Decreased,
    IncreasedBy,
    DecreasedBy,
    Changed,
    Unchanged,
}

impl ModeKind {
    pub const ALL: [ModeKind; 11] = [
        ModeKind::Exact,
        ModeKind::Between,
        ModeKind::Greater,
        ModeKind::Less,
        ModeKind::Unknown,
        ModeKind::Increased,
        ModeKind::Decreased,
        ModeKind::IncreasedBy,
        ModeKind::DecreasedBy,
        ModeKind::Changed,
        ModeKind::Unchanged,
    ];

    pub fn id(self) -> &'static str {
        match self {
            ModeKind::Exact => "exact",
            ModeKind::Between => "between",
            ModeKind::Greater => "greater",
            ModeKind::Less => "less",
            ModeKind::Unknown => "unknown",
            ModeKind::Increased => "increased",
            ModeKind::Decreased => "decreased",
            ModeKind::IncreasedBy => "increased-by",
            ModeKind::DecreasedBy => "decreased-by",
            ModeKind::Changed => "changed",
            ModeKind::Unchanged => "unchanged",
        }
    }

    pub fn from_id(id: &str) -> Option<ModeKind> {
        ModeKind::ALL.into_iter().find(|m| m.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            ModeKind::Exact => "Valeur exacte",
            ModeKind::Between => "Entre deux valeurs",
            ModeKind::Greater => "Plus grande que",
            ModeKind::Less => "Plus petite que",
            ModeKind::Unknown => "Valeur inconnue",
            ModeKind::Increased => "A augmenté",
            ModeKind::Decreased => "A diminué",
            ModeKind::IncreasedBy => "A augmenté de…",
            ModeKind::DecreasedBy => "A diminué de…",
            ModeKind::Changed => "A changé",
            ModeKind::Unchanged => "Inchangée",
        }
    }

    pub fn detail(self) -> &'static str {
        match self {
            ModeKind::Exact => "égale à la valeur saisie",
            ModeKind::Between => "bornes incluses",
            ModeKind::Greater => "strictement",
            ModeKind::Less => "strictement",
            ModeKind::Unknown => "copie de la mémoire",
            ModeKind::Increased => "depuis le dernier scan",
            ModeKind::Decreased => "depuis le dernier scan",
            ModeKind::IncreasedBy => "d'exactement N",
            ModeKind::DecreasedBy => "d'exactement N",
            ModeKind::Changed => "depuis le dernier scan",
            ModeKind::Unchanged => "depuis le dernier scan",
        }
    }

    /// Nombre de valeurs à saisir (0, 1 ou 2).
    pub fn values(self) -> usize {
        match self {
            ModeKind::Between => 2,
            ModeKind::Exact
            | ModeKind::Greater
            | ModeKind::Less
            | ModeKind::IncreasedBy
            | ModeKind::DecreasedBy => 1,
            _ => 0,
        }
    }

    /// Le mode de `crust-core`, avec les valeurs saisies.
    pub fn build(self, a: &str, b: &str) -> ScanMode {
        let (a, b) = (a.trim().to_string(), b.trim().to_string());
        match self {
            ModeKind::Exact => ScanMode::Exact(a),
            ModeKind::Between => ScanMode::Between(a, b),
            ModeKind::Greater => ScanMode::GreaterThan(a),
            ModeKind::Less => ScanMode::LessThan(a),
            ModeKind::Unknown => ScanMode::Unknown,
            ModeKind::Increased => ScanMode::Increased,
            ModeKind::Decreased => ScanMode::Decreased,
            ModeKind::IncreasedBy => ScanMode::IncreasedBy(a),
            ModeKind::DecreasedBy => ScanMode::DecreasedBy(a),
            ModeKind::Changed => ScanMode::Changed,
            ModeKind::Unchanged => ScanMode::Unchanged,
        }
    }
}

/// Les comparaisons proposées selon le type et le contexte (premier scan ou scan suivant).
pub fn modes_for(ty: ScanType, first: bool) -> Vec<ModeKind> {
    use ModeKind::*;
    match (ty.is_text(), first) {
        (true, true) => vec![Exact],
        (true, false) => vec![Exact, Changed, Unchanged],
        (false, true) if ty == ScanType::AllInts => vec![Exact, Between, Greater, Less],
        (false, true) => vec![Exact, Between, Greater, Less, Unknown],
        (false, false) => vec![
            Exact,
            Increased,
            Decreased,
            Changed,
            Unchanged,
            IncreasedBy,
            DecreasedBy,
            Between,
            Greater,
            Less,
        ],
    }
}

/// Tous les types proposés par le scanner.
pub fn scan_types() -> Vec<ScanType> {
    let mut v: Vec<ScanType> = ValueType::ALL.iter().map(|t| ScanType::Num(*t)).collect();
    v.extend([
        ScanType::AllInts,
        ScanType::Utf8,
        ScanType::Utf16,
        ScanType::Bytes,
    ]);
    v
}

/// Description française d'un type de scan.
pub fn scan_type_detail(ty: ScanType) -> &'static str {
    match ty {
        ScanType::Num(t) => crate::views::memory_rw::type_detail(t),
        ScanType::AllInts => "tous les entiers (1, 2, 4, 8 octets)",
        ScanType::Utf8 => "chaîne de caractères UTF-8",
        ScanType::Utf16 => "chaîne de caractères UTF-16",
        ScanType::Bytes => "suite d'octets (jokers ??)",
    }
}

/// Un scan en cours dans un thread de fond.
pub struct Running {
    pub ctl: Arc<ScanControl>,
    /// Avancement 0..1, publié ~25 fois par seconde par le thread (sans reconstruire la vue).
    pub progress: Live<f32>,
    /// « 37 % · 12 Mio sur 48 Mio ».
    pub detail: LiveText,
    pub first: bool,
    pub label: String,
    pub cancelling: bool,
}

/// Le dernier scan terminé (pour la barre d'état).
#[derive(Debug, Clone)]
pub struct LastScan {
    pub elapsed: Duration,
    pub label: String,
}

/// Nombre d'emplacements « live » des lignes de résultats : plus que les lignes visibles
/// (avec la marge de virtualisation), chaque ligne `i` utilise l'emplacement `i % POOL`.
pub const POOL: usize = 128;
/// Résultats lus à la fois dans `ScanResults::page`.
const BLOCK: u64 = 128;
/// Pages gardées en cache.
const CACHED_BLOCKS: usize = 8;

/// Valeur live d'une ligne de résultat visible.
pub struct RowSlot {
    pub value: LiveText,
    pub flash: Live<f32>,
    item: Mutex<Option<(u64, ScanEntry)>>,
}

impl RowSlot {
    fn new() -> RowSlot {
        RowSlot {
            value: LiveText::new(""),
            flash: Live::new(0.0),
            item: Mutex::new(None),
        }
    }
}

/// Thread de rafraîchissement des valeurs visibles ; s'arrête quand on le détruit.
struct Refresher {
    stop: Arc<AtomicBool>,
}

impl Drop for Refresher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Les résultats affichés : pages lues à la demande et valeurs live des lignes visibles.
#[derive(Default)]
pub struct ResultRows {
    pub results: Option<Arc<ScanResults>>,
    pub count: u64,
    cache: RefCell<Vec<(u64, Vec<ScanEntry>)>>,
    pub slots: Arc<Vec<RowSlot>>,
    refresher: Option<Refresher>,
}

impl ResultRows {
    /// Nouveaux résultats (ou aucun) : vide le cache, relance le rafraîchissement live.
    pub fn reset(&mut self, results: Option<Arc<ScanResults>>, target: Option<Target>) {
        self.refresher = None;
        self.count = results.as_ref().map_or(0, |r| r.count());
        self.results = results;
        self.cache.borrow_mut().clear();
        self.slots = Arc::new((0..POOL).map(|_| RowSlot::new()).collect());
        if let (Some(target), true) = (target, self.count > 0) {
            self.refresher = start_refresher(target, self.slots.clone());
        }
    }

    /// Le résultat `i` (lu par pages de `BLOCK` et gardé en cache).
    pub fn entry(&self, i: u64) -> Option<ScanEntry> {
        let results = self.results.as_ref()?;
        if i >= self.count {
            return None;
        }
        let block = i / BLOCK;
        let mut cache = self.cache.borrow_mut();
        let pos = match cache.iter().position(|(b, _)| *b == block) {
            Some(p) => p,
            None => {
                let page = results.page(block * BLOCK, BLOCK).ok()?;
                if cache.len() >= CACHED_BLOCKS {
                    cache.remove(0);
                }
                cache.push((block, page));
                cache.len() - 1
            }
        };
        cache[pos].1.get((i - block * BLOCK) as usize).cloned()
    }

    /// L'emplacement live de la ligne `i`, lié à son résultat. Quand l'emplacement servait à une
    /// autre ligne, il repart de la valeur trouvée au scan ; le thread le met à jour ensuite.
    pub fn bind(&self, i: u64, entry: &ScanEntry) -> &RowSlot {
        let slot = &self.slots[(i % POOL as u64) as usize];
        let mut item = slot.item.lock().unwrap_or_else(|e| e.into_inner());
        if item.as_ref().map(|(r, _)| *r) != Some(i) {
            *item = Some((i, entry.clone()));
            slot.value.set_instant(entry.value_string());
            slot.flash.snap(0.0);
        }
        slot
    }
}

impl ResultRows {
    /// Lie les `n` premières lignes et lit tout de suite leur valeur actuelle (scènes, tests),
    /// sans attendre le thread de rafraîchissement.
    pub fn prime(&self, target: &Target, n: u64) {
        for i in 0..n.min(self.count) {
            if let Some(e) = self.entry(i) {
                let slot = self.bind(i, &e);
                if let Ok(b) = e.read_current(target.memory()) {
                    slot.value.set_instant(e.ty.format(&b));
                }
            }
        }
    }
}

/// Lit ~10 fois par seconde la valeur actuelle des lignes liées et allume le surlignage quand
/// elle change.
fn start_refresher(target: Target, slots: Arc<Vec<RowSlot>>) -> Option<Refresher> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    std::thread::Builder::new()
        .name("crust-results".into())
        .spawn(move || {
            let mut last: Vec<Option<(u64, String)>> = vec![None; slots.len()];
            while !flag.load(Ordering::Relaxed) {
                for (k, slot) in slots.iter().enumerate() {
                    let item = slot.item.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    let Some((row, entry)) = item else { continue };
                    let now = match entry.read_current(target.memory()) {
                        Ok(bytes) => entry.ty.format(&bytes),
                        Err(_) => "illisible".to_string(),
                    };
                    if let Some((r, old)) = &last[k] {
                        if *r == row && *old != now {
                            slot.flash.pulse(1.0, 0.0, crate::watch::FLASH_HOLD);
                        }
                    }
                    slot.value.set(now.as_str());
                    last[k] = Some((row, now));
                }
                std::thread::sleep(crate::watch::PERIOD);
            }
        })
        .ok()
        .map(|_| Refresher { stop })
}

/// L'outil Scanner.
pub struct Scanner {
    pub value: TextEdit,
    pub value2: TextEdit,
    pub ty: ScanType,
    pub ty_open: bool,
    pub mode: ModeKind,
    pub mode_open: bool,
    pub options_open: bool,
    pub aligned: bool,
    pub float_tolerance: bool,
    pub filter: RegionFilter,
    pub range_from: TextEdit,
    pub range_to: TextEdit,
    /// Erreur de saisie (affichée sous le formulaire).
    pub error: Option<String>,
    /// La session de `crust-core` ; absente pendant un scan (elle est dans le thread).
    pub session: Option<ScanSession>,
    pub running: Option<Running>,
    pub history: Vec<String>,
    pub stage: ScanStage,
    pub rows: ResultRows,
    pub table: TableState,
    pub last: Option<LastScan>,
}

impl Default for Scanner {
    fn default() -> Self {
        Scanner {
            value: TextEdit::new(""),
            value2: TextEdit::new(""),
            ty: ScanType::Num(ValueType::I32),
            ty_open: false,
            mode: ModeKind::Exact,
            mode_open: false,
            options_open: false,
            aligned: true,
            float_tolerance: true,
            filter: RegionFilter::default(),
            range_from: TextEdit::new(""),
            range_to: TextEdit::new(""),
            error: None,
            session: None,
            running: None,
            history: Vec::new(),
            stage: ScanStage::New,
            rows: ResultRows::default(),
            table: TableState::new().key("results-table"),
            last: None,
        }
    }
}

impl Scanner {
    /// Aucun scan fait : le prochain sera un premier scan.
    pub fn is_first(&self) -> bool {
        self.stage == ScanStage::New
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// Les comparaisons proposées maintenant.
    pub fn modes(&self) -> Vec<ModeKind> {
        modes_for(self.ty, self.is_first())
    }

    /// Garde un mode valable pour le contexte (après un changement de type ou de stade).
    pub fn fix_mode(&mut self) {
        let modes = self.modes();
        if !modes.contains(&self.mode) {
            self.mode = if !self.is_first() && self.mode == ModeKind::Unknown {
                ModeKind::Changed
            } else {
                ModeKind::Exact
            };
        }
    }

    /// Options du premier scan, d'après le formulaire.
    pub fn options(&self) -> Result<ScanOptions, String> {
        let mut o = ScanOptions::new(self.ty);
        o.aligned = self.aligned;
        o.float_tolerance = self.float_tolerance;
        o.region_filter = self.filter.clone();
        let parse = |e: &TextEdit, what: &str| -> Result<Option<usize>, String> {
            let t = e.text.trim();
            if t.is_empty() {
                return Ok(None);
            }
            parse_address(t)
                .map(Some)
                .map_err(|_| format!("Adresse de {what} invalide : « {t} » (hexadécimal attendu)"))
        };
        let from = parse(&self.range_from, "début")?;
        let to = parse(&self.range_to, "fin")?;
        if from.is_some() || to.is_some() {
            let (a, b) = (from.unwrap_or(0), to.unwrap_or(usize::MAX));
            if a >= b {
                return Err("La plage d'adresses est vide : le début doit précéder la fin".into());
            }
            o.address_range = Some((a, b));
        }
        Ok(o)
    }
}

/// Durée lisible (« 84 ms », « 1,2 s »).
pub fn human_duration(d: Duration) -> String {
    let ms = d.as_secs_f64() * 1000.0;
    if ms < 1000.0 {
        format!("{:.0} ms", ms.max(1.0))
    } else {
        format!("{:.1} s", ms / 1000.0).replace('.', ",")
    }
}

/// Nombre de résultats en toutes lettres (« 1 résultat », « 1 284 résultats »).
pub fn results_label(n: u64) -> String {
    match n {
        0 => "Aucun résultat".into(),
        1 => "1 résultat".into(),
        n => format!("{} résultats", thousands(n as usize)),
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
    /// Nouvelle session de scan pour le processus attaché (ou aucune).
    pub fn scanner_attach(&mut self) {
        if let Some(r) = &self.scanner.running {
            r.ctl.cancel();
        }
        self.scanner.running = None;
        self.scanner.session = self
            .target
            .as_ref()
            .map(|t| ScanSession::new(shared_memory(t), ScanOptions::new(self.scanner.ty)));
        self.scanner.last = None;
        self.scanner.error = None;
        self.scanner_refresh();
    }

    /// Recopie l'état de la session (historique, stade, résultats) pour la vue.
    pub fn scanner_refresh(&mut self) {
        let target = self.target.clone();
        let sc = &mut self.scanner;
        match &sc.session {
            Some(session) => {
                sc.history = session.history().iter().map(|h| h.to_string()).collect();
                sc.stage = session.stage();
                sc.rows.reset(session.results(), target);
            }
            None => {
                sc.history.clear();
                sc.stage = ScanStage::New;
                sc.rows.reset(None, None);
            }
        }
        sc.table.reset_selection();
        sc.fix_mode();
    }

    /// « Premier scan » ou « Scan suivant » selon le stade (touche Entrée).
    pub fn start_scan(&mut self, tx: &mut Tx) {
        if self.scanner.is_running() || self.target.is_none() {
            return;
        }
        let first = self.scanner.is_first();
        let sc = &mut self.scanner;
        sc.fix_mode();
        let mode = sc.mode;
        if mode.values() >= 1 && sc.value.text.trim().is_empty() {
            sc.error = Some("Saisissez la valeur à chercher".into());
            return;
        }
        if mode.values() == 2 && sc.value2.text.trim().is_empty() {
            sc.error = Some("Saisissez la deuxième borne".into());
            return;
        }
        let scan_mode = mode.build(&sc.value.text, &sc.value2.text);
        if first {
            let options = match sc.options() {
                Ok(o) => o,
                Err(e) => {
                    sc.error = Some(e);
                    return;
                }
            };
            if let Some(session) = sc.session.as_mut() {
                session.set_options(options);
            }
        }
        let Some(mut session) = sc.session.take() else {
            return;
        };
        sc.error = None;
        sc.ty_open = false;
        sc.mode_open = false;
        let label = scan_mode.label();
        let ctl = ScanControl::new();
        let progress = Live::new(0.0);
        let detail = LiveText::new("Préparation…");
        sc.running = Some(Running {
            ctl: ctl.clone(),
            progress: progress.clone(),
            detail: detail.clone(),
            first,
            label: label.clone(),
            cancelling: false,
        });
        self.status = format!(
            "{} : {label}…",
            if first {
                "Premier scan"
            } else {
                "Scan suivant"
            }
        );
        let generation = self.generation;
        let msg_tx = self.tx.clone();
        let waker = self.waker.clone();
        let spawned = std::thread::Builder::new()
            .name("crust-scan".into())
            .spawn(move || {
                let started = Instant::now();
                let done = AtomicBool::new(false);
                let result = std::thread::scope(|scope| {
                    scope.spawn(|| {
                        while !done.load(Ordering::Relaxed) {
                            publish_progress(&ctl, first, &progress, &detail);
                            std::thread::sleep(Duration::from_millis(40));
                        }
                    });
                    let r = if first {
                        session.first_scan(&scan_mode, &ctl)
                    } else {
                        session.next_scan(&scan_mode, &ctl)
                    };
                    done.store(true, Ordering::Relaxed);
                    r
                });
                publish_progress(&ctl, first, &progress, &detail);
                let _ = msg_tx.send(Msg::ScanDone {
                    generation,
                    session: Box::new(session),
                    result,
                    elapsed: started.elapsed(),
                    label,
                });
                if let Some(w) = waker {
                    w();
                }
            });
        if let Err(e) = spawned {
            self.scanner.running = None;
            self.notify(
                tx,
                NoticeKind::Error,
                "Scan impossible",
                Some(format!("impossible de lancer le thread de scan : {e}")),
            );
        }
    }

    /// Résultat d'un scan terminé (reçu dans `poll`).
    pub fn scan_done(
        &mut self,
        tx: &mut Tx,
        session: ScanSession,
        result: crust_core::Result<()>,
        elapsed: Duration,
        label: String,
    ) {
        self.scanner.running = None;
        self.scanner.session = Some(session);
        match result {
            Ok(()) => {
                self.scanner_refresh();
                self.scanner.last = Some(LastScan {
                    elapsed,
                    label: label.clone(),
                });
                self.status = match self.scanner.stage {
                    ScanStage::Snapshot { bytes } => format!(
                        "{label} : {} copiés en {}",
                        human_size(bytes as usize),
                        human_duration(elapsed)
                    ),
                    _ => format!(
                        "{label} : {} en {}",
                        results_label(self.scanner.rows.count).to_lowercase(),
                        human_duration(elapsed)
                    ),
                };
            }
            Err(Error::Cancelled) => {
                self.scanner_refresh();
                self.status = "Scan annulé".into();
                self.notify(
                    tx,
                    NoticeKind::Info,
                    "Scan annulé",
                    Some("Les résultats précédents sont conservés.".into()),
                );
            }
            Err(e @ (Error::InvalidValue(_) | Error::InvalidScan(_) | Error::UnknownType(_))) => {
                self.scanner_refresh();
                self.scanner.error = Some(capitalize(&e.to_string()));
                self.status = "Scan impossible".into();
            }
            Err(e) => {
                self.scanner_refresh();
                self.status = "Scan impossible".into();
                self.notify(
                    tx,
                    NoticeKind::Error,
                    "Scan impossible",
                    Some(capitalize(&e.to_string())),
                );
            }
        }
    }

    pub fn cancel_scan(&mut self) {
        if let Some(r) = &mut self.scanner.running {
            r.ctl.cancel();
            r.cancelling = true;
            self.status = "Annulation du scan…".into();
        }
    }

    /// Revient au scan précédent (Ctrl+Z).
    pub fn undo_scan(&mut self) -> bool {
        if self.scanner.is_running() {
            return false;
        }
        let undone = self.scanner.session.as_mut().is_some_and(|s| s.undo());
        if undone {
            self.scanner_refresh();
            self.status = match self.scanner.history.last() {
                Some(h) => format!("Retour à « {h} »"),
                None => "Retour au début : lancez un premier scan".into(),
            };
        }
        undone
    }

    /// Revient à l'étape `k` de l'historique (clic sur le fil d'Ariane).
    pub fn undo_to(&mut self, k: usize) {
        while self.scanner.history.len() > k + 1 {
            if !self.undo_scan() {
                break;
            }
        }
    }

    /// Nouveau scan (Ctrl+N) : oublie les résultats.
    pub fn new_scan(&mut self) {
        if self.scanner.is_running() {
            return;
        }
        if let Some(s) = self.scanner.session.as_mut() {
            s.reset();
        }
        self.scanner.mode = ModeKind::Exact;
        self.scanner.error = None;
        self.scanner_refresh();
        self.status = "Nouveau scan : choisissez une valeur et un type".into();
    }

    /// Change le type (seulement avant le premier scan).
    pub fn set_scan_type(&mut self, ty: ScanType) {
        if !self.scanner.is_first() || self.scanner.is_running() {
            return;
        }
        self.scanner.ty = ty;
        self.scanner.fix_mode();
    }

    /// Le résultat de la ligne `i` du tableau.
    pub fn result_at(&self, i: u64) -> Option<ScanEntry> {
        self.scanner.rows.entry(i)
    }
}

/// Publie l'avancement dans les valeurs live de la barre de progression.
fn publish_progress(ctl: &ScanControl, first: bool, progress: &Live<f32>, detail: &LiveText) {
    let f = ctl.fraction();
    progress.set(f);
    let (done, total) = (ctl.done(), ctl.total());
    if total == 0 {
        return;
    }
    let pct = (f * 100.0).floor() as u32;
    let text = if first {
        format!(
            "{pct} % · {} sur {}",
            human_size(done as usize),
            human_size(total as usize)
        )
    } else {
        format!(
            "{pct} % · {} sur {} valeurs",
            thousands(done as usize),
            thousands(total as usize)
        )
    };
    detail.set(text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_depend_on_context() {
        let i32t = ScanType::Num(ValueType::I32);
        assert!(modes_for(i32t, true).contains(&ModeKind::Unknown));
        assert!(!modes_for(i32t, false).contains(&ModeKind::Unknown));
        assert!(modes_for(i32t, false).contains(&ModeKind::Decreased));
        assert!(!modes_for(ScanType::AllInts, true).contains(&ModeKind::Unknown));
        assert_eq!(modes_for(ScanType::Utf8, true), vec![ModeKind::Exact]);
        for m in ModeKind::ALL {
            assert_eq!(ModeKind::from_id(m.id()), Some(m));
            // Les modes proposés correspondent à ceux qu'accepte crust-core.
            let built = m.build("1", "2");
            if modes_for(i32t, true).contains(&m) {
                assert!(built.allowed_first(), "{m:?}");
            }
            if modes_for(i32t, false).contains(&m) {
                assert!(built.allowed_next(), "{m:?}");
            }
        }
    }

    #[test]
    fn options_parse_address_range() {
        let mut sc = Scanner::default();
        assert!(sc.options().is_ok_and(|o| o.address_range.is_none()));
        sc.range_from = TextEdit::new("0x1000");
        assert_eq!(
            sc.options().ok().and_then(|o| o.address_range),
            Some((0x1000, usize::MAX))
        );
        sc.range_to = TextEdit::new("0x800");
        assert!(sc.options().is_err());
        sc.range_to = TextEdit::new("zz");
        assert!(sc.options().is_err());
    }

    #[test]
    fn formatting() {
        assert_eq!(human_duration(Duration::from_millis(84)), "84 ms");
        assert_eq!(human_duration(Duration::from_millis(1240)), "1,2 s");
        assert_eq!(results_label(0), "Aucun résultat");
        assert_eq!(results_label(1), "1 résultat");
        assert_eq!(results_label(1284), "1\u{202F}284 résultats");
    }
}
