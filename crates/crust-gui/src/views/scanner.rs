//! Vue Scanner : formulaire (valeur, type, comparaison, options), progression, historique et
//! tableau des résultats. Le travail est fait par `crust-core` dans un thread de fond.

use crate::app::{human_size, App};
use crate::scanner::{results_label, scan_type_detail, scan_types, ModeKind, Running};
use crate::theme::{motion, radius, space, type_, Theme};
use crate::views::Screen;
use crate::widgets::{self, icons, keycap, results_table};
use crust_core::region::RegionFilter;
use crust_core::scan::ScanStage;
use crust_core::value::{ScanType, ValueType};
use rune::{col, el, icon, row, text, El, Spring, Transition, Tx};
use rune_kit::{
    glyphs, Button, ButtonVariant, Checkbox, ControlSize, IconButton, IconButtonVariant, Kit,
    Select, SelectOption, TextInput,
};

fn on_start(s: &mut App, tx: &mut Tx) {
    s.start_scan(tx);
}

fn placeholder(ty: ScanType) -> &'static str {
    match ty {
        ScanType::Num(t) if t.is_float() => "ex. 1.5",
        ScanType::Num(_) | ScanType::AllInts => "ex. 100 ou 0x64",
        ScanType::Utf8 | ScanType::Utf16 => "ex. Hero",
        ScanType::Bytes => "ex. 48 65 ?? 6F",
    }
}

