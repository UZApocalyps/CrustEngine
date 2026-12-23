//! La grille hexadécimale : colonnes adresse / 16 octets / ASCII, en chasse fixe.
//!
//! Seules les lignes visibles sont construites. Chaque cellule est liée à l'emplacement live
//! de sa position à l'écran (`hexview::ByteSlot`, clés stables `hx-{ligne}-{colonne}`) : le
//! thread de rafraîchissement change le texte, la couleur et le surlignage sans reconstruire
//! la vue. La vue n'est reconstruite qu'au défilement, au déplacement du curseur ou à la
//! sélection. La souris est gérée par un seul `on_drag` sur la zone des lignes (géométrie fixe
//! ci-dessous), le clavier par `on_key` sur la grille qui a le focus.

use crate::app::App;
use crate::hexview::{COLS, ROW_H};
use crate::theme::{motion, type_, Theme};
use rune::{col, el, row, text, Align, Cursor, El, Icon, Key, KeyEvent, Phase, Tx};

/// Icône de l'outil : une grille d'octets traversée par la ligne de scan.
pub static HEX_ICON: Icon = Icon {
    name: "crust-hex",
    view: 16.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"><rect x="2" y="2.5" width="12" height="11" rx="2"/></g><g fill="currentColor"><rect x="4.2" y="4.8" width="2" height="1.6" rx=".5"/><rect x="7" y="4.8" width="2" height="1.6" rx=".5"/><rect x="9.8" y="4.8" width="2" height="1.6" rx=".5"/><rect x="4.2" y="9.6" width="2" height="1.6" rx=".5"/><rect x="7" y="9.6" width="2" height="1.6" rx=".5"/><rect x="9.8" y="9.6" width="2" height="1.6" rx=".5" opacity=".45"/><rect x="2.6" y="7.45" width="10.8" height="1.1" rx=".55"/></g>"#,
};

/// Géométrie de la grille (points), utilisée à la fois pour la mise en page et pour retrouver
/// l'octet sous la souris.
pub mod geom {
    use super::COLS;

    pub const PAD_X: f32 = 14.0;
    pub const ADDR_W: f32 = 104.0;
    pub const GAP: f32 = 14.0;
    pub const CELL_W: f32 = 22.0;
    /// Espace supplémentaire entre les octets 7 et 8.
    pub const GROUP_GAP: f32 = 8.0;
    pub const ASCII_W: f32 = 9.0;

    pub const HEX_X: f32 = PAD_X + ADDR_W + GAP;
    pub const HEX_W: f32 = COLS as f32 * CELL_W + GROUP_GAP;
    pub const ASCII_X: f32 = HEX_X + HEX_W + GAP;
    pub const WIDTH: f32 = ASCII_X + COLS as f32 * ASCII_W + PAD_X;

    /// Abscisse de l'octet `j` dans la colonne hexadécimale.
    pub fn cell_x(j: usize) -> f32 {
        HEX_X + j as f32 * CELL_W + if j >= COLS / 2 { GROUP_GAP } else { 0.0 }
    }

    /// Colonne (0..16) sous l'abscisse `x`, côté hexadécimal ou ASCII.
    pub fn column_at(x: f32) -> usize {
        let j = if x >= ASCII_X - GAP / 2.0 {
            ((x - ASCII_X) / ASCII_W).floor()
        } else {
            let rel = x - HEX_X;
            let half = (COLS / 2) as f32 * CELL_W;
            if rel < half + GROUP_GAP / 2.0 {
                (rel / CELL_W).floor()
            } else {
                ((rel - GROUP_GAP) / CELL_W).floor()
            }
        };
        j.clamp(0.0, (COLS - 1) as f32) as usize
    }
}

/// Adresse sur 12 chiffres (espace utilisateur) groupés par 4, ou 16 au-delà.
pub fn short_addr(a: usize) -> String {
    if a >> 48 == 0 {
        let h = format!("{a:012X}");
        format!("{}`{}", &h[..4], &h[4..])
    } else {
        crate::app::fmt_addr(a)
    }
}

