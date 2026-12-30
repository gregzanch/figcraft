//! The preferences are kept as plugins change, not only when the app quits: a plugin imported
//! (then removed) is still there (gone) when the app is killed and starts again.

use std::sync::{Arc, Mutex};

use figcraft_engine::Session;
use figcraft_ui_egui::FigApp;
use serde_json::json;

use crate::services::Desktop;

const ID: &str = "org.example.tiny";

fn root(name: &str) -> std::path::PathBuf {
    let r = std::env::temp_dir().join(format!("figcraft-prefs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&r);
    std::fs::create_dir_all(&r).unwrap();
    r
}

/// A plugin folder (manifest and module) in `root`.
fn plugin(root: &std::path::Path) -> std::path::PathBuf {
    let dir = root.join("tiny");
    std::fs::create_dir_all(&dir).unwrap();
    let manifest = json!({"id": ID, "name": "Tiny tool", "version": "1.0.0", "main": "tiny.wasm", "permissions": {"access": "read"}});
    std::fs::write(dir.join("figcraft-plugin.json"), manifest.to_string()).unwrap();
    let wasm =
        wat::parse_str(r#"(module (memory (export "memory") 1) (func (export "figcraft_run") (param i32) (result i32) i32.const 0))"#).unwrap();
    std::fs::write(dir.join("tiny.wasm"), wasm).unwrap();
    dir
}

/// The app as it starts with its preferences in `dir`.
fn start(dir: &std::path::Path) -> FigApp {
    let svc = Desktop::load_from(Some(dir.to_path_buf()), Arc::new(Mutex::new(None)));
    let mut s = Session::new();
    if let Some(prefs) = svc.prefs.clone() {
        s.prefs = prefs;
    }
    FigApp::new(s, Box::new(svc))
}

/// Draw two frames (the first only sets the fonts up).
fn frames(fig: &mut FigApp, ctx: &egui::Context) {
    for _ in 0..2 {
        fig.before_input(ctx);
        ctx.run_ui(egui::RawInput::default(), |ui| fig.ui(ui)).textures_delta.clear();
    }
}

#[test]
fn plugins_are_kept_when_the_app_is_killed() {
    let dir = root("killed");
    let folder = plugin(&dir);
    let ctx = figcraft_ui_egui::framework::headless_context();
    let mut fig = start(&dir);
    assert!(fig.run("plugin.import", json!({"path": folder.to_string_lossy()})).is_some());
    frames(&mut fig, &ctx);
    // Killed: no quit, so nothing saves on the way out.
    drop(fig);
    let mut fig = start(&dir);
    assert_eq!(fig.session.prefs.plugins.iter().map(|p| p.manifest.id.as_str()).collect::<Vec<_>>(), [ID], "the plugin is still installed");
    assert!(fig.run("plugin.remove", json!({"id": ID})).is_some());
    frames(&mut fig, &ctx);
    drop(fig);
    assert!(start(&dir).session.prefs.plugins.is_empty(), "the removal was kept too");
    assert!(!dir.join("state.json.tmp").exists(), "no temporary file is left behind");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn preferences_are_readable_by_their_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let dir = root("private");
    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    // An older world-readable file and a leftover temporary one from a crash.
    for name in ["state.json", "state.json.tmp"] {
        std::fs::write(dir.join(name), "{}").unwrap();
        std::fs::set_permissions(dir.join(name), std::fs::Permissions::from_mode(0o644)).unwrap();
    }
    crate::services::write_prefs(&dir, &figcraft_engine::Prefs::default()).unwrap();
    assert_eq!(mode(&dir.join("state.json")), 0o600);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn quitting_keeps_the_preferences() {
    let dir = root("shutdown");
    let mut fig = start(&dir);
    fig.session.prefs.user_name = "Ada".into();
    crate::services::shutdown(&mut fig, Some(&dir), None);
    assert_eq!(start(&dir).session.prefs.user_name, "Ada", "the preferences were kept");
    let _ = std::fs::remove_dir_all(&dir);
}

/// #3029: two app windows open at once each keep the list they read at start. The one that quits
/// last keeps the other's new recent files, and doesn't bring back one it removed itself.
#[test]
fn a_second_window_quitting_keeps_the_first_ones_recent_files() {
    use crate::services::write_prefs;
    let dir = root("recents");
    // A window's session as it starts, without the interface: quitting only writes its preferences.
    let window = || {
        let mut s = Session::empty();
        s.prefs = Desktop::load_from(Some(dir.clone()), Arc::new(Mutex::new(None))).prefs.unwrap_or_default();
        s
    };
    let (old, new) = ("C:/designs/Old.figcraft".to_string(), "C:/designs/New.figcraft".to_string());
    write_prefs(&dir, &figcraft_engine::Prefs { recent_files: vec![old.clone()], ..Default::default() }).unwrap();

    let (mut a, mut b) = (window(), window());
    a.execute("file.openRecent", &json!({"remove": old})).unwrap();
    b.prefs.recent_files.insert(0, new.clone());
    write_prefs(&dir, &b.prefs).unwrap();
    write_prefs(&dir, &a.prefs).unwrap();
    assert_eq!(window().prefs.recent_files, [new], "the other window's file stays; the removed one stays gone");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Two app windows open at once: a template one saves is seen by the other's save of the same name
/// (which asks before replacing it, leaving the kept one as it was) and by its preferences save
/// (which never drops it), and a template without a name deleted in one stays deleted.
#[test]
fn every_window_saves_templates_against_the_ones_kept_now() {
    use crate::services::write_prefs;
    let dir = root("templates");
    write_prefs(&dir, &figcraft_engine::Prefs { board_templates: vec![json!("not a template")], ..Default::default() }).unwrap();
    let load = || Desktop::load_from(Some(dir.clone()), Arc::new(Mutex::new(None)));
    let kept = || load().prefs.unwrap_or_default().board_templates;
    // A window's session as it starts, with a sticky selected on a board.
    let window = || {
        let svc = load();
        let mut s = Session::new();
        s.prefs = svc.prefs.clone().unwrap_or_default();
        s.template_store = svc.template_store();
        s.execute("file.newBoard", &json!({})).unwrap();
        s.execute("board.sticky", &json!({"x": 0, "y": 0, "text": "One"})).unwrap();
        s.execute("select.all", &json!({})).unwrap();
        s
    };
    let (mut a, mut b) = (window(), window());
    assert_eq!(a.execute("board.saveTemplate", &json!({"name": "Standup"})).unwrap()["kept"], "preferences");
    assert!(b.execute("board.saveTemplate", &json!({"name": "standup"})).is_err(), "B asks before saving over A's");
    write_prefs(&dir, &b.prefs).unwrap();
    assert_eq!(kept(), a.prefs.board_templates, "A's stays, and B's older list doesn't drop it");

    b.execute("board.deleteTemplate", &json!({"name": "#1"})).unwrap();
    write_prefs(&dir, &a.prefs).unwrap();
    let left = kept();
    assert!(left.len() == 1 && left[0]["name"] == "Standup", "deleted for good, even after A's older list is saved: {left:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Preferences too large for the next start to read back aren't written: the last ones stay.
#[test]
fn preferences_too_large_to_read_back_leave_the_last_ones() {
    use crate::services::write_prefs;
    let dir = root("too-large");
    write_prefs(&dir, &figcraft_engine::Prefs { recent_files: vec!["C:/a.figcraft".into()], ..Default::default() }).unwrap();
    let pad = "x".repeat(65 << 20);
    let huge = figcraft_engine::Prefs { recent_files: vec![pad.clone()], ..Default::default() };
    assert!(write_prefs(&dir, &huge).is_err(), "refused, and said");
    let template = crate::services::change_templates(&dir, &mut |mut list| {
        list.push(json!({"name": "Huge", "pad": pad}));
        Ok(list)
    });
    assert!(template.is_err(), "a template that makes them too large is refused, and said");
    let kept = Desktop::load_from(Some(dir.clone()), Arc::new(Mutex::new(None))).prefs.expect("the last preferences still read");
    assert_eq!(kept.recent_files, ["C:/a.figcraft"]);
    assert!(kept.board_templates.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A template is saved where there are no preferences yet, but preferences that can't be read
/// (not JSON, or too large) are left byte for byte, and the save is refused, as is any other save of them.
#[test]
fn a_template_never_replaces_preferences_that_cant_be_read() {
    let add = |list: Vec<serde_json::Value>| [list, vec![json!({"name": "Standup"})]].concat();
    let fresh = root("templates-fresh");
    let saved = crate::services::change_templates(&fresh, &mut |list| Ok(add(list))).expect("saved without preferences");
    assert_eq!(saved.len(), 1);
    let kept = Desktop::load_from(Some(fresh.clone()), Arc::new(Mutex::new(None))).prefs.expect("they read back");
    assert_eq!(kept.board_templates.len(), 1);

    let broken = root("templates-unreadable");
    let state = broken.join("state.json");
    std::fs::write(&state, b"{\"prefs\": {\"recent_files\": [").unwrap();
    for case in ["not JSON", "too large"] {
        if case == "too large" {
            std::fs::OpenOptions::new().write(true).open(&state).unwrap().set_len((64 << 20) + 1).unwrap();
        }
        let before = std::fs::read(&state).unwrap();
        assert!(crate::services::change_templates(&broken, &mut |list| Ok(add(list))).is_err(), "{case}: refused, and said");
        // Nor do the window's next preferences save (as on quitting).
        assert!(crate::services::write_prefs(&broken, &figcraft_engine::Prefs::default()).is_err(), "{case}: the save is refused too");
        assert!(std::fs::read(&state).unwrap() == before, "{case}: the file is left as it was");
    }
    let _ = std::fs::remove_dir_all(&fresh);
    let _ = std::fs::remove_dir_all(&broken);
}

/// A save that can't take the lock (here a folder stands where the lock file goes) can't know it
/// read the latest preferences, nor that nobody writes while it does: it writes nothing.
#[test]
fn a_save_without_the_lock_writes_nothing() {
    use crate::services::write_prefs;
    let dir = root("unlocked");
    let kept = || Desktop::load_from(Some(dir.clone()), Arc::new(Mutex::new(None))).prefs.unwrap_or_default();
    std::fs::create_dir_all(dir.join("state.json.lock")).unwrap();
    let mut prefs = kept();
    prefs.user_name = "Ada".into();
    prefs.recent_files = vec!["C:/designs/Poster.figcraft".into()];
    let why = write_prefs(&dir, &prefs).unwrap_err();
    assert!(why.contains("lock"), "{why}");
    assert_ne!(kept().user_name, "Ada", "no name without the lock");
    assert!(kept().recent_files.is_empty(), "nor anything else");

    std::fs::remove_dir(dir.join("state.json.lock")).unwrap();
    write_prefs(&dir, &prefs).unwrap();
    assert_eq!(kept().user_name, "Ada", "with the lock the name is saved");
    let _ = std::fs::remove_dir_all(&dir);
}

/// What an earlier version kept for online files, servers and agents stays in the preferences file as
/// it was, through this version's reads and saves.
#[test]
fn settings_of_an_earlier_version_are_saved_back_untouched() {
    let dir = root("earlier");
    let theirs = json!({"user_name": "Ada", "publish_server": "wss://share.example/", "online_files": [{"file": "f1", "owner": "secret"}], "connectAgents": true});
    std::fs::write(dir.join("state.json"), json!({"prefs": theirs}).to_string()).unwrap();
    let mut prefs = Desktop::load_from(Some(dir.clone()), Arc::new(Mutex::new(None))).prefs.unwrap();
    prefs.user_name = "Lin".into();
    crate::services::write_prefs(&dir, &prefs).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("state.json")).unwrap()).unwrap();
    assert_eq!(saved["prefs"]["user_name"], "Lin");
    for key in ["publish_server", "online_files", "connectAgents"] {
        assert_eq!(saved["prefs"][key], theirs[key], "{key}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// #1290: the Linux portal opens every dialog where it likes, so the app keeps the folder itself.
#[test]
fn the_next_dialog_starts_in_the_folder_of_the_last_pick() {
    use crate::services::{folder_to_remember, remembering, start_folder};
    use std::path::PathBuf;
    let dir = root("last-folder");
    let file = dir.join("Poster.figcraft");
    assert_eq!(folder_to_remember(&file, false), Some(dir.clone()), "a file: its folder");
    assert_eq!(folder_to_remember(&dir, true), Some(dir.clone()), "a folder pick: the folder itself");
    assert_eq!(folder_to_remember(std::path::Path::new("Poster.figcraft"), false), None, "a bare name has no folder");

    let last = Arc::new(Mutex::new(None::<PathBuf>));
    let mut pick = remembering(last.clone(), Box::pin(std::future::ready(Some(file.clone()))), false);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    assert_eq!(pick.as_mut().poll(&mut cx), std::task::Poll::Ready(Some(file)));
    assert_eq!(*last.lock().unwrap(), Some(dir.clone()), "a pick is remembered");
    let mut cancelled = remembering(last.clone(), Box::pin(std::future::ready(None)), false);
    assert_eq!(cancelled.as_mut().poll(&mut cx), std::task::Poll::Ready(None));
    assert_eq!(*last.lock().unwrap(), Some(dir.clone()), "a cancelled dialog keeps the folder");

    assert_eq!(start_folder(Some(dir.clone())), Some(dir.clone()));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(start_folder(Some(dir)), None, "a folder deleted since: the system's own");
}
