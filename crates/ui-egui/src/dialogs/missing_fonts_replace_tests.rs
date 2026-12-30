//! Replace in the Missing fonts window: the family picked takes the missing one's place, and the
//! window lists what is still missing.

use figcraft_engine::Session;
use serde_json::json;

use super::replace;
use crate::layers_drag_tests::Ui;

/// An installed family, once the installed fonts are indexed (as the desktop app does at startup).
fn installed() -> Option<String> {
    figcraft_text::scan_system_fonts();
    figcraft_text::family_names().into_iter().next()
}

fn listed(u: &Ui) -> Vec<String> {
    let shown = u.app.inspect()["missingFonts"]["families"].clone();
    shown.as_array().into_iter().flatten().map(|f| f["family"].as_str().unwrap_or_default().to_string()).collect()
}

#[test]
fn replacing_a_family_takes_it_off_the_list_in_one_undo_step() {
    let Some(to) = installed() else {
        eprintln!("skipped: no fonts on this machine");
        return;
    };
    let mut u = Ui::new(Session::new());
    for (i, family) in ["FigCraft Missing Swap", "FigCraft Missing Stay"].into_iter().enumerate() {
        u.app.run("text.create", json!({"text": "Hamburgefonstiv", "x": 0, "y": 40 * i, "props": {"fontFamily": family}}));
    }
    assert!(u.app.run("text.missingFonts", json!({})).is_some());
    u.frame(vec![]);
    assert_eq!(listed(&u), ["FigCraft Missing Stay", "FigCraft Missing Swap"]);
    let shown = u.frame_output(vec![]).shapes;
    assert_eq!(crate::import_report_tests::shown_texts(shown).iter().filter(|t| *t == "Replace…").count(), 2, "a Replace on each row");

    replace(&mut u.app, "FigCraft Missing Swap", &to);
    assert_eq!(listed(&u), ["FigCraft Missing Stay"], "the window lists what is still missing");
    let used: Vec<String> = u.app.session.execute("text.usedFonts", &json!({})).unwrap()["fonts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["family"].as_str().unwrap().to_string())
        .collect();
    assert!(used.contains(&to) && !used.iter().any(|f| f == "FigCraft Missing Swap"), "{used:?}");

    u.app.run("edit.undo", json!({}));
    u.frame(vec![]);
    assert_eq!(listed(&u), ["FigCraft Missing Stay", "FigCraft Missing Swap"], "one undo brings it back to the window");
}

#[test]
fn clicking_a_filtered_replacement_updates_both_layers() {
    let Some(to) = installed() else { return };
    let mut u = Ui::new(Session::new());
    for text in ["1", "100"] {
        u.app.run("text.create", json!({"text": text, "x": 0, "y": 0, "props": {"fontFamily": "FigCraft Missing Click"}}));
    }
    u.app.run("text.missingFonts", json!({}));
    crate::missing_fonts_tests::click_button(&mut u, "Replace…");
    u.frame(vec![egui::Event::Text(to.clone())]);
    crate::missing_fonts_tests::click_button(&mut u, &to);
    assert!(listed(&u).is_empty());
    let after = u.app.session.execute("text.usedFonts", &json!({})).unwrap();
    assert!(after["fonts"].as_array().unwrap().iter().any(|f| f["family"] == to));
    u.app.run("edit.undo", json!({}));
    u.frame(vec![]);
    assert_eq!(u.app.inspect()["missingFonts"]["families"][0]["layers"], 2);
}
