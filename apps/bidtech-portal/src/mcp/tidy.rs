//! `tidy_structure`: a design drawn freehand (or imported from a page) made into a structure a
//! person can work with, in one undo step: sibling frames that repeat (the same layers, sizes and
//! looks; only their text and pictures differ) become one main component and instances of it, each
//! keeping its own text and pictures, and frames get auto layout from the gaps between their layers
//! (`layout.suggest`), from the inside out: a grid where they stand in rows and columns. Spacing
//! can be rounded to a scale (4, 8) after, as a second undo step.

use std::collections::BTreeMap;

use figcraft_engine::doc::{Document, NodeId, NodeKind};
use serde_json::{Value, json};

use super::{Worker, annotations, op_id_schema};

/// The most layers a tidy looks at.
const MAX_LAYERS: usize = 20_000;
/// Layers of one repeated frame matched for overrides (`node.find`'s most).
const MAX_MEMBER_LAYERS: usize = 10_000;

pub(super) const TOOLS: &[&str] = &["tidy_structure"];

pub(super) fn tools() -> Vec<Value> {
    vec![json!({
        "name": "tidy_structure",
        "title": "Tidy structure",
        "description": "Give a frame of the open file a structure people can work with, in one undo step: sibling frames that repeat (same layers, sizes, colours and text styles; only their text and pictures differ, e.g. cards in a list) become a main component (the first) and instances of it that keep their own text and pictures; then frames get auto layout from the gaps between their layers, inside first: a grid where they stand in rows and columns (cards), rows or columns otherwise. spacingScale (e.g. 8) then rounds every gap and padding in it to that scale, as a second undo step. With dryRun only the plan comes back. Returns what changed and warnings (layers that overlap get no auto layout).",
        "inputSchema": {"type": "object", "properties": {
            "id": {"type": "integer", "description": "the frame to tidy (and everything in it)"},
            "autoLayout": {"type": "boolean", "description": "add auto layout (default true)"},
            "components": {"type": "boolean", "description": "make repeated frames components (default true)"},
            "minRepeats": {"type": "integer", "description": "how many alike siblings make a component (default 3, at least 2)"},
            "dryRun": {"type": "boolean", "description": "only say what would change"},
            "spacingScale": {"type": "number", "description": "round gaps and padding of the auto layouts in it to multiples of this (4 or 8 as most design systems); a second undo step"},
            "opId": op_id_schema(),
        }, "required": ["id"], "additionalProperties": false},
        "annotations": annotations("Tidy structure", false, false),
    })]
}

/// Whether `id` is inside an instance or a component (its layers belong to a main elsewhere, or
/// it is a main already).
fn in_component(doc: &Document, id: NodeId) -> bool {
    let mut at = doc.node(id).and_then(|n| n.parent);
    while let Some(p) = at {
        let Some(n) = doc.node(p) else { return false };
        if matches!(n.kind, NodeKind::Instance { .. } | NodeKind::Component { .. } | NodeKind::ComponentSet { .. }) {
            return true;
        }
        at = n.parent;
    }
    false
}

/// What makes layers alike: everything about them but their place, name, text and pictures
/// (text that sizes itself has its text's size too, so its size doesn't count either).
fn signature(doc: &Document, id: NodeId, depth: usize) -> Option<String> {
    let n = doc.node(id)?;
    if depth > 64 || matches!(n.kind, NodeKind::Component { .. } | NodeKind::ComponentSet { .. }) {
        return None;
    }
    let mut v = serde_json::to_value(n).ok()?;
    let o = v.as_object_mut()?;
    for key in ["id", "guid", "name", "parent", "children", "transform", "characters", "runs", "bound", "interactions", "exports", "pluginData"] {
        o.remove(key);
    }
    let text = matches!(n.kind, NodeKind::Text(_));
    if text {
        o.remove("width");
        o.remove("height");
    } else {
        o.insert("width".into(), json!((n.width / SIZE_STEP).round()));
        o.insert("height".into(), json!((n.height / SIZE_STEP).round()));
    }
    for key in ["fills", "strokes"] {
        if let Some(Value::Array(paints)) = o.get_mut(key) {
            for p in paints.iter_mut() {
                if let Some(p) = p.as_object_mut()
                    && p.get("type").and_then(Value::as_str).is_some_and(|t| t.eq_ignore_ascii_case("image"))
                {
                    // The picture itself may differ: only that there is one counts.
                    p.retain(|k, _| k == "type" || k == "scaleMode" || k == "mode");
                }
            }
        }
    }
    let kids: Vec<String> = n.children.iter().map(|c| signature(doc, *c, depth + 1)).collect::<Option<_>>()?;
    Some(format!("{}[{}]", v, kids.join(",")))
}

