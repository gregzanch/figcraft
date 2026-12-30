//! Undo and redo of the page shown (#3421): they take back the newest step of that page, on its
//! own when steps of other pages came after it, and never move to another page;
//! `scope: "file"` keeps the file's history, which goes to the step's page.

use figcraft_doc::NodeId;
use serde_json::{Value, json};

use crate::Session;

fn ex(s: &mut Session, cmd: &str, p: Value) -> Value {
    s.execute(cmd, &p).unwrap_or_else(|e| panic!("{cmd}: {e}"))
}

fn id_of(v: &Value) -> NodeId {
    NodeId(v["id"].as_u64().unwrap())
}

fn rect(s: &mut Session, x: f64) -> NodeId {
    id_of(&ex(s, "shape.rectangle", json!({"x": x, "y": 0, "width": 10, "height": 10})))
}

fn select(s: &mut Session, page: NodeId) {
    ex(s, "page.select", json!({"id": page}));
}

fn has(s: &Session, id: NodeId) -> bool {
    s.doc().unwrap().contains(id)
}

/// A file with pages One (shown) and Two and no undo steps, as when it is opened.
fn two_pages() -> (Session, NodeId, NodeId) {
    let mut s = Session::new();
    let one = s.page().unwrap();
    let two = id_of(&ex(&mut s, "page.add", json!({"name": "Two"})));
    select(&mut s, one);
    s.ds_mut().unwrap().history.undo.clear();
    (s, one, two)
}

/// The reported case: with nothing of its own left, undo stays on the page and leaves the other
/// page's edits alone, saying where the file's next step is.
#[test]
fn undo_stops_at_the_end_of_the_page_s_steps_without_moving() {
    let (mut s, one, two) = two_pages();
    let on_one = rect(&mut s, 0.0);
    select(&mut s, two);
    let on_two = rect(&mut s, 0.0);
    assert_eq!(ex(&mut s, "edit.undo", json!({}))["undone"], true);
    assert!(!has(&s, on_two), "the page's own step is taken back");
    let r = ex(&mut s, "edit.undo", json!({}));
    assert_eq!(r["undone"], false, "nothing more of this page");
    assert_eq!(id_of(&r["elsewhere"]), one, "the file's next step is on the other page");
    assert_eq!(r["elsewhere"]["after"], false);
    assert_eq!(s.page().unwrap(), two, "and the page shown stays");
    assert!(has(&s, on_one), "the other page's edit is kept");
}

/// A page's older step is taken back even when another page was edited after it, keeping that
/// edit; the file's history then goes on from there without bringing the step back.
#[test]
fn undo_reaches_a_page_s_older_steps_past_other_pages_edits() {
    let (mut s, one, two) = two_pages();
    let first = rect(&mut s, 0.0);
    let second = rect(&mut s, 50.0);
    select(&mut s, two);
    let on_two = rect(&mut s, 0.0);
    select(&mut s, one);
    assert_eq!(ex(&mut s, "edit.undo", json!({}))["undone"], true);
    assert_eq!(ex(&mut s, "edit.undo", json!({}))["undone"], true);
    assert!(!has(&s, first) && !has(&s, second), "both of this page's steps are taken back, newest first");
    assert!(has(&s, on_two), "the later edit on the other page is kept");
    assert_eq!(s.page().unwrap(), one);

    // The file's history: its next step is the other page's, and undoing it leaves this page's
    // steps undone.
    assert_eq!(ex(&mut s, "edit.undo", json!({"scope": "file"}))["undone"], true);
    assert!(!has(&s, on_two) && !has(&s, first) && !has(&s, second));
    assert_eq!(s.page().unwrap(), two, "the file's history goes to the step's page");
    assert_eq!(ex(&mut s, "edit.redo", json!({"scope": "file"}))["redone"], true);
    assert!(has(&s, on_two) && !has(&s, first), "redone alone");

    // Redo of this page brings its steps back, oldest first, past the other page's.
    select(&mut s, one);
    assert_eq!(ex(&mut s, "edit.redo", json!({}))["redone"], true);
    assert!(has(&s, first) && !has(&s, second) && has(&s, on_two));
    assert_eq!(ex(&mut s, "edit.redo", json!({}))["redone"], true);
    assert!(has(&s, first) && has(&s, second) && has(&s, on_two));
    assert_eq!(s.page().unwrap(), one);
}

