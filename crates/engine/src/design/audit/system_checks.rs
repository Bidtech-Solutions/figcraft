//! Checks against the file's own design system and against accidents a screenshot can miss
//! (Bidtech): sample text left in instances, layers that overlap by accident or spill past a
//! clipping frame, and spacing, radii and font sizes the design system doesn't have.

use figcraft_doc::{Document, Node, NodeId, NodeKind, StyleKind};
use serde_json::json;

use super::Ctx;

/// Parents with more children than this are not checked for overlaps (pairs grow quadratically).
const MAX_SIBLINGS: usize = 200;
/// Overlapping pairs one finding lists.
const MAX_PAIRS: usize = 5;

/// The design system's values, read from the file: spacing and radius variables by name
/// (`Space/…`, `Radius/…`, as `design.system` makes them) and the text styles' sizes. An empty
/// list means the file has none, and that value isn't checked.
#[derive(Default)]
pub(super) struct Scale {
    spacing: Vec<f64>,
    radii: Vec<f64>,
    font_sizes: Vec<f64>,
}

impl Scale {
    pub(super) fn new(doc: &Document) -> Self {
        let mut scale = Scale::default();
        let modes = doc.variables.collections.iter().filter_map(|c| c.default_mode().map(|m| (c.id.clone(), m.clone()))).collect();
        for var in &doc.variables.variables {
            let Some(figcraft_doc::VariableValue::Number(v)) = doc.variables.resolve(&var.id, &modes) else { continue };
            let name = var.name.to_lowercase();
            let group = name.split('/').next().unwrap_or("").trim();
            if matches!(group, "space" | "spacing" | "gap" | "padding") {
                scale.spacing.push(v);
            } else if matches!(group, "radius" | "radii" | "corner") {
                scale.radii.push(v);
            }
        }
        for s in &doc.styles {
            if let StyleKind::Text { style, .. } = &s.kind {
                scale.font_sizes.push(style.font_size);
            }
        }
        scale
    }
}

fn has(list: &[f64], v: f64) -> bool {
    list.iter().any(|x| (x - v).abs() <= 0.01)
}

/// Text that only a component's sample would carry.
fn is_sample(text: &str, component: &str) -> bool {
    let t = text.trim().to_lowercase();
    const SAMPLES: &[&str] = &[
        "button",
        "label",
        "text",
        "title",
        "heading",
        "subtitle",
        "input",
        "placeholder",
        "placeholder text",
        "card title",
        "description",
        "value",
        "name",
        "body",
        "caption",
        "enter text",
        "type here",
        "link",
        "tab",
        "item",
        "option",
        "badge",
        "tag",
        "chip",
    ];
    t.contains("lorem") || SAMPLES.contains(&t.as_str()) || (!t.is_empty() && component.to_lowercase().split(['/', ',', '=']).any(|p| p.trim() == t))
}

/// Text layers under `id`, in order.
fn texts(doc: &Document, id: NodeId) -> Vec<String> {
    doc.subtree(id)
        .into_iter()
        .skip(1)
        .filter_map(|c| match &doc.node(c)?.kind {
            NodeKind::Text(t) => Some(t.characters.clone()),
            _ => None,
        })
        .collect()
}

/// A layer that carries content (not a background shape).
fn is_content(n: &Node) -> bool {
    matches!(n.kind, NodeKind::Text(_) | NodeKind::Frame | NodeKind::Instance { .. } | NodeKind::Component { .. } | NodeKind::Group)
}

