//! The video bar: over a selected layer filled with a video, a play/pause button, a scrubber and
//! the time, so a video plays on the canvas while designing. Each acts through `video.toggle` and
//! `video.seek`, the tab's playback (not saved, no undo step); `video.play` and the rest move it
//! the same way from automation. The canvas shows the frame a moved video has reached on a display
//! copy of the document ([`canvas_doc`]). No sound is played.

use std::sync::Arc;

use egui::{Color32, Painter, Rect, Ui, pos2, vec2};
use figcraft_color::{BlendMode, ImageScaleMode, PaintKind};
use figcraft_doc::{Document, NodeId};
use figcraft_engine::cmd::video_play::{self, VideoView};
use serde_json::json;

use crate::FigApp;
use crate::a11y::{self, Region};
use crate::board_bar::{bar, place};
use crate::i18n::{tr, trf};
use crate::icons::{self, Icon};
use crate::theme::{Tokens, regular};
use crate::widgets::video_fill::{canvas_step, clock_text, frame_secs};

const HEIGHT: f32 = 36.0;
const WIDTH: f32 = 280.0;
/// Below this length the time shows tenths of a second (as the fill picker's).
const TENTHS_BELOW: f64 = 10.0;
/// Seconds an arrow key moves the video.
const STEP: f64 = 5.0;

/// The display copy the canvas shows while videos are moved: the document it was made from, the
/// frame time of each moved layer, and the copy.
pub(crate) type Shown = (Arc<Document>, Vec<(NodeId, f64)>, Arc<Document>);

/// The playing videos drawn straight over the canvas (see [`overlay_box`]): layer, image hash and
/// seconds in.
pub(crate) type Overlaid = Vec<(NodeId, String, f64)>;

/// The picture last uploaded for each overlaid layer, and its texture.
pub(crate) type OverlayTextures = std::collections::HashMap<NodeId, (Arc<Vec<u8>>, egui::TextureHandle)>;

/// What the canvas draws for `base` while the tab's videos are played or moved (see [`tick`]).
pub(crate) fn canvas_doc(app: &FigApp, base: &Arc<Document>) -> Option<Arc<Document>> {
    let (made_from, frames, shown) = app.ui.video_shown.as_ref()?;
    Some(if Arc::ptr_eq(made_from, base) { shown.clone() } else { display(base, frames) })
}

fn display(base: &Document, frames: &[(NodeId, f64)]) -> Arc<Document> {
    let mut d = base.clone();
    for &(id, secs) in frames {
        d = video_play::shown_at(&d, id, secs);
    }
    Arc::new(d)
}

/// Bring the display copy up to the clock: one frame time per moved video, a new copy only when one
/// of them shows another frame. Asks for a repaint when a playing video's next frame is due.
pub(crate) fn tick(app: &mut FigApp, ctx: &egui::Context) {
    let Ok(ds) = app.session.ds() else {
        app.ui.video_shown = None;
        return;
    };
    let now = video_play::now();
    let mut frames = Vec::new();
    let mut overlaid = Vec::new();
    let mut next = f64::INFINITY;
    // With a decoder apart from the canvas, a playing video on a plain layer shows its pictures
    // over the canvas rather than redrawing the page for each one.
    let live = figcraft_render::images::plays_live() && app.ui.picker.is_none() && ds.view.pixel_preview_scale().is_none();
    for id in video_play::moved(ds) {
        let Some(v) = video_play::view(ds, id, now) else { continue };
        if !v.playing && v.secs <= 0.0 {
            continue;
        }
        if live
            && v.playing
            && let Some(hash) = overlay_box(&ds.doc, id).map(|(hash, _)| hash)
        {
            overlaid.push((id, hash, v.secs));
            let step = v.frame.max(OVERLAY_STEP);
            next = next.min(((v.secs / step).floor() + 1.0) * step - v.secs);
            continue;
        }
        let step = canvas_step(v.frame);
        frames.push((id, frame_secs(v.secs, v.total, step)));
        if v.playing {
            next = next.min(((v.secs / step).floor() + 1.0) * step - v.secs);
        }
    }
    if next.is_finite() {
        crate::repaint_in(ctx, next.max(0.0));
    }
    app.ui.video_textures.retain(|id, _| overlaid.iter().any(|(o, _, _)| o == id));
    app.ui.video_overlaid = overlaid;
    if frames.is_empty() {
        app.ui.video_shown = None;
        return;
    }
    let base = ds.doc.clone();
    let same = app.ui.video_shown.as_ref().is_some_and(|(from, f, _)| Arc::ptr_eq(from, &base) && *f == frames);
    if !same {
        let shown = display(&base, &frames);
        app.ui.video_shown = Some((base, frames, shown));
    }
}

