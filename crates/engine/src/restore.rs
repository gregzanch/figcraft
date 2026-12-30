//! Session restore (milestone M12): the app comes back the way it was left.
//!
//! The interface keeps a [`SavedSession`] with the preferences ([`Prefs::session`](crate::Prefs)),
//! written whenever it changes: each window's place on screen and panels, its tabs in order and
//! the one in front. A tab is a saved file (its path), or a branch of a saved file (the file's path
//! and the branch's id). Documents that were never saved aren't in it: unsaved work is the recovery
//! copies' job. Tabs of files on a server, which other versions of FigCraft save, are left out.
//!
//! `session.restore` opens the tabs again and asks the interface to put them in their windows.
//! Anything may be in a preferences file: [`SavedSession::read`] keeps what is usable, within
//! limits, and never fails.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};

use crate::cmd::CommandSpec;
use crate::{DocState, Result, Session, ViewState, bad, spec};

/// Most windows and most tabs in a window a saved session holds.
pub const MAX_WINDOWS: usize = 16;
pub const MAX_TABS: usize = 100;

/// A window's sides, in screen points: anything outside isn't a window anyone left.
const SIDE: std::ops::RangeInclusive<f32> = 100.0..=16_384.0;
const FAR: f32 = 1_000_000.0;
/// The pixels a point a screen can have.
const SCALE: std::ops::RangeInclusive<f32> = 0.25..=16.0;

/// The windows the app had open, the main window first.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct SavedSession {
    pub windows: Vec<SavedWindow>,
}

/// A window: where it was (the interface checks it against the screens there are now), its
/// panels and its tabs.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedWindow {
    /// `[x, y, width, height]` while it was neither maximized nor full screen (screen points).
    pub rect: Option<[f32; 4]>,
    pub maximized: bool,
    pub fullscreen: bool,
    /// The screen it was on, `[x, y, width, height]`.
    pub monitor: Option<[f32; 4]>,
    /// The pixels a point of the screen it was on (the interface's size included): `rect` and
    /// `monitor` are in that screen's points. `None` (a session kept before scales were): both
    /// are in the main window's points.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<f32>,
    pub tabs: Vec<SavedTab>,
    /// Which of `tabs` was in front.
    pub front: usize,
    /// The side panels' tabs (the interface's own names) and widths.
    pub left_tab: String,
    pub right_tab: String,
    pub left_collapsed: bool,
    pub panel_widths: Option<[f32; 2]>,
    /// Its tab groups, which `tabs` name by their place here.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<SavedGroup>,
}

/// A window's tab group.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct SavedGroup {
    pub name: String,
    pub color: String,
    pub folded: bool,
}

impl SavedGroup {
    fn read(v: &Value) -> Option<Self> {
        v.as_object()?;
        let name: String =
            v.get("name").and_then(Value::as_str).unwrap_or_default().chars().filter(|c| !c.is_control()).take(crate::tab_groups::MAX_NAME).collect();
        let color = v.get("color").and_then(Value::as_str).and_then(crate::tab_groups::color).unwrap_or(crate::tab_groups::COLORS[0]);
        Some(Self { name, color: color.into(), folded: v.get("folded").and_then(Value::as_bool).unwrap_or(false) })
    }
}

/// A tab: a saved file, or a branch of one.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct SavedTab {
    pub path: String,
    /// The branch of the file at `path` the tab shows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The page shown (its place among the file's pages).
    pub page: usize,
    /// The view: the page point at the centre, and the zoom.
    pub view: Option<[f64; 3]>,
    /// Its tab group, by its place among the window's `groups`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<usize>,
}

/// `n` finite numbers.
fn numbers<const N: usize>(v: Option<&Value>) -> Option<[f64; N]> {
    let list = v?.as_array().filter(|a| a.len() == N)?;
    let mut out = [0.0; N];
    for (slot, n) in out.iter_mut().zip(list) {
        *slot = n.as_f64().filter(|n| n.is_finite())?;
    }
    Some(out)
}

/// A rectangle a window or a screen can have: on a sane part of the plane, neither empty nor huge.
fn rect(v: Option<&Value>) -> Option<[f32; 4]> {
    let r = numbers::<4>(v)?.map(|n| n as f32);
    (r[0].abs() <= FAR && r[1].abs() <= FAR && SIDE.contains(&r[2]) && SIDE.contains(&r[3])).then_some(r)
}

