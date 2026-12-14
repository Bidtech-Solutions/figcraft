//! Frames that scroll inside a screen in the HTML prototype. As in the player, a frame whose
//! content overflows the way its overflow allows scrolls on its own: the page draws it as a box of
//! its size that scrolls (`overflow: auto`), holding a picture of its content, the content's text
//! and the links of the layers in it. The screen's picture keeps the frame's own background and
//! leaves the content out (its room kept), so the background stays as the content scrolls.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;

use figcraft_doc::proto::{Overflow, ScrollPosition};
use figcraft_geom::Rect;

use super::{Document, NodeId, Pics, Pinned, Result, attr_escape, scroll_area, states, text_spans};

/// Why a frame that scrolls inside its screen shows as it is.
pub(super) const SCROLL_LEFT: &str = "scrolling inside screens (those frames show as they are)";

/// A frame that scrolls inside a screen: its id, its element's id (`b3`), the box it shows on the
/// page and the content it scrolls through (both in page units, the content from the box's
/// top-left), and the axes it scrolls on.
pub(super) struct ScrollBox {
    pub id: NodeId,
    pub name: String,
    pub view: Rect,
    pub content: Rect,
    pub axes: (bool, bool),
}

/// Whether `id` lies inside (not is) layer `root`.
fn inside(doc: &Document, root: NodeId, id: NodeId) -> bool {
    doc.is_ancestor(root, id)
}

/// Why frame `id` of screen `frame` can't scroll as a box of its own, if it can't.
fn refused(doc: &Document, id: NodeId, pinned: &[Pinned], regions: &[NodeId], videos: &HashMap<NodeId, String>) -> Option<&'static str> {
    let [a, b, c, d, ..] = doc.world_transform(id).as_coeffs();
    let turned = b.abs() > 1e-6 || c.abs() > 1e-6 || a <= 0.0 || d <= 0.0;
    let in_pin = pinned.iter().any(|(p, ..)| *p == id || inside(doc, *p, id));
    let meets_state = regions.iter().any(|r| *r == id || inside(doc, *r, id) || inside(doc, id, *r));
    let plays = videos.keys().any(|v| *v == id || inside(doc, id, *v));
    (turned || in_pin || meets_state || plays).then_some(SCROLL_LEFT)
}

/// The frames inside screen `frame` that scroll, each the next name from `count`; those that
/// can't (turned, in a fixed or sticky layer, around or in an interactive component, with a video,
/// or inside another that scrolls) show as they are, and `left_out` says so.
pub(super) fn scroll_boxes(
    doc: &Document,
    frame: NodeId,
    pinned: &[Pinned],
    regions: &[NodeId],
    videos: &HashMap<NodeId, String>,
    count: &mut usize,
    left_out: &mut BTreeSet<String>,
) -> Vec<ScrollBox> {
    let mut out: Vec<ScrollBox> = Vec::new();
    for id in doc.subtree(frame) {
        if id == frame || !doc.node(id).is_some_and(|n| n.overflow != Overflow::None) {
            continue;
        }
        // Nothing to scroll through: it shows as it is, as in the player.
        let Some(((vw, vh), (cw, ch))) = scroll_area(doc, id, None) else { continue };
        if !std::iter::once(id).chain(doc.ancestors(id)).all(|a| doc.node(a).is_some_and(|n| n.visible)) {
            continue;
        }
        if out.iter().any(|b| inside(doc, b.id, id)) {
            left_out.insert(SCROLL_LEFT.into());
            continue;
        }
        if let Some(why) = refused(doc, id, pinned, regions, videos) {
            left_out.insert(why.into());
            continue;
        }
        let n = doc.node(id).map(|n| n.children.clone()).unwrap_or_default();
        if n.iter().filter_map(|c| doc.node(*c)).any(|c| c.visible && c.scroll_position != ScrollPosition::Scrolls) {
            left_out.insert("fixed and sticky layers inside a frame that scrolls in its screen (they scroll with it)".into());
        }
        if states::covered(doc, frame, id) {
            left_out.insert("layers drawn over a frame that scrolls in its screen (it shows over them)".into());
        }
        let [.., x, y] = doc.world_transform(id).as_coeffs();
        let view = Rect::new(x, y, x + vw, y + vh);
        let content = Rect::new(x, y, x + cw, y + ch);
        *count += 1;
        out.push(ScrollBox { id, name: format!("b{count}"), view, content, axes: (cw > vw, ch > vh) });
    }
    out
}

/// `doc` with the frame of box `b` grown to all of its content, so nothing in it is clipped.
pub(super) fn grown(doc: &Document, b: &ScrollBox) -> Result<Document> {
    let mut out = doc.clone();
    let n = out.get_mut(b.id)?;
    (n.width, n.height) = (b.content.width(), b.content.height());
    Ok(out)
}

/// The box a frame that scrolls inside its screen (`area`) shows as, with its content's picture,
/// its text and its `links` (placed in the content); and whether it has text.
pub(super) fn box_html(
    pics: &mut Pics,
    doc: &Document,
    b: &ScrollBox,
    links: &str,
    area: Rect,
    scale: f64,
    budget: &mut super::Words,
) -> Result<(String, bool)> {
    // The content on its own: the frame grown to all of it, without its own background (that
    // stays in the screen's picture, under the box).
    let mut content = grown(doc, b)?;
    {
        let n = content.get_mut(b.id)?;
        n.fills.clear();
        n.strokes.clear();
        n.effects.clear();
    }
    let tag = (2u64 << 32) | b.name[1..].parse::<u64>().unwrap_or(0);
    let src = pics.tagged(&content, b.id, scale, tag)?;
    let words = text_spans(doc, b.id, &[], b.content, budget);
    let pct = |v: f64, of: f64| v / of * 100.0;
    let axis = |on: bool| if on { "auto" } else { "hidden" };
    let mut out = String::new();
    let _ = write!(
        out,
        "<div class=\"sb\" id=\"{}\" tabindex=\"0\" role=\"region\" aria-label=\"{}\" style=\"left:{:.3}%;top:{:.3}%;width:{:.3}%;height:{:.3}%;overflow:{} {}\"><div class=\"sc\" style=\"width:{:.3}%;aspect-ratio:{:.2}/{:.2}\"><img alt=\"\" src=\"{}\">{words}{links}</div></div>",
        b.name,
        attr_escape(&doc.get(b.id)?.name),
        pct(b.view.x0 - area.x0, area.width()),
        pct(b.view.y0 - area.y0, area.height()),
        pct(b.view.width(), area.width()),
        pct(b.view.height(), area.height()),
        axis(b.axes.0),
        axis(b.axes.1),
        pct(b.content.width(), b.view.width()),
        b.content.width(),
        b.content.height(),
        attr_escape(&src),
    );
    Ok((out, !words.is_empty()))
}
