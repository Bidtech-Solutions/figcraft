//! Change to in the HTML prototype: an instance that a "Change to" action swaps for another variant
//! shows each variant it can reach as a picture of its own, with that variant's links, text and
//! After delay links, and the page's script shows one of them at a time (see `runtime/state.js`).
//! A variant that resizes its instance lays out what is around it again, as the player does: the
//! pictures then cover the nearest layer around it outside which nothing moves in any variant,
//! each at its size in that variant.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::fmt::Write as _;

use figcraft_doc::proto::{Action, MAX_ACTION_DEPTH};
use figcraft_geom::Rect;

use super::{
    Document, Link, NodeId, NodeKind, Pics, Pinned, Programs, Result, attr_escape, delayed_links, hotspot_attrs, link_attrs, links_of, smart,
    text_spans,
};

/// The most variants one instance shows; the rest are left out.
const MAX_STATES: usize = 16;

/// An instance that changes variant on a screen: its id, the layer its pictures cover, its name in
/// the page (`h3`) and each variant it shows, the one it starts with first, with the document as it
/// is with that variant.
pub(super) struct Holder {
    pub id: NodeId,
    pub region: NodeId,
    pub name: String,
    pub states: Vec<(NodeId, Document)>,
}

/// The variants `actions` change instances to, in conditionals too.
fn change_dests(actions: &[Action], depth: usize, out: &mut Vec<NodeId>) {
    for a in actions {
        match a {
            Action::ChangeTo { dest } => out.push(*dest),
            Action::Conditional { blocks } if depth < MAX_ACTION_DEPTH => {
                for b in blocks {
                    change_dests(&b.actions, depth + 1, out);
                }
            }
            _ => {}
        }
    }
}

/// The instances under `root` that the change to actions on layers under `root` swap, each with
/// the variants those actions name.
fn swaps_under(doc: &Document, root: NodeId) -> Vec<(NodeId, NodeId)> {
    let mut out = Vec::new();
    for node in doc.subtree(root) {
        let Some(n) = doc.node(node) else { continue };
        let mut dests = Vec::new();
        for it in &n.interactions {
            change_dests(&it.actions, 0, &mut dests);
        }
        for dest in dests {
            if !doc.contains(dest) {
                continue;
            }
            if let Some(h) = crate::proto_run::change_to_target(doc, node, dest)
                && (h == root || doc.is_ancestor(root, h))
            {
                out.push((h, dest));
            }
        }
    }
    out
}

/// `doc` with instance `id` showing variant `dest`, laid out again as the player does.
fn swapped(doc: &Document, id: NodeId, dest: NodeId) -> Option<Document> {
    let mut d = doc.clone();
    match &mut d.node_mut(id)?.kind {
        NodeKind::Instance { component, .. } => *component = dest,
        _ => return None,
    }
    crate::normalize(&mut d, doc);
    // It plays the new variant's interactions.
    crate::proto_run::play_interactions(&mut d);
    Some(d)
}

fn near(a: Option<Rect>, b: Option<Rect>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => (a.x0 - b.x0).abs() < 0.01 && (a.y0 - b.y0).abs() < 0.01 && (a.x1 - b.x1).abs() < 0.01 && (a.y1 - b.y1).abs() < 0.01,
        (None, None) => true,
        _ => false,
    }
}

/// Whether every layer of `frame` outside `region` (the layers around it included) is where it was
/// in `a`: then `region` alone looks different in `b`, at its size there.
fn settled(a: &Document, b: &Document, frame: NodeId, region: NodeId) -> bool {
    a.subtree(frame).into_iter().filter(|n| *n != region && !a.is_ancestor(region, *n)).all(|n| near(a.world_bounds(n), b.world_bounds(n)))
}

