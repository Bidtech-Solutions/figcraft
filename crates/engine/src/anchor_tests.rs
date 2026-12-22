//! `node.set {x, y, anchor}`: a rotated layer is placed by the box it shows, not by its own
//! turned top-left.

use serde_json::json;

use crate::Session;
use crate::params::id_of;

fn shown_box(s: &Session, id: figcraft_doc::NodeId) -> figcraft_geom::Rect {
    s.doc().unwrap().world_bounds(id).unwrap()
}

#[test]
fn a_rotated_layer_goes_where_its_box_is_asked_to_be() {
    let mut s = Session::new();
    let frame = id_of(&s.execute("node.create", &json!({"type": "frame", "x": 100, "y": 100, "width": 400, "height": 400})).unwrap()["id"]).unwrap();
    let card = id_of(&s.execute("node.create", &json!({"type": "rectangle", "parent": frame, "width": 120, "height": 40})).unwrap()["id"]).unwrap();
    s.execute("node.set", &json!({"ids": [card], "props": {"rotation": 30}})).unwrap();

    s.execute("node.set", &json!({"ids": [card], "props": {"x": 20, "y": 30}, "anchor": "topLeft"})).unwrap();
    let b = shown_box(&s, card);
    assert!((b.x0 - 120.0).abs() < 0.01 && (b.y0 - 130.0).abs() < 0.01, "its box starts there, in the frame: {b:?}");

    s.execute("node.set", &json!({"ids": [card], "props": {"x": 200, "y": 200, "anchor": "center"}})).unwrap();
    let b = shown_box(&s, card);
    let c = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
    assert!((c.0 - 300.0).abs() < 0.01 && (c.1 - 300.0).abs() < 0.01, "its box is centred there: {b:?}");

    // Only the axis given moves.
    s.execute("node.set", &json!({"ids": [card], "props": {"x": 0}, "anchor": "topLeft"})).unwrap();
    let after = shown_box(&s, card);
    assert!((after.x0 - 100.0).abs() < 0.01 && (after.y0 - b.y0).abs() < 0.01, "{after:?}");

    assert!(s.execute("node.set", &json!({"ids": [card], "props": {"x": 0}, "anchor": "middle"})).is_err(), "an unknown anchor is refused");
}

#[test]
fn a_dry_run_batch_answers_without_changing_the_file() {
    let mut s = Session::new();
    let before = s.doc().unwrap().clone();
    let r = s
        .execute(
            "command.batch",
            &json!({"dryRun": true, "commands": [
                {"command": "node.create", "params": {"type": "frame", "name": "Try", "width": 10, "height": 10}},
                {"command": "edit.duplicate", "params": {"ids": [{"$step": 0}]}},
                {"command": "node.set", "params": {"ids": [{"$step": 1}], "name": "Copy"}}
            ]}),
        )
        .unwrap();
    assert_eq!(r["dryRun"], json!(true));
    let results = r["results"].as_array().unwrap();
    assert_eq!(results.len(), 3, "{r}");
    assert!(results[0]["id"].is_u64() && results[1]["ids"][0].is_u64(), "{r}");
    let doc = s.doc().unwrap();
    assert_eq!(doc.nodes().count(), before.nodes().count(), "nothing was made");
    assert!(s.execute("node.find", &json!({"name": "Try"})).unwrap()["total"] == json!(0), "not even the frame");
}
