//! Where MCP tool calls end up: a method call answered by an in-process engine session
//! ([`crate::Headless`]).

use base64::Engine as _;
use serde_json::{Value, json};

/// Something that answers the methods the tools reduce to (`engine.execute`, `engine.commands`,
/// `document.inspect`, `node.get`, `events.poll`, `ui.pointer`, `ui.key`, `ui.type`, `ui.render`,
/// `ui.inspect`).
pub trait Backend {
    /// Call one method. `Ok` carries the `result`, `Err` the error message.
    fn call(&mut self, method: &str, params: Value) -> Result<Value, String>;

    /// Short human description ("headless").
    fn describe(&self) -> String;

    /// PNG bytes of the document: `ids` (in page coordinates, their union) or, when empty, the
    /// current page's content. The default goes through `ui.render`, the PNG coming back as data.
    fn render_png(&mut self, ids: &[u64], scale: f64) -> Result<Vec<u8>, String> {
        let mut params = json!({"scale": scale});
        if !ids.is_empty() {
            params["ids"] = json!(ids);
        } else {
            // `ui.render` without ids exports the selection; pass the page's children instead.
            let kids = page_children(self)?;
            if kids.is_empty() {
                return Err("the current page is empty: nothing to render".into());
            }
            params["ids"] = json!(kids);
        }
        decode_data(&self.call("ui.render", params)?)
    }

    /// PNG bytes of what the user would see: the page around its content, fitted.
    fn screenshot_png(&mut self) -> Result<Vec<u8>, String> {
        decode_data(&self.call("ui.screenshot", json!({}))?)
    }

    /// The folders files may be opened from and saved to (`agent_folders`): `{read_folder,
    /// write_folder, confined}`, as the request is confined.
    fn agent_folders(&mut self) -> Result<Value, String> {
        Ok(figcraft_engine::file_access::folders_answer(figcraft_engine::file_access::current().as_deref()))
    }
}

/// The ids of the current page's top-level layers.
pub fn page_children<B: Backend + ?Sized>(b: &mut B) -> Result<Vec<u64>, String> {
    let doc = b.call("document.inspect", json!({"depth": 1}))?;
    let current = doc.get("currentPage").cloned().unwrap_or(Value::Null);
    let pages = doc.get("pages").and_then(Value::as_array).cloned().unwrap_or_default();
    let page = pages.iter().find(|p| p.get("id") == Some(&current)).or_else(|| pages.first());
    Ok(page
        .and_then(|p| p.get("children"))
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|c| c.get("id").and_then(Value::as_u64)).collect())
        .unwrap_or_default())
}

/// Decode a `data` field (base64, optionally a data: URL) from an export result.
pub fn decode_data(v: &Value) -> Result<Vec<u8>, String> {
    let d = v.get("data").and_then(Value::as_str).ok_or("the export returned no data")?;
    let d = d.split_once(',').map(|(_, b)| b).unwrap_or(d);
    base64::engine::general_purpose::STANDARD.decode(d.trim()).map_err(|e| format!("bad base64: {e}"))
}
