//! État et actions de l'outil « Mémoire » (vue hexadécimale). La lecture tolérante, les
//! interprétations et l'analyse des adresses sont dans `crust-core::memview` ; ici on ne fait
//! que suivre la fenêtre visible, le curseur et la sélection, et publier les octets dans des
//! valeurs « live » de Rune.
//!
//! Virtualisation : seules les lignes visibles existent (au plus `MAX_ROWS`). Chaque position
//! à l'écran (ligne `i`, colonne `j`) a ses valeurs live fixes (`ByteSlot`) : en défilant, on
//! republie simplement d'autres octets dans les mêmes emplacements. Un thread relit la fenêtre
//! visible ~10 fois par seconde, en une seule lecture, et fait clignoter les octets qui changent.

use crate::app::{capitalize, App, Nav, NoticeKind};
use crate::target::Target;
use crate::theme::{Theme, ThemeChoice};
use crust_core::memview::{self, INSPECT_TYPES};
use crust_core::platform::MemoryRegion;
use crust_core::table::TableEntry;
use crust_core::value::{ScanType, Value};
use rune::{Color, Live, LiveText, PointerPress, TextEdit, Tx};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Octets par ligne.
pub const COLS: usize = 16;
/// Lignes construites au plus (fenêtre très haute).
pub const MAX_ROWS: usize = 64;
/// Hauteur d'une ligne (points).
pub const ROW_H: f32 = 22.0;
/// Fenêtre affichée autour d'une adresse hors de toute région.
const LOOSE_SPAN: usize = 0x1_0000;
/// Sélection copiée au plus (Ctrl+C).
const COPY_MAX: usize = 0x1_0000;
/// Longueur des aperçus de chaînes de l'inspecteur.
const PREVIEW_CHARS: usize = 24;

/// Les lignes de l'inspecteur : les types numériques puis les deux chaînes.
pub fn inspect_types() -> Vec<ScanType> {
    let mut v: Vec<ScanType> = INSPECT_TYPES.iter().map(|t| ScanType::Num(*t)).collect();
    v.extend([ScanType::Utf8, ScanType::Utf16]);
    v
}

/// Valeurs live d'un octet affiché.
pub struct ByteSlot {
    pub hex: LiveText,
    pub ascii: LiveText,
    pub hex_color: Live<Color>,
    pub ascii_color: Live<Color>,
    /// 1 quand l'octet vient de changer, puis retombe doucement à 0.
    pub flash: Live<f32>,
}

impl ByteSlot {
    fn new() -> ByteSlot {
        ByteSlot {
            hex: LiveText::new("  "),
            ascii: LiveText::new(" "),
            hex_color: Live::new(Color::srgb(0x9a9aa5)),
            ascii_color: Live::new(Color::srgb(0x9a9aa5)),
            flash: Live::new(0.0),
        }
    }
}

/// Couleurs des octets selon leur nature (dérivées du thème).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub null: Color,
    pub printable: Color,
    pub other: Color,
    pub unknown: Color,
    pub ascii: Color,
    pub ascii_dot: Color,
}

impl Palette {
    pub fn new(t: &Theme) -> Palette {
        Palette {
            null: t.faint.mix(t.page, if t.dark { 0.25 } else { 0.1 }),
            printable: t.address,
            other: t.text,
            unknown: t.faint,
            ascii: t.text,
            ascii_dot: t.faint,
        }
    }

    /// Couleur hexadécimale, couleur du texte et caractère affiché pour un octet.
    fn style(&self, b: Option<u8>) -> (Color, Color, char) {
        match b {
            None => (self.unknown, self.unknown, ' '),
            Some(0) => (self.null, self.ascii_dot, '·'),
            Some(b) if is_printable(b) => (self.printable, self.ascii, b as char),
            Some(_) => (self.other, self.ascii_dot, '·'),
        }
    }
}

/// Caractère ASCII imprimable (espace compris).
pub fn is_printable(b: u8) -> bool {
    (0x20..0x7F).contains(&b)
}

