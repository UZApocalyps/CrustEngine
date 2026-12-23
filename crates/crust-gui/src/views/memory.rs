//! Outil « Mémoire » : barre « Aller à l'adresse », en-tête de la région, vue hexadécimale
//! virtualisée et panneau d'inspection. Aussi le menu contextuel « Afficher en mémoire »
//! partagé par tous les outils (clic droit sur une adresse).

use crate::app::{human_size, App};
use crate::hexview::inspect_types;
use crate::theme::{radius, space, type_, Theme};
use crate::views::regions::kind_label;
use crate::views::Screen;
use crate::widgets::hex_view::{self, short_addr, HEX_ICON};
use crate::widgets::{self, icons, keycap};
use crust_core::table::{format_address, resolve_to_module};
use crust_core::value::ScanType;
use rune::{col, el, icon, row, text, El, Key, KeyEvent, Tx};
use rune_kit::{
    Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit, MenuItem, TextInput,
};

/// Le menu contextuel des adresses, posé une fois autour de la zone principale. Les éléments
/// qui affichent une adresse l'ouvrent avec `on_secondary_press` (voir `address_menu_trigger`).
pub fn address_menu(s: &App, k: &Kit, trigger: El, layer: &mut Vec<El>) -> El {
    let point = s.hex.menu.map(|(_, p)| p);
    let addr = s.hex.menu.map_or(0, |(a, _)| a);
    let shown = format_address(addr, &s.modules.all);
    rune_kit::context_menu("addr-menu", trigger.h_full(), point)
        .label(format!("Adresse {shown}"))
        .item(
            MenuItem::new("Afficher en mémoire")
                .key("menu-show-memory")
                .icon(&HEX_ICON)
                .on_select_tx(move |s: &mut App, tx: &mut Tx| {
                    s.hex.menu = None;
                    s.show_in_memory(addr, tx);
                }),
        )
        .item(
            MenuItem::new("Rechercher les pointeurs")
                .key("menu-find-pointers")
                .icon(&crate::views::pointers::POINTER_ICON)
                .on_select_tx(move |s: &mut App, _tx: &mut Tx| {
                    s.hex.menu = None;
                    s.pointers_search_from(addr);
                }),
        )
        .item(
            MenuItem::new("Copier l'adresse")
                .key("menu-copy-address")
                .on_select_tx(move |s: &mut App, tx: &mut Tx| {
                    s.hex.menu = None;
                    tx.copy(format!("0x{addr:X}"));
                    s.status = format!("Adresse copiée : 0x{addr:X}");
                }),
        )
        .on_close(|s: &mut App| s.hex.menu = None)
        .build(k, layer)
        // L'ancre du menu enveloppe la zone : elle doit en garder la taille.
        .w_full()
        .grow(1.0)
        .min_h(0.0)
}

/// Rend `e` (une adresse affichée) cliquable au bouton droit : ouvre le menu des adresses.
pub fn address_menu_trigger(e: El, addr: usize) -> El {
    e.on_secondary_press(move |s: &mut App, p, _tx: &mut Tx| s.hex.menu = Some((addr, p)))
}

fn go_bar(s: &App, t: &Theme, k: &Kit) -> El {
    let input = TextInput::new(&s.hex.location)
        .label("Aller à l'adresse")
        .placeholder("0x7FF6A1B2C3D0 ou test-target.exe+0x2A40")
        .leading_icon(&rune_kit::glyphs::SEARCH)
        .width(None)
        .text_style(type_::mono(13.5))
        .invalid(s.hex.location_error.is_some())
        .on_edit(|s: &mut App| &mut s.hex.location)
        .on_submit(|s: &mut App, tx: &mut Tx| s.hex_go(tx))
        .build(k)
        .key("hex-goto")
        .grow(1.0);
    let go = Button::new("Aller")
        .variant(ButtonVariant::Submit)
        .leading(icon(&HEX_ICON, 14.0))
        .on_press(|s: &mut App, tx: &mut Tx| s.hex_go(tx))
        .build(k)
        .key("hex-go");
    let mut c = col().key("hex-goto-card").w_full().gap(6.0).child(
        row()
            .w_full()
            .gap(10.0)
            .items_center()
            .child(input)
            .child(go),
    );
    if let Some(e) = &s.hex.location_error {
        c = c.child(text(e.clone()).font(type_::caption()).color(t.error).wrap());
    }
    c
}

