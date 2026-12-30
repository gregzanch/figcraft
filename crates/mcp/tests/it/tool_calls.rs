//! Tool calls against the headless server: what an agent does with a file, end to end.

use figcraft_mcp::Server;
use serde_json::{Value, json};

fn call(s: &mut Server, tool: &str, args: Value) -> Value {
    let line = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}}).to_string();
    let r: Value = serde_json::from_str(&s.handle_line(&line).unwrap()).unwrap();
    r["result"].clone()
}

#[test]
fn a_layer_is_made_looked_at_exported_and_deleted() {
    let mut s = Server::headless();
    let r = call(&mut s, "create_node", json!({"type": "frame", "width": 64, "height": 32, "props": {"fill": "#FF0000"}}));
    assert_eq!(r["isError"], false, "{r}");
    let created: Value = serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap();
    let id = created["id"].clone();
    let shot = call(&mut s, "screenshot", json!({}));
    assert_eq!(shot["content"][0]["type"], "image", "{shot}");
    let shot = call(&mut s, "screenshot", json!({"ids": [id], "scale": 2}));
    assert_eq!(shot["isError"], false, "{shot}");
    let e = call(&mut s, "export", json!({"ids": [id]}));
    assert_eq!(e["content"][0]["mimeType"], "image/png");
    assert!(call(&mut s, "key", json!({"key": "Delete"}))["isError"] == false);
    let doc = call(&mut s, "inspect_document", json!({}));
    assert!(!doc["content"][0]["text"].as_str().unwrap().contains("\"Frame"));
    let err = call(&mut s, "run_command", json!({"command": "nope"}));
    assert_eq!(err["isError"], true);
}

/// A command guessed for what a tool does names that tool, which does it (#3930).
#[test]
fn a_guessed_command_names_the_tool_meant() {
    let mut s = Server::headless();
    let err = call(&mut s, "run_command", json!({"command": "doc.inspect"}));
    assert_eq!(err["isError"], true, "{err}");
    assert!(err["content"][0]["text"].as_str().unwrap().contains("`inspect_document`"), "{err}");
    let doc = call(&mut s, "inspect_document", json!({}));
    assert_eq!(doc["isError"], false, "{doc}");
    // A command unlike any tool gets no tool named.
    let err = call(&mut s, "run_command", json!({"command": "zzz.qqqqqq"}));
    assert!(!err["content"][0]["text"].as_str().unwrap().contains("tool"), "{err}");
}

#[test]
fn inspection_takes_the_compact_options() {
    let mut s = Server::headless();
    let created = call(&mut s, "create_node", json!({"type": "text", "text": "界".repeat(121), "name": "Title"}));
    let id = serde_json::from_str::<Value>(created["content"][0]["text"].as_str().unwrap()).unwrap()["id"].clone();
    let r = call(&mut s, "get_node", json!({"id": id, "outline": true}));
    assert_eq!(r["isError"], false, "{r}");
    let outline: Value = serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(outline["characters"], format!("{}...", "界".repeat(120)));
    assert_eq!(outline["visible"], true);
    assert!(outline.get("fontSize").is_none());
    let r = call(&mut s, "inspect_document", json!({"fields": [], "outline": false}));
    assert_eq!(r["isError"], false, "{r}");
    let compact: Value = serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(compact["pages"][0]["children"][0], json!({"id": id}));
    assert!(compact["pages"][0].get("name").is_none());
}

#[test]
fn a_deeply_nested_document_is_listed() {
    let mut s = Server::headless();
    let text = |r: &Value| -> Value { serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap() };
    let mut parent = text(&call(&mut s, "create_node", json!({"type": "frame", "width": 600, "height": 400})))["id"].clone();
    for _ in 1..100 {
        parent = text(&call(&mut s, "create_node", json!({"type": "frame", "width": 600, "height": 400, "parent": parent})))["id"].clone();
    }
    let args = json!({"command": "node.create", "params": {"type": "document", "markdown": "Deep rules", "parent": parent}});
    let deep = text(&call(&mut s, "run_command", args))["id"].clone();
    let all = call(&mut s, "design_documents", json!({}));
    assert_eq!(all["isError"], false, "{all}");
    let all = text(&all);
    assert_eq!((all["documents"][0]["id"].clone(), all["documents"][0]["markdown"].clone()), (deep, json!("Deep rules")), "{all}");
}

#[test]
fn a_tool_call_naming_its_document_edits_that_file_and_not_the_one_in_front() {
    let mut s = Server::headless();
    let text = |r: &Value| -> Value { serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap() };
    let back = text(&call(&mut s, "inspect_document", json!({"depth": 0})))["id"].clone();
    assert!(back.is_u64(), "inspect_document names the file: {back}");
    assert_eq!(call(&mut s, "run_command", json!({"command": "file.new", "params": {"name": "Front"}}))["isError"], false);
    let r = call(&mut s, "create_node", json!({"type": "rectangle", "document": back}));
    assert_eq!(r["isError"], false, "{r}");
    let list = text(&call(&mut s, "run_command", json!({"command": "doc.list"})));
    assert_eq!((list[0]["id"].clone(), list[0]["active"].clone(), list[1]["active"].clone()), (back.clone(), json!(false), json!(true)));
    let front = text(&call(&mut s, "inspect_document", json!({"depth": 1})));
    assert_eq!((front["name"].as_str(), front["pages"][0]["children"].as_array().map_or(0, Vec::len)), (Some("Front"), 0));
    let behind = text(&call(&mut s, "inspect_document", json!({"depth": 1, "document": back})));
    assert_eq!(behind["pages"][0]["children"].as_array().map_or(0, Vec::len), 1, "{behind}");
    let e = call(&mut s, "inspect_document", json!({"document": 999_999}));
    assert_eq!(e["isError"], true);
    assert_eq!(call(&mut s, "pointer", json!({"x": 0, "y": 0, "document": back}))["isError"], true, "pointer takes no `document`");
}