/// The shortest time an overlaid video's picture shows (it steps no faster than this).
const OVERLAY_STEP: f64 = 1.0 / 60.0;

/// When layer `id` of `doc` shows nothing but its video, unturned, uncovered and unclipped, so the
/// video's picture can be drawn over the canvas in its place: the video's image hash and the part of
/// the picture that shows (0..1 each way). `None` whenever anything else would show there.
pub(crate) fn overlay_box(doc: &Document, id: NodeId) -> Option<(String, Rect)> {
    let n = doc.node(id)?;
    let plain = n.visible
        && n.opacity >= 1.0
        && matches!(n.blend, BlendMode::Normal | BlendMode::PassThrough)
        && n.children.is_empty()
        && n.effects.is_empty()
        && !n.is_mask
        && n.strokes.iter().all(|p| !p.visible)
        && n.corners.radii.iter().all(|r| *r == 0.0)
        && matches!(n.kind, figcraft_doc::NodeKind::Rectangle | figcraft_doc::NodeKind::Frame);
    if !plain {
        return None;
    }
    // The video is the top paint, opaque and filling the box.
    let top = n.fills.iter().rev().find(|p| p.visible)?;
    let PaintKind::Image(img) = &top.kind else { return None };
    let untouched = top.opacity >= 1.0
        && top.blend == BlendMode::Normal
        && img.scale_mode == ImageScaleMode::Fill
        && img.rotation == 0
        && img.crop.is_none()
        && img.rendition.is_none()
        && img.filters == Default::default();
    if !untouched {
        return None;
    }
    let [a, b, c, d, _, _] = doc.world_transform(id).as_coeffs();
    if b != 0.0 || c != 0.0 || a <= 0.0 || d <= 0.0 {
        return None;
    }
    let bounds = doc.world_bounds(id)?;
    // Nothing above it reaches over it, no mask below it cuts it, and each layer it sits in shows
    // it as it is.
    let mut cur = id;
    for parent in doc.ancestors(id) {
        let p = doc.node(parent)?;
        let at = p.children.iter().position(|c| *c == cur)?;
        let reaches =
            |c: &NodeId| doc.node(*c).is_some_and(|s| s.visible) && doc.world_render_bounds(*c).is_some_and(|r| r.intersect(bounds).area() > 0.0);
        if p.children[at + 1..].iter().any(reaches) || p.children[..at].iter().any(|c| doc.node(*c).is_some_and(|s| s.visible && s.is_mask)) {
            return None;
        }
        if p.is_page() {
            break;
        }
        let shows = p.visible && p.opacity >= 1.0 && matches!(p.blend, BlendMode::Normal | BlendMode::PassThrough) && p.effects.is_empty();
        let clipped = p.clip && doc.world_bounds(parent).is_none_or(|pb| pb.intersect(bounds) != bounds);
        if !shows || clipped {
            return None;
        }
        cur = parent;
    }
    // Fill: the picture covers the box, centred, cut on its longer side.
    let (iw, ih) = doc.images.get(&img.image).map(|d| (f64::from(d.width), f64::from(d.height)))?;
    let (bw, bh) = (n.width, n.height);
    if iw <= 0.0 || ih <= 0.0 || bw <= 0.0 || bh <= 0.0 {
        return None;
    }
    let s = (bw / iw).max(bh / ih);
    let (u, v) = ((1.0 - bw / s / iw) / 2.0, (1.0 - bh / s / ih) / 2.0);
    Some((img.image.clone(), Rect::from_min_max(pos2(u as f32, v as f32), pos2(1.0 - u as f32, 1.0 - v as f32))))
}

