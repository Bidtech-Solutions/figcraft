//! A presented frame that scrolls inside its screen (a device's screen, or the window's when the
//! frame has fixed or sticky layers) is drawn in layers that don't change while it scrolls, so a
//! scroll step only moves textures on the GPU. Without them every step made a new display copy
//! (`apply_scroll`), which drew the whole frame again on the CPU: a dashboard with a pinned sidebar
//! scrolled at a few frames a second in the browser.
//!
//! The layers, bottom to top, as the player stacks them (`raise_fixed`):
//! - the frame's own paint (fills, strokes, effects), at the screen's size: it doesn't scroll;
//! - its content: the layers that scroll, unscrolled, at the content's whole size;
//! - each sticky layer, moved by the same rule as `apply_scroll`;
//! - the fixed layers, placed on the screen as `fit_viewport` places them.
//!
//! Sticky layers draw above all the content that scrolls (in the player they keep their place
//! among their siblings); a design rarely puts a scrolling layer over its sticky header.

use figcraft_doc::proto::ScrollPosition;
use figcraft_doc::{Document, NodeId};

pub(super) use super::scroll::sticky_offset;
use super::scroll::{apply_scroll, fit_viewport};
use super::{FrameTex, Presenter};

/// Which picture of a frame a texture holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Part {
    /// The frame as displayed.
    Whole,
    /// Its own paint at the screen's size, without its layers.
    Back,
    /// Its scrolling layers, unscrolled.
    Content,
    /// Its fixed layers, on the screen.
    Pinned,
}

/// The documents each layer is drawn from, made once for a revision of the player's document that
/// differs only in how far the presented frame is scrolled.
pub(super) struct ScrollLayers {
    /// The player's revision less the presented frame's own scroll steps (see `scroll_revs`).
    pub base_rev: u64,
    pub frame: NodeId,
    /// The frame alone (no layers), sized to its screen.
    pub back: Document,
    /// The frame's scrolling layers, unscrolled, the frame sized to hold them all and unpainted.
    pub content: Document,
    /// The fixed layers, fitted to the screen, the frame unpainted (None: it has none).
    pub pinned: Option<Document>,
    /// The frame unscrolled with every layer: sticky layers are drawn from it.
    pub base: Document,
    /// The sticky layers and the top-left of each, in frame units, unscrolled.
    pub sticky: Vec<(NodeId, (f64, f64))>,
}

/// What a frame drew in layers: each texture and how far it moved (page units), with the page
/// area of the screen they are clipped to. A transition leaving the frame draws from it.
#[derive(Clone)]
pub(super) struct Drawn {
    pub frame: NodeId,
    pub pieces: Vec<(FrameTex, (f64, f64))>,
    pub screen: figcraft_geom::Rect,
}

/// `frame` with only the children `keep` keeps visible, and (`paint`: false) without its own fills,
/// strokes and effects.
fn only(doc: &Document, frame: NodeId, keep: impl Fn(ScrollPosition) -> bool, paint: bool) -> Option<Document> {
    let mut d = doc.clone();
    let children = d.node(frame)?.children.clone();
    for c in children {
        let hide = d.node(c).is_some_and(|n| n.visible && !keep(n.scroll_position));
        if hide && let Some(n) = d.node_mut(c) {
            n.visible = false;
        }
    }
    if !paint && let Some(n) = d.node_mut(frame) {
        n.fills.clear();
        n.strokes.clear();
        n.effects.clear();
    }
    Some(d)
}

impl Presenter {
    /// The layers of the presented frame while it scrolls inside its screen; None when it doesn't
    /// (it then draws whole, as before).
    pub(super) fn scroll_layers(&mut self) -> Option<&ScrollLayers> {
        let doc = self.doc.as_ref()?;
        let frame = self.current;
        let screen = self.screen(doc)?;
        let range = self.range(doc, frame);
        if range.0 <= 0.0 && range.1 <= 0.0 {
            self.layers = None;
            return None;
        }
        let base_rev = self.rev.wrapping_sub(self.scroll_revs);
        if self.layers.as_ref().is_some_and(|l| l.base_rev == base_rev && l.frame == frame) {
            return self.layers.as_ref();
        }
        let mut others = self.scroll.clone();
        others.remove(&frame);
        let mut base = apply_scroll(doc, &others);
        self.apply_media(&mut base);
        let n = base.node(frame)?;
        let (fw, fh) = (n.width, n.height);
        let sticky = n
            .children
            .iter()
            .filter_map(|c| base.node(*c))
            .filter(|c| c.visible && c.scroll_position == ScrollPosition::Sticky)
            .map(|c| {
                let b = figcraft_geom::transform_rect_bbox(c.transform, c.local_rect());
                (c.id, (b.x0, b.y0))
            })
            .collect();
        let has_fixed = n.children.iter().any(|c| base.node(*c).is_some_and(|c| c.visible && c.scroll_position == ScrollPosition::Fixed));
        let mut back = only(&base, frame, |_| false, true)?;
        fit_viewport(&mut back, frame, screen);
        let mut content = only(&base, frame, |s| s == ScrollPosition::Scrolls, false)?;
        // The content's whole size: the screen plus how far it scrolls.
        if let Some(m) = content.node_mut(frame) {
            m.width = fw.max(screen.0 + range.0);
            m.height = fh.max(screen.1 + range.1);
        }
        let pinned = if has_fixed {
            let mut p = only(&base, frame, |s| s == ScrollPosition::Fixed, false)?;
            fit_viewport(&mut p, frame, screen);
            Some(p)
        } else {
            None
        };
        self.layers = Some(ScrollLayers { base_rev, frame, back, content, pinned, base, sticky });
        self.layers.as_ref()
    }

    /// The textures of the presented frame's layers and where each is this frame (None when the
    /// frame draws whole: it doesn't scroll inside its screen).
    pub(super) fn layer_pieces(&mut self, ctx: &egui::Context, px: f64, now: f64) -> Option<Drawn> {
        let l = self.scroll_layers()?;
        let (frame, back, content, pinned, base, sticky) =
            (l.frame, l.back.clone(), l.content.clone(), l.pinned.clone(), l.base.clone(), l.sticky.clone());
        let screen = back.world_bounds(frame)?;
        let (sx, sy) = self.scroll.get(&frame).copied().unwrap_or((0.0, 0.0));
        let mut pieces = Vec::new();
        if let Some(t) = self.texture_part(ctx, &back, frame, Part::Back, px, now) {
            pieces.push((t, (0.0, 0.0)));
        }
        let c = self.texture_part(ctx, &content, frame, Part::Content, px, now)?;
        pieces.push((c, (-sx, -sy)));
        for (id, (x, y)) in sticky {
            if let Some(t) = self.texture(ctx, &base, id, px, now) {
                pieces.push((t, (sticky_offset(x, sx), sticky_offset(y, sy))));
            }
        }
        if let Some(pd) = pinned
            && let Some(t) = self.texture_part(ctx, &pd, frame, Part::Pinned, px, now)
        {
            pieces.push((t, (0.0, 0.0)));
        }
        Some(Drawn { frame, pieces, screen })
    }
}
