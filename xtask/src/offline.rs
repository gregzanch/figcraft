//! `cargo xtask offline`: FigCraft works offline, and this keeps it that way (docs/offline.md).
//!
//! Three checks, each a list of findings:
//! - the dependencies: no crate in Cargo's resolved graph (every target; normal, build and test
//!   dependencies alike) is a network client, server, TLS, WebSocket or DNS crate, or opens
//!   addresses in a browser; crates that could open a socket but are here for something else each
//!   have a row that says for what ([`EXPLAINED`]), and features that would add a network API are
//!   refused ([`FEATURES`]);
//! - FigCraft's own sources: no TCP or UDP, no browser request API, no opened address, outside tests;
//! - the packages: no network or host-command permission, link scheme, update feed or package
//!   repository.
//!
//! It reads source text and names, so it can't see a socket opened through `unsafe` system calls
//! or inside an [`EXPLAINED`] crate.

use std::path::Path;
use std::process::Command;

/// Crates that must not be in the graph, by name, with what they do. [`DENIED_WORDS`] covers the
/// ones nobody thought of.
const DENIED: &[(&str, &str)] = &[
    ("ureq", "HTTP client"),
    ("reqwest", "HTTP client"),
    ("hyper", "HTTP client and server"),
    ("h2", "HTTP/2"),
    ("h3", "HTTP/3"),
    ("isahc", "HTTP client"),
    ("minreq", "HTTP client"),
    ("surf", "HTTP client"),
    ("ehttp", "HTTP client"),
    ("gloo-net", "browser requests"),
    ("tonic", "gRPC"),
    ("axum", "HTTP server"),
    ("actix-web", "HTTP server"),
    ("warp", "HTTP server"),
    ("rouille", "HTTP server"),
    ("tungstenite", "WebSockets"),
    ("tokio-tungstenite", "WebSockets"),
    ("ewebsock", "WebSockets"),
    ("socket2", "sockets"),
    ("smoltcp", "TCP/IP stack"),
    ("async-net", "sockets"),
    ("rustls", "TLS"),
    ("webpki-roots", "TLS root certificates"),
    ("rustls-native-certs", "TLS root certificates"),
    ("native-tls", "TLS"),
    ("schannel", "TLS"),
    ("security-framework", "TLS"),
    ("ring", "cryptography for TLS"),
    ("aws-lc-rs", "cryptography for TLS"),
    ("rcgen", "TLS certificates"),
    ("quinn", "QUIC"),
    ("trust-dns-resolver", "DNS"),
    ("hickory-resolver", "DNS"),
    ("hickory-proto", "DNS"),
    ("mdns-sd", "finds devices on the local network"),
    ("libp2p", "peer-to-peer networking"),
    ("webrtc", "peer-to-peer networking"),
    ("igd", "router port mapping"),
    ("igd-next", "router port mapping"),
    ("netdev", "network interfaces"),
    ("if-addrs", "network interfaces"),
    ("local-ip-address", "network interfaces"),
    ("git2", "fetches repositories"),
    ("gix", "fetches repositories"),
    ("webbrowser", "opens addresses in a browser"),
    ("open", "opens addresses in a browser"),
    ("opener", "opens addresses in a browser"),
    ("self_update", "update checks"),
    ("sparkle", "update checks"),
    ("sentry", "crash reports over the network"),
    ("posthog-rs", "usage reports over the network"),
    ("rmcp", "MCP over the network"),
];

/// A crate with one of these words in its name (`-` and `_` separate words) is refused too.
const DENIED_WORDS: &[&str] = &[
    "socket",
    "websocket",
    "websockets",
    "tls",
    "ssl",
    "openssl",
    "dns",
    "mdns",
    "quic",
    "curl",
    "grpc",
    "ftp",
    "ssh",
    "ssh2",
    "smtp",
    "mqtt",
    "rtc",
    "webrtc",
    "upnp",
    "telemetry",
];

