//! Vue « Pointeurs » : recherche de chaînes (formulaire, progression, tableau virtualisé,
//! filtrage après redémarrage) et éditeur visuel de chaîne (chaque niveau avec son adresse
//! intermédiaire et la valeur lue en direct).

use crate::app::{thousands, App};
use crate::pointers::{FilterMode, PtrRunning, PtrTab, DEPTHS, MAX_LEVELS, POOL};
use crate::theme::{radius, space, type_, Theme};
use crate::views::Screen;
use crate::widgets::{self, icons, keycap, results_table};
use crust_core::pointer::{Base, PointerPath};
use crust_core::value::ValueType;
use rune::{col, el, icon, row, text, El, Icon, Spring, Transition, Tx};
use rune_kit::{
    glyphs, Button, ButtonVariant, Cell, Checkbox, ControlSize, IconButton, IconButtonVariant, Kit,
    SegmentedControl, Select, SelectOption, Table, TableColumn, TextInput,
};
use std::borrow::Cow;

/// Icône de l'outil : trois maillons reliés par des flèches (une chaîne de pointeurs).
pub static POINTER_ICON: Icon = Icon {
    name: "crust-pointers",
    view: 16.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><rect x="1.5" y="2" width="4.5" height="4.5" rx="1.2"/><path d="M6 4.25h2.6a1.4 1.4 0 0 1 1.4 1.4V8"/><path d="M8.6 6.8 10 8.3l1.4-1.5"/><rect x="7.75" y="9.5" width="4.5" height="4.5" rx="2.25"/></g><circle cx="3.75" cy="4.25" r=".9" fill="currentColor"/><circle cx="14.2" cy="11.75" r="1.2" fill="currentColor"/>"#,
};

fn field(t: &Theme, label: &str, child: El) -> El {
    col()
        .gap(6.0)
        .child(text(label.to_string()).font(type_::label()).color(t.text))
        .child(child)
}

fn type_select(s: &App, k: &Kit, layer: &mut Vec<El>, key: &str) -> El {
    let options: Vec<SelectOption> = ValueType::ALL
        .iter()
        .map(|t| {
            SelectOption::new(t.name(), t.name()).detail(crate::views::memory_rw::type_detail(*t))
        })
        .collect();
    Select::options(key, options)
        .label("Type de la valeur")
        .current(Some(s.pointers.ty.name()))
        .open(s.pointers.ty_open)
        .appearance(rune_kit::SelectAppearance::Field)
        .control_size(ControlSize::Small)
        .width(88.0)
        .on_toggle(|s: &mut App| s.pointers.ty_open = !s.pointers.ty_open)
        .on_close(|s: &mut App| s.pointers.ty_open = false)
        .on_choose(|s: &mut App, id: &str, _tx: &mut Tx| {
            s.pointers.ty_open = false;
            if let Ok(ty) = ValueType::parse(id) {
                s.set_pointer_type(ty);
            }
        })
        .build(k, layer)
}

pub fn screen(s: &App, t: &Theme, k: &Kit, layer: &mut Vec<El>) -> Screen {
    let p = &s.pointers;
    let subtitle = match (&p.running, p.tab) {
        (Some(r), _) if r.cancelling => "Annulation…".to_string(),
        (Some(r), _) if r.filter => format!("Filtrage des chaînes : {}", r.label),
        (Some(r), _) => format!("Recherche de chaînes de pointeurs {}", r.label),
        (None, PtrTab::Editor) => match &p.editor.path {
            Some(path) => format!("Chaîne : {}", path.short()),
            None => "Composez une chaîne : base + décalages".into(),
        },
        (None, PtrTab::Search) => match &p.last {
            Some(l) => l.clone(),
            None => "Retrouvez une valeur après le redémarrage du programme".into(),
        },
    };
    let tabs = SegmentedControl::new(
        &["Recherche", "Éditeur"],
        Some(if p.tab == PtrTab::Search { 0 } else { 1 }),
    )
    .key("ptr-tabs")
    .label("Mode de l'outil Pointeurs")
    .icons(&[Some(&glyphs::SEARCH), Some(&POINTER_ICON)])
    .width(Some(260.0))
    .on_pick(|s: &mut App, i, _| {
        s.pointers.tab = if i == 0 {
            PtrTab::Search
        } else {
            PtrTab::Editor
        };
    })
    .build(k);
    let body = match p.tab {
        PtrTab::Search => col()
            .key("ptr-search")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .gap(12.0)
            .child(form(s, t, k, layer))
            .child(results_card(s, t, k, layer)),
        PtrTab::Editor => editor(s, t, k, layer),
    };
    Screen {
        subtitle,
        actions: vec![row().w(260.0).child(tabs)],
        body,
    }
}

