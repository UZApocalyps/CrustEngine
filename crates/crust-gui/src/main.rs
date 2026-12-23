//! CrustEngine — interface graphique (Rune).
//!
//! `cargo run -p crust-gui` ouvre la fenêtre ; `-- --demo` utilise des processus factices.
//! Captures sans fenêtre : `-- --scene modules --snap docs/screens/modules.png`
//! (`--list-scenes` pour la liste des scènes).

#![forbid(unsafe_code)]

mod app;
mod demo;
mod saved;
mod scanner;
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
        rt.on_key = Some(on_key);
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

    /// Régression : changer d'écran avec des adresses gardées faisait paniquer Rune en debug
    /// (`clean span own mismatch`, voir `widgets::paint_keep_guard`) à la fin de la transition.
    #[test]
    fn switching_screens_with_saved_addresses_keeps_painting() {
        let scene = scenes::SCENES
            .iter()
            .find(|(n, _)| *n == "adresses-gardees")
            .map(|(_, f)| *f)
            .unwrap_or_else(|| panic!("scène adresses-gardees"));
        for c in ['2', '3', '1', '4'] {
            let mut rt = runtime(scene);
            rt.key(KeyEvent {
                key: Key::Command(c),
                mods: Mods::default(),
            });
            for _ in 0..60 {
                rt.frame(1.0 / 60.0);
            }
            assert!(rt.find("saved-table").is_some(), "écran {c}");
        }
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
            key: Key::Command('4'),
            mods: Mods::default(),
        });
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.nav, Nav::Memory);
        rt.key(KeyEvent {
            key: Key::Command('1'),
            mods: Mods::default(),
        });
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.nav, Nav::Scanner);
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

    static ELEVATE_CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    /// Faux lanceur : compte l'appel et ne lance rien.
    fn fake_elevate() -> std::io::Result<()> {
        ELEVATE_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Err(std::io::Error::other("faux lanceur"))
    }

    #[test]
    fn admin_relaunch_uses_injected_launcher_only() {
        let mut rt = runtime(|s| {
            s.notices.push(crate::app::Notice {
                id: 1,
                kind: crate::app::NoticeKind::Error,
                title: "Accès refusé".into(),
                body: None,
                admin: true,
                expires: f64::INFINITY,
            });
        });
        // Par défaut, en test, le lanceur refuse sans rien lancer.
        assert_eq!(
            (rt.state.elevate)().map_err(|e| e.kind()),
            Err(std::io::ErrorKind::Unsupported)
        );
        // Laisser tourner la scène n'appelle jamais le lanceur : seul un clic le fait.
        rt.state.elevate = fake_elevate;
        for _ in 0..120 {
            rt.frame(1.0 / 60.0);
        }
        assert_eq!(ELEVATE_CALLS.load(std::sync::atomic::Ordering::SeqCst), 0);
        rt.click_by_role("button", "Relancer en administrateur");
        rt.frame(1.0 / 60.0);
        assert_eq!(ELEVATE_CALLS.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(rt
            .state
            .notices
            .iter()
            .any(|n| n.title == "Relance impossible"));
    }

    #[test]
    fn real_relaunch_never_runs_under_test() {
        // Le vrai lanceur refuse sous `cargo test` : rien n'est lancé.
        assert_eq!(
            app::relaunch_as_admin().map_err(|e| e.kind()),
            Err(std::io::ErrorKind::Unsupported)
        );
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

    /// Laisse tourner les images jusqu'à `done` (tâches de fond), 10 s au plus.
    fn wait_until(rt: &mut Runtime<App>, done: impl Fn(&App) -> bool) {
        for _ in 0..2000 {
            rt.frame(1.0 / 60.0);
            if done(&rt.state) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("délai dépassé");
    }

    fn read_i32(rt: &Runtime<App>, addr: usize) -> i32 {
        let t = rt
            .state
            .target
            .clone()
            .unwrap_or_else(|| panic!("pas de cible"));
        match crust_core::process::read_value(t.memory(), addr, crust_core::value::ValueType::I32) {
            Ok(crust_core::value::Value::I32(v)) => v,
            other => panic!("lecture : {other:?}"),
        }
    }

    fn poke_i32(rt: &Runtime<App>, addr: usize, v: i32) {
        let t = rt
            .state
            .target
            .clone()
            .unwrap_or_else(|| panic!("pas de cible"));
        crust_core::process::write_value(t.memory(), addr, &crust_core::value::Value::I32(v))
            .unwrap_or_else(|e| panic!("{e}"));
    }

    fn result_index(s: &App, addr: usize) -> Option<u64> {
        (0..s.scanner.rows.count).find(|&i| s.result_at(i).is_some_and(|e| e.address == addr))
    }

    #[test]
    fn first_scan_next_scan_keep_and_freeze() {
        use crate::scanner::ModeKind;
        let mut rt = runtime(scenes::scanner_empty);
        // Premier scan : clic sur le bouton, le scan tourne dans un thread.
        click(&mut rt, "scan-first");
        assert!(rt.state.scanner.is_running());
        assert!(rt.find("scan-progress-track").is_some());
        wait_until(&mut rt, |s| !s.scanner.is_running());
        let first = rt.state.scanner.rows.count;
        assert!(first > 1, "{first} résultats");
        assert!(result_index(&rt.state, demo::HEALTH_ADDR).is_some());
        assert!(rt.find("results-table").is_some());
        // Le « jeu » fait perdre des PV, puis « A diminué » avec la touche Entrée.
        poke_i32(&rt, demo::HEALTH_ADDR, 93);
        poke_i32(&rt, demo::HEALTH_COPY_ADDR, 93);
        rt.update(|s, _| s.scanner.mode = ModeKind::Decreased);
        rt.frame(1.0 / 60.0);
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        wait_until(&mut rt, |s| {
            !s.scanner.is_running() && s.scanner.history.len() == 2
        });
        assert_eq!(rt.state.scanner.rows.count, 2);
        assert_eq!(rt.state.scanner.history, ["Exacte 100", "A diminué"]);
        // On garde la vraie vie, puis on la gèle avec la case du panneau du bas.
        let i = result_index(&rt.state, demo::HEALTH_ADDR).unwrap_or_else(|| panic!("vie perdue"));
        rt.update(|s, tx| s.keep_result(i, tx));
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.saved.rows.len(), 1);
        let id = rt.state.saved.rows[0].id;
        // Garder deux fois la même adresse ne la duplique pas.
        rt.update(|s, tx| s.keep_result(i, tx));
        assert_eq!(rt.state.saved.rows.len(), 1);
        // Remettre 100 par double-clic sur la valeur (modification), puis geler.
        rt.update(|s, _| s.begin_edit(id, crate::saved::EditField::Value));
        rt.frame(1.0 / 60.0);
        assert!(rt.find(&format!("edit-value-{id}")).is_some());
        rt.update(|s, tx| {
            if let Some(e) = s.saved.editing.as_mut() {
                e.text = rune::TextEdit::new("100");
            }
            s.commit_edit(tx);
        });
        assert_eq!(read_i32(&rt, demo::HEALTH_ADDR), 100);
        click(&mut rt, &format!("freeze-{id}"));
        assert!(rt.state.saved.rows[0].entry.frozen);
        poke_i32(&rt, demo::HEALTH_ADDR, 50);
        std::thread::sleep(std::time::Duration::from_millis(350));
        assert_eq!(
            read_i32(&rt, demo::HEALTH_ADDR),
            100,
            "le gel réécrit la valeur"
        );
        // Espace dégèle la ligne sélectionnée, Suppr la retire.
        click(&mut rt, &format!("desc-{id}"));
        assert!(rt.state.saved.focused);
        // F2 ouvre le renommage ; Échap l'annule.
        rt.key(KeyEvent {
            key: Key::Function(2),
            mods: Mods::default(),
        });
        rt.frame(1.0 / 60.0);
        assert_eq!(
            rt.state.saved.editing.as_ref().map(|e| e.field),
            Some(crate::saved::EditField::Description)
        );
        rt.update(|s, _| s.cancel_edit());
        rt.frame(1.0 / 60.0);
        rt.key(KeyEvent {
            key: Key::Text(" ".into()),
            mods: Mods::default(),
        });
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.saved.rows[0].entry.frozen);
        rt.key(KeyEvent {
            key: Key::Delete,
            mods: Mods::default(),
        });
        rt.frame(1.0 / 60.0);
        assert!(rt.state.saved.rows.is_empty());
    }

    #[test]
    fn cancelling_a_scan_keeps_previous_state() {
        let mut rt = runtime(scenes::scanner_empty);
        rt.update(|s, tx| {
            s.start_scan(tx);
            s.cancel_scan();
        });
        wait_until(&mut rt, |s| !s.scanner.is_running());
        assert!(rt.state.scanner.is_first());
        assert!(rt.state.scanner.session.is_some());
        assert!(rt.state.notices.iter().any(|n| n.title == "Scan annulé"));
        // On peut relancer après une annulation.
        rt.update(|s, tx| s.start_scan(tx));
        wait_until(&mut rt, |s| !s.scanner.is_running());
        assert!(rt.state.scanner.rows.count > 0);
    }

    #[test]
    fn undo_history_and_new_scan() {
        let mut rt = runtime(scenes::scanner_history);
        assert_eq!(rt.state.scanner.history.len(), 2);
        assert_eq!(rt.state.scanner.rows.count, 2);
        rt.key(KeyEvent {
            key: Key::Command('z'),
            mods: Mods::default(),
        });
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.scanner.history, ["Exacte 100"]);
        assert!(rt.state.scanner.rows.count > 2);
        rt.key(KeyEvent {
            key: Key::Command('n'),
            mods: Mods::default(),
        });
        rt.frame(1.0 / 60.0);
        assert!(rt.state.scanner.is_first());
        assert!(rt.find("results-empty").is_some());
    }

    #[test]
    fn breadcrumb_click_goes_back() {
        let mut rt = runtime(scenes::scanner_history);
        click(&mut rt, "crumb-0");
        assert_eq!(rt.state.scanner.history.len(), 1);
    }

    #[test]
    fn invalid_value_is_reported_in_the_form() {
        let mut rt = runtime(scenes::scanner_empty);
        rt.update(|s, tx| {
            s.scanner.value = rune::TextEdit::new("abc");
            s.start_scan(tx);
        });
        wait_until(&mut rt, |s| !s.scanner.is_running());
        assert!(rt.state.scanner.error.is_some());
        assert!(rt.state.scanner.is_first());
        rt.update(|s, tx| {
            s.scanner.value = rune::TextEdit::new("");
            s.start_scan(tx);
        });
        assert!(!rt.state.scanner.is_running());
    }

    #[test]
    fn save_and_load_through_file_dialogs() {
        let mut rt = runtime(scenes::scanner_empty);
        rt.update(|s, _| {
            s.keep_entry(crust_core::table::TableEntry::numeric(
                "Vie",
                demo::HEALTH_ADDR,
                crust_core::value::ValueType::I32,
            ));
        });
        rt.frame(1.0 / 60.0);
        let id = rt.state.saved.rows[0].id;
        rt.update(|s, tx| s.toggle_freeze(id, tx));
        let path = std::env::temp_dir().join(format!("crust-gui-test-{}.json", std::process::id()));
        click(&mut rt, "saved-save");
        assert!(rt.file_dialog().is_some(), "dialogue d'enregistrement");
        rt.resolve_file_dialog(Some(path.clone()))
            .unwrap_or_else(|e| panic!("{e}"));
        rt.frame(1.0 / 60.0);
        let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{e}"));
        assert!(json.contains("\"Vie\""));
        // On vide la liste, puis on recharge : la vie revient, gelée.
        rt.update(|s, _| s.remove_saved(id));
        assert!(rt.state.saved.rows.is_empty());
        click(&mut rt, "saved-load");
        rt.resolve_file_dialog(Some(path.clone()))
            .unwrap_or_else(|e| panic!("{e}"));
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.saved.rows.len(), 1);
        assert!(rt.state.saved.rows[0].entry.frozen);
        // Un fichier avec une entrée introuvable : avertissement en notification.
        std::fs::write(
            &path,
            r#"{"version":1,"entries":[{"description":"X","address":"absent.dll+0x10","type":"i32"}]}"#,
        )
        .unwrap_or_else(|e| panic!("{e}"));
        rt.update(|s, tx| s.load_table(&path, tx));
        assert!(rt
            .state
            .notices
            .iter()
            .any(|n| n.title.contains("à vérifier")));
        let _ = std::fs::remove_file(&path);
    }
}
