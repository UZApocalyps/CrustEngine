//! Moteur de scan : premier scan, scans suivants, progression, annulation, historique.
//!
//! Tout est générique sur `Arc<dyn ProcessMemory>` (processus réel ou `MockMemory`).
//!
//! Format d'un résultat (enregistrement de taille fixe) :
//! `adresse (8 o) | tag (1 o) | valeur courante (vlen) | valeur précédente (vlen)`.
//! Le tag est l'indice du type dans `ValueType::ALL`, ou `TAG_TEXT` pour une chaîne/suite d'octets.

use crate::platform::ProcessMemory;
use crate::region::{filter_regions, RegionFilter};
use crate::results::ResultStore;
use crate::value::{float_match_range, Needle, ScanType, Value, ValueType};
use crate::{Error, Result};
use rayon::prelude::*;
use std::cmp::Ordering;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering as AtomicOrdering};
use std::sync::Arc;

pub const DEFAULT_BLOCK_SIZE: usize = 64 * 1024;
pub const DEFAULT_SPILL_THRESHOLD: u64 = 50_000_000;
pub const DEFAULT_MAX_SNAPSHOT_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const TAG_TEXT: u8 = 10;
/// Nombre de blocs par tâche parallèle.
const BLOCKS_PER_JOB: usize = 256;
/// Nombre de tâches traitées avant de vider leurs résultats dans le stockage.
const JOBS_PER_BATCH: usize = 64;
/// Enregistrements lus à la fois lors d'un scan suivant.
const NEXT_PAGE: u64 = 1 << 17;
const NEXT_GROUP: usize = 2048;

// ---------------------------------------------------------------------------
// Contrôle (progression + annulation)
// ---------------------------------------------------------------------------

/// Objet partagé entre le scan et l'interface : progression et annulation.
///
/// Créez-en un (`ScanControl::new()`) par scan ; le scan ne remet pas le
/// drapeau d'annulation à zéro (voir `reset`).
#[derive(Debug, Default)]
pub struct ScanControl {
    done: AtomicU64,
    total: AtomicU64,
    cancel: AtomicBool,
}

impl ScanControl {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Demande l'annulation ; le scan s'arrête à la prochaine vérification.
    pub fn cancel(&self) {
        self.cancel.store(true, AtomicOrdering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(AtomicOrdering::Relaxed)
    }

    /// Octets traités (enregistrements pour un scan suivant sur une liste).
    pub fn done(&self) -> u64 {
        self.done.load(AtomicOrdering::Relaxed)
    }

    pub fn total(&self) -> u64 {
        self.total.load(AtomicOrdering::Relaxed)
    }

    /// Avancement entre 0.0 et 1.0.
    pub fn fraction(&self) -> f32 {
        let t = self.total();
        if t == 0 {
            0.0
        } else {
            (self.done() as f32 / t as f32).min(1.0)
        }
    }

    /// Remet compteurs et drapeau d'annulation à zéro.
    pub fn reset(&self) {
        self.done.store(0, AtomicOrdering::Relaxed);
        self.total.store(0, AtomicOrdering::Relaxed);
        self.cancel.store(false, AtomicOrdering::Relaxed);
    }

    fn begin(&self, total: u64) {
        self.done.store(0, AtomicOrdering::Relaxed);
        self.total.store(total, AtomicOrdering::Relaxed);
    }

    fn add_done(&self, n: u64) {
        self.done.fetch_add(n, AtomicOrdering::Relaxed);
    }
}

// ---------------------------------------------------------------------------
// Options et modes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ScanOptions {
    pub scan_type: ScanType,
    /// Aligné sur la taille du type (par défaut) ; faux = toutes les adresses.
    pub aligned: bool,
    pub region_filter: RegionFilter,
    /// Plage d'adresses `[début, fin[` à scanner (toutes par défaut).
    pub address_range: Option<(usize, usize)>,
    /// Les flottants « exacts » utilisent la tolérance (voir `float_match_range`).
    pub float_tolerance: bool,
    /// Taille des blocs de lecture (64 Kio par défaut).
    pub block_size: usize,
    /// Nombre de résultats au-delà duquel on passe sur disque.
    pub spill_threshold: u64,
    /// Dossier des fichiers temporaires (dossier temporaire du système par défaut).
    pub temp_dir: Option<PathBuf>,
    /// Taille maximale d'un snapshot « valeur inconnue ».
    pub max_snapshot_bytes: u64,
    /// Nombre maximal d'étapes d'historique conservées.
    pub max_history: usize,
}

impl ScanOptions {
    pub fn new(scan_type: ScanType) -> Self {
        Self {
            scan_type,
            aligned: true,
            region_filter: RegionFilter::default(),
            address_range: None,
            float_tolerance: true,
            block_size: DEFAULT_BLOCK_SIZE,
            spill_threshold: DEFAULT_SPILL_THRESHOLD,
            temp_dir: None,
            max_snapshot_bytes: DEFAULT_MAX_SNAPSHOT_BYTES,
            max_history: 32,
        }
    }
}

/// Type de comparaison. Les valeurs sont gardées telles que saisies (la
/// tolérance des flottants dépend du nombre de décimales saisies).
#[derive(Debug, Clone, PartialEq)]
pub enum ScanMode {
    Exact(String),
    /// Entre deux valeurs, bornes incluses.
    Between(String, String),
    GreaterThan(String),
    LessThan(String),
    /// Premier scan seulement : snapshot des régions.
    Unknown,
    // Scans suivants :
    Increased,
    Decreased,
    IncreasedBy(String),
    DecreasedBy(String),
    Changed,
    Unchanged,
}

impl ScanMode {
    pub fn allowed_first(&self) -> bool {
        matches!(
            self,
            Self::Exact(_)
                | Self::Between(..)
                | Self::GreaterThan(_)
                | Self::LessThan(_)
                | Self::Unknown
        )
    }

    pub fn allowed_next(&self) -> bool {
        !matches!(self, Self::Unknown)
    }

    /// Libellé français pour l'historique (fil d'Ariane).
    pub fn label(&self) -> String {
        match self {
            Self::Exact(v) => format!("Exacte {v}"),
            Self::Between(a, b) => format!("Entre {a} et {b}"),
            Self::GreaterThan(v) => format!("Plus grand que {v}"),
            Self::LessThan(v) => format!("Plus petit que {v}"),
            Self::Unknown => "Inconnue".into(),
            Self::Increased => "A augmenté".into(),
            Self::Decreased => "A diminué".into(),
            Self::IncreasedBy(v) => format!("A augmenté de {v}"),
            Self::DecreasedBy(v) => format!("A diminué de {v}"),
            Self::Changed => "A changé".into(),
            Self::Unchanged => "Inchangée".into(),
        }
    }
}

// ---------------------------------------------------------------------------
// Comparaison numérique
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
enum Num {
    I(i128),
    F(f64),
}

impl Num {
    fn cmp(self, o: Num) -> Option<Ordering> {
        match (self, o) {
            (Num::I(a), Num::I(b)) => Some(a.cmp(&b)),
            (Num::F(a), Num::F(b)) => a.partial_cmp(&b),
            _ => None,
        }
    }

    fn as_f64(self) -> f64 {
        match self {
            Num::I(i) => i as f64,
            Num::F(f) => f,
        }
    }

    fn sub(self, o: Num) -> Num {
        match (self, o) {
            (Num::I(a), Num::I(b)) => Num::I(a - b),
            (a, b) => Num::F(a.as_f64() - b.as_f64()),
        }
    }
}

fn load(ty: ValueType, b: &[u8]) -> Num {
    fn arr<const N: usize>(b: &[u8]) -> [u8; N] {
        let mut a = [0u8; N];
        let n = N.min(b.len());
        a[..n].copy_from_slice(&b[..n]);
        a
    }
    match ty {
        ValueType::U8 => Num::I(arr::<1>(b)[0] as i128),
        ValueType::I8 => Num::I(i8::from_le_bytes(arr(b)) as i128),
        ValueType::U16 => Num::I(u16::from_le_bytes(arr(b)) as i128),
        ValueType::I16 => Num::I(i16::from_le_bytes(arr(b)) as i128),
        ValueType::U32 => Num::I(u32::from_le_bytes(arr(b)) as i128),
        ValueType::I32 => Num::I(i32::from_le_bytes(arr(b)) as i128),
        ValueType::U64 => Num::I(u64::from_le_bytes(arr(b)) as i128),
        ValueType::I64 => Num::I(i64::from_le_bytes(arr(b)) as i128),
        ValueType::F32 => Num::F(f32::from_le_bytes(arr(b)) as f64),
        ValueType::F64 => Num::F(f64::from_le_bytes(arr(b))),
    }
}

