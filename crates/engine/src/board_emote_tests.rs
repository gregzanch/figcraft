//! Emotes (`board.emote` on boards): checked, kept only as passing session state (never the
//! document or an undo step).

use std::sync::Arc;

use serde_json::json;

use crate::board::Emote;
use crate::{EngineError, Session};

fn board() -> Session {
    let mut s = Session::new();
    s.execute("file.newBoard", &json!({})).unwrap();
    s
}

#[test]
fn an_emote_refuses_bad_input_and_never_touches_the_document() {
    let mut s = Session::new();
    s.execute("file.new", &json!({})).unwrap();
    let err = s.execute("board.emote", &json!({"kind": "heart", "x": 0, "y": 0})).unwrap_err();
    assert!(matches!(err, EngineError::Disabled(..)), "design files have no emotes: {err}");
    let mut s = board();
    let doc = s.ds().unwrap().doc.clone();
    let undo = s.ds().unwrap().history.undo.len();
    for bad in [
        json!({"kind": "wave", "x": 0, "y": 0}),
        json!({"x": 0, "y": 0}),
        json!({"kind": "heart", "x": "NaN", "y": 0}),
        json!({"kind": "heart", "x": 0, "y": "inf"}),
        json!({"kind": "heart", "x": 0}),
    ] {
        assert!(matches!(s.execute("board.emote", &bad), Err(EngineError::BadParams { .. })), "{bad}");
    }
    assert!(s.ds().unwrap().emotes.is_empty());
    let r = s.execute("board.emote", &json!({"kind": "fire", "x": 40, "y": -12.5})).unwrap();
    assert_eq!((&r["kind"], &r["played"]), (&json!("fire"), &json!(true)));
    let ds = s.ds().unwrap();
    assert!(Arc::ptr_eq(&ds.doc, &doc), "the document is untouched");
    assert_eq!(ds.history.undo.len(), undo, "not an undo step");
    assert!(!ds.is_dirty());
    let b = ds.emotes.last().unwrap();
    assert_eq!((b.emote, b.page, b.x, b.y), (Emote::Fire, ds.page, 40.0, -12.5));
}

#[test]
fn emotes_closer_together_than_the_gap_play_nothing() {
    let mut s = board();
    let at = |x| json!({"kind": "heart", "x": x, "y": 0});
    assert_eq!(s.execute("board.emote", &at(0)).unwrap()["played"], true);
    let r = s.execute("board.emote", &at(10)).unwrap();
    assert_eq!(r["played"], false, "too soon: nothing plays");
    let wait = r["retryIn"].as_f64().unwrap();
    assert!(wait > 0.0 && wait <= crate::board::EMOTE_GAP, "it says when one would play: {wait}");
    assert_eq!(s.ds().unwrap().emotes.len(), 1);
    std::thread::sleep(std::time::Duration::from_secs_f64(crate::board::EMOTE_GAP));
    assert_eq!(s.execute("board.emote", &at(20)).unwrap()["played"], true, "after the gap it plays again");
    assert_eq!(s.ds().unwrap().emotes.iter().map(|b| b.x).collect::<Vec<_>>(), [0.0, 20.0]);
}