/// Redo of a page past the other page's redo steps, and the file's redo after it keeps both.
#[test]
fn redo_brings_back_a_page_s_step_past_other_pages_steps() {
    let (mut s, one, two) = two_pages();
    let on_one = rect(&mut s, 0.0);
    select(&mut s, two);
    let on_two = rect(&mut s, 0.0);
    ex(&mut s, "edit.undo", json!({}));
    select(&mut s, one);
    ex(&mut s, "edit.undo", json!({}));
    assert!(!has(&s, on_one) && !has(&s, on_two));
    select(&mut s, two);
    assert_eq!(ex(&mut s, "edit.redo", json!({}))["redone"], true);
    assert!(has(&s, on_two) && !has(&s, on_one), "only this page's step comes back");
    assert_eq!(ex(&mut s, "edit.redo", json!({}))["redone"], false);
    assert_eq!(id_of(&ex(&mut s, "edit.redo", json!({}))["elsewhere"]), one);
    assert_eq!(ex(&mut s, "edit.redo", json!({"scope": "file"}))["redone"], true);
    assert!(has(&s, on_two) && has(&s, on_one), "the file's redo keeps the page's redone step");
}

/// A step belongs to the page it changed, not to the one shown: renaming another page from the
/// pages list is undone on that page. A deleted page has no page left: the step belongs to the
/// page it was deleted from, where Undo brings it back, and not to any other.
#[test]
fn a_step_belongs_to_the_page_it_changed() {
    let (mut s, one, two) = two_pages();
    let on_one = rect(&mut s, 0.0);
    ex(&mut s, "page.rename", json!({"id": two, "name": "Renamed"}));
    assert_eq!(ex(&mut s, "edit.undo", json!({}))["undone"], true);
    assert!(!has(&s, on_one), "undo on this page takes its own step");
    assert_eq!(s.doc().unwrap().node(two).unwrap().name, "Renamed", "not the other page's rename");
    select(&mut s, two);
    assert_eq!(ex(&mut s, "edit.undo", json!({}))["undone"], true);
    assert_eq!(s.doc().unwrap().node(two).unwrap().name, "Two", "the rename is undone on its page");

    let three = id_of(&ex(&mut s, "page.add", json!({"name": "Three"})));
    select(&mut s, one);
    ex(&mut s, "page.delete", json!({"id": two}));
    select(&mut s, three);
    let r = ex(&mut s, "edit.undo", json!({}));
    assert_eq!((r["undone"].clone(), id_of(&r["elsewhere"])), (json!(false), one), "not from an unrelated page");
    assert!(!s.doc().unwrap().pages.contains(&two));
    select(&mut s, one);
    assert_eq!(ex(&mut s, "edit.undo", json!({}))["undone"], true, "the deleted page comes back from the page it was deleted from");
    assert!(s.doc().unwrap().pages.contains(&two));
    assert_eq!(s.page().unwrap(), one);
}

fn timeline_of(s: &Session, page: NodeId) -> Option<u32> {
    s.doc().unwrap().timelines.get(&page).map(|t| t.duration_ms)
}

/// A page's motion timeline is that page's setting, not the file's: changed from another page,
/// it is undone on its own page and nowhere else.
#[test]
fn a_page_s_timeline_is_undone_only_on_that_page() {
    let (mut s, one, two) = two_pages();
    select(&mut s, two);
    ex(&mut s, "motion.timeline", json!({"page": one, "duration": 3000}));
    let set = timeline_of(&s, one);
    let r = ex(&mut s, "edit.undo", json!({}));
    assert_eq!((r["undone"].clone(), id_of(&r["elsewhere"])), (json!(false), one), "not from another page");
    assert_eq!(timeline_of(&s, one), set, "the timeline is kept");
    select(&mut s, one);
    assert_eq!(ex(&mut s, "edit.undo", json!({}))["undone"], true);
    assert_ne!(timeline_of(&s, one), set, "undone on its page");
}

