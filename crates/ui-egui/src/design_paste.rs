//! Design layers pasted from the clipboard. Pictures the copy names but doesn't carry aren't
//! downloaded: the paste says which layers miss theirs.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

use crate::{
    FigApp,
    i18n::{tr, trf, trn},
};

#[cfg(not(target_arch = "wasm32"))]
mod appearances;
#[cfg(not(target_arch = "wasm32"))]
mod desktop;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use desktop::{State, poll, preferences};

/// Paste the design layers in `bytes`, copied from the file whose key is `file`, at `at`.
pub fn paste(app: &mut FigApp, bytes: Vec<u8>, file: Option<String>, text: String, at: Option<(f64, f64)>) {
    let mut params = json!({"data": STANDARD.encode(&bytes)});
    if let Some(file) = &file {
        params["fileKey"] = json!(file);
    }
    if let Some((x, y)) = at {
        params["x"] = json!(x);
        params["y"] = json!(y);
    }
    #[cfg(not(target_arch = "wasm32"))]
    desktop::start(app, app.services.design_image_dir(), bytes, params, text);
    #[cfg(target_arch = "wasm32")]
    finish(app, params, text, None);
}

fn finish(app: &mut FigApp, params: Value, text: String, issue: Option<&str>) {
    let Some(r) = app.run_user("edit.pasteDesignLayers", params) else { return };
    app.ui.last_copy = Some(text);
    app.ui.last_copy_generation = app.session.clipboard.layers_generation;
    let missing: Vec<_> = r["missingImages"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if !missing.is_empty() {
        let mut note = trf("Pasted design layers; the clipboard didn't carry the images of: {layers}", &[("layers", &missing.join(", "))]);
        if let Some(issue) = issue {
            let why = tr(issue);
            note.push(' ');
            note.push_str(why);
            if let Some(report) = &mut app.ui.import_report {
                report.notes.push(issue.to_owned());
                report.shown.push(why.to_string());
                report.note_count += 1;
            }
        }
        app.toast(note);
    } else if let Some(n) = r["warnings"].as_array().map(Vec::len).filter(|n| *n != 0) {
        app.toast(trn("Pasted design layers; {n} kinds of content were left out", n, &[]));
    }
}
