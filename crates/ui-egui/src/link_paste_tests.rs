//! Pasting a web address (#2205): on a board it makes a link card at once (centred in the view, or
//! with Paste here its top-left at the point), showing the address alone, as no page is ever read; in a
//! design file it stays a text layer. The bar over one card copies its link.

use std::sync::{Arc, Mutex};

use figcraft_doc::{BoardItem, Document, NodeId, NodeKind};
use figcraft_engine::Session;
use serde_json::json;

use crate::{FigApp, Services};

const URL: &str = "https://example.com/board-ideas";

/// Records every text the app copies.
#[derive(Default, Clone)]
struct Copied(Arc<Mutex<Vec<String>>>);

impl Services for Copied {
    fn clipboard_set_text(&mut self, url: &str) {
        self.0.lock().unwrap().push(url.to_string());
    }
}

fn app(board: bool, services: Copied) -> FigApp {
    let mut s = Session::new();
    if board {
        s.execute("file.newBoard", &json!({})).unwrap();
    }
    FigApp::new(s, Box::new(services))
}

fn cards(doc: &Document) -> Vec<NodeId> {
    doc.ids().filter(|i| doc.node(*i).is_some_and(|n| matches!(n.board, Some(BoardItem::Link { .. })))).collect()
}

#[test]
fn a_web_address_pastes_as_a_link_card_on_a_board() {
    let mut app = app(true, Copied::default());
    crate::menus::paste(&mut app, Some(&format!("  {URL}\n")), None);
    let doc = app.session.doc().unwrap();
    let [card] = cards(doc)[..] else { panic!("one link card") };
    assert!(matches!(&doc.node(card).unwrap().board, Some(BoardItem::Link { url, .. }) if url == URL));
    assert_eq!(app.session.selection(), vec![card]);
    let view = app.session.ds().unwrap().view.clone();
    assert!((doc.world_bounds(card).unwrap().center().x - view.cx).abs() < 1.0, "centred in the view");
    assert!(app.ui.toast.is_none(), "{:?}", app.ui.toast);

    crate::menus::paste(&mut app, Some(URL), Some((500.0, 700.0)));
    let doc = app.session.doc().unwrap();
    let placed = cards(doc).into_iter().find(|c| *c != card).expect("a second card");
    let b = doc.world_bounds(placed).unwrap();
    assert_eq!((b.x0, b.y0), (500.0, 700.0));
}

#[test]
fn a_web_address_stays_text_in_a_design_file_and_with_words_around_it() {
    let mut design = app(false, Copied::default());
    crate::menus::paste(&mut design, Some(URL), None);
    assert!(cards(design.session.doc().unwrap()).is_empty());
    let mut board = app(true, Copied::default());
    crate::menus::paste(&mut board, Some(&format!("see {URL}")), None);
    let doc = board.session.doc().unwrap();
    assert!(cards(doc).is_empty());
    assert!(doc.nodes().any(|n| matches!(&n.kind, NodeKind::Text(t) if t.characters.contains(URL))));
}

#[test]
fn the_bar_over_one_card_copies_its_link() {
    let mut s = Session::new();
    s.execute("file.newBoard", &json!({})).unwrap();
    s.execute("board.link", &json!({"url": URL, "x": 100, "y": 100})).unwrap();
    let copied = Copied::default();
    let mut u = crate::layers_drag_tests::Ui::new(s);
    u.app.services = Box::new(copied.clone());
    u.ctx.enable_accesskit();
    u.frame(vec![]);
    let tree = u.frame_output(vec![]).platform_output.accesskit_update.unwrap().nodes;
    let button = tree.into_iter().map(|(_, n)| n).find(|n| n.label() == Some("Copy link")).expect("a Copy link button");
    let b = button.bounds().unwrap();
    let at = egui::Pos2::new(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
    u.button(at, true);
    u.button(at, false);
    u.frame(vec![]);
    assert_eq!(*copied.0.lock().unwrap(), [URL]);
}