/// Ce que le thread de rafraîchissement doit lire, et la dernière lecture.
struct Shared {
    /// Première adresse visible et nombre d'octets visibles.
    start: usize,
    len: usize,
    cursor: usize,
    last: Vec<Option<u8>>,
    palette: Palette,
}

/// Thread de rafraîchissement ; s'arrête quand on le détruit.
struct Refresher {
    stop: Arc<AtomicBool>,
}

impl Drop for Refresher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Saisie d'une valeur typée dans l'inspecteur.
pub struct InspectEdit {
    pub ty: ScanType,
    pub text: TextEdit,
}

/// L'outil « Mémoire ».
pub struct HexView {
    /// Barre « Aller à l'adresse ».
    pub location: TextEdit,
    pub location_error: Option<String>,
    /// Une adresse a été ouverte.
    pub open: bool,
    /// Région qui contient l'adresse ouverte (`None` : zone non mappée).
    pub region: Option<MemoryRegion>,
    /// Plage parcourable `[start, end)`, alignée sur 16 octets.
    pub range: (usize, usize),
    /// Adresse de la première ligne visible (multiple de 16).
    pub top: usize,
    /// Nombre de lignes visibles (d'après la mise en page).
    pub rows: usize,
    pub cursor: usize,
    pub anchor: usize,
    /// Premier chiffre hexadécimal tapé (édition d'un octet en cours).
    pub nibble: Option<u8>,
    /// Menu contextuel « Afficher en mémoire » ouvert sur une adresse.
    pub menu: Option<(usize, PointerPress)>,
    pub inspect_edit: Option<InspectEdit>,
    pub scratch: TextEdit,
    wheel: f32,
    pub slots: Arc<Vec<ByteSlot>>,
    /// Valeurs live de l'inspecteur (même ordre que `inspect_types()`).
    pub inspect: Arc<Vec<LiveText>>,
    shared: Arc<Mutex<Shared>>,
    refresher: Option<Refresher>,
    theme: Option<ThemeChoice>,
}

impl Default for HexView {
    fn default() -> Self {
        HexView {
            location: TextEdit::new(""),
            location_error: None,
            open: false,
            region: None,
            range: (0, 0),
            top: 0,
            rows: 16,
            cursor: 0,
            anchor: 0,
            nibble: None,
            menu: None,
            inspect_edit: None,
            scratch: TextEdit::new(""),
            wheel: 0.0,
            slots: Arc::new((0..MAX_ROWS * COLS).map(|_| ByteSlot::new()).collect()),
            inspect: Arc::new(inspect_types().iter().map(|_| LiveText::new("—")).collect()),
            shared: Arc::new(Mutex::new(Shared {
                start: 0,
                len: 0,
                cursor: 0,
                last: Vec::new(),
                palette: Palette::new(&Theme::dark()),
            })),
            refresher: None,
            theme: None,
        }
    }
}

impl HexView {
    /// Sélection `[lo, hi]` (bornes incluses).
    pub fn selection(&self) -> (usize, usize) {
        (self.anchor.min(self.cursor), self.anchor.max(self.cursor))
    }

    pub fn selected_len(&self) -> usize {
        let (lo, hi) = self.selection();
        hi - lo + 1
    }

    /// Dernière première ligne possible.
    pub fn max_top(&self) -> usize {
        let (start, end) = self.range;
        end.saturating_sub(self.rows * COLS).max(start)
    }

    /// Lignes de la plage entière.
    pub fn total_rows(&self) -> usize {
        (self.range.1 - self.range.0) / COLS
    }

    /// Lignes réellement affichées (la plage peut être plus courte que la fenêtre).
    pub fn shown_rows(&self) -> usize {
        ((self.range.1.saturating_sub(self.top)) / COLS).min(self.rows)
    }

    fn clamp_top(&mut self, top: usize) {
        self.top = top.clamp(self.range.0, self.max_top()) & !(COLS - 1);
    }

