//! Disposition générale : barre latérale, zone principale, panneau du bas (adresses gardées),
//! barre d'état, notifications et raccourcis clavier.

use crate::app::{thousands, App, Nav, NoticeKind};
use crate::scanner::human_duration;
use crate::theme::{layout, motion, radius, space, type_, Theme};
use crate::views::{
    memory, memory_rw, modules, pointers, process_picker, regions, saved_addresses, scanner, Screen,
};
use crate::widgets::{self, icons, keycap, logo};
use crust_core::scan::ScanStage;
use rune::{col, el, icon, row, text, Cx, El, Key, KeyEvent, Transition, Tx};
use rune_kit::{
    glyphs, Button, ButtonVariant, ControlSize, Kit, SegmentedControl, Toast, ToastRegion,
};

/// La vue racine : une fonction de l'état, rappelée par Rune après chaque changement.
pub fn view(s: &App, _cx: &mut Cx<App>) -> El {
    let t = Theme::new(s.theme);
    let k = t.kit();
    let mut layer = Vec::new();

    let main = col()
        .key("main")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .child(main_area(s, &t, &k, &mut layer))
        .child(saved_addresses::panel(s, &t, &k, &mut layer));

    let body = row()
        .key("body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(sidebar(s, &t, &k))
        .child(main);
    let body = memory::address_menu(s, &k, body, &mut layer);

    let root = col()
        .key("root")
        .w_full()
        .h_full()
        .fill(t.page)
        .on_key_preview(on_key_preview)
        .child(body)
        .child(status_bar(s, &t))
        .child(crate::widgets::paint_keep_guard());

    process_picker::dialog(s, &t, &k, &mut layer);
    if !s.notices.is_empty() {
        layer.push(toasts(s, &t, &k));
    }
    rune_kit::root(root, layer)
}

/// Raccourcis globaux, vus avant l'élément qui a le focus. Renvoie `true` si consommée.
pub fn on_key_preview(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    match &ev.key {
        Key::Command('o') => {
            s.open_picker(tx);
            true
        }
        Key::Command(c @ ('1' | '2' | '3' | '4' | '5' | '6')) if !s.picker.open => {
            let i = (*c as usize) - ('1' as usize);
            s.nav = Nav::ALL[i];
            true
        }
        Key::Command('n') if !s.picker.open && s.target.is_some() => {
            s.nav = Nav::Scanner;
            s.new_scan();
            true
        }
        Key::Function(5) if !s.picker.open => {
            s.refresh_current();
            true
        }
        _ => false,
    }
}

/// Touches que rien n'a consommées (pas de champ de saisie qui les veut).
pub fn on_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if on_key_preview(s, ev, tx) {
        return true;
    }
    if s.picker.open {
        return false;
    }
    if saved_addresses::on_key(s, ev, tx) {
        return true;
    }
    match &ev.key {
        Key::Command('z') if s.target.is_some() => {
            s.undo_scan();
            true
        }
        Key::Enter if s.nav == Nav::Scanner && s.target.is_some() => {
            s.start_scan(tx);
            true
        }
        Key::Escape if s.pointers.is_running() => {
            s.cancel_pointer_task();
            true
        }
        Key::Enter if s.nav == Nav::Pointers && s.target.is_some() => {
            s.start_pointer_scan(tx);
            true
        }
        Key::Escape if s.scanner.is_running() => {
            s.cancel_scan();
            true
        }
        Key::Escape if s.saved.editing.is_some() => {
            s.cancel_edit();
            true
        }
        _ => false,
    }
}

// ---- barre latérale -----------------------------------------------------------------------