/// Crates that contain or could open a socket, and what FigCraft has them for.
const EXPLAINED: &[(&str, &str)] = &[
    ("async-io", "waits on the desktop bus (zbus) and on child processes; FigCraft gives it no address"),
    ("mio", "waits for file changes (notify, through craft-platform); its socket types are compiled in and unused"),
    ("scoped-tls", "TLS here is thread-local storage"),
    ("tokio", "only wasm-bindgen-futures on Emscripten, a target FigCraft isn't built for; its `net` feature is off"),
    ("url", "parses text: `file:` addresses in xcap, a screen-capture crate craft-platform brings"),
    ("x11rb", "talks to the X server `DISPLAY` names, a local socket unless you name another computer"),
    ("zbus", "the desktop's own message bus (file dialogs, screen reader, portals), a local socket"),
    ("pulseaudio", "plays sound through the sound server, a local socket unless `PULSE_SERVER` names another computer"),
    ("uds_windows", "local sockets on Windows, for zbus"),
];

/// Features that would add a network API to a crate that is allowed.
const FEATURES: &[(&str, &[&str])] = &[
    ("tokio", &["net", "full"]),
    ("zbus", &["tokio", "tokio-vsock", "vsock"]),
    ("web-sys", &["WebSocket", "XmlHttpRequest", "EventSource", "RtcPeerConnection", "WebTransport", "RequestInit", "Request", "ServiceWorker"]),
];

/// Words of Rust code (comments, strings and tests aside) that reach the network or open an
/// address, with what to say about them.
const CODE: &[(&str, &str)] = &[
    ("std::net", "TCP/UDP"),
    ("TcpStream", "TCP"),
    ("TcpListener", "TCP"),
    ("UdpSocket", "UDP"),
    ("ToSocketAddrs", "looks up a host name"),
    ("fetch_with_", "a browser request"),
    ("XmlHttpRequest", "a browser request"),
    ("WebSocket", "a WebSocket"),
    ("WebTransport", "a browser request"),
    ("EventSource", "a browser request"),
    ("RtcPeerConnection", "a browser connection"),
    ("send_beacon", "a browser request"),
    ("egui::OpenUrl", "opens an address"),
    ("OutputCommand::OpenUrl", "opens an address"),
    ("open_url(", "opens an address"),
    ("open_url_with(", "opens an address"),
    ("open_with_url", "opens an address"),
    ("open_with_url_", "opens an address"),
    ("hyperlink(", "opens an address when clicked"),
    ("hyperlink_to(", "opens an address when clicked"),
    ("webbrowser::", "opens an address"),
];

/// Words of a page's HTML or script.
const PAGE: &[(&str, &str)] = &[
    ("fetch(", "a browser request"),
    ("XMLHttpRequest", "a browser request"),
    ("WebSocket", "a WebSocket"),
    ("EventSource", "a browser request"),
    ("sendBeacon", "a browser request"),
    ("src=\"http", "loads from another site"),
    ("href=\"http", "loads from or links to another site"),
];

/// First-party uses that are meant, each `(file, pattern, why)`. A row nothing matches is a finding.
const MEANT: &[(&str, &str, &str)] =
    &[("packaging/web/package_site.py", "fetch(", "the packaged page loads its own compressed module, beside it on the same site")];

/// What a package must not ask for or set up.
const PACKAGING: &[(&str, &str)] = &[
    ("--share=network", "Flatpak network access"),
    ("org.freedesktop.Flatpak", "Flatpak: running commands outside the sandbox"),
    ("x-scheme-handler", "a link scheme, so web pages can start the app"),
    ("CFBundleURLSchemes", "a link scheme, so web pages can start the app"),
    ("CFBundleURLTypes", "a link scheme, so web pages can start the app"),
    ("URL Protocol", "a link scheme, so web pages can start the app"),
    ("SUFeedURL", "an update feed"),
    ("NSLocalNetworkUsageDescription", "local network access"),
    ("com.apple.security.network", "network access"),
    ("UPDATE_INFO", "an AppImage update feed"),
    ("zsync", "an AppImage update feed"),
    ("ARPURLUPDATEINFO", "an update address"),
    ("sources.list.d", "a package repository"),
    ("yum.repos.d", "a package repository"),
    ("zypp/repos.d", "a package repository"),
    ("systemctl", "a service"),
    ("[Service]", "a service"),
];

/// Files of `packaging/` that name these to refuse or remove them.
const PACKAGING_MEANT: &[(&str, &str)] = &[
    ("packaging/check-app-specific.sh", "checks that the packages don't have them"),
    ("packaging/macos/nightly-lib.sh", "refuses a Nightly that declares a link scheme"),
    ("packaging/macos/nightly_plist.py", "removes the link schemes of a template"),
];

