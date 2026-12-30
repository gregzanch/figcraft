//! Place an icon or vector drawn as SVG (`vector.generate`): FigCraft's own SVG importer turns the
//! markup into a frame of editable vector layers, named after its description. Strokes stay
//! strokes, with their weight, caps and joins; nothing is outlined.
//!
//! It goes inside the one selected frame (its middle), else the middle of the view, sized as asked,
//! as one undo step. The importer's limits apply, markup it can't read is refused with its reason,
//! and so is a drawing with text or images, which have no points to edit.

use figcraft_doc::{Document, NodeId, NodeKind};
use figcraft_geom::Affine;
use serde_json::{Value, json};

use crate::cmd::CommandSpec;
use crate::params::{get, id, num, string};
use crate::{Result, Session, bad};

const CMD: &str = "vector.generate";
/// Most characters a description may have.
pub const MAX_PROMPT: usize = 1_000;
/// The side the result is sized to when no `size` is given, in pixels.
pub const DEFAULT_SIZE: f64 = 24.0;
/// The largest `size` and the largest `stroke`, in pixels.
pub const MAX_SIZE: f64 = 4096.0;
/// The layer is named after the description, cut to this many characters.
const MAX_NAME: usize = 60;

/// The SVG document in a drawing given as text: from the first `<svg` to the last `</svg>`, so code
/// fences and words around it are dropped. A document that is never closed runs to the end of the
/// answer, for the importer to say what is wrong with it. `None` when the answer holds no `<svg`.
pub fn svg_markup(answer: &str) -> Option<&str> {
    let start = answer.find("<svg")?;
    let end = answer.rfind("</svg>").map(|e| e + "</svg>".len()).filter(|e| *e > start).unwrap_or(answer.len());
    answer.get(start..end).map(str::trim_end)
}

/// Why layer `n` of an imported drawing isn't a shape whose points edit in vector edit mode, if it
/// isn't: text, an image, or a layer of another kind.
fn not_editable(n: &figcraft_doc::Node) -> Option<&'static str> {
    let image = |paints: &[figcraft_color::Paint]| paints.iter().any(|p| matches!(p.kind, figcraft_color::PaintKind::Image(_)));
    match n.kind {
        NodeKind::Text(_) => Some("the SVG holds text, which has no editable points: draw letters as paths"),
        _ if image(&n.fills) || image(&n.strokes) => Some("the SVG holds an image, which has no editable points: draw it with paths"),
        NodeKind::Vector { .. }
        | NodeKind::Rectangle
        | NodeKind::Ellipse { .. }
        | NodeKind::Line
        | NodeKind::Polygon { .. }
        | NodeKind::Star { .. } => None,
        _ => Some("the SVG holds layers that aren't shapes with editable points: draw it with paths"),
    }
}

/// The description, trimmed: refused when it is empty or longer than [`MAX_PROMPT`] characters.
fn prompt(p: &Value) -> Result<String> {
    let prompt = string(p, "prompt").map(|s| s.trim().to_string()).unwrap_or_default();
    if prompt.is_empty() {
        return Err(bad(CMD, "`prompt` describes the icon or vector to draw, such as \"a settings gear\""));
    }
    if prompt.chars().count() > MAX_PROMPT {
        return Err(bad(CMD, format!("`prompt` is at most {MAX_PROMPT} characters")));
    }
    Ok(prompt)
}

/// The length `key` gives, from above 0 to [`MAX_SIZE`] pixels; `None` when it isn't given.
fn length(p: &Value, key: &str) -> Result<Option<f64>> {
    match get(p, key) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => match num(p, key) {
            Some(v) if v.is_finite() && v > 0.0 && v <= MAX_SIZE => Ok(Some(v)),
            _ => Err(bad(CMD, format!("`{key}` is a length in pixels, above 0 and at most {MAX_SIZE}"))),
        },
    }
}

/// May the drawing go inside layer `i`: a frame or component of this file that isn't part of an
/// instance (as a paste goes into the selected frame).
fn holds_drawing(doc: &Document, i: NodeId) -> bool {
    doc.node(i).is_some_and(|n| {
        matches!(n.kind, NodeKind::Frame | NodeKind::Component { .. })
            && !n.is_board_atom()
            && !crate::components::inside_instance(doc, i)
            && !doc.is_remote(i)
    })
}

/// Where the drawing goes: `parent` (a page or a frame, on any page), else the one selected frame,
/// else the current page; and the point its middle goes to in that layer's space: `x`, `y`, else
/// the middle of the frame, or of the view on a page.
fn placement(s: &Session, p: &Value) -> Result<(NodeId, f64, f64)> {
    let page = s.page()?;
    let doc = s.doc()?;
    let parent = match id(p, "parent") {
        Some(i) if doc.node(i).is_some_and(|n| n.is_page()) || holds_drawing(doc, i) => i,
        Some(i) => return Err(bad(CMD, format!("`parent` {} is not a page, or a frame that can hold the drawing", i.0))),
        None => {
            let sel = s.selection();
            sel.first().copied().filter(|i| sel.len() == 1 && holds_drawing(doc, *i)).unwrap_or(page)
        }
    };
    let middle = if doc.node(parent).is_some_and(|n| n.is_page()) {
        // The middle of that page's view: the one shown, or the one it was left at.
        let ds = s.ds()?;
        match ds.page_views.get(&parent) {
            Some(&(cx, cy, _)) if parent != page => (cx, cy),
            _ => (ds.view.cx, ds.view.cy),
        }
    } else {
        let n = doc.get(parent)?;
        (n.width / 2.0, n.height / 2.0)
    };
    let x = num(p, "x").filter(|v| v.is_finite()).unwrap_or(middle.0);
    let y = num(p, "y").filter(|v| v.is_finite()).unwrap_or(middle.1);
    Ok((parent, x, y))
}

