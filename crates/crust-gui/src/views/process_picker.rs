//! Dialogue « Choisir un processus » : liste filtrable et triable, ouverture en tâche de fond.

use crate::app::{thousands, App};
use crate::theme::{radius, type_, Theme};
use crate::widgets::{self, icons};
use crust_core::process::Arch;
use rune::{col, row, text, Align, El, Tx};
use rune_kit::{
    glyphs, Button, ButtonVariant, Cell, Dialog, IconButton, IconButtonVariant, Kit, Spinner,
    Table, TableColumn, TextInput,
};
use std::borrow::Cow;

fn attach_selected(s: &mut App, _tx: &mut Tx) {
    let pid =
        s.picker.selected().map(|p| p.pid).or_else(|| {
            (s.picker.visible.len() == 1).then(|| s.picker.all[s.picker.visible[0]].pid)
        });
    if let Some(pid) = pid {
        s.request_attach(pid);
    }
}

pub fn dialog(s: &App, t: &Theme, k: &Kit, layer: &mut Vec<El>) {
    let p = &s.picker;
    let search = TextInput::new(&p.query)
        .label("Filtrer les processus")
        .placeholder("Filtrer par nom ou PID…")
        .leading_icon(&glyphs::SEARCH)
        .width(None)
        .clear_button()
        .on_edit(|s: &mut App| &mut s.picker.query)
        .on_change(|s: &mut App, _| s.picker.refilter())
        .on_submit(attach_selected)
        .build(k)
        .key("process-search")
        .grow(1.0);
    let refresh = IconButton::new(&icons::REFRESH)
        .variant(IconButtonVariant::Neutral)
        .label("Rafraîchir la liste")
        .help("Rafraîchir la liste")
        .on_press(|s: &mut App| s.refresh_processes())
        .build(k)
        .key("process-refresh");

    let body = if p.loading && p.all.is_empty() {
        col()
            .key("process-loading")
            .grow(1.0)
            .min_h(0.0)
            .center()
            .gap(12.0)
            .child(Spinner::new().size(22.0).build(k))
            .child(
                text("Chargement des processus…")
                    .font(type_::body())
                    .color(t.muted),
            )
    } else if p.visible.is_empty() {
        let (title, msg) = if p.all.is_empty() {
            (
                "Aucun processus",
                "La liste est vide. Rafraîchissez-la pour réessayer.".to_string(),
            )
        } else {
            (
                "Aucun résultat",
                format!(
                    "Aucun processus ne correspond à « {} ».",
                    p.query.text.trim()
                ),
            )
        };
        col()
            .key("process-empty")
            .grow(1.0)
            .min_h(0.0)
            .radius(10.0)
            .border(1.0, t.border)
            .child(widgets::empty_state(
                t,
                "process-none",
                &glyphs::SEARCH,
                title,
                &msg,
                None,
            ))
    } else {
        table(s, t, k)
    };

    let count = if p.all.is_empty() {
        String::new()
    } else if p.visible.len() == p.all.len() {
        format!("{} processus", thousands(p.all.len()))
    } else {
        format!(
            "{} sur {} processus",
            thousands(p.visible.len()),
            thousands(p.all.len())
        )
    };
    let attaching = s.attaching.is_some();
    let can_attach = !attaching && (p.selected().is_some() || p.visible.len() == 1);
    let footer = row()
        .key("picker-footer")
        .w_full()
        .px(20.0)
        .py(14.0)
        .gap(8.0)
        .items_center()
        .child(text(count).font(type_::caption()).color(t.muted).grow(1.0))
        .child(
            Button::new("Annuler")
                .variant(ButtonVariant::Ghost)
                .on_press(|s: &mut App| s.close_picker())
                .build(k)
                .key("picker-cancel"),
        )
        .child(
            Button::new(if attaching {
                "Ouverture…"
            } else {
                "S'attacher"
            })
            .variant(if attaching {
                ButtonVariant::Loading
            } else {
                ButtonVariant::Submit
            })
            .disabled(!can_attach)
            .on_press(attach_selected)
            .build(k)
            .key("picker-attach"),
        );

    let content = col()
        .key("picker-body")
        .w_full()
        .h_full()
        .min_h(0.0)
        .px(20.0)
        .pb(4.0)
        .gap(12.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(search)
                .child(refresh),
        )
        .child(body);

    Dialog::new("process-picker", "Choisir un processus")
        .description("Double-cliquez sur un programme, ou sélectionnez-le puis « S'attacher ».")
        .width(600.0)
        .height(560.0)
        .open(p.open)
        .close_label("Fermer")
        .body_scrollable(false)
        .on_close(|s: &mut App| s.close_picker())
        .child(content)
        .footer(footer)
        .build(k, layer);
}

fn table(s: &App, t: &Theme, k: &Kit) -> El {
    let tt = *t;
    let table = Table::new(
        |s: &App| &s.picker.table,
        |s: &mut App| &mut s.picker.table,
        |s: &App| s.picker.visible.len(),
        |s: &App, i| Cow::Owned(s.picker.all[s.picker.visible[i]].pid.to_string()),
    )
    .name("Processus")
    .style(t.table_style(k))
    .column(
        TableColumn::new("icon", "")
            .label("Icône")
            .width(44.0)
            .resizable(false),
    )
    .column(
        TableColumn::new("name", "Nom")
            .flex(2.0)
            .min(180.0)
            .sortable(),
    )
    .column(
        TableColumn::new("pid", "PID")
            .width(96.0)
            .align(Align::End)
            .sortable(),
    )
    .column(
        TableColumn::new("arch", "Architecture")
            .width(130.0)
            .sortable(),
    )
    .cell(move |s: &App, i, col| {
        let p = &s.picker.all[s.picker.visible[i]];
        match col {
            "icon" => Cell::el(
                row()
                    .w_full()
                    .center()
                    .child(widgets::process_avatar(&p.name, 22.0)),
            )
            .label(""),
            "name" => Cell::text(&p.name),
            "pid" => Cell::text(p.pid.to_string()).mono(),
            _ => match p.arch {
                Arch::X64 => Cell::text("64 bits").muted(),
                Arch::X86 => Cell::el(widgets::tag("32 bits", tt.copper, false)).label("32 bits"),
                Arch::Unknown => Cell::text("—").color(tt.faint),
            },
        }
    })
    .on_sort(|s: &mut App, _, _, _| s.picker.refilter())
    .on_open(|s: &mut App, id, _| {
        if let Ok(pid) = id.parse() {
            s.request_attach(pid);
        }
    })
    .zebra(true)
    .build(s, k)
    .grow(1.0)
    .min_h(0.0);
    col()
        .key("process-table-frame")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .radius(radius::CONTROL + 2.0)
        .fill(t.surface)
        .border(1.0, t.border)
        .clip_rounded(radius::CONTROL + 2.0)
        .child(table)
}
