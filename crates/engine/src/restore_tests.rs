//! Session restore: a saved session survives the preferences file (and junk in it never costs the
//! other preferences, nor a panic); `session.restore` opens the tabs again in their order with
//! their page and view and the one in front, and skips files that are gone and says which; windows
//! keep their own tabs; the last run's session on offer is restored once; junk parameters are
//! refused or ignored; tabs of files on a server, which other versions save, are left out.

use serde_json::{Value, json};

use crate::restore::{MAX_TABS, MAX_WINDOWS, SavedGroup, SavedSession, SavedTab, SavedWindow};
use crate::{Prefs, Session};

/// A folder of saved files named `names`, and their paths.
fn files(test: &str, names: &[&str]) -> (std::path::PathBuf, Vec<String>) {
    let dir = std::env::temp_dir().join(format!("figcraft-restore-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = Session::empty();
    let paths = names
        .iter()
        .map(|n| {
            let path = dir.join(format!("{n}.figcraft")).to_string_lossy().into_owned();
            s.execute("file.new", &json!({"name": n})).unwrap();
            s.execute("page.add", &json!({"name": "Second"})).unwrap();
            s.execute("page.select", &json!({"index": 0})).unwrap();
            s.execute("file.saveAs", &json!({"path": path})).unwrap();
            path
        })
        .collect();
    (dir, paths)
}

fn tab(path: &str) -> SavedTab {
    SavedTab { path: path.into(), ..SavedTab::default() }
}

fn window(tabs: Vec<SavedTab>, front: usize) -> SavedWindow {
    SavedWindow { tabs, front, ..SavedWindow::default() }
}

fn names(s: &Session) -> Vec<String> {
    s.docs.iter().map(|d| d.doc.name.clone()).collect()
}

/// A session with `saved` kept in its preferences, as a new run has it.
fn run_with(saved: SavedSession) -> Session {
    let mut s = Session::empty();
    s.prefs.session = saved;
    s.prefs = serde_json::from_value(serde_json::to_value(&s.prefs).unwrap()).unwrap();
    s
}

#[test]
fn a_saved_session_survives_the_preferences_file() {
    let saved = SavedSession {
        windows: vec![
            SavedWindow {
                rect: Some([10.0, 20.0, 1200.0, 800.0]),
                maximized: true,
                fullscreen: false,
                monitor: Some([0.0, 0.0, 1920.0, 1080.0]),
                scale: Some(2.0),
                tabs: vec![
                    SavedTab { path: "C:/work/a.figcraft".into(), page: 2, view: Some([10.5, -4.0, 2.0]), group: Some(0), ..SavedTab::default() },
                    SavedTab { branch: Some("b1".into()), ..tab("C:/work/a.figcraft") },
                ],
                front: 1,
                left_tab: "assets".into(),
                right_tab: "inspect".into(),
                left_collapsed: true,
                panel_widths: Some([300.0, 280.0]),
                groups: vec![SavedGroup { name: "Work".into(), color: "red".into(), folded: true }],
            },
            window(vec![tab("/home/me/b.figcraft")], 0),
        ],
    };
    let s = run_with(saved.clone());
    assert_eq!(s.prefs.session, saved);
    assert_eq!(s.prefs.session.tabs(), 3);
}

#[test]
fn junk_in_a_saved_session_never_panics_or_costs_the_other_preferences() {
    let deep = (0..200).fold(json!(1), |v, _| json!([v]));
    let junk = [
        json!(null),
        json!(7),
        json!("windows"),
        json!([]),
        json!({"windows": 3}),
        json!({"windows": {"0": {}}}),
        json!({"windows": [null, 1, "w", [], {"tabs": "none"}, {"tabs": [null, 2, {}, {"path": 5}, {"path": ""}, {"file": "f"}, {"server": "http://x/", "file": "f"}]}]}),
        json!({"windows": [{"rect": [0, 0, 0, 0], "tabs": [{"path": "a"}]}, {"rect": [1e30, 0, 800, 600]}, {"rect": ["a", null, {}, []]}, {"rect": [0, 0, 1e9, 1e9]}, {"rect": [0, 0, 800]}]}),
        json!({"windows": [{"front": -4, "maximized": "yes", "fullscreen": 1, "leftTab": 9, "rightTab": "x".repeat(5000), "panelWidths": [1e300, -1e300], "tabs": [{"path": "a", "page": -1, "view": [0, 0]}, {"path": "b", "page": 1e99, "view": [1e308, -1e308, 0]}]}]}),
        json!({"windows": [{"tabs": [{"path": "a\u{0}b"}, {"path": "p".repeat(100_000)}, {"server": "wss://x/", "file": "bad id"}, {"server": "wss://x/", "file": "i".repeat(65)}]}]}),
        json!({"windows": deep}),
        json!({"windows": [{"scale": 0}, {"scale": -2}, {"scale": "2"}, {"scale": 1e9}, {"scale": 1e-9}, {"scale": null}]}),
    ];
    for j in &junk {
        let read = SavedSession::read(j);
        assert!(read.windows.len() <= MAX_WINDOWS);
        for w in &read.windows {
            assert!(w.tabs.is_empty() || w.front < w.tabs.len(), "{j}");
            assert!(w.rect.is_none_or(|r| r.iter().all(|n| n.is_finite()) && r[2] >= 100.0 && r[3] >= 100.0 && r[2] <= 16_384.0), "{j}");
            assert!(w.scale.is_none(), "a scale no screen has: {j}");
            for t in &w.tabs {
                assert!(!t.path.is_empty(), "{j}");
                assert!(t.view.is_none_or(|v| v.iter().all(|n| n.is_finite()) && v[2] > 0.0), "{j}");
            }
        }
        // The other preferences load whatever the session is.
        let prefs: Prefs = serde_json::from_value(json!({"theme": "dark", "session": j, "start_on_home": true})).unwrap();
        assert_eq!((prefs.theme.as_str(), prefs.start_on_home, &prefs.session), ("dark", true, &read));
    }
    // Zero-sized and absurd rectangles are dropped, their windows kept.
    let read = SavedSession::read(&junk[7]);
    assert_eq!(read.windows.len(), 5);
    assert!(read.windows.iter().all(|w| w.rect.is_none()));
    // Unusable tabs are skipped; the tab in front keeps its place among the ones kept.
    let read = SavedSession::read(&json!({"windows": [{"front": 3, "tabs": [{"path": "a"}, {}, {"path": "a"}, {"path": "b"}, {"path": "c"}]}]}));
    assert_eq!((read.windows[0].tabs.len(), read.windows[0].front), (3, 1));
    // Huge lists are cut to the limits.
    let many: Vec<Value> = (0..600).map(|i| json!({"path": format!("f{i}")})).collect();
    let windows: Vec<Value> = (0..200).map(|_| json!({"tabs": many})).collect();
    let read = SavedSession::read(&json!({"windows": windows}));
    assert_eq!((read.windows.len(), read.windows[0].tabs.len()), (MAX_WINDOWS, MAX_TABS));
    // A preferences file cut off anywhere is an error to read, never a panic.
    let whole = serde_json::to_string(&json!({"prefs": run_with(read).prefs})).unwrap();
    for cut in (0..whole.len().min(4000)).step_by(7).filter(|c| whole.is_char_boundary(*c)) {
        let _ = serde_json::from_str::<Value>(&whole[..cut]).map(|v| serde_json::from_value::<Prefs>(v["prefs"].clone()));
    }
}

#[test]
fn tabs_come_back_in_order_with_their_page_view_and_the_one_in_front() {
    let (dir, paths) = files("order", &["A", "B", "C"]);
    let saved = SavedSession {
        windows: vec![window(vec![tab(&paths[2]), SavedTab { page: 1, view: Some([40.0, -30.0, 3.0]), ..tab(&paths[0]) }, tab(&paths[1])], 1)],
    };
    let mut s = run_with(saved);
    let r = s.execute("session.restore", &json!({})).unwrap();
    assert_eq!(r, json!({"windows": 1, "opened": 3, "missing": []}));
    assert_eq!(names(&s), ["C", "A", "B"]);
    let front = s.ds().unwrap();
    assert_eq!(front.doc.name, "A", "the tab in front");
    assert_eq!(front.doc.pages.iter().position(|p| *p == front.page), Some(1), "its page");
    assert_eq!((front.view.cx, front.view.cy, front.view.zoom), (40.0, -30.0, 3.0), "its view");
    assert!(!front.is_dirty());
    // What the interface places: the window with its documents and the one in front.
    let (placed, missing) = s.restore.placing.take().unwrap();
    assert_eq!((placed.len(), missing), (1, 0));
    assert_eq!(placed[0].docs, s.docs.iter().map(|d| d.uid).collect::<Vec<_>>());
    assert_eq!(placed[0].front, Some(s.docs[1].uid));
    assert!(s.ui_requests.iter().any(|u| u.kind == "session.restore"));
    // The open tabs as a saved session again.
    let tabs: Vec<SavedTab> = s.docs.iter().filter_map(|d| s.saved_tab(d)).collect();
    assert_eq!(tabs.iter().map(|t| t.path.clone()).collect::<Vec<_>>(), [paths[2].clone(), paths[0].clone(), paths[1].clone()]);
    assert_eq!((tabs[1].page, tabs[1].view), (1, Some([40.0, -30.0, 3.0])));
    // Restoring again opens nothing twice; files open already are put in order.
    s.execute("doc.switch", &json!({"index": 2})).unwrap();
    let again = json!({"windows": [{"tabs": [{"path": paths[1]}, {"path": paths[0]}], "front": 0}]});
    let r = s.execute("session.restore", &json!({"session": again})).unwrap();
    assert_eq!((&r["opened"], names(&s)), (&json!(0), vec!["B".to_string(), "A".into(), "C".into()]));
    assert_eq!(s.ds().unwrap().doc.name, "B");
    // A document that was never saved isn't a tab of a saved session.
    s.execute("file.new", &json!({})).unwrap();
    assert_eq!(s.saved_tab(s.ds().unwrap()), None);
    let _ = std::fs::remove_dir_all(dir);
}

/// Tab groups come back with their name, colour and fold, around the same tabs; a group whose
/// files are all gone is gone too, and a tab naming a group that isn't there joins none.
#[test]
fn tab_groups_come_back_after_a_restart() {
    let (dir, paths) = files("groups", &["A", "B", "C", "D"]);
    let mut s = Session::empty();
    for p in &paths {
        s.execute("file.open", &json!({"path": p})).unwrap();
    }
    s.execute("tabGroup.create", &json!({"tabs": [1, 3], "name": "Review", "color": "purple", "folded": true})).unwrap();
    let open: Vec<(u64, SavedTab)> = s.docs.iter().filter_map(|d| Some((d.uid, s.saved_tab(d)?))).collect();
    let (mut tabs, _, groups) = s.saved_window_tabs(open, None);
    assert_eq!(groups, [SavedGroup { name: "Review".into(), color: "purple".into(), folded: true }]);
    assert_eq!(tabs.iter().map(|t| t.group).collect::<Vec<_>>(), [None, Some(0), Some(0), None]);
    tabs[0].group = Some(7);
    let gone = SavedGroup { name: "Gone".into(), ..groups[0].clone() };
    tabs.push(SavedTab { group: Some(1), ..tab(&dir.join("gone.figcraft").to_string_lossy()) });
    let mut s = run_with(SavedSession { windows: vec![SavedWindow { tabs, groups: vec![groups[0].clone(), gone], ..SavedWindow::default() }] });
    s.execute("session.restore", &json!({})).unwrap();
    let r = s.execute("tabGroup.list", &json!({})).unwrap();
    assert_eq!(r["groups"].as_array().map(Vec::len), Some(1));
    let g = &r["groups"][0];
    assert_eq!((g["name"].as_str(), g["color"].as_str(), g["folded"].as_bool()), (Some("Review"), Some("purple"), Some(true)));
    let grouped: Vec<String> = g["tabs"].as_array().unwrap().iter().map(|i| s.docs[i.as_u64().unwrap() as usize].doc.name.clone()).collect();
    assert_eq!(grouped, ["B", "D"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn files_that_are_gone_are_skipped_and_named() {
    let (dir, paths) = files("missing", &["A", "B", "C"]);
    std::fs::remove_file(&paths[0]).unwrap();
    std::fs::write(&paths[2], b"not a file of ours").unwrap();
    let saved = SavedSession { windows: vec![window(paths.iter().map(|p| tab(p)).collect(), 0)] };
    let mut s = run_with(saved);
    let r = s.execute("session.restore", &json!({})).unwrap();
    assert_eq!(r, json!({"windows": 1, "opened": 1, "missing": ["A.figcraft", "C.figcraft"]}));
    assert_eq!(names(&s), ["B"]);
    assert_eq!(s.restore.placing.as_ref().map(|p| p.1), Some(2), "the interface says how many");
    // The tab in front was gone: the first one that opened shows.
    assert_eq!(s.ds().unwrap().doc.name, "B");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn windows_keep_their_own_tabs() {
    let (dir, paths) = files("windows", &["A", "B", "C"]);
    let saved = SavedSession {
        windows: vec![
            SavedWindow { rect: Some([0.0, 0.0, 1000.0, 700.0]), ..window(vec![tab(&paths[0])], 0) },
            // (A file listed in two windows is a tab of the first.)
            SavedWindow {
                rect: Some([200.0, 100.0, 900.0, 600.0]),
                maximized: true,
                ..window(vec![tab(&paths[1]), tab(&paths[2]), tab(&paths[0])], 1)
            },
        ],
    };
    let mut s = run_with(saved.clone());
    let r = s.execute("session.restore", &json!({})).unwrap();
    assert_eq!((&r["windows"], &r["opened"]), (&json!(2), &json!(3)));
    let (placed, _) = s.restore.placing.take().unwrap();
    let uid = |n: &str| s.docs.iter().find(|d| d.doc.name == n).unwrap().uid;
    assert_eq!((placed[0].docs.clone(), placed[0].front), (vec![uid("A")], Some(uid("A"))));
    assert_eq!((placed[1].docs.clone(), placed[1].front), (vec![uid("B"), uid("C")], Some(uid("C"))));
    assert_eq!(placed[1].saved, saved.windows[1]);
    assert_eq!(s.ds().unwrap().doc.name, "A", "the main window's tab in front is the session's");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_last_runs_session_on_offer_is_restored_once() {
    let (dir, paths) = files("offer", &["A", "B"]);
    // This run started without restoring: its own session is what the preferences hold now.
    let mut s = run_with(SavedSession { windows: vec![window(vec![tab(&paths[1])], 0)] });
    s.restore.last = Some(SavedSession { windows: vec![window(vec![tab(&paths[0])], 0)] });
    s.execute("session.restore", &json!({})).unwrap();
    assert_eq!(names(&s), ["A"]);
    assert!(s.restore.last.is_none());
    s.execute("session.restore", &json!({})).unwrap();
    assert_eq!(names(&s), ["B", "A"], "then the one kept with the preferences");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn junk_parameters_are_refused_or_ignored() {
    let (dir, paths) = files("sweep", &["A"]);
    let mut s = run_with(SavedSession { windows: vec![window(vec![tab(&paths[0])], 0)] });
    for j in [json!(7), json!("all"), json!([1, 2]), json!(true)] {
        assert!(s.execute("session.restore", &json!({"session": j})).unwrap_err().to_string().contains("saved session"));
    }
    assert!(s.docs.is_empty() && s.restore.placing.is_none());
    for j in [json!({}), json!({"windows": 5}), json!({"windows": [{"tabs": [{"path": 3}, {"path": "no/such/file.figcraft"}]}]})] {
        let r = s.execute("session.restore", &json!({"session": j})).unwrap();
        assert_eq!(r["opened"], 0, "{j}");
    }
    assert!(s.docs.is_empty());
    // Nothing saved: nothing to do, and nothing asked of the interface.
    let mut empty = Session::empty();
    assert_eq!(empty.execute("session.restore", &json!(null)).unwrap(), json!({"windows": 0, "opened": 0, "missing": []}));
    assert!(empty.ui_requests.is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

/// A malformed saved group is skipped without shifting the groups after it onto other tabs.
#[test]
fn a_malformed_saved_group_leaves_the_others_on_their_tabs() {
    let saved: SavedSession = serde_json::from_value(json!({"windows": [{
        "tabs": [{"path": "/work/a.figcraft", "group": 0}, {"path": "/work/b.figcraft", "group": 1}],
        "groups": ["junk", {"name": "Good", "color": "blue", "folded": false}]
    }]}))
    .unwrap();
    let w = &saved.windows[0];
    assert_eq!(w.groups.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["Good"]);
    assert_eq!(w.tabs.iter().map(|t| t.group).collect::<Vec<_>>(), [None, Some(0)]);
}

#[test]
fn a_branch_tab_comes_back_after_a_restart() {
    let (dir, paths) = files("branch", &["A"]);
    let mut s = Session::empty();
    s.execute("file.open", &json!({"path": paths[0]})).unwrap();
    let id = s.execute("branch.create", &json!({"name": "Try"})).unwrap()["id"].as_str().unwrap().to_string();
    s.execute("page.select", &json!({"index": 1})).unwrap();
    s.execute("doc.switch", &json!({"index": 0})).unwrap();
    s.execute("file.save", &json!({})).unwrap();
    let tabs: Vec<SavedTab> = s.docs.iter().filter_map(|d| s.saved_tab(d)).collect();
    assert_eq!(tabs.len(), 2, "the branch tab is kept");
    assert_eq!((tabs[1].path.as_str(), tabs[1].branch.as_deref(), tabs[1].page), (paths[0].as_str(), Some(id.as_str()), 1));

    // The next run: the file and its branch, in their tabs, the branch in front on its page.
    let mut s = run_with(SavedSession { windows: vec![window(tabs, 1)] });
    let r = s.execute("session.restore", &json!({})).unwrap();
    assert_eq!(r, json!({"windows": 1, "opened": 2, "missing": []}));
    let main = s.docs[0].uid;
    assert_eq!(s.docs.iter().map(|d| d.branch_of.clone()).collect::<Vec<_>>(), [None, Some((main, id.clone()))]);
    let front = s.ds().unwrap();
    assert_eq!((front.branch_of.is_some(), front.doc.pages.iter().position(|p| *p == front.page)), (true, Some(1)));

    // A branch that is gone is a missing tab, not a crash.
    let gone = json!({"windows": [{"tabs": [{"path": paths[0], "branch": "nope"}]}]});
    let mut s = Session::empty();
    let r = s.execute("session.restore", &json!({"session": gone})).unwrap();
    assert_eq!(r["missing"], json!(["A.figcraft"]));
    assert!(s.docs.is_empty(), "its file, opened only for the branch, doesn't stay open");
    // A file that was open already stays open.
    s.execute("file.open", &json!({"path": paths[0]})).unwrap();
    s.execute("session.restore", &json!({"session": gone})).unwrap();
    assert_eq!(names(&s), ["A"]);
    let _ = std::fs::remove_dir_all(dir);
}

/// A window an earlier version saved with files of a server beside those of this computer: the
/// server's tabs are left out, the others come back with their group, and the tab in front.
#[test]
fn a_saved_windows_tabs_of_a_server_are_left_out() {
    let (dir, paths) = files("server-tabs", &["A", "B"]);
    let window = json!({"windows": [{
        "front": 2,
        "tabs": [
            {"server": "wss://share.example/", "file": "f1", "group": 0, "page": 0},
            {"path": paths[0], "page": 0},
            {"path": paths[1], "page": 1, "group": 0},
            {"server": "wss://share.example/", "file": "f2"},
        ],
        "groups": [{"name": "Work", "color": "red", "folded": false}],
    }, {"tabs": [{"server": "wss://share.example/", "file": "f3"}]}]});
    let prefs: Prefs = serde_json::from_value(json!({"session": window})).unwrap();
    assert_eq!(prefs.session.tabs(), 2);
    let mut s = Session::empty();
    s.prefs = prefs;
    let r = s.execute("session.restore", &json!({})).unwrap();
    assert_eq!((&r["opened"], &r["missing"]), (&json!(2), &json!([])));
    assert_eq!(names(&s), ["A", "B"]);
    assert_eq!(s.ds().unwrap().doc.name, "B", "the tab in front");
    let groups = s.execute("tabGroup.list", &json!({})).unwrap();
    assert_eq!((&groups["groups"][0]["name"], &groups["groups"][0]["tabs"]), (&json!("Work"), &json!([1])));
    let _ = std::fs::remove_dir_all(dir);
}