/// Clavier de la grille : flèches, Page haut/bas, Début/Fin, chiffres hexadécimaux (édition),
/// Échap, Ctrl+C.
pub fn on_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !s.hex.open {
        return false;
    }
    let shift = ev.mods.shift;
    let cols = COLS as isize;
    match &ev.key {
        Key::Left => s.hex_move(-1, shift),
        Key::Right => s.hex_move(1, shift),
        Key::Up => s.hex_move(-cols, shift),
        Key::Down => s.hex_move(cols, shift),
        Key::PageUp => s.hex_page(false, shift),
        Key::PageDown => s.hex_page(true, shift),
        Key::Home if ev.mods.cmd => s.hex_set_cursor(s.hex.range.0, shift),
        Key::End if ev.mods.cmd => s.hex_set_cursor(s.hex.range.1.saturating_sub(1), shift),
        Key::Home => s.hex_set_cursor(s.hex.cursor & !(COLS - 1), shift),
        Key::End => s.hex_set_cursor((s.hex.cursor & !(COLS - 1)) + COLS - 1, shift),
        Key::Command('c') => {
            s.hex_copy(tx);
        }
        Key::Escape if s.hex.nibble.is_some() || s.hex.selected_len() > 1 => {
            s.hex.nibble = None;
            s.hex.anchor = s.hex.cursor;
        }
        Key::Text(t) if !ev.mods.cmd => {
            let mut chars = t.chars();
            match (chars.next().and_then(|c| c.to_digit(16)), chars.next()) {
                (Some(d), None) => s.hex_type(d as u8, tx),
                _ => return false,
            }
        }
        _ => return false,
    }
    true
}

/// Souris : appui = curseur (Maj étend), glisser = sélection.
fn on_drag(s: &mut App, d: &mut rune::Drag, tx: &mut Tx) {
    let rows = s.hex.shown_rows();
    if rows == 0 {
        return;
    }
    let r = ((d.y / ROW_H).floor().max(0.0) as usize).min(rows - 1);
    let addr = s.hex.top + r * COLS + geom::column_at(d.x);
    match d.phase {
        Phase::Down => {
            s.saved.focused = false;
            s.hex_set_cursor(addr, tx.mods().shift);
            tx.focus("hex-grid", false);
        }
        Phase::Move => {
            if addr != s.hex.cursor {
                s.hex_set_cursor(addr, true);
            }
        }
        Phase::Up => {}
    }
}

fn header(s: &App, t: &Theme) -> El {
    let cur = s.hex.cursor % COLS;
    let mut h = row()
        .key("hx-head")
        .w(geom::WIDTH)
        .h(26.0)
        .items_center()
        .child(
            text("Adresse")
                .font(type_::overline())
                .color(t.faint)
                .absolute(geom::PAD_X, 6.0),
        );
    for j in 0..COLS {
        h = h.child(
            text(format!("{j:02X}"))
                .key(format!("hx-col-{j}"))
                .font(type_::mono_medium(11.5))
                .color(if j == cur { t.accent } else { t.faint })
                .w(geom::CELL_W)
                .align(Align::Center)
                .absolute(geom::cell_x(j), 4.0),
        );
    }
    h.child(
        text("ASCII")
            .font(type_::overline())
            .color(t.faint)
            .absolute(geom::ASCII_X, 6.0),
    )
}

fn byte_row(s: &App, t: &Theme, i: usize) -> El {
    let h = &s.hex;
    let addr = h.top + i * COLS;
    let (lo, hi) = h.selection();
    let multi = lo != hi;
    let cursor_row = h.cursor & !(COLS - 1) == addr;
    let glow_color = t.accent.alpha(if t.dark { 0.30 } else { 0.22 });
    let mut r = row()
        .key(format!("hx-r{i}"))
        .w(geom::WIDTH)
        .h(ROW_H)
        .fill(if cursor_row {
            t.accent.alpha(if t.dark { 0.045 } else { 0.05 })
        } else {
            t.surface.alpha(0.0)
        })
        .child(
            text(short_addr(addr))
                .key(format!("hx-a{i}"))
                .font(type_::mono(12.5))
                .color(if cursor_row { t.accent } else { t.muted })
                .absolute(geom::PAD_X, 2.0),
        );
    for j in 0..COLS {
        let a = addr + j;
        let slot = &h.slots[i * COLS + j];
        let is_cursor = a == h.cursor;
        let selected = multi && a >= lo && a <= hi;
        let fill = if is_cursor {
            t.accent.alpha(if t.dark { 0.26 } else { 0.20 })
        } else if selected {
            t.selection
        } else {
            t.surface.alpha(0.0)
        };
        let glow = el()
            .key(format!("hx-g-{i}-{j}"))
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .radius(4.0)
            .fill(glow_color)
            .live_opacity(
                slot.flash
                    .smooth(motion::flash_in())
                    .rest(motion::flash_out()),
            );
        let label = match (is_cursor, h.nibble) {
            (true, Some(n)) => text(format!("{n:X}_"))
                .key(format!("hx-p-{i}-{j}"))
                .font(type_::mono_medium(12.5))
                .color(t.accent)
                .w_full()
                .align(Align::Center),
            _ => text("")
                .key(format!("hx-t-{i}-{j}"))
                .font(type_::mono(12.5))
                .w_full()
                .h(18.0)
                .align(Align::Center)
                .live_text(&slot.hex)
                .live_text_color(&slot.hex_color),
        };
        let mut cell = row()
            .key(format!("hx-{i}-{j}"))
            .w(geom::CELL_W - 3.0)
            .h(ROW_H - 4.0)
            .radius(4.0)
            .items_center()
            .fill(fill)
            .absolute(geom::cell_x(j) + 1.5, 2.0)
            .child(glow)
            .child(label);
        if is_cursor {
            cell = cell.border(
                1.0,
                t.accent
                    .alpha(if s.hex.nibble.is_some() { 1.0 } else { 0.7 }),
            );
        }
        r = r.child(cell);
    }
    for j in 0..COLS {
        let a = addr + j;
        let slot = &h.slots[i * COLS + j];
        let mark = if a == h.cursor {
            t.accent.alpha(if t.dark { 0.26 } else { 0.20 })
        } else if multi && a >= lo && a <= hi {
            t.selection
        } else {
            t.surface.alpha(0.0)
        };
        r = r.child(
            text("")
                .key(format!("ha-{i}-{j}"))
                .font(type_::mono(12.5))
                .w(geom::ASCII_W)
                .h(ROW_H - 4.0)
                .align(Align::Center)
                .fill(mark)
                .live_text(&slot.ascii)
                .live_text_color(&slot.ascii_color)
                .absolute(geom::ASCII_X + j as f32 * geom::ASCII_W, 2.0),
        );
    }
    r
}

