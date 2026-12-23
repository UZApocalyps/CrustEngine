//! CrustEngine — interface graphique (Rune).
//!
//! `cargo run -p crust-gui` ouvre la fenêtre ; `-- --demo` utilise des processus factices.
//! Captures sans fenêtre : `-- --scene modules --snap docs/screens/modules.png`
//! (`--list-scenes` pour la liste des scènes).

#![forbid(unsafe_code)]

mod app;
mod demo;
mod scenes;
mod target;
mod theme;
mod views;
mod watch;
mod widgets;

use app::App;
use rune::{AppSpec, KeyEvent, Tx, Waker};

/// Appelé une fois au démarrage : on garde le « réveil » que les tâches de fond utilisent pour
/// signaler qu'un résultat est arrivé.
fn setup(s: &mut App, wake: Waker) {
    s.waker = Some(wake);
}

/// Appelé au début de chaque image : on récupère les résultats des tâches de fond.
fn poll(s: &mut App, t: f64, tx: &mut Tx) -> bool {
    s.now = t;
    let received = s.drain(tx);
    let expired = s.expire_notices();
    received || expired
}

/// Touches que rien n'a consommées (aucun champ n'a le focus).
fn on_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    views::shell::on_key(s, ev, tx)
}

fn spec() -> AppSpec<App> {
    AppSpec {
        min_size: Some((980.0, 640.0)),
        scenes: scenes::SCENES,
        families: theme::FAMILIES,
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        ..AppSpec::new("CrustEngine", (1280.0, 800.0), App::default, views::view)
    }
}

fn main() {
    rune::run(spec());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Nav;
    use rune::{Env, Key, Mods, Runtime};

    fn runtime(scene: fn(&mut App)) -> Runtime<App> {
        let mut s = App::new(target::Source::Demo);
        scene(&mut s);
        let mut rt = Runtime::new(s, views::view, (1280.0, 800.0), Env::new(true, 1.0));
        rt.poll = Some(poll);
        rt.frame(0.0);
        rt
    }

    fn click(rt: &mut Runtime<App>, key: &str) {
        let (x, y) = rt
            .find(key)
            .unwrap_or_else(|| panic!("élément introuvable : {key}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
    }

    #[test]
    fn every_scene_renders() {
        for (name, scene) in scenes::SCENES {
            let mut rt = runtime(*scene);
            for _ in 0..3 {
                rt.frame(1.0 / 60.0);
            }
            assert!(rt.find("root").is_some(), "scène {name}");
        }
    }

    #[test]
    fn empty_state_and_navigation() {
        let mut rt = runtime(|_| {});
        assert!(rt.find("empty-no-process").is_some());
        click(&mut rt, "nav-regions");
        assert_eq!(rt.state.nav, Nav::Regions);
        rt.key(KeyEvent {
            key: Key::Command('3'),
            mods: Mods::default(),
        });
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.nav, Nav::Memory);
    }

    #[test]
    fn region_filter_checkbox_updates_table() {
        let mut rt = runtime(scenes::regions);
        let before = rt.state.regions.shown.len();
        let exec = rt.state.regions.filter.include_executable;
        click(&mut rt, "f-exec");
        assert_ne!(rt.state.regions.filter.include_executable, exec);
        assert_ne!(rt.state.regions.shown.len(), before);
    }

    #[test]
    fn attach_through_background_task() {
        let mut rt = runtime(|_| {});
        rt.update(|s, tx| s.open_picker(tx));
        // La liste arrive d'un thread : on laisse tourner quelques images.
        for _ in 0..200 {
            rt.frame(1.0 / 60.0);
            if !rt.state.picker.all.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(rt.state.picker.open);
        assert!(!rt.state.picker.all.is_empty());
        rt.update(|s, _| s.request_attach(demo::TARGET_PID));
        for _ in 0..200 {
            rt.frame(1.0 / 60.0);
            if rt.state.target.is_some()
                && !rt.state.modules.all.is_empty()
                && !rt.state.regions.all.is_empty()
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!rt.state.picker.open);
        assert_eq!(
            rt.state.target.as_ref().map(|t| t.pid()),
            Some(demo::TARGET_PID)
        );
        assert!(!rt.state.modules.all.is_empty());
        assert!(!rt.state.notices.is_empty());
    }

    #[test]
    fn access_denied_shows_admin_notice() {
        let mut rt = runtime(|s| {
            s.picker.all = demo::processes();
            s.picker.refilter();
        });
        rt.update(|s, _| s.request_attach(904));
        for _ in 0..200 {
            rt.frame(1.0 / 60.0);
            if !rt.state.notices.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(rt.state.target.is_none());
        assert!(rt.state.notices.iter().any(|n| n.admin));
    }

    #[test]
    fn write_value_from_memory_view() {
        let mut rt = runtime(scenes::memory);
        rt.update(|s, tx| {
            s.memory.new_value = rune::TextEdit::new("999");
            s.write_value(tx);
        });
        rt.frame(1.0 / 60.0);
        let target = rt
            .state
            .target
            .clone()
            .unwrap_or_else(|| panic!("pas de cible"));
        let v = crust_core::process::read_value(
            target.memory(),
            demo::HEALTH_ADDR,
            crust_core::value::ValueType::I32,
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(v, crust_core::value::Value::I32(999));
        // Saisie invalide : message d'erreur, rien n'est écrit.
        rt.update(|s, tx| {
            s.memory.new_value = rune::TextEdit::new("abc");
            s.write_value(tx);
        });
        assert!(rt.state.memory.value_error.is_some());
    }

    #[test]
    fn invalid_address_is_reported() {
        let mut rt = runtime(scenes::memory);
        rt.update(|s, _| {
            s.memory.address = rune::TextEdit::new("zz-pas-une-adresse");
            s.start_watch();
        });
        assert!(rt.state.memory.address_error.is_some());
    }
}
