//! Pointeurs : chemins `"module"+offset -> +o1 -> +o2`, résolution niveau par niveau,
//! recherche de chaînes de pointeurs et filtrage après redémarrage de la cible.
//!
//! # Syntaxe d'un chemin
//!
//! ```text
//! "test-target.exe"+0x1234 -> +0x10 -> -0x8
//! ```
//!
//! - la **base** : `"module"+offset` (nom entre guillemets, insensible à la casse ; les
//!   guillemets sont facultatifs si le nom ne contient ni `+` ni `-` ni `>`), ou une adresse
//!   brute `0x7FF6…` ;
//! - puis zéro ou plusieurs **décalages** séparés par `->` (ou `→`) : `+0x10`, `-0x8`, `10`
//!   (toujours en hexadécimal, `0x` facultatif).
//!
//! Résolution : on part de l'adresse de base ; pour chaque décalage, on lit le pointeur stocké à
//! l'adresse courante puis on lui ajoute le décalage. L'adresse obtenue après le dernier
//! décalage est l'adresse finale (celle de la valeur).

use crate::platform::{MemoryRegion, ProcessMemory, RegionState};
use crate::process::{read_bytes, Arch, ModuleInfo};
use crate::region::{filter_regions, RegionFilter};
use crate::scan::ScanControl;
use crate::table::resolve_to_module;
use crate::value::parse_address;
use crate::{Error, Result};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

pub const DEFAULT_MAX_DEPTH: usize = 5;
pub const DEFAULT_MAX_OFFSET: usize = 0x1000;
pub const DEFAULT_MAX_RESULTS: usize = 10_000;
/// Entrées de la carte inverse (16 octets chacune) : 16 M ≈ 256 Mio au plus.
pub const DEFAULT_MAX_MAP_ENTRIES: usize = 16 * 1024 * 1024;
/// Adresses intermédiaires retenues pendant la remontée.
pub const DEFAULT_MAX_NODES: usize = 4 * 1024 * 1024;
const BLOCK_SIZE: usize = 64 * 1024;

/// Taille d'un pointeur dans le processus cible : 4 octets pour un processus 32 bits (WOW64).
pub fn pointer_size(arch: Arch) -> usize {
    if arch == Arch::X86 {
        4
    } else {
        8
    }
}

/// Lit un pointeur de `size` octets (4 ou 8), petit-boutiste.
pub fn read_pointer(mem: &dyn ProcessMemory, address: usize, size: usize) -> Result<usize> {
    let b = read_bytes(mem, address, size)?;
    Ok(decode_pointer(&b))
}

fn decode_pointer(b: &[u8]) -> usize {
    match b.len() {
        4 => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize,
        _ => {
            let mut a = [0u8; 8];
            a.copy_from_slice(&b[..8]);
            u64::from_le_bytes(a) as usize
        }
    }
}

// ---------------------------------------------------------------------------
// Chemin de pointeurs
// ---------------------------------------------------------------------------

/// Point de départ d'une chaîne.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Base {
    /// `module+offset` : suit le module quand Windows le charge ailleurs (ASLR).
    Module { name: String, offset: usize },
    /// Adresse brute (valable seulement pour ce lancement du programme).
    Absolute(usize),
}

impl Base {
    /// L'adresse de base dans le processus courant.
    pub fn address(&self, modules: &[ModuleInfo]) -> Result<usize> {
        match self {
            Base::Absolute(a) => Ok(*a),
            Base::Module { name, offset } => {
                let m = modules
                    .iter()
                    .find(|m| m.name.eq_ignore_ascii_case(name))
                    .ok_or_else(|| Error::InvalidAddress(format!("module introuvable : {name}")))?;
                m.base
                    .checked_add(*offset)
                    .ok_or_else(|| Error::InvalidAddress(format!("{name}+{offset:#x}")))
            }
        }
    }

    /// `module+offset` si `address` est dans un module, sinon l'adresse brute.
    pub fn from_address(address: usize, modules: &[ModuleInfo]) -> Base {
        match resolve_to_module(address, modules) {
            Some((name, offset)) => Base::Module {
                name: name.to_string(),
                offset,
            },
            None => Base::Absolute(address),
        }
    }
}

/// Un chemin de pointeurs : base + décalages. Sérialisé en JSON sous sa forme texte.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct PointerPath {
    pub base: Base,
    pub offsets: Vec<i64>,
}

fn fmt_offset(o: i64) -> String {
    if o < 0 {
        format!("-{:#x}", o.unsigned_abs())
    } else {
        format!("+{o:#x}")
    }
}

fn needs_quotes(name: &str) -> bool {
    name.is_empty() || name.contains("->") || name.contains(['+', '"', '→']) || name.trim() != name
}

impl fmt::Display for PointerPath {
    /// Forme canonique : `"test-target.exe"+0x1234 -> +0x10 -> -0x8`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.base {
            Base::Module { name, offset } => write!(f, "\"{name}\"+{offset:#x}")?,
            Base::Absolute(a) => write!(f, "{a:#x}")?,
        }
        for o in &self.offsets {
            write!(f, " -> {}", fmt_offset(*o))?;
        }
        Ok(())
    }
}

impl From<PointerPath> for String {
    fn from(p: PointerPath) -> String {
        p.to_string()
    }
}

impl TryFrom<String> for PointerPath {
    type Error = Error;
    fn try_from(s: String) -> Result<Self> {
        PointerPath::parse(&s)
    }
}

impl std::str::FromStr for PointerPath {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self> {
        PointerPath::parse(s)
    }
}

