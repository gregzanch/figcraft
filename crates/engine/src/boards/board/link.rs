//! Link cards (#2205): a web address on a board as a card ([`BoardItem::Link`]) naming the page by
//! its address and site, made from the address alone. Cards made by a version that read pages from
//! the web keep the title, description and picture they were given: those are layers of the file.

use figcraft_color::{Color, Paint};
use figcraft_doc::{AutoLayout, BoardItem, LayoutMode, NodeId, NodeKind, Sizing, TextAlignH};
use serde_json::{Value, json};

use super::code::coord;
use super::items::{add, add_text, soft_shadow};
use super::{AUTHOR_INK, INK, Result, Session, bad, parent_of, req_string, req_targets, require};

/// The card's width, padding and gap between its layers.
const LINK_W: f64 = 320.0;
const LINK_PAD: f64 = 12.0;
const LINK_GAP: f64 = 4.0;
/// The longest address a card takes.
const MAX_URL: usize = 2048;

/// `text` when it is one web address (`http` or `https`, nothing else around it): what a paste on
/// a board turns into a link card.
pub fn web_address(text: &str) -> Option<&str> {
    let url = text.trim();
    let (scheme, rest) = url.split_once("://")?;
    let ok = (scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
        && url.len() <= MAX_URL
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
        && !host(rest).is_empty();
    ok.then_some(url)
}

/// The host of an address without its scheme (no credentials, no port).
fn host(rest: &str) -> &str {
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    host.rsplit_once(':').filter(|(_, port)| port.chars().all(|c| c.is_ascii_digit())).map_or(host, |(h, _)| h)
}

/// The site a card names for `url`: its host without a leading `www.`.
fn site_of(url: &str) -> String {
    let h = host(url.split_once("://").map_or(url, |(_, r)| r));
    h.strip_prefix("www.").unwrap_or(h).to_ascii_lowercase()
}

pub(super) fn link_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "board.link";
    require(s, cmd)?;
    let url = req_string(cmd, p, "url")?;
    let url = web_address(&url).ok_or_else(|| bad(cmd, "`url` is one http or https address"))?.to_string();
    let parent = parent_of(cmd, s, p)?;
    let (vx, vy) = {
        let ds = s.ds()?;
        let c = ds.doc.world_transform(parent).inverse() * figcraft_geom::Point::new(ds.view.cx, ds.view.cy);
        (c.x, c.y)
    };
    let x = coord(cmd, p, "x", vx - LINK_W / 2.0)?;
    let y = coord(cmd, p, "y", vy - 40.0)?;
    let doc = s.doc_mut()?;
    let inner = LINK_W - 2.0 * LINK_PAD;
    let card = add(doc, parent, NodeKind::Frame, "Link", (x, y), (LINK_W, 80.0), |n| {
        n.fills = vec![Paint::solid(Color::WHITE)];
        n.corners.radii = [8.0; 4];
        n.effects = vec![soft_shadow()];
        n.layout = Some(AutoLayout { mode: LayoutMode::Vertical, gap: LINK_GAP, padding: [LINK_PAD; 4], ..AutoLayout::default() });
        n.child_layout.sizing_v = Sizing::Hug;
        n.board = Some(BoardItem::Link { url: url.clone(), title: None, description: None, site: None, picture: None });
    })?;
    let title = add_text(doc, card, &url, 14.0, INK, TextAlignH::Left, inner)?;
    if let Some(NodeKind::Text(td)) = doc.node_mut(title).map(|n| &mut n.kind) {
        td.style.font_style = "Bold".into();
    }
    let site = add_text(doc, card, &site_of(&url), 12.0, AUTHOR_INK, TextAlignH::Left, inner)?;
    if let Some(BoardItem::Link { title: t, site: st, .. }) = &mut doc.get_mut(card)?.board {
        (*t, *st) = (Some(title), Some(site));
    }
    s.set_selection(vec![card]);
    Ok(json!({"id": card, "url": url}))
}

/// The link card `p` names (`id`, default the selection) and its address.
fn card(cmd: &str, s: &Session, p: &Value) -> Result<(NodeId, String)> {
    let id = req_targets(cmd, s, p)?.first().copied().ok_or_else(|| bad(cmd, "select a link card"))?;
    match s.doc()?.get(id)?.board.clone() {
        Some(BoardItem::Link { url, .. }) => Ok((id, url)),
        _ => Err(bad(cmd, "that isn't a link card")),
    }
}

/// `board.openLink`: the window copies the card's address, to open wherever the person likes.
pub(super) fn open_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "board.openLink";
    require(s, cmd)?;
    let (id, url) = card(cmd, s, p)?;
    s.request_ui("link.copy", json!({"url": url}));
    Ok(json!({"id": id, "url": url}))
}