/// A frame or group worth making a component of: it has layers, none of them components.
fn can_repeat(doc: &Document, id: NodeId) -> bool {
    doc.node(id).is_some_and(|n| matches!(n.kind, NodeKind::Frame | NodeKind::Group) && !n.children.is_empty() && n.visible)
}

/// Every layer under `root`, parents before children.
fn preorder(doc: &Document, root: NodeId) -> Vec<NodeId> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        if out.len() >= MAX_LAYERS {
            break;
        }
        out.push(id);
        if let Some(n) = doc.node(id) {
            stack.extend(n.children.iter().rev());
        }
    }
    out
}

/// How far apart (points) edges may be and still line up.
const LINE_UP: f64 = 1.5;

/// The starts that line up, grouped: how many distinct ones there are, and which group each is in.
fn groups(starts: &[f64]) -> (usize, Vec<usize>) {
    let mut sorted: Vec<f64> = starts.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mut heads: Vec<f64> = Vec::new();
    for v in sorted {
        if heads.last().is_none_or(|h| v - h > LINE_UP) {
            heads.push(v);
        }
    }
    let of = starts.iter().map(|v| heads.iter().rposition(|h| *v >= h - LINE_UP).unwrap_or(0)).collect();
    (heads.len(), of)
}

/// Whether a frame's layers stand in rows and columns (cards in a grid): at least two of each,
/// every layer starting on a row and a column, no two in the same cell.
fn grid_like(doc: &Document, frame: NodeId) -> bool {
    let Some(n) = doc.node(frame) else { return false };
    let boxes: Vec<_> = n.children.iter().filter(|c| doc.node(**c).is_some_and(|k| k.visible)).filter_map(|c| doc.world_bounds(*c)).collect();
    // Icons and other small things side by side are a row, not a grid of cards.
    if boxes.len() < 3 || boxes.iter().any(|b| b.width() < MIN_CELL || b.height() < MIN_CELL) {
        return false;
    }
    let (cols, col_of) = groups(&boxes.iter().map(|b| b.x0).collect::<Vec<_>>());
    let (rows, row_of) = groups(&boxes.iter().map(|b| b.y0).collect::<Vec<_>>());
    let mut cells: Vec<(usize, usize)> = col_of.into_iter().zip(row_of).collect();
    cells.sort_unstable();
    cells.dedup();
    cols >= 2 && rows >= 2 && cells.len() == boxes.len()
}

/// The smallest layer a grid of cards is made of, in points.
const MIN_CELL: f64 = 40.0;
/// Sizes this close count as the same when matching repeated layers (cards a pixel or two apart,
/// as an imported page has them).
const SIZE_STEP: f64 = 4.0;

/// `v` rounded to a multiple of `scale`.
fn snap(v: f64, scale: f64) -> f64 {
    ((v / scale).round() * scale).max(0.0)
}

/// One group of alike siblings: the first becomes the main component.
struct Repeat {
    parent: NodeId,
    members: Vec<NodeId>,
}

