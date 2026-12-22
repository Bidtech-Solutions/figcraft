//! The portal's tools for going back and checking work: snapshots the portal keeps
//! ([`crate::checkpoints`]), finding layers, and comparing a frame with a reference picture.

use std::sync::Arc;

use serde_json::{Value, json};

use super::{READ_ONLY_TOOLS, Worker, annotations, op_id_schema};
use crate::roles::Role;

/// Layers `find_nodes` describes in full (name, type, bounds); the rest only by id.
const FIND_DETAILS: usize = 200;

/// The id the restored snapshot has in the session's own history for a moment.
const RESTORING: &str = "portal-snapshot";

/// `tools/list` entries.
pub(super) fn tools() -> Vec<Value> {
    vec![
        json!({
            "name": "snapshot_save",
            "title": "Save snapshot",
            "description": "Keep the open file's design as it is now under a label, to come back to with snapshot_restore. Save one before a large change. The portal keeps the newest 50 per file.",
            "inputSchema": {"type": "object", "properties": {
                "label": {"type": "string", "description": "what the design is at this point, e.g. \"Before the header redesign\""},
                "opId": op_id_schema(),
            }, "required": ["label"], "additionalProperties": false},
            "annotations": annotations("Save snapshot", false, false),
        }),
        json!({
            "name": "snapshot_list",
            "title": "List snapshots",
            "description": "The open file's snapshots, oldest first: id, label, when (UTC) and size.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false},
            "annotations": annotations("List snapshots", true, true),
        }),
        json!({
            "name": "snapshot_restore",
            "title": "Restore snapshot",
            "description": "Put the open file's design back as snapshot `id` was (one undo step; comments stay). The design as it was is saved as a snapshot first, so nothing is lost.",
            "inputSchema": {"type": "object", "properties": {
                "id": {"type": "string", "description": "a snapshot id from snapshot_list"},
                "opId": op_id_schema(),
            }, "required": ["id"], "additionalProperties": false},
            "annotations": {"title": "Restore snapshot", "readOnlyHint": false, "destructiveHint": true, "idempotentHint": true, "openWorldHint": false},
        }),
        json!({
            "name": "find_nodes",
            "title": "Find layers",
            "description": "Find layers of the open file by name, type, text or main component (case-insensitive parts of them; type exact), on the current page, inside `root`, or inside one screen (`screen`: a top-level frame by id or name), at most `depth` levels down, or on every page (`allPages`). Returns each layer's id, name, path (\"Screen/Header/Title\": the same path works in place of an id in `ids`), type, bounds, parent, screen (the top-level frame it is on) and page when it is not the page shown (the first 200), and how many matched.",
            "inputSchema": {"type": "object", "properties": {
                "name": {"type": "string"},
                "type": {"type": "string", "description": "a layer type, e.g. FRAME, TEXT, INSTANCE"},
                "text": {"type": "string", "description": "text the layer shows"},
                "component": {"type": "string", "description": "the main component's name (instances)"},
                "root": {"type": "integer", "description": "look inside this layer only"},
                "screen": {"description": "instead of root: a top-level frame of the page shown, by id or name (exact, else the only one containing it)"},
                "depth": {"type": "integer", "description": "how many levels below the root or screen (1 = its direct children; default any)"},
                "limit": {"type": "integer", "description": "the most to return (default 100, at most 10000)"},
                "allPages": {"type": "boolean", "description": "search every page, the one shown first (not with root or screen); `pages` says how many matched on each"},
            }, "additionalProperties": false},
            "annotations": annotations("Find layers", true, true),
        }),
        json!({
            "name": "compare_reference",
            "title": "Compare with a reference picture",
            "description": "Compare a frame of the open file with a picture of how it should look (a screenshot of the built page, or a mock-up): the layers that differ in position, colour or content, largest first, and how much of the frame changed. Give the picture as `asset` (list_assets, or after create_upload), `url` (public https) or `data` (base64 PNG or JPEG).",
            "inputSchema": {"type": "object", "properties": {
                "id": {"type": "integer", "description": "the frame, component or instance to compare"},
                "asset": {"type": "string"},
                "url": {"type": "string"},
                "data": {"type": "string"},
                "density": {"type": "number", "description": "device pixels per CSS pixel of the picture (default: from the widths)"},
                "tolerance": {"type": "number", "description": "colour difference ignored, out of 255 (default 24)"},
            }, "required": ["id"], "additionalProperties": false},
            "annotations": annotations("Compare with a reference picture", true, true),
        }),
    ]
}