fn type_tag(ty: ValueType) -> u8 {
    ValueType::ALL.iter().position(|t| *t == ty).unwrap_or(0) as u8
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cmp {
    Exact,
    Between,
    Greater,
    Less,
    Unknown,
    Increased,
    Decreased,
    IncBy,
    DecBy,
    Changed,
    Unchanged,
}

#[derive(Debug, Clone)]
struct NumMatcher {
    ty: ValueType,
    cmp: Cmp,
    a: Num,
    b: Num,
    exact: Vec<u8>,
    /// Intervalle `[bas, haut[` (flottants avec tolérance : valeur exacte ou delta).
    range: Option<(f64, f64)>,
}

impl NumMatcher {
    fn new(ty: ValueType, mode: &ScanMode, tolerance: bool) -> Result<Self> {
        let parse = |s: &str| -> Result<Num> {
            let v = Value::parse(ty, s)?;
            Ok(load(ty, &v.to_bytes()))
        };
        let zero = Num::I(0);
        let mut m = Self {
            ty,
            cmp: Cmp::Unknown,
            a: zero,
            b: zero,
            exact: Vec::new(),
            range: None,
        };
        let float_tol = ty.is_float() && tolerance;
        match mode {
            ScanMode::Exact(s) => {
                m.cmp = Cmp::Exact;
                m.a = parse(s)?;
                m.exact = Value::parse(ty, s)?.to_bytes();
                if float_tol {
                    m.range = Some(float_match_range(ty, s)?);
                }
            }
            ScanMode::Between(x, y) => {
                m.cmp = Cmp::Between;
                m.a = parse(x)?;
                m.b = parse(y)?;
                if m.a.cmp(m.b) == Some(Ordering::Greater) {
                    std::mem::swap(&mut m.a, &mut m.b);
                }
            }
            ScanMode::GreaterThan(x) => {
                m.cmp = Cmp::Greater;
                m.a = parse(x)?;
            }
            ScanMode::LessThan(x) => {
                m.cmp = Cmp::Less;
                m.a = parse(x)?;
            }
            ScanMode::IncreasedBy(x) | ScanMode::DecreasedBy(x) => {
                m.cmp = if matches!(mode, ScanMode::IncreasedBy(_)) {
                    Cmp::IncBy
                } else {
                    Cmp::DecBy
                };
                m.a = parse(x)?;
                if float_tol {
                    m.range = Some(float_match_range(ty, x)?);
                }
            }
            ScanMode::Increased => m.cmp = Cmp::Increased,
            ScanMode::Decreased => m.cmp = Cmp::Decreased,
            ScanMode::Changed => m.cmp = Cmp::Changed,
            ScanMode::Unchanged => m.cmp = Cmp::Unchanged,
            ScanMode::Unknown => m.cmp = Cmp::Unknown,
        }
        Ok(m)
    }

    fn test_first(&self, new: &[u8]) -> bool {
        match self.cmp {
            Cmp::Unknown => true,
            Cmp::Exact => match self.range {
                Some((lo, hi)) => {
                    let x = load(self.ty, new).as_f64();
                    x >= lo && x < hi
                }
                None => new == self.exact.as_slice(),
            },
            Cmp::Between => {
                let x = load(self.ty, new);
                matches!(x.cmp(self.a), Some(Ordering::Greater | Ordering::Equal))
                    && matches!(x.cmp(self.b), Some(Ordering::Less | Ordering::Equal))
            }
            Cmp::Greater => load(self.ty, new).cmp(self.a) == Some(Ordering::Greater),
            Cmp::Less => load(self.ty, new).cmp(self.a) == Some(Ordering::Less),
            _ => false,
        }
    }

    fn test_next(&self, old: &[u8], new: &[u8]) -> bool {
        match self.cmp {
            Cmp::Exact | Cmp::Between | Cmp::Greater | Cmp::Less | Cmp::Unknown => {
                self.test_first(new)
            }
            Cmp::Increased => load(self.ty, new).cmp(load(self.ty, old)) == Some(Ordering::Greater),
            Cmp::Decreased => load(self.ty, new).cmp(load(self.ty, old)) == Some(Ordering::Less),
            Cmp::IncBy | Cmp::DecBy => {
                let (o, n) = (load(self.ty, old), load(self.ty, new));
                let d = if self.cmp == Cmp::IncBy {
                    n.sub(o)
                } else {
                    o.sub(n)
                };
                match self.range {
                    Some((lo, hi)) => {
                        let x = d.as_f64();
                        x >= lo && x < hi
                    }
                    None => d.cmp(self.a) == Some(Ordering::Equal),
                }
            }
            Cmp::Changed => old != new,
            Cmp::Unchanged => old == new,
        }
    }
}

// ---------------------------------------------------------------------------
// Plans (comparaisons compilées)
// ---------------------------------------------------------------------------

enum KindTest {
    Num(NumMatcher),
    Text(Needle),
}

/// Une façon de lire la mémoire à chaque position (type + alignement + test).
struct Kind {
    tag: u8,
    len: usize,
    align: usize,
    test: KindTest,
}

impl Kind {
    fn test_first(&self, data: &[u8]) -> bool {
        match &self.test {
            KindTest::Num(m) => m.test_first(data),
            KindTest::Text(n) => n.matches(data),
        }
    }
}

struct FirstPlan {
    kinds: Vec<Kind>,
    vlen: usize,
}

impl FirstPlan {
    fn step(&self) -> usize {
        self.kinds.iter().map(|k| k.align).min().unwrap_or(1)
    }
    fn max_len(&self) -> usize {
        self.kinds.iter().map(|k| k.len).max().unwrap_or(1)
    }
}

fn align_for(opts: &ScanOptions, natural: usize) -> usize {
    if opts.aligned {
        natural.max(1)
    } else {
        1
    }
}

fn first_plan(opts: &ScanOptions, mode: &ScanMode) -> Result<FirstPlan> {
    if !mode.allowed_first() {
        return Err(Error::InvalidScan(format!(
            "« {} » n'est pas possible pour un premier scan",
            mode.label()
        )));
    }
    match opts.scan_type {
        ScanType::Num(ty) => Ok(FirstPlan {
            kinds: vec![Kind {
                tag: type_tag(ty),
                len: ty.size(),
                align: align_for(opts, ty.size()),
                test: KindTest::Num(NumMatcher::new(ty, mode, opts.float_tolerance)?),
            }],
            vlen: ty.size(),
        }),
        ScanType::AllInts => {
            if *mode == ScanMode::Unknown {
                return Err(Error::InvalidScan(
                    "la valeur inconnue n'est pas disponible avec « tous les entiers »".into(),
                ));
            }
            let pairs = [
                (ValueType::I8, ValueType::U8),
                (ValueType::I16, ValueType::U16),
                (ValueType::I32, ValueType::U32),
                (ValueType::I64, ValueType::U64),
            ];
            let mut kinds = Vec::new();
            let mut first_err = None;
            for (signed, unsigned) in pairs {
                let m = NumMatcher::new(signed, mode, false)
                    .or_else(|_| NumMatcher::new(unsigned, mode, false));
                match m {
                    Ok(m) => kinds.push(Kind {
                        tag: type_tag(m.ty),
                        len: m.ty.size(),
                        align: align_for(opts, m.ty.size()),
                        test: KindTest::Num(m),
                    }),
                    Err(e) => first_err = first_err.or(Some(e)),
                }
            }
            if kinds.is_empty() {
                return Err(first_err.unwrap_or(Error::InvalidScan("aucun type possible".into())));
            }
            Ok(FirstPlan { kinds, vlen: 8 })
        }
        ty @ (ScanType::Utf8 | ScanType::Utf16 | ScanType::Bytes) => {
            let ScanMode::Exact(s) = mode else {
                return Err(Error::InvalidScan(
                    "seule la valeur exacte est possible pour une chaîne ou une suite d'octets"
                        .into(),
                ));
            };
            let needle = Needle::parse(ty, s)?;
            let len = needle.len();
            Ok(FirstPlan {
                kinds: vec![Kind {
                    tag: TAG_TEXT,
                    len,
                    align: align_for(opts, ty.default_alignment()),
                    test: KindTest::Text(needle),
                }],
                vlen: len,
            })
        }
    }
}

enum TextNext {
    Exact(Needle),
    Changed,
    Unchanged,
}

struct NextPlan {
    vlen: usize,
    nums: Vec<Option<NumMatcher>>,
    text: Option<TextNext>,
}

impl NextPlan {
    fn tag_len(&self, tag: u8) -> usize {
        if tag == TAG_TEXT {
            self.vlen
        } else {
            ValueType::ALL[tag as usize % ValueType::ALL.len()].size()
        }
    }

    fn test(&self, tag: u8, old: &[u8], new: &[u8]) -> bool {
        if tag == TAG_TEXT {
            return match &self.text {
                Some(TextNext::Exact(n)) => n.matches(new),
                Some(TextNext::Changed) => old != new,
                Some(TextNext::Unchanged) => old == new,
                None => false,
            };
        }
        match self.nums.get(tag as usize) {
            Some(Some(m)) => m.test_next(old, new),
            _ => false,
        }
    }
}

fn next_plan(opts: &ScanOptions, mode: &ScanMode, vlen: usize) -> Result<NextPlan> {
    if !mode.allowed_next() {
        return Err(Error::InvalidScan(format!(
            "« {} » n'est pas possible pour un scan suivant",
            mode.label()
        )));
    }
    let mut plan = NextPlan {
        vlen,
        nums: vec![None; ValueType::ALL.len()],
        text: None,
    };
    match opts.scan_type {
        ScanType::Num(ty) => {
            plan.nums[type_tag(ty) as usize] =
                Some(NumMatcher::new(ty, mode, opts.float_tolerance)?);
        }
        ScanType::AllInts => {
            let mut first_err = None;
            for ty in ValueType::ALL.into_iter().filter(|t| !t.is_float()) {
                match NumMatcher::new(ty, mode, false) {
                    Ok(m) => plan.nums[type_tag(ty) as usize] = Some(m),
                    Err(e) => first_err = first_err.or(Some(e)),
                }
            }
            if plan.nums.iter().all(Option::is_none) {
                return Err(first_err.unwrap_or(Error::InvalidScan("aucun type possible".into())));
            }
        }
        ty => {
            plan.text = Some(match mode {
                ScanMode::Exact(s) => {
                    let n = Needle::parse(ty, s)?;
                    if n.len() != vlen {
                        return Err(Error::InvalidScan(format!(
                            "la nouvelle valeur fait {} octets, le scan en cours {vlen}",
                            n.len()
                        )));
                    }
                    TextNext::Exact(n)
                }
                ScanMode::Changed => TextNext::Changed,
                ScanMode::Unchanged => TextNext::Unchanged,
                _ => {
                    return Err(Error::InvalidScan(
                        "pour une chaîne ou une suite d'octets : exacte, changée ou inchangée"
                            .into(),
                    ))
                }
            });
        }
    }
    Ok(plan)
}

// ---------------------------------------------------------------------------
// Enregistrements
// ---------------------------------------------------------------------------

fn record_len(vlen: usize) -> usize {
    9 + 2 * vlen
}

fn push_record(out: &mut Vec<u8>, vlen: usize, addr: usize, tag: u8, value: &[u8], prev: &[u8]) {
    out.extend_from_slice(&(addr as u64).to_le_bytes());
    out.push(tag);
    for v in [value, prev] {
        let n = v.len().min(vlen);
        out.extend_from_slice(&v[..n]);
        out.resize(out.len() + vlen - n, 0);
    }
}

fn rec_addr(rec: &[u8]) -> usize {
    let mut a = [0u8; 8];
    a.copy_from_slice(&rec[..8]);
    u64::from_le_bytes(a) as usize
}

/// Un résultat de scan.
#[derive(Debug, Clone, PartialEq)]
pub struct ScanEntry {
    pub address: usize,
    /// Type effectif (jamais `AllInts`).
    pub ty: ScanType,
    pub value: Vec<u8>,
    pub previous: Vec<u8>,
}

impl ScanEntry {
    pub fn value_string(&self) -> String {
        self.ty.format(&self.value)
    }
    pub fn previous_string(&self) -> String {
        self.ty.format(&self.previous)
    }
    pub fn changed(&self) -> bool {
        self.value != self.previous
    }
    /// Relit la valeur actuelle à cette adresse (même taille que la valeur trouvée).
    pub fn read_current(&self, mem: &dyn ProcessMemory) -> Result<Vec<u8>> {
        crate::process::read_bytes(mem, self.address, self.value.len())
    }
}

/// Liste de résultats (RAM ou disque), accessible par pages.
pub struct ScanResults {
    store: ResultStore,
    vlen: usize,
    text_type: ScanType,
}

impl ScanResults {
    pub fn count(&self) -> u64 {
        self.store.count()
    }

    pub fn is_on_disk(&self) -> bool {
        self.store.is_on_disk()
    }

    /// Jusqu'à `len` résultats à partir de `offset` (0 = premier).
    pub fn page(&self, offset: u64, len: u64) -> Result<Vec<ScanEntry>> {
        let raw = self.store.page(offset, len)?;
        let rl = record_len(self.vlen);
        Ok(raw
            .chunks_exact(rl)
            .map(|rec| {
                let tag = rec[8];
                let (ty, n) = if tag == TAG_TEXT {
                    (self.text_type, self.vlen)
                } else {
                    let vt = ValueType::ALL[tag as usize % ValueType::ALL.len()];
                    (ScanType::Num(vt), vt.size())
                };
                let v0 = 9;
                let p0 = 9 + self.vlen;
                ScanEntry {
                    address: rec_addr(rec),
                    ty,
                    value: rec[v0..v0 + n].to_vec(),
                    previous: rec[p0..p0 + n].to_vec(),
                }
            })
            .collect())
    }
}

/// Copie d'un morceau de mémoire pour le scan « valeur inconnue ».
struct SnapChunk {
    addr: usize,
    data: Vec<u8>,
    /// Nombre de positions de départ couvertes par ce morceau.
    npos: usize,
}

struct Snapshot {
    chunks: Vec<SnapChunk>,
    bytes: u64,
}

enum ScanState {
    Snapshot(Snapshot),
    Results(Arc<ScanResults>),
}

// ---------------------------------------------------------------------------
// Parcours de la mémoire
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Job {
    base: usize,
    size: usize,
    /// Positions de départ `[start, end[` (décalages dans la région).
    start: usize,
    end: usize,
}

fn target_regions(mem: &dyn ProcessMemory, opts: &ScanOptions) -> Result<Vec<(usize, usize)>> {
    let mut regs = filter_regions(&mem.regions()?, &opts.region_filter);
    regs.sort_by_key(|r| r.base);
    let mut out = Vec::new();
    for r in regs {
        let (mut lo, mut hi) = (r.base, r.base.saturating_add(r.size));
        if let Some((a, b)) = opts.address_range {
            lo = lo.max(a);
            hi = hi.min(b);
        }
        if hi > lo {
            out.push((lo, hi - lo));
        }
    }
    Ok(out)
}

fn make_jobs(regions: &[(usize, usize)], block: usize) -> Vec<Job> {
    let span = block * BLOCKS_PER_JOB;
    let mut jobs = Vec::new();
    for &(base, size) in regions {
        let mut start = 0;
        while start < size {
            let end = (start + span).min(size);
            jobs.push(Job {
                base,
                size,
                start,
                end,
            });
            start = end;
        }
    }
    jobs
}

/// Lit le job bloc par bloc (avec `overlap` octets de recouvrement) et appelle
/// `f(décalage, données lues, nombre de positions)` ; `f` renvoie faux pour arrêter.
/// Une lecture en échec ignore le reste du job sans erreur.
fn for_each_block<F>(
    mem: &dyn ProcessMemory,
    job: Job,
    block: usize,
    overlap: usize,
    ctl: &ScanControl,
    mut f: F,
) where
    F: FnMut(usize, &[u8], usize) -> bool,
{
    let mut buf = vec![0u8; block + overlap];
    let mut off = job.start;
    while off < job.end {
        if ctl.is_cancelled() {
            return;
        }
        let limit = block.min(job.end - off);
        let want = (limit + overlap).min(job.size - off);
        match mem.read(job.base + off, &mut buf[..want]) {
            Ok(n) => {
                ctl.add_done(limit as u64);
                if !f(off, &buf[..n.min(want)], limit) {
                    ctl.add_done((job.end - off - limit) as u64);
                    return;
                }
            }
            Err(_) => {
                ctl.add_done((job.end - off) as u64);
                return;
            }
        }
        off += limit;
    }
}

fn scan_job_first(
    mem: &dyn ProcessMemory,
    job: Job,
    plan: &FirstPlan,
    block: usize,
    ctl: &ScanControl,
) -> Vec<u8> {
    let step = plan.step();
    let mut out = Vec::new();
    for_each_block(
        mem,
        job,
        block,
        plan.max_len() - 1,
        ctl,
        |off, data, limit| {
            let abs = job.base + off;
            let mut p = (step - abs % step) % step;
            while p < limit {
                for k in &plan.kinds {
                    if p + k.len <= data.len()
                        && (abs + p).is_multiple_of(k.align)
                        && k.test_first(&data[p..p + k.len])
                    {
                        push_record(
                            &mut out,
                            plan.vlen,
                            abs + p,
                            k.tag,
                            &data[p..p + k.len],
                            &data[p..p + k.len],
                        );
                    }
                }
                p += step;
            }
            true
        },
    );
    out
}

fn capture_job(
    mem: &dyn ProcessMemory,
    job: Job,
    len: usize,
    block: usize,
    ctl: &ScanControl,
) -> SnapChunk {
    let mut data = Vec::with_capacity(job.end - job.start + len);
    for_each_block(mem, job, block, len - 1, ctl, |off, buf, limit| {
        let last = off + limit == job.end;
        let keep = if last {
            buf.len()
        } else {
            buf.len().min(limit)
        };
        data.extend_from_slice(&buf[..keep]);
        // Lecture courte : la suite n'est pas fiable (les octets copiés restent valides).
        buf.len() >= limit
    });
    SnapChunk {
        addr: job.base + job.start,
        data,
        npos: job.end - job.start,
    }
}

struct NextCtx<'a> {
    ty: ValueType,
    matcher: &'a NumMatcher,
    vlen: usize,
    align: usize,
    block: usize,
}

