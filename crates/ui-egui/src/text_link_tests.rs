//! Alt+Enter while editing text copies the link at the caret ("When editing
//! text, press ⌥Option Return/Alt Enter to activate a focused link", Accessibility at Figma),
//! driven through egui headless with a recording clipboard; editing goes on.

use std::sync::{Arc, Mutex};

use egui::{Event, Key, Modifiers};
use figcraft_doc::NodeId;
use figcraft_engine::Session;
use serde_json::json;

use crate::Services;
use crate::layers_drag_tests::Ui;

/// Records every text the app copies.
#[derive(Default, Clone)]
struct Copied(Arc<Mutex<Vec<String>>>);

impl Services for Copied {
    fn clipboard_set_text(&mut self, url: &str) {
        if let Ok(mut v) = self.0.lock() {
            v.push(url.to_string());
        }
    }
}

fn alt_enter(u: &mut Ui) {
    let modifiers = Modifiers::ALT;
    u.frame_with(
        vec![
            Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers },
            Event::Key { key: Key::Enter, physical_key: None, pressed: false, repeat: false, modifiers },
        ],
        modifiers,
    );
    u.frame(vec![]);
}

#[test]
fn alt_enter_copies_the_link_at_the_caret_while_editing() {
    let mut s = Session::new();
    let t = NodeId(s.execute("text.create", &json!({"text": "See the docs now", "x": 20, "y": 20})).unwrap()["id"].as_u64().unwrap());
    s.execute("text.style", &json!({"id": t, "start": 4, "end": 12, "hyperlink": "https://example.com/docs"})).unwrap();
    s.execute("text.edit.begin", &json!({"id": t, "caret": 2})).unwrap();
    let copied = Copied::default();
    let mut u = Ui::new(s);
    u.app.services = Box::new(copied.clone());
    u.frame(vec![]);
    alt_enter(&mut u);
    assert!(copied.0.lock().unwrap().is_empty(), "no link at the caret: nothing is copied");
    assert!(u.app.session.ds().unwrap().text_edit.is_some(), "still editing");
    u.app.session.execute("text.edit.caret", &json!({"index": 6})).unwrap();
    alt_enter(&mut u);
    assert_eq!(*copied.0.lock().unwrap(), vec!["https://example.com/docs".to_string()]);
    assert!(u.app.session.ds().unwrap().text_edit.is_some(), "still editing");
    // Not a web or mail link: nothing is copied.
    u.app.session.execute("text.style", &json!({"id": t, "start": 4, "end": 12, "hyperlink": "file:///etc/passwd"})).unwrap();
    alt_enter(&mut u);
    assert_eq!(copied.0.lock().unwrap().len(), 1);
}
