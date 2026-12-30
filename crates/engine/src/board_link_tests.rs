//! Link cards (#2205): `board.link` makes a card from an address alone, `board.openLink` hands the
//! address to the window to copy, and a card an earlier version filled in from the web keeps the
//! title, description and picture it was given.

use figcraft_color::PaintKind;
use figcraft_doc::{BoardItem, NodeId, NodeKind};
use serde_json::json;

use crate::Session;
use crate::board::web_address;
use crate::board_tests::{board, id, node};

fn card(s: &mut Session, url: &str) -> NodeId {
    id(&s.execute("board.link", &json!({"url": url, "x": 10, "y": 20})).unwrap(), "id")
}

/// The card's texts, top to bottom, and whether it shows a picture first.
fn shown(s: &Session, card: NodeId) -> (Vec<String>, bool) {
    let n = node(s, card);
    let texts = n.children.iter().filter_map(|c| node(s, *c).kind.text().map(|t| t.characters.clone())).collect();
    let picture = n.children.first().is_some_and(|c| node(s, *c).fills.iter().any(|f| matches!(f.kind, PaintKind::Image(_))));
    (texts, picture)
}

#[test]
fn only_one_web_address_makes_a_card() {
    assert_eq!(web_address("  https://example.com/a?b=1 \n"), Some("https://example.com/a?b=1"));
    assert_eq!(web_address("HTTP://example.com"), Some("HTTP://example.com"));
    for not in ["example.com", "ftp://example.com/", "https://", "see https://example.com", "https://a.com\nhttps://b.com", "javascript:alert(1)"] {
        assert_eq!(web_address(not), None, "{not}");
    }
    let mut s = board();
    assert!(s.execute("board.link", &json!({"url": "javascript:alert(1)"})).is_err());
    let mut design = Session::new();
    assert!(design.execute("board.link", &json!({"url": "https://example.com"})).is_err(), "link cards are for boards");
}

#[test]
fn a_card_names_its_page_by_address_and_site() {
    let mut s = board();
    let c = card(&mut s, "https://www.Example.com:8443/post/1");
    let n = node(&s, c);
    assert!(matches!(&n.board, Some(BoardItem::Link { url, .. }) if url == "https://www.Example.com:8443/post/1"));
    assert_eq!(s.selection(), vec![c]);
    assert_eq!(shown(&s, c), (vec!["https://www.Example.com:8443/post/1".into(), "example.com".into()], false));
    assert!(matches!(s.execute("board.linkPreview", &json!({"id": c})), Err(crate::EngineError::UnknownCommand(_))), "nothing reads the page");
}

#[test]
fn opening_a_card_asks_the_window_to_copy_its_address() {
    let mut s = board();
    let c = card(&mut s, "https://example.com/gone");
    s.ui_requests.clear();
    s.execute("board.openLink", &json!({"id": c})).unwrap();
    assert!(s.ui_requests.iter().any(|q| q.kind == "link.copy" && q.data["url"] == "https://example.com/gone"));
    assert!(s.ui_requests.iter().all(|q| q.kind != "open.url"), "nothing is opened");
    let sticky = id(&s.execute("board.sticky", &json!({"x": 0, "y": 0})).unwrap(), "id");
    assert!(s.execute("board.openLink", &json!({"id": sticky})).is_err());
}

/// A card with a description and a picture, as an earlier version filled it in from its page, is
/// opened, edited and saved with its layers as they were.
#[test]
fn a_card_filled_in_by_an_earlier_version_keeps_its_layers() {
    let mut s = board();
    let c = card(&mut s, "https://example.com/post");
    let (title, site) = match node(&s, c).board {
        Some(BoardItem::Link { title, site, .. }) => (title.unwrap(), site.unwrap()),
        other => panic!("not a link card: {other:?}"),
    };
    let doc = s.doc_mut().unwrap();
    let mut description = doc.node(site).unwrap().clone();
    description.id = doc.alloc_id();
    description.name = "Description".into();
    if let NodeKind::Text(t) = &mut description.kind {
        let end = t.char_count();
        t.replace_range(0, end, "What the page says");
    }
    let description = doc.insert(description, c, Some(1)).unwrap();
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(4, 2, image::Rgba([255, 0, 0, 255])).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let (hash, ..) = figcraft_format::add_image(doc, png.into_inner()).unwrap();
    let picture = doc.create(c, NodeKind::Rectangle, "Picture", 0.0, 0.0, 296.0, 160.0).unwrap();
    doc.get_mut(picture).unwrap().fills = vec![figcraft_color::Paint::image(hash.clone(), figcraft_color::ImageScaleMode::Fill)];
    doc.reorder(picture, 0).unwrap();
    let item = BoardItem::Link {
        url: "https://example.com/post".into(),
        title: Some(title),
        description: Some(description),
        site: Some(site),
        picture: Some(picture),
    };
    doc.get_mut(c).unwrap().board = Some(item.clone());

    let bytes = figcraft_format::save_bytes(s.doc().unwrap(), None).unwrap();
    let (back, _) = figcraft_format::load_bytes(&bytes).unwrap();
    let mut s = Session::with_document(back);
    let texts = vec!["https://example.com/post".to_string(), "What the page says".into(), "example.com".into()];
    assert_eq!(shown(&s, c), (texts.clone(), true));
    s.execute("transform.move", &json!({"ids": [c], "dx": 30, "dy": 0})).unwrap();
    s.execute("board.openLink", &json!({"id": c})).unwrap();
    assert_eq!(node(&s, c).board, Some(item));
    assert_eq!(shown(&s, c), (texts, true));
    assert!(s.doc().unwrap().images.contains_key(&hash));
}
