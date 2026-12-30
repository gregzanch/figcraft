//! People in the window: the colour and avatar a comment or a vote shows its author by, and the field
//! for your own name.

use egui::{Align2, Color32, Pos2, Ui};
use figcraft_engine::cmd::comment::initials;
use serde_json::json;

use crate::FigApp;
use crate::i18n::tr;
use crate::theme::semibold;
use crate::widgets;

/// The colours people are told apart by.
const PEOPLE: [Color32; 8] = [
    Color32::from_rgb(0x0D, 0x99, 0xFF),
    Color32::from_rgb(0x97, 0x47, 0xFF),
    Color32::from_rgb(0x14, 0xAE, 0x5C),
    Color32::from_rgb(0xF2, 0x48, 0x22),
    Color32::from_rgb(0xD9, 0x73, 0x0D),
    Color32::from_rgb(0xE8, 0x3E, 0x8C),
    Color32::from_rgb(0x00, 0xA3, 0xA3),
    Color32::from_rgb(0x66, 0x5C, 0xE0),
];

/// The palette colour `i`.
pub fn people(i: usize) -> Color32 {
    PEOPLE[i % PEOPLE.len()]
}

/// Text that reads on `fill`.
pub fn text_on(fill: Color32) -> Color32 {
    let l = 0.299 * f32::from(fill.r()) + 0.587 * f32::from(fill.g()) + 0.114 * f32::from(fill.b());
    if l > 170.0 { Color32::from_rgb(0x1E, 0x1E, 0x1E) } else { Color32::WHITE }
}

/// An avatar: the initials in a circle of the person's colour.
pub fn avatar(painter: &egui::Painter, center: Pos2, r: f32, name: &str, fill: Color32) {
    painter.circle_filled(center, r, fill);
    painter.text(center, Align2::CENTER_CENTER, initials(name), semibold(r * 0.8), text_on(fill));
}

/// The field for your name (`pref.userName`) comments are signed with: empty while it is the default. A new name is kept at once (the
/// browser has no quitting to keep it at).
pub fn name_field(app: &mut FigApp, ui: &mut Ui, id: egui::Id, width: f32) {
    let kept = app.session.prefs.user_name.trim();
    let shown = if kept == figcraft_engine::cmd::comment::DEFAULT_AUTHOR { String::new() } else { kept.to_string() };
    if let Some(name) = widgets::text_field(ui, id, &shown, width, tr("Your name")) {
        app.run("pref.userName", json!({"name": name}));
        app.save_prefs();
    }
}
