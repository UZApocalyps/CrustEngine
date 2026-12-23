//! Tableau virtualisé des résultats de scan : seules les lignes visibles sont construites, leurs
//! résultats sont lus page par page (`ScanResults::page`) et leur valeur actuelle est rafraîchie
//! en direct par un thread de fond (voir `scanner::ResultRows`).

use crate::app::App;
use crate::theme::{motion, type_, Theme};
use crust_core::table::resolve_to_module;
use crust_core::value::ScanType;
use rune::{el, row, text, El, Tx};
use rune_kit::{Cell, Kit, Table, TableColumn};
use std::borrow::Cow;

/// Adresse en deux tons : `module.exe+0x2A40` (module discret) ou l'adresse brute.
pub fn address_el(t: &Theme, address: usize, modules: &[crust_core::process::ModuleInfo]) -> El {
    let font = type_::mono(13.0);
    // Clic droit : « Afficher en mémoire ».
    let el = match resolve_to_module(address, modules) {
        Some((name, off)) => row()
            .min_w(0.0)
            .child(text(name.to_string()).font(font).color(t.muted))
            .child(text(format!("+{off:#X}")).font(font).color(t.address)),
        None => row().min_w(0.0).child(
            text(format!("{address:#X}"))
                .font(font)
                .color(t.address)
                .truncate(),
        ),
    };
    crate::views::memory::address_menu_trigger(el, address)
}

/// Valeur live avec son surlignage doux quand elle change.
pub fn live_cell(
    t: &Theme,
    key: String,
    value: &rune::LiveText,
    flash: &rune::Live<f32>,
    color: rune::Color,
) -> El {
    let glow = el()
        .pin(Some(-6.0), Some(-3.0), Some(-6.0), Some(-3.0))
        .radius(6.0)
        .fill(t.accent.alpha(if t.dark { 0.20 } else { 0.16 }))
        .live_opacity(flash.smooth(motion::flash_in()).rest(motion::flash_out()));
    row()
        .key(key)
        .grow(1.0)
        .min_w(0.0)
        .h(20.0)
        .items_center()
        .child(glow)
        .child(
            text("")
                .w_full()
                .h(18.0)
                .font(type_::mono_medium(13.0))
                .color(color)
                .truncate()
                .live_text(value),
        )
}

fn row_index(id: &str) -> Option<u64> {
    id.parse().ok()
}

pub fn build(s: &App, t: &Theme, k: &Kit) -> El {
    let tt = *t;
    let show_type = s.scanner.ty == ScanType::AllInts;
    let mut table = Table::new(
        |s: &App| &s.scanner.table,
        |s: &mut App| &mut s.scanner.table,
        |s: &App| s.scanner.rows.count.min(usize::MAX as u64) as usize,
        |_s: &App, i| Cow::Owned(i.to_string()),
    )
    .name("Résultats du scan")
    .style(t.table_style(k))
    .column(TableColumn::new("address", "Adresse").flex(1.4).min(220.0));
    if show_type {
        table = table.column(TableColumn::new("type", "Type").width(80.0));
    }
    table
        .column(
            TableColumn::new("value", "Valeur actuelle")
                .flex(1.0)
                .min(150.0),
        )
        .column(
            TableColumn::new("previous", "Précédente")
                .flex(0.8)
                .min(120.0),
        )
        .cell(move |s: &App, i, col| {
            let Some(e) = s.result_at(i as u64) else {
                return Cell::text("…").muted();
            };
            match col {
                "address" => Cell::el(
                    address_el(&tt, e.address, &s.modules.all).key(format!("res-{:x}", e.address)),
                )
                .label(format!("{:#x}", e.address)),
                "type" => Cell::text(e.ty.name()).mono().muted(),
                "value" => {
                    let slot = s.scanner.rows.bind(i as u64, &e);
                    Cell::el(live_cell(
                        &tt,
                        format!("res-value-{i}"),
                        &slot.value,
                        &slot.flash,
                        tt.text,
                    ))
                    .label(e.value_string())
                }
                _ => Cell::text(e.previous_string()).mono().muted(),
            }
        })
        .on_open(|s: &mut App, id, tx: &mut Tx| {
            if let Some(i) = row_index(id) {
                s.keep_result(i, tx);
            }
        })
        .on_select(|s: &mut App, _id, _tx: &mut Tx| {
            s.saved.focused = false;
        })
        .zebra(true)
        .build(s, k)
        .grow(1.0)
        .min_h(0.0)
}

/// La ligne sélectionnée dans le tableau des résultats.
pub fn selected(s: &App) -> Option<u64> {
    s.scanner.table.selected().next().and_then(row_index)
}
