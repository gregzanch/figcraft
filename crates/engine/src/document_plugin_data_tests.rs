//! Data plugins keep on the document (`document.pluginData`, `document.setPluginData`): written,
//! read and removed as one undo step each, kept apart per plugin (a plugin reaches only its own,
//! and a read-only one may only read), saved in the file, refused on a
//! read-only document, and bounded.

use serde_json::{Value, json};

use crate::change_tests::base;
use crate::components::tests::ex;
use crate::plugins_tests::{OnRefusal, install, manifest, run_err, script, undo_len};
use crate::{EngineError, Session};

const A: &str = "org.test.a";

fn set(s: &mut Session, plugin: &str, key: &str, value: Value) -> Result<Value, EngineError> {
    s.execute("document.setPluginData", &json!({"plugin": plugin, "key": key, "value": value}))
}

fn data(s: &mut Session, plugin: &str) -> Value {
    ex(s, "document.pluginData", json!({"plugin": plugin}))["data"].clone()
}

#[test]
fn writes_read_back_remove_and_undo_one_step_each() {
    let mut s = Session::new();
    assert_eq!(data(&mut s, A), json!({}), "nothing kept yet");
    let undo = undo_len(&s);
    set(&mut s, A, "k", json!("v1")).unwrap();
    set(&mut s, A, "other", json!("{\"n\":1}")).unwrap();
    assert_eq!(data(&mut s, A), json!({"k": "v1", "other": "{\"n\":1}"}));
    assert_eq!(ex(&mut s, "document.pluginData", json!({"plugin": A, "key": "k"}))["value"], "v1");
    assert_eq!(ex(&mut s, "document.pluginData", json!({"plugin": A, "key": "gone"}))["value"], Value::Null);
    assert_eq!(undo_len(&s), undo + 2, "one undo step per write");
    // The same value again and removing a key that isn't there change nothing.
    set(&mut s, A, "k", json!("v1")).unwrap();
    set(&mut s, A, "gone", Value::Null).unwrap();
    assert_eq!(undo_len(&s), undo + 2);
    set(&mut s, A, "k", Value::Null).unwrap();
    set(&mut s, A, "other", Value::Null).unwrap();
    assert!(s.doc().unwrap().plugin_data.is_empty(), "a plugin without keys leaves nothing behind");
    ex(&mut s, "edit.undo", json!({}));
    assert_eq!(data(&mut s, A), json!({"other": "{\"n\":1}"}), "undo brings the removed key back");
    ex(&mut s, "edit.undo", json!({}));
    ex(&mut s, "edit.undo", json!({}));
    assert_eq!(data(&mut s, A), json!({"k": "v1"}), "undo takes the write back");
}

#[test]
fn junk_and_data_past_the_limits_are_refused() {
    let mut s = Session::new();
    let big = "x".repeat(figcraft_doc::plugin_store::MAX_PLUGIN_VALUE);
    for i in 0..3 {
        set(&mut s, A, &format!("k{i}"), json!(big)).unwrap();
    }
    let before = s.doc().unwrap().clone();
    let refusals = [
        json!({"plugin": A, "key": "", "value": "v"}),
        json!({"plugin": A, "key": "k".repeat(129), "value": "v"}),
        json!({"plugin": A, "key": "a\nb", "value": "v"}),
        json!({"plugin": "", "key": "k", "value": "v"}),
        json!({"plugin": A, "key": "k", "value": 5}),
        json!({"plugin": A, "key": "k"}),
        json!({"plugin": A, "key": 7, "value": "v"}),
        json!({"key": "k", "value": "v"}),
        json!({"plugin": A, "key": "k", "value": format!("{big}x")}),
        // Removing a key that isn't there is still checked.
        json!({"plugin": A, "key": "", "value": null}),
        json!({"plugin": A, "key": "k".repeat(129), "value": null}),
        json!({"plugin": A, "key": "a\u{7}", "value": null}),
        json!({"plugin": "", "key": "k", "value": null}),
        // A fourth full value passes what one plugin may keep.
        json!({"plugin": A, "key": "k3", "value": big}),
    ];
    for p in refusals {
        assert!(s.execute("document.setPluginData", &p).is_err(), "refused: key {}", p["key"]);
    }
    assert!(*s.doc().unwrap() == before, "nothing changed");
    // Another plugin still has its own room.
    set(&mut s, "org.test.b", "k", json!(big)).unwrap();
}