    /// Fait défiler pour que le curseur soit visible.
    fn reveal_cursor(&mut self) {
        let row = self.cursor & !(COLS - 1);
        if row < self.top {
            self.clamp_top(row);
        } else if row >= self.top + self.rows * COLS {
            self.clamp_top(row + COLS - self.rows * COLS);
        }
    }
}

/// Lit la fenêtre visible et la publie dans les emplacements live. `flash` : faire clignoter
/// les octets qui ont changé depuis la dernière lecture (même adresse).
fn publish(
    target: &Target,
    shared: &Mutex<Shared>,
    slots: &[ByteSlot],
    inspect: &[LiveText],
    flash: bool,
) {
    let mut sh = shared.lock().unwrap_or_else(|e| e.into_inner());
    let bytes = memview::read_masked(target.memory(), sh.start, sh.len);
    let pal = sh.palette;
    for (i, (slot, &b)) in slots.iter().zip(&bytes).enumerate() {
        let (hc, ac, ch) = pal.style(b);
        match b {
            Some(v) => slot.hex.set(format!("{v:02X}")),
            None => slot.hex.set("??"),
        };
        slot.ascii.set(ch.to_string());
        if flash {
            slot.hex_color.set(hc);
            slot.ascii_color.set(ac);
            if sh.last.get(i).is_some_and(|old| old.is_some() && *old != b) {
                slot.flash.pulse(1.0, 0.0, crate::watch::FLASH_HOLD);
            }
        } else {
            slot.hex_color.snap(hc);
            slot.ascii_color.snap(ac);
            slot.flash.snap(0.0);
        }
    }
    // L'inspecteur : les octets à partir du curseur.
    let at = memview::read_masked(target.memory(), sh.cursor, 2 * PREVIEW_CHARS + 2);
    let interp = memview::interpret(&at);
    for (slot, ty) in inspect.iter().zip(inspect_types()) {
        let shown = match ty {
            ScanType::Num(t) => interp
                .iter()
                .find(|i| i.ty == t)
                .and_then(|i| i.value)
                .map_or_else(|| "—".to_string(), |v| format_value(&v)),
            ScanType::Utf16 => quoted(memview::utf16_preview(&at, PREVIEW_CHARS)),
            _ => quoted(memview::utf8_preview(&at, PREVIEW_CHARS)),
        };
        slot.set(shown);
    }
    sh.last = bytes;
}

fn quoted(s: String) -> String {
    if s.is_empty() {
        "—".into()
    } else {
        format!("« {s} »")
    }
}

/// Valeur lisible : les flottants énormes ou minuscules en notation scientifique.
pub fn format_value(v: &Value) -> String {
    let sci = |x: f64| x != 0.0 && x.is_finite() && !(1e-4..1e9).contains(&x.abs());
    match *v {
        Value::F32(x) if sci(x as f64) => format!("{x:e}"),
        Value::F64(x) if sci(x) => format!("{x:e}"),
        _ => v.to_string(),
    }
}

fn start_refresher(
    target: Target,
    shared: Arc<Mutex<Shared>>,
    slots: Arc<Vec<ByteSlot>>,
    inspect: Arc<Vec<LiveText>>,
) -> Option<Refresher> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    std::thread::Builder::new()
        .name("crust-hexview".into())
        .spawn(move || loop {
            std::thread::sleep(crate::watch::PERIOD);
            if flag.load(Ordering::Relaxed) {
                break;
            }
            publish(&target, &shared, &slots, &inspect, true);
        })
        .ok()
        .map(|_| Refresher { stop })
}

impl App {
    /// Nouveau processus (ou détachement) : la vue repart de zéro.
    pub fn hex_reset(&mut self) {
        let keep = std::mem::take(&mut self.hex.location);
        self.hex = HexView {
            location: keep,
            ..HexView::default()
        };
    }

    /// Couleurs du thème courant (appelé à chaque image, ne fait rien si rien n'a changé).
    pub fn hex_sync_theme(&mut self) {
        if self.hex.theme == Some(self.theme) {
            return;
        }
        self.hex.theme = Some(self.theme);
        self.hex
            .shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .palette = Palette::new(&Theme::new(self.theme));
        self.hex_publish();
    }

