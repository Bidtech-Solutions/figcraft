//! A grid screenshot puts each layer in its own cell, and an unclipped one shows what scrolls
//! inside a frame.

use crate::common;

use base64::Engine as _;
use common::Client;
use serde_json::{Value, json};

fn picture(result: &Value) -> image::RgbaImage {
    assert_eq!(result["isError"], false, "{result}");
    let image = result["content"].as_array().unwrap().iter().find(|block| block["type"] == "image").unwrap();
    let bytes = base64::engine::general_purpose::STANDARD.decode(image["data"].as_str().unwrap()).unwrap();
    image::load_from_memory(&bytes).unwrap().to_rgba8()
}

fn meta(result: &Value) -> Value {
    let text = result["content"].as_array().unwrap().iter().find(|b| b["type"] == "text").unwrap()["text"].as_str().unwrap();
    serde_json::from_str(text).unwrap()
}

#[test]
fn a_grid_shows_each_layer_in_its_own_cell() {
    let mut c = Client::new();
    let red = c.create(json!({"type": "rectangle", "x": 0, "y": 0, "width": 100, "height": 100, "props": {"fill": "#FF0000"}}));
    let blue = c.create(json!({"type": "rectangle", "x": 5000, "y": 0, "width": 100, "height": 100, "props": {"fill": "#0000FF"}}));
    let r = c.call("screenshot", json!({"ids": [red, blue], "grid": true, "maxSize": 400}));
    let (img, m) = (picture(&r), meta(&r));
    let cells = m["cells"].as_array().unwrap();
    assert_eq!(cells.len(), 2);
    let centre = |cell: &Value| {
        let (x, y) =
            (cell["x"].as_u64().unwrap() + cell["width"].as_u64().unwrap() / 2, cell["y"].as_u64().unwrap() + cell["height"].as_u64().unwrap() / 2);
        img.get_pixel(x as u32, y as u32).0
    };
    assert_eq!(centre(&cells[0]), [255, 0, 0, 255]);
    assert_eq!(centre(&cells[1]), [0, 0, 255, 255]);
    assert!(img.width() <= 400, "far-apart layers sit side by side");
}

#[test]
fn unclipped_shows_what_scrolls_inside_a_frame() {
    let mut c = Client::new();
    let frame = c.create(json!({"type": "frame", "x": 0, "y": 0, "width": 100, "height": 100}));
    c.create(json!({"type": "rectangle", "parent": frame, "x": 0, "y": 0, "width": 100, "height": 300, "props": {"fill": "#00FF00"}}));
    let clipped = picture(&c.call("screenshot", json!({"ids": [frame]})));
    let open = picture(&c.call("screenshot", json!({"ids": [frame], "unclipped": true})));
    assert!(open.height() > clipped.height() * 2, "{} vs {}", open.height(), clipped.height());
    assert_eq!(open.get_pixel(open.width() / 2, open.height() - 2).0, [0, 255, 0, 255]);
}