fn sidebar(s: &App, t: &Theme, k: &Kit) -> El {
    let mut nav = col().key("nav").gap(2.0);
    for n in Nav::ALL {
        nav = nav.child(nav_row(s, t, n));
    }
    let theme_pick = SegmentedControl::new(&["Sombre", "Clair"], Some(if t.dark { 0 } else { 1 }))
        .key("theme-switch")
        .label("Thème")
        .icons(&[Some(&icons::MOON), Some(&icons::SUN)])
        .width(None)
        .on_pick(|s: &mut App, i, _| {
            s.theme = if i == 0 {
                crate::theme::ThemeChoice::Dark
            } else {
                crate::theme::ThemeChoice::Light
            };
        })
        .build(k);

    col()
        .key("sidebar")
        .w(layout::SIDEBAR_W)
        .h_full()
        .fill(t.surface)
        .border_sides([0.0, 1.0, 0.0, 0.0], t.border)
        .px(space::MD)
        .pb(space::MD)
        .child(
            row()
                .h(layout::HEADER_H)
                .px(6.0)
                .items_center()
                .child(logo::wordmark(t, 26.0)),
        )
        .child(process_card(s, t, k))
        .child(
            text("OUTILS")
                .font(type_::overline())
                .color(t.faint)
                .px(10.0)
                .pt(22.0)
                .pb(8.0),
        )
        .child(nav)
        .child(el().grow(1.0))
        .child(
            col()
                .gap(8.0)
                .child(
                    text("Apparence")
                        .font(type_::overline())
                        .color(t.faint)
                        .px(4.0),
                )
                .child(theme_pick)
                .child(
                    row()
                        .px(4.0)
                        .pt(6.0)
                        .items_center()
                        .justify_between()
                        .child(text("v0.1 · phase 5").font(type_::caption()).color(t.faint))
                        .child(text(source_label(s)).font(type_::caption()).color(t.faint)),
                ),
        )
}

fn source_label(s: &App) -> &'static str {
    match s.source {
        crate::target::Source::Demo => "démo",
        crate::target::Source::System => "Windows",
    }
}

fn process_card(s: &App, t: &Theme, k: &Kit) -> El {
    let card = col()
        .key("process-card")
        .w_full()
        .padding(12.0)
        .gap(12.0)
        .radius(radius::CARD)
        .fill(t.raised)
        .border(1.0, t.border);
    match &s.target {
        Some(p) => {
            let info = col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text(p.name().to_string())
                        .font(type_::emphasis())
                        .color(t.text)
                        .truncate(),
                )
                .child(
                    text(format!("PID {} · {}", p.pid(), p.arch()))
                        .font(type_::mono(11.5))
                        .color(t.muted),
                );
            let head = row()
                .w_full()
                .gap(10.0)
                .items_center()
                .child(widgets::process_avatar(p.name(), 36.0))
                .child(info);
            let live = row()
                .items_center()
                .gap(6.0)
                .child(el().size(7.0, 7.0).radius(3.5).fill(t.success))
                .child(text("Attaché").font(type_::caption()).color(t.success));
            let change = Button::new("Changer")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Small)
                .on_press(|s: &mut App, tx: &mut Tx| s.open_picker(tx))
                .build(k)
                .key("change-process");
            let detach = Button::new("Détacher")
                .variant(ButtonVariant::GhostMuted)
                .control_size(ControlSize::Small)
                .on_press(|s: &mut App, tx: &mut Tx| s.detach(tx))
                .build(k)
                .key("detach-process");
            card.child(head).child(
                row()
                    .w_full()
                    .items_center()
                    .gap(2.0)
                    .child(live)
                    .child(el().grow(1.0))
                    .child(detach)
                    .child(change),
            )
        }
        None => card
            .child(
                row()
                    .gap(10.0)
                    .items_center()
                    .child(
                        row()
                            .size(36.0, 36.0)
                            .radius(10.0)
                            .center()
                            .border(1.0, t.border_strong)
                            .child(icon(&icons::PROCESS, 18.0).color(t.muted)),
                    )
                    .child(
                        col()
                            .gap(2.0)
                            .child(
                                text("Aucun processus")
                                    .font(type_::emphasis())
                                    .color(t.text),
                            )
                            .child(
                                text("Rien n'est attaché")
                                    .font(type_::caption())
                                    .color(t.muted),
                            ),
                    ),
            )
            .child(
                Button::new("Choisir un processus")
                    .variant(ButtonVariant::Submit)
                    .leading(icon(&icons::PLUG, 14.0))
                    .on_press(|s: &mut App, tx: &mut Tx| s.open_picker(tx))
                    .build(k)
                    .key("pick-process")
                    .w_full(),
            ),
    }
}

fn nav_icon(n: Nav) -> &'static rune::Icon {
    match n {
        Nav::Scanner => &icons::SCANNER,
        Nav::Modules => &icons::MODULES,
        Nav::Regions => &icons::REGIONS,
        Nav::Memory => &icons::MEMORY,
        Nav::Hex => &crate::widgets::hex_view::HEX_ICON,
        Nav::Pointers => &pointers::POINTER_ICON,
    }
}

/// « 1 284 », « 12 k », « 3,4 M » pour la pastille de la barre latérale.
fn compact_count(n: u64) -> String {
    match n {
        0..=9_999 => thousands(n as usize),
        10_000..=999_999 => format!("{} k", n / 1000),
        _ => format!("{:.1} M", n as f64 / 1e6).replace('.', ","),
    }
}