impl Worker {
    pub(super) fn tidy_tool(&mut self, args: &Value) -> Result<Value, String> {
        let root = NodeId(args.get("id").and_then(Value::as_u64).ok_or("`id` must be the frame to tidy")?);
        let layout = args.get("autoLayout").and_then(Value::as_bool) != Some(false);
        let components = args.get("components").and_then(Value::as_bool) != Some(false);
        let min = args.get("minRepeats").and_then(Value::as_u64).unwrap_or(3).max(2) as usize;
        let dry = args.get("dryRun").and_then(Value::as_bool) == Some(true);

        // Read the design once: what repeats, and which frames get auto layout.
        let (repeats, frames, names) = {
            let h = self.headless.borrow();
            let doc = h.session.doc().map_err(|e| e.to_string())?;
            let r = doc.node(root).ok_or("no such layer")?;
            if !r.kind.is_frame_like() || matches!(r.kind, NodeKind::Instance { .. }) || in_component(doc, root) {
                return Err("`id` must be a frame that isn't an instance or inside one".into());
            }
            let all = preorder(doc, root);
            let mut repeats: Vec<Repeat> = Vec::new();
            let mut gone: Vec<NodeId> = Vec::new();
            if components {
                for &p in &all {
                    let Some(n) = doc.node(p) else { continue };
                    if gone.iter().any(|g| doc.is_ancestor(*g, p) || *g == p) || matches!(n.kind, NodeKind::Instance { .. }) {
                        continue;
                    }
                    let mut alike: BTreeMap<String, Vec<NodeId>> = BTreeMap::new();
                    for &c in &n.children {
                        if can_repeat(doc, c)
                            && let Some(sig) = signature(doc, c, 0)
                        {
                            alike.entry(sig).or_default().push(c);
                        }
                    }
                    for members in alike.into_values().filter(|m| m.len() >= min) {
                        gone.extend(members.iter().skip(1));
                        repeats.push(Repeat { parent: p, members });
                    }
                }
            }
            // Auto layout, inside first: frames without it with two layers or more, not those
            // that become instances (their layers then come from the main).
            let mut frames: Vec<(NodeId, bool)> = Vec::new();
            if layout {
                for &f in all.iter().rev() {
                    let Some(n) = doc.node(f) else { continue };
                    let becomes_instance = gone.iter().any(|g| *g == f || doc.is_ancestor(*g, f));
                    if n.kind.is_frame_like()
                        && !matches!(n.kind, NodeKind::Instance { .. })
                        && n.layout.is_none()
                        && n.children.iter().filter(|c| doc.node(**c).is_some_and(|k| k.visible)).count() >= 2
                        && !becomes_instance
                        && (f == root
                            || !in_component(doc, f)
                            || repeats.iter().any(|r| r.members.first().is_some_and(|m| *m == f || doc.is_ancestor(*m, f))))
                    {
                        frames.push((f, grid_like(doc, f)));
                    }
                }
            }
            let names: BTreeMap<u64, String> = all.iter().filter_map(|id| doc.node(*id).map(|n| (id.0, n.name.clone()))).collect();
            (repeats, frames, names)
        };
        let name = |id: NodeId| names.get(&id.0).cloned().unwrap_or_default();
        let plan_components: Vec<Value> = repeats
            .iter()
            .map(|r| {
                json!({
                    "main": {"id": r.members[0].0, "name": name(r.members[0])},
                    "instances": r.members[1..].iter().map(|m| json!({"replaces": m.0, "name": name(*m)})).collect::<Vec<_>>(),
                })
            })
            .collect();
        let plan_layout: Vec<Value> =
            frames.iter().map(|(f, grid)| json!({"id": f.0, "name": name(*f), "as": if *grid { "grid" } else { "rows or columns" }})).collect();
        if dry {
            return Ok(json!({"dryRun": true, "components": plan_components, "autoLayout": plan_layout}));
        }
        if repeats.is_empty() && frames.is_empty() {
            return Ok(
                json!({"components": [], "autoLayout": [], "note": "nothing to tidy: no repeated frames, and every frame with several layers has auto layout"}),
            );
        }

        // The steps, in one batch.
        let mut steps: Vec<Value> = Vec::new();
        // (the frame an instance replaces, the step that made it)
        let mut instance_steps: Vec<(u64, usize)> = Vec::new();
        for (g, r) in repeats.iter().enumerate() {
            let main = r.members[0];
            steps.push(json!({"command": "component.create", "params": {"ids": [main.0]}}));
            // The main's layers in order, to match each instance's with its frame's.
            let main_layers = self.layers_in(main)?;
            for (i, &m) in r.members.iter().enumerate().skip(1) {
                let (x, y, index, own) = {
                    let h = self.headless.borrow();
                    let doc = h.session.doc().map_err(|e| e.to_string())?;
                    let b = doc.world_bounds(m).ok_or("a layer without bounds")?;
                    let index = doc.node(r.parent).and_then(|p| p.children.iter().position(|c| *c == m)).unwrap_or(0);
                    (b.x0, b.y0, index, doc.node(m).map(|n| n.name.clone()).unwrap_or_default())
                };
                let inst = format!("i{g}_{i}");
                let found = format!("f{g}_{i}");
                instance_steps.push((m.0, steps.len()));
                steps.push(json!({"command": "instance.create", "as": inst, "params": {"component": main.0, "parent": r.parent.0, "x": x, "y": y}}));
                steps.push(json!({"command": "node.reparent", "params": {"ids": [{"$ref": inst}], "parent": r.parent.0, "index": index}}));
                steps.push(json!({"command": "node.set", "params": {"ids": [{"$ref": inst}], "name": own}}));
                // Its own text and pictures, layer by layer in the same order as the main's.
                let member_layers = self.layers_in(m)?;
                let overrides = self.overrides(&main_layers, &member_layers)?;
                if !overrides.is_empty() {
                    steps.push(json!({"command": "node.find", "as": found, "params": {"root": {"$ref": inst}, "limit": MAX_MEMBER_LAYERS}}));
                    for (k, props) in overrides {
                        steps.push(json!({"command": "node.set", "params": {"ids": [{"$ref": found, "field": format!("ids/{k}")}], "props": props}}));
                    }
                }
                steps.push(json!({"command": "edit.delete", "params": {"ids": [m.0]}}));
            }
        }
        let first_layout = steps.len();
        for (f, grid) in &frames {
            let params = if *grid { json!({"ids": [f.0], "direction": "grid"}) } else { json!({"ids": [f.0]}) };
            steps.push(json!({"command": "layout.suggest", "params": params}));
        }
        let done = self.exec("command.batch", &json!({"commands": steps, "label": "Tidy structure"}))?;
        let mut warnings: Vec<Value> = Vec::new();
        for r in done.as_array().map(|a| &a[first_layout.min(a.len())..]).unwrap_or_default() {
            if let Some(w) = r.get("warnings").and_then(Value::as_array) {
                warnings.extend(w.iter().cloned());
            }
        }
        let made: Vec<Value> = instance_steps
            .iter()
            .map(|(replaced, step)| json!({"replaced": replaced, "id": done.get(*step).and_then(|r| r.get("id")).cloned().unwrap_or(Value::Null)}))
            .collect();
        let mut out = json!({"components": plan_components, "autoLayout": plan_layout, "instances": made});
        if !warnings.is_empty() {
            out["warnings"] = json!(warnings);
        }
        if let Some(scale) = args.get("spacingScale").and_then(Value::as_f64).filter(|s| *s >= 1.0 && *s <= 64.0) {
            out["spacing"] = self.round_spacing(root, scale)?;
        }
        Ok(out)
    }