/// Runs the checks on the work tree at `root`, printing the findings; whether there were none.
pub fn check(root: &Path) -> bool {
    let mut found = Vec::new();
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let graph = Command::new(cargo).args(["metadata", "--format-version", "1"]).current_dir(root).output();
    match graph.ok().and_then(|o| serde_json::from_slice(&o.stdout).ok()) {
        Some(v) => found.extend(dependencies(&packages(&v))),
        None => found.push("cargo metadata failed, so the dependencies weren't checked".into()),
    }
    let mut meant = vec![false; MEANT.len()];
    for dir in ["crates", "apps", "plugins", "packaging"] {
        super::walk(&root.join(dir), &mut |p| {
            let rel = p.strip_prefix(root).map(|r| r.to_string_lossy().replace('\\', "/")).unwrap_or_default();
            if rel.split('/').any(|part| part == "target") {
                return;
            }
            let Ok(text) = std::fs::read_to_string(p) else { return };
            for f in source(&rel, &text) {
                match MEANT.iter().position(|(file, pattern, _)| *file == rel && *pattern == f.pattern) {
                    Some(i) => meant[i] = true,
                    None => found.push(format!("{rel}:{}: `{}`: {}", f.line, f.pattern, f.what)),
                }
            }
            if dir == "packaging" {
                found.extend(packaging(&rel, &text));
            }
        });
    }
    for (row, _) in MEANT.iter().zip(&meant).filter(|(_, m)| !**m) {
        found.push(format!("xtask/src/offline.rs: nothing in {} uses `{}` any more: remove its row", row.0, row.1));
    }
    found.sort();
    if found.is_empty() {
        eprintln!("offline: ok");
        return true;
    }
    eprintln!("offline: {} finding(s) (docs/offline.md says what the check is for):\n  {}", found.len(), found.join("\n  "));
    false
}

/// A resolved package: its name, version and the features it is built with.
struct Package {
    name: String,
    version: String,
    features: Vec<String>,
}

/// The resolved packages of `cargo metadata`'s answer, for every target.
fn packages(metadata: &serde_json::Value) -> Vec<Package> {
    let list = |v: &serde_json::Value| v.as_array().cloned().unwrap_or_default();
    let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_string();
    let mut names = std::collections::HashMap::new();
    for p in list(&metadata["packages"]) {
        names.insert(text(&p["id"]), (text(&p["name"]), text(&p["version"])));
    }
    let nodes = list(&metadata["resolve"]["nodes"]);
    nodes
        .iter()
        .filter_map(|n| {
            let (name, version) = names.get(n["id"].as_str()?)?.clone();
            Some(Package { name, version, features: list(&n["features"]).iter().map(text).collect() })
        })
        .collect()
}

fn dependencies(packages: &[Package]) -> Vec<String> {
    if packages.is_empty() {
        return vec!["cargo metadata lists no packages, so the dependencies weren't checked".into()];
    }
    let mut out = Vec::new();
    for p in packages {
        let crate_ = format!("dependency {} {}", p.name, p.version);
        let how = "`cargo tree --workspace --target all -i` shows who brings it";
        let words = || p.name.split(['-', '_']);
        if let Some((_, what)) = DENIED.iter().find(|(n, _)| *n == p.name.replace('_', "-") || *n == p.name) {
            out.push(format!("{crate_}: {what} ({how})"));
        } else if !EXPLAINED.iter().any(|(n, _)| *n == p.name) && words().any(|w| DENIED_WORDS.contains(&w) || w.starts_with("http")) {
            out.push(format!("{crate_}: its name says it is for the network ({how}; if it isn't, say so in EXPLAINED)"));
        }
        for (_, refused) in FEATURES.iter().filter(|(n, _)| *n == p.name) {
            for f in p.features.iter().filter(|f| refused.contains(&f.as_str())) {
                out.push(format!("{crate_}: its feature `{f}` adds a network API"));
            }
        }
    }
    for (name, _) in EXPLAINED.iter().filter(|(n, _)| !packages.iter().any(|p| p.name == *n)) {
        out.push(format!("xtask/src/offline.rs: {name} is no longer a dependency: remove its row"));
    }
    out
}

struct Use {
    line: usize,
    pattern: &'static str,
    what: &'static str,
}

