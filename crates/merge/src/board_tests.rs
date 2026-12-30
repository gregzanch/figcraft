//! Boards: the file kind is part of what differs, and a layer's board metadata (a connector's ends,
//! a sticky's author) changes as one property.

use figcraft_doc::{BoardItem, Connector, Document, End, FileKind, NodeKind, Routing, Side};

use crate::change::{Change, DocProp, Prop};
use crate::diff;
use crate::replica::{Mode, Replica};

#[test]
fn a_boards_kind_and_its_objects_metadata_apply() {
    let mut doc = Document::new("Board");
    doc.kind = FileKind::Board;
    let page = doc.first_page().unwrap();
    let a = doc.create(page, NodeKind::Frame, "Sticky", 0.0, 0.0, 200.0, 200.0).unwrap();
    doc.node_mut(a).unwrap().board = Some(BoardItem::Sticky { author: "Ada".into() });
    let host = Replica::new(doc);
    // Built from nothing, a copy is a board with the sticky's metadata.
    let mut copy = Replica::new(Document::without_pages(""));
    let all = diff(&copy, host.document()).unwrap().changes;
    assert!(all.iter().any(|c| matches!(c, Change::SetDoc { prop: DocProp::Kind, .. })));
    copy.apply(&all, Mode::Strict).unwrap();
    assert_eq!(copy.document().kind, FileKind::Board);
    assert_eq!(copy.document().node(a).unwrap().board, host.document().node(a).unwrap().board);
    // Re-attaching a connector's end is one property write.
    let mut edited = host.document().clone();
    let c = edited.create(page, NodeKind::Vector { network: Default::default() }, "Connector", 0.0, 0.0, 1.0, 1.0).unwrap();
    edited.node_mut(c).unwrap().board = Some(BoardItem::Connector(Connector {
        from: End::Node { node: a, side: Side::Auto, at: None },
        to: End::Point { x: 5.0, y: 5.0 },
        routing: Routing::Elbow,
        path: None,
        branch: false,
    }));
    let mut r = host.clone();
    r.apply(&diff(&host, &edited).unwrap().changes, Mode::Strict).unwrap();
    let mut moved = r.document().clone();
    moved.node_mut(c).unwrap().board = Some(BoardItem::Connector(Connector {
        from: End::Node { node: a, side: Side::Top, at: None },
        to: End::Point { x: 9.0, y: 1.0 },
        routing: Routing::Straight,
        path: None,
        branch: false,
    }));
    let d = diff(&r, &moved).unwrap();
    assert!(matches!(d.changes.as_slice(), [Change::Set { prop: Prop::Board, .. }]), "{:?}", d.changes);
    r.apply(&d.changes, Mode::Strict).unwrap();
    assert_eq!(r.document(), &moved);
}
