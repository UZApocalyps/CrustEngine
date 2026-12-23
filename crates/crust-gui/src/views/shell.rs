//! Disposition générale : barre latérale, zone principale, panneau du bas (adresses gardées),
//! barre d'état, notifications et raccourcis clavier.

use crate::app::{relaunch_as_admin, App, Nav, NoticeKind};
use crate::theme::{layout, motion, radius, space, type_, Theme};
use crate::views::{memory_rw, modules, process_picker, regions, Screen};
use crate::widgets::{self, icons, keycap, logo};
use rune::{col, el, icon, row, text, Cursor, Cx, El, Key, KeyEvent, Phase, Transition, Tx};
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
        .child(bottom_panel(s, &t));

    let body = row()
        .key("body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(sidebar(s, &t, &k))
        .child(main);

    let root = col()
        .key("root")
        .w_full()
        .h_full()
        .fill(t.page)
        .on_key_preview(on_key)
        .child(body)
        .child(status_bar(s, &t));

    process_picker::dialog(s, &t, &k, &mut layer);
    if !s.notices.is_empty() {
        layer.push(toasts(s, &t, &k));
    }
    rune_kit::root(root, layer)
}

/// Raccourcis globaux. Renvoie `true` si la touche est consommée.
pub fn on_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    match &ev.key {
        Key::Command('o') => {
            s.open_picker(tx);
            true
        }
        Key::Command(c @ ('1' | '2' | '3')) if !s.picker.open => {
            let i = (*c as usize) - ('1' as usize);
            s.nav = Nav::ALL[i];
            true
        }
        Key::Function(5) if !s.picker.open => {
            s.refresh_current();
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
                        .child(text("v0.1 · phase 2").font(type_::caption()).color(t.faint))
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
        Nav::Modules => &icons::MODULES,
        Nav::Regions => &icons::REGIONS,
        Nav::Memory => &icons::MEMORY,
    }
}

fn nav_row(s: &App, t: &Theme, n: Nav) -> El {
    let active = s.nav == n;
    let count = match n {
        _ if s.target.is_none() => None,
        Nav::Modules if !s.modules.all.is_empty() => Some(s.modules.all.len().to_string()),
        Nav::Regions if !s.regions.all.is_empty() => Some(s.regions.shown.len().to_string()),
        Nav::Memory if s.memory.watching.is_some() => Some("●".into()),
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
        (Some(_), Nav::Modules) => modules::screen(s, t, k),
        (Some(_), Nav::Regions) => regions::screen(s, t, k),
        (Some(_), Nav::Memory) => memory_rw::screen(s, t, k, layer),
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

// ---- panneau du bas : adresses gardées ----------------------------------------------------

fn bottom_panel(s: &App, t: &Theme) -> El {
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
    let head = row()
        .w_full()
        .h(40.0)
        .px(space::XL)
        .gap(8.0)
        .items_center()
        .child(icon(&icons::PIN, 15.0).color(t.muted))
        .child(
            text("Adresses gardées")
                .font(type_::emphasis())
                .color(t.text),
        )
        .child(widgets::tag("0", t.muted, true))
        .child(el().grow(1.0))
        .child(
            text("Arrive en phase 3 avec le scanner")
                .font(type_::caption())
                .color(t.faint),
        );
    let empty = row()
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
                    text("Les valeurs que vous voudrez suivre, geler ou renommer s'afficheront ici, quel que soit l'outil ouvert.")
                        .font(type_::caption())
                        .color(t.muted)
                        .wrap()
                        .max_w(460.0),
                ),
        );
    col()
        .key("bottom-panel")
        .w_full()
        .h(s.bottom_h)
        .fill(t.surface)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.border)
        .child(grip)
        .child(head)
        .child(el().w_full().h(1.0).fill(t.border))
        .child(empty)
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
        .child(hint(&["Ctrl", "O"], "Processus"))
        .child(hint(&["Ctrl", "1-3"], "Outils"))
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
                    move |s: &mut App, tx: &mut Tx| match relaunch_as_admin() {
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