/// The network and open-an-address uses in the file `rel`; tests aside.
fn source(rel: &str, text: &str) -> Vec<Use> {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    let test = stem == "tests" || stem.ends_with("_tests") || stem.ends_with("-tests") || stem.ends_with("-test");
    if test || rel.split('/').any(|d| d == "tests" || d == "benches") {
        return Vec::new();
    }
    let (code, patterns) = match name.rsplit_once('.').map(|(_, e)| e) {
        Some("rs") => (without_tests(&code_only(text)), CODE),
        Some("html" | "js" | "mjs" | "ts") => (text.to_string(), PAGE),
        Some("py") if rel.starts_with("packaging/web/") => (text.to_string(), PAGE),
        _ => return Vec::new(),
    };
    let mut out = Vec::new();
    for (i, line) in code.lines().enumerate() {
        for (pattern, what) in patterns {
            if has(line, pattern) && !(line.contains("fn ") && pattern.starts_with("open_url")) {
                out.push(Use { line: i + 1, pattern, what });
            }
        }
    }
    out
}

/// Whether `line` has `pattern` as whole names: `MyWebSocket` and `reopen_url(` don't count.
fn has(line: &str, pattern: &str) -> bool {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    // These go on: `fetch_with_str`, `webbrowser::open`, `src="https://…`.
    let goes_on = pattern.ends_with(['_', '(', ':']) || pattern.ends_with("=\"http");
    line.match_indices(pattern).any(|(i, _)| {
        let before = line[..i].chars().next_back().is_some_and(word) && pattern.starts_with(word);
        let after = !goes_on && line[i + pattern.len()..].chars().next().is_some_and(word);
        !before && !after
    })
}

/// Rust source with comments, strings and character literals blanked, line for line.
fn code_only(src: &str) -> String {
    let c: Vec<char> = src.chars().collect();
    let mut out: Vec<char> = Vec::with_capacity(c.len());
    let blank =
        |out: &mut Vec<char>, from: usize, to: usize| out.extend(c[from..to.min(c.len())].iter().map(|&x| if x == '\n' { '\n' } else { ' ' }));
    let at = |i: usize| c.get(i).copied().unwrap_or('\0');
    let mut i = 0;
    while i < c.len() {
        let start = i;
        if at(i) == '/' && at(i + 1) == '/' {
            while i < c.len() && at(i) != '\n' {
                i += 1;
            }
        } else if at(i) == '/' && at(i + 1) == '*' {
            let mut depth = 0;
            while i < c.len() {
                match (at(i), at(i + 1)) {
                    ('/', '*') => (depth, i) = (depth + 1, i + 2),
                    ('*', '/') => (depth, i) = (depth - 1, i + 2),
                    _ => i += 1,
                }
                if depth == 0 {
                    break;
                }
            }
        } else if let Some(hashes) = raw_string(&c, i) {
            // From the opening quote to a quote with as many `#`.
            while at(i) != '"' {
                i += 1;
            }
            i += 1;
            while i < c.len() && !(at(i) == '"' && (1..=hashes).all(|h| at(i + h) == '#')) {
                i += 1;
            }
            i += 1 + hashes;
        } else if at(i) == '"' {
            i += 1;
            while i < c.len() && at(i) != '"' {
                i += if at(i) == '\\' { 2 } else { 1 };
            }
            i += 1;
        } else if at(i) == '\'' && (at(i + 1) == '\\' || at(i + 2) == '\'') {
            // A character, not a lifetime.
            i += if at(i + 1) == '\\' { 3 } else { 2 };
            while i < c.len() && at(i) != '\'' {
                i += 1;
            }
            i += 1;
        } else {
            out.push(c[i]);
            i += 1;
            continue;
        }
        blank(&mut out, start, i);
        i = i.min(c.len());
    }
    out.into_iter().collect()
}

/// The number of `#` of the raw string that starts at `i` (`r"`, `r#"`, `br"`…), when one does.
fn raw_string(c: &[char], i: usize) -> Option<usize> {
    if i > 0 && c.get(i - 1).is_some_and(|p| p.is_alphanumeric() || *p == '_') {
        return None;
    }
    let r = if c.get(i) == Some(&'b') { i + 1 } else { i };
    if c.get(r) != Some(&'r') {
        return None;
    }
    let hashes = c[r + 1..].iter().take_while(|x| **x == '#').count();
    (c.get(r + 1 + hashes) == Some(&'"')).then_some(hashes)
}