fn scan_chunk_next(
    mem: &dyn ProcessMemory,
    chunk: &SnapChunk,
    cx: &NextCtx<'_>,
    ctl: &ScanControl,
) -> Vec<u8> {
    let len = cx.ty.size();
    let tag = type_tag(cx.ty);
    let job = Job {
        base: chunk.addr,
        size: chunk.data.len(),
        start: 0,
        end: chunk.npos.min(chunk.data.len()),
    };
    let mut out = Vec::new();
    for_each_block(mem, job, cx.block, len - 1, ctl, |off, data, limit| {
        let abs = chunk.addr + off;
        let mut p = (cx.align - abs % cx.align) % cx.align;
        while p < limit {
            if p + len <= data.len() && off + p + len <= chunk.data.len() {
                let old = &chunk.data[off + p..off + p + len];
                let new = &data[p..p + len];
                if cx.matcher.test_next(old, new) {
                    push_record(&mut out, cx.vlen, abs + p, tag, new, old);
                }
            }
            p += cx.align;
        }
        true
    });
    out
}

/// Traite un groupe d'enregistrements triés par adresse : lit par fenêtres contiguës.
fn next_group(
    mem: &dyn ProcessMemory,
    recs: &[u8],
    plan: &NextPlan,
    block: usize,
    ctl: &ScanControl,
) -> Vec<u8> {
    let vlen = plan.vlen;
    let rl = record_len(vlen);
    let n = recs.len() / rl;
    let rec = |i: usize| &recs[i * rl..(i + 1) * rl];
    let span = |i: usize| (rec_addr(rec(i)), plan.tag_len(rec(i)[8]));
    let mut out = Vec::new();
    let mut buf = Vec::new();
    let mut i = 0;
    while i < n {
        if ctl.is_cancelled() {
            break;
        }
        let (start, len0) = span(i);
        let mut end = start + len0;
        let mut j = i;
        while j + 1 < n {
            let (a, l) = span(j + 1);
            if a + l - start > block {
                break;
            }
            end = end.max(a + l);
            j += 1;
        }
        buf.resize(end - start, 0);
        let got = mem.read(start, &mut buf).unwrap_or(0);
        for k in i..=j {
            let r = rec(k);
            let (a, l) = span(k);
            let cur = &r[9..9 + l];
            if a - start + l <= got {
                let new = &buf[a - start..a - start + l];
                if plan.test(r[8], cur, new) {
                    push_record(&mut out, vlen, a, r[8], new, cur);
                }
            } else {
                // La fenêtre peut chevaucher deux régions (ou un trou) : la lecture groupée
                // s'arrête alors tôt. On relit ces adresses une par une plutôt que de les perdre.
                let mut one = vec![0u8; l];
                if mem.read(a, &mut one).ok() == Some(l) && plan.test(r[8], cur, &one) {
                    push_record(&mut out, vlen, a, r[8], &one, cur);
                }
            }
        }
        i = j + 1;
    }
    ctl.add_done(n as u64);
    out
}

