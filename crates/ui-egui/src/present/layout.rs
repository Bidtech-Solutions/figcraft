use super::scroll::{clamp_scroll, page_settings};
use super::{
    Device, DeviceColor, Document, NodeId, OverlayState, Point, Pos2, PresentScale, PresentView, Presenter, Rect, ScrollPosition, Scroller, Vec2,
    anchored_overlay_rect, pos2, vec2,
};

/// Page → screen mapping for one presented frame.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub page_min: (f64, f64),
    pub origin: Pos2,
    pub scale: f64,
}

impl Place {
    pub(super) fn centered(fb: figcraft_geom::Rect, center: Pos2, scale: f64) -> Self {
        let size = vec2((fb.width() * scale) as f32, (fb.height() * scale) as f32);
        Place { page_min: (fb.x0, fb.y0), origin: center - size / 2.0, scale }
    }
    pub fn pt(&self, x: f64, y: f64) -> Pos2 {
        pos2(self.origin.x + ((x - self.page_min.0) * self.scale) as f32, self.origin.y + ((y - self.page_min.1) * self.scale) as f32)
    }
    pub fn rect(&self, r: figcraft_geom::Rect) -> Rect {
        Rect::from_min_max(self.pt(r.x0, r.y0), self.pt(r.x1, r.y1))
    }
    /// The page point under screen point `q`.
    pub fn page(&self, q: Pos2) -> Point {
        Point::new(self.page_min.0 + f64::from(q.x - self.origin.x) / self.scale, self.page_min.1 + f64::from(q.y - self.origin.y) / self.scale)
    }
}

/// The hotspots of the screen `root` (its visible layers with interactions, bottom-most first)
/// placed on screen and clipped by `screen`.
pub(super) fn hotspots(doc: &Document, root: NodeId, place: &Place, screen: Rect) -> Vec<(NodeId, Rect)> {
    figcraft_engine::proto_run::hotspots(doc, root)
        .into_iter()
        .map(|(id, b)| (id, place.rect(b).intersect(screen)))
        .filter(|(_, r)| r.is_positive())
        .collect()
}

// ---------------------------------------------------------------------------------------------
// The player UI, shared by the full-window presenter and the preview pane.

pub(super) struct Layout {
    pub(super) disp: Document,
    pub(super) scale: f64,
    pub(super) place: Place,
    /// What shows the prototype: the device's screen, else the presented frame itself.
    pub(super) screen: Rect,
    /// What the presented frame may draw into: the device's screen, else the whole area (shadows
    /// and overflowing content show around a frame presented without a device).
    pub(super) clip: Rect,
    pub(super) device: Option<Device>,
    /// The device is turned to landscape.
    pub(super) landscape: bool,
    /// The colour of the device's body, when it is drawn around its screen.
    pub(super) color: Option<DeviceColor>,
    /// The device's system bars ([`figcraft_doc::device_bars`], in screen points) when they show,
    /// and the device's whole screen they lie on (a browser's take its top and bottom from the
    /// prototype's `screen`).
    pub(super) bars: Option<figcraft_doc::device_bars::Bars>,
    pub(super) display: Rect,
    pub(super) overlays: Vec<(NodeId, Place, Rect)>,
    /// Overlays animating out (same order as `Presenter::closing`).
    pub(super) closing: Vec<(NodeId, Place, Rect)>,
}

impl Layout {
    /// The active layer (the top overlay, else the presented frame `current`), where it's placed
    /// and what it may draw into.
    pub(super) fn active(&self, current: NodeId) -> (NodeId, Place, Rect) {
        match self.overlays.last() {
            Some((id, pl, _)) => (*id, *pl, self.screen),
            None => (current, self.place, self.clip),
        }
    }
}

/// How far a device's body reaches past its screen of `size`: (each side, top, bottom).
fn body_outset(device: &str, size: Vec2, landscape: bool) -> (f32, f32, f32) {
    let (x, top, bottom) = figcraft_doc::device_body::outset(device, (f64::from(size.x), f64::from(size.y)), landscape);
    (x as f32, top as f32, bottom as f32)
}

