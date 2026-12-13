//! Smart animate between screens in the HTML prototype. As in the player, layers pair up by their
//! name path under the two screens (`match_layers`). The shallowest pairs that differ (place, size,
//! turn, opacity, fills, strokes or corners) become sprites: a picture of the layer on each screen
//! that the page's script moves from the one place to the other, crossfading the two, while the
//! rest of the screens dissolves (see `runtime/smart.js`). Layers in fixed or sticky layers, in
//! interactive components and with videos dissolve with their screen.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;

use figcraft_doc::proto::{Easing, Transition, match_layers};
use figcraft_geom::Rect;
use serde_json::{Value, json};

use super::{Document, NodeId, Pics, Result, easing_css, motion_class};

/// The most sprites one transition gets; one with more dissolves.
const MAX_SPRITES: usize = 48;

/// How a screen was drawn: its box on the page, scale, and what its picture leaves out (pinned
/// layers, video fills and interactive components' boxes), which the sprites' pictures leave out too.
pub(super) struct Shot {
    pub area: Rect,
    pub scale: f64,
    pub pinned: Vec<NodeId>,
    pub hide: Vec<(NodeId, usize)>,
    pub blank: Vec<NodeId>,
}

/// A smart animate link from screen `from` to screen `to` (their numbers), with its timing.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Edge {
    pub from: usize,
    pub to: usize,
    pub ms: u32,
    pub easing: Easing,
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.5
}

/// Whether layer `a` of `da` (in box `ra`) and layer `b` of `db` (in `rb`) look or sit differently.
fn differs((da, a, ra): (&Document, NodeId, Rect), (db, b, rb): (&Document, NodeId, Rect)) -> bool {
    let (Some(na), Some(nb)) = (da.node(a), db.node(b)) else { return false };
    let (Some(ba), Some(bb)) = (da.world_bounds(a), db.world_bounds(b)) else { return false };
    let moved = !(close(ba.x0 - ra.x0, bb.x0 - rb.x0)
        && close(ba.y0 - ra.y0, bb.y0 - rb.y0)
        && close(ba.width(), bb.width())
        && close(ba.height(), bb.height()));
    let [a0, a1, a2, a3, ..] = da.world_transform(a).as_coeffs();
    let [b0, b1, b2, b3, ..] = db.world_transform(b).as_coeffs();
    let turned = [(a0, b0), (a1, b1), (a2, b2), (a3, b3)].iter().any(|(x, y)| (x - y).abs() > 1e-3);
    moved || turned || (na.opacity - nb.opacity).abs() > 1e-3 || na.fills != nb.fills || na.strokes != nb.strokes || na.corners != nb.corners
}

/// Whether `id` lies under (or is) one of `roots`.
fn under(doc: &Document, roots: &[NodeId], id: NodeId) -> bool {
    roots.iter().any(|r| *r == id || doc.is_ancestor(*r, id))
}

/// The sprites of `edge`: the pairs `(on the screen left, on the screen shown)`, or None when
/// there are too many (it dissolves).
fn sprites(doc: &Document, frames: &[(NodeId, Rect)], shots: &[Shot], edge: Edge, videos: &[NodeId]) -> Option<Vec<(NodeId, NodeId)>> {
    let ((a, _), (b, _)) = (frames.get(edge.from)?, frames.get(edge.to)?);
    let (sa, sb) = (shots.get(edge.from)?, shots.get(edge.to)?);
    let mut out: Vec<(NodeId, NodeId)> = Vec::new();
    for (s, d) in match_layers(doc, *a, doc, *b) {
        if out.iter().any(|(c, _)| doc.is_ancestor(*c, s)) {
            continue;
        }
        let left = |shot: &Shot, id| {
            under(doc, &shot.pinned, id)
                || under(doc, &shot.blank, id)
                || videos.iter().any(|v| *v == id || doc.is_ancestor(*v, id) || doc.is_ancestor(id, *v))
        };
        if left(sa, s) || left(sb, d) || !doc.node(s).is_some_and(|n| n.visible) || !doc.node(d).is_some_and(|n| n.visible) {
            continue;
        }
        if differs((doc, s, sa.area), (doc, d, sb.area)) {
            out.push((s, d));
        }
    }
    (out.len() <= MAX_SPRITES).then_some(out)
}

/// A box in percent of `area`.
fn pct_box(doc: &Document, id: NodeId, area: Rect) -> Value {
    let r = doc.world_bounds(id).unwrap_or(area);
    let p = |v: f64, of: f64| (v / of * 100_000.0).round() / 1000.0;
    json!([p(r.x0 - area.x0, area.width()), p(r.y0 - area.y0, area.height()), p(r.width(), area.width()), p(r.height(), area.height())])
}

/// The screens of a page as drawn: each one's id and box, and how it was drawn.
pub(super) struct Screens<'a> {
    pub frames: &'a [(NodeId, Rect)],
    pub shots: &'a [Shot],
    /// The layers that play a video.
    pub videos: Vec<NodeId>,
}