/// Whether a visible layer drawn after `region`, outside it, covers part of it.
pub(super) fn covered(doc: &Document, frame: NodeId, region: NodeId) -> bool {
    let Some(r) = doc.world_bounds(region) else { return false };
    let mut child = region;
    while child != frame {
        let Some(parent) = doc.node(child).and_then(|n| n.parent) else { return false };
        let Some(siblings) = doc.node(parent).map(|n| n.children.clone()) else { return false };
        let after = siblings.iter().skip_while(|c| **c != child).skip(1);
        for c in after {
            if doc.node(*c).is_some_and(|n| n.visible && n.opacity > 0.001)
                && let Some(b) = doc.world_bounds(*c)
            {
                let o = b.intersect(r);
                if o.width() > 0.0 && o.height() > 0.0 {
                    return true;
                }
            }
        }
        child = parent;
    }
    false
}

/// The instances of screen `frame` that change variant, with the variants they reach; `pinned`
/// layers and `videos` keep theirs (left out), as do instances whose pictures would meet another's.
/// Each gets the next name from `count`.
pub(super) fn holders(
    doc: &Document,
    frame: NodeId,
    pinned: &[Pinned],
    videos: &HashMap<NodeId, String>,
    count: &mut usize,
    left_out: &mut BTreeSet<String>,
) -> Vec<Holder> {
    let mut found: Vec<(NodeId, Vec<NodeId>)> = Vec::new();
    for (h, dest) in swaps_under(doc, frame) {
        match found.iter_mut().find(|(id, _)| *id == h) {
            Some((_, dests)) => dests.push(dest),
            None => found.push((h, vec![dest])),
        }
    }
    let mut out: Vec<Holder> = Vec::new();
    for (h, dests) in found {
        let Some(NodeKind::Instance { component, .. }) = doc.node(h).map(|n| &n.kind) else { continue };
        let mut states = vec![(*component, doc.clone())];
        let mut queue: VecDeque<NodeId> = dests.into();
        while let Some(v) = queue.pop_front() {
            if states.iter().any(|(c, _)| *c == v) {
                continue;
            }
            if states.len() >= MAX_STATES {
                left_out.insert(format!("variants of an interactive component after its first {MAX_STATES}"));
                break;
            }
            let Some(d) = swapped(doc, h, v) else { continue };
            queue.extend(swaps_under(&d, h).into_iter().filter(|(t, _)| *t == h).map(|(_, dest)| dest));
            states.push((v, d));
        }
        if states.len() < 2 {
            continue;
        }
        let mut region = h;
        for (_, d) in &states[1..] {
            while region != frame && !settled(doc, d, frame, region) {
                match doc.node(region).and_then(|n| n.parent) {
                    Some(p) => region = p,
                    None => break,
                }
            }
        }
        let inside = |a: NodeId, b: NodeId| a == b || doc.is_ancestor(a, b);
        let reason = if region == frame {
            Some("interactive components that resize their screen")
        } else if pinned.iter().any(|(c, ..)| inside(*c, region) || inside(region, *c)) {
            Some("change to on fixed or sticky layers")
        } else if videos.keys().any(|v| inside(region, *v)) {
            Some("change to around video layers")
        } else if out.iter().any(|o| inside(o.region, region) || inside(region, o.region)) {
            Some("interactive components that lay out the same layers as another")
        } else {
            None
        };
        if let Some(reason) = reason {
            left_out.insert(reason.into());
            continue;
        }
        if covered(doc, frame, region) {
            left_out.insert("layers drawn over an interactive component (it shows over them)".into());
        }
        out.push(Holder { id: h, region, name: format!("h{count}"), states });
        *count += 1;
    }
    out
}

/// Where the script finds each holder's variants: by instance and variant, `st:<holder>:<k>`.
pub(super) fn tokens(holders: &[Holder]) -> HashMap<(NodeId, NodeId), String> {
    holders.iter().flat_map(|h| h.states.iter().enumerate().map(move |(k, (v, _))| ((h.id, *v), format!("st:{}:{k}", h.name)))).collect()
}