/// A small PNG, `seed` making it distinct, as `image.place` takes it.
fn png(seed: u8) -> String {
    use base64::Engine;
    let img = image::RgbImage::from_fn(4, 4, |x, y| image::Rgb([x as u8 * 60, y as u8 * 60, seed]));
    let mut out = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
    base64::engine::general_purpose::STANDARD.encode(out)
}

fn place(s: &mut Session, data: &str) -> NodeId {
    id_of(&ex(s, "image.place", json!({"data": data, "x": 0, "y": 0})))
}

/// The images a document's layers use are all in its image store.
fn images_whole(s: &Session) -> bool {
    let doc = s.doc().unwrap();
    figcraft_doc::used_images(doc).iter().all(|k| doc.images.contains_key(k))
}

/// Placing an image adds it to the file's store as well as a layer to the page: it is still
/// that page's step, not undone from another page.
#[test]
fn a_placed_image_is_undone_only_on_its_page() {
    let (mut s, one, two) = two_pages();
    let img = place(&mut s, &png(1));
    select(&mut s, two);
    let r = ex(&mut s, "edit.undo", json!({}));
    assert_eq!((r["undone"].clone(), id_of(&r["elsewhere"])), (json!(false), one));
    assert!(has(&s, img) && images_whole(&s), "the image stays");
    select(&mut s, one);
    assert_eq!(ex(&mut s, "edit.undo", json!({}))["undone"], true);
    assert!(!has(&s, img));
}

/// The same image placed on two pages: undoing the first placement out of turn keeps the image
/// the other page's layer still shows, through redo and the file's history too.
#[test]
fn an_image_another_page_still_uses_stays_in_the_file() {
    let (mut s, one, two) = two_pages();
    let data = png(2);
    let first = place(&mut s, &data);
    select(&mut s, two);
    let second = place(&mut s, &data);
    select(&mut s, one);
    assert_eq!(ex(&mut s, "edit.undo", json!({}))["undone"], true);
    assert!(!has(&s, first) && has(&s, second));
    assert!(images_whole(&s), "Two's layer keeps its image");
    assert_eq!(ex(&mut s, "edit.redo", json!({}))["redone"], true);
    assert!(has(&s, first) && has(&s, second) && images_whole(&s));
    ex(&mut s, "edit.undo", json!({}));
    for _ in 0..3 {
        ex(&mut s, "edit.undo", json!({"scope": "file"}));
        assert!(images_whole(&s));
        ex(&mut s, "edit.redo", json!({"scope": "file"}));
        assert!(images_whole(&s));
    }
}

/// The same image on two pages, both placements undone: redoing the second one first brings its
/// image back with it, though placing it again didn't add the image to the file at the time.
#[test]
fn a_layer_redone_out_of_turn_brings_its_image_back() {
    let (mut s, one, two) = two_pages();
    let data = png(3);
    let first = place(&mut s, &data);
    select(&mut s, two);
    let second = place(&mut s, &data);
    assert_eq!(ex(&mut s, "edit.undo", json!({}))["undone"], true);
    select(&mut s, one);
    assert_eq!(ex(&mut s, "edit.undo", json!({}))["undone"], true);
    assert!(!has(&s, first) && !has(&s, second) && s.doc().unwrap().images.is_empty());
    select(&mut s, two);
    assert_eq!(ex(&mut s, "edit.redo", json!({}))["redone"], true);
    assert!(has(&s, second) && !has(&s, first));
    assert!(images_whole(&s), "Two's layer has its image");
    select(&mut s, one);
    assert_eq!(ex(&mut s, "edit.redo", json!({}))["redone"], true);
    assert!(has(&s, first) && has(&s, second) && images_whole(&s));
}

/// Deleting the empty page the file opens on moves the opening page, a change of the file too;
/// it is still a page deletion, undone from the page it was deleted from and not from another.
#[test]
fn deleting_the_opening_page_is_undone_only_where_it_was_deleted() {
    let (mut s, one, two) = two_pages();
    let three = id_of(&ex(&mut s, "page.add", json!({"name": "Three"})));
    assert_eq!(s.doc().unwrap().current_page, Some(one), "One opens the file");
    select(&mut s, two);
    ex(&mut s, "page.delete", json!({"id": one}));
    assert_ne!(s.doc().unwrap().current_page, Some(one));
    select(&mut s, three);
    let r = ex(&mut s, "edit.undo", json!({}));
    assert_eq!((r["undone"].clone(), id_of(&r["elsewhere"])), (json!(false), two), "not from an unrelated page");
    assert!(!s.doc().unwrap().pages.contains(&one));
    select(&mut s, two);
    assert_eq!(ex(&mut s, "edit.undo", json!({}))["undone"], true);
    assert!(s.doc().unwrap().pages.contains(&one));
}

