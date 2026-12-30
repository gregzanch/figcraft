//! Icon libraries: sets put by hand in this crate's own icons folder are found, searched and placed.
//! Each test has a library of its own, as what was read of one is kept.

use figcraft_color::PaintKind;
use serde_json::json;

use super::{Library, dir, installed, library};
use crate::automation::file_access as fa;
use crate::{EngineError, Session};

const SQUARE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" fill="currentColor"><path d="M0,0H256V256H0Z"/></svg>"#;

/// Put the icons `files` (`<variant>/<name>.svg`, contents) of `lib` in the icons folder, as a
/// person would.
fn put(lib: &Library, files: &[(&str, &str)]) {
    let root = dir().unwrap().join(lib.id);
    fa::app_owned(|| {
        for (path, svg) in files {
            let file = root.join(path);
            fa::create_dir_all(file.parent().unwrap()).unwrap();
            fa::write(&file, svg.as_bytes()).unwrap();
        }
    });
}

#[test]
fn style_folders_stay_apart_and_only_icon_names_are_listed() {
    let (tabler, lucide) = (library("tabler").unwrap(), library("lucide").unwrap());
    put(
        tabler,
        &[("regular/box.svg", SQUARE), ("fill/box.svg", SQUARE), ("unknown/box.svg", SQUARE), ("regular/Upper.svg", SQUARE), ("regular/box.png", "")],
    );
    put(lucide, &[("regular/paint-fill.svg", SQUARE)]);
    let mut s = Session::new();
    for (library, variant, name) in [("tabler", "regular", "box"), ("tabler", "fill", "box"), ("lucide", "regular", "paint-fill")] {
        let p = json!({"library": library, "variant": variant});
        let found = s.execute("icons.search", &p).unwrap();
        assert_eq!(found["icons"], json!([{"library": library, "variant": variant, "name": name}]));
        let inserted = s.execute("icons.insert", &found["icons"][0]).unwrap();
        assert_eq!(json!(s.selection()), json!([inserted["id"]]));
    }
}

#[test]
fn a_library_put_in_the_folder_is_searched_and_its_icons_placed_at_any_size_colour_and_variant() {
    let lib = library("phosphor").unwrap();
    let mut s = Session::new();
    let listed = |s: &mut Session| s.execute("icons.libraries", &json!({})).unwrap();
    let before = listed(&mut s);
    assert_eq!(before["folder"].as_str().map(std::path::PathBuf::from), dir(), "it says where the sets go: {before}");
    assert_eq!((&before["libraries"][0]["id"], &before["libraries"][0]["installed"]), (&json!("phosphor"), &json!(false)));
    let e = s.execute("icons.insert", &json!({"library": "phosphor", "name": "star"})).unwrap_err();
    assert!(e.to_string().contains("icons folder"), "{e}");

    put(lib, &[("regular/star.svg", SQUARE), ("regular/star-four.svg", SQUARE), ("regular/house.svg", SQUARE), ("bold/star.svg", SQUARE)]);
    assert!(installed(lib) && listed(&mut s)["libraries"][0]["installed"] == true, "found as soon as it is there");
    assert!(s.execute("icons.download", &json!({"library": "phosphor"})).is_err(), "nothing downloads one");

    let found = s.execute("icons.search", &json!({"library": "phosphor", "query": "Star"})).unwrap();
    assert_eq!(found["total"], 2, "{found}");
    let bold = s.execute("icons.search", &json!({"library": "phosphor", "variant": "bold", "query": "star"})).unwrap();
    assert_eq!(bold["icons"], json!([{"library": "phosphor", "variant": "bold", "name": "star"}]));
    let one = s.execute("icons.search", &json!({"library": "phosphor", "limit": 1})).unwrap();
    assert!(one["icons"].as_array().unwrap().len() < one["total"].as_u64().unwrap() as usize, "a limit shortens the list, not the total");

    let r = s
        .execute("icons.insert", &json!({"library": "phosphor", "name": "star", "variant": "bold", "size": 48, "color": "red", "x": 100, "y": 100}))
        .unwrap();
    let id = serde_json::from_value(r["id"].clone()).unwrap();
    assert_eq!(s.selection(), [id]);
    let doc = s.doc().unwrap();
    let icon = doc.node(id).unwrap();
    assert_eq!((icon.width, icon.height), (48.0, 48.0));
    assert_eq!(icon.name, "star");
    let red = doc
        .subtree(id)
        .iter()
        .filter_map(|i| doc.node(*i)?.fills.first().cloned())
        .any(|p| matches!(p.kind, PaintKind::Solid { color } if color.r > 0.99 && color.g < 0.01 && color.b < 0.01));
    assert!(red, "drawn in the colour asked for");

    for bad in [
        json!({"library": "phosphor", "name": "../../secret"}),
        json!({"library": "phosphor", "name": "missing"}),
        json!({"library": "phosphor", "name": "star", "variant": "heavy"}),
        json!({"library": "phosphor", "name": "star", "size": 0}),
        json!({"library": "phosphor", "name": "star", "color": "not a colour"}),
        json!({"library": "nope", "name": "star"}),
        json!({"name": "star"}),
    ] {
        assert!(matches!(s.execute("icons.insert", &bad), Err(EngineError::BadParams { .. })), "{bad}");
    }
}

