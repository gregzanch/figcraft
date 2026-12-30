//! What the window's tests share: a headless window driven frame by frame ([`Harness`]), and what it
//! painted, read back ([`flat`], [`texts`], [`text_center`]) or found by its accessible name
//! ([`named`]).

use std::time::Duration;

use egui::{Event, PointerButton, Pos2, RawInput, Rect, Shape, ViewportId, vec2};
use figcraft_doc::NodeId;
use figcraft_engine::Session;
use serde_json::json;

use crate::layers_drag_tests::Ui;
use crate::{FigApp, NoServices};

/// A window with one rectangle in its file, driven frame by frame.
pub(crate) struct Harness {
    pub(crate) ctx: egui::Context,
    pub(crate) app: FigApp,
    time: f64,
}

/// Everything painted, flattened.
pub(crate) fn flat(shapes: &[egui::epaint::ClippedShape]) -> Vec<Shape> {
    fn walk(s: &Shape, out: &mut Vec<Shape>) {
        match s {
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            other => out.push(other.clone()),
        }
    }
    let mut out = Vec::new();
    for c in shapes {
        walk(&c.shape, &mut out);
    }
    out
}

impl Harness {
    pub(crate) fn new() -> (Self, NodeId) {
        let mut s = Session::new();
        let rect = crate::present_tests::id(&s.execute("shape.rectangle", &json!({"x": 100, "y": 100, "width": 200, "height": 100})).unwrap());
        s.execute("select.set", &json!({"ids": []})).unwrap();
        let h = Harness { ctx: crate::framework::headless_context(), app: FigApp::new(s, Box::new(NoServices)), time: 0.0 };
        (h, rect)
    }

    /// One frame; everything it put out.
    pub(crate) fn frame_output(&mut self, events: Vec<Event>) -> egui::FullOutput {
        self.time += 1.0 / 60.0;
        let input =
            RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))), time: Some(self.time), events, ..Default::default() };
        let app = &mut self.app;
        app.before_input(&self.ctx);
        let mut out = self.ctx.run_ui(input, |ui| app.ui(ui));
        out.textures_delta.clear();
        out
    }

    /// One frame; the shapes it painted and the repaint delay it asked for.
    pub(crate) fn frame(&mut self, events: Vec<Event>) -> (Vec<Shape>, Duration) {
        let out = self.frame_output(events);
        let delay = out.viewport_output.get(&ViewportId::ROOT).map_or(Duration::MAX, |v| v.repaint_delay);
        (flat(&out.shapes), delay)
    }

    /// Let `secs` of UI time pass before the next frame.
    pub(crate) fn skip(&mut self, secs: f64) {
        self.time += secs;
    }

    pub(crate) fn frames(&mut self, n: usize) -> Vec<Shape> {
        let mut last = Vec::new();
        for _ in 0..n {
            last = self.frame(vec![]).0;
        }
        last
    }

    pub(crate) fn click(&mut self, p: Pos2) {
        for pressed in [true, false] {
            self.frame(vec![
                Event::PointerMoved(p),
                Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Default::default() },
            ]);
        }
    }

    /// Preferences open, scrolled down a step at a time until `text` shows whole (the dialog
    /// scrolls once it is taller than the window).
    pub(crate) fn preferences_showing(&mut self, text: &str) -> Vec<Shape> {
        self.app.ui.preferences = true;
        let mut shapes = self.frames(3);
        let over = text_center(&shapes, "Keep tool selected after use");
        let bottom = self.ctx.content_rect().max.y - 40.0;
        for _ in 0..40 {
            if texts(&shapes).iter().any(|(t, p, size)| t == text && p.y + size.y < bottom) {
                break;
            }
            let wheel = Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                source: egui::MouseWheelSource::Unknown,
                delta: vec2(0.0, -60.0),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
            };
            self.frame(vec![Event::PointerMoved(over), wheel]);
            shapes = self.frames(5);
        }
        shapes
    }
}

pub(crate) fn texts(shapes: &[Shape]) -> Vec<(String, Pos2, egui::Vec2)> {
    shapes
        .iter()
        .filter_map(|s| match s {
            Shape::Text(t) => Some((t.galley.text().to_string(), t.pos, t.galley.size())),
            _ => None,
        })
        .collect()
}

pub(crate) fn has_text(shapes: &[Shape], s: &str) -> bool {
    texts(shapes).iter().any(|(t, _, _)| t == s)
}

/// The middle of the text `s` on screen.
pub(crate) fn text_center(shapes: &[Shape], s: &str) -> Pos2 {
    let (_, p, size) = texts(shapes).into_iter().find(|(t, _, _)| t == s).unwrap_or_else(|| panic!("no text {s:?}"));
    p + size / 2.0
}

pub(crate) fn centre(n: &egui::accesskit::Node) -> Pos2 {
    let b = n.bounds().unwrap();
    Pos2::new(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32)
}

/// Every node labelled `label`, in tree order.
pub(crate) fn named(u: &mut Ui, label: &str) -> Vec<egui::accesskit::Node> {
    let tree = u.frame_output(vec![]).platform_output.accesskit_update.unwrap().nodes;
    tree.into_iter().map(|(_, n)| n).filter(|n| n.label() == Some(label)).collect()
}

/// Some node's label (a text's value) holds `text`.
pub(crate) fn shows(u: &mut Ui, text: &str) -> bool {
    let tree = u.frame_output(vec![]).platform_output.accesskit_update.unwrap().nodes;
    tree.iter().any(|(_, n)| n.label().or(n.value()).is_some_and(|l| l.contains(text)))
}

pub(crate) fn click(u: &mut Ui, at: Pos2) {
    u.button(at, true);
    u.button(at, false);
}