/// A page's step that a later step on another page changed again waits for that one: undo says
/// so and changes nothing.
#[test]
fn a_step_changed_again_on_another_page_waits_for_it() {
    let (mut s, one, two) = two_pages();
    let r = rect(&mut s, 0.0);
    ex(&mut s, "object.moveToPage", json!({"ids": [r], "page": two}));
    select(&mut s, two);
    ex(&mut s, "transform.move", json!({"ids": [r], "dx": 30, "dy": 0}));
    select(&mut s, one);
    let doc = s.doc().unwrap().clone();
    let r = ex(&mut s, "edit.undo", json!({}));
    assert_eq!(r["undone"], false);
    assert_eq!((id_of(&r["elsewhere"]), r["elsewhere"]["after"].clone()), (two, json!(true)), "the later step on Two goes first");
    assert!(*s.doc().unwrap() == doc, "nothing changed");
    select(&mut s, two);
    assert_eq!(ex(&mut s, "edit.undo", json!({}))["undone"], true);
    select(&mut s, one);
    assert_eq!(ex(&mut s, "edit.undo", json!({}))["undone"], true, "then it can go");
}

/// Adding a page is that page's step: undone there, the page goes and the one it was added from
/// shows.
#[test]
fn an_added_page_is_undone_from_it() {
    let mut s = Session::new();
    let one = s.page().unwrap();
    let two = id_of(&ex(&mut s, "page.add", json!({"name": "Two"})));
    assert_eq!(s.page().unwrap(), two);
    assert_eq!(ex(&mut s, "edit.undo", json!({}))["undone"], true);
    assert!(!s.doc().unwrap().pages.contains(&two), "the added page is gone");
    assert_eq!(s.page().unwrap(), one);
    assert_eq!(ex(&mut s, "edit.redo", json!({}))["redone"], true, "and redone from there");
    assert!(s.doc().unwrap().pages.contains(&two));
}

/// Undo and redo never leave a divider open: redoing a page's rename into a divider while it is
/// shown shows another page.
#[test]
fn a_page_that_becomes_a_divider_is_not_left_open() {
    let (mut s, one, two) = two_pages();
    ex(&mut s, "page.rename", json!({"id": one, "name": "-"}));
    assert_eq!(s.page().unwrap(), two, "a divider isn't open");
    assert_eq!(ex(&mut s, "edit.undo", json!({}))["undone"], true);
    select(&mut s, one);
    assert_eq!(ex(&mut s, "edit.redo", json!({}))["redone"], true);
    let page = s.page().unwrap();
    assert!(s.doc().unwrap().is_divider(one));
    assert!(!s.doc().unwrap().is_divider(page) && s.doc().unwrap().pages.contains(&page), "{page} opens");
}

/// The file's history, as before: undo takes the last step wherever it was made and goes there.
#[test]
fn the_file_scope_undoes_across_pages_and_goes_to_the_step_s_page() {
    let (mut s, one, two) = two_pages();
    let on_one = rect(&mut s, 0.0);
    select(&mut s, two);
    rect(&mut s, 0.0);
    ex(&mut s, "edit.undo", json!({"scope": "file"}));
    assert_eq!(ex(&mut s, "edit.undo", json!({"scope": "file"}))["undone"], true);
    assert!(!has(&s, on_one));
    assert_eq!(s.page().unwrap(), one);
    assert!(s.execute("edit.undo", &json!({"scope": "everything"})).is_err(), "an unknown scope is refused");
}

