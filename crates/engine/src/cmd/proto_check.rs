//! `proto.check`: what a page's prototype leaves people stuck on, found without playing it:
//! links to layers that are gone, screens no flow reaches, screens with no way on or back,
//! overlays nothing closes, and components with state variants that never switch (Bidtech).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use figcraft_doc::proto::{Action, Trigger, walk};
use figcraft_doc::{Document, NodeId, NodeKind};
use serde_json::{Value, json};

use super::CommandSpec;
use crate::params::id;
use crate::{Result, Session, bad, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![spec!(
        "proto.check",
        "Check prototype",
        "{page? (page id; default the page on screen)} → {page, screens, starts, findings: [{kind, severity: high|medium|low, node, name, message}], counts: {kind: n}}.  What leaves a viewer stuck, found without playing the prototype; changes nothing. Kinds: dead-link (high): an interaction leads to a layer that is gone; fix: point it at a screen that exists, or remove it. no-flow (low): the page has several screens and no flow, so the prototype starts at the first frame; fix: proto.flow.add {start}. unreachable (medium): no link from a flow start reaches the screen; fix: link to it, or give it its own flow. dead-end (high): a reached screen has no link on and no Back; fix: add a navigate or a back interaction. overlay-no-close (high): an opened overlay has no close, back or navigate and doesn't close on a click outside; fix: a close button (action close) or closeOnClickOutside. static-states (medium): a component set has state variants (Hover, Pressed, Selected, Open…) but none of its variants has an interaction; fix: change-to interactions on its variants",
        false,
        check
    )]
}

/// Variant names that mean a state a person can bring about.
const STATES: &[&str] = &["hover", "pressed", "press", "active", "selected", "checked", "open", "expanded", "focus", "on"];

/// Where an action leads, by kind.
struct Edges {
    /// Screen → screens it navigates to.
    navigate: BTreeMap<NodeId, BTreeSet<NodeId>>,
    /// Screen → overlays it opens (or swaps in).
    overlays: BTreeMap<NodeId, BTreeSet<NodeId>>,
    /// Screens with a Back action.
    back: BTreeSet<NodeId>,
    /// Screens (overlays) with a close action, or a navigate away.
    closes: BTreeSet<NodeId>,
    /// Overlays opened with close on a click outside.
    close_on_outside: BTreeSet<NodeId>,
    findings: Vec<Value>,
}

fn check(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "proto.check";
    let page = match id(p, "page") {
        Some(page) => page,
        None => s.page()?,
    };
    let doc = s.doc()?;
    let flows = match doc.node(page).map(|n| &n.kind) {
        Some(NodeKind::Page { flows, .. }) => flows.clone(),
        _ => return Err(bad(CMD, "`page` isn't a page")),
    };
    let screens = doc.top_frames(page);
    let screen_set: BTreeSet<NodeId> = screens.iter().copied().collect();
    let mut edges = Edges {
        navigate: BTreeMap::new(),
        overlays: BTreeMap::new(),
        back: BTreeSet::new(),
        closes: BTreeSet::new(),
        close_on_outside: BTreeSet::new(),
        findings: Vec::new(),
    };
    for screen in &screens {
        for node in doc.subtree(*screen) {
            let Some(n) = doc.node(node) else { continue };
            for it in &n.interactions {
                for a in walk(&it.actions) {
                    edges.note(doc, *screen, node, a, &screen_set);
                }
                if matches!(it.trigger, Trigger::AfterDelay { .. }) {
                    edges.closes.insert(*screen);
                }
            }
        }
    }
    let mut findings = std::mem::take(&mut edges.findings);
    let mut starts: Vec<NodeId> = flows.iter().map(|f| f.start).filter(|f| screen_set.contains(f)).collect();
    if starts.is_empty()
        && let Some(first) = screens.first()
    {
        if screens.len() > 1 {
            findings.push(finding(
                "no-flow",
                "low",
                *first,
                "The page has no flow: the prototype starts at the first frame; add one with proto.flow.add".into(),
                doc,
            ));
        }
        starts.push(*first);
    }
    let reached = reach(&starts, &edges);
    let overlays: BTreeSet<NodeId> = edges.overlays.values().flatten().copied().collect();
    let linked = !edges.navigate.is_empty() || !overlays.is_empty();
    for screen in &screens {
        let name = name(doc, *screen);
        if linked && !reached.contains(screen) {
            findings.push(finding("unreachable", "medium", *screen, format!("No flow reaches \"{name}\""), doc));
            continue;
        }
        if overlays.contains(screen) {
            if !edges.close_on_outside.contains(screen) && !edges.closes.contains(screen) && !edges.back.contains(screen) {
                findings.push(finding(
                    "overlay-no-close",
                    "high",
                    *screen,
                    format!("Nothing closes the overlay \"{name}\": add a close button, or close on a click outside"),
                    doc,
                ));
            }
            continue;
        }
        let goes_on = edges.navigate.get(screen).is_some_and(|d| d.iter().any(|d| d != screen));
        if linked && reached.contains(screen) && !goes_on && !edges.back.contains(screen) && !starts.contains(screen) {
            findings.push(finding("dead-end", "high", *screen, format!("\"{name}\" has no way on or back: add a Back or a link"), doc));
        }
    }
    static_states(doc, &screens, &mut findings);
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for f in &findings {
        *counts.entry(f["kind"].as_str().unwrap_or_default().to_string()).or_default() += 1;
    }
    Ok(json!({"page": page, "screens": screens.len(), "starts": starts, "findings": findings, "counts": counts}))
}

