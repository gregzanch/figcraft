use super::{FigApp, Value, finish, tr};
use figcraft_doc::NodeId;
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, TryRecvError, channel},
};

pub(super) static CACHE_WRITES: std::sync::Mutex<()> = std::sync::Mutex::new(());
pub(super) const CACHE: &str = "clipboard-images";

#[derive(Default)]
pub(crate) struct State {
    pending: Option<Pending>,
    pub(super) appearances: Option<super::appearances::Pending>,
}

struct Pending {
    uid: u64,
    revision: u64,
    page: NodeId,
    selection: Vec<NodeId>,
    clipboard_generation: u64,
    window: u64,
    params: Value,
    text: String,
    /// The saved appearances of the paste's image fills, or why there are none.
    result: Receiver<Result<Value, &'static str>>,
}

/// Paste the design layers in `bytes`, with the source-rendered appearances saved for their images
/// in `dir` (read on a thread of its own).
pub(super) fn start(app: &mut FigApp, dir: Option<PathBuf>, bytes: Vec<u8>, params: Value, text: String) {
    // With nothing saved there is nothing to read.
    if dir.as_ref().is_none_or(|d| !super::appearances::folder(d).is_dir()) {
        return finish(app, params, text, None);
    }
    if app.design_paste.pending.is_some() {
        app.toast(tr("A design paste is still loading images."));
        return;
    }
    let Ok(doc) = app.session.ds() else { return finish(app, params, text, None) };
    let window = app.windows.current;
    let (send, result) = channel();
    let pending = Pending {
        uid: doc.uid,
        revision: doc.revision,
        page: doc.page,
        selection: doc.selection.clone(),
        clipboard_generation: app.session.clipboard.layers_generation,
        window,
        params,
        text,
        result,
    };
    let ctx = app.ui_context.clone();
    let started = std::thread::Builder::new().name("clipboard-images".into()).spawn(move || {
        let _ = send.send(Ok(read_appearances(dir.as_deref(), &bytes)));
        if let Some(ctx) = ctx {
            ctx.request_repaint_of(crate::windows::viewport(window));
        }
    });
    if started.is_err() {
        return finish(app, pending.params, pending.text, Some("The image loader could not start."));
    }
    app.design_paste.pending = Some(pending);
    app.toast(tr("Loading images for pasted layers…"));
}

pub(crate) fn poll(app: &mut FigApp) {
    let Some(p) = &app.design_paste.pending else {
        super::appearances::poll(app);
        return;
    };
    if !app.windows.exists(p.window) || !app.session.docs.iter().any(|d| d.uid == p.uid) {
        app.design_paste.pending = None;
        return;
    }
    if app.windows.current != p.window || app.control_synthetic || app.session.ds().is_ok_and(|d| d.interaction.is_some() || d.text_preview.is_some())
    {
        return;
    }
    let result = match p.result.try_recv() {
        Ok(r) => r,
        Err(TryRecvError::Empty) => return,
        Err(TryRecvError::Disconnected) => Err("The image loader stopped unexpectedly."),
    };
    let Some(mut p) = app.design_paste.pending.take() else { return };
    // Never insert late layers into a different file, selection, page, or undo history. The
    // completed paste goes through the normal engine command once, pixels included in its undo.
    if !app.session.ds().is_ok_and(|d| (d.uid, d.revision, d.page, &d.selection) == (p.uid, p.revision, p.page, &p.selection))
        || p.clipboard_generation != app.session.clipboard.layers_generation
        || app.ui.home
    {
        app.toast(tr("The paste destination changed while loading images. Paste again in the intended file."));
        return;
    }
    if crate::menus::dev_mode_refuses(app, "edit.paste") {
        return;
    }
    let issue = match result {
        Ok(rows) => {
            if rows.as_array().is_some_and(|a| !a.is_empty()) {
                p.params["imageRenditions"] = rows;
            }
            None
        }
        Err(why) => Some(why),
    };
    finish(app, p.params, p.text, issue);
}

/// The appearances saved in `dir` for the image fills of the copied layers in `bytes`.
fn read_appearances(dir: Option<&Path>, bytes: &[u8]) -> Value {
    // The normal paste command presents the importer's error.
    let Some(Ok((doc, _))) = figcraft_format::fig::try_import_pasted(bytes, "Clipboard") else { return Value::Null };
    super::appearances::read(dir, &doc)
}

/// Stop adding cache files at 512 MiB. The paste itself still receives all of its images.
pub(super) fn cache_space(file_folder: &Path) -> usize {
    let mut room = 512 * 1024 * 1024_usize;
    let Some(root) = file_folder.parent() else { return 0 };
    let Ok(folders) = std::fs::read_dir(root) else { return room };
    let mut inspected = 0;
    for folder in folders.flatten() {
        if !folder.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let Ok(files) = std::fs::read_dir(folder.path()) else { return 0 };
        for file in files.flatten() {
            inspected += 1;
            if inspected >= 16384 {
                return 0;
            }
            let Ok(meta) = file.metadata() else { return 0 };
            room = room.saturating_sub(usize::try_from(meta.len()).unwrap_or(usize::MAX));
        }
    }
    room
}

/// Preferences' controls for the pixels of pasted image fills, where the app has a folder for them.
pub(crate) fn preferences(app: &mut FigApp, ui: &mut egui::Ui) {
    if app.services.design_image_dir().is_some() {
        ui.collapsing(tr("Clipboard images"), |ui| super::appearances::controls(app, ui));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use figcraft_engine::Session;
    use serde_json::json;

    #[test]
    fn completion_pastes_in_one_step_and_never_targets_a_changed_document() {
        // An original clipboard archive, generated through the same commands as a user file.
        let mut source = Session::new();
        source.execute("shape.rectangle", &json!({"width": 12, "height": 23})).unwrap();
        let archive = source.execute("file.export", &json!({"format":"fig"})).unwrap()["data"].clone();
        for (change, gesture) in [(false, false), (true, false), (false, true)] {
            let mut app = FigApp::new(Session::new(), Box::new(crate::services::NoServices));
            app.ui.home = false;
            let doc = app.session.ds().unwrap();
            let (send, result) = channel();
            app.design_paste.pending = Some(Pending {
                uid: doc.uid,
                revision: doc.revision,
                page: doc.page,
                selection: doc.selection.clone(),
                window: 0,
                clipboard_generation: app.session.clipboard.layers_generation,
                params: json!({"data":archive}),
                text: String::new(),
                result,
            });
            if change {
                app.session.execute("shape.ellipse", &json!({"width":30,"height":30})).unwrap();
                app.session.execute("edit.undo", &json!({})).unwrap();
            }
            let count = app.session.doc().unwrap().nodes().count();
            send.send(Ok(Value::Null)).unwrap();
            if gesture {
                app.session.begin_interaction("Resize").unwrap();
                poll(&mut app);
                assert!(app.design_paste.pending.is_some());
                assert_eq!(app.session.doc().unwrap().nodes().count(), count);
                app.session.commit_interaction().unwrap();
            }
            poll(&mut app);
            if change || gesture {
                assert_eq!(app.session.doc().unwrap().nodes().count(), count, "a changed destination must cancel the late paste");
                assert!(app.design_paste.pending.is_none());
            } else {
                assert!(app.session.doc().unwrap().nodes().count() > count);
                app.session.execute("edit.undo", &json!({})).unwrap();
                assert_eq!(app.session.doc().unwrap().nodes().count(), count);
            }
        }
    }
}