/// Deleting the page shown leaves neither the page it changed nor the one it was made on: the
/// step belongs to the page shown right after it, and other pages leave it alone. Deletes `two`
/// while it shows and returns the page shown after it and the unrelated one.
fn delete_the_page_shown(s: &mut Session, one: NodeId, two: NodeId, three: NodeId) -> (NodeId, NodeId) {
    select(s, two);
    ex(s, "page.delete", json!({"id": two}));
    let landed = s.page().unwrap();
    assert!(landed == one || landed == three, "a neighbour shows");
    (landed, if landed == one { three } else { one })
}

#[test]
fn deleting_the_page_shown_is_undone_only_on_the_page_shown_after_it() {
    let (mut s, one, two) = two_pages();
    let three = id_of(&ex(&mut s, "page.add", json!({"name": "Three"})));
    select(&mut s, two);
    rect(&mut s, 0.0);
    s.ds_mut().unwrap().history.undo.clear();
    let (landed, other) = delete_the_page_shown(&mut s, one, two, three);
    select(&mut s, other);
    let r = ex(&mut s, "edit.undo", json!({}));
    assert_eq!((r["undone"].clone(), id_of(&r["elsewhere"])), (json!(false), landed), "not from an unrelated page");
    assert!(!s.doc().unwrap().pages.contains(&two));
    select(&mut s, landed);
    assert_eq!(ex(&mut s, "edit.undo", json!({}))["undone"], true);
    assert!(s.doc().unwrap().pages.contains(&two));
}

/// Makes a main component on `one` and, on `two`, an instance of it: the instance's step uses
/// the component's, so undo on `one` waits for the instance's undo on `two`. Returns the
/// component and the instance.
fn component_used_on_another_page(s: &mut Session, one: NodeId, two: NodeId) -> (NodeId, NodeId) {
    select(s, one);
    let r = rect(s, 0.0);
    let main = id_of(&ex(s, "component.create", json!({"ids": [r]})));
    select(s, two);
    let inst = id_of(&ex(s, "instance.create", json!({"component": main, "x": 0, "y": 0})));
    select(s, one);
    (main, inst)
}

/// What undo on `page` answers when a later step on `after` has to go first.
fn waits_for(s: &mut Session, after: NodeId) {
    let r = ex(s, "edit.undo", json!({}));
    assert_eq!((r["undone"].clone(), id_of(&r["elsewhere"]), r["elsewhere"]["after"].clone()), (json!(false), after, json!(true)));
}

#[test]
fn a_component_used_on_another_page_waits_for_its_instance() {
    let (mut s, one, two) = two_pages();
    let (main, inst) = component_used_on_another_page(&mut s, one, two);
    waits_for(&mut s, two);
    assert!(has(&s, main) && has(&s, inst), "the instance keeps its main");
    select(&mut s, two);
    assert_eq!(ex(&mut s, "edit.undo", json!({}))["undone"], true);
    select(&mut s, one);
    assert_eq!(ex(&mut s, "edit.undo", json!({}))["undone"], true, "then the component");
    assert!(!has(&s, main));
}

/// Makes a style from a layer on `one`, applies it to a layer on `two` and undoes both (the
/// file's history), leaving `two` shown.
fn style_used_on_another_page_undone(s: &mut Session, one: NodeId, two: NodeId, on_one: NodeId, on_two: NodeId) {
    select(s, one);
    ex(s, "style.create", json!({"type": "paint", "name": "Brand", "from": on_one}));
    select(s, two);
    ex(s, "style.apply", json!({"ids": [on_two], "style": "Brand"}));
    ex(s, "edit.undo", json!({"scope": "file"}));
    ex(s, "edit.undo", json!({"scope": "file"}));
    select(s, two);
}

/// What redo on the page shown answers when an earlier step on `after` has to come back first.
fn redo_waits_for(s: &mut Session, after: NodeId) {
    let r = ex(s, "edit.redo", json!({}));
    assert_eq!((r["redone"].clone(), id_of(&r["elsewhere"]), r["elsewhere"]["after"].clone()), (json!(false), after, json!(true)));
}