/// The tool names, for dispatch.
pub(super) const TOOLS: &[&str] = &["snapshot_save", "snapshot_list", "snapshot_restore", "find_nodes", "compare_reference"];

/// Whether `name` is one of these that never changes the design (no `saved`, no cursor).
pub(super) fn reads_only(name: &str) -> bool {
    READ_ONLY_TOOLS.contains(&name) || matches!(name, "snapshot_save" | "snapshot_list" | "find_nodes" | "compare_reference")
}

fn when(t: i64) -> String {
    chrono::DateTime::from_timestamp(t, 0).map(|d| d.format("%Y-%m-%d %H:%M:%S UTC").to_string()).unwrap_or_default()
}

impl Worker {
    pub(super) fn history_tool(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        match name {
            "snapshot_save" => self.snapshot_save(args),
            "snapshot_list" => self.snapshot_list(),
            "snapshot_restore" => self.snapshot_restore(args),
            "find_nodes" => self.find_nodes(args),
            "compare_reference" => self.compare_reference(args),
            other => Err(format!("unknown tool `{other}`")),
        }
    }

    /// The person's role on the open file now.
    fn file_role(&self) -> Result<(String, Role), String> {
        let file = self.file.clone().ok_or("Open a file first")?;
        let (role, _) = crate::browse::open_role(&self.app.db, self.user, &file)?.ok_or("you no longer have access to this file")?;
        Ok((file, role))
    }

    fn editable_file(&self) -> Result<String, String> {
        let (file, role) = self.file_role()?;
        if !role.can_edit() {
            return Err(format!("you can only view this file ({}): snapshots need editor access", role.id()));
        }
        Ok(file)
    }

    fn keep_snapshot(&self, file: &str, label: &str) -> Result<Value, String> {
        let doc = self.headless.borrow().session.doc().map_err(|e| e.to_string())?.clone();
        let row = crate::checkpoints::save(&self.app.db, self.app.blobs.as_ref(), self.user, file, label, &doc)?;
        self.app.db.audit(Some(self.user), "agent saved snapshot", file, &row.label)?;
        Ok(json!({"id": row.id, "label": row.label, "created": when(row.created), "bytes": row.bytes}))
    }

    fn snapshot_save(&mut self, args: &Value) -> Result<Value, String> {
        let file = self.editable_file()?;
        let label = args.get("label").and_then(Value::as_str).ok_or("`label` must say what the design is at this point")?;
        self.keep_snapshot(&file, label)
    }

    fn snapshot_list(&mut self) -> Result<Value, String> {
        let (file, _) = self.file_role()?;
        let rows: Vec<Value> = self
            .app
            .db
            .snapshots(&file)?
            .iter()
            .map(|r| json!({"id": r.id, "label": r.label, "created": when(r.created), "bytes": r.bytes}))
            .collect();
        Ok(json!({"snapshots": rows, "kept": crate::checkpoints::PER_FILE}))
    }

    fn snapshot_restore(&mut self, args: &Value) -> Result<Value, String> {
        let file = self.editable_file()?;
        let id = args.get("id").and_then(Value::as_str).ok_or("`id` must be a snapshot id from snapshot_list")?;
        let (row, doc) = crate::checkpoints::load(&self.app.db, self.app.blobs.as_ref(), &file, id)?.ok_or("no such snapshot in this file")?;
        let before = self.keep_snapshot(&file, &format!("Before restoring “{}”", row.label))?;
        // The engine restores a version of the session's own history (one undo step, sent to
        // everyone in the file as any change is): the snapshot goes in for a moment, and the
        // history is put back as it was after.
        let kept = {
            let mut h = self.headless.borrow_mut();
            let ds = h.session.ds_mut().map_err(|e| e.to_string())?;
            let kept = ds.versions.clone();
            ds.versions_mut().push(figcraft_format::Version::new(RESTORING, &row.label, "", u64::try_from(row.created).unwrap_or(0), Arc::new(doc)));
            kept
        };
        let restored = self.exec("version.restore", &json!({"id": RESTORING}));
        if let Ok(ds) = self.headless.borrow_mut().session.ds_mut() {
            *ds.versions_mut() = kept;
        }
        restored?;
        self.app.db.audit(Some(self.user), "agent restored snapshot", &file, &row.label)?;
        Ok(
            json!({"restored": {"id": row.id, "label": row.label, "created": when(row.created)}, "savedBefore": before, "undo": "undo puts the design back as it was before"}),
        )
    }

