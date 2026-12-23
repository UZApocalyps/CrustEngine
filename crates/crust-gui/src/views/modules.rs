//! Vue Modules : les modules chargés (exécutable et DLL), triables et filtrables.

use crate::app::{fmt_addr, human_size, thousands, App};
use crate::theme::{radius, type_, Theme};
use crate::views::Screen;
use crate::widgets::{self, icons};
use rune::{col, row, text, Align, El};
use rune_kit::{
    glyphs, Cell, IconButton, IconButtonVariant, Kit, Spinner, Table, TableColumn, TextInput,
};
use std::borrow::Cow;

pub fn screen(s: &App, t: &Theme, k: &Kit) -> Screen {
    let m = &s.modules;
    let total: usize = m.all.iter().map(|x| x.size).sum();
    let subtitle = if m.loading && m.all.is_empty() {
        "Lecture des modules…".to_string()
    } else if m.visible.len() == m.all.len() {
        format!(
            "{} modules · {} en mémoire",
            thousands(m.all.len()),
            human_size(total)
        )
    } else {
        format!(
            "{} sur {} modules",
            thousands(m.visible.len()),
            thousands(m.all.len())
        )
    };
    let filter = TextInput::new(&m.query)
        .label("Filtrer les modules")
        .placeholder("Filtrer par nom ou chemin…")
        .leading_icon(&glyphs::SEARCH)
        .width(Some(260.0))
        .clear_button()
        .on_edit(|s: &mut App| &mut s.modules.query)
        .on_change(|s: &mut App, _| s.modules.refilter())
        .build(k)
        .key("module-filter");
    let refresh = IconButton::new(&icons::REFRESH)
        .variant(IconButtonVariant::Neutral)
        .label("Rafraîchir les modules")
        .help("Rafraîchir (F5)")
        .on_press(|s: &mut App| s.load_modules())
        .build(k)
        .key("module-refresh");

    let body = if m.loading && m.all.is_empty() {
        loading(t, k, "Lecture des modules…")
    } else if let (Some(e), true) = (&m.error, m.all.is_empty()) {
        widgets::empty_state(
            t,
            "modules-error",
            &glyphs::WARNING,
            "Modules illisibles",
            e,
            None,
        )
    } else if m.visible.is_empty() {
        let msg = format!("Aucun module ne correspond à « {} ».", m.query.text.trim());
        widgets::empty_state(
            t,
            "modules-none",
            &glyphs::SEARCH,
            "Aucun résultat",
            &msg,
            None,
        )
    } else {
        table_frame(t, table(s, t, k))
    };
    Screen {
        subtitle,
        actions: vec![filter, refresh],
        body,
    }
}

pub fn loading(t: &Theme, k: &Kit, label: &str) -> El {
    col()
        .key("loading")
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .center()
        .gap(12.0)
        .child(Spinner::new().size(22.0).build(k))
        .child(text(label.to_string()).font(type_::body()).color(t.muted))
}

/// Cadre arrondi commun aux tableaux.
pub fn table_frame(t: &Theme, table: El) -> El {
    col()
        .key("table-frame")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .radius(radius::CARD)
        .fill(t.surface)
        .border(1.0, t.border)
        .clip_rounded(radius::CARD)
        .child(table)
}

fn table(s: &App, t: &Theme, k: &Kit) -> El {
    let tt = *t;
    Table::new(
        |s: &App| &s.modules.table,
        |s: &mut App| &mut s.modules.table,
        |s: &App| s.modules.visible.len(),
        |s: &App, i| {
            let m = &s.modules.all[s.modules.visible[i]];
            Cow::Owned(format!("{:x}", m.base))
        },
    )
    .name("Modules")
    .style(t.table_style(k))
    .column(
        TableColumn::new("name", "Nom")
            .flex(1.2)
            .min(180.0)
            .sortable(),
    )
    .column(
        TableColumn::new("base", "Adresse de base")
            .width(190.0)
            .min(150.0)
            .sortable(),
    )
    .column(
        TableColumn::new("size", "Taille")
            .width(110.0)
            .align(Align::End)
            .sortable(),
    )
    .column(
        TableColumn::new("path", "Chemin")
            .flex(2.0)
            .min(200.0)
            .sortable(),
    )
    .cell(move |s: &App, i, col| {
        let m = &s.modules.all[s.modules.visible[i]];
        match col {
            "name" => {
                let exe = m.name.to_ascii_lowercase().ends_with(".exe");
                Cell::el(
                    row()
                        .gap(8.0)
                        .items_center()
                        .min_w(0.0)
                        .child(
                            rune::icon(
                                if exe {
                                    &icons::PROCESS
                                } else {
                                    &icons::MODULES
                                },
                                14.0,
                            )
                            .color(if exe {
                                tt.accent
                            } else {
                                tt.faint
                            }),
                        )
                        .child(
                            text(m.name.clone())
                                .font(type_::body())
                                .color(tt.text)
                                .truncate(),
                        ),
                )
                .label(m.name.clone())
            }
            "base" => Cell::text(fmt_addr(m.base)).mono().color(tt.address),
            "size" => Cell::text(human_size(m.size)).mono(),
            _ => Cell::text(m.path.display().to_string()).muted(),
        }
    })
    .on_sort(|s: &mut App, _, _, _| s.modules.refilter())
    .zebra(true)
    .build(s, k)
    .grow(1.0)
    .min_h(0.0)
}