fn bad(s: &str, why: &str) -> Error {
    Error::InvalidAddress(format!("chemin de pointeurs « {s} » : {why}"))
}

/// Décalage `+0x10`, `-8`, `0x10`, `10` (hexadécimal).
pub fn parse_offset(s: &str) -> Result<i64> {
    let t = s.trim();
    let (neg, digits) = match t.strip_prefix('-') {
        Some(r) => (true, r.trim()),
        None => (false, t.strip_prefix('+').unwrap_or(t).trim()),
    };
    let digits = digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
        .unwrap_or(digits);
    if digits.is_empty() {
        return Err(bad(s, "décalage vide"));
    }
    let v = u64::from_str_radix(digits, 16).map_err(|_| bad(s, "décalage invalide"))?;
    let v = i64::try_from(v).map_err(|_| bad(s, "décalage trop grand"))?;
    Ok(if neg { -v } else { v })
}

fn parse_base(s: &str) -> Result<Base> {
    let t = s.trim();
    if t.is_empty() {
        return Err(bad(s, "base manquante"));
    }
    if let Some(rest) = t.strip_prefix('"') {
        let (name, after) = rest
            .split_once('"')
            .ok_or_else(|| bad(s, "guillemet fermant manquant"))?;
        let after = after.trim();
        let offset = if after.is_empty() {
            0
        } else {
            let off = after
                .strip_prefix('+')
                .ok_or_else(|| bad(s, "« + » attendu après le nom du module"))?;
            parse_address(off).map_err(|_| bad(s, "décalage du module invalide"))?
        };
        if name.is_empty() {
            return Err(bad(s, "nom de module vide"));
        }
        return Ok(Base::Module {
            name: name.to_string(),
            offset,
        });
    }
    match t.rsplit_once('+') {
        Some((left, off)) => {
            let off = parse_address(off).map_err(|_| bad(s, "décalage de la base invalide"))?;
            let left = left.trim();
            match parse_address(left) {
                Ok(a) => a
                    .checked_add(off)
                    .map(Base::Absolute)
                    .ok_or_else(|| bad(s, "adresse trop grande")),
                Err(_) if !left.is_empty() => Ok(Base::Module {
                    name: left.to_string(),
                    offset: off,
                }),
                Err(_) => Err(bad(s, "base manquante")),
            }
        }
        None => match parse_address(t) {
            Ok(a) => Ok(Base::Absolute(a)),
            Err(_) => Ok(Base::Module {
                name: t.to_string(),
                offset: 0,
            }),
        },
    }
}

impl PointerPath {
    pub fn new(base: Base, offsets: Vec<i64>) -> Self {
        Self { base, offsets }
    }

    /// Nombre de pointeurs à suivre (de décalages).
    pub fn depth(&self) -> usize {
        self.offsets.len()
    }

    /// Analyse la syntaxe décrite en tête de module (accepte aussi la forme courte de `short`).
    pub fn parse(s: &str) -> Result<Self> {
        let norm = s.replace('→', "->");
        // Le nom entre guillemets peut contenir « -> » : on le met de côté d'abord.
        let (head, tail) = if norm.trim_start().starts_with('"') {
            let start = norm.find('"').unwrap_or(0);
            let close = norm[start + 1..]
                .find('"')
                .map(|i| start + 1 + i)
                .ok_or_else(|| bad(s, "guillemet fermant manquant"))?;
            match norm[close..].find("->") {
                Some(i) => (&norm[..close + i], &norm[close + i + 2..]),
                None => (norm.as_str(), ""),
            }
        } else {
            match norm.find("->") {
                Some(i) => (&norm[..i], &norm[i + 2..]),
                None => (norm.as_str(), ""),
            }
        };
        let base = parse_base(head)?;
        let mut offsets = Vec::new();
        if head.len() < norm.len() {
            for part in tail.split("->") {
                offsets.push(parse_offset(part).map_err(|_| bad(s, "décalage invalide"))?);
            }
        }
        Ok(Self { base, offsets })
    }

    /// Forme courte pour l'affichage : `test-target.exe+0x1A2B → 10 → -8`.
    pub fn short(&self) -> String {
        let mut out = match &self.base {
            Base::Module { name, offset } if needs_quotes(name) => {
                format!("\"{name}\"+0x{offset:X}")
            }
            Base::Module { name, offset } => format!("{name}+0x{offset:X}"),
            Base::Absolute(a) => format!("0x{a:X}"),
        };
        for o in &self.offsets {
            if *o < 0 {
                out.push_str(&format!(" → -{:X}", o.unsigned_abs()));
            } else {
                out.push_str(&format!(" → {o:X}"));
            }
        }
        out
    }

    /// Fixe l'adresse de base pour ce processus (le module doit être chargé).
    pub fn bind(&self, modules: &[ModuleInfo], pointer_size: usize) -> Result<BoundPointer> {
        Ok(BoundPointer {
            path: self.clone(),
            base: self.base.address(modules)?,
            pointer_size,
        })
    }

    /// Résout le chemin niveau par niveau.
    pub fn resolve(
        &self,
        mem: &dyn ProcessMemory,
        modules: &[ModuleInfo],
        pointer_size: usize,
    ) -> Resolution {
        match self.base.address(modules) {
            Ok(base) => resolve_from(&self.offsets, base, mem, pointer_size),
            Err(e) => Resolution {
                base: None,
                steps: Vec::new(),
                address: None,
                error: Some(ResolveError {
                    level: 0,
                    message: e.to_string(),
                }),
            },
        }
    }