/// Redo of a layer that uses a style waits for the style's redo, so the layer never comes back
/// using a style that isn't there.
#[test]
fn a_style_s_use_on_another_page_is_redone_after_the_style() {
    let (mut s, one, two) = two_pages();
    let on_one = rect(&mut s, 0.0);
    select(&mut s, two);
    let on_two = rect(&mut s, 0.0);
    s.ds_mut().unwrap().history.undo.clear();
    style_used_on_another_page_undone(&mut s, one, two, on_one, on_two);
    redo_waits_for(&mut s, one);
    assert!(s.doc().unwrap().styles.iter().all(|st| st.name != "Brand"), "nothing came back");
    select(&mut s, one);
    assert_eq!(ex(&mut s, "edit.redo", json!({}))["redone"], true, "the style first");
    select(&mut s, two);
    assert_eq!(ex(&mut s, "edit.redo", json!({}))["redone"], true, "then its use");
}

fn md_link_style(s: &Session, d: NodeId, url: &str) -> figcraft_doc::TextStyle {
    let doc = s.doc().unwrap();
    doc.node(d)
        .unwrap()
        .children
        .iter()
        .filter_map(|c| doc.node(*c).and_then(|n| n.kind.text()))
        .find_map(|td| td.runs.iter().find(|r| r.style.link.as_deref() == Some(url)).map(|r| r.style.clone()))
        .unwrap()
}