    fn find_nodes(&mut self, args: &Value) -> Result<Value, String> {
        let mut p = json!({});
        for key in ["name", "type", "text", "component", "root", "screen", "depth", "limit", "allPages"] {
            if let Some(v) = args.get(key).filter(|v| !v.is_null()) {
                p[key] = v.clone();
            }
        }
        let found = self.exec("node.find", &p)?;
        let ids: Vec<u64> = found.get("ids").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).collect()).unwrap_or_default();
        let h = self.headless.borrow();
        let doc = h.session.doc().map_err(|e| e.to_string())?;
        let shown = h.session.page().ok();
        let layers: Vec<Value> = ids
            .iter()
            .take(FIND_DETAILS)
            .map(|&id| {
                let n = figcraft_engine::doc::NodeId(id);
                let mut v = json!({"id": id});
                if let Some(node) = doc.node(n) {
                    v["name"] = json!(node.name);
                    v["path"] = json!(figcraft_engine::cmd::edit::resolve::layer_path(doc, n));
                    v["type"] = json!(node.kind.type_name());
                    if let Some(page) = doc.page_of(n).filter(|p| Some(*p) != shown).and_then(|p| doc.node(p)) {
                        v["page"] = json!({"id": page.id.0, "name": page.name});
                    }
                    if let Some(parent) = node.parent.and_then(|p| doc.node(p)) {
                        v["parent"] = json!({"id": parent.id.0, "name": parent.name});
                    }
                    // The screen: the ancestor just below the page (or the layer itself).
                    let chain: Vec<_> = std::iter::once(n).chain(doc.ancestors(n)).collect();
                    if let Some(screen) = chain.iter().rev().nth(1).and_then(|s| doc.node(*s)) {
                        v["screen"] = json!({"id": screen.id.0, "name": screen.name});
                    }
                }
                if let Some(b) = doc.world_bounds(n) {
                    v["bounds"] = json!({"x": b.x0, "y": b.y0, "width": b.width(), "height": b.height()});
                }
                v
            })
            .collect();
        let mut out = json!({"layers": layers, "total": found.get("total").cloned().unwrap_or(json!(ids.len()))});
        if ids.len() > FIND_DETAILS {
            out["moreIds"] = json!(ids[FIND_DETAILS..]);
        }
        for key in ["pages", "page"] {
            if let Some(v) = found.get(key) {
                out[key] = v.clone();
            }
        }
        Ok(out)
    }

    fn compare_reference(&mut self, args: &Value) -> Result<Value, String> {
        use base64::Engine as _;
        let id = args.get("id").and_then(Value::as_u64).ok_or("`id` must be the frame to compare")?;
        let bytes =
            match (args.get("asset").and_then(Value::as_str), args.get("url").and_then(Value::as_str), args.get("data").and_then(Value::as_str)) {
                (Some(asset), None, None) => {
                    let (a, _) = crate::assets::find(&self.app.db, self.user, asset)?.ok_or("no such asset, or you don't have access")?;
                    crate::assets::bytes(self.app.blobs.as_ref(), &a)?
                }
                (None, Some(url), None) => crate::fetch::picture(url)?,
                (None, None, Some(data)) => {
                    let data = data.split_once(',').map_or(data, |(_, b)| b);
                    base64::engine::general_purpose::STANDARD.decode(data.trim()).map_err(|e| format!("`data` isn't base64: {e}"))?
                }
                _ => return Err("give the reference picture as one of `asset`, `url` or `data`".into()),
            };
        let mut p = json!({"id": id, "data": base64::engine::general_purpose::STANDARD.encode(&bytes)});
        for key in ["density", "tolerance"] {
            if let Some(v) = args.get(key).filter(|v| !v.is_null()) {
                p[key] = v.clone();
            }
        }
        let app = self.app.clone();
        let Some(_turn) = app.mcp.render_turn() else {
            return Err("The server is busy rendering for other people: try again in a minute.".into());
        };
        self.exec("inspect.compare", &p)
    }
}