impl Edges {
    fn note(&mut self, doc: &Document, screen: NodeId, node: NodeId, a: &Action, screens: &BTreeSet<NodeId>) {
        let dest = match a {
            Action::Navigate { dest, .. } | Action::ScrollTo { dest, .. } | Action::SwapOverlay { dest } | Action::ChangeTo { dest } => Some(*dest),
            Action::OpenOverlay { dest, close_on_outside: outside, .. } => {
                if *outside {
                    self.close_on_outside.insert(*dest);
                }
                Some(*dest)
            }
            _ => None,
        };
        if let Some(dest) = dest
            && doc.node(dest).is_none()
        {
            self.findings.push(finding("dead-link", "high", node, format!("\"{}\" links to a layer that is gone", name(doc, node)), doc));
            return;
        }
        match a {
            Action::Navigate { dest, .. } => {
                let to = doc.top_level_frame(*dest).filter(|d| screens.contains(d)).unwrap_or(*dest);
                self.navigate.entry(screen).or_default().insert(to);
                self.closes.insert(screen);
            }
            Action::OpenOverlay { dest, .. } | Action::SwapOverlay { dest } => {
                self.overlays.entry(screen).or_default().insert(*dest);
                if matches!(a, Action::SwapOverlay { .. }) {
                    self.closes.insert(screen);
                }
            }
            Action::Back => {
                self.back.insert(screen);
            }
            Action::CloseOverlay => {
                self.closes.insert(screen);
            }
            _ => {}
        }
    }
}

/// Screens reached from `starts` through navigation and overlays.
fn reach(starts: &[NodeId], edges: &Edges) -> BTreeSet<NodeId> {
    let mut seen: BTreeSet<NodeId> = starts.iter().copied().collect();
    let mut queue: VecDeque<NodeId> = starts.iter().copied().collect();
    while let Some(at) = queue.pop_front() {
        let next = edges.navigate.get(&at).into_iter().flatten().chain(edges.overlays.get(&at).into_iter().flatten());
        for n in next {
            if seen.insert(*n) {
                queue.push_back(*n);
            }
        }
    }
    seen
}