/// A short text without control characters (`None`: not one, or longer than `max`).
fn text(v: Option<&Value>, max: usize) -> Option<String> {
    v?.as_str().filter(|s| !s.is_empty() && s.len() <= max && !s.contains(char::is_control)).map(str::to_string)
}

/// An id: letters, digits, `-` and `_`, at most 64 of them.
fn id(v: Option<&Value>) -> Option<String> {
    text(v, 64).filter(|f| f.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
}

impl SavedTab {
    fn read(v: &Value) -> Option<Self> {
        let path = text(v.get("path"), 4096)?;
        let branch = id(v.get("branch"));
        let page = v.get("page").and_then(Value::as_u64).map_or(0, |p| p.min(100_000) as usize);
        let far = |n: f64| n.clamp(-1e9, 1e9);
        let view = numbers::<3>(v.get("view")).map(|[x, y, z]| [far(x), far(y), z.clamp(ViewState::MIN_ZOOM, ViewState::MAX_ZOOM)]);
        // Checked against the window's groups when it is read.
        let group = v.get("group").and_then(Value::as_u64).and_then(|g| usize::try_from(g).ok());
        Some(Self { path, branch, page, view, group })
    }

    /// The same file (and branch) as `other`.
    fn is(&self, other: &SavedTab) -> bool {
        self.path == other.path && self.branch == other.branch
    }

    /// The file's name, for a message.
    fn name(&self) -> String {
        std::path::Path::new(&self.path).file_name().map_or_else(|| self.path.clone(), |f| f.to_string_lossy().into_owned())
    }
}

impl SavedWindow {
    fn read(v: &Value) -> Option<Self> {
        v.as_object()?;
        let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
        let mut tabs: Vec<SavedTab> = Vec::new();
        let listed = v.get("tabs").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        // The tab in front keeps its place when tabs before it are dropped.
        let asked = v.get("front").and_then(Value::as_u64).unwrap_or(0);
        let mut front = 0;
        for (i, tab) in listed.iter().take(4 * MAX_TABS).enumerate() {
            let Some(tab) = SavedTab::read(tab).filter(|t| tabs.len() < MAX_TABS && !tabs.iter().any(|o| o.is(t))) else { continue };
            if i as u64 <= asked {
                front = tabs.len();
            }
            tabs.push(tab);
        }
        let listed = v.get("groups").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        // A malformed group is skipped; tabs keep naming the groups they named (by their saved place).
        let mut groups: Vec<SavedGroup> = Vec::new();
        let places: Vec<Option<usize>> = listed
            .iter()
            .take(MAX_TABS)
            .map(|g| {
                let g = SavedGroup::read(g)?;
                groups.push(g);
                Some(groups.len() - 1)
            })
            .collect();
        for tab in &mut tabs {
            tab.group = tab.group.and_then(|g| places.get(g).copied().flatten());
        }
        Some(Self {
            rect: rect(v.get("rect")),
            maximized: flag("maximized"),
            fullscreen: flag("fullscreen"),
            monitor: rect(v.get("monitor")),
            scale: v.get("scale").and_then(Value::as_f64).map(|s| s as f32).filter(|s| SCALE.contains(s)),
            tabs,
            front,
            left_tab: text(v.get("leftTab"), 32).unwrap_or_default(),
            right_tab: text(v.get("rightTab"), 32).unwrap_or_default(),
            left_collapsed: flag("leftCollapsed"),
            panel_widths: numbers::<2>(v.get("panelWidths")).map(|w| w.map(|w| (w as f32).clamp(0.0, 10_000.0))),
            groups,
        })
    }
}

impl SavedSession {
    /// What of `v` is a usable saved session (nothing, for anything else).
    pub fn read(v: &Value) -> Self {
        let listed = v.get("windows").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        Self { windows: listed.iter().take(4 * MAX_WINDOWS).filter_map(SavedWindow::read).take(MAX_WINDOWS).collect() }
    }

    /// How many tabs it would open.
    pub fn tabs(&self) -> usize {
        self.windows.iter().map(|w| w.tabs.len()).sum()
    }
}

impl<'de> Deserialize<'de> for SavedSession {
    /// Junk here never costs the other preferences.
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        Ok(Value::deserialize(d).map(|v| Self::read(&v)).unwrap_or_default())
    }
}