    /// Adresse finale, ou l'erreur du premier niveau qui échoue.
    pub fn resolve_address(
        &self,
        mem: &dyn ProcessMemory,
        modules: &[ModuleInfo],
        pointer_size: usize,
    ) -> Result<usize> {
        self.resolve(mem, modules, pointer_size).result()
    }
}

/// Un niveau de la résolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// Adresse où l'on lit le pointeur.
    pub at: usize,
    /// Pointeur lu (`None` si la lecture a échoué).
    pub read: Option<usize>,
    pub offset: i64,
    /// `read + offset` : l'adresse du niveau suivant (ou l'adresse finale).
    pub next: Option<usize>,
}

/// Le niveau qui a échoué : 0 = la base, `k` = le `k`-ième décalage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolveError {
    pub level: usize,
    pub message: String,
}

/// Le détail d'une résolution : chaque niveau calculé, jusqu'au premier échec inclus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolution {
    pub base: Option<usize>,
    pub steps: Vec<Step>,
    pub address: Option<usize>,
    pub error: Option<ResolveError>,
}

impl Resolution {
    pub fn result(&self) -> Result<usize> {
        match (&self.address, &self.error) {
            (Some(a), None) => Ok(*a),
            (_, Some(e)) => Err(Error::InvalidAddress(format!(
                "niveau {} : {}",
                e.level, e.message
            ))),
            (None, None) => Err(Error::InvalidAddress("chemin non résolu".into())),
        }
    }
}

/// Résout `offsets` à partir d'une adresse de base déjà connue.
pub fn resolve_from(
    offsets: &[i64],
    base: usize,
    mem: &dyn ProcessMemory,
    pointer_size: usize,
) -> Resolution {
    let mut steps = Vec::with_capacity(offsets.len());
    let mut at = base;
    for (i, &offset) in offsets.iter().enumerate() {
        let level = i + 1;
        let fail = |steps: Vec<Step>, message: String| Resolution {
            base: Some(base),
            steps,
            address: None,
            error: Some(ResolveError { level, message }),
        };
        let read = match read_pointer(mem, at, pointer_size) {
            Ok(v) => v,
            Err(e) => {
                steps.push(Step {
                    at,
                    read: None,
                    offset,
                    next: None,
                });
                return fail(steps, e.to_string());
            }
        };
        if read == 0 {
            steps.push(Step {
                at,
                read: Some(0),
                offset,
                next: None,
            });
            return fail(steps, format!("pointeur nul à l'adresse {at:#x}"));
        }
        let next = isize::try_from(offset)
            .ok()
            .and_then(|o| read.checked_add_signed(o));
        steps.push(Step {
            at,
            read: Some(read),
            offset,
            next,
        });
        match next {
            Some(n) => at = n,
            None => return fail(steps, "adresse hors limites".into()),
        }
    }
    Resolution {
        base: Some(base),
        steps,
        address: Some(at),
        error: None,
    }
}

/// Un chemin dont la base est fixée pour le processus courant : c'est la forme utilisée par
/// les adresses gardées et le gel (le module ne bouge pas tant que le processus vit).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BoundPointer {
    pub path: PointerPath,
    pub base: usize,
    pub pointer_size: usize,
}

impl BoundPointer {
    pub fn resolve(&self, mem: &dyn ProcessMemory) -> Resolution {
        resolve_from(&self.path.offsets, self.base, mem, self.pointer_size)
    }

    pub fn address(&self, mem: &dyn ProcessMemory) -> Result<usize> {
        self.resolve(mem).result()
    }
}

// ---------------------------------------------------------------------------
// Recherche de pointeurs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PointerScanOptions {
    /// Nombre maximal de pointeurs dans une chaîne.
    pub max_depth: usize,
    /// Décalage maximal ajouté à chaque pointeur.
    pub max_offset: usize,
    /// Accepte aussi des décalages négatifs (`-max_offset..=max_offset`).
    pub negative_offsets: bool,
    /// Nombre maximal de chaînes gardées.
    pub max_results: usize,
    /// 8 (64 bits) ou 4 (processus 32 bits).
    pub pointer_size: usize,
    /// Ne cherche les pointeurs que dans les régions inscriptibles (beaucoup plus rapide).
    pub writable_only: bool,
    /// Limite mémoire de la carte inverse (nombre d'entrées).
    pub max_map_entries: usize,
    /// Limite mémoire de la remontée (adresses intermédiaires).
    pub max_nodes: usize,
}

impl Default for PointerScanOptions {
    fn default() -> Self {
        Self {
            max_depth: DEFAULT_MAX_DEPTH,
            max_offset: DEFAULT_MAX_OFFSET,
            negative_offsets: false,
            max_results: DEFAULT_MAX_RESULTS,
            pointer_size: 8,
            writable_only: true,
            max_map_entries: DEFAULT_MAX_MAP_ENTRIES,
            max_nodes: DEFAULT_MAX_NODES,
        }
    }
}

mod hex_addr {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(a: &usize, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format!("{a:#x}"))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<usize, D::Error> {
        let s = String::deserialize(d)?;
        crate::value::parse_address(&s).map_err(serde::de::Error::custom)
    }
}

/// Résultat d'une recherche ; enregistrable en JSON pour filtrer après un redémarrage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PointerScanResults {
    pub version: u32,
    /// Nom du processus (indicatif).
    #[serde(default)]
    pub process: String,
    /// Adresse cherchée (valable pour le lancement où la recherche a eu lieu).
    #[serde(with = "hex_addr")]
    pub target: usize,
    #[serde(default)]
    pub options: PointerScanOptions,
    /// Chaînes trouvées, triées par profondeur.
    pub chains: Vec<PointerPath>,
    /// Une limite (résultats, mémoire) a été atteinte : la liste n'est pas complète.
    #[serde(default)]
    pub truncated: bool,
    /// Entrées de la carte inverse.
    #[serde(default)]
    pub map_entries: usize,
    /// Adresses intermédiaires visitées.
    #[serde(default)]
    pub nodes: usize,
}