// ---- formulaire de recherche --------------------------------------------------------------

fn form(s: &App, t: &Theme, k: &Kit, layer: &mut Vec<El>) -> El {
    let p = &s.pointers;
    let running = p.is_running();
    let target = TextInput::new(&p.target)
        .label("Adresse cible")
        .placeholder("0x1F4A3C02A40 ou test-target.exe+0x2A40")
        .leading_icon(&glyphs::SEARCH)
        .width(None)
        .text_style(type_::mono(13.5))
        .invalid(p.error.is_some())
        .disabled(running)
        .on_edit(|s: &mut App| &mut s.pointers.target)
        .on_submit(|s: &mut App, tx: &mut Tx| s.start_pointer_scan(tx))
        .build(k)
        .key("ptr-target")
        .w_full();
    let depth_options: Vec<SelectOption> = DEPTHS
        .iter()
        .map(|d| {
            SelectOption::new(d.to_string(), d.to_string()).detail(if *d == 1 {
                "1 pointeur".to_string()
            } else {
                format!("{d} pointeurs au plus")
            })
        })
        .collect();
    let depth = Select::options("ptr-depth", depth_options)
        .label("Profondeur maximale")
        .current(Some(&p.depth.to_string()))
        .open(p.depth_open)
        .disabled(running)
        .appearance(rune_kit::SelectAppearance::Field)
        .width(96.0)
        .on_toggle(|s: &mut App| s.pointers.depth_open = !s.pointers.depth_open)
        .on_close(|s: &mut App| s.pointers.depth_open = false)
        .on_choose(|s: &mut App, id: &str, _tx: &mut Tx| {
            s.pointers.depth_open = false;
            if let Ok(d) = id.parse() {
                s.pointers.depth = d;
            }
        })
        .build(k, layer);
    let max_offset = TextInput::new(&p.max_offset)
        .label("Décalage maximal")
        .width(Some(120.0))
        .text_style(type_::mono(13.5))
        .disabled(running)
        .on_edit(|s: &mut App| &mut s.pointers.max_offset)
        .on_submit(|s: &mut App, tx: &mut Tx| s.start_pointer_scan(tx))
        .build(k)
        .key("ptr-max-offset");
    let top = row()
        .w_full()
        .gap(10.0)
        .items_end()
        .child(field(t, "Adresse cible", target).grow(1.0))
        .child(field(t, "Profondeur", depth))
        .child(field(t, "Décalage max", max_offset));
    let actions = match &p.running {
        Some(r) => progress(t, k, r),
        None => buttons(s, t, k),
    };
    let mut card = col()
        .key("ptr-form")
        .w_full()
        .padding(16.0)
        .gap(12.0)
        .radius(radius::CARD)
        .fill(t.surface)
        .border(1.0, t.border)
        .child(top)
        .child(actions);
    if let Some(e) = &p.error {
        card = card.child(error_line(t, "ptr-error", e));
    }
    card
}

fn error_line(t: &Theme, key: &str, e: &str) -> El {
    row()
        .key(key.to_string())
        .gap(6.0)
        .items_center()
        .child(icon(&glyphs::WARNING, 14.0).color(t.error))
        .child(
            text(e.to_string())
                .font(type_::caption())
                .color(t.error)
                .wrap(),
        )
}