/// Draw each overlaid video's newest picture over its layer on the canvas (see [`tick`]).
pub(crate) fn draw_overlays(app: &mut FigApp, painter: &Painter, ctx: &egui::Context) {
    if app.ui.video_overlaid.is_empty() {
        return;
    }
    let Ok(ds) = app.session.ds() else { return };
    let doc = ds.doc.clone();
    for (id, hash, secs) in app.ui.video_overlaid.clone() {
        let (Some((_, uv)), Some(b)) = (overlay_box(&doc, id), doc.world_bounds(id)) else { continue };
        let Some((w, h, rgba)) = figcraft_render::images::live_picture(&hash, doc.images.get(&hash), secs) else { continue };
        let fresh = app.ui.video_textures.get(&id).is_none_or(|(shown, _)| !Arc::ptr_eq(shown, &rgba));
        if fresh {
            // Video pictures are opaque: their straight pixels are already premultiplied.
            let image = egui::ColorImage::from_rgba_premultiplied([w as usize, h as usize], &rgba);
            match app.ui.video_textures.get_mut(&id) {
                Some((shown, tex)) => {
                    tex.set(image, egui::TextureOptions::LINEAR);
                    *shown = rgba;
                }
                None => {
                    let tex = ctx.load_texture(format!("video-overlay-{id:?}"), image, egui::TextureOptions::LINEAR);
                    app.ui.video_textures.insert(id, (rgba, tex));
                }
            }
        }
        let Some((_, tex)) = app.ui.video_textures.get(&id) else { continue };
        let rect = Rect::from_two_pos(app.to_screen(b.x0, b.y0), app.to_screen(b.x1, b.y1));
        painter.image(tex.id(), rect, uv, Color32::WHITE);
    }
}

/// The bar over the selected layer, while it is the only layer selected, it has a video fill that
/// plays here, nothing is being dragged or edited and the fill picker is closed.
pub fn show(app: &mut FigApp, ctx: &egui::Context) {
    tick(app, ctx);
    // The fill picker, while open, plays the video with its own controls.
    if app.session.tool.busy() || app.ui.picker.is_some() {
        return;
    }
    let Ok(ds) = app.session.ds() else { return };
    let ([id], None) = (ds.selection.as_slice(), &ds.text_edit) else { return };
    let id = *id;
    let Some(v) = video_play::view(ds, id, video_play::now()) else { return };
    let Some(b) = ds.doc.world_bounds(id) else { return };
    let sel = Rect::from_two_pos(app.to_screen(b.x0, b.y0), app.to_screen(b.x1, b.y1));
    if !sel.intersects(app.canvas.rect) {
        return;
    }
    let size = vec2(WIDTH, HEIGHT);
    let at = place(sel, size, app.canvas.rect);
    let t = Tokens::get(ctx);
    egui::Area::new(egui::Id::unique(("video_bar", id))).fixed_pos(at).order(egui::Order::Middle).show(ctx, |ui| {
        let rect = bar(ui, size, &t);
        a11y::area(&mut app.ui.nav, Region::Toolbar, rect);
        let inner = rect.shrink2(vec2(8.0, 0.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
            controls(app, ui, id, &v, &t);
        });
    });
}

fn controls(app: &mut FigApp, ui: &mut Ui, id: NodeId, v: &VideoView, t: &Tokens) {
    let (icon, tip) = if v.playing { (Icon::Pause, tr("Pause")) } else { (Icon::Play, tr("Play")) };
    let play = icons::button(ui, icon, 24.0, false, tip);
    if play.clicked() {
        app.run("video.toggle", json!({"id": id}));
    }
    let tenths = v.total < TENTHS_BELOW;
    let readout = trf("{time} / {duration}", &[("time", &clock_text(v.secs, tenths)), ("duration", &clock_text(v.total, tenths))]);
    let font = regular(11.0);
    let text_w = ui.fonts_mut(|f| f.layout_no_wrap(readout.clone(), font.clone(), t.text).size().x);
    ui.spacing_mut().slider_width = (ui.available_width() - text_w - ui.spacing().item_spacing.x * 2.0).max(40.0);
    let mut secs = v.secs;
    let name = tr("Video position");
    let r = ui.add(egui::Slider::new(&mut secs, 0.0..=v.total).show_value(false)).on_hover_text(name);
    r.widget_info(|| egui::WidgetInfo::slider(true, secs, name));
    if r.changed() {
        app.run("video.seek", json!({"id": id, "secs": secs.clamp(0.0, v.total)}));
    }
    // With the bar's play button or scrubber focused: Space plays or pauses, the arrows move 5 s.
    if play.has_focus() || r.has_focus() {
        let (space, left, right) =
            ui.input(|i| (i.key_pressed(egui::Key::Space), i.key_pressed(egui::Key::ArrowLeft), i.key_pressed(egui::Key::ArrowRight)));
        if space && r.has_focus() {
            app.run("video.toggle", json!({"id": id}));
        }
        if play.has_focus() && (left || right) {
            let to = if right { v.secs + STEP } else { v.secs - STEP };
            app.run("video.seek", json!({"id": id, "secs": to.clamp(0.0, v.total)}));
        }
    }
    ui.label(egui::RichText::new(readout).font(font).color(t.text_secondary));
}