pub const RESULTS_VERSION: u32 = 1;

impl PointerScanResults {
    pub fn to_json(&self) -> Result<String> {
        serde_json::to_string_pretty(self).map_err(|e| Error::InvalidFile(e.to_string()))
    }

    pub fn from_json(json: &str) -> Result<Self> {
        let r: Self = serde_json::from_str(json).map_err(|e| Error::InvalidFile(e.to_string()))?;
        if r.version != RESULTS_VERSION {
            return Err(Error::InvalidFile(format!(
                "version {} non supportée",
                r.version
            )));
        }
        Ok(r)
    }

    pub fn save(&self, path: &std::path::Path) -> Result<()> {
        std::fs::write(path, self.to_json()?)?;
        Ok(())
    }

    pub fn load(path: &std::path::Path) -> Result<Self> {
        Self::from_json(&std::fs::read_to_string(path)?)
    }
}

/// Plages `[début, fin[` triées et fusionnées des régions validées et lisibles : une valeur
/// n'est un pointeur candidat que si elle tombe dedans.
fn valid_ranges(regions: &[MemoryRegion]) -> Vec<(usize, usize)> {
    let mut v: Vec<(usize, usize)> = regions
        .iter()
        .filter(|r| {
            let p = &r.protection;
            r.state == RegionState::Commit && p.readable && !p.guard && !p.noaccess
        })
        .map(|r| (r.base, r.base.saturating_add(r.size)))
        .collect();
    v.sort_unstable();
    let mut out: Vec<(usize, usize)> = Vec::with_capacity(v.len());
    for (s, e) in v {
        match out.last_mut() {
            Some(last) if s <= last.1 => last.1 = last.1.max(e),
            _ => out.push((s, e)),
        }
    }
    out
}

fn in_ranges(ranges: &[(usize, usize)], v: usize) -> bool {
    let i = ranges.partition_point(|r| r.1 <= v);
    i < ranges.len() && ranges[i].0 <= v
}

/// La carte inverse : `(valeur du pointeur, adresse qui la contient)`, triée par valeur.
struct PointerMap {
    entries: Vec<(usize, usize)>,
}

impl PointerMap {
    /// Entrées dont la valeur est dans `[lo, hi]`.
    fn range(&self, lo: usize, hi: usize) -> &[(usize, usize)] {
        let a = self.entries.partition_point(|e| e.0 < lo);
        let b = self.entries.partition_point(|e| e.0 <= hi);
        &self.entries[a..b.max(a)]
    }
}

/// Construit la carte inverse en parallèle (une tâche par bloc de 64 Kio).
fn build_map(
    mem: &dyn ProcessMemory,
    opts: &PointerScanOptions,
    ctl: &ScanControl,
    search_share: u64,
) -> Result<(PointerMap, bool)> {
    let ps = opts.pointer_size;
    if ps != 4 && ps != 8 {
        return Err(Error::InvalidScan(format!(
            "taille de pointeur invalide : {ps}"
        )));
    }
    let regions = mem.regions()?;
    let ranges = valid_ranges(&regions);
    let scanned = filter_regions(
        &regions,
        &RegionFilter {
            writable_only: opts.writable_only,
            include_executable: false,
            ..RegionFilter::default()
        },
    );
    let jobs: Vec<(usize, usize)> = scanned
        .iter()
        .flat_map(|r| {
            (0..r.size)
                .step_by(BLOCK_SIZE)
                .map(move |off| (r.base + off, BLOCK_SIZE.min(r.size - off)))
        })
        .collect();
    let total: u64 = jobs.iter().map(|j| j.1 as u64).sum();
    ctl.begin(total + search_share);
    let count = AtomicUsize::new(0);
    let truncated = AtomicBool::new(false);
    let parts: Vec<Vec<(usize, usize)>> = jobs
        .par_iter()
        .map(|&(addr, len)| {
            let mut out = Vec::new();
            if ctl.is_cancelled() || truncated.load(Ordering::Relaxed) {
                return out;
            }
            let mut buf = vec![0u8; len];
            let n = mem.read(addr, &mut buf).unwrap_or(0);
            let mut i = 0;
            while i + ps <= n {
                let v = decode_pointer(&buf[i..i + ps]);
                if v != 0 && in_ranges(&ranges, v) {
                    out.push((v, addr + i));
                }
                i += ps;
            }
            ctl.add_done(len as u64);
            let before = count.fetch_add(out.len(), Ordering::Relaxed);
            if before + out.len() > opts.max_map_entries {
                truncated.store(true, Ordering::Relaxed);
                out.truncate(opts.max_map_entries.saturating_sub(before));
            }
            out
        })
        .collect();
    if ctl.is_cancelled() {
        return Err(Error::Cancelled);
    }
    let mut entries: Vec<(usize, usize)> = parts.into_iter().flatten().collect();
    entries.par_sort_unstable();
    Ok((PointerMap { entries }, truncated.load(Ordering::Relaxed)))
}