fn nav_row(s: &App, t: &Theme, n: Nav) -> El {
    let active = s.nav == n;
    let count = match n {
        _ if s.target.is_none() => None,
        Nav::Scanner if s.scanner.is_running() => Some("●".into()),
        Nav::Scanner => match s.scanner.stage {
            ScanStage::Results { count } => Some(compact_count(count)),
            _ => None,
        },
        Nav::Modules if !s.modules.all.is_empty() => Some(s.modules.all.len().to_string()),
        Nav::Regions if !s.regions.all.is_empty() => Some(s.regions.shown.len().to_string()),
        Nav::Memory if s.memory.watching.is_some() => Some("●".into()),
        Nav::Hex if s.hex.open => Some("●".into()),
        Nav::Pointers if s.pointers.is_running() => Some("●".into()),
        Nav::Pointers if s.pointers.results.is_some() => {
            Some(compact_count(s.pointers.count() as u64))
        }
        _ => None,
    };
    let fg = if active { t.text } else { t.muted };
    let mut r = row()
        .key(n.key())
        .role("tab")
        .label(n.label())
        .checked(active)
        .focusable(true)
        .w_full()
        .h(36.0)
        .px(10.0)
        .gap(10.0)
        .items_center()
        .radius(radius::CONTROL)
        .fill(if active {
            t.selection
        } else {
            t.surface.alpha(0.0)
        })
        .hover_fill(if active { t.selection } else { t.raised })
        .motion(motion::quick())
        .on_press(move |s: &mut App| s.nav = n)
        .child(
            el().key(format!("{}-bar", n.key()))
                .w(3.0)
                .h(if active { 16.0 } else { 0.0 })
                .radius(1.5)
                .fill(t.accent)
                .motion(motion::panel())
                .absolute(0.0, if active { 10.0 } else { 18.0 }),
        )
        .child(icon(nav_icon(n), 16.0).color(if active { t.accent } else { t.muted }))
        .child(
            text(n.label())
                .font(if active {
                    type_::body_medium()
                } else {
                    type_::body()
                })
                .color(fg)
                .grow(1.0),
        );
    if let Some(c) = count {
        let live = c == "●";
        r = r.child(text(c).font(type_::mono_medium(11.0)).color(if live {
            t.accent
        } else {
            t.faint
        }));
    }
    r
}

// ---- zone principale ----------------------------------------------------------------------

fn main_area(s: &App, t: &Theme, k: &Kit, layer: &mut Vec<El>) -> El {
    let screen = match (&s.target, s.nav) {
        (None, _) => no_process(t, k),
        (Some(_), Nav::Scanner) => scanner::screen(s, t, k, layer),
        (Some(_), Nav::Modules) => modules::screen(s, t, k),
        (Some(_), Nav::Regions) => regions::screen(s, t, k),
        (Some(_), Nav::Memory) => memory_rw::screen(s, t, k, layer),
        (Some(_), Nav::Hex) => memory::screen(s, t, k),
        (Some(_), Nav::Pointers) => pointers::screen(s, t, k, layer),
    };
    let header = row()
        .key("header")
        .w_full()
        .h(layout::HEADER_H)
        .px(space::XL)
        .gap(space::MD)
        .items_center()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(text(s.nav.label()).font(type_::title()).color(t.text))
                .child(
                    text(screen.subtitle)
                        .font(type_::caption())
                        .color(t.muted)
                        .truncate(),
                ),
        )
        .children(screen.actions);
    let screen_key = format!("screen-{}-{}", s.nav.key(), s.target.is_some());
    col()
        .key("main-area")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(header)
        .child(
            col()
                .key(screen_key)
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .px(space::XL)
                .pb(space::LG)
                .transition(Transition::opacity().combined(Transition::offset(0.0, 6.0)))
                .child(screen.body),
        )
}

fn no_process(t: &Theme, k: &Kit) -> Screen {
    let action = row()
        .gap(10.0)
        .items_center()
        .child(
            Button::new("Choisir un processus")
                .variant(ButtonVariant::Submit)
                .control_size(ControlSize::Large)
                .leading(icon(&icons::PLUG, 15.0))
                .on_press(|s: &mut App, tx: &mut Tx| s.open_picker(tx))
                .build(k)
                .key("empty-pick"),
        )
        .child(
            row()
                .gap(4.0)
                .child(keycap(t, "Ctrl"))
                .child(keycap(t, "O")),
        );
    Screen {
        subtitle: "Aucun processus attaché".into(),
        actions: vec![],
        body: widgets::empty_state(
            t,
            "empty-no-process",
            &icons::PROCESS,
            "Aucun processus attaché — choisissez-en un",
            "CrustEngine lit et modifie la mémoire d'un programme en cours d'exécution. Commencez par choisir le programme à examiner, par exemple test-target.",
            Some(action),
        ),
    }
}