// ---------------------------------------------------------------------------
// Session
// ---------------------------------------------------------------------------

/// État affiché par l'interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanStage {
    /// Aucun scan : un premier scan est attendu.
    New,
    /// Snapshot « valeur inconnue » : pas encore de liste d'adresses.
    Snapshot {
        bytes: u64,
    },
    Results {
        count: u64,
    },
}

struct Step {
    label: String,
    state: Arc<ScanState>,
}

/// Une série de scans successifs sur un processus.
pub struct ScanSession {
    mem: Arc<dyn ProcessMemory>,
    options: ScanOptions,
    steps: Vec<Step>,
}

impl ScanSession {
    pub fn new(mem: Arc<dyn ProcessMemory>, options: ScanOptions) -> Self {
        Self {
            mem,
            options,
            steps: Vec::new(),
        }
    }

    pub fn options(&self) -> &ScanOptions {
        &self.options
    }

    /// Modifie les options (réinitialise le scan en cours).
    pub fn set_options(&mut self, options: ScanOptions) {
        self.steps.clear();
        self.options = options;
    }

    pub fn memory(&self) -> &Arc<dyn ProcessMemory> {
        &self.mem
    }

    pub fn stage(&self) -> ScanStage {
        match self.steps.last().map(|s| &*s.state) {
            None => ScanStage::New,
            Some(ScanState::Snapshot(s)) => ScanStage::Snapshot { bytes: s.bytes },
            Some(ScanState::Results(r)) => ScanStage::Results { count: r.count() },
        }
    }

    /// Résultats courants (`None` avant le premier scan ou après un snapshot).
    pub fn results(&self) -> Option<Arc<ScanResults>> {
        match self.steps.last().map(|s| &*s.state) {
            Some(ScanState::Results(r)) => Some(r.clone()),
            _ => None,
        }
    }

    /// Nombre de résultats courants (0 si aucune liste).
    pub fn count(&self) -> u64 {
        self.results().map_or(0, |r| r.count())
    }

    pub fn page(&self, offset: u64, len: u64) -> Result<Vec<ScanEntry>> {
        match self.results() {
            Some(r) => r.page(offset, len),
            None => Ok(Vec::new()),
        }
    }

    /// Libellés de l'historique, du premier scan au dernier.
    pub fn history(&self) -> Vec<&str> {
        self.steps.iter().map(|s| s.label.as_str()).collect()
    }

    pub fn can_undo(&self) -> bool {
        !self.steps.is_empty()
    }

