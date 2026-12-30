//! Icon libraries (#1300): openly licensed icon sets kept in a folder on this computer, searched by
//! name and placed as vector layers at any size, in any colour and in any of the set's variants.
//! Desktop only.
//!
//! A set is a folder of SVG files, `<icons folder>/<library>/<variant>/<name>.svg` ([`dir`]).
//! FigCraft downloads nothing: put a set there to use it.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use figcraft_color::Color;
use serde_json::{Value, json};

use crate::automation::file_access as fa;
use crate::cmd::CommandSpec;
use crate::params::{num, req_string, string};
use crate::{Result, Session, bad, spec};

#[path = "icons_sketch.rs"]
pub mod sketch;

/// An icon set FigCraft knows by name.
pub struct Library {
    /// The id commands name it by.
    pub id: &'static str,
    pub name: &'static str,
    pub licence: &'static str,
    /// The first is the default.
    pub variants: &'static [&'static str],
}

const PHOSPHOR_WEIGHTS: [&str; 6] = ["regular", "thin", "light", "bold", "fill", "duotone"];

/// The libraries the Icons tab offers.
pub const LIBRARIES: [Library; 5] = [
    Library { id: "phosphor", name: "Phosphor Icons", licence: "MIT", variants: &PHOSPHOR_WEIGHTS },
    Library { id: "bootstrap", name: "Bootstrap Icons", licence: "MIT", variants: &["regular", "fill"] },
    Library { id: "hugeicons", name: "Hugeicons Free", licence: "MIT", variants: &["regular"] },
    Library { id: "tabler", name: "Tabler Icons", licence: "MIT", variants: &["regular", "fill"] },
    Library { id: "lucide", name: "Lucide", licence: "ISC, MIT", variants: &["regular"] },
];

/// An icon name as the libraries spell them; nothing else reaches a path.
fn is_name(s: &str) -> bool {
    (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Largest icon file read.
const MAX_SVG: u64 = 256 * 1024;

/// (library, variant) → its icon names, sorted.
type Names = HashMap<(&'static str, String), Arc<[String]>>;
static NAMES: Mutex<Option<Names>> = Mutex::new(None);
/// Set by [`use_dir`].
static DIR: OnceLock<PathBuf> = OnceLock::new();

/// Keep the icons in `dir` instead of the user's folder, for this process (a Nightly's profile,
/// tests). The first call wins.
pub fn use_dir(dir: PathBuf) {
    let _ = DIR.set(dir);
}

/// The icons folder: `FigCraft/Icons` in the platform's folder for app data (beside the suite's
/// font store). FigCraft's own folder: it is read and written outside any automation roots
/// ([`fa::app_owned`]), with names no command chooses.
pub fn dir() -> Option<PathBuf> {
    if let Some(dir) = DIR.get() {
        return Some(dir.clone());
    }
    // This crate's tests never touch the user's icons.
    if cfg!(test) {
        return Some(std::env::temp_dir().join(format!("figcraft-icons-tests-{}", std::process::id())));
    }
    let store = craft_font_catalog::font_store_dir(&craft_font_catalog::FontEnv::from_process())?;
    Some(store.with_file_name("FigCraft").join("Icons"))
}

pub fn library(id: &str) -> Option<&'static Library> {
    LIBRARIES.iter().find(|l| l.id == id)
}

/// Whether `lib`'s icons are on this computer.
pub fn installed(lib: &Library) -> bool {
    dir().is_some_and(|d| fa::app_owned(|| fa::is_dir(d.join(lib.id).join(lib.variants[0]))))
}

/// The names of `lib`'s icons in `variant`, sorted (empty when it isn't installed).
pub fn names(lib: &'static Library, variant: &str) -> Arc<[String]> {
    let mut cache = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
    let cache = cache.get_or_insert_with(HashMap::new);
    if let Some(found) = cache.get(&(lib.id, variant.to_string())) {
        return found.clone();
    }
    let mut list: Vec<String> = dir()
        .and_then(|d| fa::app_owned(|| fa::read_dir(d.join(lib.id).join(variant))).ok())
        .into_iter()
        .flatten()
        .filter_map(|p| p.file_name()?.to_str()?.strip_suffix(".svg").filter(|n| is_name(n)).map(str::to_string))
        .collect();
    list.sort();
    let list: Arc<[String]> = list.into();
    // An empty list isn't kept: the library may be put there while FigCraft runs.
    if !list.is_empty() {
        cache.insert((lib.id, variant.to_string()), list.clone());
    }
    list
}

/// The names in `names` holding every word of `query` (any case).
pub fn search<'a>(names: &'a [String], query: &str) -> Vec<&'a str> {
    let q = query.to_lowercase();
    let words: Vec<&str> = q.split(|c: char| c.is_whitespace() || c == '-').filter(|w| !w.is_empty()).collect();
    names.iter().filter(|n| words.iter().all(|w| n.contains(w))).map(String::as_str).collect()
}