/// Component sets used on the screens whose variants name states (hover, selected…) but none of
/// which switches to another: the states exist but a viewer never sees them.
fn static_states(doc: &Document, screens: &[NodeId], findings: &mut Vec<Value>) {
    let mut sets = BTreeSet::new();
    for screen in screens {
        for node in doc.subtree(*screen) {
            if let Some(NodeKind::Instance { component, .. }) = doc.node(node).map(|n| &n.kind)
                && let Some(set) = doc
                    .node(*component)
                    .and_then(|c| c.parent)
                    .filter(|p| doc.node(*p).is_some_and(|p| matches!(p.kind, NodeKind::ComponentSet { .. })))
            {
                sets.insert(set);
            }
        }
    }
    for set in sets {
        let Some(n) = doc.node(set) else { continue };
        let variants: Vec<NodeId> = n.children.clone();
        let stateful = variants
            .iter()
            .filter_map(|v| doc.node(*v))
            .any(|v| v.name.to_lowercase().split([',', '=', ' ', '/']).any(|w| STATES.contains(&w.trim())));
        if !stateful {
            continue;
        }
        let interactive = variants.iter().any(|v| doc.subtree(*v).iter().filter_map(|i| doc.node(*i)).any(|i| !i.interactions.is_empty()));
        if !interactive {
            findings.push(finding(
                "static-states",
                "medium",
                set,
                format!("\"{}\" has state variants but none switches to another (add change-to interactions on its variants)", n.name),
                doc,
            ));
        }
    }
}

fn name(doc: &Document, id: NodeId) -> String {
    doc.node(id).map(|n| n.name.clone()).unwrap_or_default()
}

fn finding(kind: &str, severity: &str, node: NodeId, message: String, doc: &Document) -> Value {
    json!({"kind": kind, "severity": severity, "node": node, "name": name(doc, node), "message": message})
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::Session;

    fn ex(s: &mut Session, cmd: &str, p: Value) -> Value {
        s.execute(cmd, &p).unwrap()
    }

    fn frame(s: &mut Session, name: &str, x: f64) -> u64 {
        ex(s, "node.create", json!({"type": "frame", "name": name, "x": x, "y": 0, "width": 390, "height": 844}))["id"].as_u64().unwrap()
    }

    fn kinds(r: &Value) -> Vec<(String, u64)> {
        r["findings"].as_array().unwrap().iter().map(|f| (f["kind"].as_str().unwrap().to_string(), f["node"].as_u64().unwrap())).collect()
    }

    #[test]
    fn a_dead_end_an_unreachable_screen_and_an_overlay_nothing_closes_are_found_until_fixed() {
        let mut s = Session::new();
        let home = frame(&mut s, "Home", 0.0);
        let detail = frame(&mut s, "Detail", 500.0);
        let lost = frame(&mut s, "Lost", 1000.0);
        let sheet = frame(&mut s, "Sheet", 1500.0);
        ex(&mut s, "proto.flow.add", json!({"start": home}));
        ex(&mut s, "proto.interaction.add", json!({"id": home, "dest": detail}));
        ex(
            &mut s,
            "proto.interaction.add",
            json!({"id": detail, "trigger": {"type": "onClick"}, "action": {"type": "openOverlay", "dest": sheet, "close_on_outside": false}}),
        );
        let r = ex(&mut s, "proto.check", json!({}));
        let found = kinds(&r);
        assert!(found.contains(&("unreachable".into(), lost)), "{r}");
        assert!(found.contains(&("dead-end".into(), detail)), "{r}");
        assert!(found.contains(&("overlay-no-close".into(), sheet)), "{r}");
        assert!(!found.iter().any(|(_, n)| *n == home), "the start is fine: {r}");

        ex(&mut s, "proto.interaction.add", json!({"id": detail, "trigger": {"type": "onClick"}, "action": {"type": "back"}}));
        ex(&mut s, "proto.interaction.add", json!({"id": sheet, "trigger": {"type": "onClick"}, "action": {"type": "closeOverlay"}}));
        ex(&mut s, "edit.delete", json!({"ids": [lost]}));
        let r = ex(&mut s, "proto.check", json!({}));
        assert!(kinds(&r).is_empty(), "{r}");
    }
}
