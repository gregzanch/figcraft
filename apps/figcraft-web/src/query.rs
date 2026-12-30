//! The flags the page's URL query sets.

/// Whether the page's control channel, `window.figcraft`, is asked for (it is installed only then):
/// `search` (`location.search`, with or without its `?`) has a `control` entry (`?control`, or
/// `?control=…` with any value), or the canvas has `data-control` (a page running FigCraft in its
/// own document cannot always choose its URL).
pub fn control(search: &str, data_control: bool) -> bool {
    data_control || search.strip_prefix('?').unwrap_or(search).split('&').any(|entry| entry.split('=').next() == Some("control"))
}

/// Whether the host confirms saves ([`crate::host_saves`]): `search` (`location.search`, with or
/// without its `?`) has exactly `save=managed`, or the canvas has `data-save="managed"` (a page
/// running FigCraft in its own document). Without either, a file counts as saved once it is
/// handed to the host, as before.
pub fn confirms_saves(search: &str, data_save: Option<&str>) -> bool {
    search.strip_prefix('?').unwrap_or(search).split('&').any(|entry| entry == "save=managed") || data_save == Some("managed")
}