    /// Republie tout de suite la fenêtre visible (après un défilement ou un déplacement).
    pub fn hex_publish(&mut self) {
        let Some(target) = self.target.clone() else {
            return;
        };
        if !self.hex.open {
            return;
        }
        {
            let mut sh = self.hex.shared.lock().unwrap_or_else(|e| e.into_inner());
            let len = self.hex.shown_rows() * COLS;
            if sh.start != self.hex.top || sh.len != len {
                sh.last.clear();
            }
            sh.start = self.hex.top;
            sh.len = len;
            sh.cursor = self.hex.selection().0;
        }
        publish(
            &target,
            &self.hex.shared,
            &self.hex.slots,
            &self.hex.inspect,
            false,
        );
    }

    /// Relit tout de suite la fenêtre en faisant clignoter ce qui a changé (scènes, tests).
    pub fn hex_refresh_now(&self) {
        if let (Some(target), true) = (&self.target, self.hex.open) {
            publish(
                target,
                &self.hex.shared,
                &self.hex.slots,
                &self.hex.inspect,
                true,
            );
        }
    }

    /// « Aller » : analyse la saisie (`0x…`, `module+offset`) et ouvre l'adresse.
    pub fn hex_go(&mut self, tx: &mut Tx) {
        match memview::parse_location(&self.hex.location.text, &self.modules.all) {
            Ok(addr) => {
                self.hex.location_error = None;
                self.show_in_memory(addr, tx);
            }
            Err(e) => {
                self.hex.location_error = Some(format!(
                    "{} — saisissez par ex. 0x7FF6A1B2C3D0 ou test-target.exe+0x2A40",
                    capitalize(&e.to_string())
                ));
            }
        }
    }

    /// Ouvre la vue Mémoire sur `addr` (depuis n'importe quel outil).
    pub fn show_in_memory(&mut self, addr: usize, tx: &mut Tx) {
        let Some(target) = self.target.clone() else {
            return;
        };
        let regions = target
            .regions()
            .unwrap_or_else(|_| self.regions.all.clone());
        let region = memview::region_at(&regions, addr).cloned();
        let range = match &region {
            Some(r) => (
                r.base & !(COLS - 1),
                (r.base.saturating_add(r.size).saturating_add(COLS - 1)) & !(COLS - 1),
            ),
            None => {
                let start = addr & !(LOOSE_SPAN - 1);
                (start, start.saturating_add(LOOSE_SPAN) & !(COLS - 1))
            }
        };
        let h = &mut self.hex;
        h.region = region;
        h.range = range;
        h.cursor = addr;
        h.anchor = addr;
        h.nibble = None;
        h.menu = None;
        h.inspect_edit = None;
        h.open = true;
        h.location = TextEdit::new(crust_core::table::format_address(addr, &self.modules.all));
        // L'adresse vers le tiers haut de la fenêtre.
        let row = addr & !(COLS - 1);
        h.clamp_top(row.saturating_sub((h.rows / 3) * COLS));
        self.nav = Nav::Hex;
        self.saved.focused = false;
        self.status = format!("Mémoire : 0x{addr:X}");
        self.hex.theme = None;
        self.hex_sync_theme();
        self.hex_publish();
        if self.hex.refresher.is_none() {
            self.hex.refresher = start_refresher(
                target,
                self.hex.shared.clone(),
                self.hex.slots.clone(),
                self.hex.inspect.clone(),
            );
        }
        tx.focus("hex-grid", false);
    }

    /// La hauteur de la zone des lignes a changé : nouveau nombre de lignes visibles.
    pub fn hex_set_height(&mut self, h: f32) {
        let rows = ((h / ROW_H).floor() as usize).clamp(1, MAX_ROWS);
        if rows != self.hex.rows {
            self.hex.rows = rows;
            let top = self.hex.top;
            self.hex.clamp_top(top);
            self.hex_publish();
        }
    }