/// `code` (from [`code_only`]) with the items under `#[cfg(test)]` or `#[test]` blanked, line for
/// line.
fn without_tests(code: &str) -> String {
    let mut out = code.to_string();
    for attr in ["#[cfg(test)]", "#[cfg(all(test", "#[test]"] {
        let mut from = 0;
        while let Some(i) = out[from..].find(attr).map(|i| i + from) {
            let end = item_end(&out, i);
            let blanked: String = out[i..end].chars().map(|c| if c == '\n' { "\n".to_string() } else { " ".repeat(c.len_utf8()) }).collect();
            out.replace_range(i..end, &blanked);
            from = end;
        }
    }
    out
}

/// Where the item whose attributes start at `from` ends: after its `;`, or its closing brace.
fn item_end(code: &str, from: usize) -> usize {
    let mut depth = 0i32;
    let mut attribute = false;
    for (i, c) in code[from..].char_indices() {
        match c {
            '#' if depth == 0 => attribute = true,
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                depth -= 1;
                if depth < 0 {
                    return from + i;
                }
                if depth == 0 && c == '}' {
                    return from + i + 1;
                }
                if depth == 0 && attribute && c == ']' {
                    attribute = false;
                }
            }
            ';' if depth == 0 => return from + i + 1,
            // A field, variant or match arm.
            ',' if depth == 0 => return from + i + 1,
            _ => {}
        }
    }
    code.len()
}