    /// Round the gaps and padding of every auto layout under `root` (itself included, not the
    /// layers inside components and instances, which follow their main) to multiples of `scale`, in
    /// one undo step.
    fn round_spacing(&mut self, root: NodeId, scale: f64) -> Result<Value, String> {
        let steps: Vec<Value> = {
            let h = self.headless.borrow();
            let doc = h.session.doc().map_err(|e| e.to_string())?;
            preorder(doc, root)
                .into_iter()
                .filter(|f| *f == root || !in_component(doc, *f))
                .filter_map(|f| {
                    let l = doc.node(f)?.layout.as_ref()?;
                    let (gap, cross) = (snap(l.gap, scale), snap(l.cross_gap, scale));
                    let padding = l.padding.map(|p| snap(p, scale));
                    let same = gap == l.gap && cross == l.cross_gap && padding == l.padding;
                    (!same).then(
                        || json!({"command": "node.set", "params": {"ids": [f.0], "props": {"gap": gap, "crossGap": cross, "padding": padding}}}),
                    )
                })
                .collect()
        };
        if steps.is_empty() {
            return Ok(json!({"scale": scale, "rounded": 0}));
        }
        let n = steps.len();
        self.exec("command.batch", &json!({"commands": steps, "label": "Round spacing"}))?;
        Ok(json!({"scale": scale, "rounded": n, "note": "a second undo step: undo once to keep the tidy with its own spacing"}))
    }

    /// The layers inside `id`, in `node.find`'s order (parents first).
    fn layers_in(&mut self, id: NodeId) -> Result<Vec<u64>, String> {
        let found = self.exec("node.find", &json!({"root": id.0, "limit": MAX_MEMBER_LAYERS}))?;
        Ok(found.get("ids").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).collect()).unwrap_or_default())
    }

    /// What layer `k` of an instance of `main` needs to look like the same layer of `member`: its
    /// text, and its pictures.
    fn overrides(&self, main: &[u64], member: &[u64]) -> Result<Vec<(usize, Value)>, String> {
        let h = self.headless.borrow();
        let doc = h.session.doc().map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for (k, (a, b)) in main.iter().zip(member).enumerate() {
            let (Some(a), Some(b)) = (doc.node(NodeId(*a)), doc.node(NodeId(*b))) else { continue };
            let mut props = json!({});
            if let (NodeKind::Text(ta), NodeKind::Text(tb)) = (&a.kind, &b.kind)
                && ta.characters != tb.characters
            {
                props["characters"] = json!(tb.characters);
            }
            if a.fills != b.fills {
                props["fills"] = serde_json::to_value(&b.fills).map_err(|e| e.to_string())?;
            }
            if props.as_object().is_some_and(|o| !o.is_empty()) {
                out.push((k, props));
            }
        }
        Ok(out)
    }
}