impl Ctx<'_> {
    /// Every check of this module on `n` (pages included).
    pub(super) fn check_system(&mut self, n: &Node, path: &str) {
        self.check_overlap(n, path);
        if n.is_page() {
            return;
        }
        self.check_default_content(n, path);
        self.check_scale(n, path);
    }

    fn check_default_content(&mut self, n: &Node, path: &str) {
        let NodeKind::Instance { component, .. } = &n.kind else { return };
        let Some(main) = self.doc.node(*component) else { return };
        let mut name = main.name.clone();
        if let Some(set) = main.parent.and_then(|p| self.doc.node(p)).filter(|p| matches!(p.kind, NodeKind::ComponentSet { .. })) {
            name = format!("{}/{name}", set.name);
        }
        let mine = texts(self.doc, n.id);
        let theirs = texts(self.doc, *component);
        let left: Vec<&String> = mine.iter().zip(theirs.iter()).filter(|(a, b)| a == b && is_sample(a, &name)).map(|(a, _)| a).collect();
        if left.is_empty() {
            return;
        }
        let shown: Vec<String> = left.iter().map(|t| format!("\"{}\"", t.trim())).collect();
        self.push_details(
            "instance.default-content",
            n.id,
            path,
            format!("Still shows the component's sample text: {}", shown.join(", ")),
            None,
            Some(json!({"texts": left, "component": name})),
        );
    }

    /// Content siblings that overlap partly (text over text at all), outside auto layout, and
    /// content spilling past a clipping frame; on a page, screens that overlap. Text over text and
    /// text past its frame are left to `layout.text-overlap` and `layout.text-outside` when those
    /// are checked: they measure the drawn lines, and one problem is named once.
    fn check_overlap(&mut self, n: &Node, path: &str) {
        let text_pairs_elsewhere = self.settings.checks("layout.text-overlap");
        let text_spills_elsewhere = self.settings.checks("layout.text-outside");
        if matches!(n.kind, NodeKind::Instance { .. }) || n.children.len() < 2 && !n.clip || n.children.len() > MAX_SIBLINGS {
            return;
        }
        let auto = n.layout.is_some();
        let kids: Vec<(&Node, figcraft_geom::Rect)> = n
            .children
            .iter()
            .filter_map(|c| self.doc.node(*c))
            .filter(|c| c.visible && is_content(c) && (!auto || c.child_layout.absolute))
            .filter_map(|c| Some((c, self.doc.world_bounds(c.id)?)))
            .collect();
        let mut pairs = Vec::new();
        for (i, (a, ra)) in kids.iter().enumerate() {
            for (b, rb) in &kids[i + 1..] {
                let w = ra.x1.min(rb.x1) - ra.x0.max(rb.x0);
                let h = ra.y1.min(rb.y1) - ra.y0.max(rb.y0);
                if w <= 1.0 || h <= 1.0 {
                    continue;
                }
                let texts = matches!(a.kind, NodeKind::Text(_)) && matches!(b.kind, NodeKind::Text(_));
                if texts && text_pairs_elsewhere {
                    continue;
                }
                if texts || n.is_page() || !(super::contains(*ra, *rb) || super::contains(*rb, *ra)) {
                    pairs.push(format!("\"{}\" × \"{}\"", super::label(a), super::label(b)));
                }
            }
        }
        let mut spills = Vec::new();
        if n.clip
            && !n.is_page()
            && let Some(frame) = self.doc.world_bounds(n.id)
        {
            for (c, r) in &kids {
                if text_spills_elsewhere && matches!(c.kind, NodeKind::Text(_)) {
                    continue;
                }
                if super::overlaps(*r, frame)
                    && !super::contains(frame, *r)
                    && (r.x1 - frame.x1 > 1.0 || frame.x0 - r.x0 > 1.0 || r.y1 - frame.y1 > 1.0 || frame.y0 - r.y0 > 1.0)
                {
                    spills.push(format!("\"{}\"", super::label(c)));
                }
            }
        }
        if pairs.is_empty() && spills.is_empty() {
            return;
        }
        let mut parts = Vec::new();
        if !pairs.is_empty() {
            let what = if n.is_page() { "Screens overlap" } else { "Layers overlap" };
            parts.push(format!("{what}: {}", pairs.iter().take(MAX_PAIRS).cloned().collect::<Vec<_>>().join(", ")));
        }
        if !spills.is_empty() {
            parts.push(format!("cut off by the frame's clip: {}", spills.iter().take(MAX_PAIRS).cloned().collect::<Vec<_>>().join(", ")));
        }
        self.push_details("layout.overlap", n.id, path, parts.join("; "), None, Some(json!({"pairs": pairs.len(), "spills": spills.len()})));
    }

    fn check_scale(&mut self, n: &Node, path: &str) {
        if !n.var_modes.is_empty() {
            return;
        }
        if let Some(al) = &n.layout
            && !self.scale.spacing.is_empty()
        {
            let mut off = Vec::new();
            if al.mode != figcraft_doc::LayoutMode::Grid && al.gap > 0.01 && !n.bound.contains_key("gap") && !has(&self.scale.spacing, al.gap) {
                off.push(format!("gap {}", al.gap));
            }
            for (i, key) in ["paddingTop", "paddingRight", "paddingBottom", "paddingLeft"].iter().enumerate() {
                if let Some(v) = al.padding.get(i).copied().filter(|v| *v > 0.01 && !n.bound.contains_key(*key) && !has(&self.scale.spacing, *v)) {
                    off.push(format!("{key} {v}"));
                }
            }
            if !off.is_empty() {
                let scale: Vec<String> = self.scale.spacing.iter().map(|v| v.to_string()).collect();
                self.push_details(
                    "token.off-system-spacing",
                    n.id,
                    path,
                    format!("Not on the spacing scale ({}): {}", scale.join(", "), off.join(", ")),
                    None,
                    Some(json!({"off": off, "scale": self.scale.spacing})),
                );
            }
        }
        let mut off = Vec::new();
        let radius_bound =
            ["cornerRadius", "topLeftRadius", "topRightRadius", "bottomRightRadius", "bottomLeftRadius"].iter().any(|k| n.bound.contains_key(*k));
        // A component set's dashed box is the editor's, not the design's.
        if !self.scale.radii.is_empty() && !radius_bound && !matches!(n.kind, NodeKind::ComponentSet { .. }) {
            let pill = n.width.min(n.height) / 2.0 - 0.5;
            let mut radii: Vec<f64> = n.corners.radii.iter().copied().filter(|r| *r > 0.01 && *r < pill && !has(&self.scale.radii, *r)).collect();
            radii.dedup_by(|a, b| (*a - *b).abs() <= 0.01);
            off.extend(radii.iter().map(|r| format!("radius {r}")));
        }
        if let NodeKind::Text(t) = &n.kind
            && !self.scale.font_sizes.is_empty()
        {
            let styled = n.styles.text.is_some() || t.style.style_id.is_some();
            if !styled && !n.bound.contains_key("fontSize") && !has(&self.scale.font_sizes, t.style.font_size) {
                off.push(format!("font size {}", t.style.font_size));
            }
        }
        if !off.is_empty() {
            self.push_details(
                "token.off-system-size",
                n.id,
                path,
                format!("Not in the design system: {}", off.join(", ")),
                None,
                Some(json!({"off": off})),
            );
        }
    }
}