fn buttons(s: &App, t: &Theme, k: &Kit) -> El {
    let p = &s.pointers;
    let start = Button::new("Rechercher")
        .variant(ButtonVariant::Submit)
        .leading(icon(&icons::PLAY, 12.0))
        .on_press(|s: &mut App, tx: &mut Tx| s.start_pointer_scan(tx))
        .build(k)
        .key("ptr-start");
    let negative = Checkbox::new(p.negative)
        .label("Décalages négatifs")
        .on_toggle(|s: &mut App| s.pointers.negative = !s.pointers.negative)
        .build(k)
        .key("ptr-negative");
    let bits = s
        .target
        .as_ref()
        .map_or(8, |t| crust_core::pointer::pointer_size(t.arch()))
        * 8;
    row()
        .key("ptr-actions")
        .w_full()
        .gap(8.0)
        .items_center()
        .child(start)
        .child(
            row()
                .gap(4.0)
                .pl(6.0)
                .items_center()
                .child(keycap(t, "Entrée"))
                .child(text("lance").font(type_::caption()).color(t.faint))
                .child(el().w(6.0))
                .child(keycap(t, "Échap"))
                .child(text("annule").font(type_::caption()).color(t.faint)),
        )
        .child(el().grow(1.0))
        .child(
            text(format!(
                "pointeurs {bits} bits · chaînes partant d'un module · 10 000 au plus"
            ))
            .font(type_::caption())
            .color(t.faint)
            .truncate(),
        )
        .child(negative)
}

fn progress_bar(t: &Theme, progress: &rune::Live<f32>) -> El {
    row()
        .key("ptr-progress-track")
        .w_full()
        .h(6.0)
        .radius(3.0)
        .fill(t.raised)
        .border(1.0, t.border)
        .clip_rounded(3.0)
        .child(
            el().key("ptr-progress-fill")
                .w_full()
                .h_full()
                .radius(3.0)
                .fill(t.accent)
                .origin(0.0, 0.5)
                .live_w_frac(progress.smooth(Spring::new(0.25, 0.0))),
        )
}

fn progress(t: &Theme, k: &Kit, r: &PtrRunning) -> El {
    let what = if r.filter { "Filtrage" } else { "Recherche" };
    let cancel = Button::new(if r.cancelling {
        "Annulation…"
    } else {
        "Annuler"
    })
    .variant(ButtonVariant::Outline)
    .disabled(r.cancelling)
    .leading(icon(&glyphs::CLOSE, 12.0).color(t.text))
    .on_press(|s: &mut App| s.cancel_pointer_task())
    .build(k)
    .key("ptr-cancel");
    let info = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(7.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(rune_kit::Spinner::new().size(13.0).color(t.accent).build(k))
                .child(
                    text(format!("{what} {}", r.label))
                        .font(type_::body_medium())
                        .color(t.text),
                )
                .child(el().grow(1.0))
                .child(
                    text("")
                        .key("ptr-progress-detail")
                        .w(260.0)
                        .h(16.0)
                        .align(rune::Align::End)
                        .font(type_::mono(12.0))
                        .color(t.muted)
                        .live_text(&r.detail),
                ),
        )
        .child(progress_bar(t, &r.progress));
    row()
        .key("ptr-running")
        .w_full()
        .gap(14.0)
        .items_center()
        .transition(Transition::opacity())
        .child(info)
        .child(cancel)
}

// ---- résultats ----------------------------------------------------------------------------

/// Base en deux tons : `module` discret, `+0x22A40` en couleur d'adresse.
fn base_el(t: &Theme, base: &Base) -> El {
    let font = type_::mono(13.0);
    match base {
        Base::Module { name, offset } => row()
            .min_w(0.0)
            .child(text(name.clone()).font(font).color(t.muted).truncate())
            .child(text(format!("+0x{offset:X}")).font(font).color(t.address)),
        Base::Absolute(a) => row()
            .min_w(0.0)
            .child(text(format!("0x{a:X}")).font(font).color(t.address)),
    }
}

/// Un décalage en pastille.
fn chip(t: &Theme, o: i64) -> El {
    let label = if o < 0 {
        format!("-{:X}", o.unsigned_abs())
    } else {
        format!("+{o:X}")
    };
    row()
        .h(20.0)
        .px(7.0)
        .radius(6.0)
        .items_center()
        .fill(t.accent.alpha(if t.dark { 0.09 } else { 0.08 }))
        .border(1.0, t.accent.alpha(0.22))
        .child(text(label).font(type_::mono_medium(11.5)).color(t.text))
}