/// En-tête de la région courante : début – fin, taille, protection, type, module.
fn region_strip(s: &App, t: &Theme) -> El {
    let h = &s.hex;
    let stat = |label: &str, value: El| {
        row()
            .gap(6.0)
            .items_center()
            .child(
                text(label.to_string())
                    .font(type_::overline())
                    .color(t.faint),
            )
            .child(value)
    };
    let mono = |v: String, c| text(v).font(type_::mono(12.5)).color(c);
    let mut strip = row()
        .key("hex-region")
        .w_full()
        .h(40.0)
        .px(geom_pad())
        .gap(18.0)
        .items_center();
    match &h.region {
        Some(r) => {
            let p = &r.protection;
            let color = if p.executable {
                t.copper
            } else if p.writable {
                t.accent
            } else {
                t.muted
            };
            strip = strip
                .child(stat(
                    "RÉGION",
                    row()
                        .gap(6.0)
                        .items_center()
                        .child(mono(short_addr(r.base), t.address))
                        .child(text("–").font(type_::caption()).color(t.faint))
                        .child(mono(short_addr(r.base + r.size), t.muted)),
                ))
                .child(stat("TAILLE", mono(human_size(r.size), t.text)))
                .child(widgets::tag(p.short()[..3].to_string(), color, true))
                .child(
                    text(kind_label(r.kind))
                        .font(type_::caption())
                        .color(t.muted),
                );
            let module = s
                .modules
                .all
                .iter()
                .find(|m| r.base >= m.base && r.base - m.base < m.size);
            if let Some(m) = module {
                strip = strip.child(stat(
                    "MODULE",
                    text(m.name.clone())
                        .font(type_::body_medium())
                        .color(t.text),
                ));
            }
        }
        None => {
            strip = strip
                .child(icon(&rune_kit::glyphs::WARNING, 14.0).color(t.warning))
                .child(
                    text("Hors de toute région validée : les octets illisibles s'affichent ??")
                        .font(type_::caption())
                        .color(t.muted),
                );
        }
    }
    strip.child(el().grow(1.0)).child(
        row()
            .key("hex-live")
            .gap(6.0)
            .items_center()
            .child(el().size(6.0, 6.0).radius(3.0).fill(t.success))
            .child(text("Direct · 10 Hz").font(type_::caption()).color(t.muted)),
    )
}

fn geom_pad() -> f32 {
    hex_view::geom::PAD_X
}

fn edit_keys(s: &mut App, ev: &KeyEvent, _tx: &mut Tx) -> bool {
    if ev.key == Key::Escape {
        s.hex.inspect_edit = None;
        return true;
    }
    false
}

fn inspect_label(ty: ScanType) -> &'static str {
    match ty {
        ScanType::Utf8 => "UTF-8",
        ScanType::Utf16 => "UTF-16",
        other => other.name(),
    }
}