    /// Défile de `n` lignes (négatif : vers le haut).
    pub fn hex_scroll(&mut self, n: isize) {
        let top = self.hex.top as isize + n * COLS as isize;
        self.hex.clamp_top(top.max(0) as usize);
        self.hex_publish();
    }

    /// Molette : on accumule les points et on défile ligne par ligne.
    pub fn hex_wheel(&mut self, dy: f32) {
        self.hex.wheel -= dy;
        let n = (self.hex.wheel / ROW_H).trunc();
        if n != 0.0 {
            self.hex.wheel -= n * ROW_H;
            self.hex_scroll(n as isize);
        }
    }

    /// Place la première ligne d'après une fraction 0..1 de la plage (barre de défilement).
    pub fn hex_scroll_to_fraction(&mut self, f: f32) {
        let (start, _) = self.hex.range;
        let span = (self.hex.max_top() - start) / COLS;
        let row = (f.clamp(0.0, 1.0) as f64 * span as f64).round() as usize;
        self.hex.clamp_top(start + row * COLS);
        self.hex_publish();
    }

    /// Place le curseur (clic, flèches) ; `extend` agrandit la sélection (Maj).
    pub fn hex_set_cursor(&mut self, addr: usize, extend: bool) {
        let (start, end) = self.hex.range;
        if end == start {
            return;
        }
        let h = &mut self.hex;
        h.cursor = addr.clamp(start, end - 1);
        if !extend {
            h.anchor = h.cursor;
        }
        h.nibble = None;
        h.inspect_edit = None;
        h.reveal_cursor();
        self.hex_publish();
    }

    /// Déplace le curseur de `delta` octets.
    pub fn hex_move(&mut self, delta: isize, extend: bool) {
        let c = self.hex.cursor as isize + delta;
        let addr = c.clamp(self.hex.range.0 as isize, isize::MAX) as usize;
        self.hex_set_cursor(addr, extend);
    }

    /// Page haut / bas : curseur et fenêtre bougent ensemble.
    pub fn hex_page(&mut self, down: bool, extend: bool) {
        let n = self.hex.rows.saturating_sub(1).max(1) as isize;
        let n = if down { n } else { -n };
        let top = self.hex.top as isize + n * COLS as isize;
        self.hex.clamp_top(top.max(0) as usize);
        self.hex_move(n * COLS as isize, extend);
    }

    /// Un chiffre hexadécimal tapé : le premier est mis en attente, le second écrit l'octet
    /// (via `crust-core`) et avance le curseur.
    pub fn hex_type(&mut self, digit: u8, tx: &mut Tx) {
        let Some(hi) = self.hex.nibble.take() else {
            self.hex.anchor = self.hex.cursor;
            self.hex.nibble = Some(digit);
            return;
        };
        let Some(target) = self.target.clone() else {
            return;
        };
        let byte = memview::set_nibble(memview::set_nibble(0, hi, true), digit, false);
        let addr = self.hex.cursor;
        match memview::write_byte(target.memory(), addr, byte) {
            Ok(()) => {
                self.status = format!("0x{addr:X} ← {byte:02X}");
                self.hex_move(1, false);
            }
            Err(e) => {
                self.notify(
                    tx,
                    NoticeKind::Error,
                    "Écriture impossible",
                    Some(capitalize(&e.to_string())),
                );
                self.hex_publish();
            }
        }
    }

    /// Ctrl+C : les octets sélectionnés en hexadécimal (`64 00 00 00`).
    pub fn hex_copy(&mut self, tx: &mut Tx) -> Option<String> {
        let target = self.target.clone()?;
        let (lo, _) = self.hex.selection();
        let len = self.hex.selected_len().min(COPY_MAX);
        let s = memview::hex_string(&memview::read_masked(target.memory(), lo, len));
        tx.copy(s.clone());
        self.status = if len == 1 {
            "1 octet copié".into()
        } else {
            format!("{len} octets copiés")
        };
        Some(s)
    }