/// A restored window for the interface to place: what was saved of it, its tabs that are open
/// (documents, in order) and the one in front.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub saved: SavedWindow,
    pub docs: Vec<u64>,
    pub front: Option<u64>,
}

/// What a session knows about restoring.
#[derive(Default)]
pub struct State {
    /// The session of the last run, when this run started without restoring it: what
    /// `session.restore` brings back (once).
    pub last: Option<SavedSession>,
    /// The windows `session.restore` opened the tabs of, until the interface places them, and
    /// how many files were gone.
    pub placing: Option<(Vec<Placed>, usize)>,
}

/// Show `tab`'s page and view in its document.
fn show(ds: &mut DocState, tab: &SavedTab) {
    let page = ds.doc.pages.get(tab.page).copied().filter(|p| !ds.doc.is_divider(*p));
    if page.is_some_and(|p| p != ds.page) {
        ds.selection.clear();
    }
    let shown = page.unwrap_or(ds.page);
    ds.show_views(page, tab.view.map(|[cx, cy, zoom]| (shown, (cx, cy, zoom))));
}

impl Session {
    /// Open document `d` as a tab of a saved session (`None`: one that was never saved, or a
    /// branch of one).
    pub fn saved_tab(&self, d: &DocState) -> Option<SavedTab> {
        let page = d.doc.pages.iter().position(|p| *p == d.page).unwrap_or(0);
        let view = Some([d.view.cx, d.view.cy, d.view.zoom]);
        if let Some((main, branch)) = &d.branch_of {
            // A branch tab opens again from its file.
            let path = self.docs.iter().find(|m| m.uid == *main)?.path.clone()?;
            return Some(SavedTab { path, branch: Some(branch.clone()), page, view, group: None });
        }
        Some(SavedTab { path: d.path.clone()?, branch: None, page, view, group: None })
    }

    /// A window's open tabs `open` for a saved session: with them, which is in front (`active`) and
    /// its tab groups in the order they come, each tab naming the place of its group there.
    pub fn saved_window_tabs(&self, open: Vec<(u64, SavedTab)>, active: Option<u64>) -> (Vec<SavedTab>, Option<usize>, Vec<SavedGroup>) {
        let front = open.iter().position(|(uid, _)| Some(*uid) == active);
        let (mut ids, mut groups): (Vec<u64>, Vec<SavedGroup>) = (Vec::new(), Vec::new());
        let mut out = Vec::with_capacity(open.len());
        for (uid, mut tab) in open {
            tab.group = self.tab_groups.of(uid).map(|g| {
                ids.iter().position(|i| *i == g.id).unwrap_or_else(|| {
                    groups.push(SavedGroup { name: g.name.clone(), color: g.color.into(), folded: g.folded });
                    ids.push(g.id);
                    groups.len() - 1
                })
            });
            out.push(tab);
        }
        (out, front, groups)
    }

    /// Move open document `uid` to just after document `after` (`None`: before every other).
    fn tab_after(&mut self, uid: u64, after: Option<u64>) {
        let active = self.docs.get(self.active).map(|d| d.uid);
        let Some(from) = self.docs.iter().position(|d| d.uid == uid) else { return };
        let d = self.docs.remove(from);
        let to = match after {
            Some(a) => self.docs.iter().position(|d| d.uid == a).map_or(self.docs.len(), |i| i + 1),
            None => 0,
        };
        self.docs.insert(to, d);
        self.active = self.docs.iter().position(|d| Some(d.uid) == active).unwrap_or(self.active);
    }
}

