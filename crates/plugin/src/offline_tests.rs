//! Plugins get no network: a manifest that asks for it is refused with why, and a module that imports
//! the web request function doesn't load.

use serde_json::{Value, json};

use crate::{Limits, Manifest, check_module};

fn manifest(permissions: Value) -> Result<Manifest, String> {
    Manifest::from_value(&json!({"id": "org.example.net", "name": "Net", "main": "net.wasm", "api": 12, "permissions": permissions}))
}

#[test]
fn a_manifest_asking_for_the_network_is_refused() {
    let why = manifest(json!({"network": {"allowedDomains": ["cat.example.org"]}})).unwrap_err();
    assert!(why.contains("permissions.network") && why.contains("offline"), "{why}");
    let why = manifest(json!({"access": "write", "teamLibraries": ["127.0.0.1:7878"]})).unwrap_err();
    assert!(why.contains("permissions.teamLibraries") && why.contains("offline"), "{why}");
    for none in [json!({}), json!({"network": null}), json!({"teamLibraries": []})] {
        assert!(manifest(none.clone()).is_ok(), "{none} asks for nothing");
    }
}

/// The preferences of an earlier version may hold such a plugin: it still reads, so the other
/// settings do too, and keeps what it asked for when they are saved again.
#[test]
fn an_installed_one_still_reads_from_the_preferences() {
    let saved = json!({"id": "org.example.net", "name": "Net", "main": "net.wasm", "api": 9,
                       "permissions": {"network": {"allowedDomains": ["cat.example.org"], "methods": ["GET"]}}});
    let m: Manifest = serde_json::from_value(saved.clone()).unwrap();
    assert!(m.permissions.offline_refusal().is_some());
    assert_eq!(serde_json::to_value(&m).unwrap()["permissions"]["network"], saved["permissions"]["network"]);
}

#[test]
fn a_module_importing_the_web_request_function_does_not_load() {
    let wasm = wat::parse_str(
        r#"(module (import "figcraft" "http_request" (func (param i32 i32) (result i32)))
                   (memory (export "memory") 1)
                   (func (export "figcraft_run") (param i32) (result i32) i32.const 0))"#,
    )
    .unwrap();
    let why = check_module(&wasm, &Limits::default()).unwrap_err().to_string();
    assert!(why.contains("http_request"), "{why}");
}
