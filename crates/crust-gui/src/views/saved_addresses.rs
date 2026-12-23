//! Panneau du bas « Adresses gardées » : toujours visible, quel que soit l'outil. Case « geler »
//! animée, description renommable (F2), valeur live modifiable par double-clic, enregistrement
//! et chargement JSON avec les dialogues de fichiers natifs.

use crate::app::App;
use crate::saved::{EditField, INTERVALS};
use crate::theme::{layout, motion, space, type_, Theme};
use crate::widgets::{self, icons, keycap, results_table};
use rune::{col, el, icon, row, text, Cursor, El, Key, KeyEvent, Phase, Tx};
use rune_kit::{
    Cell, ControlSize, IconButton, IconButtonVariant, Kit, Select, SelectOption, Table,
    TableColumn, TextInput,
};
use std::borrow::Cow;

pub fn panel(s: &App, t: &Theme, k: &Kit, layer: &mut Vec<El>) -> El {
    let grip = el()
        .key("bottom-grip")
        .w_full()
        .h(7.0)
        .absolute(0.0, -3.0)
        .cursor(Cursor::ResizeRow)
        .role("separator")
        .label("Redimensionner le panneau des adresses gardées")
        .on_drag(|s: &mut App, d: &mut rune::Drag, _tx: &mut Tx| {
            if d.phase == Phase::Down {
                d.data = s.bottom_h;
            }
            s.bottom_h = (d.data - d.dy).clamp(layout::BOTTOM_MIN, layout::BOTTOM_MAX);
        })
        .justify_center()
        .items_center()
        .child(el().w(36.0).h(3.0).radius(1.5).fill(t.border_strong));
    let sv = &s.saved;
    let n = sv.rows.len();
    let frozen = sv.frozen_count();
    let attached = s.target.is_some();

    let mut head = row()
        .key("saved-head")
        .w_full()
        .h(42.0)
        .px(space::XL)
        .gap(8.0)
        .items_center()
        .child(icon(&icons::PIN, 15.0).color(t.muted))
        .child(
            text("Adresses gardées")
                .font(type_::emphasis())
                .color(t.text),
        )
        .child(widgets::tag(n.to_string(), t.muted, true));
    if frozen > 0 {
        head = head.child(
            row()
                .key("saved-frozen-tag")
                .h(20.0)
                .px(8.0)
                .gap(5.0)
                .radius(6.0)
                .items_center()
                .fill(t.accent.alpha(0.13))
                .child(icon(&icons::SNOWFLAKE, 11.0).color(t.accent))
                .child(
                    text(if frozen == 1 {
                        "1 gelée".to_string()
                    } else {
                        format!("{frozen} gelées")
                    })
                    .font(type_::overline())
                    .color(t.accent),
                ),
        );
    }
    head = head.child(el().grow(1.0));
    if n > 0 {
        let hint = |keys: &[&str], what: &str| {
            let mut r = row().gap(3.0).items_center();
            for key in keys {
                r = r.child(keycap(t, key));
            }
            r.child(
                text(what.to_string())
                    .font(type_::caption())
                    .color(t.faint)
                    .pl(3.0),
            )
        };
        head = head
            .child(hint(&["Espace"], "geler"))
            .child(hint(&["F2"], "renommer"))
            .child(hint(&["Suppr"], "retirer"))
            .child(el().w(8.0));
    }
    let options: Vec<SelectOption> = INTERVALS
        .iter()
        .map(|ms| {
            let label = if *ms >= 1000 {
                format!("{} s", ms / 1000)
            } else {
                format!("{ms} ms")
            };
            SelectOption::new(ms.to_string(), label)
        })
        .collect();
    let interval = Select::options("freeze-interval", options)
        .label("Intervalle de gel")
        .current(Some(&sv.interval_ms.to_string()))
        .open(sv.interval_open)
        .appearance(rune_kit::SelectAppearance::Field)
        .control_size(ControlSize::Small)
        .width(96.0)
        .on_toggle(|s: &mut App| s.saved.interval_open = !s.saved.interval_open)
        .on_close(|s: &mut App| s.saved.interval_open = false)
        .on_choose(|s: &mut App, id: &str, _tx: &mut Tx| {
            s.saved.interval_open = false;
            if let Ok(ms) = id.parse() {
                s.set_freeze_interval(ms);
            }
        })
        .build(k, layer);
    let load = IconButton::new(&icons::OPEN)
        .variant(IconButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .label("Charger des adresses (JSON)")
        .help("Charger une liste d'adresses (JSON)")
        .disabled(!attached)
        .on_press(|s: &mut App, tx: &mut Tx| s.ask_load_table(tx))
        .build(k)
        .key("saved-load");
    let save = IconButton::new(&icons::SAVE)
        .variant(IconButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .label("Enregistrer les adresses (JSON)")
        .help("Enregistrer la liste (JSON, adresses en module+offset)")
        .disabled(n == 0)
        .on_press(|s: &mut App, tx: &mut Tx| s.ask_save_table(tx))
        .build(k)
        .key("saved-save");
    head = head
        .child(text("Gel toutes les").font(type_::caption()).color(t.muted))
        .child(interval)
        .child(el().w(4.0))
        .child(load)
        .child(save);

    let content = if n == 0 {
        empty(t)
    } else {
        // Les raccourcis du panneau passent avant la ligne qui a le focus (sinon Espace
        // « active » la ligne du tableau au lieu de geler).
        col()
            .key("saved-keys")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .on_key_preview(on_key)
            .child(table(s, t, k))
    };
    col()
        .key("bottom-panel")
        .w_full()
        .h(s.bottom_h)
        .fill(t.surface)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.border)
        .child(grip)
        .child(head)
        .child(el().w_full().h(1.0).fill(t.border))
        .child(content)
}

fn empty(t: &Theme) -> El {
    row()
        .key("saved-empty")
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .center()
        .gap(14.0)
        .child(
            row()
                .size(40.0, 40.0)
                .radius(12.0)
                .center()
                .border(1.0, t.border_strong)
                .child(icon(&icons::PIN, 18.0).color(t.faint)),
        )
        .child(
            col()
                .gap(2.0)
                .child(text("Aucune adresse gardée").font(type_::body_medium()).color(t.text))
                .child(
                    text("Double-cliquez un résultat du scanner pour le garder ici : vous pourrez le geler, le renommer (F2) et changer sa valeur.")
                        .font(type_::caption())
                        .color(t.muted)
                        .wrap()
                        .max_w(480.0),
                ),
        )
}

/// La case « geler » : un petit interrupteur dont le bouton glisse (ressort `motion`).
fn freeze_toggle(t: &Theme, id: u64, frozen: bool) -> El {
    row()
        .key(format!("freeze-{id}"))
        .role("checkbox")
        .label("Geler la valeur")
        .checked(frozen)
        .focusable(true)
        .w(40.0)
        .h(22.0)
        .radius(11.0)
        .fill(if frozen { t.accent } else { t.raised })
        .border(1.0, if frozen { t.accent } else { t.border_strong })
        .motion(motion::quick())
        .on_press(move |s: &mut App, tx: &mut Tx| {
            s.saved.focused = true;
            s.toggle_freeze(id, tx);
        })
        .child(
            row()
                .key(format!("freeze-knob-{id}"))
                .size(16.0, 16.0)
                .radius(8.0)
                .center()
                .fill(if frozen {
                    t.on_accent
                } else if t.dark {
                    t.muted
                } else {
                    t.border_strong
                })
                .absolute(if frozen { 20.0 } else { 2.0 }, 2.0)
                .motion(motion::panel())
                .child(icon(&icons::SNOWFLAKE, 10.0).color(if frozen {
                    t.accent
                } else {
                    t.surface
                })),
        )
}

fn edit_keys(s: &mut App, ev: &KeyEvent, _tx: &mut Tx) -> bool {
    if ev.key == Key::Escape {
        s.cancel_edit();
        return true;
    }
    false
}

fn editor(s: &App, k: &Kit, key: String, label: &str, mono: bool) -> Option<El> {
    let ed = s.saved.editing.as_ref()?;
    let style = if mono {
        type_::mono(13.0)
    } else {
        type_::body()
    };
    Some(
        TextInput::new(&ed.text)
            .label(label)
            .width(None)
            .text_style(style)
            .height(24.0)
            .on_edit(|s: &mut App| match s.saved.editing.as_mut() {
                Some(e) => &mut e.text,
                // Jamais atteint : le champ n'existe que pendant une modification.
                None => &mut s.saved.scratch,
            })
            .on_submit(|s: &mut App, tx: &mut Tx| s.commit_edit(tx))
            .on_key_preview(edit_keys)
            .build(k)
            .key(key)
            .w_full(),
    )
}

fn table(s: &App, t: &Theme, k: &Kit) -> El {
    let tt = *t;
    let kk = k.clone();
    Table::new(
        |s: &App| &s.saved.table,
        |s: &mut App| &mut s.saved.table,
        |s: &App| s.saved.rows.len(),
        |s: &App, i| Cow::Owned(s.saved.rows[i].id.to_string()),
    )
    .name("Adresses gardées")
    .style(t.table_style(k))
    .column(TableColumn::new("freeze", "Gel").width(64.0))
    .column(
        TableColumn::new("description", "Description")
            .flex(0.8)
            .min(160.0),
    )
    .column(TableColumn::new("address", "Adresse").flex(2.0).min(260.0))
    .column(TableColumn::new("type", "Type").width(80.0))
    .column(TableColumn::new("value", "Valeur").flex(1.0).min(170.0))
    .cell(move |s: &App, i, col| {
        let r = &s.saved.rows[i];
        let id = r.id;
        let editing = s
            .saved
            .editing
            .as_ref()
            .filter(|e| e.id == id)
            .map(|e| e.field);
        match col {
            "freeze" => Cell::el(freeze_toggle(&tt, id, r.entry.frozen)).label(if r.entry.frozen {
                "gelée"
            } else {
                "non gelée"
            }),
            "description" => match editing {
                Some(EditField::Description) => Cell::el(
                    editor(s, &kk, format!("edit-desc-{id}"), "Description", false)
                        .unwrap_or_else(el),
                ),
                _ => Cell::el(
                    text(r.entry.description.clone())
                        .key(format!("desc-{id}"))
                        .font(type_::body())
                        .color(tt.text)
                        .truncate()
                        .grow(1.0)
                        .min_w(0.0)
                        .on_double_press(move |s: &mut App| {
                            s.begin_edit(id, EditField::Description)
                        }),
                )
                .label(r.entry.description.clone()),
            },
            "address" => match &r.entry.pointer {
                Some(p) => Cell::el(pointer_address(&tt, id, &p.path.short(), &r.resolved))
                    .label(p.path.to_string()),
                None => Cell::el(results_table::address_el(
                    &tt,
                    r.entry.address,
                    &s.modules.all,
                ))
                .label(format!("{:#x}", r.entry.address)),
            },
            "type" => Cell::text(r.entry.ty.name()).mono().muted(),
            _ => match editing {
                Some(EditField::Value) => Cell::el(
                    editor(s, &kk, format!("edit-value-{id}"), "Nouvelle valeur", true)
                        .unwrap_or_else(el),
                ),
                _ => {
                    let color = if r.entry.frozen { tt.accent } else { tt.text };
                    let mut cell = row()
                        .key(format!("saved-value-{id}"))
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(6.0)
                        .items_center()
                        .on_double_press(move |s: &mut App| s.begin_edit(id, EditField::Value));
                    if r.entry.frozen {
                        cell = cell.child(icon(&icons::SNOWFLAKE, 12.0).color(tt.accent));
                    }
                    cell = cell.child(results_table::live_cell(
                        &tt,
                        format!("saved-live-{id}"),
                        &r.value,
                        &r.flash,
                        color,
                    ));
                    Cell::el(cell).label(r.value.get().to_string())
                }
            },
        }
    })
    .on_open(|s: &mut App, id, _tx: &mut Tx| {
        if let Ok(id) = id.parse() {
            s.begin_edit(id, EditField::Value);
        }
    })
    .on_select(|s: &mut App, _id, _tx: &mut Tx| s.saved.focused = true)
    .zebra(true)
    .build(s, k)
    .grow(1.0)
    .min_h(0.0)
}

/// Adresse d'un pointeur : icône, chemin (`test-target.exe+0x1A2B → 10 → 8`) et adresse
/// résolue en direct.
fn pointer_address(t: &Theme, id: u64, path: &str, resolved: &rune::LiveText) -> El {
    row()
        .key(format!("saved-ptr-{id}"))
        .grow(1.0)
        .min_w(0.0)
        .gap(6.0)
        .items_center()
        .help(format!("Pointeur : {path}"))
        .child(icon(&crate::views::pointers::POINTER_ICON, 12.0).color(t.accent))
        .child(
            text(path.to_string())
                .font(type_::mono(12.5))
                .color(t.address)
                .truncate()
                .min_w(0.0)
                .shrink(),
        )
        .child(
            text("")
                .key(format!("saved-ptr-addr-{id}"))
                .w(104.0)
                .h(16.0)
                .font(type_::mono(11.0))
                .color(t.faint)
                .truncate()
                .live_text(resolved),
        )
}

/// Raccourcis du panneau (Espace, Suppr, F2) quand il a la main. Renvoie `true` si consommée.
pub fn on_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !s.saved.focused || s.saved.editing.is_some() {
        return false;
    }
    let Some(id) = s.saved.selected() else {
        return false;
    };
    match &ev.key {
        Key::Text(t) if t == " " => {
            s.toggle_freeze(id, tx);
            true
        }
        Key::Delete => {
            s.remove_saved(id);
            true
        }
        Key::Function(2) => {
            s.begin_edit(id, EditField::Description);
            true
        }
        _ => false,
    }
}