#[test]
fn a_drawing_finds_the_icon_of_its_shape() {
    let svg = |body: &str| format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" fill="currentColor">{body}</svg>"#);
    let (square, circle, minus) =
        (svg(r#"<path d="M40,40H216V216H40Z"/>"#), svg(r#"<circle cx="128" cy="128" r="96"/>"#), svg(r#"<path d="M24,120H232V136H24Z"/>"#));
    let lib = library("bootstrap").unwrap();
    put(lib, &[("regular/square.svg", &square), ("regular/circle.svg", &circle), ("regular/minus.svg", &minus)]);

    // The interface never waits for the shapes: they build on a thread of their own.
    let ready = || super::sketch::shapes_ready(lib, "regular");
    let started = std::time::Instant::now();
    let built = loop {
        if let Some(built) = ready() {
            break built;
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(60), "the shapes never got built");
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    assert_eq!(built.len(), 3);
    assert_eq!(super::sketch::shapes_ready(lib, "fill").map(|s| s.len()), Some(0), "a variant without icons has no shapes to wait for");

    let mut s = Session::new();
    let round: Vec<[f64; 2]> =
        (0..=40).map(|k| f64::from(k) / 40.0 * std::f64::consts::TAU).map(|a| [300.0 + 50.0 * a.cos(), 80.0 + 50.0 * a.sin()]).collect();
    let found = s.execute("icons.sketch", &json!({"library": "bootstrap", "strokes": [round]})).unwrap();
    assert_eq!(found["total"], 3, "{found}");
    assert_eq!(found["icons"][0]["name"], "circle", "{found}");
    let boxy = json!([[[0, 0], [20, 0], [20, 20], [0, 20], [0, 0]]]);
    let found = s.execute("icons.sketch", &json!({"library": "bootstrap", "strokes": boxy, "limit": 1})).unwrap();
    assert_eq!(found["icons"].as_array().map(Vec::len), Some(1), "a limit shortens the list: {found}");
    assert_eq!(found["icons"][0]["name"], "square", "{found}");
    assert!(found["icons"][0]["score"].as_f64().is_some_and(|v| v > 0.0 && v <= 1.0), "{found}");
}

/// A variant whose icons all fail to render is built once and comes back empty, rather than being
/// built again every time the interface asks.
#[test]
fn icons_that_dont_render_are_shaped_once_not_forever() {
    let blank = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256"></svg>"#;
    let lib = library("hugeicons").unwrap();
    put(lib, &[("regular/blank.svg", blank), ("regular/broken.svg", "<svg")]);
    let ready = || super::sketch::shapes_ready(lib, "regular");
    let started = std::time::Instant::now();
    let built = loop {
        if let Some(built) = ready() {
            break built;
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(60), "the shapes kept being built");
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    assert!(built.is_empty(), "no icon had a shape");
    assert!(ready().is_some_and(|s| s.is_empty()), "the empty result is kept");
}
