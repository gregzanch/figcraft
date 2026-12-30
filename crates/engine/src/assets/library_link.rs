//! Where a library link of a document leads: a library file on this computer, a built-in library,
//! or a share link of a team library on a server, which files made by other versions of FigCraft
//! may name. This version works offline, so such a library isn't read: what the file already copied
//! from it stays and works, and it can be added again from a library file.

use std::sync::Arc;

use figcraft_doc::PublishedLibrary;

use crate::{Result, Session};

/// What a library kept on a server says.
pub const ON_A_SERVER: &str =
    "this library is on a server, and this version of FigCraft works offline: what the file already uses stays; add the library again from its file";

/// Whether a library's path is a share link of a file on a server (else it is a library file).
pub fn is_server_link(path: &str) -> bool {
    let p = path.trim_start().to_ascii_lowercase();
    ["figcraft://", "ws://", "wss://"].iter().any(|s| p.starts_with(s))
}

/// A library path to show: a server link without its token.
pub fn shown_path(path: &str) -> String {
    if !is_server_link(path) {
        return path.to_string();
    }
    let Some(at) = path.find("token=") else { return path.to_string() };
    let end = path.get(at..).and_then(|rest| rest.find('&')).map_or(path.len(), |e| at + e);
    format!("{}token=…{}", path.get(..at).unwrap_or_default(), path.get(end..).unwrap_or_default())
}

/// What starts the key a library's variable mode is counted under ([`mode_key`]).
const MODE_KEY: &str = "mode:";

/// The key a library's variable mode is counted under in a document, among its variables:
/// [`MODE_KEY`] and a digest of its collection's id and its own in the library.
pub fn mode_key(collection: &str, mode: &str) -> String {
    let digest = figcraft_format::image_hash(format!("{collection}\n{mode}").as_bytes());
    format!("{MODE_KEY}{}", digest.get(..24).unwrap_or(&digest))
}

impl Session {
    /// The published library at `path`: a library file (read again when it changed) or a built-in
    /// library.
    ///
    /// # Errors
    ///
    /// When the file can't be read or holds no library, and for a library on a server or on
    /// another computer, neither of which is contacted.
    pub fn load_library(&mut self, path: &str) -> Result<Arc<PublishedLibrary>> {
        self.libraries.load(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn links_and_what_is_shown_of_them() {
        assert!(is_server_link("figcraft://join?host=h:1&file=f&token=t") && is_server_link(" WS://h:1/?file=f&token=t"));
        assert!(!is_server_link("C:/kits/ui.figcraft") && !is_server_link("/srv/ws://x"));
        assert_eq!(shown_path("figcraft://join?host=h:1&file=f&token=secret&x=1"), "figcraft://join?host=h:1&file=f&token=…&x=1");
        assert_eq!(shown_path("ws://h:1/?file=f&token=secret"), "ws://h:1/?file=f&token=…");
        assert_eq!(shown_path("/kits/token=ui.figcraft"), "/kits/token=ui.figcraft", "files are shown as they are");
    }

    /// A file that enables a team library opens and lists it with the reason it can't be read, and
    /// adding one is refused; neither contacts anything.
    #[test]
    fn a_library_on_a_server_is_named_but_never_read() {
        let mut s = Session::new();
        let refused = s.execute("library.add", &json!({"path": "ws://127.0.0.1:9/?file=f&token=t"})).unwrap_err().to_string();
        assert!(refused.contains("works offline"), "{refused}");
        let link = figcraft_doc::LibraryLink {
            id: "team".into(),
            name: "Team kit".into(),
            path: "wss://127.0.0.1:9/?file=f&token=secret".into(),
            version: 3,
            relative: String::new(),
        };
        let mut doc = s.doc().unwrap().clone();
        doc.libraries_mut().enabled.push(link);
        let mut s = Session::with_document(doc);
        let listed = s.execute("library.list", &json!({})).unwrap();
        assert_eq!(listed["libraries"][0]["name"], "Team kit");
        assert!(listed["libraries"][0]["error"].as_str().unwrap().contains("works offline"), "{listed}");
    }
}