/// Out-of-order page-scoped undo and redo combine nodes from different snapshots: when a layer on
/// one page disappears or returns, a Markdown document on another page that links to it refreshes
/// its link look (and later snapshots rewritten in the stack do too).
#[test]
#[allow(clippy::cognitive_complexity)] // One long story: each step reads the stack the last one left.
fn page_scoped_undo_and_redo_refresh_cross_page_markdown_links() {
    use figcraft_color::Paint;
    use figcraft_doc::{MD_BROKEN, MD_LINK, TextDecoration};

    // 1. Direct out-of-order undo (target disappears) and redo (target returns), plus a later
    //    step on page Two so rewritten stack snapshots are also exercised.
    let (mut s, one, two) = two_pages();
    let target = rect(&mut s, 0.0);
    let url = target.link();
    select(&mut s, two);
    let doc_id = id_of(&ex(&mut s, "node.create", json!({"type": "document", "x": 40, "y": 60, "markdown": format!("See [the box]({url}).")})));
    let on_two = rect(&mut s, 200.0);

    let st = md_link_style(&s, doc_id, &url);
    assert_eq!(st.decoration, TextDecoration::Underline);
    assert_eq!(st.fills, Some(vec![Paint::solid(MD_LINK)]));

    // Undo target creation from page One while page Two's document and later step stay.
    select(&mut s, one);
    assert_eq!(ex(&mut s, "edit.undo", json!({}))["undone"], true);
    assert!(!has(&s, target) && has(&s, doc_id) && has(&s, on_two));
    let st = md_link_style(&s, doc_id, &url);
    assert_eq!(st.decoration, TextDecoration::Strikethrough, "link must show broken when target disappears on page undo");
    assert_eq!(st.fills, Some(vec![Paint::solid(MD_BROKEN)]));
    assert!(s.execute("document.followLink", &json!({"url": url})).is_err());

    // Undo the later step on page Two (in-order top of stack): the rewritten snapshot must still
    // keep the link broken while target is absent.
    select(&mut s, two);
    assert_eq!(ex(&mut s, "edit.undo", json!({}))["undone"], true);
    assert!(!has(&s, target) && has(&s, doc_id) && !has(&s, on_two));
    let st = md_link_style(&s, doc_id, &url);
    assert_eq!(st.decoration, TextDecoration::Strikethrough, "rewritten later undo snapshot must keep link broken");
    assert_eq!(st.fills, Some(vec![Paint::solid(MD_BROKEN)]));

    // Out-of-order redo on page One brings target back: link must refresh to live again.
    select(&mut s, one);
    assert_eq!(ex(&mut s, "edit.redo", json!({}))["redone"], true);
    assert!(has(&s, target) && has(&s, doc_id) && !has(&s, on_two));
    let st = md_link_style(&s, doc_id, &url);
    assert_eq!(st.decoration, TextDecoration::Underline, "link must recover when target returns on out-of-order page redo");
    assert_eq!(st.fills, Some(vec![Paint::solid(MD_LINK)]));
    assert!(s.execute("document.followLink", &json!({"url": url})).is_ok());

    // Redo the later step on page Two: the rewritten redo snapshot must keep the link live.
    select(&mut s, two);
    assert_eq!(ex(&mut s, "edit.redo", json!({}))["redone"], true);
    assert!(has(&s, target) && has(&s, doc_id) && has(&s, on_two));
    let st = md_link_style(&s, doc_id, &url);
    assert_eq!(st.decoration, TextDecoration::Underline, "rewritten later redo snapshot must keep link live");
    assert_eq!(st.fills, Some(vec![Paint::solid(MD_LINK)]));

    // 2. Reverse control: target starts deleted (document link created broken), then page-scoped
    //    undo on page One restores target, and redo removes it again.
    let (mut s, one, two) = two_pages();
    let target = rect(&mut s, 0.0);
    let url = target.link();
    ex(&mut s, "edit.delete", json!({"ids": [target]}));
    select(&mut s, two);
    let doc_id = id_of(&ex(&mut s, "node.create", json!({"type": "document", "x": 40, "y": 60, "markdown": format!("See [the box]({url}).")})));
    assert_eq!(md_link_style(&s, doc_id, &url).decoration, TextDecoration::Strikethrough);
    assert!(s.execute("document.followLink", &json!({"url": url})).is_err());

    select(&mut s, one);
    assert_eq!(ex(&mut s, "edit.undo", json!({}))["undone"], true);
    assert!(has(&s, target) && has(&s, doc_id));
    let st = md_link_style(&s, doc_id, &url);
    assert_eq!(st.decoration, TextDecoration::Underline, "undoing target deletion out-of-order must revive cross-page link");
    assert_eq!(st.fills, Some(vec![Paint::solid(MD_LINK)]));
    assert!(s.execute("document.followLink", &json!({"url": url})).is_ok());

    select(&mut s, one);
    assert_eq!(ex(&mut s, "edit.redo", json!({}))["redone"], true);
    assert!(!has(&s, target) && has(&s, doc_id));
    let st = md_link_style(&s, doc_id, &url);
    assert_eq!(st.decoration, TextDecoration::Strikethrough, "redoing target deletion must break cross-page link again");
    assert_eq!(st.fills, Some(vec![Paint::solid(MD_BROKEN)]));
    assert!(s.execute("document.followLink", &json!({"url": url})).is_err());

    // 3. Reverse control (in-place Markdown source edit spliced out-of-order): editing an existing
    //    document to add a link updates its text child in place (no node added/removed), so
    //    redoing that edit out-of-order after the target was undone must still mark the link broken.
    let (mut s, one, two) = two_pages();
    let target = rect(&mut s, 0.0);
    let url = target.link();
    select(&mut s, two);
    let doc_id = id_of(&ex(&mut s, "node.create", json!({"type": "document", "x": 40, "y": 60, "markdown": "Plain text"})));
    ex(&mut s, "node.set", json!({"id": doc_id, "props": {"markdown": format!("See [the box]({url}).")}}));
    assert_eq!(md_link_style(&s, doc_id, &url).decoration, TextDecoration::Underline);

    // Undo the in-place link edit on Two, then undo target creation on One.
    assert_eq!(ex(&mut s, "edit.undo", json!({}))["undone"], true);
    select(&mut s, one);
    assert_eq!(ex(&mut s, "edit.undo", json!({}))["undone"], true);
    assert!(!has(&s, target));

    // Redo the in-place link edit on Two out-of-order while target is gone.
    select(&mut s, two);
    assert_eq!(ex(&mut s, "edit.redo", json!({}))["redone"], true);
    assert!(!has(&s, target));
    let st = md_link_style(&s, doc_id, &url);
    assert_eq!(st.decoration, TextDecoration::Strikethrough, "in-place Markdown link edit redone without target must show broken");
    assert_eq!(st.fills, Some(vec![Paint::solid(MD_BROKEN)]));

    // Redo target creation on One: the link on Two recovers.
    select(&mut s, one);
    assert_eq!(ex(&mut s, "edit.redo", json!({}))["redone"], true);
    assert!(has(&s, target));
    let st = md_link_style(&s, doc_id, &url);
    assert_eq!(st.decoration, TextDecoration::Underline, "link must recover once target is redone");
    assert_eq!(st.fills, Some(vec![Paint::solid(MD_LINK)]));
}
