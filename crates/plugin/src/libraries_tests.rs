//! `permissions.libraries` (#2752): a plugin may name only `.figcraft` files of its own assets, from
//! API 8 and with write access.

use serde_json::{Value, json};

use crate::Manifest;

fn manifest(api: u32, access: &str, libraries: Value) -> Value {
    json!({"id": "org.example.kit", "name": "Kit", "version": "1.0.0", "main": "kit.wasm", "api": api,
           "permissions": {"access": access, "libraries": libraries}})
}

fn refusal(m: Value) -> String {
    Manifest::from_value(&m).expect_err("refused")
}

#[test]
fn only_plain_figcraft_names_from_api_8_with_write_access() {
    let m = Manifest::from_value(&manifest(8, "write", json!(["Icons.figcraft", "ui-kit.FIGCRAFT"]))).unwrap();
    assert_eq!(m.permissions.libraries, ["Icons.figcraft", "ui-kit.FIGCRAFT"]);
    assert!(refusal(manifest(7, "write", json!(["Icons.figcraft"]))).contains("API 8"));
    assert!(refusal(manifest(8, "read", json!(["Icons.figcraft"]))).contains("write"));
    for name in ["../Icons.figcraft", "assets/Icons.figcraft", r"C:\Icons.figcraft", "/tmp/Icons.figcraft", "Icons.fig", "notes.txt", ""] {
        assert!(refusal(manifest(8, "write", json!([name]))).contains("permissions.libraries"), "{name}");
    }
    assert!(refusal(manifest(8, "write", json!(["a.figcraft", "a.figcraft"]))).contains("twice"));
    let many: Vec<String> = (0..=crate::manifest::MAX_LIBRARIES).map(|i| format!("l{i}.figcraft")).collect();
    assert!(refusal(manifest(8, "write", json!(many))).contains("more than"));
}