/// Le panneau d'inspection : l'octet du curseur lu dans tous les types (petit-boutiste).
fn inspector(s: &App, t: &Theme, k: &Kit) -> El {
    let h = &s.hex;
    let at = format_address(h.selection().0, &s.modules.all);
    let sel = h.selected_len();
    let mut rows = col().key("inspect-rows").w_full().gap(1.0);
    for (i, ty) in inspect_types().into_iter().enumerate() {
        let id = ty.name();
        let editing = h.inspect_edit.as_ref().filter(|e| e.ty == ty);
        let value: El = match editing {
            Some(ed) => TextInput::new(&ed.text)
                .label(format!("Nouvelle valeur ({})", inspect_label(ty)))
                .width(None)
                .height(24.0)
                .text_style(type_::mono(12.5))
                .on_edit(|s: &mut App| match s.hex.inspect_edit.as_mut() {
                    Some(e) => &mut e.text,
                    // Jamais atteint : le champ n'existe que pendant une modification.
                    None => &mut s.hex.scratch,
                })
                .on_submit(|s: &mut App, tx: &mut Tx| s.hex_commit_edit(tx))
                .on_key_preview(edit_keys)
                .build(k)
                .key(format!("inspect-edit-{id}"))
                .grow(1.0),
            None => text("")
                .key(format!("inspect-val-{id}"))
                .font(type_::mono(12.5))
                .color(if ty.is_text() { t.address } else { t.text })
                .grow(1.0)
                .min_w(0.0)
                .h(18.0)
                .truncate()
                .live_text(&h.inspect[i])
                .help("Double-cliquez pour modifier")
                .on_double_press(move |s: &mut App| s.hex_begin_edit(ty)),
        };
        let keep = IconButton::new(&icons::PIN)
            .variant(IconButtonVariant::Ghost)
            .control_size(ControlSize::Mini)
            .label("Ajouter aux adresses gardées")
            .help(format!(
                "Ajouter aux adresses gardées ({})",
                inspect_label(ty)
            ))
            .on_press(move |s: &mut App, tx: &mut Tx| s.hex_keep(ty, tx))
            .build(k)
            .key(format!("inspect-keep-{id}"));
        if i == 10 {
            rows = rows.child(el().w_full().h(1.0).fill(t.border).my(3.0));
        }
        rows = rows.child(
            row()
                .key(format!("inspect-{id}"))
                .w_full()
                .h(23.0)
                .px(8.0)
                .gap(10.0)
                .radius(6.0)
                .items_center()
                .hover_fill(t.raised)
                .child(
                    text(inspect_label(ty))
                        .font(type_::mono_medium(12.0))
                        .color(t.muted)
                        .w(48.0),
                )
                .child(value)
                .child(keep),
        );
    }
    let selection = if sel > 1 {
        format!("{sel} octets sélectionnés")
    } else {
        "Petit-boutiste (little-endian)".to_string()
    };
    col()
        .key("inspector")
        .w(272.0)
        .h_full()
        .radius(radius::CARD)
        .fill(t.surface)
        .border(1.0, t.border)
        .clip_rounded(radius::CARD)
        .child(
            col()
                .w_full()
                .px(space::LG)
                .pt(14.0)
                .pb(10.0)
                .gap(3.0)
                .child(
                    row()
                        .gap(8.0)
                        .items_center()
                        .child(text("Inspecteur").font(type_::emphasis()).color(t.text))
                        .child(el().grow(1.0))
                        .child(text(selection).font(type_::caption()).color(t.faint)),
                )
                .child(
                    text(at)
                        .key("inspect-address")
                        .font(type_::mono(12.5))
                        .color(t.address)
                        .truncate(),
                ),
        )
        .child(el().w_full().h(1.0).fill(t.border))
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .padding(6.0)
                .scroll(rune::ScrollSpec::default())
                .child(rows),
        )
        .child(el().w_full().h(1.0).fill(t.border))
        .child(
            row()
                .w_full()
                .px(space::LG)
                .py(9.0)
                .gap(12.0)
                .child(hint(t, &["0-F"], "écrire"))
                .child(hint(t, &["Ctrl", "C"], "copier")),
        )
}

fn hint(t: &Theme, keys: &[&str], what: &str) -> El {
    let mut r = row().gap(3.0).items_center();
    for k in keys {
        r = r.child(keycap(t, k));
    }
    r.child(
        text(what.to_string())
            .font(type_::caption())
            .color(t.faint)
            .pl(4.0),
    )
}

pub fn screen(s: &App, t: &Theme, k: &Kit) -> Screen {
    let h = &s.hex;
    let subtitle = if h.open {
        let m = resolve_to_module(h.cursor, &s.modules.all)
            .map(|(n, o)| format!(" · {n}+{o:#X}"))
            .unwrap_or_default();
        let (lo, hi) = h.selection();
        if lo == hi {
            format!("Curseur 0x{lo:X}{m}")
        } else {
            format!("Sélection 0x{lo:X} – 0x{hi:X} · {} octets", hi - lo + 1)
        }
    } else {
        "Voir et modifier la mémoire brute autour d'une adresse".into()
    };
    let content = if h.open {
        let card = col()
            .key("hex-card")
            .grow(1.0)
            .min_w(0.0)
            .h_full()
            .radius(radius::CARD)
            .fill(t.surface)
            .border(1.0, t.border)
            .clip_rounded(radius::CARD)
            .child(region_strip(s, t))
            .child(el().w_full().h(1.0).fill(t.border))
            .child(hex_view::grid(s, t));
        row()
            .key("hex-main")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .gap(14.0)
            .child(card)
            .child(inspector(s, t, k))
    } else {
        widgets::empty_state(
            t,
            "hex-empty",
            &HEX_ICON,
            "Aucune adresse ouverte",
            "Saisissez une adresse (ou module+offset) ci-dessus, ou faites un clic droit sur une adresse du scanner, des adresses gardées ou des régions : « Afficher en mémoire ».",
            None,
        )
    };
    Screen {
        subtitle,
        actions: vec![],
        body: col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .gap(12.0)
            .child(go_bar(s, t, k))
            .child(content),
    }
}