    /// Revient au scan précédent ; faux s'il n'y avait rien à annuler.
    pub fn undo(&mut self) -> bool {
        self.steps.pop().is_some()
    }

    /// Oublie tout (nouveau scan).
    pub fn reset(&mut self) {
        self.steps.clear();
    }

    fn push(&mut self, label: String, state: ScanState) {
        self.steps.push(Step {
            label,
            state: Arc::new(state),
        });
        let max = self.options.max_history.max(1);
        if self.steps.len() > max {
            self.steps.remove(0);
        }
    }

    fn new_store(&self, vlen: usize) -> ResultStore {
        ResultStore::new(
            record_len(vlen),
            self.options.spill_threshold,
            self.options.temp_dir.as_deref(),
        )
    }

    fn finish(&self, store: ResultStore, vlen: usize) -> ScanState {
        ScanState::Results(Arc::new(ScanResults {
            store,
            vlen,
            text_type: self.options.scan_type,
        }))
    }

    /// Premier scan (efface l'historique en cas de succès). En cas d'annulation
    /// ou d'erreur, l'état précédent est conservé.
    pub fn first_scan(&mut self, mode: &ScanMode, ctl: &ScanControl) -> Result<()> {
        let block = self.options.block_size.max(1);
        let mem = self.mem.clone();
        let mem: &dyn ProcessMemory = &*mem;
        let regions = target_regions(mem, &self.options)?;
        let total: u64 = regions.iter().map(|r| r.1 as u64).sum();
        let state = if *mode == ScanMode::Unknown {
            let ScanType::Num(ty) = self.options.scan_type else {
                return Err(Error::InvalidScan(
                    "la valeur inconnue exige un type numérique précis".into(),
                ));
            };
            if total > self.options.max_snapshot_bytes {
                return Err(Error::InvalidScan(format!(
                    "snapshot trop grand : {} Mio à copier, limite {} Mio (réduisez les régions ou la plage d'adresses)",
                    total >> 20,
                    self.options.max_snapshot_bytes >> 20
                )));
            }
            ctl.begin(total);
            let jobs = make_jobs(&regions, block);
            let chunks: Vec<SnapChunk> = jobs
                .par_iter()
                .map(|j| capture_job(mem, *j, ty.size(), block, ctl))
                .collect();
            if ctl.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let bytes = chunks.iter().map(|c| c.data.len() as u64).sum();
            ScanState::Snapshot(Snapshot { chunks, bytes })
        } else {
            let plan = first_plan(&self.options, mode)?;
            ctl.begin(total);
            let jobs = make_jobs(&regions, block);
            let mut store = self.new_store(plan.vlen);
            for batch in jobs.chunks(JOBS_PER_BATCH) {
                let outs: Vec<Vec<u8>> = batch
                    .par_iter()
                    .map(|j| scan_job_first(mem, *j, &plan, block, ctl))
                    .collect();
                if ctl.is_cancelled() {
                    return Err(Error::Cancelled);
                }
                for o in outs {
                    store.append(&o)?;
                }
            }
            self.finish(store, plan.vlen)
        };
        self.steps.clear();
        self.push(mode.label(), state);
        Ok(())
    }

