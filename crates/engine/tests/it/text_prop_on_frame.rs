//! A text property set on a frame names the frame's text layers, so the caller can retry on one.

use figcraft_engine::Session;
use serde_json::json;

#[test]
fn a_text_property_on_a_frame_names_its_text_layers_ids() {
    let mut s = Session::new();
    let frame = s.execute("node.create", &json!({"type":"frame"})).unwrap()["id"].as_u64().unwrap();
    let text = s.execute("node.create", &json!({"type":"text", "parent": frame, "props":{"characters":"Masuk"}})).unwrap()["id"].as_u64().unwrap();
    let err = s.execute("node.set", &json!({"id": frame, "props":{"fontSize": 20}})).unwrap_err().to_string();
    assert!(err.contains(&text.to_string()) && err.contains("Masuk"), "{err}");
}