    /// « Ajouter aux adresses gardées » depuis une ligne de l'inspecteur.
    pub fn hex_keep(&mut self, ty: ScanType, tx: &mut Tx) {
        let addr = self.hex.selection().0;
        let entry = match ty {
            ScanType::Num(t) => TableEntry::numeric(&format!("Mémoire ({t})"), addr, t),
            _ => {
                let shown = self
                    .hex_inspect_value(ty)
                    .trim_start_matches("« ")
                    .trim_end_matches(" »")
                    .to_string();
                let size = ty.encode(&shown).map_or(1, |b| b.len().max(1));
                TableEntry {
                    description: format!("Mémoire ({})", ty.name()),
                    address: addr,
                    ty,
                    size,
                    frozen: false,
                    frozen_value: None,
                    pointer: None,
                }
            }
        };
        self.keep_entry(entry);
        self.notify(
            tx,
            NoticeKind::Success,
            "Adresse gardée",
            Some(format!("0x{addr:X} ({})", ty.name())),
        );
    }

    /// Valeur affichée par l'inspecteur pour `ty`.
    pub fn hex_inspect_value(&self, ty: ScanType) -> String {
        inspect_types()
            .iter()
            .position(|t| *t == ty)
            .and_then(|i| self.hex.inspect.get(i))
            .map(|l| l.get().to_string())
            .unwrap_or_default()
    }

    pub fn hex_begin_edit(&mut self, ty: ScanType) {
        let v = self.hex_inspect_value(ty);
        let v = if v == "—" {
            String::new()
        } else {
            v.trim_start_matches("« ")
                .trim_end_matches(" »")
                .to_string()
        };
        let mut text = TextEdit::new(v.clone());
        text.set_selection(0, v.len());
        text.focused = true;
        self.hex.inspect_edit = Some(InspectEdit { ty, text });
    }

