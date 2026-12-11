//! The video bar: over a selected layer filled with a video, a play/pause button, a scrubber and
//! the time, so a video plays on the canvas while designing. Each acts through `video.toggle` and
//! `video.seek`, the tab's playback (not saved, no undo step); `video.play` and the rest move it
//! the same way from automation. The canvas shows the frame a moved video has reached on a display
//! copy of the document ([`canvas_doc`]). No sound is played.

use std::sync::Arc;

use egui::{Rect, Ui, vec2};
use figcraft_doc::{Document, NodeId};
use figcraft_engine::cmd::video_play::{self, VideoView};
use serde_json::json;

use crate::FigApp;
use crate::a11y::{self, Region};
use crate::board_bar::{bar, place};
use crate::i18n::{tr, trf};
use crate::icons::{self, Icon};
use crate::theme::{Tokens, regular};
use crate::widgets::video_fill::{clock_text, frame_secs};

const HEIGHT: f32 = 36.0;
const WIDTH: f32 = 280.0;
/// Below this length the time shows tenths of a second (as the fill picker's).
const TENTHS_BELOW: f64 = 10.0;
/// Seconds an arrow key moves the video.
const STEP: f64 = 5.0;

/// The display copy the canvas shows while videos are moved: the document it was made from, the
/// frame time of each moved layer, and the copy.
pub(crate) type Shown = (Arc<Document>, Vec<(NodeId, f64)>, Arc<Document>);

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
    let mut next = f64::INFINITY;
    for id in video_play::moved(ds) {
        let Some(v) = video_play::view(ds, id, now) else { continue };
        if !v.playing && v.secs <= 0.0 {
            continue;
        }
        frames.push((id, frame_secs(v.secs, v.total, v.frame)));
        if v.playing {
            next = next.min(((v.secs / v.frame).floor() + 1.0) * v.frame - v.secs);
        }
    }
    if next.is_finite() {
        crate::repaint_in(ctx, next.max(0.0));
    }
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