/// What the packaging file `rel` asks for that an offline app doesn't need. Comments count too:
/// a commented permission is one uncommenting away.
fn packaging(rel: &str, text: &str) -> Vec<String> {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    if name.ends_with(".md") || name.ends_with("_tests.py") || name.ends_with("-tests.py") || PACKAGING_MEANT.iter().any(|(f, _)| *f == rel) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        for (pattern, what) in PACKAGING {
            if line.contains(pattern) {
                out.push(format!("{rel}:{}: `{pattern}`: {what}", i + 1));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn graph(extra: &[(&str, &[&str])]) -> Vec<Package> {
        let own = [("figcraft", &[] as &[&str]), ("serde", &["derive"]), ("web-sys", &["Window", "Crypto"])];
        let explained = EXPLAINED.iter().map(|(n, _)| (*n, &[] as &[&str]));
        own.into_iter()
            .chain(explained)
            .chain(extra.iter().copied())
            .map(|(name, features)| Package {
                name: name.into(),
                version: "1.0.0".into(),
                features: features.iter().map(|f| f.to_string()).collect(),
            })
            .collect()
    }

    fn uses(rel: &str, text: &str) -> Vec<(usize, &'static str)> {
        source(rel, text).into_iter().map(|u| (u.line, u.pattern)).collect()
    }

    #[test]
    fn a_graph_without_network_crates_passes() {
        assert_eq!(dependencies(&graph(&[])), Vec::<String>::new());
        assert_eq!(dependencies(&[]).len(), 1, "an empty graph isn't a pass");
    }

    #[test]
    fn network_crates_are_found_by_name_and_by_word() {
        for name in ["ureq", "reqwest", "hyper", "rustls", "ring", "tungstenite", "socket2", "webbrowser", "self_update", "aws_lc_rs"] {
            let found = dependencies(&graph(&[(name, &[])]));
            assert!(found.len() == 1 && found[0].contains(name), "{name}: {found:?}");
        }
        for name in ["tiny-http", "httparse", "openssl-sys", "some_websocket", "curl-sys", "dns-lookup", "craft-telemetry"] {
            assert_eq!(dependencies(&graph(&[(name, &[])])).len(), 1, "{name}");
        }
        // Names that only look like one.
        for name in ["wayland-protocols", "string-cache", "opentype", "spring", "open-enum", "attohash"] {
            assert_eq!(dependencies(&graph(&[(name, &[])])), Vec::<String>::new(), "{name}");
        }
    }

    #[test]
    fn features_that_add_a_network_api_are_found() {
        assert!(dependencies(&graph(&[("tokio", &["rt", "net"])]))[0].contains("`net`"));
        assert!(dependencies(&graph(&[("web-sys", &["Window", "WebSocket"])]))[0].contains("`WebSocket`"));
    }

    #[test]
    fn an_explained_crate_that_left_is_a_finding() {
        let left: Vec<Package> = graph(&[]).into_iter().filter(|p| p.name != "mio").collect();
        assert_eq!(dependencies(&left).len(), 1);
    }

    #[test]
    fn packages_come_from_the_resolved_graph() {
        let v = json!({
            "packages": [{"id": "a", "name": "ureq", "version": "3.0.0"}, {"id": "b", "name": "optional-unused", "version": "1.0.0"}],
            "resolve": {"nodes": [{"id": "a", "features": ["tls"]}]},
        });
        let p = packages(&v);
        assert_eq!((p.len(), p[0].name.as_str(), p[0].version.as_str(), p[0].features.clone()), (1, "ureq", "3.0.0", vec!["tls".to_string()]));
        assert!(packages(&json!({})).is_empty());
    }

    #[test]
    fn code_that_reaches_the_network_or_opens_an_address_is_found() {
        let src = "use std::net::TcpListener;\nfn go(w: &Window) {\n    w.fetch_with_str(\"x\");\n    ctx.open_url(egui::OpenUrl::new_tab(u));\n    ui.hyperlink_to(a, b);\n}\n";
        let found = uses("crates/x/src/lib.rs", src);
        assert_eq!(found, [(1, "std::net"), (1, "TcpListener"), (3, "fetch_with_"), (4, "egui::OpenUrl"), (4, "open_url("), (5, "hyperlink_to(")]);
        assert_eq!(uses("apps/w/src/web.rs", "w.open_with_url_and_target(u, t);"), [(1, "open_with_url_")]);
    }

    #[test]
    fn local_sockets_model_names_comments_strings_and_tests_are_not() {
        let src = r##"
//! Uses std::net nowhere. TcpStream
use std::os::unix::net::UnixStream;
/* a WebSocket /* nested */ TcpStream */
const S: &str = "std::net::TcpStream \" WebSocket";
const R: &str = r#"TcpStream " WebSocket"#;
fn a<'a>(x: &'a str) -> char { let _ = Action::OpenUrl { url }; '"' }
fn open_url(&mut self, url: &str);
struct MyWebSocketLike; fn reopen_url() {}
#[cfg(test)]
use std::net::TcpStream;
#[cfg(test)]
#[allow(dead_code)]
mod tests {
    fn t() { let _ = std::net::TcpListener::bind("x"); if a { b } }
}
#[test]
fn u() { TcpStream::connect(1); }
fn after() {}
"##;
        assert_eq!(uses("crates/x/src/lib.rs", src), []);
        for file in ["crates/x/src/net_tests.rs", "crates/x/src/tests.rs", "crates/x/tests/it/a.rs"] {
            assert_eq!(uses(file, "use std::net::TcpStream;"), [], "{file}");
        }
        // What follows a test item still counts.
        let src = "#[cfg(test)]\nmod t { fn x() {} }\nfn f() { TcpStream::connect(a) }\n";
        assert_eq!(uses("crates/x/src/lib.rs", src), [(3, "TcpStream")]);
        // So does code only built outside tests.
        assert_eq!(uses("crates/x/src/lib.rs", "#[cfg(not(test))]\nuse std::net::TcpStream;\n").len(), 2);
    }

    #[test]
    fn pages_and_scripts_are_read() {
        assert_eq!(uses("apps/w/index.html", "<script src=\"https://x.example/a.js\"></script>"), [(1, "src=\"http")]);
        assert_eq!(uses("apps/w/a.js", "const r = await fetch('/x');"), [(1, "fetch(")]);
        assert_eq!(uses("apps/w/index.html", "<link data-trunk rel=\"rust\">"), []);
    }

    #[test]
    fn packages_ask_for_no_network() {
        let flatpak = "finish-args:\n  - --socket=wayland\n  - --share=network\n  - --talk-name=org.freedesktop.Flatpak\n";
        assert_eq!(packaging("packaging/linux/flatpak/a.yml", flatpak).len(), 2);
        assert_eq!(packaging("packaging/linux/flatpak/a.yml", "finish-args:\n  - --share=ipc\n"), Vec::<String>::new());
        assert_eq!(packaging("packaging/linux/postinst.sh", "cat > /etc/apt/sources.list.d/a.list").len(), 1);
        assert_eq!(packaging("packaging/linux/a.desktop", "MimeType=application/x-figcraft;x-scheme-handler/figcraft;").len(), 1);
        assert_eq!(packaging("packaging/check-app-specific.sh", "grep -- --share=network"), Vec::<String>::new());
    }
}