fn chips(t: &Theme, path: &PointerPath) -> El {
    let mut r = row().gap(4.0).items_center().min_w(0.0);
    if path.offsets.is_empty() {
        return r.child(
            text("adresse statique")
                .font(type_::caption())
                .color(t.faint),
        );
    }
    for (i, o) in path.offsets.iter().enumerate() {
        if i > 0 {
            r = r.child(icon(&glyphs::CHEVRON_RIGHT, 10.0).color(t.faint));
        }
        r = r.child(chip(t, *o));
    }
    r
}

fn filter_bar(s: &App, t: &Theme, k: &Kit, layer: &mut Vec<El>) -> El {
    let p = &s.pointers;
    let running = p.is_running();
    let mode = SegmentedControl::new(
        &["Adresse", "Valeur"],
        Some(if p.filter_mode == FilterMode::Address {
            0
        } else {
            1
        }),
    )
    .key("ptr-filter-mode")
    .label("Filtrer par")
    .width(Some(170.0))
    .on_pick(|s: &mut App, i, _| {
        s.pointers.filter_mode = if i == 0 {
            FilterMode::Address
        } else {
            FilterMode::Value
        };
        s.pointers.filter_error = None;
    })
    .build(k);
    let input = TextInput::new(&p.filter_input)
        .label("Adresse ou valeur attendue")
        .placeholder(match p.filter_mode {
            FilterMode::Address => "Nouvelle adresse de la valeur, ex. 0x21740224B70",
            FilterMode::Value => "Valeur attendue, ex. 100",
        })
        .width(None)
        .height(28.0)
        .text_style(type_::mono(13.0))
        .invalid(p.filter_error.is_some())
        .disabled(running)
        .on_edit(|s: &mut App| &mut s.pointers.filter_input)
        .on_submit(|s: &mut App, tx: &mut Tx| s.start_pointer_filter(tx))
        .build(k)
        .key("ptr-filter-input")
        .grow(1.0)
        .min_w(0.0);
    let go = Button::new("Filtrer")
        .variant(ButtonVariant::Submit)
        .control_size(ControlSize::Small)
        .leading(icon(&icons::FILTER, 12.0))
        .disabled(running || p.count() == 0)
        .on_press(|s: &mut App, tx: &mut Tx| s.start_pointer_filter(tx))
        .build(k)
        .key("ptr-filter-go");
    let mut line = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(
            text("APRÈS REDÉMARRAGE")
                .font(type_::overline())
                .color(t.faint),
        )
        .child(mode)
        .child(input);
    if p.filter_mode == FilterMode::Value {
        line = line.child(type_select(s, k, layer, "ptr-filter-type"));
    }
    line = line.child(go);
    let mut c = col()
        .key("ptr-filter-bar")
        .w_full()
        .px(space::LG)
        .py(10.0)
        .gap(6.0)
        .fill(t.raised.alpha(if t.dark { 0.55 } else { 0.6 }))
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .transition(Transition::opacity().combined(Transition::offset(0.0, -4.0)))
        .child(line);
    match &p.filter_error {
        Some(e) => c = c.child(error_line(t, "ptr-filter-error", e)),
        None => {
            c = c.child(
                text("Relancez le programme, réattachez-le (Ctrl+O), puis gardez les chaînes qui mènent encore à la valeur.")
                    .font(type_::caption())
                    .color(t.faint),
            )
        }
    }
    c
}