// ---- barre d'état -------------------------------------------------------------------------

fn status_bar(s: &App, t: &Theme) -> El {
    let (dot, label) = match (&s.target, s.attaching) {
        (_, Some(_)) => (t.warning, "Ouverture…".to_string()),
        (Some(p), None) => (t.success, format!("{} · PID {}", p.name(), p.pid())),
        (None, None) => (t.faint, "Aucun processus attaché".to_string()),
    };
    let sep = || el().w(1.0).h(12.0).fill(t.border_strong);
    let hint = |keys: &[&str], what: &str| {
        let mut r = row().gap(4.0).items_center();
        for k in keys {
            r = r.child(
                text(k.to_string())
                    .font(type_::mono_medium(10.5))
                    .color(t.muted)
                    .px(5.0)
                    .radius(4.0)
                    .fill(t.raised),
            );
        }
        r.child(
            text(what.to_string())
                .font(type_::caption())
                .color(t.faint)
                .pl(2.0),
        )
    };
    let mut scan_info = Vec::new();
    if s.target.is_some() {
        if let ScanStage::Results { count } = s.scanner.stage {
            scan_info.push(
                text(crate::scanner::results_label(count))
                    .font(type_::mono(11.5))
                    .color(t.muted),
            );
        }
        if let Some(last) = &s.scanner.last {
            scan_info.push(
                row()
                    .gap(5.0)
                    .items_center()
                    .help(format!("Dernier scan : {}", last.label))
                    .child(icon(&rune_kit::glyphs::CLOCK, 11.0).color(t.faint))
                    .child(
                        text(human_duration(last.elapsed))
                            .font(type_::mono(11.5))
                            .color(t.muted),
                    ),
            );
        }
        if !scan_info.is_empty() {
            scan_info.push(sep());
        }
    }
    row()
        .key("status-bar")
        .w_full()
        .h(layout::STATUS_H)
        .px(14.0)
        .gap(12.0)
        .items_center()
        .fill(t.surface)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.border)
        .child(
            row()
                .gap(7.0)
                .items_center()
                .child(el().size(7.0, 7.0).radius(3.5).fill(dot))
                .child(text(label).font(type_::caption()).color(t.text)),
        )
        .child(sep())
        .child(
            text(s.status.clone())
                .font(type_::caption())
                .color(t.muted)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
        .children(scan_info)
        .child(hint(&["Ctrl", "O"], "Processus"))
        .child(hint(&["Ctrl", "1-6"], "Outils"))
        .child(hint(&["F5"], "Rafraîchir"))
}

// ---- notifications ------------------------------------------------------------------------

fn toasts(s: &App, t: &Theme, k: &Kit) -> El {
    let mut region = ToastRegion::new().pin(None, None, Some(16.0), Some(layout::STATUS_H + 16.0));
    for n in &s.notices {
        let id = n.id;
        let (glyph, color) = match n.kind {
            NoticeKind::Success => (&glyphs::CIRCLE_CHECK, t.success),
            NoticeKind::Info => (&glyphs::INFO, t.accent),
            NoticeKind::Error => (&glyphs::WARNING, t.error),
        };
        let mut toast = Toast::new(format!("toast-{id}"), n.title.clone())
            .lead(icon(glyph, 18.0).color(color))
            .width(320.0)
            .wrap_title(true)
            .on_close(move |s: &mut App| s.dismiss(id));
        if let Some(b) = &n.body {
            toast = toast.description(b.clone());
        }
        if n.admin {
            toast = toast
                .action(
                    k,
                    "Relancer en administrateur",
                    true,
                    move |s: &mut App, tx: &mut Tx| match (s.elevate)() {
                        Ok(()) => tx.quit(),
                        Err(e) => {
                            s.dismiss(id);
                            s.notify(
                                tx,
                                NoticeKind::Error,
                                "Relance impossible",
                                Some(e.to_string()),
                            );
                        }
                    },
                )
                .action(k, "Plus tard", false, move |s: &mut App, _tx: &mut Tx| {
                    s.dismiss(id)
                });
        }
        region = region.toast(toast.build(k).key(format!("toast-{id}")));
    }
    region.build(k)
}
