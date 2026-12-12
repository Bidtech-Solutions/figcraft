//! A playing video is drawn straight over the canvas only where nothing else would show in its place.

use figcraft_color::{ImageScaleMode, Paint};
use figcraft_doc::{Document, NodeId, NodeKind};
use figcraft_geom::Affine;

use super::video_bar::overlay_box;

/// A page with a rectangle `w` × `h` filled with a video, and the page.
fn video_rect(w: f64, h: f64) -> (Document, NodeId, NodeId) {
    let mut d = Document::new("t");
    let page = d.add_page("Page 1");
    let bytes = figcraft_format::video::test_clip(&[30, 220]).unwrap();
    let (video, ..) = figcraft_format::add_image(&mut d, bytes).unwrap();
    let id = d.create(page, NodeKind::Rectangle, "Video", 0.0, 0.0, w, h).unwrap();
    d.get_mut(id).unwrap().fills = vec![Paint::image(video, ImageScaleMode::Fill)];
    (d, page, id)
}

#[test]
fn a_plain_video_layer_shows_over_the_canvas_cut_like_its_fill() {
    let (d, _, id) = video_rect(64.0, 64.0);
    let (_, square) = overlay_box(&d, id).expect("a plain layer filled with its video");
    let (d, _, wide) = video_rect(256.0, 32.0);
    let (_, cut) = overlay_box(&d, wide).expect("a wider box still shows the video");

    assert!(square.min.x >= 0.0 && square.min.y >= 0.0 && square.max.x <= 1.0 && square.max.y <= 1.0);
    assert!(cut.height() < cut.width(), "a box wider than the picture cuts its top and bottom off");
}

#[test]
fn anything_over_turning_or_cutting_the_video_draws_it_on_the_page_instead() {
    let (mut d, page, id) = video_rect(64.0, 64.0);
    let apart = d.create(page, NodeKind::Rectangle, "Apart", 200.0, 200.0, 10.0, 10.0).unwrap();
    assert!(overlay_box(&d, id).is_some(), "a layer above that doesn't reach it");

    let over = d.create(page, NodeKind::Rectangle, "Over", 10.0, 10.0, 10.0, 10.0).unwrap();
    assert!(overlay_box(&d, id).is_none(), "a layer above reaching over it");
    d.remove(over).unwrap();
    d.remove(apart).unwrap();

    let mut turned = d.clone();
    let t = turned.world_transform(id) * Affine::rotate(0.2);
    turned.set_world_transform(id, t).unwrap();
    assert!(overlay_box(&turned, id).is_none(), "a turned layer");

    let frame = d.create(page, NodeKind::Frame, "Frame", 0.0, 0.0, 32.0, 32.0).unwrap();
    d.get_mut(frame).unwrap().clip = true;
    d.reparent(id, frame, None).unwrap();
    assert!(overlay_box(&d, id).is_none(), "a frame that cuts it off");
}
