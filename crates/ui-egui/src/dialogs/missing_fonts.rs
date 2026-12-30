//! The Missing fonts window (#752): the fonts a file uses that aren't installed, whose text is
//! drawn in a fallback font. It opens by itself after the user opens a file that has any (once
//! the installed fonts are indexed and any import report is closed), and from Text ▸ Missing fonts.
//!
//! Each family's Replace opens a menu of the installed fonts: the one picked takes its place on
//! every text layer, styled range and text style set in it (`font.replace`, one undo step), the
//! text fits the new font and the family leaves the list.
//!
//! It also lists the fonts installed in another version than the one the file recorded when it
//! was saved (#1025), whose text may wrap or space differently here.

use egui::RichText;
use figcraft_doc::Document;
use figcraft_engine::fonts::{FontMatch, Missing, UsedFont, missing, used};
use serde_json::{Value, json};
use std::sync::{Arc, Weak};

use crate::FigApp;
use crate::i18n::{tr, trf, trn};
use crate::theme::{Tokens, regular};

#[derive(Clone, Debug)]
pub struct Shown {
    /// The document it lists: the window goes when that document closes.
    pub uid: u64,
    pub families: Vec<Missing>,
    /// Fonts installed in another version than the file was saved with.
    pub other_versions: Vec<UsedFont>,
    /// Asked for before the installed fonts were indexed: the list comes once they are.
    pub indexing: bool,
    /// The version of the document listed: an edit or an undo since lists it again.
    listed: Weak<Document>,
    /// The font layout generation it was listed at: a font or stand-in change since lists it
    /// again, as what its text is shown in can change with the document unchanged.
    fonts: u64,
}

impl Shown {
    pub fn new(uid: u64, families: Vec<Missing>, indexing: bool) -> Self {
        Self { uid, families, other_versions: Vec::new(), indexing, listed: Weak::new(), fonts: 0 }
    }

    pub fn inspect(&self) -> Value {
        let mut shown = json!({
            "families": self.families.iter().map(Missing::to_json).collect::<Vec<_>>(),
            "indexing": self.indexing,
        });
        if !self.other_versions.is_empty() {
            shown["otherVersions"] = self.other_versions.iter().map(|u| json!({"family": u.recorded.family, "style": u.recorded.style})).collect();
        }
        shown
    }
}

/// After the user opened a file, or imported pages into one (results with a `summary`; not a
/// placed image or SVG, a file that was open already, or Clear recent): look for missing fonts in
/// it once that can be told ([`show`]). Not in the browser, which has only its built-in fonts.
pub fn check_later(app: &mut FigApp, command: &str, result: Option<&Value>) {
    if !cfg!(target_arch = "wasm32")
        && matches!(command, "file.open" | "file.openRecent" | "file.reopenClosed" | "file.import")
        && result.is_some_and(|r| r.get("summary").is_some())
        && let Ok(ds) = app.session.ds()
        && !app.ui.font_checks.contains(&ds.uid)
    {
        app.ui.font_checks.push(ds.uid);
    }
}

/// The window for document `uid`, listing what it misses (even nothing, when asked for).
fn list(app: &mut FigApp, uid: u64) -> Option<Vec<Missing>> {
    let ds = app.session.docs.iter().find(|d| d.uid == uid)?;
    let families = missing(&ds.doc);
    let other_versions = used(&ds.doc).into_iter().filter(|u| u.matches() == FontMatch::OtherVersion).collect();
    let listed = Arc::downgrade(&ds.doc);
    app.ui.missing_fonts =
        Some(Shown { other_versions, listed, fonts: figcraft_text::layout_generation(), ..Shown::new(uid, families.clone(), false) });
    Some(families)
}

/// Text ▸ Missing fonts (`dialog.missingFonts`): the window for the file in front.
pub fn request(app: &mut FigApp) {
    let Ok(uid) = app.session.ds().map(|d| d.uid) else { return };
    if figcraft_text::installed_fonts_known() {
        list(app, uid);
    } else {
        app.ui.missing_fonts = Some(Shown::new(uid, Vec::new(), true));
    }
}