pub fn screen(s: &App, t: &Theme, k: &Kit, layer: &mut Vec<El>) -> Screen {
    let sc = &s.scanner;
    let name = s
        .target
        .as_ref()
        .map(|p| p.name().to_string())
        .unwrap_or_default();
    let subtitle = if let Some(r) = &sc.running {
        if r.cancelling {
            "Annulation du scan…".to_string()
        } else {
            format!("Scan en cours dans {name} : {}", r.label)
        }
    } else {
        match sc.stage {
            ScanStage::New => format!("Cherchez une valeur dans la mémoire de {name}"),
            ScanStage::Snapshot { bytes } => format!(
                "Valeur inconnue : {} de mémoire copiés · {} scan(s)",
                human_size(bytes as usize),
                sc.history.len()
            ),
            ScanStage::Results { count } => format!(
                "{} · {} · {} scan(s)",
                results_label(count),
                sc.ty.name(),
                sc.history.len()
            ),
        }
    };

    let mut body = col()
        .key("scanner-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(12.0)
        .child(form(s, t, k, layer));
    if !sc.history.is_empty() {
        body = body.child(breadcrumb(s, t, k));
    }
    body = body.child(results_card(s, t, k));
    Screen {
        subtitle,
        actions: vec![],
        body,
    }
}

// ---- formulaire ---------------------------------------------------------------------------

fn field(t: &Theme, label: &str, child: El) -> El {
    col()
        .gap(6.0)
        .child(text(label.to_string()).font(type_::label()).color(t.text))
        .child(child)
}

fn form(s: &App, t: &Theme, k: &Kit, layer: &mut Vec<El>) -> El {
    let sc = &s.scanner;
    let running = sc.is_running();
    let first = sc.is_first();
    let needs = sc.mode.values();

    let value = TextInput::new(&sc.value)
        .label("Valeur")
        .placeholder(if needs == 0 {
            "Aucune valeur pour cette comparaison"
        } else {
            placeholder(sc.ty)
        })
        .width(None)
        .text_style(type_::mono(13.5))
        .leading_icon(&glyphs::SEARCH)
        .invalid(sc.error.is_some())
        .disabled(needs == 0 || running)
        .on_edit(|s: &mut App| &mut s.scanner.value)
        .on_submit(on_start)
        .build(k)
        .key("scan-value")
        .w_full();
    let mut inputs = row()
        .grow(1.0)
        .min_w(0.0)
        .gap(10.0)
        .items_end()
        .child(field(t, if needs == 2 { "Entre" } else { "Valeur" }, value).grow(1.0));
    if needs == 2 {
        let v2 = TextInput::new(&sc.value2)
            .label("Deuxième borne")
            .placeholder(placeholder(sc.ty))
            .width(None)
            .text_style(type_::mono(13.5))
            .disabled(running)
            .on_edit(|s: &mut App| &mut s.scanner.value2)
            .on_submit(on_start)
            .build(k)
            .key("scan-value2")
            .w_full();
        inputs = inputs.child(field(t, "et", v2).grow(1.0));
    }

    let ty_options: Vec<SelectOption> = scan_types()
        .into_iter()
        .map(|ty| SelectOption::new(ty.name(), ty.name()).detail(scan_type_detail(ty)))
        .collect();
    let ty_select = Select::options("scan-type", ty_options)
        .label("Type de valeur")
        .current(Some(sc.ty.name()))
        .open(sc.ty_open)
        .disabled(!first || running)
        .appearance(rune_kit::SelectAppearance::Field)
        .control_size(ControlSize::Regular)
        .width(150.0)
        .on_toggle(|s: &mut App| s.scanner.ty_open = !s.scanner.ty_open)
        .on_close(|s: &mut App| s.scanner.ty_open = false)
        .on_choose(|s: &mut App, id: &str, _tx: &mut Tx| {
            s.scanner.ty_open = false;
            if let Ok(ty) = ScanType::parse(id) {
                s.set_scan_type(ty);
            }
        })
        .build(k, layer);

    let mode_options: Vec<SelectOption> = sc
        .modes()
        .into_iter()
        .map(|m| SelectOption::new(m.id(), m.label()).detail(m.detail()))
        .collect();
    let mode_select = Select::options("scan-mode", mode_options)
        .label("Comparaison")
        .current(Some(sc.mode.id()))
        .open(sc.mode_open)
        .disabled(running)
        .appearance(rune_kit::SelectAppearance::Field)
        .control_size(ControlSize::Regular)
        .width(220.0)
        .on_toggle(|s: &mut App| s.scanner.mode_open = !s.scanner.mode_open)
        .on_close(|s: &mut App| s.scanner.mode_open = false)
        .on_choose(|s: &mut App, id: &str, _tx: &mut Tx| {
            s.scanner.mode_open = false;
            if let Some(m) = ModeKind::from_id(id) {
                s.scanner.mode = m;
                s.scanner.error = None;
            }
        })
        .build(k, layer);

    let top = row()
        .w_full()
        .gap(10.0)
        .items_end()
        .child(inputs)
        .child(field(t, "Type", ty_select))
        .child(field(
            t,
            if first {
                "Premier scan"
            } else {
                "Scan suivant"
            },
            mode_select,
        ));

    let actions = match &sc.running {
        Some(r) => progress(t, k, r),
        None => buttons(s, t, k),
    };

    let mut card = col()
        .key("scan-form")
        .w_full()
        .padding(16.0)
        .gap(12.0)
        .radius(radius::CARD)
        .fill(t.surface)
        .border(1.0, t.border)
        .child(top)
        .child(actions);
    if let Some(e) = &sc.error {
        card = card.child(
            row()
                .key("scan-error")
                .gap(6.0)
                .items_center()
                .child(icon(&glyphs::WARNING, 14.0).color(t.error))
                .child(text(e.clone()).font(type_::caption()).color(t.error).wrap()),
        );
    }
    if sc.options_open {
        card = card.child(options(s, t, k));
    }
    card
}

fn options_summary(s: &App) -> String {
    let sc = &s.scanner;
    let mut parts = vec![if sc.aligned { "aligné" } else { "non aligné" }.to_string()];
    let f = &sc.filter;
    parts.push(
        if f.writable_only {
            "inscriptibles"
        } else {
            "toutes protections"
        }
        .into(),
    );
    if !sc.range_from.text.trim().is_empty() || !sc.range_to.text.trim().is_empty() {
        parts.push("plage limitée".into());
    } else {
        parts.push("toutes adresses".into());
    }
    parts.join(" · ")
}

fn buttons(s: &App, t: &Theme, k: &Kit) -> El {
    let sc = &s.scanner;
    let first = sc.is_first();
    let start = Button::new(if first {
        "Premier scan"
    } else {
        "Scan suivant"
    })
    .variant(ButtonVariant::Submit)
    .leading(icon(&icons::PLAY, 12.0))
    .on_press(on_start)
    .build(k)
    .key(if first { "scan-first" } else { "scan-next" });
    let new = Button::new("Nouveau scan")
        .variant(ButtonVariant::Ghost)
        .disabled(first)
        .on_press(|s: &mut App| s.new_scan())
        .build(k)
        .key("scan-new");
    let chevron = if sc.options_open {
        &glyphs::CHEVRON_UP
    } else {
        &glyphs::CHEVRON_DOWN
    };
    let toggle = Button::new("Options")
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .leading(icon(&icons::FILTER, 13.0).color(t.muted))
        .trailing(icon(chevron, 12.0).color(t.muted))
        .on_press(|s: &mut App| s.scanner.options_open = !s.scanner.options_open)
        .build(k)
        .key("scan-options-toggle");
    row()
        .key("scan-actions")
        .w_full()
        .gap(8.0)
        .items_center()
        .child(start)
        .child(new)
        .child(
            row()
                .gap(4.0)
                .pl(6.0)
                .items_center()
                .child(keycap(t, "Entrée"))
                .child(text("lance").font(type_::caption()).color(t.faint))
                .child(el().w(6.0))
                .child(keycap(t, "Ctrl"))
                .child(keycap(t, "N"))
                .child(text("nouveau").font(type_::caption()).color(t.faint)),
        )
        .child(el().grow(1.0))
        .child(
            text(options_summary(s))
                .font(type_::caption())
                .color(t.faint)
                .truncate(),
        )
        .child(toggle)
}

/// Barre de progression : sa largeur suit une valeur live (pas de reconstruction de la vue).
pub fn progress_bar(t: &Theme, progress: &rune::Live<f32>) -> El {
    row()
        .key("scan-progress-track")
        .w_full()
        .h(6.0)
        .radius(3.0)
        .fill(t.raised)
        .border(1.0, t.border)
        .clip_rounded(3.0)
        .child(
            el().key("scan-progress-fill")
                .w_full()
                .h_full()
                .radius(3.0)
                .fill(t.accent)
                .origin(0.0, 0.5)
                .live_w_frac(progress.smooth(Spring::new(0.25, 0.0))),
        )
}

fn progress(t: &Theme, k: &Kit, r: &Running) -> El {
    let what = if r.first {
        "Premier scan"
    } else {
        "Scan suivant"
    };
    let cancel = Button::new(if r.cancelling {
        "Annulation…"
    } else {
        "Annuler"
    })
    .variant(ButtonVariant::Outline)
    .disabled(r.cancelling)
    .leading(icon(&glyphs::CLOSE, 12.0).color(t.text))
    .on_press(|s: &mut App| s.cancel_scan())
    .build(k)
    .key("scan-cancel");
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
                    text(format!("{what} · {}", r.label))
                        .font(type_::body_medium())
                        .color(t.text),
                )
                .child(el().grow(1.0))
                .child(
                    text("")
                        .key("scan-progress-detail")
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
        .key("scan-running")
        .w_full()
        .gap(14.0)
        .items_center()
        .transition(Transition::opacity())
        .child(info)
        .child(cancel)
}

fn check(k: &Kit, key: &str, label: &str, on: bool, disabled: bool, f: fn(&mut App)) -> El {
    Checkbox::new(on)
        .label(label)
        .aria_disabled(disabled)
        .on_toggle(move |s: &mut App| {
            if s.scanner.is_first() && !s.scanner.is_running() {
                f(s)
            }
        })
        .build(k)
        .key(key.to_string())
        .opacity(if disabled { 0.5 } else { 1.0 })
}

fn filter_check(
    k: &Kit,
    key: &str,
    label: &str,
    on: bool,
    disabled: bool,
    f: fn(&mut RegionFilter),
) -> El {
    Checkbox::new(on)
        .label(label)
        .aria_disabled(disabled)
        .on_toggle(move |s: &mut App| {
            if s.scanner.is_first() && !s.scanner.is_running() {
                f(&mut s.scanner.filter)
            }
        })
        .build(k)
        .key(key.to_string())
        .opacity(if disabled { 0.5 } else { 1.0 })
}

fn options(s: &App, t: &Theme, k: &Kit) -> El {
    let sc = &s.scanner;
    let locked = !sc.is_first() || sc.is_running();
    let group = |title: &str| {
        text(title.to_string())
            .font(type_::overline())
            .color(t.faint)
            .w(92.0)
    };
    let f = &sc.filter;
    let float = matches!(sc.ty, ScanType::Num(ValueType::F32 | ValueType::F64));
    let line = |title: &str| row().w_full().gap(18.0).items_center().child(group(title));
    let range =
        |edit: &rune::TextEdit, key: &str, ph: &str, lens: fn(&mut App) -> &mut rune::TextEdit| {
            TextInput::new(edit)
                .label(ph)
                .placeholder(ph)
                .width(Some(210.0))
                .text_style(type_::mono(13.0))
                .disabled(locked)
                .on_edit(lens)
                .build(k)
                .key(key.to_string())
        };
    let mut c = col()
        .key("scan-options")
        .w_full()
        .gap(12.0)
        .pt(12.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.border)
        .transition(Transition::opacity().combined(Transition::offset(0.0, -4.0)))
        .child(
            line("RECHERCHE")
                .child(check(
                    k,
                    "opt-aligned",
                    "Aligné sur la taille du type",
                    sc.aligned,
                    locked,
                    |s| s.scanner.aligned = !s.scanner.aligned,
                ))
                .child(check(
                    k,
                    "opt-tolerance",
                    "Tolérance des flottants (arrondi aux décimales saisies)",
                    sc.float_tolerance,
                    locked || !float,
                    |s| s.scanner.float_tolerance = !s.scanner.float_tolerance,
                )),
        )
        .child(
            line("RÉGIONS")
                .child(filter_check(
                    k,
                    "opt-writable",
                    "Inscriptibles seulement",
                    f.writable_only,
                    locked,
                    |f| f.writable_only = !f.writable_only,
                ))
                .child(filter_check(
                    k,
                    "opt-exec",
                    "Exécutables",
                    f.include_executable,
                    locked,
                    |f| f.include_executable = !f.include_executable,
                ))
                .child(el().w(1.0).h(18.0).fill(t.border))
                .child(filter_check(
                    k,
                    "opt-image",
                    "Image",
                    f.include_image,
                    locked,
                    |f| f.include_image = !f.include_image,
                ))
                .child(filter_check(
                    k,
                    "opt-mapped",
                    "Mappées",
                    f.include_mapped,
                    locked,
                    |f| f.include_mapped = !f.include_mapped,
                ))
                .child(filter_check(
                    k,
                    "opt-private",
                    "Privées",
                    f.include_private,
                    locked,
                    |f| f.include_private = !f.include_private,
                )),
        )
        .child(
            line("PLAGE")
                .child(range(&sc.range_from, "opt-from", "De 0x0", |s| {
                    &mut s.scanner.range_from
                }))
                .child(text("→").font(type_::body()).color(t.faint))
                .child(range(&sc.range_to, "opt-to", "À 0x7FFFFFFFFFFF", |s| {
                    &mut s.scanner.range_to
                })),
        );
    if locked && !sc.is_running() {
        c = c.child(
            text("Ces options s'appliquent au premier scan : faites « Nouveau scan » pour les changer.")
                .font(type_::caption())
                .color(t.faint),
        );
    }
    c
}

// ---- historique ---------------------------------------------------------------------------

fn crumb(t: &Theme, i: usize, label: &str, current: bool, enabled: bool) -> El {
    let mut c = row()
        .key(format!("crumb-{i}"))
        .h(26.0)
        .px(10.0)
        .gap(7.0)
        .radius(13.0)
        .items_center()
        .fill(if current {
            t.accent.alpha(if t.dark { 0.14 } else { 0.12 })
        } else {
            t.raised
        })
        .border(
            1.0,
            if current {
                t.accent.alpha(0.45)
            } else {
                t.border
            },
        )
        .motion(motion::quick())
        .child(
            text(format!("{}", i + 1))
                .font(type_::mono_medium(10.5))
                .color(if current { t.accent } else { t.faint }),
        )
        .child(
            text(label.to_string())
                .font(type_::label())
                .color(if current { t.text } else { t.muted }),
        );
    if !current && enabled {
        c = c
            .role("button")
            .label(format!("Revenir à « {label} »"))
            .focusable(true)
            .hover_fill(t.border)
            .on_press(move |s: &mut App| s.undo_to(i));
    }
    c
}

fn breadcrumb(s: &App, t: &Theme, k: &Kit) -> El {
    let sc = &s.scanner;
    let enabled = !sc.is_running();
    let mut trail = row().gap(6.0).items_center().min_w(0.0).grow(1.0);
    let n = sc.history.len();
    for (i, h) in sc.history.iter().enumerate() {
        if i > 0 {
            trail = trail.child(icon(&glyphs::CHEVRON_RIGHT, 12.0).color(t.faint));
        }
        trail = trail.child(crumb(t, i, h, i + 1 == n, enabled));
    }
    let undo = IconButton::new(&icons::UNDO)
        .variant(IconButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .label("Revenir au scan précédent")
        .help("Revenir au scan précédent (Ctrl+Z)")
        .disabled(!enabled)
        .on_press(|s: &mut App| {
            s.undo_scan();
        })
        .build(k)
        .key("scan-undo");
    row()
        .key("scan-history")
        .w_full()
        .h(30.0)
        .gap(10.0)
        .items_center()
        .child(text("HISTORIQUE").font(type_::overline()).color(t.faint))
        .child(trail)
        .child(
            row()
                .gap(4.0)
                .items_center()
                .child(keycap(t, "Ctrl"))
                .child(keycap(t, "Z")),
        )
        .child(undo)
}

// ---- résultats ----------------------------------------------------------------------------

fn results_card(s: &App, t: &Theme, k: &Kit) -> El {
    let sc = &s.scanner;
    let count = sc.rows.count;
    let selected = results_table::selected(s);
    let keep = Button::new("Garder")
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .leading(icon(&icons::PIN, 13.0).color(t.text))
        .disabled(selected.is_none())
        .on_press(|s: &mut App, tx: &mut Tx| {
            if let Some(i) = results_table::selected(s) {
                s.keep_result(i, tx);
            }
        })
        .build(k)
        .key("keep-result");
    let show = Button::new("Mémoire")
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .leading(icon(&crate::widgets::hex_view::HEX_ICON, 13.0).color(t.text))
        .help("Afficher en mémoire (ou clic droit sur une adresse)")
        .disabled(selected.is_none())
        .on_press(|s: &mut App, tx: &mut Tx| {
            if let Some(e) = results_table::selected(s).and_then(|i| s.result_at(i)) {
                s.show_in_memory(e.address, tx);
            }
        })
        .build(k)
        .key("show-result-memory");
    let tag = match sc.stage {
        ScanStage::Results { count } => Some(widgets::tag(
            crate::app::thousands(count as usize),
            t.accent,
            true,
        )),
        ScanStage::Snapshot { .. } => Some(widgets::tag("SNAPSHOT", t.copper, false)),
        ScanStage::New => None,
    };
    let mut head = row()
        .key("results-head")
        .w_full()
        .h(44.0)
        .px(space::LG)
        .gap(8.0)
        .items_center()
        .child(text("Résultats").font(type_::emphasis()).color(t.text));
    if let Some(tg) = tag {
        head = head.child(tg);
    }
    head = head.child(el().grow(1.0));
    if count > 0 {
        head = head
            .child(
                text("Double-clic ou Entrée pour garder une adresse")
                    .font(type_::caption())
                    .color(t.faint),
            )
            .child(show)
            .child(keep);
    }

    let content = match sc.stage {
        _ if sc.is_running() && count == 0 => running_state(t, k),
        ScanStage::New => widgets::empty_state(
            t,
            "results-empty",
            &icons::SCANNER,
            "Lancez un premier scan",
            "Saisissez la valeur affichée par le programme (par exemple 100 PV) et son type. Valeur inconnue ? Choisissez « Valeur inconnue ».",
            None,
        ),
        ScanStage::Snapshot { bytes } => widgets::empty_state(
            t,
            "results-snapshot",
            &icons::MEMORY,
            "Mémoire copiée — faites changer la valeur",
            &format!(
                "{} ont été copiés pour comparaison. Faites varier la valeur dans le programme, puis lancez un scan suivant « A augmenté », « A diminué » ou « A changé ».",
                human_size(bytes as usize)
            ),
            None,
        ),
        ScanStage::Results { count: 0 } => widgets::empty_state(
            t,
            "results-none",
            &glyphs::SEARCH,
            "Aucun résultat",
            "Aucune adresse ne correspond. Revenez au scan précédent (Ctrl+Z) ou recommencez avec « Nouveau scan ».",
            None,
        ),
        ScanStage::Results { .. } => results_table::build(s, t, k),
    };
    col()
        .key("results-card")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .radius(radius::CARD)
        .fill(t.surface)
        .border(1.0, t.border)
        .clip_rounded(radius::CARD)
        .child(head)
        .child(el().w_full().h(1.0).fill(t.border))
        .child(content)
}

fn running_state(t: &Theme, k: &Kit) -> El {
    col()
        .key("results-running")
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .center()
        .gap(8.0)
        .child(rune_kit::Spinner::new().size(26.0).color(t.accent).build(k))
        .child(el().h(6.0))
        .child(
            text("Recherche en cours…")
                .font(type_::subtitle())
                .color(t.text),
        )
        .child(
            text("L'interface reste utilisable : vous pouvez annuler à tout moment.")
                .font(type_::body())
                .color(t.muted),
        )
}