    /// Scan suivant : filtre les résultats (ou le snapshot) courants.
    pub fn next_scan(&mut self, mode: &ScanMode, ctl: &ScanControl) -> Result<()> {
        let block = self.options.block_size.max(1);
        let prev = self.steps.last().map(|s| s.state.clone()).ok_or_else(|| {
            Error::InvalidScan("aucun scan en cours : faites un premier scan".into())
        })?;
        let mem = self.mem.clone();
        let mem: &dyn ProcessMemory = &*mem;
        let state = match &*prev {
            ScanState::Snapshot(snap) => {
                let ScanType::Num(ty) = self.options.scan_type else {
                    return Err(Error::InvalidScan(
                        "type incompatible avec le snapshot".into(),
                    ));
                };
                let plan = next_plan(&self.options, mode, ty.size())?;
                let matcher = plan.nums[type_tag(ty) as usize]
                    .clone()
                    .ok_or_else(|| Error::InvalidScan("comparaison impossible".into()))?;
                let cx = NextCtx {
                    ty,
                    matcher: &matcher,
                    vlen: plan.vlen,
                    align: align_for(&self.options, ty.size()),
                    block,
                };
                ctl.begin(snap.chunks.iter().map(|c| c.npos as u64).sum());
                let mut store = self.new_store(plan.vlen);
                for batch in snap.chunks.chunks(JOBS_PER_BATCH) {
                    let outs: Vec<Vec<u8>> = batch
                        .par_iter()
                        .map(|c| scan_chunk_next(mem, c, &cx, ctl))
                        .collect();
                    if ctl.is_cancelled() {
                        return Err(Error::Cancelled);
                    }
                    for o in outs {
                        store.append(&o)?;
                    }
                }
                self.finish(store, plan.vlen)
            }
            ScanState::Results(res) => {
                let plan = next_plan(&self.options, mode, res.vlen)?;
                let rl = record_len(res.vlen);
                ctl.begin(res.count());
                let mut store = self.new_store(res.vlen);
                let mut offset = 0;
                while offset < res.count() {
                    let raw = res.store.page(offset, NEXT_PAGE)?;
                    offset += (raw.len() / rl) as u64;
                    let outs: Vec<Vec<u8>> = raw
                        .par_chunks(NEXT_GROUP * rl)
                        .map(|g| next_group(mem, g, &plan, block, ctl))
                        .collect();
                    if ctl.is_cancelled() {
                        return Err(Error::Cancelled);
                    }
                    for o in outs {
                        store.append(&o)?;
                    }
                }
                self.finish(store, res.vlen)
            }
        };
        self.push(mode.label(), state);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::MockMemory;
    use crate::platform::RegionKind;

    const BASE: usize = 0x10_000;

    fn mem(size: usize) -> Arc<MockMemory> {
        Arc::new(MockMemory::single_rw(BASE, size))
    }

    fn session(m: &Arc<MockMemory>, ty: ScanType) -> ScanSession {
        ScanSession::new(m.clone(), ScanOptions::new(ty))
    }

    fn i32t() -> ScanType {
        ScanType::Num(ValueType::I32)
    }

    fn ex(s: &str) -> ScanMode {
        ScanMode::Exact(s.into())
    }

    fn addrs(s: &ScanSession) -> Vec<usize> {
        s.page(0, u64::MAX)
            .unwrap()
            .iter()
            .map(|e| e.address)
            .collect()
    }

    fn put_i32(m: &MockMemory, off: usize, v: i32) {
        m.poke_value(BASE + off, &Value::I32(v)).unwrap();
    }

    #[test]
    fn next_scan_window_across_two_regions() {
        // Deux régions contiguës : la fenêtre de lecture d'un scan suivant les chevauche.
        let m = Arc::new(MockMemory::from_regions(vec![
            (BASE, vec![0u8; 0x1000], 0x04, RegionKind::Private),
            (BASE + 0x1000, vec![0u8; 0x1000], 0x04, RegionKind::Private),
        ]));
        m.poke_value(BASE + 0xFF0, &Value::I32(100)).unwrap();
        m.poke_value(BASE + 0x1010, &Value::I32(100)).unwrap();
        let mut s = session(&m, i32t());
        let ctl = ScanControl::new();
        s.first_scan(&ex("100"), &ctl).unwrap();
        assert_eq!(s.count(), 2);
        m.poke_value(BASE + 0xFF0, &Value::I32(93)).unwrap();
        m.poke_value(BASE + 0x1010, &Value::I32(93)).unwrap();
        s.next_scan(&ScanMode::Decreased, &ctl).unwrap();
        assert_eq!(addrs(&s), vec![BASE + 0xFF0, BASE + 0x1010]);
    }

    #[test]
    fn read_current_follows_memory() {
        let m = mem(0x1000);
        put_i32(&m, 0x40, 100);
        let mut s = session(&m, i32t());
        s.first_scan(&ex("100"), &ScanControl::new()).unwrap();
        let e = s.page(0, 1).unwrap().remove(0);
        put_i32(&m, 0x40, 42);
        assert_eq!(e.ty.format(&e.read_current(&*m).unwrap()), "42");
        m.remove_region(BASE);
        assert!(e.read_current(&*m).is_err());
    }

    #[test]
    fn exact_first_scan_and_next_modes() {
        let m = mem(0x1000);
        put_i32(&m, 0x10, 100);
        put_i32(&m, 0x20, 100);
        put_i32(&m, 0x30, 7);
        let mut s = session(&m, i32t());
        let ctl = ScanControl::new();
        s.first_scan(&ex("100"), &ctl).unwrap();
        assert_eq!(addrs(&s), vec![BASE + 0x10, BASE + 0x20]);
        assert_eq!(ctl.total(), 0x1000);
        assert_eq!(ctl.done(), 0x1000);

        put_i32(&m, 0x10, 93);
        s.next_scan(&ScanMode::Decreased, &ctl).unwrap();
        let p = s.page(0, 10).unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].address, BASE + 0x10);
        assert_eq!(p[0].value_string(), "93");
        assert_eq!(p[0].previous_string(), "100");
        assert!(p[0].changed());
        assert_eq!(s.history(), vec!["Exacte 100", "A diminué"]);
    }

    #[test]
    fn next_modes_each() {
        let m = mem(0x1000);
        for (i, v) in [10, 10, 10, 10, 10, 10].iter().enumerate() {
            put_i32(&m, i * 4, *v);
        }
        let mut s = session(&m, i32t());
        let ctl = ScanControl::new();
        s.first_scan(&ex("10"), &ctl).unwrap();
        assert_eq!(s.count(), 6);
        // 0:+5  1:-3  2:same  3:+1  4:-5  5:same
        for (i, v) in [15, 7, 10, 11, 5, 10].iter().enumerate() {
            put_i32(&m, i * 4, *v);
        }
        let run = |s: &mut ScanSession, mode: ScanMode| {
            s.next_scan(&mode, &ctl).unwrap();
            let r: Vec<usize> = addrs(s).iter().map(|a| (a - BASE) / 4).collect();
            s.undo();
            r
        };
        assert_eq!(run(&mut s, ScanMode::Increased), vec![0, 3]);
        assert_eq!(run(&mut s, ScanMode::Decreased), vec![1, 4]);
        assert_eq!(run(&mut s, ScanMode::IncreasedBy("5".into())), vec![0]);
        assert_eq!(run(&mut s, ScanMode::DecreasedBy("5".into())), vec![4]);
        assert_eq!(run(&mut s, ScanMode::Changed), vec![0, 1, 3, 4]);
        assert_eq!(run(&mut s, ScanMode::Unchanged), vec![2, 5]);
        assert_eq!(run(&mut s, ex("11")), vec![3]);
        assert_eq!(
            run(&mut s, ScanMode::Between("6".into(), "11".into())),
            vec![1, 2, 3, 5]
        );
        // bornes inversées acceptées
        assert_eq!(
            run(&mut s, ScanMode::Between("11".into(), "6".into())),
            vec![1, 2, 3, 5]
        );
        assert!(s.next_scan(&ScanMode::Unknown, &ctl).is_err());
    }

    #[test]
    fn first_scan_between_greater_less() {
        let m = mem(0x100);
        for (i, v) in [1, 5, 10, -3, 20].iter().enumerate() {
            put_i32(&m, i * 4, *v);
        }
        let mut s = session(&m, i32t());
        let ctl = ScanControl::new();
        let idx = |s: &ScanSession| -> Vec<usize> {
            addrs(s).iter().map(|a| (a - BASE) / 4).collect::<Vec<_>>()
        };
        s.first_scan(&ScanMode::Between("5".into(), "10".into()), &ctl)
            .unwrap();
        assert_eq!(idx(&s), vec![1, 2]);
        s.first_scan(&ScanMode::GreaterThan("5".into()), &ctl)
            .unwrap();
        // les cases vides (0) ne sont pas > 5
        assert_eq!(idx(&s), vec![2, 4]);
        s.first_scan(&ScanMode::LessThan("1".into()), &ctl).unwrap();
        assert!(idx(&s).contains(&3));
        assert!(!idx(&s).contains(&0));
        assert!(s.first_scan(&ScanMode::Increased, &ctl).is_err());
        // l'échec n'a pas détruit l'état
        assert!(s.count() > 0);
    }

    #[test]
    fn unknown_then_decreased_then_undo() {
        let m = mem(0x1000);
        put_i32(&m, 0x40, 50);
        put_i32(&m, 0x44, 60);
        let mut s = session(&m, i32t());
        let ctl = ScanControl::new();
        s.first_scan(&ScanMode::Unknown, &ctl).unwrap();
        assert_eq!(s.stage(), ScanStage::Snapshot { bytes: 0x1000 });
        assert_eq!(s.count(), 0);
        put_i32(&m, 0x40, 49);
        put_i32(&m, 0x44, 61);
        s.next_scan(&ScanMode::Decreased, &ctl).unwrap();
        assert_eq!(addrs(&s), vec![BASE + 0x40]);
        s.next_scan(&ScanMode::Unchanged, &ctl).unwrap();
        assert_eq!(addrs(&s), vec![BASE + 0x40]);
        assert_eq!(s.history(), vec!["Inconnue", "A diminué", "Inchangée"]);
        assert!(s.undo());
        assert_eq!(s.stage(), ScanStage::Results { count: 1 });
        assert!(s.undo());
        assert_eq!(s.stage(), ScanStage::Snapshot { bytes: 0x1000 });
        // depuis le snapshot, on peut refaire un autre filtre
        s.next_scan(&ScanMode::Increased, &ctl).unwrap();
        assert_eq!(addrs(&s), vec![BASE + 0x44]);
        assert!(s.undo());
        assert!(s.undo());
        assert!(!s.undo());
        assert_eq!(s.stage(), ScanStage::New);
        assert!(s.next_scan(&ScanMode::Changed, &ctl).is_err());
        s.first_scan(&ex("49"), &ctl).unwrap();
        s.reset();
        assert_eq!(s.stage(), ScanStage::New);
    }

    #[test]
    fn unknown_snapshot_limits_and_types() {
        let m = mem(0x1000);
        let ctl = ScanControl::new();
        let mut o = ScanOptions::new(i32t());
        o.max_snapshot_bytes = 0x800;
        let mut s = ScanSession::new(m.clone(), o);
        let e = s.first_scan(&ScanMode::Unknown, &ctl).unwrap_err();
        assert!(e.to_string().contains("snapshot trop grand"));
        let mut s = session(&m, ScanType::Utf8);
        assert!(s.first_scan(&ScanMode::Unknown, &ctl).is_err());
        let mut s = session(&m, ScanType::AllInts);
        assert!(s.first_scan(&ScanMode::Unknown, &ctl).is_err());
    }

    #[test]
    fn float_tolerance_scan() {
        let m = mem(0x100);
        let vals = [1.5f32, 1.45, 1.549, 1.55, 1.44, 3.0];
        for (i, v) in vals.iter().enumerate() {
            m.poke_value(BASE + i * 4, &Value::F32(*v)).unwrap();
        }
        let ctl = ScanControl::new();
        let mut s = session(&m, ScanType::Num(ValueType::F32));
        s.first_scan(&ex("1.5"), &ctl).unwrap();
        let idx: Vec<usize> = addrs(&s).iter().map(|a| (a - BASE) / 4).collect();
        assert_eq!(idx, vec![0, 1, 2]);
        // « 3 » : [2.5, 3.5[
        s.first_scan(&ex("3"), &ctl).unwrap();
        assert_eq!(addrs(&s), vec![BASE + 20]);
        // sans tolérance : égalité stricte
        let mut o = ScanOptions::new(ScanType::Num(ValueType::F32));
        o.float_tolerance = false;
        let mut s = ScanSession::new(m.clone(), o);
        s.first_scan(&ex("1.5"), &ctl).unwrap();
        assert_eq!(addrs(&s), vec![BASE]);
    }

    #[test]
    fn float_unknown_increased_and_by() {
        let m = mem(0x100);
        m.poke_value(BASE + 8, &Value::F32(1.5)).unwrap();
        let ctl = ScanControl::new();
        let mut s = session(&m, ScanType::Num(ValueType::F32));
        s.first_scan(&ScanMode::Unknown, &ctl).unwrap();
        m.poke_value(BASE + 8, &Value::F32(3.0)).unwrap();
        s.next_scan(&ScanMode::Increased, &ctl).unwrap();
        assert_eq!(addrs(&s), vec![BASE + 8]);
        s.next_scan(&ScanMode::Unchanged, &ctl).unwrap();
        assert_eq!(s.count(), 1);
        m.poke_value(BASE + 8, &Value::F32(4.5)).unwrap();
        s.next_scan(&ScanMode::IncreasedBy("1.5".into()), &ctl)
            .unwrap();
        assert_eq!(s.count(), 1);
        m.poke_value(BASE + 8, &Value::F32(f32::NAN)).unwrap();
        s.next_scan(&ScanMode::Increased, &ctl).unwrap();
        assert_eq!(s.count(), 0);
    }

    #[test]
    fn alignment_default_and_unaligned() {
        let m = mem(0x100);
        put_i32(&m, 0x10, 77);
        m.poke(BASE + 0x23, &77i32.to_le_bytes()).unwrap(); // non aligné
        let ctl = ScanControl::new();
        let mut s = session(&m, i32t());
        s.first_scan(&ex("77"), &ctl).unwrap();
        assert_eq!(addrs(&s), vec![BASE + 0x10]);
        let mut o = ScanOptions::new(i32t());
        o.aligned = false;
        let mut s = ScanSession::new(m.clone(), o);
        s.first_scan(&ex("77"), &ctl).unwrap();
        assert_eq!(addrs(&s), vec![BASE + 0x10, BASE + 0x23]);
        // le scan suivant sur liste non alignée relit bien
        put_i32(&m, 0x10, 78);
        s.next_scan(&ScanMode::Unchanged, &ctl).unwrap();
        assert_eq!(addrs(&s), vec![BASE + 0x23]);
    }

    #[test]
    fn value_straddling_two_blocks() {
        // blocs de 16 octets : la valeur en 0x0E déborde sur le bloc suivant.
        for (off, aligned) in [
            (0x0Cusize, true),
            (0x0E, false),
            (0x0F, false),
            (0x1D, false),
        ] {
            let m = mem(0x100);
            m.poke(BASE + off, &0x1234_5678i32.to_le_bytes()).unwrap();
            let mut o = ScanOptions::new(i32t());
            o.block_size = 16;
            o.aligned = aligned;
            let mut s = ScanSession::new(m.clone(), o);
            s.first_scan(&ex("0x12345678"), &ScanControl::new())
                .unwrap();
            assert_eq!(addrs(&s), vec![BASE + off], "offset {off:#x}");
        }
        // Pas de doublon ni de perte avec une chaîne à cheval.
        let m = mem(0x100);
        m.poke(BASE + 14, b"Hero").unwrap();
        let mut o = ScanOptions::new(ScanType::Utf8);
        o.block_size = 16;
        let mut s = ScanSession::new(m.clone(), o);
        s.first_scan(&ex("Hero"), &ScanControl::new()).unwrap();
        assert_eq!(addrs(&s), vec![BASE + 14]);
        // Valeur au tout dernier octet possible de la région.
        let m = mem(0x40);
        m.poke(BASE + 0x3C, &9i32.to_le_bytes()).unwrap();
        let mut o = ScanOptions::new(i32t());
        o.block_size = 16;
        let mut s = ScanSession::new(m.clone(), o);
        s.first_scan(&ex("9"), &ScanControl::new()).unwrap();
        assert_eq!(addrs(&s), vec![BASE + 0x3C]);
    }

    #[test]
    fn snapshot_with_small_blocks_and_straddle() {
        let m = mem(0x100);
        put_i32(&m, 0x0C, 1);
        put_i32(&m, 0x10, 1);
        let mut o = ScanOptions::new(i32t());
        o.block_size = 8;
        let mut s = ScanSession::new(m.clone(), o);
        let ctl = ScanControl::new();
        s.first_scan(&ScanMode::Unknown, &ctl).unwrap();
        put_i32(&m, 0x0C, 2);
        put_i32(&m, 0x10, 0);
        s.next_scan(&ScanMode::Increased, &ctl).unwrap();
        assert_eq!(addrs(&s), vec![BASE + 0x0C]);
    }

    #[test]
    fn all_integers() {
        let m = mem(0x100);
        m.poke(BASE + 0x10, &[100]).unwrap();
        m.poke(BASE + 0x20, &100i16.to_le_bytes()).unwrap();
        m.poke(BASE + 0x30, &100i32.to_le_bytes()).unwrap();
        m.poke(BASE + 0x40, &100i64.to_le_bytes()).unwrap();
        let ctl = ScanControl::new();
        let mut s = session(&m, ScanType::AllInts);
        s.first_scan(&ex("100"), &ctl).unwrap();
        let types: Vec<(usize, ScanType)> = s
            .page(0, 100)
            .unwrap()
            .iter()
            .map(|e| (e.address - BASE, e.ty))
            .collect();
        let find = |off: usize, ty: ValueType| types.contains(&(off, ScanType::Num(ty)));
        assert!(find(0x10, ValueType::I8));
        assert!(find(0x20, ValueType::I16));
        assert!(find(0x30, ValueType::I32));
        assert!(find(0x40, ValueType::I64));
        // un scan suivant garde le type de chaque résultat
        m.poke(BASE + 0x30, &99i32.to_le_bytes()).unwrap();
        s.next_scan(&ScanMode::Decreased, &ctl).unwrap();
        // Plusieurs lectures du même octet peuvent survivre (i8, i16, i32 à 0x30).
        let p = s.page(0, 100).unwrap();
        assert!(p.iter().all(|e| e.address == BASE + 0x30));
        let e32 = p
            .iter()
            .find(|e| e.ty == ScanType::Num(ValueType::I32))
            .unwrap();
        assert_eq!(e32.value_string(), "99");
        assert_eq!(e32.previous_string(), "100");
        // valeur > i8 : choisit le non signé
        s.first_scan(&ex("200"), &ctl).unwrap();
        m.poke(BASE + 0x50, &[200]).unwrap();
        s.first_scan(&ex("200"), &ctl).unwrap();
        assert!(s
            .page(0, 100)
            .unwrap()
            .iter()
            .any(|e| e.address == BASE + 0x50 && e.ty == ScanType::Num(ValueType::U8)));
    }

    #[test]
    fn strings_and_bytes() {
        let m = mem(0x200);
        m.poke(BASE + 0x10, b"Hero").unwrap();
        m.poke(
            BASE + 0x21,
            "Hero"
                .encode_utf16()
                .flat_map(|u| u.to_le_bytes())
                .collect::<Vec<_>>()
                .as_slice(),
        )
        .unwrap();
        m.poke(BASE + 0x40, &[0x48, 0x8B, 0x05, 0x89, 0x00])
            .unwrap();
        m.poke(BASE + 0x60, &[0x48, 0x8B, 0xAA, 0x89, 0x00])
            .unwrap();
        let ctl = ScanControl::new();
        let mut s = session(&m, ScanType::Utf8);
        s.first_scan(&ex("Hero"), &ctl).unwrap();
        assert_eq!(addrs(&s), vec![BASE + 0x10]);
        assert_eq!(s.page(0, 1).unwrap()[0].value_string(), "Hero");
        // changé / inchangé
        m.poke(BASE + 0x10, b"Zero").unwrap();
        s.next_scan(&ScanMode::Changed, &ctl).unwrap();
        assert_eq!(s.page(0, 1).unwrap()[0].value_string(), "Zero");
        assert_eq!(s.page(0, 1).unwrap()[0].previous_string(), "Hero");
        assert!(s.next_scan(&ScanMode::Increased, &ctl).is_err());
        assert!(s.next_scan(&ex("Longer"), &ctl).is_err());
        s.next_scan(&ex("Zero"), &ctl).unwrap();
        assert_eq!(s.count(), 1);

        // UTF-16 : trouvée à 0x21 (alignement 1 requis pour la voir)
        let mut s = session(&m, ScanType::Utf16);
        s.first_scan(&ex("Hero"), &ctl).unwrap();
        assert_eq!(s.count(), 0);
        let mut o = ScanOptions::new(ScanType::Utf16);
        o.aligned = false;
        let mut s = ScanSession::new(m.clone(), o);
        s.first_scan(&ex("Hero"), &ctl).unwrap();
        assert_eq!(addrs(&s), vec![BASE + 0x21]);
        assert_eq!(s.page(0, 1).unwrap()[0].value_string(), "Hero");

        // Octets avec joker
        let mut s = session(&m, ScanType::Bytes);
        s.first_scan(&ex("48 8B ?? 89"), &ctl).unwrap();
        assert_eq!(addrs(&s), vec![BASE + 0x40, BASE + 0x60]);
        s.first_scan(&ex("48 8B 05"), &ctl).unwrap();
        assert_eq!(addrs(&s), vec![BASE + 0x40]);
        assert!(s
            .first_scan(&ScanMode::GreaterThan("1".into()), &ctl)
            .is_err());
    }

    #[test]
    fn unreadable_and_vanishing_regions_are_skipped() {
        let m = Arc::new(MockMemory::from_regions(vec![
            (0x1000, vec![0; 0x100], 0x04, RegionKind::Private),
            (0x2000, vec![0; 0x100], 0x04, RegionKind::Private),
            (0x3000, vec![0; 0x100], 0x04, RegionKind::Private),
        ]));
        for base in [0x1000usize, 0x2000, 0x3000] {
            m.poke(base + 8, &5i32.to_le_bytes()).unwrap();
        }
        m.set_readable(0x2000, false);
        let ctl = ScanControl::new();
        let mut s = session(&m, i32t());
        s.first_scan(&ex("5"), &ctl).unwrap();
        assert_eq!(addrs(&s), vec![0x1008, 0x3008]);
        assert_eq!(ctl.fraction(), 1.0);
        // La région 0x3000 disparaît entre deux scans : ses résultats tombent.
        m.remove_region(0x3000);
        s.next_scan(&ScanMode::Unchanged, &ctl).unwrap();
        assert_eq!(addrs(&s), vec![0x1008]);
        // Snapshot : région devenue illisible
        let m2 = Arc::new(MockMemory::from_regions(vec![
            (0x1000, vec![1; 0x100], 0x04, RegionKind::Private),
            (0x2000, vec![1; 0x100], 0x04, RegionKind::Private),
        ]));
        let mut s = session(&m2, i32t());
        s.first_scan(&ScanMode::Unknown, &ctl).unwrap();
        m2.remove_region(0x2000);
        s.next_scan(&ScanMode::Unchanged, &ctl).unwrap();
        assert!(addrs(&s).iter().all(|a| (0x1000..0x1100).contains(a)));
        assert_eq!(s.count(), 0x100 / 4);
    }

    #[test]
    fn region_filter_and_range() {
        let m = Arc::new(MockMemory::new());
        m.poke(0x1010, &5i32.to_le_bytes()).unwrap();
        m.poke(0x2010, &5i32.to_le_bytes()).unwrap(); // région en lecture seule
        m.poke(0x10010, &5i32.to_le_bytes()).unwrap();
        let ctl = ScanControl::new();
        let mut s = session(&m, i32t());
        s.first_scan(&ex("5"), &ctl).unwrap();
        assert_eq!(addrs(&s), vec![0x1010, 0x10010]);
        let mut o = ScanOptions::new(i32t());
        o.region_filter.writable_only = false;
        let mut s = ScanSession::new(m.clone(), o);
        s.first_scan(&ex("5"), &ctl).unwrap();
        assert_eq!(addrs(&s), vec![0x1010, 0x2010, 0x10010]);
        let mut o = ScanOptions::new(i32t());
        o.address_range = Some((0x1000, 0x1020));
        let mut s = ScanSession::new(m.clone(), o);
        s.first_scan(&ex("5"), &ctl).unwrap();
        assert_eq!(addrs(&s), vec![0x1010]);
    }

    #[test]
    fn cancellation_keeps_previous_state() {
        let m = mem(0x10000);
        put_i32(&m, 0x100, 5);
        let mut s = session(&m, i32t());
        let ctl = ScanControl::new();
        s.first_scan(&ex("5"), &ctl).unwrap();
        assert_eq!(s.count(), 1);
        let ctl2 = ScanControl::new();
        ctl2.cancel();
        assert!(matches!(
            s.first_scan(&ex("5"), &ctl2),
            Err(Error::Cancelled)
        ));
        assert!(matches!(
            s.next_scan(&ScanMode::Unchanged, &ctl2),
            Err(Error::Cancelled)
        ));
        assert!(matches!(
            s.first_scan(&ScanMode::Unknown, &ctl2),
            Err(Error::Cancelled)
        ));
        assert_eq!(s.count(), 1);
        assert_eq!(s.history(), vec!["Exacte 5"]);
        // reset du contrôle : on peut relancer
        ctl2.reset();
        s.next_scan(&ScanMode::Unchanged, &ctl2).unwrap();
        assert_eq!(s.count(), 1);
    }

    #[test]
    fn progress_from_another_thread() {
        let m = mem(1 << 20);
        let mut s = session(&m, i32t());
        let ctl = ScanControl::new();
        let c2 = ctl.clone();
        let h = std::thread::spawn(move || {
            while c2.total() == 0 {
                std::thread::yield_now();
            }
            c2.total()
        });
        s.first_scan(&ScanMode::Unknown, &ctl).unwrap();
        assert_eq!(h.join().unwrap(), 1 << 20);
        assert_eq!(ctl.done(), 1 << 20);
        assert_eq!(ctl.fraction(), 1.0);
    }

    #[test]
    fn spills_to_disk_with_low_threshold() {
        let dir = std::env::temp_dir().join(format!("crust-scan-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let m = mem(0x1000);
        for i in 0..100 {
            put_i32(&m, i * 4, 42);
        }
        let mut o = ScanOptions::new(i32t());
        o.spill_threshold = 10;
        o.temp_dir = Some(dir.clone());
        let mut s = ScanSession::new(m.clone(), o);
        let ctl = ScanControl::new();
        s.first_scan(&ex("42"), &ctl).unwrap();
        let r = s.results().unwrap();
        assert!(r.is_on_disk());
        assert_eq!(r.count(), 100);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        assert_eq!(s.page(97, 10).unwrap().len(), 3);
        assert_eq!(s.page(0, 1).unwrap()[0].address, BASE);
        // scan suivant depuis le disque
        for i in 0..50 {
            put_i32(&m, i * 4, 41);
        }
        s.next_scan(&ScanMode::Decreased, &ctl).unwrap();
        assert_eq!(s.count(), 50);
        assert_eq!(s.page(49, 1).unwrap()[0].address, BASE + 49 * 4);
        drop(r);
        drop(s);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn history_limit_and_set_options() {
        let m = mem(0x100);
        let mut o = ScanOptions::new(i32t());
        o.max_history = 2;
        let mut s = ScanSession::new(m.clone(), o);
        let ctl = ScanControl::new();
        s.first_scan(&ScanMode::GreaterThan("-1".into()), &ctl)
            .unwrap();
        s.next_scan(&ScanMode::Unchanged, &ctl).unwrap();
        s.next_scan(&ScanMode::Unchanged, &ctl).unwrap();
        assert_eq!(s.history().len(), 2);
        s.set_options(ScanOptions::new(ScanType::Utf8));
        assert_eq!(s.stage(), ScanStage::New);
        assert!(!s.can_undo());
    }

    #[test]
    fn invalid_inputs() {
        let m = mem(0x100);
        let ctl = ScanControl::new();
        let mut s = session(&m, ScanType::Num(ValueType::U8));
        assert!(s.first_scan(&ex("256"), &ctl).is_err());
        assert!(s.first_scan(&ex("abc"), &ctl).is_err());
        let mut s = session(&m, ScanType::Utf8);
        assert!(s.first_scan(&ex(""), &ctl).is_err());
        let mut s = session(&m, ScanType::AllInts);
        assert!(s.first_scan(&ex("99999999999999999999"), &ctl).is_err());
    }
}