/// Barre de défilement de toute la plage (la position est celle de la première ligne).
fn scroll_bar(s: &App, t: &Theme) -> El {
    let h = &s.hex;
    let track = h.rows as f32 * ROW_H;
    let total = h.total_rows().max(1) as f32;
    let thumb = (track * h.rows as f32 / total).clamp(28.0, track);
    let span = (h.max_top() - h.range.0) / COLS;
    let frac = if span == 0 {
        0.0
    } else {
        ((h.top - h.range.0) / COLS) as f32 / span as f32
    };
    let y = (track - thumb) * frac;
    let mut bar = el()
        .key("hx-scroll")
        .w(12.0)
        .h(track)
        .role("scrollbar")
        .label("Défilement de la région")
        .cursor(Cursor::Default)
        .on_drag(move |s: &mut App, d: &mut rune::Drag, _tx: &mut Tx| {
            let range = (track - thumb).max(1.0);
            s.hex_scroll_to_fraction((d.y - thumb / 2.0) / range);
        });
    if span > 0 {
        bar = bar.child(
            el().key("hx-thumb")
                .w(6.0)
                .h(thumb)
                .radius(3.0)
                .fill(t.border_strong)
                .hover_fill(t.muted)
                .absolute(3.0, y),
        );
    }
    bar
}

/// La grille complète : en-tête des colonnes, lignes visibles, barre de défilement.
pub fn grid(s: &App, t: &Theme) -> El {
    let shown = s.hex.shown_rows();
    let mut lines = col()
        .key("hx-lines")
        .w(geom::WIDTH)
        .grow(1.0)
        .min_h(0.0)
        .clip_y()
        .cursor(Cursor::Text)
        .on_layout(|s: &mut App, r: [f32; 4]| s.hex_set_height(r[3]))
        .on_drag(on_drag);
    for i in 0..shown {
        lines = lines.child(byte_row(s, t, i));
    }
    let body = row()
        .key("hx-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(lines)
        .child(el().grow(1.0))
        .child(scroll_bar(s, t));
    col()
        .key("hex-grid")
        .role("grid")
        .label("Vue hexadécimale")
        .focusable(true)
        .focus_ring(1.5, -1.0, t.accent.alpha(0.6))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .on_key(on_key)
        .on_wheel(|s: &mut App, ev: rune::WheelEvent, _tx: &mut Tx| {
            s.hex_wheel(ev.dy);
            true
        })
        .child(header(s, t))
        .child(el().w_full().h(1.0).fill(t.border))
        .child(el().h(4.0))
        .child(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_testing_matches_layout() {
        for j in 0..COLS {
            assert_eq!(geom::column_at(geom::cell_x(j) + 2.0), j, "hex {j}");
            assert_eq!(geom::column_at(geom::cell_x(j) + geom::CELL_W - 2.0), j);
            let ax = geom::ASCII_X + j as f32 * geom::ASCII_W + 1.0;
            assert_eq!(geom::column_at(ax), j, "ascii {j}");
        }
        assert_eq!(geom::column_at(0.0), 0);
        assert_eq!(geom::column_at(10_000.0), COLS - 1);
    }

    #[test]
    fn short_addresses() {
        assert_eq!(short_addr(0x01F4_A3C0_2A40), "01F4`A3C02A40");
        assert_eq!(short_addr(0xFFFF_8000_0000_0000), "FFFF8000`00000000");
    }
}