/// Whether `node` lies in one of the holders' pictures (the screen's picture leaves them blank).
pub(super) fn in_holder(doc: &Document, holders: &[Holder], node: NodeId) -> bool {
    holders.iter().any(|h| h.region == node || doc.is_ancestor(h.region, node))
}

/// What a screen's links are made with.
pub(super) struct Linking<'a, 'p> {
    pub index: &'a HashMap<NodeId, usize>,
    pub programs: &'a mut Programs<'p>,
    pub motions: &'a mut Vec<(String, String)>,
    pub left_out: &'a mut BTreeSet<String>,
}

/// The pictures of each holder's variants, placed in `area`, each with its text, links and After
/// delay links; the first variant shows.
pub(super) fn states_html(
    pics: &mut Pics,
    holders: &[Holder],
    area: Rect,
    scale: f64,
    budget: &mut super::Words,
    cx: Linking,
) -> Result<(String, bool)> {
    let Linking { index, programs, motions, left_out } = cx;
    let mut out = String::new();
    let mut texts = false;
    let pct = |v: f64, of: f64| v / of * 100.0;
    for h in holders {
        for (k, (_, d)) in h.states.iter().enumerate() {
            programs.media.in_state = Some((h.name.clone(), k));
            let Some(r) = d.world_bounds(h.region) else { continue };
            let src = pics.tagged(d, h.region, scale, k as u64 + 1)?;
            let words = text_spans(d, h.region, &[], r, budget);
            texts |= !words.is_empty();
            let mut links = String::new();
            for (node, b) in crate::proto_run::hotspots(d, h.region) {
                let b = b.intersect(r);
                if !(b.width() > 0.0 && b.height() > 0.0) {
                    continue;
                }
                let (found, way, waits) = links_of(d, node, index, programs, motions, left_out);
                if found.is_empty() {
                    continue;
                }
                let attrs = hotspot_attrs(&found, way, programs.groups, motions) + &waits;
                let _ = write!(
                    links,
                    "<a{attrs} aria-label=\"{}\" style=\"left:{:.3}%;top:{:.3}%;width:{:.3}%;height:{:.3}%\"></a>",
                    attr_escape(&d.get(node)?.name),
                    pct(b.x0 - r.x0, r.width()),
                    pct(b.y0 - r.y0, r.height()),
                    pct(b.width(), r.width()),
                    pct(b.height(), r.height())
                );
            }
            for (ms, link) in delayed_links(d, h.region, &[], index, programs, motions, left_out) {
                if matches!(link, Link::Url { .. }) {
                    // Opened without a click: the browser may block it, with nowhere to show it.
                    left_out.insert("web links after a delay in interactive components".into());
                    continue;
                }
                let _ = write!(links, "<a hidden data-sa=\"{ms}\" {}></a>", link_attrs(&link, programs.groups, motions));
            }
            let _ = write!(
                out,
                "<div class=\"ci\" data-h=\"{}\" data-k=\"{k}\"{} style=\"left:{:.3}%;top:{:.3}%;width:{:.3}%;height:{:.3}%\"><img alt=\"\" src=\"{}\">{words}{links}</div>",
                h.name,
                if k == 0 { " data-i" } else { " hidden" },
                pct(r.x0 - area.x0, area.width()),
                pct(r.y0 - area.y0, area.height()),
                pct(r.width(), area.width()),
                pct(r.height(), area.height()),
                attr_escape(&src)
            );
        }
        programs.media.in_state = None;
        // Its smart animate changes: the layers that change as sprites.
        let edges: Vec<_> = programs.media.variant_smart.iter().filter(|e| e.0 == h.name).cloned().collect();
        for (_, from, to, ms, easing) in edges {
            let (Some((_, da)), Some((_, db))) = (h.states.get(from), h.states.get(to)) else { continue };
            if let Some(entry) = smart::variant_sprites(pics, (da, from), (db, to), h.region, scale, (ms, easing), left_out)? {
                programs.media.sv.insert(format!("{}:{from}>{to}", h.name), entry);
            }
        }
    }
    Ok((out, texts))
}