fn results_card(s: &App, t: &Theme, k: &Kit, layer: &mut Vec<El>) -> El {
    let p = &s.pointers;
    let count = p.count();
    let selected = p.selected();
    let keep = Button::new("Garder")
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .leading(icon(&icons::PIN, 13.0).color(t.text))
        .disabled(selected.is_none())
        .on_press(|s: &mut App, tx: &mut Tx| s.keep_selected_pointer(tx))
        .build(k)
        .key("ptr-keep");
    let edit = Button::new("Éditer")
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .leading(icon(&icons::PEN, 13.0).color(t.text))
        .disabled(selected.is_none())
        .on_press(|s: &mut App| {
            if let Some(path) = s
                .pointers
                .selected()
                .and_then(|i| s.pointers.chain(i))
                .cloned()
            {
                s.editor_load(&path);
            }
        })
        .build(k)
        .key("ptr-edit");
    let filter = Button::new("Filtrer")
        .variant(if p.filter_open {
            ButtonVariant::Ghost
        } else {
            ButtonVariant::GhostMuted
        })
        .control_size(ControlSize::Small)
        .leading(icon(&icons::FILTER, 13.0).color(if p.filter_open { t.accent } else { t.muted }))
        .disabled(p.results.is_none())
        .on_press(|s: &mut App| s.pointers.filter_open = !s.pointers.filter_open)
        .build(k)
        .key("ptr-filter-toggle");
    let load = IconButton::new(&icons::OPEN)
        .variant(IconButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .label("Charger des chaînes (JSON)")
        .help("Charger des chaînes enregistrées (JSON)")
        .disabled(p.is_running())
        .on_press(|s: &mut App, tx: &mut Tx| s.ask_load_pointers(tx))
        .build(k)
        .key("ptr-load");
    let save = IconButton::new(&icons::SAVE)
        .variant(IconButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .label("Enregistrer les chaînes (JSON)")
        .help("Enregistrer les chaînes (JSON) pour les filtrer après un redémarrage")
        .disabled(count == 0)
        .on_press(|s: &mut App, tx: &mut Tx| s.ask_save_pointers(tx))
        .build(k)
        .key("ptr-save");
    let mut head = row()
        .key("ptr-results-head")
        .w_full()
        .h(44.0)
        .px(space::LG)
        .gap(8.0)
        .items_center()
        .child(text("Chaînes").font(type_::emphasis()).color(t.text));
    if let Some(r) = &p.results {
        head = head.child(widgets::tag(thousands(r.chains.len()), t.accent, true));
        if let Some(b) = p.before_filter {
            head = head.child(widgets::tag(format!("sur {}", thousands(b)), t.muted, true));
        }
        if r.truncated {
            head = head.child(widgets::tag("LIMITE", t.copper, false));
        }
    }
    head = head.child(el().grow(1.0));
    if count > 0 {
        head = head
            .child(text("Valeur en").font(type_::caption()).color(t.faint))
            .child(type_select(s, k, layer, "ptr-type"))
            .child(el().w(4.0))
            .child(edit)
            .child(keep);
    }
    head = head.child(filter).child(load).child(save);

    let content = match &p.results {
        _ if p.is_running() && count == 0 => running_state(t, k),
        None => widgets::empty_state(
            t,
            "ptr-empty",
            &POINTER_ICON,
            "Cherchez les chaînes vers une valeur",
            "Trouvez d'abord la valeur avec le Scanner (par exemple la vie), puis clic droit sur son adresse → « Rechercher les pointeurs ». Les chaînes qui partent d'un module la retrouvent après un redémarrage.",
            None,
        ),
        Some(_) if count == 0 => widgets::empty_state(
            t,
            "ptr-none",
            &glyphs::SEARCH,
            "Aucune chaîne",
            "Aucune chaîne ne correspond. Augmentez la profondeur ou le décalage maximal, ou rechargez les chaînes enregistrées.",
            None,
        ),
        Some(_) => table(s, t, k),
    };
    let mut card = col()
        .key("ptr-results-card")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .radius(radius::CARD)
        .fill(t.surface)
        .border(1.0, t.border)
        .clip_rounded(radius::CARD)
        .child(head)
        .child(el().w_full().h(1.0).fill(t.border));
    if p.filter_open && p.results.is_some() {
        card = card.child(filter_bar(s, t, k, layer));
    }
    card.child(content)
}

fn running_state(t: &Theme, k: &Kit) -> El {
    col()
        .key("ptr-results-running")
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .center()
        .gap(8.0)
        .child(rune_kit::Spinner::new().size(26.0).color(t.accent).build(k))
        .child(el().h(6.0))
        .child(
            text("Construction de la carte des pointeurs…")
                .font(type_::subtitle())
                .color(t.text),
        )
        .child(
            text("Chaque pointeur de la mémoire est indexé une fois, puis on remonte depuis la cible.")
                .font(type_::body())
                .color(t.muted),
        )
}

fn table(s: &App, t: &Theme, k: &Kit) -> El {
    let tt = *t;
    Table::new(
        |s: &App| &s.pointers.table,
        |s: &mut App| &mut s.pointers.table,
        |s: &App| s.pointers.count(),
        |_s: &App, i| Cow::Owned(i.to_string()),
    )
    .name("Chaînes de pointeurs")
    .style(t.table_style(k))
    .column(TableColumn::new("depth", "Niv.").width(64.0).sortable())
    .column(TableColumn::new("base", "Base").flex(1.1).min(200.0))
    .column(
        TableColumn::new("offsets", "Décalages")
            .flex(1.3)
            .min(200.0),
    )
    .column(TableColumn::new("address", "Adresse finale").width(160.0))
    .column(TableColumn::new("value", "Valeur").flex(0.6).min(100.0))
    .cell(move |s: &App, i, col| {
        let Some(c) = s.pointers.chain(i) else {
            return Cell::text("…").muted();
        };
        match col {
            "depth" => Cell::el(widgets::tag(c.depth().to_string(), tt.muted, true))
                .label(c.depth().to_string()),
            "base" => Cell::el(base_el(&tt, &c.base).key(format!("ptr-base-{i}"))).label(c.short()),
            "offsets" => Cell::el(chips(&tt, c)).label(c.to_string()),
            "address" => {
                let slot = s.pointers.bind(i, c);
                Cell::el(
                    text("")
                        .key(format!("ptr-addr-{}", i % POOL))
                        .w_full()
                        .h(18.0)
                        .font(type_::mono(12.5))
                        .color(tt.address)
                        .truncate()
                        .live_text(&slot.address),
                )
                .label(slot.address.get().to_string())
            }
            _ => {
                let slot = s.pointers.bind(i, c);
                Cell::el(results_table::live_cell(
                    &tt,
                    format!("ptr-value-{i}"),
                    &slot.value,
                    &slot.flash,
                    tt.text,
                ))
                .label(slot.value.get().to_string())
            }
        }
    })
    .on_sort(|s: &mut App, _, _, _| s.sort_pointer_results())
    .on_open(|s: &mut App, id, tx: &mut Tx| {
        if let Some(path) = id
            .parse()
            .ok()
            .and_then(|i: usize| s.pointers.chain(i))
            .cloned()
        {
            s.keep_pointer(&path, tx);
        }
    })
    .on_select(|s: &mut App, _id, _tx: &mut Tx| s.saved.focused = false)
    .zebra(true)
    .build(s, k)
    .grow(1.0)
    .min_h(0.0)
}

// ---- éditeur de chaîne --------------------------------------------------------------------

fn level_badge(t: &Theme, label: &str, accent: bool) -> El {
    row()
        .size(26.0, 26.0)
        .radius(8.0)
        .center()
        .fill(if accent {
            t.accent.alpha(if t.dark { 0.14 } else { 0.12 })
        } else {
            t.raised
        })
        .border(
            1.0,
            if accent {
                t.accent.alpha(0.45)
            } else {
                t.border_strong
            },
        )
        .child(
            text(label.to_string())
                .font(type_::mono_medium(11.5))
                .color(if accent { t.accent } else { t.muted }),
        )
}

fn live_mono(_t: &Theme, key: String, slot: &rune::LiveText, color: rune::Color, w: f32) -> El {
    text("")
        .key(key)
        .w(w)
        .h(18.0)
        .font(type_::mono(12.5))
        .color(color)
        .truncate()
        .live_text(slot)
}

fn caption(t: &Theme, s: &str) -> El {
    text(s.to_string()).font(type_::caption()).color(t.faint)
}

/// Le fil vertical qui relie les niveaux.
fn rail(t: &Theme) -> El {
    row()
        .w(26.0)
        .h(10.0)
        .justify_center()
        .child(el().w(1.0).h_full().fill(t.border_strong))
}

fn editor(s: &App, t: &Theme, k: &Kit, layer: &mut Vec<El>) -> El {
    let ed = &s.pointers.editor;
    let live = &ed.live;
    let base_input = TextInput::new(&ed.base)
        .label("Base de la chaîne")
        .placeholder("test-target.exe+0x22A40, 0x7FF6… ou un chemin complet")
        .width(None)
        .text_style(type_::mono(13.5))
        .invalid(ed.base_error.is_some() && !ed.base.text.trim().is_empty())
        .on_edit(|s: &mut App| &mut s.pointers.editor.base)
        .on_change(|s: &mut App, _| s.editor_sync())
        .build(k)
        .key("ptr-editor-base")
        .grow(1.0);
    let base_row = row()
        .key("ptr-level-base")
        .w_full()
        .h(40.0)
        .gap(12.0)
        .items_center()
        .child(level_badge(t, "B", true))
        .child(base_input)
        .child(icon(&glyphs::CHEVRON_RIGHT, 12.0).color(t.faint))
        .child(live_mono(
            t,
            "ptr-editor-base-addr".into(),
            &live.base,
            t.address,
            150.0,
        ))
        .child(
            text("")
                .key("ptr-editor-base-err")
                .w(200.0)
                .h(18.0)
                .font(type_::caption())
                .color(t.error.alpha(0.85))
                .truncate()
                .live_text(&live.base_error),
        );
    let mut levels = col().key("ptr-levels").w_full().gap(0.0).child(base_row);
    if let Some(e) = ed
        .base_error
        .as_ref()
        .filter(|_| !ed.base.text.trim().is_empty())
    {
        levels = levels.child(row().pl(38.0).child(error_line(t, "ptr-base-error", e)));
    }
    for (i, off) in ed.offsets.iter().enumerate() {
        let slot = &live.levels[i];
        let bad = ed.offset_errors.get(i).copied().unwrap_or(false);
        let input = TextInput::new(off)
            .label(format!("Décalage du niveau {}", i + 1))
            .width(Some(96.0))
            .height(28.0)
            .text_style(type_::mono(13.0))
            .leading(text("+").font(type_::mono(13.0)).color(t.faint))
            .invalid(bad)
            .on_edit(
                move |s: &mut App| match s.pointers.editor.offsets.get_mut(i) {
                    Some(e) => e,
                    // Jamais atteint : le champ n'existe que si le niveau existe.
                    None => &mut s.pointers.editor.base,
                },
            )
            .on_change(|s: &mut App, _| s.editor_sync())
            .build(k)
            .key(format!("ptr-offset-{i}"));
        let remove = IconButton::new(&glyphs::CLOSE)
            .variant(IconButtonVariant::Neutral)
            .control_size(ControlSize::Small)
            .label(format!("Retirer le niveau {}", i + 1))
            .help("Retirer ce niveau")
            .on_press(move |s: &mut App| s.editor_remove_level(i))
            .build(k)
            .key(format!("ptr-remove-{i}"));
        let read = row()
            .gap(6.0)
            .items_center()
            .child(caption(t, "["))
            .child(live_mono(
                t,
                format!("ptr-at-{i}"),
                &slot.at,
                t.muted,
                128.0,
            ))
            .child(caption(t, "] ="))
            .child(live_mono(
                t,
                format!("ptr-read-{i}"),
                &slot.read,
                t.text,
                128.0,
            ));
        let line = row()
            .key(format!("ptr-level-{i}"))
            .w_full()
            .h(40.0)
            .gap(12.0)
            .items_center()
            .child(level_badge(t, &(i + 1).to_string(), false))
            .child(read)
            .child(input)
            .child(icon(&glyphs::CHEVRON_RIGHT, 12.0).color(t.faint))
            .child(live_mono(
                t,
                format!("ptr-next-{i}"),
                &slot.next,
                t.address,
                128.0,
            ))
            .child(
                text("")
                    .key(format!("ptr-err-{i}"))
                    .grow(1.0)
                    .min_w(0.0)
                    .h(18.0)
                    .font(type_::caption())
                    .color(t.error.alpha(0.85))
                    .truncate()
                    .live_text(&slot.error),
            )
            .child(remove);
        levels = levels.child(rail(t)).child(line);
        if bad {
            levels = levels.child(row().pl(38.0).child(error_line(
                t,
                &format!("ptr-offset-error-{i}"),
                "Décalage invalide : hexadécimal, par ex. 18 ou -8",
            )));
        }
    }
    let add = Button::new("Ajouter un niveau")
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .leading(icon(&glyphs::PLUS, 12.0).color(t.muted))
        .disabled(ed.offsets.len() >= MAX_LEVELS)
        .on_press(|s: &mut App| s.editor_add_level())
        .build(k)
        .key("ptr-add-level");
    levels = levels.child(rail(t)).child(
        row()
            .w_full()
            .h(36.0)
            .gap(12.0)
            .items_center()
            .child(
                row()
                    .size(26.0, 26.0)
                    .radius(8.0)
                    .center()
                    .border(1.0, t.border)
                    .child(icon(&glyphs::PLUS, 11.0).color(t.faint)),
            )
            .child(add)
            .child(caption(
                t,
                "Chaque niveau lit le pointeur à l'adresse courante puis ajoute son décalage.",
            )),
    );

    let chain_card = col()
        .key("ptr-editor-card")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(16.0)
        .gap(12.0)
        .radius(radius::CARD)
        .fill(t.surface)
        .border(1.0, t.border)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(text("Chaîne").font(type_::emphasis()).color(t.text))
                .child(widgets::tag(
                    format!("{} niveau(x)", ed.offsets.len()),
                    t.muted,
                    true,
                ))
                .child(el().grow(1.0))
                .child(caption(
                    t,
                    "Collez un chemin complet dans la base pour le découper",
                )),
        )
        .child(
            levels
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec::default()),
        );

    let path_text = ed.path.as_ref().map_or("—".to_string(), |p| p.short());
    let keep = Button::new("Ajouter aux adresses gardées")
        .variant(ButtonVariant::Submit)
        .leading(icon(&icons::PIN, 13.0))
        .disabled(ed.path.is_none() || s.target.is_none())
        .on_press(|s: &mut App, tx: &mut Tx| s.editor_keep(tx))
        .build(k)
        .key("ptr-editor-keep");
    let copy = Button::new("Copier le chemin")
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Small)
        .disabled(ed.path.is_none())
        .on_press(|s: &mut App, tx: &mut Tx| {
            if let Some(p) = &s.pointers.editor.path {
                tx.copy(p.to_string());
                s.status = format!("Chemin copié : {p}");
            }
        })
        .build(k)
        .key("ptr-editor-copy");
    let glow = el()
        .pin(Some(-8.0), Some(-4.0), Some(-8.0), Some(-4.0))
        .radius(8.0)
        .fill(t.accent.alpha(if t.dark { 0.20 } else { 0.16 }))
        .live_opacity(
            live.flash
                .smooth(crate::theme::motion::flash_in())
                .rest(crate::theme::motion::flash_out()),
        );
    let result = row()
        .key("ptr-editor-result")
        .w_full()
        .padding(16.0)
        .gap(18.0)
        .items_center()
        .radius(radius::CARD)
        .fill(t.surface)
        .border(1.0, t.accent.alpha(0.35))
        .child(
            col()
                .gap(4.0)
                .min_w(0.0)
                .grow(1.0)
                .child(
                    text("ADRESSE FINALE")
                        .font(type_::overline())
                        .color(t.faint),
                )
                .child(
                    text("")
                        .key("ptr-editor-final")
                        .w(220.0)
                        .h(22.0)
                        .font(type_::mono_medium(16.0))
                        .color(t.address)
                        .live_text(&live.final_addr),
                )
                .child(
                    text(path_text)
                        .font(type_::mono(11.5))
                        .color(t.muted)
                        .truncate(),
                ),
        )
        .child(
            col()
                .gap(4.0)
                .child(
                    row()
                        .gap(8.0)
                        .items_center()
                        .child(text("VALEUR").font(type_::overline()).color(t.faint))
                        .child(type_select(s, k, layer, "ptr-editor-type")),
                )
                .child(
                    row().w(170.0).h(26.0).items_center().child(glow).child(
                        text("")
                            .key("ptr-editor-value")
                            .w_full()
                            .h(24.0)
                            .font(type_::value_display())
                            .color(t.text)
                            .truncate()
                            .live_text(&live.value),
                    ),
                ),
        )
        .child(col().gap(8.0).items_end().child(keep).child(copy));
    col()
        .key("ptr-editor")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(12.0)
        .child(chain_card)
        .child(result)
}
