//! What an earlier version of FigCraft kept for its online features stays where it is: its saved
//! preferences come back out as they went in, its plugins that need the network are named but never
//! run, and a file that enables a library on a server opens with what it already holds.

use serde_json::{Value, json};

use crate::components::tests::ex;
use crate::plugins_tests::{b64, manifest};
use crate::{Prefs, Session};

/// The settings of online features an earlier version saves, secrets included.
fn removed_settings() -> Value {
    json!({
        "publish_server": "wss://share.example/",
        "online_files": [{"id": "f1", "name": "Shared", "server": "wss://share.example/", "owner": "OwnerSecretOwnerSecret00", "edit": "E", "view": "V"}],
        "plugin_rater": "0123456789abcdef0123456789abcdef",
        "plugin_directory": "wss://plugins.example/",
        "team_libraries": ["wss://share.example/?file=f2&token=t"],
        "invite_links": true,
        "follow_spotlight": false,
        "kept_ports": [{"file": "f1", "port": 47900}],
        "agents": {"allow_agent_control": true, "control_port": 7979, "read_root": "/in", "write_root": "/out", "when_app_closed": "headless"},
        "agent_servers": ["wss://share.example/"],
        "connect_agents": true,
        "connect_agents_at": 1_700_000_000_000_u64,
    })
}

#[test]
fn settings_of_removed_features_are_saved_back_as_they_were_read() {
    let mut saved = json!({"theme": "dark", "user_name": "Ada", "nudge_big": 20.0});
    for (key, value) in removed_settings().as_object().unwrap() {
        saved[key] = value.clone();
    }
    let mut prefs: Prefs = serde_json::from_value(saved).unwrap();
    assert_eq!((prefs.theme.as_str(), prefs.user_name.as_str(), prefs.nudge_big), ("dark", "Ada", 20.0));
    let removed = removed_settings();
    assert_eq!(
        prefs.other.keys().collect::<Vec<_>>(),
        removed.as_object().unwrap().keys().collect::<Vec<_>>(),
        "only what this version doesn't have"
    );
    // Changed and saved as text, with no key written twice, and read again.
    prefs.theme = "light".into();
    let text = serde_json::to_string(&prefs).unwrap();
    for key in ["theme", "user_name", "nudge_big", "publish_server", "online_files", "agents"] {
        assert_eq!(text.matches(&format!("\"{key}\":")).count(), 1, "{key}");
    }
    let out: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(out["theme"], "light");
    for (key, value) in removed.as_object().unwrap() {
        assert_eq!(&out[key], value, "{key}");
    }
    assert_eq!(serde_json::from_value::<Prefs>(out).unwrap().other, prefs.other);
    // Fresh preferences have none of them.
    assert!(Prefs::default().other.is_empty());
}

#[test]
fn a_plugin_that_needs_the_network_is_listed_but_neither_run_nor_imported() {
    let dir = std::env::temp_dir().join(format!("figcraft-offline-plugin-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut asks = manifest("org.test.fetch", "write", &[]);
    asks["api"] = json!(12);
    asks["permissions"]["network"] = json!({"allowedDomains": ["cat.example.org"], "methods": ["GET"]});
    let mut team = manifest("org.test.team", "write", &[]);
    team["api"] = json!(12);
    team["permissions"]["teamLibraries"] = json!(["wss://share.example/"]);
    let file = dir.join("figcraft-plugin.json");
    std::fs::write(&file, asks.to_string()).unwrap();
    let path = file.to_string_lossy().into_owned();

    // Installed by an earlier version: the preferences read, with their other settings.
    let mut s = Session::new();
    s.prefs =
        serde_json::from_value(json!({"theme": "dark", "plugins": [{"manifest": asks, "path": path}, {"manifest": team, "path": path}]})).unwrap();
    assert_eq!((s.prefs.theme.as_str(), s.prefs.plugins.len()), ("dark", 2));
    assert_eq!(ex(&mut s, "plugin.list", json!({}))["plugins"].as_array().map(Vec::len), Some(2));
    let kept = serde_json::to_value(&s.prefs).unwrap();
    assert_eq!(kept["plugins"][0]["manifest"]["permissions"]["network"], asks["permissions"]["network"], "kept as it asked");
    for id in ["org.test.fetch", "org.test.team"] {
        let e = s.execute("plugin.run", &json!({"id": id})).unwrap_err().to_string();
        assert!(e.contains("works offline"), "{id}: {e}");
    }
    // Importing it again, from its file or as given, is refused with the same reason.
    let imports = [json!({"path": path}), json!({"path": path, "check": true}), json!({"manifest": team, "wasm": b64(b"\0asm")})];
    for p in imports {
        let e = s.execute("plugin.import", &p).unwrap_err().to_string();
        assert!(e.contains("works offline"), "{p}: {e}");
    }
    // It can still be removed.
    ex(&mut s, "plugin.remove", json!({"id": "org.test.fetch"}));
    assert_eq!(s.prefs.plugins.len(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_file_with_a_library_on_a_server_opens_with_what_it_holds() {
    const LINK: &str = "figcraft://join?host=127.0.0.1:9&file=f1&token=0123456789abcdef";
    let path = std::env::temp_dir().join(format!("figcraft-offline-library-{}.figcraft", std::process::id())).to_string_lossy().into_owned();
    let mut s = Session::new();
    ex(&mut s, "shape.rectangle", json!({"x": 0, "y": 0, "width": 40, "height": 40}));
    let link = figcraft_doc::LibraryLink { id: "team".into(), name: "Team kit".into(), path: LINK.into(), version: 3, ..Default::default() };
    s.doc_mut().unwrap().libraries_mut().enabled.push(link);
    ex(&mut s, "file.saveAs", json!({"path": path}));

    let mut s = Session::empty();
    ex(&mut s, "file.open", json!({"path": path}));
    assert_eq!(s.doc().unwrap().libraries.enabled[0].path, LINK, "the file keeps its library");
    let listed = ex(&mut s, "library.list", json!({}));
    let entry = &listed["libraries"][0];
    assert_eq!((entry["name"].as_str(), entry["server"].as_bool()), (Some("Team kit"), Some(true)));
    assert!(entry["error"].as_str().is_some_and(|e| e.contains(crate::library_link::ON_A_SERVER)), "{listed}");
    assert!(s.libraries.cached(LINK).is_none_or(|r| r.is_err()), "nothing was loaded");
    assert!(s.execute("library.place", &json!({"library": "team", "component": "Button"})).is_err());
    // Editing and saving go on.
    ex(&mut s, "shape.rectangle", json!({"x": 100, "y": 0, "width": 40, "height": 40}));
    ex(&mut s, "file.save", json!({}));
    let _ = std::fs::remove_file(path);
}