    /// Écrit la valeur typée saisie dans l'inspecteur, à l'adresse du curseur.
    pub fn hex_commit_edit(&mut self, tx: &mut Tx) {
        let (Some(ed), Some(target)) = (self.hex.inspect_edit.take(), self.target.clone()) else {
            return;
        };
        let addr = self.hex.selection().0;
        let res = ed
            .ty
            .encode(&ed.text.text)
            .and_then(|b| target.memory().write(addr, &b).map(|_| b));
        match res {
            Ok(bytes) => {
                self.status = format!("0x{addr:X} ← {} ({})", ed.ty.format(&bytes), ed.ty.name());
                self.hex_publish();
            }
            Err(e) => {
                self.notify(
                    tx,
                    NoticeKind::Error,
                    "Valeur non écrite",
                    Some(capitalize(&e.to_string())),
                );
                self.hex.inspect_edit = Some(ed);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::{DemoProcess, HEALTH_ADDR};
    use crate::target::Source;

    fn app() -> App {
        let mut s = App::new(Source::Demo);
        s.target = Some(Arc::new(DemoProcess::test_target()));
        s
    }

    #[test]
    fn open_reads_the_health_bytes() {
        let mut s = app();
        let mut tx = Tx::default();
        s.show_in_memory(HEALTH_ADDR, &mut tx);
        assert_eq!(s.nav, Nav::Hex);
        assert!(s.hex.region.is_some());
        assert!(s.hex.top <= HEALTH_ADDR && HEALTH_ADDR < s.hex.top + s.hex.rows * COLS);
        let i = HEALTH_ADDR - s.hex.top;
        let hex: Vec<String> = (i..i + 4)
            .map(|k| s.hex.slots[k].hex.get().to_string())
            .collect();
        assert_eq!(hex, ["64", "00", "00", "00"]);
        assert_eq!(
            s.hex_inspect_value(ScanType::Num(crust_core::value::ValueType::I32)),
            "100"
        );
        s.hex_reset();
        assert!(!s.hex.open);
    }

    #[test]
    fn cursor_scroll_and_edit() {
        let mut s = app();
        let mut tx = Tx::default();
        s.show_in_memory(HEALTH_ADDR, &mut tx);
        s.hex_set_height(10.0 * ROW_H);
        assert_eq!(s.hex.rows, 10);
        // Flèche bas : une ligne plus loin ; Maj étend la sélection.
        s.hex_move(COLS as isize, true);
        assert_eq!(s.hex.cursor, HEALTH_ADDR + COLS);
        assert_eq!(s.hex.selected_len(), COLS + 1);
        // Page bas puis haut, le curseur reste visible.
        s.hex_page(true, false);
        assert!(s.hex.cursor >= s.hex.top && s.hex.cursor < s.hex.top + 10 * COLS);
        s.hex_page(false, false);
        // Début de la région : on ne sort pas de la plage.
        s.hex_set_cursor(0, false);
        assert_eq!(s.hex.cursor, s.hex.range.0);
        assert_eq!(s.hex.top, s.hex.range.0);
        s.hex_scroll(-5);
        assert_eq!(s.hex.top, s.hex.range.0);
        s.hex_scroll_to_fraction(1.0);
        assert_eq!(s.hex.top, s.hex.max_top());
        // Édition : « 6 » puis « 3 » écrit 0x63 = 99 à la vie.
        s.hex_set_cursor(HEALTH_ADDR, false);
        s.hex_type(6, &mut tx);
        assert_eq!(s.hex.nibble, Some(6));
        s.hex_type(3, &mut tx);
        assert_eq!(s.hex.cursor, HEALTH_ADDR + 1);
        let t = s.target.clone().unwrap();
        assert_eq!(
            crust_core::process::read_value(
                t.memory(),
                HEALTH_ADDR,
                crust_core::value::ValueType::I32
            )
            .unwrap(),
            Value::I32(99)
        );
        // Copie de la sélection.
        s.hex_set_cursor(HEALTH_ADDR, false);
        s.hex_set_cursor(HEALTH_ADDR + 3, true);
        assert_eq!(s.hex_copy(&mut tx).as_deref(), Some("63 00 00 00"));
    }

    #[test]
    fn inspector_edit_and_keep() {
        let mut s = app();
        let mut tx = Tx::default();
        s.show_in_memory(HEALTH_ADDR, &mut tx);
        let i32t = ScanType::Num(crust_core::value::ValueType::I32);
        s.hex_begin_edit(i32t);
        if let Some(e) = s.hex.inspect_edit.as_mut() {
            e.text = TextEdit::new("1234");
        }
        s.hex_commit_edit(&mut tx);
        assert!(s.hex.inspect_edit.is_none());
        assert_eq!(s.hex_inspect_value(i32t), "1234");
        // Saisie invalide : le champ reste ouvert avec une notification.
        s.hex_begin_edit(i32t);
        if let Some(e) = s.hex.inspect_edit.as_mut() {
            e.text = TextEdit::new("abc");
        }
        s.hex_commit_edit(&mut tx);
        assert!(s.hex.inspect_edit.is_some());
        s.hex_keep(i32t, &mut tx);
        assert_eq!(s.saved.rows.len(), 1);
        assert_eq!(s.saved.rows[0].entry.address, HEALTH_ADDR);
    }

    #[test]
    fn unmapped_address_shows_unknown_bytes() {
        let mut s = app();
        let mut tx = Tx::default();
        s.show_in_memory(0x10, &mut tx);
        assert!(s.hex.region.is_none());
        assert_eq!(s.hex.slots[0].hex.get().as_ref(), "??");
        assert_eq!(
            s.hex_inspect_value(ScanType::Num(crust_core::value::ValueType::U8)),
            "—"
        );
    }

    #[test]
    fn value_formatting() {
        assert_eq!(format_value(&Value::F32(1.5)), "1.5");
        assert_eq!(format_value(&Value::F32(1e20)), "1e20");
        assert_eq!(format_value(&Value::I32(-3)), "-3");
        assert!(is_printable(b'A') && !is_printable(0) && !is_printable(0x7F));
    }
}