/// Icon `name` of `lib` in `variant` as SVG drawn in `color`.
pub fn svg(lib: &Library, variant: &str, name: &str, color: Color) -> std::result::Result<String, String> {
    if !lib.variants.contains(&variant) {
        return Err(format!("{} has no variant `{variant}`; it has {}", lib.name, lib.variants.join(", ")));
    }
    if !is_name(name) {
        return Err(format!("`{name}` is not an icon name"));
    }
    if !installed(lib) {
        return Err(format!("{} isn't in FigCraft's icons folder (icons.libraries says where that is)", lib.name));
    }
    let path = dir().ok_or("this system has no folder for app data")?.join(lib.id).join(variant).join(format!("{name}.svg"));
    let bytes = fa::app_owned(|| fa::read_capped(&path, MAX_SVG)).map_err(|_| format!("{} has no icon `{name}` in {variant}", lib.name))?;
    let text = String::from_utf8(bytes).map_err(|_| format!("{}'s icon `{name}` isn't text", lib.name))?;
    Ok(text.replace("currentColor", &color.to_css_hex()))
}

/// Icon `name` drawn in `color`, alone in a document of its own (the Icons tab's tiles).
pub fn preview(lib: &Library, variant: &str, name: &str, color: Color) -> Option<(figcraft_doc::Document, figcraft_doc::NodeId)> {
    let text = svg(lib, variant, name, color).ok()?;
    let mut doc = figcraft_doc::Document::new(name);
    let page = doc.current_page?;
    let id = figcraft_svg::import_svg(&mut doc, text.as_bytes(), page, 0.0, 0.0, name).ok()?;
    Some((doc, id))
}

fn lib_param(cmd: &str, p: &Value) -> Result<&'static Library> {
    let id = req_string(cmd, p, "library")?;
    library(&id).ok_or_else(|| bad(cmd, format!("no icon library `{id}`; there are {}", LIBRARIES.map(|l| l.id).join(", "))))
}

fn state_json(lib: &Library) -> Value {
    json!({"id": lib.id, "name": lib.name, "licence": lib.licence, "variants": lib.variants, "installed": installed(lib)})
}

/// `icons.libraries`: the libraries known by name, which are on this computer and where they go.
fn libraries_cmd() -> Value {
    let folder = dir().map(|d| d.to_string_lossy().into_owned());
    json!({"folder": folder, "libraries": LIBRARIES.iter().map(state_json).collect::<Vec<_>>()})
}