pub fn show(app: &mut FigApp, ctx: &egui::Context) {
    list_when_known(app);
    let Some(shown) = &app.ui.missing_fonts else { return };
    let t = Tokens::get(ctx);
    let mut open = true;
    let mut clicks = Clicks::default();
    crate::dialogs::window(tr("Missing fonts"), ctx).open(&mut open).show(ctx, |ui| clicks = body(ui, &t, shown));
    let close = !open || clicks.close;
    if let Some((from, to)) = clicks.replace {
        replace(app, &from, &to);
    }
    if close {
        app.ui.missing_fonts = None;
    }
}

/// Lists the fonts of a window that waits for the installed fonts to be indexed, and of a file
/// opened since, once they are; a window whose file changed (an edit, an undo) or whose fonts
/// changed (one loaded, a stand-in set) lists them again,
/// and one whose file closed goes.
fn list_when_known(app: &mut FigApp) {
    // A restored background tab can queue a check before the foreground file opens.
    // Show its picker when that tab is active so the edit and its undo belong to the same file.
    let active = app.session.ds().ok().map(|ds| ds.uid);
    if app.ui.missing_fonts.as_ref().is_some_and(|m| Some(m.uid) != active)
        && let Some(previous) = app.ui.missing_fonts.take()
        && !app.ui.font_checks.contains(&previous.uid)
    {
        app.ui.font_checks.push(previous.uid);
    }
    app.ui.font_checks.retain(|uid| app.session.docs.iter().any(|doc| doc.uid == *uid));
    let changed = app.ui.missing_fonts.as_ref().filter(|m| !m.indexing).and_then(|m| {
        let ds = app.session.docs.iter().find(|d| d.uid == m.uid)?;
        // The weak reference keeps the listed version's address from being reused.
        (m.listed.as_ptr() != Arc::as_ptr(&ds.doc) || m.fonts != figcraft_text::layout_generation()).then_some(m.uid)
    });
    if let Some(uid) = changed {
        list(app, uid);
    }
    // Whether the installed fonts are indexed is asked only while a list waits for it.
    let waiting = app.ui.missing_fonts.as_ref().filter(|m| m.indexing).map(|m| m.uid);
    let queued = app.ui.font_checks.iter().position(|uid| Some(*uid) == active);
    if (waiting.is_some() || queued.is_some()) && figcraft_text::installed_fonts_known() {
        if let Some(uid) = waiting {
            list(app, uid);
        }
        if let Some(index) = queued
            && app.ui.import_report.is_none()
            && app.ui.missing_fonts.is_none()
        {
            let uid = app.ui.font_checks.remove(index);
            if list(app, uid).is_some_and(|f| f.is_empty()) && app.ui.missing_fonts.as_ref().is_some_and(|m| m.other_versions.is_empty()) {
                app.ui.missing_fonts = None;
            }
        }
    }
}

/// What the user clicked in the window this frame.
#[derive(Default)]
struct Clicks {
    /// A missing family and the installed one picked to replace it.
    replace: Option<(String, String)>,
    close: bool,
}

fn body(ui: &mut egui::Ui, t: &Tokens, shown: &Shown) -> Clicks {
    let mut clicks = Clicks::default();
    ui.set_width(380.0);
    if shown.indexing {
        ui.label(tr("Checking the fonts installed on this computer…"));
    } else if shown.families.is_empty() {
        ui.label(tr("All the fonts this file uses are installed"));
    } else {
        ui.label(
            RichText::new(tr(
                "This file uses fonts that aren't installed on this computer. Their text is drawn in a fallback font until you install them.",
            ))
            .color(t.text_secondary)
            .font(regular(11.0)),
        );
        ui.add_space(6.0);
        egui::ScrollArea::vertical().id_salt("missing_fonts").max_height(260.0).show(ui, |ui| {
            for m in &shown.families {
                if let Some(to) = ui.push_id(&m.family, |ui| row(ui, t, m)).inner {
                    clicks.replace = Some((m.family.clone(), to));
                }
            }
        });
    }
    if !shown.indexing && !shown.other_versions.is_empty() {
        other_versions(ui, t, &shown.other_versions);
    }
    ui.add_space(12.0);
    clicks.close = crate::widgets::button(ui, tr("Close"), true, true).clicked();
    clicks
}