#[test]
fn plugins_reach_only_their_own_data_and_read_only_ones_only_read() {
    let mut s = Session::new();
    let write = |v: &str| ("document.setPluginData", json!({"key": "k", "value": v}));
    install(&mut s, manifest(A, "write", &[]), &script(&[write("from a")], OnRefusal::Fail, ""));
    install(&mut s, manifest("org.test.b", "write", &[]), &script(&[write("from b")], OnRefusal::Fail, ""));
    ex(&mut s, "plugin.run", json!({"id": A}));
    ex(&mut s, "plugin.run", json!({"id": "org.test.b"}));
    assert_eq!(data(&mut s, A), json!({"k": "from a"}));
    assert_eq!(data(&mut s, "org.test.b"), json!({"k": "from b"}), "the same key, kept apart");
    // Naming another plugin's data is refused, for reading and writing.
    for cmd in ["document.pluginData", "document.setPluginData"] {
        let call = (cmd, json!({"plugin": A, "key": "k", "value": "stolen"}));
        install(&mut s, manifest("org.test.thief", "write", &[]), &script(&[call], OnRefusal::Fail, ""));
        assert!(run_err(&mut s, "org.test.thief").contains("its own document data"), "{cmd}");
    }
    assert_eq!(data(&mut s, A), json!({"k": "from a"}));
    // A read-only plugin reads its data but can't write it.
    let read = ("document.pluginData", json!({"key": "k"}));
    install(&mut s, manifest("org.test.reader", "read", &[]), &script(std::slice::from_ref(&read), OnRefusal::Fail, ""));
    ex(&mut s, "plugin.run", json!({"id": "org.test.reader"}));
    install(&mut s, manifest("org.test.reader", "read", &[]), &script(&[read, write("x")], OnRefusal::Fail, ""));
    assert!(run_err(&mut s, "org.test.reader").contains("may only read"));
    assert_eq!(data(&mut s, "org.test.reader"), json!({}));
}

#[test]
fn the_data_is_saved_with_the_file_and_opens_again() {
    let dir = std::env::temp_dir().join(format!("figcraft-doc-plugin-data-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (path, plain) = (dir.join("kept.figcraft"), dir.join("plain.figcraft"));
    let mut s = Session::new();
    ex(&mut s, "file.save", json!({"path": plain}));
    set(&mut s, A, "k", json!("v")).unwrap();
    set(&mut s, "org.test.b", "k", json!("w")).unwrap();
    ex(&mut s, "file.save", json!({"path": path}));
    let mut t = Session::empty();
    ex(&mut t, "file.open", json!({"path": path}));
    assert_eq!((data(&mut t, A), data(&mut t, "org.test.b")), (json!({"k": "v"}), json!({"k": "w"})));
    // A file without any opens with none.
    ex(&mut t, "file.open", json!({"path": plain}));
    assert!(t.doc().unwrap().plugin_data.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn replacing_keys_near_the_limit_in_one_step_fits() {
    let mut s = Session::with_document(base());
    let big = "x".repeat(figcraft_doc::plugin_store::MAX_PLUGIN_VALUE);
    for k in ["k0", "k1", "k2"] {
        set(&mut s, A, k, json!(big)).unwrap();
    }
    // One step frees a key and fills another: the end fits, though adding first wouldn't.
    let w = |k: &str, v: Value| json!({"command": "document.setPluginData", "params": {"plugin": A, "key": k, "value": v}});
    let batch = json!({"commands": [w("k0", Value::Null), w("k1", json!("small")), w("k3", json!(big)), w("k4", json!(big))]});
    ex(&mut s, "command.batch", batch);
    let keys = |s: &mut Session| data(s, A).as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    assert_eq!(keys(&mut s), ["k1", "k2", "k3", "k4"], "the whole step");
}

#[test]
fn a_read_only_document_refuses_writes_and_still_reads() {
    let mut s = Session::new();
    set(&mut s, A, "k", json!("v")).unwrap();
    ex(&mut s, "file.saveVersion", json!({"name": "Shared"}));
    ex(&mut s, "version.preview", json!({"index": 0}));
    assert_eq!(data(&mut s, A), json!({"k": "v"}));
    match set(&mut s, A, "k", json!("w")) {
        Err(EngineError::Disabled(_, why)) => assert_eq!(why, crate::PREVIEW_READ_ONLY),
        other => panic!("expected a refusal, got {other:?}"),
    }
    assert_eq!(data(&mut s, A), json!({"k": "v"}));
}