/// Cherche les chaînes de pointeurs qui partent d'un module et mènent à `target`.
///
/// 1. Carte inverse construite une seule fois (régions lisibles, valeurs alignées).
/// 2. Remontée en largeur depuis la cible : pour chaque adresse `N`, les emplacements qui
///    contiennent une valeur dans `[N - max_offset, N]` ; on retient la distance minimale de
///    chaque emplacement à la cible (bornée par `max_depth`).
/// 3. Énumération en profondeur depuis les emplacements statiques (dans un module), en ne
///    suivant que des emplacements qui peuvent encore atteindre la cible : aucun travail perdu.
pub fn scan_pointers(
    mem: &dyn ProcessMemory,
    modules: &[ModuleInfo],
    target: usize,
    opts: &PointerScanOptions,
    ctl: &ScanControl,
) -> Result<PointerScanResults> {
    if opts.max_depth == 0 {
        return Err(Error::InvalidScan("profondeur nulle".into()));
    }
    // La remontée compte pour ~10 % de la barre de progression.
    let regions_bytes: u64 = mem.regions()?.iter().map(|r| r.size as u64).sum();
    let search_share = (regions_bytes / 10).max(opts.max_depth as u64);
    let (map, mut truncated) = build_map(mem, opts, ctl, search_share)?;
    let step_share = search_share / (opts.max_depth as u64 + 1);
    let window = |n: usize| -> (usize, usize) {
        let lo = n.saturating_sub(opts.max_offset);
        let hi = if opts.negative_offsets {
            n.saturating_add(opts.max_offset)
        } else {
            n
        };
        (lo, hi)
    };

    // 2. Remontée : adresse -> (distance à la cible, valeur du pointeur qu'elle contient).
    let mut nodes: HashMap<usize, (u8, usize)> = HashMap::new();
    nodes.insert(target, (0, 0));
    let mut layer = vec![target];
    for d in 1..=opts.max_depth {
        if ctl.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let found: Vec<(usize, usize)> = layer
            .par_iter()
            .flat_map_iter(|&n| {
                let (lo, hi) = window(n);
                map.range(lo, hi).iter().map(|&(v, a)| (a, v))
            })
            .collect();
        let mut next = Vec::new();
        for (a, v) in found {
            if nodes.len() >= opts.max_nodes {
                truncated = true;
                break;
            }
            if let Entry::Vacant(e) = nodes.entry(a) {
                e.insert((d as u8, v));
                next.push(a);
            }
        }
        ctl.add_done(step_share);
        layer = next;
        if layer.is_empty() {
            break;
        }
    }

    // 3. Énumération depuis les emplacements statiques.
    let mut sorted: Vec<(usize, u8, usize)> = nodes.iter().map(|(&a, &(d, v))| (a, d, v)).collect();
    sorted.sort_unstable();
    let mut statics: Vec<(u8, usize, String, usize)> = sorted
        .iter()
        .filter_map(|&(a, d, _)| {
            resolve_to_module(a, modules).map(|(name, off)| (d, a, name.to_string(), off))
        })
        .collect();
    statics.sort_unstable_by_key(|x| (x.0, x.1));

    let mut walker = Walker {
        nodes: &sorted,
        target,
        opts,
        ctl,
        base: Base::Absolute(0),
        chains: Vec::new(),
        path: Vec::new(),
        on_path: Vec::new(),
        visits: 0,
        full: false,
    };
    // Profondeur croissante : toutes les chaînes courtes passent avant les longues, la limite
    // de résultats ne coupe donc que les plus profondes.
    'depth: for len in 0..=opts.max_depth {
        for (d, a, name, off) in &statics {
            if walker.full {
                break 'depth;
            }
            if ctl.is_cancelled() {
                return Err(Error::Cancelled);
            }
            if *d as usize > len {
                continue;
            }
            walker.base = Base::Module {
                name: name.clone(),
                offset: *off,
            };
            if len == 0 {
                // La cible est elle-même dans un module : chaîne sans pointeur.
                walker.emit();
            } else {
                walker.on_path.push(*a);
                walker.walk(*a, len);
                walker.on_path.pop();
            }
        }
    }
    if walker.full {
        truncated = true;
    }
    if ctl.is_cancelled() {
        return Err(Error::Cancelled);
    }
    let mut chains = walker.chains;
    chains.sort_by(|a, b| (a.depth(), &a.base, &a.offsets).cmp(&(b.depth(), &b.base, &b.offsets)));
    ctl.add_done(ctl.total().saturating_sub(ctl.done()));
    Ok(PointerScanResults {
        version: RESULTS_VERSION,
        process: String::new(),
        target,
        options: opts.clone(),
        chains,
        truncated,
        map_entries: map.entries.len(),
        nodes: nodes.len(),
    })
}

/// Énumération en profondeur des chaînes (voir `scan_pointers`).
struct Walker<'a> {
    /// `(adresse, distance, valeur)` triés par adresse.
    nodes: &'a [(usize, u8, usize)],
    target: usize,
    opts: &'a PointerScanOptions,
    ctl: &'a ScanControl,
    /// Base de la chaîne en cours (l'emplacement statique de départ).
    base: Base,
    chains: Vec<PointerPath>,
    path: Vec<i64>,
    on_path: Vec<usize>,
    visits: u64,
    full: bool,
}