/// One missing family: its name, where the file uses it, the family its text is shown in
/// meanwhile, and its Replace button (a menu of the installed fonts), with the one picked there.
fn row(ui: &mut egui::Ui, t: &Tokens, m: &Missing) -> Option<String> {
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.label(RichText::new(&m.family).strong());
        let used = if m.layers == 0 { tr("only in a text style or variable").to_string() } else { trn("{n} text layers", m.layers, &[]) };
        ui.label(RichText::new(used).color(t.text_secondary));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Hover names the command it runs (`font.replace`).
            let replace = crate::widgets::button(ui, tr("Replace…"), false, true).on_hover_text(tr("Replace font"));
            picked = crate::typography::installed_font_picker(ui, &replace, None, 240.0).and_then(|p| p.picked);
        });
    });
    if !m.shown_in.is_empty() {
        let families = m.shown_in.join(", ");
        ui.label(RichText::new(trf("Shown in {family}", &[("family", &families)])).color(t.text_tertiary).font(regular(11.0)));
    }
    picked
}

/// The fonts installed in another version than the file was saved with: each with the version
/// (or face) the file recorded and the one here.
fn other_versions(ui: &mut egui::Ui, t: &Tokens, fonts: &[UsedFont]) {
    ui.add_space(10.0);
    crate::widgets::separator(ui);
    ui.add_space(6.0);
    ui.label(RichText::new(tr("Other versions installed")).strong());
    ui.add(
        egui::Label::new(
            RichText::new(tr(
                "This computer has other versions of these fonts than the file was saved with, so their text may wrap or space differently.",
            ))
            .color(t.text_secondary)
            .font(regular(11.0)),
        )
        .wrap(),
    );
    ui.add_space(6.0);
    egui::ScrollArea::vertical().id_salt("other_font_versions").max_height(160.0).show(ui, |ui| {
        for u in fonts {
            let r = &u.recorded;
            let here = u.here.as_ref();
            // The field that differs: the versions, else the PostScript names (same version).
            let here_version = here.and_then(|h| h.version.as_ref());
            let (saved, installed) = if r.version.as_ref() == here_version {
                (r.postscript.as_ref(), here.and_then(|h| h.postscript.as_ref()))
            } else {
                (r.version.as_ref(), here_version)
            };
            let shown = |v: Option<&String>| v.cloned().unwrap_or_else(|| tr("an unknown version").to_string());
            let (saved, installed) = (shown(saved), shown(installed));
            ui.label(RichText::new(format!("{} {}", r.family, r.style)).strong());
            ui.add(
                egui::Label::new(
                    RichText::new(trf("Saved with {saved}; this computer has {installed}", &[("saved", &saved), ("installed", &installed)]))
                        .color(t.text_secondary)
                        .font(regular(11.0)),
                )
                .wrap(),
            );
        }
    });
}

/// Sets the text in missing family `from` in installed family `to` (`font.replace`) in the
/// window's file, then lists what it still misses. A failure shows why, and the list stays.
fn replace(app: &mut FigApp, from: &str, to: &str) {
    let Some(uid) = app.ui.missing_fonts.as_ref().map(|m| m.uid) else { return };
    if app.session.ds().map(|d| d.uid).ok() != Some(uid) {
        return;
    }
    let Some(result) = app.run_user("font.replace", json!({"from": {"family": from}, "to": {"family": to}})) else { return };
    // Read-only library copies keep it, so it stays on the list: say why.
    if let Some(why) = result["kept"]["why"].as_str() {
        app.toast(trf("{family} stays in {why}", &[("family", &from), ("why", &why)]));
    }
    // A style or weight variable keeps a style the new family lacks: say so.
    if let Some(why) = result["styleFromVariable"]["why"].as_str() {
        app.toast(trf("Some text keeps its style: {why}", &[("why", &why)]));
    }
    list(app, uid);
}

#[cfg(test)]
#[path = "missing_fonts_replace_tests.rs"]
mod replace_tests;