/// The script's `SA` for `edges` (None without sprites), drawing what it needs into `pics`; what
/// plays as a dissolve goes into `left_out`.
pub(super) fn smart_script(
    pics: &mut Pics,
    doc: &Document,
    screens: &Screens,
    edges: &[Edge],
    motions: &mut Vec<(String, String)>,
    left_out: &mut BTreeSet<String>,
) -> Result<Option<String>> {
    let Screens { frames, shots, videos } = screens;
    let mut sa: HashMap<String, Value> = HashMap::new();
    for edge in edges {
        let Some(pairs) = sprites(doc, frames, shots, *edge, videos) else {
            left_out.insert(format!("smart animate with more than {MAX_SPRITES} layers that change (plays as dissolve)"));
            continue;
        };
        if pairs.is_empty() {
            continue;
        }
        let k = motion_class(motions, Transition::SmartAnimate, edge.ms, edge.easing);
        let (a, b) = (frames[edge.from].0, frames[edge.to].0);
        let (sa_shot, sb_shot) = (&shots[edge.from], &shots[edge.to]);
        let tag = |other: usize| (1u64 << 32) | other as u64;
        let froms: Vec<NodeId> = pairs.iter().map(|(s, _)| *s).collect();
        let tos: Vec<NodeId> = pairs.iter().map(|(_, d)| *d).collect();
        let pa = pics.shot(doc, a, sa_shot, &froms, tag(edge.to))?;
        let pb = pics.shot(doc, b, sb_shot, &tos, tag(edge.from))?;
        let mut list = Vec::new();
        for (s, d) in &pairs {
            list.push(json!([
                pics.of(doc, *s, sa_shot.scale)?,
                pct_box(doc, *s, sa_shot.area),
                pics.of(doc, *d, sb_shot.scale)?,
                pct_box(doc, *d, sb_shot.area)
            ]));
        }
        sa.insert(
            format!("s{}>s{}>t{k}", edge.from, edge.to),
            json!({"a": pa, "b": pb, "ms": (edge.easing.seconds(edge.ms) * 1000.0).round(), "e": easing_css(edge.easing), "s": list}),
        );
    }
    if sa.is_empty() {
        return Ok(None);
    }
    let mut out = String::new();
    let _ = write!(out, "const SA={};", Value::Object(sa.into_iter().collect()));
    Ok(Some(out))
}

/// The sprites of a smart animate change to between two variants of an interactive component
/// whose pictures cover `region`: `da` and `db` are the documents with each variant, `ka` and `kb`
/// their numbers. As `SA`'s entries (see `runtime/smart.js`), the boxes in percent of each
/// variant's picture; None when no layer changes or too many do (it dissolves).
pub(super) fn variant_sprites(
    pics: &mut Pics,
    (da, ka): (&Document, usize),
    (db, kb): (&Document, usize),
    region: NodeId,
    scale: f64,
    timing: (u32, Easing),
    left_out: &mut BTreeSet<String>,
) -> Result<Option<Value>> {
    let (Some(ra), Some(rb)) = (da.world_bounds(region), db.world_bounds(region)) else { return Ok(None) };
    let mut pairs: Vec<(NodeId, NodeId)> = Vec::new();
    for (s, d) in match_layers(da, region, db, region) {
        if pairs.iter().any(|(c, _)| da.is_ancestor(*c, s)) || !da.node(s).is_some_and(|n| n.visible) || !db.node(d).is_some_and(|n| n.visible) {
            continue;
        }
        if differs((da, s, ra), (db, d, rb)) {
            pairs.push((s, d));
        }
    }
    if pairs.len() > MAX_SPRITES {
        left_out.insert(format!("smart animate with more than {MAX_SPRITES} layers that change (plays as dissolve)"));
    }
    if pairs.is_empty() || pairs.len() > MAX_SPRITES {
        return Ok(None);
    }
    // Each variant's picture without its sprites, and the sprites, as looks of their own.
    let blank = |doc: &Document, ids: Vec<NodeId>| -> Result<Document> {
        let mut d = doc.clone();
        for id in ids {
            d.get_mut(id)?.opacity = 0.0;
        }
        Ok(d)
    };
    let look = |k: usize, other: usize| (1u64 << 40) | ((k as u64) << 16) | other as u64;
    let pa = pics.tagged(&blank(da, pairs.iter().map(|(s, _)| *s).collect())?, region, scale, look(ka, kb))?;
    let pb = pics.tagged(&blank(db, pairs.iter().map(|(_, d)| *d).collect())?, region, scale, look(kb, ka))?;
    let mut list = Vec::new();
    for (s, d) in &pairs {
        list.push(json!([
            pics.tagged(da, *s, scale, ka as u64 + 1)?,
            pct_box(da, *s, ra),
            pics.tagged(db, *d, scale, kb as u64 + 1)?,
            pct_box(db, *d, rb)
        ]));
    }
    let (ms, easing) = timing;
    Ok(Some(json!({"a": pa, "b": pb, "ms": (easing.seconds(ms) * 1000.0).round(), "e": easing_css(easing), "s": list})))
}