/// Open `tab`'s file (and its branch): its document, `None` when it is gone or can't be read.
fn open(s: &mut Session, tab: &SavedTab) -> Option<u64> {
    let was_open: Vec<u64> = s.docs.iter().map(|d| d.uid).collect();
    let opened = crate::cmd::file::open(s, &json!({"path": tab.path})).and_then(|r| {
        let at = r.get("index").or(r.get("document")).and_then(Value::as_u64);
        let Some(main) = at.and_then(|i| s.docs.get(i as usize)).map(|d| d.uid) else { return Ok(None) };
        let Some(branch) = &tab.branch else { return Ok(Some(main)) };
        match crate::branches::open_tab(s, main, branch) {
            Ok(i) => Ok(s.docs.get(i).map(|d| d.uid)),
            Err(e) => {
                // The file was opened only for its branch: it isn't a tab of the session.
                if !was_open.contains(&main) {
                    let active = s.docs.get(s.active).map(|d| d.uid).filter(|u| *u != main);
                    s.docs.retain(|d| d.uid != main);
                    s.active = active.and_then(|u| s.docs.iter().position(|d| d.uid == u)).unwrap_or(s.docs.len().saturating_sub(1));
                }
                Err(e)
            }
        }
    });
    opened.unwrap_or_else(|e| {
        log::info!("session restore: {e}");
        None
    })
}

fn restore(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "session.restore";
    let saved = match p.get("session") {
        None | Some(Value::Null) => s.restore.last.take().unwrap_or_else(|| s.prefs.session.clone()),
        Some(v) if v.is_object() => SavedSession::read(v),
        Some(_) => return Err(bad(CMD, "`session` must be a saved session: {windows: [{tabs: [{path, branch?}]}]}")),
    };
    let was_open: Vec<u64> = s.docs.iter().map(|d| d.uid).collect();
    let (mut windows, mut missing, mut opened) = (Vec::new(), Vec::new(), 0);
    // The tabs take the saved order: each after the one placed before it.
    let (mut front_doc, mut last) = (None, None);
    for w in &saved.windows {
        let (mut docs, mut front) = (Vec::new(), None);
        // Its groups, for its tabs to join (one none of them came back to is gone again).
        let color = |c: &str| crate::tab_groups::color(c).unwrap_or(crate::tab_groups::COLORS[0]);
        let groups: Vec<u64> = w.groups.iter().map(|g| s.tab_groups.create(&[], g.name.clone(), Some(color(&g.color)), g.folded)).collect();
        let group_of = |tab: &SavedTab| tab.group.and_then(|g| groups.get(g)).copied();
        for (i, tab) in w.tabs.iter().enumerate() {
            let Some(uid) = open(s, tab) else {
                missing.push(tab.name());
                continue;
            };
            // A file is a tab of one window: the first that lists it.
            if docs.contains(&uid) || windows.iter().any(|w: &Placed| w.docs.contains(&uid)) {
                continue;
            }
            if !was_open.contains(&uid) {
                opened += 1;
                if let Some(ds) = s.docs.iter_mut().find(|d| d.uid == uid) {
                    show(ds, tab);
                }
            }
            s.tab_after(uid, last);
            if let Some(id) = group_of(tab) {
                s.tab_groups.add(id, &[uid]);
            }
            docs.push(uid);
            last = Some(uid);
            if i == w.front {
                front = Some(uid);
            }
        }
        front_doc = front_doc.or(front).or(docs.first().copied());
        windows.push(Placed { saved: w.clone(), docs, front });
    }
    s.normalize_tab_groups();
    if let Some(i) = front_doc.and_then(|u| s.docs.iter().position(|d| d.uid == u)) {
        s.active = i;
    }
    let out = json!({"windows": windows.len(), "opened": opened, "missing": missing});
    if !windows.is_empty() {
        s.restore.placing = Some((windows, missing.len()));
        s.request_ui(CMD, json!({}));
    }
    Ok(out)
}

pub fn specs() -> Vec<CommandSpec> {
    vec![spec!(
        "session.restore",
        "Restore last session",
        "{session? (a saved session, {windows: [{tabs: [{path, branch?, page?, view?: [cx, cy, zoom], group? (its place in groups)], front?, groups?: [{name, color, folded}] (its tab groups), rect?: [x, y, width, height], scale? (pixels a point of its screen: rect is in its points; without it, in the main window's), maximized?, fullscreen?}]}; default: the one kept with the preferences, or the last run's when this run started without it)} → {windows, opened (tabs opened now), missing: [names of files that are gone]}: opens the saved windows' tabs again in order, with their page and view (a file that is open already is used as it is), and the app puts them in their windows where they were (a window that would be off every screen moves onto one). Headless (CLI, MCP): the tabs only",
        false,
        restore
    )]
}