/// `icons.search`: icon names matching a query, in the installed libraries.
fn search_cmd(_: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "icons.search";
    // Without a library, a variant only some libraries have searches just those.
    let libs: Vec<&'static Library> = match (p.get("library"), string(p, "variant")) {
        (Some(_), _) => vec![lib_param(CMD, p)?],
        (None, Some(v)) => LIBRARIES.iter().filter(|l| installed(l) && l.variants.contains(&v.as_str())).collect(),
        (None, None) => LIBRARIES.iter().filter(|l| installed(l)).collect(),
    };
    let query = string(p, "query").unwrap_or_default();
    let limit = num(p, "limit").map_or(200, |n| n.clamp(1.0, 2000.0) as usize);
    let mut icons = Vec::new();
    let mut total = 0;
    for lib in libs {
        let variant = string(p, "variant").unwrap_or_else(|| lib.variants[0].to_string());
        if !lib.variants.contains(&variant.as_str()) {
            return Err(bad(CMD, format!("{} has no variant `{variant}`; it has {}", lib.name, lib.variants.join(", "))));
        }
        let names = names(lib, &variant);
        let found = search(&names, &query);
        total += found.len();
        icons.extend(found.into_iter().take(limit.saturating_sub(icons.len())).map(|n| json!({"library": lib.id, "variant": variant, "name": n})));
    }
    Ok(json!({"icons": icons, "total": total}))
}

/// `icons.insert`: an icon as a frame of vector layers, centred on a point.
fn insert(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "icons.insert";
    let lib = lib_param(CMD, p)?;
    let variant = string(p, "variant").unwrap_or_else(|| lib.variants[0].to_string());
    let name = req_string(CMD, p, "name")?;
    let size = num(p, "size").unwrap_or(24.0);
    if !(1.0..=4096.0).contains(&size) {
        return Err(bad(CMD, "`size` is from 1 to 4096"));
    }
    let color = match string(p, "color") {
        Some(c) => Color::from_hex_or_name(&c).ok_or_else(|| bad(CMD, format!("`{c}` is not a colour")))?,
        None => Color::BLACK,
    };
    let text = svg(lib, &variant, &name, color).map_err(|e| bad(CMD, e))?;
    let page = s.page()?;
    let center = s.ds().map(|d| (d.view.cx, d.view.cy)).unwrap_or((0.0, 0.0));
    let (x, y) = (num(p, "x").unwrap_or(center.0), num(p, "y").unwrap_or(center.1));
    let doc = s.doc_mut()?;
    let id = figcraft_svg::import_svg(doc, text.as_bytes(), page, 0.0, 0.0, &name).map_err(|e| bad(CMD, e.to_string()))?;
    let side = doc.get(id).map(|n| n.width.max(n.height))?;
    if side > 0.0 {
        crate::cmd::arrange::scale_node(doc, id, size / side)?;
    }
    let n = doc.get_mut(id)?;
    n.transform = figcraft_geom::Affine::translate(((x - n.width / 2.0).round(), (y - n.height / 2.0).round()));
    s.set_selection(vec![id]);
    Ok(json!({"id": id}))
}

/// The icon library commands.
pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "icons.libraries",
            "Icon libraries",
            "{}  the icon libraries (Phosphor Icons, Bootstrap Icons, Hugeicons Free, Tabler Icons, Lucide), whether each is on this computer, and the folder they are kept in as <library>/<variant>/<name>.svg → {folder, libraries: [{id, name, licence, variants, installed}]}",
            false,
            |_, _| Ok(libraries_cmd())
        ),
        spec!(
            "icons.search",
            "Search icons",
            "{query? (words the name holds; empty: all), library? (default: every installed one), variant? (default: the library's first), limit? (default 200, at most 2000)}  icons of the installed libraries by name → {icons: [{library, variant, name}], total}",
            false,
            search_cmd
        ),
        spec!(
            "icons.insert",
            "Insert icon",
            "{library, name, variant? (Phosphor: regular|thin|light|bold|fill|duotone; Bootstrap and Tabler: regular|fill; Hugeicons Free and Lucide: regular), size? (px, 1–4096, default 24), color? (hex or CSS name, default black), x?, y? (its centre; default: the middle of the view)}  places an installed icon as a frame of vector layers on the current page and selects it → {id}",
            true,
            insert
        ),
        sketch::spec(),
    ]
}

#[cfg(test)]
#[path = "icons_tests.rs"]
mod tests;