/// Place the presented frame in `area`: on its device's screen (the whole device sized by the
/// view's scale option), else the frame itself. Only Fit keeps the chrome's padding from the
/// edges, and never goes above 100%; 100% takes the whole area. What doesn't fit the window pans
/// (`Presenter::pan`). The preview pane always fits. A responsive prototype's frame is first
/// resized to the device's screen, or without a device to the whole area (shown at 100%).
pub(super) fn layout(p: &mut Presenter, area: Rect, chrome: Chrome, ppp: f32) -> Option<Layout> {
    let settings = page_settings(p.doc.as_ref()?, p.current);
    let (device, landscape) = (settings.device(), settings.landscape());
    let fills = settings.responsive && device.is_none();
    let view = if chrome.pane { PresentView::default() } else { p.view };
    // Custom sizes are just a screen: no body.
    let body = device.filter(|d| view.device_frame && !d.colors.is_empty());
    // The device's system bars, when asked for: a browser's take the top and bottom of the screen,
    // and the prototype shows in the page between them.
    let bars = body.filter(|_| settings.system_bars).map(|d| {
        let base = p.doc.as_ref();
        let title = base.and_then(|b| b.page_of(p.current).and_then(|pg| b.node(pg))).map(|n| n.name.clone()).unwrap_or_default();
        let name = base.map(|b| b.name.as_str()).unwrap_or_default();
        figcraft_doc::device_bars::bars(d.name, (d.width, d.height), landscape, &title, &figcraft_doc::device_bars::address(name))
    });
    let room = bars.as_ref().map_or((0.0, 0.0), |b| (b.top, b.bottom));
    let whole_area = (f64::from(area.width().round()), f64::from(area.height().round()));
    p.respond_to(settings.responsive.then(|| device.map_or(whole_area, |d| (d.width, d.height - room.0 - room.1))));
    // The frame at its own size (the display copy is sized to its screen), and whether it has
    // layers that keep to its screen as it scrolls.
    let base = p.doc.as_ref()?;
    let frame = base.world_bounds(p.current)?;
    let pins = base
        .node(p.current)
        .is_some_and(|n| n.children.iter().any(|c| base.node(*c).is_some_and(|c| c.visible && c.scroll_position != ScrollPosition::Scrolls)));
    let pad = if !fills && view.scale == PresentScale::Fit { chrome.pad } else { 0.0 };
    let avail = area.shrink(pad);
    let (sw, sh) = device.map_or((frame.width(), frame.height()), |d| (d.width, d.height));
    // The screen of `(sw, sh)` at `scale`, the body's outsets around it, and the whole size.
    let outer = |(sw, sh): (f64, f64), scale: f64| {
        let size = vec2((sw * scale) as f32, (sh * scale) as f32);
        let (x, top, bottom) = body.map_or((0.0, 0.0, 0.0), |d| body_outset(d.name, size, landscape));
        (size, x, top, vec2(size.x + 2.0 * x, size.y + top + bottom))
    };
    // The factor that makes something of size `o` fit, fill… the available space.
    let factor = |o: Vec2| {
        let (kx, ky) = (avail.width() / o.x.max(1.0), avail.height() / o.y.max(1.0));
        f64::from(match view.scale {
            PresentScale::Fit => kx.min(ky),
            PresentScale::FitWidth => kx,
            PresentScale::Fill => kx.max(ky),
            PresentScale::Actual => 1.0,
        })
    };
    let mut scale = if fills { 1.0 } else { factor(vec2(sw as f32, sh as f32)) };
    // The body doesn't scale exactly with the screen (its edges have a minimum): size it once more.
    if body.is_some() {
        scale *= factor(outer((sw, sh), scale).3);
    }
    let max = if view.scale == PresentScale::Fit { 1.0 } else { 16.0 };
    let scale = if scale.is_finite() { scale.clamp(0.01, max) } else { 0.01 };
    // Without a device, a frame with fixed or sticky layers takes the window as its screen: what
    // doesn't fit scrolls in the frame, as on a device, so those layers keep to the window (#2430).
    // Other frames pan as one picture, drawn once.
    let fit = |len: f64, room: f32| if len * scale - f64::from(room) > 0.5 { f64::from(room) / scale } else { len };
    // Under a browser's bars the page between them is the frame's screen, shorter than the device's.
    let window = if room != (0.0, 0.0) {
        Some((frame.width().min(sw), frame.height().min(sh - room.0 - room.1)))
    } else {
        (device.is_none() && pins).then(|| (fit(sw, avail.width()), fit(sh, avail.height()))).filter(|w| *w != (sw, sh))
    };
    if p.window != window {
        p.window = window;
        p.rev += 1;
    }
    let disp = p.display()?;
    let fb = disp.world_bounds(p.current)?;
    let (size, x, top, whole) = outer(if device.is_some() { (sw, sh) } else { window.unwrap_or((sw, sh)) }, scale);
    p.zoom = scale;
    // What's bigger than the window pans: starting centred across and at the top.
    let over = |d: f32| if d > 0.5 { d } else { 0.0 };
    let excess = vec2(over(whole.x - avail.width()), over(whole.y - avail.height()));
    p.pan_range = (f64::from(excess.x), f64::from(excess.y));
    // While a drag or fling moves the view it may stretch past the ends; otherwise it stays in range.
    let live = matches!(p.drag_scroll, Some((Scroller::View, _))) || p.fling.is_some_and(|f| f.target == Scroller::View);
    if !live {
        p.pan = p.pan.map(|v| clamp_scroll(v, p.pan_range));
    }
    let pan = p.offset(Scroller::View);
    let along = |excess: f32, min: f32, centre: f32, len: f32, pan: f64| if excess > 0.0 { min - pan as f32 } else { centre - len / 2.0 };
    let min = pos2(along(excess.x, avail.min.x, area.center().x, whole.x, pan.0), along(excess.y, avail.min.y, area.center().y, whole.y, pan.1));
    // On whole device pixels, so the frame drawn there (#3049) and its screen's clip stay together.
    let snap = |v: f32| (v * ppp).round() / ppp;
    let display = Rect::from_min_size(pos2(snap(min.x + x), snap(min.y + top)), size);
    let screen = Rect::from_min_max(display.min + vec2(0.0, (room.0 * scale) as f32), display.max - vec2(0.0, (room.1 * scale) as f32));
    let place = Place::centered(fb, screen.center(), scale);
    let place_overlay = |o: &OverlayState| {
        let ob = disp.world_bounds(o.id)?;
        let size = vec2((ob.width() * scale) as f32, (ob.height() * scale) as f32);
        let offset = o.offset.map(|[x, y]| vec2((x * scale) as f32, (y * scale) as f32));
        let r = anchored_overlay_rect(o.position, o.anchor_to, screen, size, o.anchor.map(|a| place.rect(a)), offset);
        Some((o.id, Place { page_min: (ob.x0, ob.y0), origin: r.min, scale }, r))
    };
    let overlays = p.overlays.iter().filter_map(place_overlay).collect();
    let closing = p.closing.iter().filter_map(|(_, o)| place_overlay(o)).collect();
    let clip = if device.is_some() { screen } else { area };
    let color = body.and(settings.device_color());
    Some(Layout { disp, scale, place, screen, clip, device, landscape, color, bars, display, overlays, closing })
}

/// Where the player sits: the whole window or the preview pane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Chrome {
    pub(super) pane: bool,
    pub(super) bar_h: f32,
    /// Space kept around the device or frame.
    pub(super) pad: f32,
    /// Corner radius of the window around the player (the pane's).
    pub(super) round: u8,
    /// The player may take keys (the pane only while hovered, and never while the editor is
    /// typing: text on the canvas or in a field).
    pub(super) keys: bool,
    /// The window only presents ([`crate::view_only`]): there is no editor to close to, and
    /// nothing the player offers changes the file (no device or responsive choice, no comments).
    pub(super) view_only: bool,
    /// The pane's pop-out button, or the full presenter's "Open in new window": `None` where the
    /// player can't have a window of its own, else whether it is in one now.
    pub(super) pop: Option<bool>,
    /// The width at the right a floating side panel covers below the bar: the prototype is fitted
    /// beside it.
    pub(super) covered_right: f32,
    /// The pane's Follow button is on: the editor selects and shows each screen the prototype reaches.
    pub(super) follow: bool,
}

pub(super) const FULL: Chrome =
    Chrome { pane: false, bar_h: 40.0, pad: 32.0, round: 0, keys: true, view_only: false, pop: None, covered_right: 0.0, follow: false };