impl Walker<'_> {
    fn emit(&mut self) {
        self.chains
            .push(PointerPath::new(self.base.clone(), self.path.clone()));
        if self.chains.len() >= self.opts.max_results {
            self.full = true;
        }
    }

    /// Chaînes d'exactement `remaining` pointeurs à partir de `slot`.
    fn walk(&mut self, slot: usize, remaining: usize) {
        if self.full || remaining == 0 {
            return;
        }
        self.visits += 1;
        if self.visits.is_multiple_of(4096) && self.ctl.is_cancelled() {
            self.full = true;
            return;
        }
        let Ok(i) = self.nodes.binary_search_by_key(&slot, |n| n.0) else {
            return;
        };
        let value = self.nodes[i].2;
        let lo = if self.opts.negative_offsets {
            value.saturating_sub(self.opts.max_offset)
        } else {
            value
        };
        let hi = value.saturating_add(self.opts.max_offset);
        let a = self.nodes.partition_point(|n| n.0 < lo);
        let b = self.nodes.partition_point(|n| n.0 <= hi);
        for k in a..b.max(a) {
            let (n, dn, _) = self.nodes[k];
            let last = remaining == 1;
            if last != (n == self.target)
                || dn as usize > remaining - 1
                || self.on_path.contains(&n)
            {
                continue;
            }
            self.path.push(n as i64 - value as i64);
            if last {
                self.emit();
            } else {
                self.on_path.push(n);
                self.walk(n, remaining - 1);
                self.on_path.pop();
            }
            self.path.pop();
            if self.full {
                return;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Filtrage (après redémarrage)
// ---------------------------------------------------------------------------

/// Ce que doit donner une chaîne pour être gardée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expected {
    /// L'adresse finale doit être exactement celle-ci.
    Address(usize),
    /// Les octets lus à l'adresse finale doivent être ceux-ci (valeur attendue encodée).
    Bytes(Vec<u8>),
}

/// Garde les chaînes qui se résolvent encore vers la cible attendue (en parallèle).
pub fn filter_chains(
    chains: &[PointerPath],
    mem: &dyn ProcessMemory,
    modules: &[ModuleInfo],
    pointer_size: usize,
    expected: &Expected,
    ctl: &ScanControl,
) -> Result<Vec<PointerPath>> {
    ctl.begin(chains.len() as u64);
    let kept: Vec<PointerPath> = chains
        .par_iter()
        .filter(|c| {
            if ctl.is_cancelled() {
                return false;
            }
            let ok = match c.resolve_address(mem, modules, pointer_size) {
                Ok(a) => match expected {
                    Expected::Address(want) => a == *want,
                    Expected::Bytes(b) => read_bytes(mem, a, b.len()).is_ok_and(|r| r == *b),
                },
                Err(_) => false,
            };
            ctl.add_done(1);
            ok
        })
        .cloned()
        .collect();
    if ctl.is_cancelled() {
        return Err(Error::Cancelled);
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::MockMemory;
    use crate::platform::RegionKind;
    use std::path::PathBuf;

    const RW: u32 = 0x04;

    fn module(name: &str, base: usize, size: usize) -> ModuleInfo {
        ModuleInfo {
            name: name.into(),
            base,
            size,
            path: PathBuf::new(),
        }
    }

    fn put(m: &MockMemory, addr: usize, v: usize) {
        m.poke(addr, &(v as u64).to_le_bytes()).unwrap();
    }

    /// Un « jeu » : `game.exe` (statique) → Game → Player → vie (i32), comme test-target.
    /// `heap` décale le tas, `module` décale le module (ASLR).
    struct World {
        mem: MockMemory,
        modules: Vec<ModuleInfo>,
        hp: usize,
    }

    fn world(module_base: usize, heap: usize) -> World {
        let mem = MockMemory::from_regions(vec![
            (module_base, vec![0; 0x1000], RW, RegionKind::Image),
            (heap, vec![0; 0x10000], RW, RegionKind::Private),
        ]);
        let game = heap + 0x200;
        let player = heap + 0x4000;
        let hp = heap + 0x8000;
        put(&mem, module_base + 0x100, game); // static GAME
        put(&mem, game + 0x10, player); // Game.player
        put(&mem, player + 0x18, hp); // Player.vie (Box<i32>)
        mem.poke(hp, &100i32.to_le_bytes()).unwrap();
        World {
            mem,
            modules: vec![module("game.exe", module_base, 0x1000)],
            hp,
        }
    }

    fn expected_chain() -> PointerPath {
        PointerPath::parse("\"game.exe\"+0x100 -> +0x10 -> +0x18 -> +0").unwrap()
    }

    fn scan(w: &World, opts: &PointerScanOptions) -> PointerScanResults {
        scan_pointers(&w.mem, &w.modules, w.hp, opts, &ScanControl::new()).unwrap()
    }

    #[test]
    fn format_and_parse_roundtrip() {
        let p = PointerPath::new(
            Base::Module {
                name: "test-target.exe".into(),
                offset: 0x1234,
            },
            vec![0x10, -0x8, 0],
        );
        let s = p.to_string();
        assert_eq!(s, "\"test-target.exe\"+0x1234 -> +0x10 -> -0x8 -> +0x0");
        assert_eq!(PointerPath::parse(&s).unwrap(), p);
        assert_eq!(p.short(), "test-target.exe+0x1234 → 10 → -8 → 0");
        assert_eq!(PointerPath::parse(&p.short()).unwrap(), p);
        // Sans guillemets, flèche unicode, décalages sans 0x.
        let q = PointerPath::parse("game.exe+1A2B → 10 → 8").unwrap();
        assert_eq!(q.short(), "game.exe+0x1A2B → 10 → 8");
        assert_eq!(PointerPath::parse(&q.to_string()).unwrap(), q);
        // Adresse brute, base seule, module seul.
        let a = PointerPath::parse("0x7ff600001000 -> +0x20").unwrap();
        assert_eq!(a.base, Base::Absolute(0x7ff6_0000_1000));
        assert_eq!(
            PointerPath::parse("0x1000+0x20").unwrap().base,
            Base::Absolute(0x1020)
        );
        assert_eq!(PointerPath::parse("0x1000").unwrap().depth(), 0);
        assert_eq!(
            PointerPath::parse("\"a->b.dll\"").unwrap().base,
            Base::Module {
                name: "a->b.dll".into(),
                offset: 0
            }
        );
        for bad in [
            "",
            "game.exe+zz",
            "\"game.exe+0x10",
            "game.exe+0x10 ->",
            "0x10 -> +",
            "0x10 -> +0xZZ",
        ] {
            assert!(
                PointerPath::parse(bad).is_err(),
                "« {bad} » doit être refusé"
            );
        }
        // JSON : forme texte.
        let json = serde_json::to_string(&p).unwrap();
        assert_eq!(json, format!("\"{}\"", s.replace('"', "\\\"")));
        assert_eq!(serde_json::from_str::<PointerPath>(&json).unwrap(), p);
    }

    #[test]
    fn resolve_levels_with_positive_and_negative_offsets() {
        let w = world(0x40_0000, 0x10_0000);
        let r = expected_chain().resolve(&w.mem, &w.modules, 8);
        assert_eq!(r.result().unwrap(), w.hp);
        assert_eq!(r.base, Some(0x40_0100));
        assert_eq!(r.steps.len(), 3);
        assert_eq!(r.steps[0].read, Some(0x10_0200));
        assert_eq!(r.steps[0].next, Some(0x10_0210));
        assert_eq!(r.steps[2].next, Some(w.hp));
        // Décalage négatif : on vise 8 octets avant la vie, puis +8 serait impossible
        // (pas de pointeur) — on vérifie juste le calcul.
        let neg = PointerPath::parse("\"game.exe\"+0x100 -> +0x10 -> +0x18 -> -0x8").unwrap();
        assert_eq!(
            neg.resolve_address(&w.mem, &w.modules, 8).unwrap(),
            w.hp - 8
        );
        // Base seule (adresse statique).
        let st = PointerPath::parse("\"GAME.EXE\"+0x100").unwrap();
        assert_eq!(
            st.resolve_address(&w.mem, &w.modules, 8).unwrap(),
            0x40_0100
        );
    }

    #[test]
    fn resolve_errors_tell_the_level() {
        let w = world(0x40_0000, 0x10_0000);
        // Pointeur nul au niveau 2 (Game+0x20 vaut 0).
        let r = PointerPath::parse("\"game.exe\"+0x100 -> +0x20 -> +0x18")
            .unwrap()
            .resolve(&w.mem, &w.modules, 8);
        let e = r.error.clone().unwrap();
        assert_eq!(e.level, 2);
        assert!(e.message.contains("nul"));
        assert_eq!(r.steps.len(), 2);
        assert!(r.result().is_err());
        // Zone non lisible au niveau 1.
        let r = PointerPath::parse("0x900000 -> +0")
            .unwrap()
            .resolve(&w.mem, &w.modules, 8);
        assert_eq!(r.error.unwrap().level, 1);
        // Module absent : niveau 0.
        let r = PointerPath::parse("\"absent.dll\"+0x10 -> +0")
            .unwrap()
            .resolve(&w.mem, &w.modules, 8);
        assert_eq!(r.error.unwrap().level, 0);
        assert!(r.base.is_none());
    }

    #[test]
    fn resolve_32_bit_pointers() {
        let mem = MockMemory::from_regions(vec![
            (0x1000, vec![0; 0x1000], RW, RegionKind::Image),
            (0x8000, vec![0; 0x1000], RW, RegionKind::Private),
        ]);
        mem.poke(0x1010, &0x8100u32.to_le_bytes()).unwrap();
        mem.poke(0x8104, &0x8200u32.to_le_bytes()).unwrap();
        let mods = vec![module("old.exe", 0x1000, 0x1000)];
        let p = PointerPath::parse("\"old.exe\"+0x10 -> +4 -> +0x20").unwrap();
        assert_eq!(p.resolve_address(&mem, &mods, 4).unwrap(), 0x8220);
        let b = p.bind(&mods, 4).unwrap();
        assert_eq!(b.address(&mem).unwrap(), 0x8220);
        // Recherche en 32 bits.
        let opts = PointerScanOptions {
            pointer_size: 4,
            ..Default::default()
        };
        let r = scan_pointers(&mem, &mods, 0x8220, &opts, &ScanControl::new()).unwrap();
        assert!(r.chains.contains(&p), "{:?}", r.chains);
    }

    #[test]
    fn scan_finds_the_multi_level_chain() {
        let w = world(0x40_0000, 0x10_0000);
        let ctl = ScanControl::new();
        let r = scan_pointers(
            &w.mem,
            &w.modules,
            w.hp,
            &PointerScanOptions::default(),
            &ctl,
        )
        .unwrap();
        assert!(r.chains.contains(&expected_chain()), "{:?}", r.chains);
        assert!(r.map_entries >= 3);
        assert!(!r.truncated);
        assert_eq!(ctl.fraction(), 1.0);
        // Toutes les chaînes partent d'un module et mènent à la vie ; triées par profondeur.
        for c in &r.chains {
            assert!(matches!(c.base, Base::Module { .. }));
            assert_eq!(
                c.resolve_address(&w.mem, &w.modules, 8).unwrap(),
                w.hp,
                "{c}"
            );
        }
        assert!(r.chains.windows(2).all(|p| p[0].depth() <= p[1].depth()));
    }

    #[test]
    fn scan_limits_depth_offset_and_results() {
        let w = world(0x40_0000, 0x10_0000);
        let shallow = PointerScanOptions {
            max_depth: 2,
            ..Default::default()
        };
        assert!(!scan(&w, &shallow).chains.contains(&expected_chain()));
        let small = PointerScanOptions {
            max_offset: 0x10,
            ..Default::default()
        };
        assert!(scan(&w, &small).chains.is_empty(), "+0x18 dépasse 0x10");
        // Plusieurs chaînes possibles, une seule gardée.
        put(&w.mem, 0x40_0200, w.hp - 0x20);
        put(&w.mem, 0x40_0300, 0x10_4000);
        let one = PointerScanOptions {
            max_results: 1,
            ..Default::default()
        };
        let r = scan(&w, &one);
        assert_eq!(r.chains.len(), 1);
        assert!(r.truncated);
        // Limite mémoire de la carte.
        let tiny = PointerScanOptions {
            max_map_entries: 1,
            ..Default::default()
        };
        assert!(scan(&w, &tiny).truncated);
    }

    #[test]
    fn scan_negative_offsets_only_when_allowed() {
        let w = world(0x40_0000, 0x10_0000);
        // Un pointeur statique qui vise 8 octets APRÈS la vie : il faut un décalage -8.
        put(&w.mem, 0x40_0400, w.hp + 8);
        let want = PointerPath::parse("\"game.exe\"+0x400 -> -0x8").unwrap();
        assert!(!scan(&w, &PointerScanOptions::default())
            .chains
            .contains(&want));
        let neg = PointerScanOptions {
            negative_offsets: true,
            ..Default::default()
        };
        let r = scan(&w, &neg);
        assert!(r.chains.contains(&want), "{:?}", r.chains);
        assert!(r.chains.contains(&expected_chain()));
    }

    #[test]
    fn scan_terminates_on_cycles() {
        let w = world(0x40_0000, 0x10_0000);
        // Deux objets qui se pointent mutuellement, juste avant le joueur.
        let (a, b) = (0x10_3F00, 0x10_3F80);
        put(&w.mem, a, b);
        put(&w.mem, b, a);
        put(&w.mem, a + 8, 0x10_4000);
        let r = scan(
            &w,
            &PointerScanOptions {
                max_depth: 7,
                ..Default::default()
            },
        );
        assert!(r.chains.contains(&expected_chain()));
        for c in &r.chains {
            assert_eq!(c.resolve_address(&w.mem, &w.modules, 8).unwrap(), w.hp);
        }
    }

    #[test]
    fn scan_can_be_cancelled() {
        let w = world(0x40_0000, 0x10_0000);
        let ctl = ScanControl::new();
        ctl.cancel();
        let r = scan_pointers(
            &w.mem,
            &w.modules,
            w.hp,
            &PointerScanOptions::default(),
            &ctl,
        );
        assert!(matches!(r, Err(Error::Cancelled)));
        let r = filter_chains(
            &[expected_chain()],
            &w.mem,
            &w.modules,
            8,
            &Expected::Address(w.hp),
            &ctl,
        );
        assert!(matches!(r, Err(Error::Cancelled)));
        assert!(scan_pointers(
            &w.mem,
            &w.modules,
            w.hp,
            &PointerScanOptions {
                max_depth: 0,
                ..Default::default()
            },
            &ScanControl::new()
        )
        .is_err());
    }

    #[test]
    fn filter_after_simulated_restart() {
        let w = world(0x40_0000, 0x10_0000);
        // Une fausse piste : un statique qui pointe près de la vie, seulement ce lancement-ci.
        put(&w.mem, 0x40_0500, w.hp - 0x40);
        let r = scan(&w, &PointerScanOptions::default());
        let fake = PointerPath::parse("\"game.exe\"+0x500 -> +0x40").unwrap();
        assert!(r.chains.contains(&fake) && r.chains.contains(&expected_chain()));
        // JSON (comme un fichier enregistré), puis « redémarrage » : module et tas ailleurs.
        let loaded = PointerScanResults::from_json(&r.to_json().unwrap()).unwrap();
        assert_eq!(loaded, r);
        let w2 = world(0x7000_0000, 0x2000_0000);
        let ctl = ScanControl::new();
        let by_addr = filter_chains(
            &loaded.chains,
            &w2.mem,
            &w2.modules,
            8,
            &Expected::Address(w2.hp),
            &ctl,
        )
        .unwrap();
        assert!(by_addr.contains(&expected_chain()));
        assert!(!by_addr.contains(&fake));
        assert_eq!(ctl.done(), loaded.chains.len() as u64);
        let by_value = filter_chains(
            &loaded.chains,
            &w2.mem,
            &w2.modules,
            8,
            &Expected::Bytes(100i32.to_le_bytes().to_vec()),
            &ScanControl::new(),
        )
        .unwrap();
        assert!(by_value.contains(&expected_chain()));
        assert!(!by_value.contains(&fake));
        // Fichiers invalides.
        assert!(PointerScanResults::from_json("{}").is_err());
        let mut v9 = loaded.clone();
        v9.version = 9;
        assert!(PointerScanResults::from_json(&v9.to_json().unwrap()).is_err());
        let path = std::env::temp_dir().join(format!("crust-ptr-{}.json", std::process::id()));
        loaded.save(&path).unwrap();
        assert_eq!(PointerScanResults::load(&path).unwrap(), loaded);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn static_target_gives_a_depth_zero_chain() {
        let w = world(0x40_0000, 0x10_0000);
        let r = scan_pointers(
            &w.mem,
            &w.modules,
            0x40_0800,
            &PointerScanOptions::default(),
            &ScanControl::new(),
        )
        .unwrap();
        assert_eq!(r.chains.first().map(|c| c.depth()), Some(0));
    }
}
