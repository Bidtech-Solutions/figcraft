//! Checks for a design that is broken rather than unpolished (Bidtech, `design.lint`): text cut off
//! by a clipping frame above its own, layers that fall outside their screen, and text set in a font the
//! machine doesn't have, so it draws in a stand-in.

use figcraft_doc::{Node, NodeId, NodeKind, TextData};
use figcraft_geom::Rect;
use serde_json::json;

use super::{Ctx, label};

/// How far, in px, a layer may reach past a box before it counts as outside it (anti-aliasing,
/// rounding).
const SLACK: f64 = 1.0;

/// `inner` lies inside `outer`, give or take [`SLACK`].
fn inside(outer: Rect, inner: Rect) -> bool {
    inner.x0 >= outer.x0 - SLACK && inner.y0 >= outer.y0 - SLACK && inner.x1 <= outer.x1 + SLACK && inner.y1 <= outer.y1 + SLACK
}

impl Ctx<'_> {
    /// Every check of this module on `n` (never a page).
    pub(super) fn check_broken(&mut self, n: &Node, path: &str) {
        if let NodeKind::Text(t) = &n.kind {
            self.check_missing_font(n, t, path);
            self.check_text_cut(n, path);
        }
        self.check_outside_screen(n, path);
    }

    /// Text in a family no installed or built-in font provides: it draws in a stand-in, whose
    /// widths and weights differ, so the layout seen is not the one meant.
    fn check_missing_font(&mut self, n: &Node, t: &TextData, path: &str) {
        if t.characters.trim().is_empty() || !figcraft_text::installed_fonts_known() {
            return;
        }
        let mut missing: Vec<&str> = Vec::new();
        let style = &t.style;
        let runs = t.runs.iter().filter(|r| r.end > r.start).map(|r| &r.style);
        for s in std::iter::once(style).chain(runs) {
            let family = s.font_family.trim();
            if !family.is_empty() && !missing.iter().any(|m| m.eq_ignore_ascii_case(family)) && !figcraft_text::has_family(family) {
                missing.push(family);
            }
        }
        let Some(first) = missing.first() else { return };
        let shown = figcraft_text::stand_in_family(first, &style.font_style);
        let instead = shown.as_deref().map(|f| format!("; it draws in {f}")).unwrap_or_default();
        self.push_details(
            "type.missing-font",
            n.id,
            path,
            format!("Font {} isn't available{instead}", missing.join(", ")),
            None,
            Some(json!({"families": missing, "shownIn": shown})),
        );
    }

    /// Text that reaches past a clipping frame above it (any level up, the page aside): the part
    /// outside is cut off. A fixed box too short for its own text is `layout.text-overflow`; the
    /// frame the text is in is `layout.text-outside`'s when that rule is checked, so one edge is
    /// never named twice.
    fn check_text_cut(&mut self, n: &Node, path: &str) {
        let Some(text) = self.doc.world_bounds(n.id) else { return };
        let own = super::containing_frame(self.doc, n).filter(|_| self.settings.checks("layout.text-outside")).map(|f| f.id);
        let mut up = n.parent;
        while let Some(id) = up {
            let Some(a) = self.doc.node(id) else { return };
            if a.is_page() {
                return;
            }
            if a.clip
                && Some(id) != own
                && let Some(frame) = self.doc.world_bounds(id)
                && !inside(frame, text)
            {
                let gone = if overlap_area(frame, text) <= 0.0 { "is wholly outside" } else { "reaches past" };
                self.push_details(
                    "layout.text-cut",
                    n.id,
                    path,
                    format!("Text {gone} the clipping frame \"{}\", so it is cut off", label(a)),
                    None,
                    Some(json!({"frame": id, "text": rect(text), "clip": rect(frame)})),
                );
                return;
            }
            up = a.parent;
        }
    }

    /// A layer that falls outside its screen (the top-level frame it is in): a clipping screen
    /// hides it, an open one shows it beside the screen, and a prototype never shows it. Only the
    /// outermost such layer is named, not each one inside it. What a frame inside the screen clips is
    /// left to that frame.
    fn check_outside_screen(&mut self, n: &Node, path: &str) {
        let Some(parent) = n.parent.and_then(|p| self.doc.node(p)) else { return };
        if parent.is_page() {
            return;
        }
        let Some(screen) = self.screen_of(n.id) else { return };
        let Some(frame) = self.doc.world_bounds(screen.id) else { return };
        // What a frame inside the screen already clips away is that frame's matter, not the screen's.
        let Some(r) = self.shown_within(n.id, screen.id) else { return };
        if inside(frame, r) {
            return;
        }
        // Inside a parent that is itself outside: that one was named.
        if parent.id != screen.id && self.shown_within(parent.id, screen.id).is_some_and(|p| !inside(frame, p)) {
            return;
        }
        let wholly = overlap_area(frame, r) <= 0.0;
        let what = match (wholly, screen.clip) {
            (true, true) => "is wholly outside its screen, which clips it: it is invisible",
            (true, false) => "is wholly outside its screen: it shows beside it, and not in a prototype",
            (false, true) => "reaches past its screen, which clips it: part of it is cut off",
            (false, false) => "reaches past its screen: it sticks out beside it, and is cut off in a prototype",
        };
        self.push_details(
            "layout.outside-screen",
            n.id,
            path,
            format!("Layer {what} (\"{}\")", label(screen)),
            None,
            Some(json!({"screen": screen.id, "layer": rect(r), "screenBounds": rect(frame)})),
        );
    }

    /// `id`'s bounds as the clipping frames between it and `screen` leave them (`screen` itself not
    /// counted); None when they hide it entirely.
    fn shown_within(&self, id: NodeId, screen: NodeId) -> Option<Rect> {
        let mut r = self.doc.world_bounds(id)?;
        let mut up = self.doc.node(id)?.parent;
        while let Some(a) = up.filter(|a| *a != screen) {
            let node = self.doc.node(a)?;
            if node.clip
                && let Some(b) = self.doc.world_bounds(a)
            {
                if overlap_area(b, r) <= 0.0 {
                    return None;
                }
                r = Rect::new(r.x0.max(b.x0), r.y0.max(b.y0), r.x1.min(b.x1), r.y1.min(b.y1));
            }
            up = node.parent;
        }
        Some(r)
    }

    /// The top-level frame `id` is in: its ancestor just below the page, when that is a frame.
    fn screen_of(&self, id: NodeId) -> Option<&Node> {
        let chain = self.doc.ancestors(id);
        let top = *chain.iter().rev().nth(1)?;
        self.doc.node(top).filter(|s| matches!(s.kind, NodeKind::Frame | NodeKind::Component { .. }))
    }
}

fn overlap_area(a: Rect, b: Rect) -> f64 {
    (a.x1.min(b.x1) - a.x0.max(b.x0)).max(0.0) * (a.y1.min(b.y1) - a.y0.max(b.y0)).max(0.0)
}

fn rect(r: Rect) -> serde_json::Value {
    json!({"x": r.x0, "y": r.y0, "width": r.width(), "height": r.height()})
}
