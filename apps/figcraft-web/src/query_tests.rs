//! `?control` and `?save=managed` in the page's URL.

use crate::query::{confirms_saves, control};

#[test]
fn control_is_opt_in() {
    assert!(control("?control", false));
    assert!(control("?webgl&control=1", false), "after other entries, with a value");
    assert!(control("control", false), "no leading ?");
    assert!(!control("", false));
    assert!(!control("?", false));
    assert!(!control("?webgl", false));
    assert!(!control("?nocontrol&controls", false), "only the whole entry name");
    assert!(control("", true), "the canvas asks for it: no query entry needed");
    assert!(control("?webgl", true));
}

#[test]
fn confirmed_saves_are_opt_in() {
    assert!(confirms_saves("?host=parent&save=managed", None));
    assert!(confirms_saves("save=managed", None), "no leading ?");
    assert!(confirms_saves("", Some("managed")), "a page host's canvas attribute");
    for search in ["", "?host=parent", "?save", "?save=", "?save=auto", "?save=managedx", "?xsave=managed", "?save=Managed"] {
        assert!(!confirms_saves(search, None), "{search:?}");
    }
    assert!(!confirms_saves("?host=parent", Some("auto")));
}