pub(crate) fn generate(s: &mut Session, p: &Value) -> Result<Value> {
    let prompt = prompt(p)?;
    let size = length(p, "size")?;
    let stroke = length(p, "stroke")?;
    let (parent, x, y) = placement(s, p)?;
    let svg = get(p, "svg").and_then(Value::as_str).ok_or_else(|| bad(CMD, "`svg` is the drawing as SVG markup (a string)"))?;
    let svg = svg_markup(svg).ok_or_else(|| bad(CMD, "`svg` holds no <svg> element"))?;
    import(s, &prompt, svg, size.unwrap_or(DEFAULT_SIZE), stroke, parent, (x, y))
}

/// Import `svg` under `parent` as one undo step: a frame of vector layers named after `prompt`,
/// its longer side `size`, its middle at `at`, every stroke `stroke` wide when that is given (else
/// as drawn, scaled with the drawing), and selected.
fn import(s: &mut Session, prompt: &str, svg: &str, size: f64, stroke: Option<f64>, parent: NodeId, at: (f64, f64)) -> Result<Value> {
    let name: String = prompt.lines().next().unwrap_or_default().chars().take(MAX_NAME).collect();
    let (id, notes, shapes) = s.grouped("Place vector", |s| {
        let before = s.ds()?.doc.clone();
        let doc = s.doc_mut()?;
        let imported = figcraft_svg::import_svg_with_notes(doc, svg.as_bytes(), parent, 0.0, 0.0, &name)
            .map_err(|e| bad(CMD, format!("the SVG can't be imported: {e}")))?;
        let id = imported.frame;
        let layers = doc.subtree(id);
        // The layers that draw: paths come in as vectors, circles and rectangles as the shapes they
        // are (vector edit mode turns those into vectors when it opens on them). Text and images
        // have no points to edit, so a drawing with them is refused.
        let drawn: Vec<&figcraft_doc::Node> = layers.iter().filter_map(|i| doc.node(*i)).filter(|n| !n.kind.is_container()).collect();
        if let Some(why) = drawn.iter().find_map(|n| not_editable(n)) {
            return Err(bad(CMD, why));
        }
        let shapes = drawn.len();
        if shapes == 0 {
            return Err(bad(CMD, "the SVG draws no shapes"));
        }
        if stroke.is_some() && drawn.iter().all(|n| n.strokes.is_empty()) {
            return Err(bad(CMD, "the SVG has no strokes to adjust. Try again with a drawing that uses strokes or omit `stroke`."));
        }
        let side = doc.get(id).map(|n| n.width.max(n.height))?;
        if side > 0.0 {
            crate::cmd::arrange::scale_node(doc, id, size / side)?;
        }
        if let Some(w) = stroke {
            for i in &layers {
                let n = doc.get_mut(*i)?;
                if !n.strokes.is_empty() {
                    n.stroke.weight = w;
                    n.stroke.sides = None;
                }
            }
        }
        let n = doc.get_mut(id)?;
        n.transform = Affine::translate(((at.0 - n.width / 2.0).round(), (at.1 - n.height / 2.0).round()));
        s.check_grouped_edit(CMD, before.clone())?;
        // An auto layout frame takes the drawing into its flow now, inside the group.
        crate::normalize(s.doc_mut()?, &before);
        Ok((id, imported.notes, shapes))
    })?;
    // Selected when it is on the page shown; one placed on another page leaves this selection be.
    let page = s.doc()?.page_of(id);
    if page == Some(s.page()?) {
        s.set_selection(vec![id]);
    }
    Ok(json!({"id": id, "page": page.map(|p| p.0), "shapes": shapes, "notes": notes}))
}

pub(crate) fn spec() -> CommandSpec {
    crate::spec!(
        CMD,
        "Place vector from SVG",
        "{prompt (what it shows, such as \"a settings gear\", which names it; at most 1000 characters), svg (the drawing as SVG markup), size? (px of its longer side, above 0 to 4096; default 24), stroke? (px: every stroke this wide, requires at least one editable stroke; default: as drawn, scaled with it), parent? (a page, or a frame on any page, to put it in; default: the one selected frame, else the current page), x?, y? (its middle in the parent's space; default: the middle of the frame, else of the view)}  imports the drawing as a frame of editable vector layers (strokes stay strokes with their weight, caps and joins), sized and placed as one undo step and selected (when on the page shown) → {id, page, shapes (the drawn layers made: paths as vectors, circles and rectangles as those shapes), notes (what the importer couldn't keep)}; refused with the importer's reason when it can't read the markup (an unclosed <svg> included) or the markup is past its limits, and refused when it draws no shapes or holds text or images, which have no editable points",
        false,
        generate
    )
}
