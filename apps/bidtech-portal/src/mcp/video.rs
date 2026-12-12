//! `edit_video`: change a layer filled with a video in one call and one undo step: where it is,
//! its size or scale (about its centre), its turn, opacity and corners, how the video fills it, and
//! how the presented prototype plays it. Each part is an engine command (`node.set`,
//! `transform.scale`, `proto.videoPlayback`) in one `command.batch`, as a panel would change it.

use figcraft_engine::cmd::proto_video::video_fills;
use figcraft_engine::doc::NodeId;
use serde_json::{Map, Value, json};

use super::Worker;

/// The tool, as `tools/list` offers it.
pub(super) fn tool() -> Value {
    json!({
        "name": "edit_video",
        "title": "Edit video layer",
        "description": "Change a layer filled with a video (placed with place_asset after create_upload, or place_image_url): move it (x, y), size it (width, height) or scale it about its centre (scale: 2 doubles it), turn it (rotation, degrees, about its centre), its opacity (0 to 1), cornerRadius, name, visible, how the video fills it (mode: fill, fit, crop or tile) and how a presented prototype plays it (autoplay, loop, mute: saved with the file; FigCraft plays videos without sound). Everything given changes in one undo step. Answers with the layer's bounds and playback. Playing, pausing and moving through the video on the canvas is each viewer's own (the bar over a selected video layer), not part of the file.",
        "inputSchema": {"type": "object", "properties": {
            "id": {"type": "integer", "description": "the video layer"},
            "x": {"type": "number"}, "y": {"type": "number"},
            "width": {"type": "number"}, "height": {"type": "number"},
            "scale": {"type": "number", "description": "multiply its size, keeping its centre (instead of width and height)"},
            "rotation": {"type": "number", "description": "degrees, about its centre"},
            "opacity": {"type": "number"},
            "cornerRadius": {"type": "number"},
            "name": {"type": "string"},
            "visible": {"type": "boolean"},
            "mode": {"type": "string", "enum": ["fill", "fit", "crop", "tile"]},
            "autoplay": {"type": "boolean"},
            "loop": {"type": "boolean"},
            "mute": {"type": "boolean"},
            "opId": super::op_id_schema(),
        }, "required": ["id"], "additionalProperties": false},
        "annotations": {"title": "Edit video layer", "readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false},
    })
}

/// The layer properties `edit_video` passes to `node.set` as they are.
const PROPS: &[&str] = &["x", "y", "width", "height", "rotation", "opacity", "cornerRadius", "name", "visible"];

impl Worker {
    pub(super) fn edit_video(&mut self, args: &Value) -> Result<Value, String> {
        let id = args.get("id").and_then(Value::as_u64).ok_or("`id` must be the video layer")?;
        let scale = match args.get("scale") {
            None | Some(Value::Null) => None,
            Some(v) => Some(v.as_f64().filter(|k| k.is_finite() && *k > 0.0).ok_or("`scale` must be a number above 0")?),
        };
        if scale.is_some() && (args.get("width").is_some() || args.get("height").is_some()) {
            return Err("give `scale` or `width`/`height`, not both".into());
        }
        let mode = match args.get("mode").and_then(Value::as_str) {
            None => None,
            Some(m @ ("fill" | "fit" | "crop" | "tile")) => Some(m),
            Some(other) => return Err(format!("`mode` is fill, fit, crop or tile, not `{other}`")),
        };
        // Read the layer once: that it has a video, its centre, and its fills with the mode changed.
        let (centre, fills) = {
            let h = self.headless.borrow();
            let doc = h.session.doc().map_err(|e| e.to_string())?;
            let node = NodeId(id);
            let n = doc.node(node).ok_or("`id` isn't a layer of this file")?;
            let videos = video_fills(doc, node);
            if videos.is_empty() {
                return Err(format!("layer {id} has no video fill: place a video first (create_upload, then place_asset)"));
            }
            let b = doc.world_bounds(node).ok_or("the layer has no bounds")?;
            let fills = match mode {
                None => None,
                Some(m) => {
                    let mut all = serde_json::to_value(&n.fills).map_err(|e| e.to_string())?;
                    for k in &videos {
                        if let Some(p) = all.get_mut(*k).and_then(Value::as_object_mut) {
                            p.insert("scale_mode".into(), json!(m));
                        }
                    }
                    Some(all)
                }
            };
            ((b.x0 + b.width() / 2.0, b.y0 + b.height() / 2.0), fills)
        };
        let mut steps = Vec::new();
        if let Some(k) = scale {
            steps.push(json!({"command": "transform.scale", "params": {"ids": [id], "factor": k, "cx": centre.0, "cy": centre.1}}));
        }
        let mut props: Map<String, Value> =
            PROPS.iter().filter_map(|k| args.get(*k).filter(|v| !v.is_null()).map(|v| ((*k).to_string(), v.clone()))).collect();
        if let Some(f) = fills {
            props.insert("fills".into(), f);
        }
        if !props.is_empty() {
            steps.push(json!({"command": "node.set", "params": {"ids": [id], "props": props}}));
        }
        let playback: Map<String, Value> = ["autoplay", "loop", "mute"]
            .iter()
            .filter_map(|k| args.get(*k).filter(|v| v.is_boolean()).map(|v| ((*k).to_string(), v.clone())))
            .collect();
        if !playback.is_empty() {
            let mut p = playback;
            p.insert("ids".into(), json!([id]));
            steps.push(json!({"command": "proto.videoPlayback", "params": p}));
        }
        if steps.is_empty() {
            return Err("nothing to change: give at least one of x, y, width, height, scale, rotation, opacity, cornerRadius, name, visible, mode, autoplay, loop, mute".into());
        }
        self.exec("command.batch", &json!({"commands": steps, "label": "Edit video"}))?;
        let after = self.exec("proto.videoPlayback", &json!({"ids": [id]}))?;
        let h = self.headless.borrow();
        let doc = h.session.doc().map_err(|e| e.to_string())?;
        let b = doc.world_bounds(NodeId(id)).ok_or("the layer is gone")?;
        Ok(json!({
            "id": id,
            "bounds": {"x": b.x0, "y": b.y0, "width": b.width(), "height": b.height()},
            "playback": after,
        }))
    }
}
