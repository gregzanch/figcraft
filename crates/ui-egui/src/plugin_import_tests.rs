//! Importing a development plugin: picking its manifest installs it, unless it asks for the network
//! or for a library on a server, which this version gives no plugin.

use figcraft_engine::Session;
use serde_json::json;

use crate::layers_drag_tests::Ui;
use crate::test_view::shows;

/// A plugin folder in the temp folder whose manifest has `permissions`; its manifest's path.
fn folder(tag: &str, permissions: serde_json::Value) -> String {
    let dir = std::env::temp_dir().join(format!("figcraft-import-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let wasm =
        wat::parse_str(r#"(module (memory (export "memory") 1) (func (export "figcraft_run") (param i32) (result i32) i32.const 0))"#).unwrap();
    std::fs::write(dir.join("p.wasm"), wasm).unwrap();
    let manifest =
        json!({"id": format!("org.test.{tag}"), "name": "Catalogue", "version": "1.0.0", "main": "p.wasm", "api": 9, "permissions": permissions});
    let path = dir.join("figcraft-plugin.json");
    std::fs::write(&path, manifest.to_string()).unwrap();
    path.to_string_lossy().into_owned()
}

#[test]
fn a_plugin_that_works_offline_is_imported_at_once() {
    let mut u = Ui::new(Session::new());
    let path = folder("plain", json!({"access": "read"}));
    crate::plugins_ui::picked(&mut u.app, &path);
    assert_eq!(u.app.session.prefs.plugins.len(), 1);
    assert_eq!(u.app.ui.toast.as_ref().map(|t| t.0.as_str()), Some("Imported Catalogue"));
    let _ = std::fs::remove_dir_all(std::path::Path::new(&path).parent().unwrap());
}

#[test]
fn a_plugin_that_asks_for_the_network_or_a_server_library_is_refused_with_the_reason() {
    for (tag, asks) in [
        ("web", json!({"network": {"allowedDomains": ["catalogue.example.org"]}})),
        ("team", json!({"access": "write", "teamLibraries": ["figcraft://join?host=design.example.org:47900&file=f1&token=0123456789abcdef"]})),
    ] {
        let mut u = Ui::new(Session::new());
        let path = folder(tag, asks);
        crate::plugins_ui::picked(&mut u.app, &path);
        assert!(u.app.session.prefs.plugins.is_empty(), "{tag}: nothing is installed");
        let said = u.app.ui.toast.as_ref().map(|t| t.0.clone()).unwrap_or_default();
        assert!(said.contains("works offline"), "{tag}: {said}");
        let _ = std::fs::remove_dir_all(std::path::Path::new(&path).parent().unwrap());
    }
}

/// One an earlier version installed, which asks for the network, stays listed, saying why it can't
/// run.
#[test]
fn the_plugins_window_says_why_a_plugin_from_before_cannot_run() {
    let mut u = Ui::new(Session::new());
    u.ctx.enable_accesskit();
    let manifest = json!({"id": "org.test.old", "name": "Old one", "version": "1.0.0", "main": "p.wasm", "api": 9,
                          "permissions": {"network": {"allowedDomains": ["catalogue.example.org"]}}});
    u.app.session.prefs.plugins = serde_json::from_value(json!([{"manifest": manifest, "path": "/gone/figcraft-plugin.json"}])).unwrap();
    u.app.ui.plugins_window = true;
    u.frame(vec![]);
    assert!(shows(&mut u, "Old one"));
    assert!(shows(&mut u, "It can't run"), "and why");
}
