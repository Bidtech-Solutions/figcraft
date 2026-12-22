//! Remote MCP: each MCP session (one agent, such as Claude, acting for one person under one OAuth
//! grant) gets its own worker thread with an engine session. The worker joins a file on the hub
//! with a ticket of that person, like an editor page, so the agent has exactly the person's access
//! and its edits show live to everyone in the file under "<agent> (<person>)".
//!
//! What an agent may do is narrower than the stdio MCP server: no files on this machine
//! ([`Roots::none`]), no other servers, no UI input, and only engine commands on the allowlist
//! ([`allowed`]), checked again for every step of a `command.batch`.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use figcraft_collab_net::Invite;
use figcraft_engine::Session;
use figcraft_engine::doc::NodeId;
use figcraft_engine::file_access::Roots;
use figcraft_mcp::{Backend, Headless, Server, ToolResult};
use serde_json::{Value, json};
use tokio::sync::oneshot;

use crate::browse;
use crate::roles::Role;

mod ask;
mod brief;
mod dom;
mod guide;
mod history;
mod place;
mod render;
mod share;
mod tidy;
mod video;
use crate::web::App;

/// MCP sessions per person, and in all.
/// A session nobody used for this long ends.
const IDLE: Duration = Duration::from_secs(30 * 60);
/// How long a worker's ticket to a file works (opening the file again makes a new one).
const TICKET_SECS: i64 = 12 * 3600;
/// How long a tool call waits for the server to confirm the agent's changes.
/// The most folders and files `list_files {search}` goes through and answers with.
const MAX_SEARCH_FOLDERS: usize = 500;
const MAX_SEARCH_FILES: usize = 200;
/// How long a call that changed the design waits for the server to confirm it before it answers
/// `saved: "pending"` (the changes keep going; later answers say when they are saved).
const SAVE_WAIT: Duration = Duration::from_secs(1);
/// How long joining a file may take.
const JOIN_WAIT: Duration = Duration::from_secs(30);
/// How long the engine's own reconnect gets before a call joins the file again.
const RECONNECT_WAIT: Duration = Duration::from_secs(10);
/// Renders (screenshots, exports) at once across every session: one agent's large render must not
/// slow everyone's editor, which shares the process.
const RENDERS_AT_ONCE: usize = 2;
/// How long a render waits for its turn.
const RENDER_WAIT: Duration = Duration::from_secs(60);
/// The largest side of a screenshot for an agent, in pixels: a model scales larger pictures down
/// before looking at them, so more pixels only cost time and transfer.
const SCREENSHOT_MAX: f64 = 1400.0;
/// Answers kept per session for `opId`, so a call retried after a lost answer isn't run twice.
const KEPT_ANSWERS: usize = 128;
/// The most public export links one session makes.
const PUBLIC_LINKS: usize = 100;
/// The longest `opId`.
const MAX_OP_ID: usize = 64;
/// Tools that only read: no `saved` status after them, no cursor.
const READ_ONLY_TOOLS: &[&str] = &[
    "list_commands",
    "inspect_document",
    "get_node",
    "design_context",
    "screenshot",
    "export",
    "export_assets",
    "wait_for_changes",
    "select",
    "list_assets",
    "export_link",
    "prototype_link",
];
/// Layers the cursor visits after one call.
const CURSOR_STOPS: usize = 12;
/// The cursor hides after resting this long.
const CURSOR_REST: Duration = Duration::from_secs(10);
/// How many steps the cursor takes from one stop to the next, and how far apart in time.
const GLIDE_STEPS: usize = 4;
const GLIDE_TICK: Duration = Duration::from_millis(50);

/// The points from `from` to `to` in `steps` steps, the last at `to`, easing in and out so the
/// cursor speeds up and slows down as a hand does.
fn glide(from: (f64, f64), to: (f64, f64), steps: usize) -> Vec<(f64, f64)> {
    (1..=steps.max(1))
        .map(|k| {
            let t = k as f64 / steps.max(1) as f64;
            let e = t * t * (3.0 - 2.0 * t);
            (from.0 + (to.0 - from.0) * e, from.1 + (to.1 - from.1) * e)
        })
        .collect()
}
/// The portal's tools that act on the open file.
const FILE_TOOLS: &[&str] = &[
    "place_svg",
    "place_icon",
    "place_asset",
    "place_image_url",
    "export_link",
    "edit_video",
    "share_link",
    "prototype_link",
    "design_brief",
    "ask_user",
    "brief_answers",
];
/// The largest SVG `place_svg` takes.
const MAX_SVG: usize = 2 * 1024 * 1024;
/// Tools that render, and so wait for a turn.
const RENDER_TOOLS: &[&str] = &["screenshot", "export", "export_assets"];

/// Engine command namespaces an agent may use: the design itself, not files, preferences,
/// windows, plugins, libraries or other servers.
const ALLOWED_PREFIXES: &[&str] = &[
    "align.",
    "arrange.",
    "board.",
    "bool.",
    "comment.",
    "component.",
    "design.",
    "distribute.",
    "edit.",
    "effect.",
    "export.",
    "fill.",
    "frame.",
    "grid.",
    "guide.",
    "image.",
    "inspect.",
    "instance.",
    "layers.",
    "layout.",
    "mockup.",
    "motion.",
    "node.",
    "object.",
    "page.",
    "paint.",
    "proto.",
    "section.",
    "select.",
    "selection.",
    "shape.",
    "stroke.",
    "style.",
    "text.",
    "transform.",
    "variable.",
    "vector.",
    "view.",
];
/// Commands outside those namespaces an agent may also use.
const ALLOWED_EXACT: &[&str] = &[
    "command.batch",
    "file.export",
    "file.exportAssets",
    "collab.peers",
    "collab.cursor",
    "collab.cursorChat",
    "version.list",
    "version.compare",
    "icons.search",
    "icons.insert",
];
/// Commands inside them an agent may not use.
const DENIED: &[&str] = &["image.editInPhotoCraft"];
/// How deep `command.batch` steps may nest.
const MAX_NESTING: usize = 8;

/// Whether an agent may run `cmd` with `params`: on the allowlist, and so is every step of a
/// batch, however nested.
pub fn allowed(cmd: &str, params: &Value) -> Result<(), String> {
    allowed_at(cmd, params, 0)
}

fn allowed_at(cmd: &str, params: &Value, depth: usize) -> Result<(), String> {
    if matches!(cmd, "file.save" | "file.saveAs") {
        return Err(format!(
            "`{cmd}` isn't needed here: changes save to the portal automatically, and every call that changes the design says whether the server has saved it (`saved`)"
        ));
    }
    let listed = ALLOWED_EXACT.contains(&cmd) || ALLOWED_PREFIXES.iter().any(|p| cmd.starts_with(p));
    if !listed || DENIED.contains(&cmd) {
        return Err(format!("`{cmd}` isn't available to agents on this portal"));
    }
    // The server's icon libraries may not be there (turned off, no internet): say so plainly.
    if cmd == "icons.search" || cmd == "icons.insert" {
        crate::icons::ready(params.get("library").and_then(Value::as_str))?;
    }
    if cmd == "command.batch" {
        if depth >= MAX_NESTING {
            return Err("batches nest too deep".into());
        }
        let steps = params.get("commands").and_then(Value::as_array).ok_or("`commands` must be an array")?;
        for s in steps {
            let c = s.get("command").and_then(Value::as_str).ok_or("each step needs a `command`")?;
            allowed_at(c, s.get("params").unwrap_or(&Value::Null), depth + 1)?;
        }
    }
    Ok(())
}

/// The stdio server's tools an agent may use here (no files on this machine, no UI input).
const ALLOWED_TOOLS: &[&str] = &[
    "list_commands",
    "run_command",
    "batch",
    "create_node",
    "set_properties",
    "inspect_document",
    "get_node",
    "design_context",
    "export_assets",
    "select",
    "export",
    "screenshot",
    "undo",
    "redo",
    "wait_for_changes",
];

/// The MCP annotations of a portal tool: clients such as Codex ask before tools that may change
/// something, so the reading ones say they only read.
fn annotations(title: &str, read_only: bool, idempotent: bool) -> Value {
    json!({"title": title, "readOnlyHint": read_only, "destructiveHint": false, "idempotentHint": idempotent, "openWorldHint": false})
}

/// The tools the portal answers itself.
fn portal_tools() -> Vec<Value> {
    vec![
        json!({
            "name": "ping",
            "title": "Check the connection",
            "description": "A quick check that the portal answers and this session is alive: the file it has open (none yet: open_file, or the next call opens the one this connection opened last) and whether your changes are saved. It costs nothing and changes nothing; use it after a long pause or an error about the connection.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false},
            "annotations": annotations("Check the connection", true, true),
        }),
        json!({
            "name": "list_files",
            "title": "List files",
            "description": "List the folders and design files you may open on the Bidtech portal: the top level, or inside `folder` (an id). Each has its id and your access (viewer, commenter, editor, owner). A file not at the top level may be in a folder: `search` finds it anywhere by name or id.",
            "inputSchema": {"type": "object", "properties": {
                "folder": {"type": "integer", "description": "a folder id from an earlier list_files"},
                "search": {"type": "string", "description": "find files anywhere you may open them by part of their name, or by id (with the folders they are in); a file of yours in the Trash is said to be there"},
            }, "additionalProperties": false},
            "annotations": annotations("List files", true, true),
        }),
        json!({
            "name": "create_file",
            "title": "Create file",
            "description": "Make a new, empty design file on the portal, at your top level or inside `folder` (you need editor access there). Returns its id; open it with open_file.",
            "inputSchema": {"type": "object", "properties": {"name": {"type": "string"}, "folder": {"type": "integer"}, "opId": op_id_schema()}, "required": ["name"], "additionalProperties": false},
            "annotations": annotations("Create file", false, false),
        }),
        json!({
            "name": "open_file",
            "title": "Open file",
            "description": "Open a design file from list_files by its id and join it live: every other tool then works on it, and people who have it open see your changes as you make them. Your access is the person's who connected you. What you copied stays on the clipboard: edit.paste in the next file brings it (copy main components with their instances).",
            "inputSchema": {"type": "object", "properties": {
                "file": {"type": "string", "description": "a file id from list_files or create_file"},
                "as": {"type": "string", "description": "a name for this session, when several of your agents work in the file at once (e.g. Builder-2): people see it on its cursor"},
            }, "required": ["file"], "additionalProperties": false},
            "annotations": annotations("Open file", true, true),
        }),
        json!({
            "name": "list_assets",
            "title": "List assets",
            "description": "List the pictures and videos kept on the portal for designs (logos, photos, clips; `mime` tells them apart): those of `folder`, or by default of the open file's folder (your own top-level ones when it has none). Place one with place_asset.",
            "inputSchema": {"type": "object", "properties": {"folder": {"type": "integer", "description": "a folder id from list_files"}}, "additionalProperties": false},
            "annotations": annotations("List assets", true, true),
        }),
        json!({
            "name": "create_upload",
            "title": "Create upload link",
            "description": "Make a link to upload one picture or video to the portal as an asset, when it is on the user's computer or in your sandbox. It works once, for 10 minutes. From a shell: `curl -T picture.png <url>` (or `curl -T clip.mp4 <url>`: MP4 or MOV with H.264 or HEVC video, WebM with VP9 or AV1; up to the portal's file size limit) answers with the asset's id; a person can open the link in a browser and pick the file. Then list_assets and place_asset; edit_video changes a placed video. With kind: \"snapshot\" it takes a page snapshot instead (dom_snapshot_script's JSON, up to 30 MB, too big to pass as an argument): `curl -T snapshot.json <url>` answers {\"snapshot\": id}; then import_dom {upload: id} (kept a day).",
            "inputSchema": {"type": "object", "properties": {
                "kind": {"type": "string", "enum": ["picture", "snapshot"], "description": "what the link takes (default picture)"},
                "folder": {"type": "integer", "description": "where the asset goes (default the open file's folder)"},
                "name": {"type": "string", "description": "the asset's name (default the uploaded file's)"},
                "opId": op_id_schema(),
            }, "additionalProperties": false},
            "annotations": annotations("Create upload link", false, false),
        }),
        json!({
            "name": "install_font",
            "title": "Add font to the library",
            "description": "Add a font file (TTF, OTF, TTC or OTC) to the organisation's font library, so every editor, agent and picture uses it. Only when the person who connected you is a portal administrator, and only with a font whose licence allows it: set `licenceConfirmed` only after the person has said so. Give the file by `url` (public https) or `data` (base64).",
            "inputSchema": {"type": "object", "properties": {
                "url": {"type": "string", "description": "a public https:// address of the font file"},
                "data": {"type": "string", "description": "the font file as base64"},
                "fileName": {"type": "string"},
                "licenceConfirmed": {"type": "boolean", "description": "the person confirmed the font's licence lets the organisation use it on this server"},
                "opId": op_id_schema(),
            }, "required": ["licenceConfirmed"], "additionalProperties": false},
            "annotations": {"title": "Add font to the library", "readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": true},
        }),
    ]
}

/// The portal's tools on the open file, as `tools/list` offers them.
fn file_tools() -> Vec<Value> {
    let placing = |extra: Value| {
        let mut p = json!({
            "parent": {"type": "integer", "description": "the frame to put it in (default the page)"},
            "x": {"type": "number"}, "y": {"type": "number"},
            "width": {"type": "number"}, "height": {"type": "number", "description": "leave out to keep the picture's proportion"},
            "mode": {"type": "string", "enum": ["fill", "fit", "crop", "tile"]},
            "target": {"type": "integer", "description": "an existing layer to give the picture as its fill, instead of a new layer: it replaces the layer's picture fills (its colour and gradient fills stay)"},
            "append": {"type": "boolean", "description": "with target: add the picture over its fills instead of replacing its pictures"},
            "name": {"type": "string"},
            "opId": op_id_schema(),
        });
        if let (Some(p), Value::Object(e)) = (p.as_object_mut(), extra) {
            p.extend(e);
        }
        p
    };
    let mut tools = vec![
        json!({
            "name": "export_link",
            "title": "Export as a download link",
            "description": "Render layers of the open file (PNG, JPG, WebP, SVG or PDF) and keep the result on the portal for a day: returns a link for the person who connected you to download it (signed in, while they may open the file). Use it to hand over finished pictures instead of export, which sends the picture back to you. With public: true the link works for anyone who has it, without signing in, for 24 hours (to put the picture in Google Docs or Slides, a chat or another tool that fetches it): treat that link as public, and make one only when the picture may be seen by others.",
            "inputSchema": {"type": "object", "properties": {
                "ids": {"type": "array", "items": {"type": "integer"}, "description": "the layers (default the selection, else the page)"},
                "format": {"type": "string", "enum": ["png", "jpg", "webp", "svg", "pdf"]},
                "scale": {"type": "number"},
                "size": {"type": "string", "description": "e.g. 2x, 1200w, 800h"},
                "quality": {"type": "number", "description": "JPG and WebP, 0 to 100"},
                "public": {"type": "boolean", "description": "a link anyone who has it may open for 24 hours, without signing in (default false: only the person, signed in)"},
            }, "additionalProperties": false},
            "annotations": annotations("Export as a download link", true, false),
        }),
        json!({
            "name": "place_asset",
            "title": "Place asset",
            "description": "Place a picture or video from list_assets in the open file: a layer with it as its fill (SVG becomes vector layers; a video shows its first frame and plays in the presented prototype and on the canvas). Returns the layer's id and bounds; edit_video changes a video layer.",
            "inputSchema": {"type": "object", "properties": placing(json!({"asset": {"type": "string", "description": "an asset id from list_assets"}})), "required": ["asset"], "additionalProperties": false},
            "annotations": annotations("Place asset", false, false),
        }),
        json!({
            "name": "place_image_url",
            "title": "Place picture from address",
            "description": "Fetch a picture from a public https address (PNG, JPEG, WebP, GIF or SVG, at most 20 MB) and place it in the open file. With `save: true` it is also kept as an asset. Several at once: `items` (at most 50, each with the same fields), fetched at the same time and placed in one undo step; the answer lists `placed` and `failed`.",
            "inputSchema": {"type": "object", "properties": placing(json!({
                "url": {"type": "string", "description": "an https:// address on the public internet"},
                "save": {"type": "boolean", "description": "also keep it as an asset in the open file's folder"},
                "items": {"type": "array", "items": {"type": "object"}, "description": "instead of one: a list of {url, parent?, x?, y?, width?, height?, mode?, target?, append?, name?, save?}"},
            })), "additionalProperties": false},
            "annotations": {"title": "Place picture from address", "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": true},
        }),
        json!({
        "name": "place_svg",
        "title": "Place SVG",
        "description": "Place SVG markup (a logo, an icon) in the open file as editable vector layers, one undo step. Returns the new layer's id and bounds. Pass `width` to scale it (kept in proportion). Many at once: `items` (at most 200, each {svg, parent?, x?, y?, width?, name?}), all in one undo step and one call. For icons, place_icon needs no markup.",
        "inputSchema": {"type": "object", "properties": {
            "items": {"type": "array", "items": {"type": "object"}, "description": "instead of one: a list of {svg, parent?, x?, y?, width?, name?}"},
            "svg": {"type": "string", "description": "the SVG markup, at most 2 MB"},
            "parent": {"type": "integer", "description": "the frame to put it in (default the page)"},
            "x": {"type": "number"}, "y": {"type": "number"},
            "width": {"type": "number", "description": "scale to this width"},
            "name": {"type": "string"},
            "opId": op_id_schema(),
        }, "additionalProperties": false},
        "annotations": annotations("Place SVG", false, false),
        }),
        json!({
        "name": "place_icon",
        "title": "Place icon",
        "description": "Place an icon from the server's icon libraries (Phosphor Icons, the default, and Bootstrap Icons; find names with run_command icons.search {query}) as editable vector layers, `size` px, in `color`, inside `parent` at x, y. Many at once: `items` (at most 200, each with the same fields), one undo step. In your own batch: icons.insert with `as`, then node.reparent into the frame. When the libraries aren't on the server the answer says so: use place_svg then. Give `color` here: it colours every layer of the icon (fills and strokes); a fill set on the icon's frame afterwards does not reach them. To recolour an icon already placed: run_command selection.colors {ids: [icon]} lists its colours with their targets, then selection.setPaint {targets, paint} changes them.",
        "inputSchema": {"type": "object", "properties": {
            "items": {"type": "array", "items": {"type": "object"}, "description": "instead of one: a list of {name, library?, variant?, size?, color?, parent?, x?, y?}"},
            "name": {"type": "string", "description": "the icon's name, e.g. house, bell, magnifying-glass"},
            "library": {"type": "string", "enum": ["phosphor", "bootstrap"], "description": "default phosphor"},
            "variant": {"type": "string", "description": "phosphor: regular, thin, light, bold, fill, duotone; bootstrap: regular, fill"},
            "size": {"type": "number", "description": "px (default 24)"},
            "color": {"type": "string", "description": "#RRGGBB or a CSS name (default black): every layer of the icon"},
            "parent": {"type": "integer", "description": "the frame to put it in (default the page)"},
            "x": {"type": "number"}, "y": {"type": "number"},
            "opId": op_id_schema(),
        }, "additionalProperties": false},
        "annotations": annotations("Place icon", false, false),
        }),
        video::tool(),
    ];
    tools.extend(share::tools());
    tools
}

/// The layers a call worked on, in order: those in its result first (the layers it made, top level
/// first), then those its arguments name. At most [`CURSOR_STOPS`] times two, unchecked.
fn touched(args: &Value, result: Option<&Value>) -> Vec<u64> {
    let mut out: Vec<u64> = Vec::new();
    let mut add = |v: &Value| {
        if let Some(id) = v.as_u64().filter(|id| *id > 0)
            && !out.contains(&id)
        {
            out.push(id);
        }
    };
    // Breadth first, so a frame comes before what is inside it.
    let mut queue: VecDeque<&Value> = result.into_iter().collect();
    while let Some(v) = queue.pop_front() {
        match v {
            Value::Object(o) => {
                if let Some(id) = o.get("id") {
                    add(id);
                }
                o.get("ids").and_then(Value::as_array).into_iter().flatten().for_each(&mut add);
                queue.extend(o.iter().filter(|(k, _)| *k != "id" && *k != "ids").map(|(_, v)| v));
            }
            Value::Array(a) => queue.extend(a.iter()),
            _ => {}
        }
    }
    for key in ["id", "target", "parent"] {
        if let Some(v) = args.get(key) {
            add(v);
        }
    }
    args.get("ids").and_then(Value::as_array).into_iter().flatten().for_each(&mut add);
    out.truncate(CURSOR_STOPS * 2);
    out
}

/// The most layers a change's answer names ([`Worker::changed_layers`]).
const CHANGED_LISTED: usize = 12;

fn num_arg(args: &Value, key: &str) -> f64 {
    args.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

/// The portal gives agents no folder to write to: a tool that tried says where the file goes instead.
fn no_folders_here(mut r: Value) -> Value {
    let Some(content) = r.pointer_mut("/result/content").and_then(Value::as_array_mut) else { return r };
    let refused = content.iter().any(|c| c["text"].as_str().is_some_and(|t| t.contains("no folder may be written")));
    if refused {
        content.push(json!({"type": "text", "text": "On the portal nothing is written to a folder: call export for the picture in the answer, or export_link for a download link to give the person (export_assets with dryRun lists what to export)."}));
    }
    r
}

fn op_id_schema() -> Value {
    json!({"type": "string", "maxLength": MAX_OP_ID, "description": "Any unique text for this change. Call again with the same opId after a lost answer: if the first call ran, its answer comes back and nothing runs twice."})
}

/// `tools/list` as agents here see it: the offered tools, with `opId` on those that change the
/// design and `document` described as the portal takes it.
/// Where a tool takes a layer id (`ids`, `id`, `parent`, `root`), it also takes the layer's name
/// or path ([`Worker::resolve_selectors`]): say so in its schema, so a client lets a string through.
fn names_layers(t: &mut Value) {
    let name = t.get("name").and_then(Value::as_str).unwrap_or("");
    if matches!(name, "snapshot_restore" | "ask_user" | "brief_answers" | "list_commands") {
        return;
    }
    let Some(props) = t.pointer_mut("/inputSchema/properties").and_then(Value::as_object_mut) else { return };
    const ALSO: &str =
        " A layer can also be named: \"Title\" (its whole name, when one layer has it) or a path from the screen down, \"Home/Header/Title\".";
    for key in ["ids", "id", "parent", "root"] {
        let Some(p) = props.get_mut(key) else { continue };
        let slot = if key == "ids" { p.get_mut("items") } else { Some(&mut *p) };
        let Some(slot) = slot.filter(|s| s.get("type") == Some(&json!("integer"))) else { continue };
        slot["type"] = json!(["integer", "string"]);
        let said = p.get("description").and_then(Value::as_str).unwrap_or("").to_string();
        p["description"] = json!(format!("{said}{ALSO}").trim().to_string());
    }
}

fn adjust_tool(t: &mut Value) {
    let name = t.get("name").and_then(Value::as_str).unwrap_or("").to_string();
    let Some(props) = t.pointer_mut("/inputSchema/properties").and_then(Value::as_object_mut) else { return };
    if let Some(d) = props.get_mut("document") {
        d["description"] = json!("Leave out: you work on the file you opened. Its id or figcraft://file/<id> also works.");
    }
    if !READ_ONLY_TOOLS.contains(&name.as_str()) {
        props.insert("opId".into(), op_id_schema());
    }
    if name == "screenshot" {
        props.insert(
            "transparent".into(),
            json!({"type": "boolean", "description": "true: transparent parts stay transparent (a PNG with alpha, to use as an asset). By default they are drawn over a light checkerboard so you can see them. For a picture to put in a document, export (format png) is the way: it keeps transparency and can give a download link."}),
        );
    }
    if name == "screenshot"
        && let Some(m) = props.get_mut("maxSize")
    {
        m["description"] = json!(format!("Largest side in pixels (default and most {SCREENSHOT_MAX})"));
    }
    // Examples in the description: what a model copies from.
    let example = match name.as_str() {
        "batch" => Some(BATCH_EXAMPLE),
        "set_properties" => Some(
            r#" Example: {"ids": [12], "props": {"layout": "horizontal", "gap": 16, "padding": [12, 24, 12, 24], "crossAlign": "center", "sizingH": "hug"}}. Rotation turns about the layer's centre; to resize in place set width and height (transform.scale moves what it scales; run_command transform.scale {ids, factor} keeps the top-left). x and y are a rotated layer's own turned top-left: add "anchor": "topLeft" or "center" to props to place the box it shows instead."#,
        ),
        "run_command" => Some(
            r#" Prototype example: {"command": "proto.interaction.add", "params": {"id": <button>, "trigger": {"type": "onClick"}, "action": {"type": "navigate", "dest": <frame>}, "transition": {"type": "smartAnimate"}, "durationMs": 300}}; more in the resource bidtech://guide/prototyping."#,
        ),
        _ => None,
    };
    if let (Some(e), Some(d)) = (example, t.get_mut("description")) {
        *d = json!(format!("{}{e}", d.as_str().unwrap_or("")));
    }
    // New designs start from the brief.
    if (name == "batch" || name == "create_node")
        && let Some(d) = t.get_mut("description")
    {
        *d = json!(format!("{} {}", d.as_str().unwrap_or(""), brief::FIRST));
    }
}

/// The `batch` example shown to agents: a structured section in one undo step, a step's id used by
/// later ones.
const BATCH_EXAMPLE: &str = r##" Example, a section with structure in one undo step: {"commands": [{"command": "node.create", "as": "s", "params": {"type": "frame", "name": "Features", "width": 1440, "height": 600, "props": {"layout": "vertical", "padding": 96, "gap": 32, "fill": "#F8FAFC"}}}, {"command": "node.create", "params": {"type": "text", "text": "Why us", "parent": {"$ref": "s"}, "props": {"fontSize": 40, "fontWeight": 800}}}, {"command": "node.create", "as": "g", "params": {"type": "frame", "name": "Cards", "parent": {"$ref": "s"}, "props": {"layout": "grid", "columnTracks": ["1fr", "1fr", "1fr"], "columnGap": 24, "sizingH": "fill"}}}, {"command": "icons.insert", "as": "i", "params": {"library": "phosphor", "name": "lightning", "size": 24}}, {"command": "node.reparent", "params": {"ids": [{"$ref": "i"}], "parent": {"$ref": "g"}}}]}. {"$ref": "name"} is the id a step made; {"$ref": "name", "field": "ids/0"} reads another field."##;

const INSTRUCTIONS: &str = "This is the Bidtech FigCraft portal. Files live on the portal, not on this computer: \
call list_files, then open_file with a file's id (or create_file) before using the other tools. You act with the access of \
the person who connected you; people in the file see your edits live. Paths on disk, other servers and UI input are not \
available.\n\
- Moving and turning: rotation turns a layer about its centre, so its x and y then describe the turned box. \
transform.scale scales about the centre of what it scales, which moves the layers: to make one layer larger or \
smaller where it is, set its width and height instead (place_svg and place_icon take a size).
- Several agents at once (sub-agents): each is its own session (open_file {as: Agent B — Footer}); the lead makes the \
skeleton, gives each agent one frame to work inside only, a checked reference picture and the fonts to use, and at the end \
checks the joins and removes strays. Recipe: resource bidtech://guide/sub-agents, or the prompt parallel_agents.
- Prototypes: interactions on the layer people click (run_command proto.interaction.add {id, trigger: {type: onClick}, \
action: {type: navigate, dest: <frame>}, transition: {type: smartAnimate}}), overlays, back, variables with conditional \
actions, then proto.flow.add and proto.link for a link to present it; many links by name in one call with proto.wire {rules: [{from: {name|text, screen?}, to: <screen name>}]}. Recipe: resource \
bidtech://guide/prototyping, or the prompt prototype_login.
- Guides and task templates: resources/list has the portal's guides (bidtech://guide/workflow, sub-agents, prototyping, \
import-web-page, pictures-and-icons, sharing, design-brief, design-system); prompts/list has ready tasks (build_page_from_url, parallel_agents, \
prototype_login, tidy_imported_page, share_prototype, design_from_brief, and FigCraft's own).
- Staying in the file: if the connection to it ends while you think, your next call joins it again first and its answer says `rejoined`; open_file again only when a call says joining failed.
- Saving: changes save to the portal automatically. A call that changes the design ends with `{\"saved\": true}` when the \
server has them within a second; `saved: \"pending\"` means they are on their way in order while you carry on (don't wait \
or redo them): a later answer, of any tool, says when they are saved, or `saved: \"failed\"` with why if some never got \
there.\n\
- Retrying: give a call that changes the design an `opId` (any unique text). If the answer is lost (a dropped connection, \
a gateway error), call again with the same `opId`: when the first call already ran, you get its answer and nothing runs \
twice.\n\
- `document`: a session works on one file at a time. Leave `document` out to use the file you opened; pass a file's \
id or its link figcraft://file/<id> and a call opens that file first if it isn't the open one (with your access). \
A new session that hasn't opened a file works on the file this connection opened last; its answer says `opened`.\n\
- Pictures for yourself: screenshot is capped at 1400 pixels on its longest side. For a frame full of photos, \
export with {\"format\": \"jpg\", \"quality\": 80} is much smaller. Render one section at a time on long pages.\n\
- Pictures for the design: from a public address, place_image_url. From the user's computer or your sandbox, \
create_upload, then upload to the link (`curl -T file <url>`, or the user opens it), then place_asset; pictures already \
on the portal: list_assets and place_asset. SVG markup: place_svg. Icons: place_icon (names from run_command \
icons.search {query}), no markup to write. Base64 in image.place only for small icons. A sandbox that blocks the \
network needs the portal's address allowed.
- Speed: the calls of one session run one after another, so don't send many small calls at once; put the work in one \
call: batch (SVG inside it with edit.pasteReplace, icons with icons.insert then node.reparent), or the items of \
place_svg, place_icon and place_image_url (one undo step each; place_image_url fetches its pictures at the same \
time). For work truly side by side, open more sessions, each with its own name (open_file {as}).
- Handing over finished pictures or PDFs: export_link gives the person a download link (export sends the picture to you instead). For a picture another tool fetches (Google Docs or Slides, a chat), export_link {public: true}: anyone with that link can open it for 24 hours, so only for pictures that may be seen.
- Videos: create_upload, `curl -T clip.mp4 <url>`, place_asset; then edit_video {id, x, y, scale, rotation, opacity, cornerRadius, mode, autoplay, loop} changes it in one undo step.
- New designs: for any new design request (a screen, a page, an app), call design_brief first and follow bidtech://guide/design-brief, without being asked to. Gather what the design needs in the person's language: ask first (your own question form if you have one, else ask_user), with 3-4 concrete options and room for their own answer; when they refuse or say skip, decide yourself (autopilot) and mark it assumed; when they gave a detailed spec, ask only for what is missing and invent nothing (systematic). Make the design system before the screens (run_command design.system with a spec from the brief, then design.components: the page \"00 · Design System\" with colour, size and text variables, styles, guidelines and base components), tie every screen to it, then check (design.audit, proto.check) and review each page's cases, saving each step in the brief until its next.step is done; summarise what they said, chose and what you assumed. A file that already has a design system, or an older \"Design System\" frame: bidtech://guide/design-system.
- Sharing (editors and owners): share_link reads the file's one share link; owners set it with {\"access\": \"viewer\"|\"commenter\"|\"editor\"|\"off\"}; people without an account join through it as guests named after an Indonesian dish. prototype_link {page, view: fill|fit|device, device} gives a page's public prototype link, which anyone opens without signing in. Recipe: resource bidtech://guide/sharing, or the prompt share_prototype.
- Before a large change, snapshot_save; snapshot_restore puts the design back (snapshot_list shows them). find_nodes finds layers by name, type or text; compare_reference checks a frame against a screenshot or mock-up.
- Large frames or long pages: render_start, keep working, then render_result (the connection never waits on the render). measure_text tells how large text sets with the server's fonts before you size a box for it.
- Build with structure, as the web lays out a page, not by placing each layer at x/y: from the outside in, every container a frame with auto layout (layout: vertical or horizontal, gap, padding, mainAlign, crossAlign) or a grid (layout: grid, columnTracks such as [\"1fr\",\"1fr\",\"1fr\"], columnGap, rowGap; an item's gridColumnSpan); its layers then take sizingH/sizingV fill (share the room, like flex: 1) or hug (as large as what is inside). x/y only for layers on top of a layout (absolute: true). Spacing from one scale (multiples of 4 or 8: 8, 16, 24, 32), the same in every copy; anything that repeats (cards, list rows, buttons) a component with instances. A layout grid of columns (grid.add) is a guide only: it doesn't place anything.
- A web page as a design: run dom_snapshot_script's script in a browser you control, then import_dom with what it returns (the server can't load pages itself). Flex and grid elements come in as auto layout and grids; tidy_structure then makes repeated frames components and adds auto layout or grids to what was drawn freehand (try dryRun first; spacingScale: 8 rounds the spacing), and run_command design.tokenize {ids} turns the colours the screens repeat into colour variables they are bound to, so one variable.set recolours them all.";

/// The engine behind an agent, with only what [`allowed`] lets through.
struct Guard {
    inner: Rc<RefCell<Headless>>,
}

impl Backend for Guard {
    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        match method {
            "engine.execute" => {
                let cmd = params.get("command").and_then(Value::as_str).unwrap_or("");
                allowed(cmd, params.get("params").unwrap_or(&Value::Null))?;
                self.inner.borrow_mut().call(method, params)
            }
            "engine.commands" => {
                let all = self.inner.borrow_mut().call(method, params)?;
                let kept: Vec<Value> = all
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter(|c| c.get("id").and_then(Value::as_str).is_some_and(|id| allowed(id, &json!({"commands": []})).is_ok()))
                            .cloned()
                            .collect()
                    })
                    .unwrap_or_default();
                Ok(Value::Array(kept))
            }
            "document.inspect" | "node.get" | "ui.render" | "ui.screenshot" | "events.poll" => self.inner.borrow_mut().call(method, params),
            other => Err(format!("`{other}` isn't available to agents on this portal")),
        }
    }

    fn render_png_unclipped(&mut self, ids: &[u64], scale: f64) -> Result<Vec<u8>, String> {
        self.inner.borrow_mut().render_png_unclipped(ids, scale)
    }

    fn has_ui(&self) -> bool {
        false
    }

    fn describe(&self) -> String {
        "the Bidtech portal".into()
    }

    fn agent_folders(&mut self) -> Result<Value, String> {
        Err("files on this computer aren't available to agents on this portal".into())
    }
}

/// One worker's state, on its own thread.
struct Worker {
    app: Arc<App>,
    user: i64,
    grant: i64,
    agent: String,
    headless: Rc<RefCell<Headless>>,
    server: Server,
    /// The file joined, if any.
    file: Option<String>,
    /// Answers to calls that carried an `opId`, newest last.
    answers: VecDeque<(String, Value)>,
    /// A short name for the logs (the start of the session id).
    tag: String,
    /// Where the agent's cursor goes next (page points, the first with a label), one step at a time
    /// while the worker waits, so people watching see what it worked on.
    cursor: VecDeque<(f64, f64, Option<String>)>,
    /// When the cursor last moved; it hides after [`CURSOR_REST`] without moving.
    cursor_moved: Option<Instant>,
    /// Where the cursor is shown now, if it is.
    cursor_at: Option<(f64, f64)>,
    /// The points left on its way to the next stop, one per [`GLIDE_TICK`].
    glide: VecDeque<(f64, f64)>,
    /// Renders started with `render_start`, by job id.
    renders: render::Jobs,
    /// A session of its own for `measure_text`, outside the file.
    measurer: Option<Session>,
    /// The current call joined the file again first (its answer says so).
    rejoined: bool,
    /// The file the current call opened itself (its answer says so).
    opened: Option<String>,
    /// This session's own name (`open_file {as}`), before the app's.
    label: Option<String>,
    /// Changes not yet confirmed by the server when the last answer was given: the next answer
    /// says where they got.
    unsaved: bool,
    /// Why changes were lost (a connection that ended before the server had them), for the next
    /// answer.
    lost: Option<String>,
    /// The current call's answer says where the changes stand already.
    status_given: bool,
    /// The session's id, which a client's answers to the server's own requests name.
    sid: String,
    /// What the client said it can do when it started the session.
    caps: ask::Caps,
    /// While a tool call is answered as a stream: where requests to the client go (elicitation).
    outgoing: Option<tokio::sync::mpsc::UnboundedSender<Value>>,
    /// The server's own requests to the client so far, for their ids.
    asked_client: u64,
    /// Files whose first build in this session was already reminded of the brief.
    brief_hinted: std::collections::HashSet<String>,
    /// Public export links this session made ([`PUBLIC_LINKS`] at most).
    public_links: usize,
}

/// Takes a worker's session off the open ones when its thread ends, however it ends.
/// Removes session `.1` from the open ones when its worker ends: only its own entry (serial `.2`),
/// not a session started again under the same id meanwhile.
struct Gone(Arc<App>, String, u64);

impl Drop for Gone {
    fn drop(&mut self) {
        let mut open = self.0.mcp.open();
        if open.get(&self.1).is_some_and(|h| h.serial == self.2) {
            open.remove(&self.1);
        }
    }
}

/// A serial per session started, so a worker that ends tells its entry from a later one of the
/// same id.
static SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// What a caught panic said (at most 200 characters), for the log and the agent.
fn panic_text(p: &(dyn std::any::Any + Send)) -> String {
    let s = p.downcast_ref::<&str>().map(|s| (*s).to_string()).or_else(|| p.downcast_ref::<String>().cloned());
    s.unwrap_or_else(|| "no message".into()).chars().take(200).collect()
}

/// Take `opId` off a tool's arguments: the engine's tools don't know it.
fn take_op_id(args: &mut Value) -> Result<Option<String>, String> {
    let Some(v) = args.as_object_mut().and_then(|o| o.remove("opId")) else { return Ok(None) };
    match v {
        Value::Null => Ok(None),
        Value::String(s) if !s.trim().is_empty() && s.len() <= MAX_OP_ID => Ok(Some(s)),
        _ => Err(format!("`opId` must be text of 1 to {MAX_OP_ID} characters")),
    }
}

/// Whether a `document` argument names the file the worker has open: the portal file id `file`,
/// its link `figcraft://file/<file>`, or the engine's id `uid` for it (a number, or its link).
fn names_open_file(document: &Value, file: Option<&str>, uid: Option<u64>) -> bool {
    match document {
        Value::Null => true,
        Value::Number(n) => n.as_u64().is_some_and(|n| Some(n) == uid),
        Value::String(s) => {
            let t = s.trim();
            let t = t.strip_prefix(Session::FILE_LINK_PREFIX).unwrap_or(t);
            Some(t) == file || (uid.is_some() && t.parse::<u64>().ok() == uid)
        }
        _ => false,
    }
}

fn tool_error(id: &Value, text: impl Into<String>) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": ToolResult::error(text).to_value()})
}

fn tool_json(id: &Value, v: &Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": ToolResult::json(v).to_value()})
}

impl Worker {
    fn new(app: Arc<App>, user: i64, grant: i64, session: &str) -> Worker {
        let headless = Rc::new(RefCell::new(Headless::with_session(Session::new())));
        let server = Server::new(Box::new(Guard { inner: headless.clone() })).with_roots(Some(Roots::none()));
        let tag = session.chars().take(6).collect();
        Worker {
            app,
            user,
            grant,
            agent: "Claude".into(),
            headless,
            server,
            file: None,
            answers: VecDeque::new(),
            tag,
            cursor: VecDeque::new(),
            cursor_moved: None,
            cursor_at: None,
            glide: VecDeque::new(),
            renders: render::Jobs::new(),
            measurer: None,
            rejoined: false,
            opened: None,
            label: None,
            unsaved: false,
            lost: None,
            status_given: false,
            sid: session.to_string(),
            caps: ask::Caps::default(),
            outgoing: None,
            asked_client: 0,
            brief_hinted: Default::default(),
            public_links: 0,
        }
    }

    fn handle(&mut self, msg: Value) -> Option<Value> {
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("").to_string();
        let id = msg.get("id").cloned().unwrap_or(Value::Null);
        match method.as_str() {
            "initialize" => {
                let info = msg.pointer("/params/clientInfo");
                let name = |k: &str| info.and_then(|i| i.get(k)).and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty());
                if let Some(n) = name("title").or_else(|| name("name")) {
                    self.agent = n.chars().take(40).collect();
                }
                self.caps = ask::Caps::of(msg.pointer("/params/capabilities"));
                log::info!("mcp {}: a session for {} (connection {})", self.tag, self.agent, self.grant);
                let mut r = self.server.handle(msg)?;
                if let Some(i) = r.pointer_mut("/result/instructions") {
                    *i = json!(format!("{INSTRUCTIONS}\n\n{}", i.as_str().unwrap_or("")));
                }
                Some(r)
            }
            "tools/list" => {
                let mut r = self.server.handle(msg)?;
                if let Some(Value::Array(tools)) = r.pointer_mut("/result/tools") {
                    tools.retain(|t| t.get("name").and_then(Value::as_str).is_some_and(|n| ALLOWED_TOOLS.contains(&n)));
                    tools.iter_mut().for_each(adjust_tool);
                    tools.extend(portal_tools());
                    tools.extend(file_tools());
                    tools.extend(history::tools());
                    tools.extend(render::tools());
                    tools.extend(dom::tools());
                    tools.extend(tidy::tools());
                    tools.extend(brief::tools());
                    tools.extend(ask::tools(&self.caps));
                    tools.iter_mut().for_each(names_layers);
                }
                Some(r)
            }
            "tools/call" => Some(self.tool(&id, msg)),
            // The portal's guides and task templates beside FigCraft's own.
            "resources/list" => {
                let mut r = self.server.handle(msg)?;
                if let Some(Value::Array(list)) = r.pointer_mut("/result/resources") {
                    list.extend(guide::resources());
                    list.extend(ask::resources(&self.caps));
                }
                Some(r)
            }
            "resources/read" if msg.pointer("/params/uri").and_then(Value::as_str) == Some(ask::FORM) => {
                Some(json!({"jsonrpc": "2.0", "id": id, "result": ask::form_resource()}))
            }
            "resources/read" if msg.pointer("/params/uri").and_then(Value::as_str).is_some_and(|u| u.starts_with(guide::GUIDE_PREFIX)) => {
                let uri = msg.pointer("/params/uri").and_then(Value::as_str).unwrap_or("");
                Some(match guide::read(uri) {
                    Some(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
                    None => json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32002, "message": format!("resource not found: {uri}")}}),
                })
            }
            "prompts/list" => {
                let mut r = self.server.handle(msg)?;
                if let Some(Value::Array(list)) = r.pointer_mut("/result/prompts") {
                    let ours = guide::prompts();
                    list.retain(|p| !ours.iter().any(|o| o["name"] == p["name"]));
                    list.splice(0..0, ours);
                }
                Some(r)
            }
            "prompts/get" => {
                let name = msg.pointer("/params/name").and_then(Value::as_str).unwrap_or("").to_string();
                let args = msg.pointer("/params/arguments").cloned().unwrap_or(Value::Null);
                match guide::prompt(&name, &args) {
                    Some(Ok(result)) => Some(json!({"jsonrpc": "2.0", "id": id, "result": result})),
                    Some(Err(e)) => Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32602, "message": e}})),
                    None => self.server.handle(msg),
                }
            }
            _ => self.server.handle(msg),
        }
    }

    fn tool(&mut self, id: &Value, mut msg: Value) -> Value {
        let start = Instant::now();
        let name = msg.pointer("/params/name").and_then(Value::as_str).unwrap_or("").to_string();
        let mut args = msg.pointer("/params/arguments").cloned().unwrap_or(json!({}));
        let op = match take_op_id(&mut args) {
            Ok(op) => op,
            Err(e) => return tool_error(id, e),
        };
        if let Some(kept) = op.as_ref().and_then(|op| self.answers.iter().find(|(o, _)| o == op)) {
            log::info!("mcp {} {name}: answered again for its opId", self.tag);
            let mut again = kept.1.clone();
            again["id"] = id.clone();
            return again;
        }
        self.status_given = false;
        let mut r = self.run_tool(id, &name, args, &mut msg);
        if let Some(file) = self.opened.take()
            && let Some(content) = r.pointer_mut("/result/content").and_then(Value::as_array_mut)
        {
            let note = json!({"opened": file, "note": "this session hadn't opened the file, so it was opened for this call (the one `document` names, or the one you opened last)"});
            content.push(json!({"type": "text", "text": note.to_string()}));
        }
        // Changes an earlier answer left pending (or lost): this one says where they are now.
        if !self.status_given
            && (self.unsaved || self.lost.is_some())
            && let Some(content) = r.pointer_mut("/result/content").and_then(Value::as_array_mut)
        {
            let status = {
                self.poll();
                self.save_status()
            };
            content.push(json!({"type": "text", "text": status.to_string()}));
        }
        if std::mem::take(&mut self.rejoined)
            && let Some(content) = r.pointer_mut("/result/content").and_then(Value::as_array_mut)
        {
            let note = json!({"rejoined": true, "note": "the connection to the file had ended: you were joined again before this call ran"});
            content.push(json!({"type": "text", "text": note.to_string()}));
        }
        let ok = r.get("error").is_none() && r.pointer("/result/isError") != Some(&json!(true));
        let ms = start.elapsed().as_millis();
        log::info!("mcp {} {name}: {ms} ms, {}, file {}", self.tag, if ok { "ok" } else { "error" }, self.file.as_deref().unwrap_or("none"));
        // How long the server took over it (what the agent waits for besides is the network).
        if let Some(content) = r.pointer_mut("/result/content").and_then(Value::as_array_mut) {
            content.push(json!({"type": "text", "text": json!({"durationMs": ms}).to_string()}));
        }
        if let Some(op) = op.filter(|_| ok) {
            if self.answers.len() >= KEPT_ANSWERS {
                self.answers.pop_front();
            }
            self.answers.push_back((op, r.clone()));
        }
        r
    }

    fn run_tool(&mut self, id: &Value, name: &str, mut args: Value, msg: &mut Value) -> Value {
        let portal = match name {
            "ping" => Some(Ok(self.ping())),
            "list_files" => Some(self.list_files(&args)),
            "create_file" => Some(self.create_file(&args)),
            "open_file" => Some(self.open_file(&args)),
            "list_assets" => Some(self.list_assets(&args)),
            "create_upload" => Some(self.create_upload(&args)),
            "install_font" => Some(self.install_font(&args)),
            _ => None,
        };
        if let Some(r) = portal {
            return match r {
                Ok(v) => tool_json(id, &v),
                Err(e) => tool_error(id, e),
            };
        }
        if name == "dom_snapshot_script" {
            return match self.dom_tool(name, &args) {
                Ok(v) => tool_json(id, &v),
                Err(e) => tool_error(id, e),
            };
        }
        if name == "measure_text" {
            return match self.render_tool(name, &args) {
                Ok(v) => json!({"jsonrpc": "2.0", "id": id, "result": v}),
                Err(e) => tool_error(id, e),
            };
        }
        if !ALLOWED_TOOLS.contains(&name)
            && !FILE_TOOLS.contains(&name)
            && !history::TOOLS.contains(&name)
            && !render::TOOLS.contains(&name)
            && !dom::TOOLS.contains(&name)
            && !tidy::TOOLS.contains(&name)
        {
            return json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32602, "message": format!("unknown tool `{name}`")}});
        }
        if name != "list_commands" {
            // Clients that start a session for each call (or lose its id) still reach their file:
            // the one `document` names, else the one this connection opened last. Each is opened
            // with the same check of access as open_file.
            let wanted = self.document_file(&args);
            let open = match (wanted, &self.file) {
                (Some(w), Some(f)) if &w == f => None,
                (Some(w), _) => Some(w),
                (None, None) => self.app.mcp.last_file(&self.app.db, self.grant),
                (None, Some(_)) => None,
            };
            if let Some(file) = open {
                match self.join(&file) {
                    Ok(_) => {
                        let _ = self.app.db.audit(Some(self.user), "agent opened file", &file, &self.agent);
                        self.app.mcp.remember(&self.app.db, self.grant, &file);
                        log::info!("mcp {}: opened file {file} for a {name} call", self.tag);
                        self.opened = Some(file);
                    }
                    Err(e) => return tool_error(id, format!("Couldn't open the file {file} for this call ({e}): check list_files, then open_file.")),
                }
            }
            if self.file.is_none() {
                return tool_error(id, "Open a file first: list_files, then open_file with its id.");
            }
            match self.ensure_live() {
                Ok(again) => self.rejoined = again,
                Err(e) => return tool_error(id, e),
            }
        }
        if let Err(e) = self.own_document(&mut args) {
            return tool_error(id, e);
        }
        if let Err(e) = self.resolve_selectors(name, &mut args) {
            return tool_error(id, e);
        }
        let clear = name == "screenshot" && render::wants_transparent(&mut args);
        if name == "screenshot" {
            let asked = args.get("maxSize").and_then(Value::as_f64).unwrap_or(SCREENSHOT_MAX);
            args["maxSize"] = json!(asked.min(SCREENSHOT_MAX));
        }
        if render::TOOLS.contains(&name) {
            return match self.render_tool(name, &args) {
                Ok(v) => json!({"jsonrpc": "2.0", "id": id, "result": v}),
                Err(e) => tool_error(id, e),
            };
        }
        if FILE_TOOLS.contains(&name) || history::TOOLS.contains(&name) || dom::TOOLS.contains(&name) || tidy::TOOLS.contains(&name) {
            let done = if FILE_TOOLS.contains(&name) {
                self.file_tool(name, &args)
            } else if tidy::TOOLS.contains(&name) {
                self.tidy_tool(&args)
            } else if dom::TOOLS.contains(&name) {
                self.dom_tool(name, &args)
            } else {
                self.history_tool(name, &args)
            };
            let r = match done {
                Ok(v) => tool_json(id, &v),
                Err(e) => tool_error(id, e),
            };
            return self.finish(name, &args, r);
        }
        msg["params"]["arguments"] = args.clone();
        let r = if RENDER_TOOLS.contains(&name) {
            let app = self.app.clone();
            let Some(_turn) = app.mcp.render_turn() else {
                return tool_error(
                    id,
                    "The server is busy rendering for other people: try again in a minute, or ask for a smaller picture (maxSize).",
                );
            };
            let mut r = self.server.handle(msg.take()).unwrap_or(Value::Null);
            if name == "screenshot"
                && !clear
                && let Some(result) = r.get_mut("result")
            {
                render::show_transparency(result);
            }
            r
        } else {
            self.server.handle(msg.take()).unwrap_or(Value::Null)
        };
        let r = no_folders_here(r);
        self.finish(name, &args, r)
    }

    /// After a tool ran: when it may have changed the design, wait for the server to confirm and
    /// say so in the answer, and point the agent's cursor at what it worked on.
    fn finish(&mut self, name: &str, args: &Value, mut r: Value) -> Value {
        // A dry run changes nothing: no `saved`, no cursor.
        if history::reads_only(name) || args.get("dryRun").and_then(Value::as_bool) == Some(true) {
            return r;
        }
        let missing = self.missing_fonts(args);
        if !missing.is_empty()
            && let Some(content) = r.pointer_mut("/result/content").and_then(Value::as_array_mut)
        {
            content.push(json!({"type": "text", "text": json!({"warnings": missing}).to_string()}));
        }
        let saved = self.confirm();
        if let Some(content) = r.pointer_mut("/result/content").and_then(Value::as_array_mut) {
            content.push(json!({"type": "text", "text": saved.to_string()}));
            self.status_given = true;
        }
        if r.pointer("/result/isError") != Some(&json!(true)) {
            let changed = self.changed_layers(args, &r);
            if !changed.is_empty()
                && let Some(content) = r.pointer_mut("/result/content").and_then(Value::as_array_mut)
            {
                content.push(json!({"type": "text", "text": json!({"layers": changed}).to_string()}));
            }
            self.point_at(name, args, &r);
            if let Some(hint) = self.brief_hint(name)
                && let Some(content) = r.pointer_mut("/result/content").and_then(Value::as_array_mut)
            {
                content.push(json!({"type": "text", "text": json!({"brief": hint}).to_string()}));
            }
        }
        r
    }

    /// Layer names and paths (`"Home/Header/Title"`) where a call names layers: `ids`, `id`,
    /// `parent`, `root`, `target`, `screen`, `start` and `component`, at the top and in
    /// run_command's and each batch step's `params`, become the ids they name. Several layers by
    /// one name is an error that lists them. Any of them but `ids`, `parent` and `root` that names
    /// no layer is left as it is, for the commands whose values there are not layers'.
    fn resolve_selectors(&mut self, name: &str, args: &mut Value) -> Result<(), String> {
        if matches!(name, "snapshot_restore" | "ask_user" | "brief_answers" | "list_commands") {
            return Ok(());
        }
        let mut found = std::mem::take(args);
        let r = (|| {
            self.resolve_in(&mut found)?;
            if let Some(params) = found.get_mut("params") {
                self.resolve_in(params)?;
            }
            if let Some(steps) = found.get_mut("commands").and_then(Value::as_array_mut) {
                for step in steps {
                    if let Some(params) = step.get_mut("params") {
                        self.resolve_in(params)?;
                    }
                }
            }
            Ok(())
        })();
        *args = found;
        r
    }

    fn resolve_in(&mut self, obj: &mut Value) -> Result<(), String> {
        let Some(o) = obj.as_object_mut() else { return Ok(()) };
        for key in ["ids", "id", "parent", "root", "target", "screen", "start", "component"] {
            let Some(v) = o.get_mut(key) else { continue };
            let always = matches!(key, "ids" | "parent" | "root");
            match v {
                Value::Array(a) if key == "ids" => {
                    for e in a.iter_mut() {
                        self.resolve_value(e, true)?;
                    }
                }
                _ => self.resolve_value(v, always)?,
            }
        }
        Ok(())
    }

    /// A layer name or path in `v` becomes its id; `strict`: naming no layer is an error too.
    fn resolve_value(&mut self, v: &mut Value, strict: bool) -> Result<(), String> {
        let Some(sel) = v.as_str().filter(|t| !t.trim().is_empty() && t.trim().parse::<u64>().is_err()) else { return Ok(()) };
        match self.exec("node.resolve", &json!({"ids": [sel]})) {
            Ok(r) => {
                if let Some(id) = r.pointer("/ids/0") {
                    *v = id.clone();
                }
                Ok(())
            }
            Err(e) if !strict && e.contains("no layer is named") => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// The layers a successful change worked on, each with its name and path, so a wrong target
    /// shows in the answer (at most [`CHANGED_LISTED`]; layers it deleted are left out).
    fn changed_layers(&self, args: &Value, r: &Value) -> Vec<Value> {
        let result = r.pointer("/result/content/0/text").and_then(Value::as_str).and_then(|t| serde_json::from_str::<Value>(t).ok());
        let ids = touched(args, result.as_ref());
        let h = self.headless.borrow();
        let Ok(doc) = h.session.doc() else { return Vec::new() };
        ids.into_iter()
            .map(NodeId)
            .filter(|id| doc.node(*id).is_some_and(|n| !n.is_page()))
            .take(CHANGED_LISTED)
            .map(|id| json!({"id": id.0, "name": doc.node(id).map(|n| n.name.as_str()), "path": figcraft_engine::cmd::edit::resolve::layer_path(doc, id)}))
            .collect()
    }

    /// Warnings for the font families a call names that the server doesn't have: their text is
    /// drawn in a stand-in, whose weights may not match.
    pub(super) fn missing_fonts(&mut self, args: &Value) -> Vec<String> {
        let mut asked: Vec<String> = Vec::new();
        let mut stack = vec![args];
        while let Some(v) = stack.pop() {
            match v {
                Value::Object(o) => {
                    for (k, x) in o {
                        if k == "fontFamily"
                            && let Some(f) = x.as_str()
                            && !asked.iter().any(|a| a.eq_ignore_ascii_case(f))
                        {
                            asked.push(f.to_string());
                        }
                        stack.push(x);
                    }
                }
                Value::Array(a) => stack.extend(a.iter()),
                _ => {}
            }
        }
        if asked.is_empty() {
            return Vec::new();
        }
        let have: Vec<String> = self
            .exec("text.fonts", &json!({}))
            .ok()
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|f| f.as_str().or_else(|| f.get("family").and_then(Value::as_str)).map(str::to_lowercase))
            .collect();
        asked
            .into_iter()
            .filter(|f| !have.contains(&f.to_lowercase()))
            .map(|f| format!("the font `{f}` isn't on this server: its text is drawn in a stand-in font, whose weights may not match (bold can come out regular); pick a family from run_command text.fonts, or have an administrator add it (install_font)"))
            .collect()
    }

    /// The portal's own tools on the open file.
    fn file_tool(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        match name {
            "place_svg" => self.place_svg(args),
            "place_icon" => self.place_icon(args),
            "place_asset" => self.place_asset(args),
            "place_image_url" => self.place_image_url(args),
            "export_link" => self.export_link(args),
            "edit_video" => self.edit_video(args),
            "share_link" => self.share_link(args),
            "prototype_link" => self.prototype_link(args),
            "design_brief" => self.design_brief(args),
            "ask_user" => self.ask_user(args),
            "brief_answers" => self.brief_answers(args),
            other => Err(format!("unknown tool `{other}`")),
        }
    }

    /// Run an engine command on the open file (not through the agent's allowlist: the portal's own
    /// tools decide what they run).
    fn exec(&mut self, command: &str, params: &Value) -> Result<Value, String> {
        self.headless.borrow_mut().session.execute(command, params).map_err(|e| e.to_string())
    }

    /// `place_svg`: SVG markup as layers, through the engine's SVG import (paste over a stand-in
    /// frame, in one undo step), then scaled to `width` if asked (a second step).
    /// Where assets go and come from by default: `folder`, else the open file's folder (None: the
    /// person's own, at the top level).
    fn asset_folder(&self, args: &Value) -> Result<Option<i64>, String> {
        if let Some(f) = args.get("folder").filter(|f| !f.is_null()) {
            return f.as_i64().map(Some).ok_or_else(|| "`folder` must be a folder id".to_string());
        }
        match &self.file {
            Some(file) => Ok(self.app.db.file(file)?.and_then(|f| f.folder)),
            None => Ok(None),
        }
    }

    fn list_assets(&mut self, args: &Value) -> Result<Value, String> {
        let folder = self.asset_folder(args)?;
        let (role, list) = crate::assets::list(&self.app.db, self.user, folder)?.ok_or("no such folder, or you don't have access")?;
        let rows: Vec<Value> = list
            .iter()
            .map(|a| json!({"id": a.id, "name": a.name, "mime": a.mime, "width": a.width, "height": a.height, "bytes": a.bytes}))
            .collect();
        Ok(json!({"folder": folder, "access": role.id(), "assets": rows}))
    }

    fn create_upload(&mut self, args: &Value) -> Result<Value, String> {
        use crate::assets::LinkKind;
        let kind = match args.get("kind").and_then(Value::as_str) {
            None | Some("picture") => LinkKind::Picture,
            Some("snapshot") => LinkKind::Snapshot,
            Some(other) => return Err(format!("`kind` is picture or snapshot, not `{other}`")),
        };
        if kind == LinkKind::Snapshot {
            let token = crate::assets::new_upload_link(&self.app.db, self.user, None, "", kind)?.map_err(str::to_string)?;
            let url = format!("{}/u/{token}", self.app.cfg.public_url);
            return Ok(json!({
                "url": url,
                "expiresInSeconds": crate::assets::UPLOAD_LINK_SECS,
                "upload": format!("curl -T snapshot.json {url}"),
                "then": "import_dom {upload: <the snapshot id the upload answers with>}",
            }));
        }
        let folder = self.asset_folder(args)?;
        let name = args.get("name").and_then(Value::as_str).unwrap_or("");
        let token = crate::assets::new_upload_link(&self.app.db, self.user, folder, name, kind)?.map_err(str::to_string)?;
        let url = format!("{}/u/{token}", self.app.cfg.public_url);
        Ok(json!({
            "url": url,
            "expiresInSeconds": crate::assets::UPLOAD_LINK_SECS,
            "upload": format!("curl -T picture.png {url}"),
            "uploadVideo": format!("curl -T clip.mp4 {url}"),
            "folder": folder,
        }))
    }

    /// `install_font`: a font file into the organisation's library, for an administrator; text in
    /// the open file in its families fits it at once.
    fn install_font(&mut self, args: &Value) -> Result<Value, String> {
        let admin = self.app.db.user(self.user)?.is_some_and(|u| u.admin && !u.disabled);
        if !admin {
            return Err("Only a portal administrator can add fonts to the library: ask one, or add the font at /admin/fonts.".into());
        }
        if args.get("licenceConfirmed").and_then(Value::as_bool) != Some(true) {
            return Err("Ask the person to confirm the font's licence lets the organisation use it on this server, then set licenceConfirmed.".into());
        }
        use base64::Engine as _;
        let (bytes, from) = match (args.get("url").and_then(Value::as_str), args.get("data").and_then(Value::as_str)) {
            (Some(url), None) => (crate::fetch::picture(url)?, url.to_string()),
            (None, Some(data)) => {
                let data = data.split_once(',').map_or(data, |(_, b)| b);
                (base64::engine::general_purpose::STANDARD.decode(data.trim()).map_err(|e| format!("`data` isn't base64: {e}"))?, String::new())
            }
            _ => return Err("give the font by `url` or by `data`, one of them".into()),
        };
        let name = args.get("fileName").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| {
            from.split(['?', '#']).next().and_then(|u| u.rsplit('/').next()).filter(|n| !n.is_empty()).unwrap_or("font").to_string()
        });
        let font = crate::fonts::add(&self.app.db, self.app.blobs.as_ref(), self.user, &name, &bytes)?.map_err(str::to_string)?;
        let mut refitted = Value::Null;
        if self.file.is_some() && self.live() {
            let data = base64::engine::general_purpose::STANDARD.encode(&bytes);
            refitted = self.exec("text.loadFont", &json!({"data": data})).map(|r| r["refitted"].clone()).unwrap_or(Value::Null);
        }
        Ok(json!({"id": font.id, "family": font.family, "style": font.style, "refitted": refitted}))
    }

    /// `place_asset`: an asset the person may see, placed in the open file.
    /// `export_link`: render, keep the result for a day, and answer with the link to it.
    fn export_link(&mut self, args: &Value) -> Result<Value, String> {
        let (p, mime, ext) = render::export_params(args)?;
        let file = self.file.clone().ok_or("Open a file first")?;
        let public = args.get("public").and_then(Value::as_bool).unwrap_or(false);
        if public {
            self.count_public_link()?;
        }
        let app = self.app.clone();
        let rendered = {
            let Some(_turn) = app.mcp.render_turn() else {
                return Err("The server is busy rendering for other people: try again in a minute.".into());
            };
            self.exec("file.export", &p)?
        };
        render::keep_export(&app, self.user, &file, &rendered, mime, ext, public)
    }

    /// Count one more public export link in this session: refused past [`PUBLIC_LINKS`].
    fn count_public_link(&mut self) -> Result<(), String> {
        if self.public_links >= PUBLIC_LINKS {
            return Err(format!("this session made {PUBLIC_LINKS} public links already, the most one session makes: use export_link without public"));
        }
        self.public_links += 1;
        Ok(())
    }

    /// Layer `id`'s fills without its pictures (its colours and gradients), as `node.set` takes them.
    fn fills_without_pictures(&self, id: u64) -> Result<Value, String> {
        let h = self.headless.borrow();
        let doc = h.session.doc().map_err(|e| e.to_string())?;
        let n = doc.node(NodeId(id)).ok_or("`target` isn't a layer of this file")?;
        let all = serde_json::to_value(&n.fills).map_err(|e| e.to_string())?;
        let kept: Vec<Value> =
            all.as_array().into_iter().flatten().filter(|f| f.get("type").and_then(Value::as_str) != Some("image")).cloned().collect();
        Ok(Value::Array(kept))
    }

    /// Queue the cursor's way over the layers a call worked on: the ones it made or names, at most
    /// [`CURSOR_STOPS`], the first with a word on what it did.
    fn point_at(&mut self, name: &str, args: &Value, r: &Value) {
        let result = r.pointer("/result/content/0/text").and_then(Value::as_str).and_then(|t| serde_json::from_str::<Value>(t).ok());
        let ids = touched(args, result.as_ref());
        let stops: Vec<(f64, f64, String)> = {
            let h = self.headless.borrow();
            let Ok(doc) = h.session.doc() else { return };
            ids.into_iter()
                .filter_map(|id| {
                    let n = doc.node(NodeId(id)).filter(|n| !n.is_page())?;
                    let b = doc.world_bounds(NodeId(id))?;
                    Some((b.x0 + b.width() / 2.0, b.y0 + b.height() / 2.0, n.name.clone()))
                })
                .take(CURSOR_STOPS)
                .collect()
        };
        if stops.is_empty() {
            return;
        }
        let lang = crate::i18n::Lang::Id;
        let verb = match name {
            "batch" | "create_node" | "place_svg" | "place_asset" | "place_image_url" | "import_dom" | "tidy_structure" => "Building {}",
            "set_properties" => "Adjusting {}",
            _ => "Working on {}",
        };
        self.cursor.clear();
        for (i, (x, y, layer)) in stops.into_iter().enumerate() {
            let label = (i == 0).then(|| lang.f(verb, &layer).chars().take(100).collect());
            self.cursor.push_back((x, y, label));
        }
    }

    /// Move the cursor one stop on, or hide it once it has rested (called while the worker waits).
    fn step_cursor(&mut self) {
        if self.file.is_none() || !self.live() {
            return;
        }
        // On its way to a stop: the next point of the glide.
        if let Some((x, y)) = self.glide.pop_front() {
            let _ = self.exec("collab.cursor", &json!({"x": x, "y": y}));
            self.cursor_at = Some((x, y));
            self.cursor_moved = Some(Instant::now());
        } else if let Some((x, y, label)) = self.cursor.pop_front() {
            if let Some(t) = label {
                let _ = self.exec("collab.cursorChat", &json!({"text": t}));
            }
            match self.cursor_at {
                // From where it is, in a few steps (people see it move, not jump).
                Some(from) => {
                    self.glide.extend(glide(from, (x, y), GLIDE_STEPS));
                    if let Some((gx, gy)) = self.glide.pop_front() {
                        let _ = self.exec("collab.cursor", &json!({"x": gx, "y": gy}));
                        self.cursor_at = Some((gx, gy));
                    }
                }
                // Coming into view: straight there.
                None => {
                    let _ = self.exec("collab.cursor", &json!({"x": x, "y": y}));
                    self.cursor_at = Some((x, y));
                }
            }
            self.cursor_moved = Some(Instant::now());
        } else if self.cursor_moved.is_some_and(|t| t.elapsed() > CURSOR_REST) {
            self.hide_cursor();
        }
    }

    /// Whether the cursor is on its way somewhere (the worker then wakes more often).
    fn cursor_moving(&self) -> bool {
        !self.glide.is_empty() || !self.cursor.is_empty()
    }

    fn hide_cursor(&mut self) {
        self.glide.clear();
        self.cursor_at = None;
        if self.cursor_moved.take().is_some() {
            let _ = self.exec("collab.cursorChat", &json!({"text": ""}));
            let _ = self.exec("collab.cursor", &json!({}));
        }
    }

    /// Where layer `id` is on the page: x, y, width, height.
    fn bounds(&self, id: u64) -> Option<(f64, f64, f64, f64)> {
        let h = self.headless.borrow();
        let b = h.session.doc().ok()?.world_bounds(NodeId(id))?;
        Some((b.x0, b.y0, b.width(), b.height()))
    }

    /// Take `document` off `args` when it names the open file (its portal id, its link, or the
    /// engine's own id for it): the worker holds that file only. Another file is refused.
    /// The portal file a call's `document` names (its id or figcraft://file/<id>), if it names one
    /// that exists; None for none, or for the engine's own id of the open file.
    fn document_file(&self, args: &Value) -> Option<String> {
        let d = args.get("document")?.as_str()?.trim();
        let id = d.strip_prefix(Session::FILE_LINK_PREFIX).unwrap_or(d);
        if id.is_empty() || Some(id) == self.file.as_deref() {
            return self.file.clone().filter(|f| f == id);
        }
        self.app.db.file(id).ok().flatten().map(|f| f.id)
    }

    fn own_document(&self, args: &mut Value) -> Result<(), String> {
        let Some(obj) = args.as_object_mut() else { return Ok(()) };
        let Some(d) = obj.get("document") else { return Ok(()) };
        let uid = self.headless.borrow().session.live().doc_uid;
        if names_open_file(d, self.file.as_deref(), uid) {
            obj.remove("document");
            return Ok(());
        }
        Err(format!("`document` {d} isn't the file you opened: call open_file with that file's id first (one file at a time)"))
    }

    fn live(&self) -> bool {
        let h = self.headless.borrow();
        h.session.live().status == figcraft_engine::live::Status::Live
    }

    /// Wait at most [`SAVE_WAIT`] for the server to confirm the agent's changes, then say where
    /// they stand ([`Worker::save_status`]). The next call doesn't wait for them: they keep going
    /// to the server in order while it runs.
    fn confirm(&mut self) -> Value {
        let start = Instant::now();
        loop {
            self.poll();
            let status = self.save_status();
            if status["saved"] != json!("pending") || start.elapsed() >= SAVE_WAIT {
                return status;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Where the agent's changes stand: `{"saved": true}` (the server has them all),
    /// `{"saved": "pending", "stage", "changes"?}` (on their way), or `{"saved": "failed", "why"}`
    /// (the server won't get some: what and why). Remembers whether some are still pending, so the
    /// next answer, of any tool, says where they got.
    fn save_status(&mut self) -> Value {
        if let Some(why) = self.lost.take() {
            self.unsaved = false;
            return json!({"saved": "failed", "why": why});
        }
        let upload = self.headless.borrow().session.live_summary().get("upload").cloned();
        let stage = upload.as_ref().and_then(|u| u.get("stage")).and_then(Value::as_str).map(str::to_string);
        let status = match stage.as_deref() {
            None | Some("saved") => json!({"saved": true}),
            Some("failed") => {
                let reason = upload.as_ref().and_then(|u| u.get("reason")).and_then(Value::as_str).unwrap_or("the connection stopped");
                json!({"saved": "failed", "why": format!("{reason}: the changes the server hadn't confirmed aren't on it; check the design and redo them")})
            }
            Some(stage) => {
                let mut v = json!({"saved": "pending", "stage": stage});
                if let Some(n) = upload.as_ref().and_then(|u| u.get("changes")) {
                    v["changes"] = n.clone();
                }
                v
            }
        };
        self.unsaved = status["saved"] == json!("pending");
        status
    }

    fn poll(&mut self) {
        if self.file.is_some() {
            let mut h = self.headless.borrow_mut();
            while h.session.live_poll() && h.session.live_backlog() {}
            h.session.live_sync();
        }
    }

    fn list_files(&mut self, args: &Value) -> Result<Value, String> {
        if let Some(q) = args.get("search").and_then(Value::as_str).map(str::trim).filter(|q| !q.is_empty()) {
            return self.search_files(q);
        }
        let db = &self.app.db;
        let row = |id: Value, name: &str, role: Role| json!({"id": id, "name": name, "access": role.id()});
        let (folder, listing) = match args.get("folder").and_then(Value::as_i64) {
            Some(f) => {
                let inside = browse::inside(db, self.user, f)?.ok_or("no such folder, or you don't have access")?;
                (json!({"id": f, "name": inside.folder.name}), inside.listing)
            }
            None => {
                let mut l = browse::top(db, self.user)?;
                l.files.extend(browse::shared_by_link(db, self.user)?);
                (Value::Null, l)
            }
        };
        Ok(json!({
            "folder": folder,
            "folders": listing.folders.iter().map(|(f, r)| row(json!(f.id), &f.name, *r)).collect::<Vec<_>>(),
            "files": listing.files.iter().map(|(f, r)| row(json!(f.id), &f.name, *r)).collect::<Vec<_>>(),
        }))
    }

    /// `list_files {search}`: the files whose name holds `q` (or whose id is `q`) in every folder
    /// the person may open, with the folders they are in; a file of theirs in the Trash, asked
    /// for by its id, is said to be there.
    fn search_files(&self, q: &str) -> Result<Value, String> {
        let db = &self.app.db;
        let needle = q.to_lowercase();
        let hit = |f: &crate::db::FileRow| f.id == q || f.name.to_lowercase().contains(&needle);
        let row = |f: &crate::db::FileRow, role: Role, path: &[String]| json!({"id": f.id, "name": f.name, "access": role.id(), "folder": path.join(" / ")});
        let mut found: Vec<Value> = Vec::new();
        let top = browse::top(db, self.user)?;
        for (f, role) in top.files.iter().chain(browse::shared_by_link(db, self.user)?.iter()) {
            if hit(f) {
                found.push(row(f, *role, &[]));
            }
        }
        // The folders, breadth first, each with the names of those holding it.
        let mut queue: VecDeque<(i64, Vec<String>)> = top.folders.iter().map(|(f, _)| (f.id, vec![f.name.clone()])).collect();
        let (mut looked, mut partial) = (0, false);
        while let Some((id, path)) = queue.pop_front() {
            if looked >= MAX_SEARCH_FOLDERS || found.len() >= MAX_SEARCH_FILES {
                partial = true;
                break;
            }
            looked += 1;
            let Some(inside) = browse::inside(db, self.user, id)? else { continue };
            for (f, role) in &inside.listing.files {
                if hit(f) {
                    found.push(row(f, *role, &path));
                }
            }
            for (sub, _) in &inside.listing.folders {
                let mut deeper = path.clone();
                deeper.push(sub.name.clone());
                queue.push_back((sub.id, deeper));
            }
        }
        found.truncate(MAX_SEARCH_FILES);
        let mut out = json!({"search": q, "files": found});
        if partial {
            out["partial"] = json!(format!("only the first {MAX_SEARCH_FOLDERS} folders or {MAX_SEARCH_FILES} files: search for more of the name"));
        }
        let none = out["files"].as_array().is_none_or(Vec::is_empty);
        if none
            && let Some(f) = db.file(q)?
            && db.file_trashed(q)?
            && db.file_role_any(self.user, q)?.is_some()
        {
            out["inTrash"] = json!({"id": f.id, "name": f.name,
                "note": "this file is in the Trash: someone with access restores it from the portal's Trash page (an administrator's Audit log says who moved it there and when)"});
        }
        Ok(out)
    }

    fn create_file(&mut self, args: &Value) -> Result<Value, String> {
        let name = crate::db::clean_name(args.get("name").and_then(Value::as_str).unwrap_or(""))?;
        let folder = args.get("folder").and_then(Value::as_i64);
        let made = crate::web::files::add_document(&self.app, self.user, folder, &name, crate::web::files::blank(false, &name))?;
        let id = made.ok_or("you can't add files there")?;
        Ok(json!({"id": id, "name": name}))
    }

    /// `ping`: whether the session has a file open, which, and whether its changes are saved.
    fn ping(&mut self) -> Value {
        let Some(file) = self.file.clone() else {
            let last = self.app.mcp.last_file(&self.app.db, self.grant);
            return json!({"ok": true, "file": null, "lastFile": last});
        };
        self.poll();
        let mut v = json!({"ok": true, "file": file});
        if let Some(name) = self.app.db.file(&file).ok().flatten().map(|f| f.name) {
            v["name"] = json!(name);
        }
        if let (Value::Object(status), Some(o)) = (self.save_status(), v.as_object_mut()) {
            o.extend(status);
        }
        self.status_given = true;
        v
    }

    fn open_file(&mut self, args: &Value) -> Result<Value, String> {
        let file = args.get("file").and_then(Value::as_str).ok_or("`file` must be a file id")?.to_string();
        if let Some(label) = args.get("as").and_then(Value::as_str) {
            let label: String = label.chars().filter(|c| !c.is_control()).take(40).collect::<String>().trim().to_string();
            self.label = (!label.is_empty()).then_some(label);
        }
        let (role, name) = self.join(&file)?;
        self.app.db.audit(Some(self.user), "agent opened file", &file, &self.agent)?;
        self.app.mcp.remember(&self.app.db, self.grant, &file);
        Ok(json!({"file": file, "name": name, "access": role.id(), "document": format!("{}{file}", Session::FILE_LINK_PREFIX)}))
    }

    /// Join `file` with a fresh engine session (nothing of the last one lingers but the clipboard): the agent's role
    /// in it and the file's name. Err says why it couldn't.
    fn join(&mut self, file: &str) -> Result<(Role, String), String> {
        let db = &self.app.db;
        let (role, link) = browse::open_role(db, self.user, file)?.ok_or("no such file, or you don't have access")?;
        let name = db.file(file)?.map(|f| f.name).unwrap_or_default();
        let person = db.user(self.user)?.map(|u| u.name).unwrap_or_default();
        let token = db.create_mcp_ticket(file, self.user, link, self.grant, TICKET_SECS)?;
        // Changes the server never confirmed go with the old connection: the next answer says so.
        if self.file.is_some() {
            let stage = self.headless.borrow().session.live_summary().pointer("/upload/stage").and_then(Value::as_str).map(str::to_string);
            if stage.as_deref().is_some_and(|s| s != "saved") {
                self.lost = Some("the connection to the file ended before the server had all your changes: those since the last `saved: true` were lost; check the design and redo them".into());
            }
        }
        self.leave();
        // A fresh engine session per file: nothing of the last one lingers but the clipboard.
        let mut session = Session::new();
        let who = match &self.label {
            Some(label) => format!("{label} · {} ({person})", self.agent),
            None => format!("{} ({person})", self.agent),
        };
        session.execute("pref.userName", &json!({"name": who})).map_err(|e| e.to_string())?;
        // Except what the agent copied: a paste in the next file brings the layers, as a paste
        // from another file does in the app.
        session.clipboard = std::mem::take(&mut self.headless.borrow_mut().session.clipboard);
        *self.headless.borrow_mut() = Headless::with_session(session);
        let invite = Invite::new(format!("127.0.0.1:{}", self.app.hub.addr().port()), file, &token).link();
        self.headless.borrow_mut().session.execute("collab.join", &json!({"link": invite})).map_err(|e| e.to_string())?;
        self.file = Some(file.to_string());
        let start = Instant::now();
        loop {
            self.poll();
            let (live, failed) = {
                let h = self.headless.borrow();
                let l = h.session.live();
                let failed = match &l.status {
                    figcraft_engine::live::Status::Failed { reason } => Some(reason.clone()),
                    _ => None,
                };
                (l.status == figcraft_engine::live::Status::Live && l.syncing(), failed)
            };
            if live {
                log::info!("mcp {}: joined a file in {} ms", self.tag, start.elapsed().as_millis());
                return Ok((role, name));
            }
            if let Some(reason) = failed {
                self.file = None;
                log::warn!("mcp {}: couldn't join a file after {} ms: {reason}", self.tag, start.elapsed().as_millis());
                return Err(format!("couldn't join the file: {reason}"));
            }
            if start.elapsed() > JOIN_WAIT {
                self.file = None;
                log::warn!("mcp {}: couldn't join a file within {} s", self.tag, JOIN_WAIT.as_secs());
                return Err(format!("couldn't join the file within {} seconds: try again", JOIN_WAIT.as_secs()));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Make sure the agent is still in its file before a call: the engine's own reconnect gets
    /// [`RECONNECT_WAIT`] (it keeps changes not yet sent); a connection lost for good is joined
    /// again. Ok(true): joined again.
    fn ensure_live(&mut self) -> Result<bool, String> {
        use figcraft_engine::live::Status;
        let start = Instant::now();
        loop {
            self.poll();
            let status = self.headless.borrow().session.live().status.clone();
            match status {
                Status::Live => return Ok(false),
                Status::Connecting | Status::Reconnecting { .. } if start.elapsed() < RECONNECT_WAIT => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                _ => break,
            }
        }
        let file = self.file.clone().ok_or("Open a file first: list_files, then open_file with its id.")?;
        log::info!("mcp {}: the connection to the file had ended; joining again", self.tag);
        self.join(&file).map(|_| true).map_err(|e| {
            format!("You are no longer in the file, and joining it again failed ({e}): check you still have access, then call open_file.")
        })
    }

    /// After a panic: forget the file and start a fresh engine session, so whatever the panic left
    /// half done can't fail every later call (list_files included). The agent opens the file again.
    fn recover(&mut self) {
        self.file = None;
        self.cursor.clear();
        self.glide.clear();
        self.cursor_at = None;
        self.cursor_moved = None;
        self.measurer = None;
        let fresh = Headless::with_session(Session::new());
        // The old session may be what is broken: dropping it must not take the worker down too.
        let old = self.headless.try_borrow_mut().map(|mut h| std::mem::replace(&mut *h, fresh));
        if let Ok(old) = old
            && std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || drop(old))).is_err()
        {
            log::error!("mcp {}: the broken session panicked as it closed", self.tag);
        }
    }

    fn leave(&mut self) {
        self.cursor.clear();
        self.hide_cursor();
        if self.file.take().is_some() {
            let _ = self.headless.borrow_mut().session.execute("collab.leave", &json!({}));
        }
    }
}

enum Job {
    /// A message, where its answer goes, and (a tool call answered as a stream) where the
    /// server's own requests to the client go meanwhile.
    Message(Value, oneshot::Sender<Option<Value>>, Option<Outgoing>),
    Stop,
}

/// Where a streamed tool call sends the server's requests to the client.
pub type Outgoing = tokio::sync::mpsc::UnboundedSender<Value>;

struct Handle {
    user: i64,
    grant: i64,
    /// Which start of the session this is ([`Gone`]).
    serial: u64,
    jobs: mpsc::Sender<Job>,
    /// When it last had a request: the person's quietest session goes first when they open more
    /// than they may.
    used: Instant,
}

/// How many sessions ended on purpose are remembered, so they don't start again.
const ENDED_KEPT: usize = 4096;

/// The MCP sessions open now.
#[derive(Default)]
pub struct Sessions {
    open: Mutex<HashMap<String, Handle>>,
    /// The file each agent connection (grant) opened last: a session of it that hasn't opened one
    /// works on that ([`Worker::tool`]).
    last: Mutex<HashMap<i64, String>>,
    /// Sessions ended on purpose since the portal started (closed by their client, or the quietest
    /// past a person's limit), latest last: those don't start again ([`Sessions::resume`]).
    ended: Mutex<std::collections::VecDeque<String>>,
    /// Renders running now, across sessions ([`RENDERS_AT_ONCE`]).
    renders: Mutex<usize>,
    render_done: Condvar,
    /// The server's requests to clients waiting for their answers, by session and request id.
    replies: Mutex<HashMap<(String, String), mpsc::Sender<Value>>>,
}

/// A turn at rendering, given back when dropped.
pub struct RenderTurn<'a>(&'a Sessions);

impl Drop for RenderTurn<'_> {
    fn drop(&mut self) {
        let mut busy = self.0.renders.lock().unwrap_or_else(PoisonError::into_inner);
        *busy = busy.saturating_sub(1);
        self.0.render_done.notify_one();
    }
}

impl Sessions {
    fn open(&self) -> std::sync::MutexGuard<'_, HashMap<String, Handle>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Wait for a turn at rendering; None after [`RENDER_WAIT`].
    pub fn render_turn(&self) -> Option<RenderTurn<'_>> {
        let busy = self.renders.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut busy, waited) =
            self.render_done.wait_timeout_while(busy, RENDER_WAIT, |b| *b >= RENDERS_AT_ONCE).unwrap_or_else(PoisonError::into_inner);
        if waited.timed_out() && *busy >= RENDERS_AT_ONCE {
            return None;
        }
        *busy += 1;
        Some(RenderTurn(self))
    }

    /// Remember `file` as the one agent connection `grant` opened last.
    fn remember(&self, db: &crate::db::Db, grant: i64, file: &str) {
        self.last.lock().unwrap_or_else(PoisonError::into_inner).insert(grant, file.to_string());
        // Kept in the database too, so the connection finds its file after the portal restarts.
        if let Err(e) = db.set_grant_file(grant, file) {
            log::warn!("mcp: couldn't keep the file connection {grant} opened: {e}");
        }
    }

    /// The file agent connection `grant` opened last, if any (since the portal started, else as
    /// the database kept it).
    fn last_file(&self, db: &crate::db::Db, grant: i64) -> Option<String> {
        let known = self.last.lock().unwrap_or_else(PoisonError::into_inner).get(&grant).cloned();
        known.or_else(|| db.grant_file(grant).ok().flatten())
    }

    /// Start a session for `user` under `grant`: its id. Refused past the limits.
    pub fn start(app: &Arc<App>, user: i64, grant: i64) -> Result<String, String> {
        Self::start_as(app, user, grant, crate::secret::token()?)
    }

    /// Start session `id` again for `user` under `grant` when the server doesn't know it (the portal
    /// restarted, or it ended): the client goes on with the id it has, and the session works on the
    /// file the connection opened last. Refused for an id that isn't one the portal gives out, one
    /// open now, and past the limits.
    pub fn resume(app: &Arc<App>, user: i64, grant: i64, id: &str) -> Result<(), String> {
        let ours = id.len() == 43 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        if !ours {
            return Err("no such session: start again with initialize".into());
        }
        if app.mcp.open().contains_key(id) {
            return Err("that session is open".into());
        }
        if app.mcp.ended.lock().unwrap_or_else(PoisonError::into_inner).iter().any(|e| e == id) {
            return Err("no such session: start again with initialize".into());
        }
        Self::start_as(app, user, grant, id.to_string()).map(|_| ())
    }

    fn start_as(app: &Arc<App>, user: i64, grant: i64, id: String) -> Result<String, String> {
        let serial = SERIAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        {
            let mut open = app.mcp.open();
            if open.contains_key(&id) {
                return Err("that session is open".into());
            }
            let (per_user, in_all) = (app.cfg.mcp_per_user, app.cfg.mcp_sessions);
            // At their limit, the person's quietest session ends to make room (agents that
            // reconnect leave their old sessions behind).
            let theirs: Vec<(String, Instant)> = open.iter().filter(|(_, h)| h.user == user).map(|(k, h)| (k.clone(), h.used)).collect();
            if theirs.len() >= per_user
                && let Some((quiet, _)) = theirs.into_iter().min_by_key(|(_, used)| *used)
                && let Some(h) = open.remove(&quiet)
            {
                let _ = h.jobs.send(Job::Stop);
                app.mcp.mark_ended(&quiet);
                log::info!("mcp: a person opened more than {per_user} agent sessions: their quietest one ended");
            }
            if open.len() >= in_all {
                return Err("too many agent sessions are open on the server: try again in a few minutes".into());
            }
            open.insert(id.clone(), Handle { user, grant, serial, jobs: tx, used: Instant::now() });
        }
        let (a, sid) = (app.clone(), id.clone());
        let spawned = std::thread::Builder::new().name("mcp-worker".into()).spawn(move || {
            // However the thread ends (a panic included), the session goes: a call to it then
            // says "start again with initialize" instead of waiting on a worker that is gone.
            let _gone = Gone(a.clone(), sid.clone(), serial);
            let mut w = Worker::new(a.clone(), user, grant, &sid);
            let mut last = Instant::now();
            loop {
                let tick = if w.cursor_moving() { GLIDE_TICK } else { Duration::from_millis(200) };
                match rx.recv_timeout(tick) {
                    Ok(Job::Message(m, reply, outgoing)) => {
                        last = Instant::now();
                        // The client gave up waiting (its connection closed) before this request's
                        // turn: don't run it, so its retry doesn't queue behind work nobody reads.
                        if reply.is_closed() {
                            log::info!("mcp {}: skipped a request whose client had left", w.tag);
                            continue;
                        }
                        let id = m.get("id").cloned().filter(|i| !i.is_null());
                        let call = m
                            .pointer("/params/name")
                            .or_else(|| m.get("method"))
                            .and_then(Value::as_str)
                            .unwrap_or("request")
                            .chars()
                            .take(40)
                            .collect::<String>();
                        w.outgoing = outgoing;
                        let r = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| w.handle(m))) {
                            Ok(r) => r,
                            Err(p) => {
                                let what = panic_text(p.as_ref());
                                log::error!("mcp {}: {call} panicked: {what}", w.tag);
                                let had_file = w.file.is_some();
                                w.recover();
                                // A request (it has an id) always gets an answer, which says what
                                // failed and how to go on.
                                let next = if had_file { "; the agent left the open file: open_file again to go on" } else { "" };
                                id.map(|id| {
                                    json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32603,
                                        "message": format!("internal error in {call} on the server ({what}){next}")}})
                                })
                            }
                        };
                        w.outgoing = None;
                        let _ = reply.send(r);
                    }
                    Ok(Job::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => {
                        let kept = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            w.poll();
                            w.step_cursor();
                        }));
                        if let Err(p) = kept {
                            log::error!("mcp {}: keeping the file live panicked: {}", w.tag, panic_text(p.as_ref()));
                            w.recover();
                        }
                        if last.elapsed() > IDLE {
                            break;
                        }
                    }
                }
            }
            w.leave();
        });
        if let Err(e) = spawned {
            app.mcp.open().remove(&id);
            return Err(format!("can't start an agent session: {e}"));
        }
        Ok(id)
    }

    /// Hand `msg` to session `id` if it belongs to `grant`: its answer comes on the receiver.
    /// Whether session `id` of `grant` is open.
    pub fn has(&self, id: &str, grant: i64) -> bool {
        self.open().get(id).is_some_and(|h| h.grant == grant)
    }

    pub fn send(&self, id: &str, grant: i64, msg: Value, outgoing: Option<Outgoing>) -> Option<oneshot::Receiver<Option<Value>>> {
        let mut open = self.open();
        let h = open.get_mut(id).filter(|h| h.grant == grant)?;
        h.used = Instant::now();
        let (tx, rx) = oneshot::channel();
        h.jobs.send(Job::Message(msg, tx, outgoing)).ok()?;
        Some(rx)
    }

    /// A client's answer `msg` to a request the server sent it in session `id` (of `grant`): to
    /// the worker waiting for it. False when nothing waits for it.
    pub fn respond(&self, id: &str, grant: i64, msg: Value) -> bool {
        if !self.open().get(id).is_some_and(|h| h.grant == grant) {
            return false;
        }
        let Some(rid) = msg.get("id").map(request_key) else { return false };
        let waiting = self.replies.lock().unwrap_or_else(PoisonError::into_inner).remove(&(id.to_string(), rid));
        waiting.is_some_and(|tx| tx.send(msg).is_ok())
    }

    /// Wait for the client's answer to request `rid` of session `id`.
    fn expect(&self, id: &str, rid: &str) -> mpsc::Receiver<Value> {
        let (tx, rx) = mpsc::channel();
        self.replies.lock().unwrap_or_else(PoisonError::into_inner).insert((id.to_string(), rid.to_string()), tx);
        rx
    }

    /// Stop waiting for the answer to request `rid` of session `id`.
    fn forget(&self, id: &str, rid: &str) {
        self.replies.lock().unwrap_or_else(PoisonError::into_inner).remove(&(id.to_string(), rid.to_string()));
    }

    /// End session `id` if it belongs to `grant`.
    pub fn end(&self, id: &str, grant: i64) -> bool {
        let ended = self.open().get(id).filter(|h| h.grant == grant).is_some_and(|h| h.jobs.send(Job::Stop).is_ok());
        if ended {
            self.mark_ended(id);
        }
        ended
    }

    /// Remember that session `id` ended on purpose (the latest [`ENDED_KEPT`]).
    fn mark_ended(&self, id: &str) {
        let mut ended = self.ended.lock().unwrap_or_else(PoisonError::into_inner);
        if ended.len() >= ENDED_KEPT {
            ended.pop_front();
        }
        ended.push_back(id.to_string());
    }

    /// End every session under `grant`.
    pub fn end_grant(&self, grant: i64) {
        for h in self.open().values().filter(|h| h.grant == grant) {
            let _ = h.jobs.send(Job::Stop);
        }
    }

    /// End every session of `user`.
    pub fn end_user(&self, user: i64) {
        for h in self.open().values().filter(|h| h.user == user) {
            let _ = h.jobs.send(Job::Stop);
        }
    }

    /// End session `id` as a restart would (tests): it is not remembered as ended, so a request
    /// with its id starts it again. False when it wasn't open.
    pub fn drop_session(&self, id: &str) -> bool {
        self.open().remove(id).is_some_and(|h| h.jobs.send(Job::Stop).is_ok())
    }

    /// How many sessions are open (tests).
    pub fn count(&self) -> usize {
        self.open().len()
    }
}

/// A JSON-RPC id as a key (a number and a string of the same digits are different ids).
fn request_key(id: &Value) -> String {
    match id {
        Value::String(s) => format!("s:{s}"),
        other => format!("n:{other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::{allowed, glide, names_open_file, take_op_id, touched};
    use serde_json::json;

    #[test]
    fn the_cursor_glides_to_a_stop_rather_than_jumping() {
        let way = glide((0.0, 100.0), (400.0, 300.0), 4);
        assert_eq!(way.last().copied(), Some((400.0, 300.0)), "it ends at the stop");
        assert!(way.windows(2).all(|p| p[1].0 > p[0].0 && p[1].1 > p[0].1), "always onward: {way:?}");
        assert!(way[..3].iter().all(|p| p.0 > 0.0 && p.0 < 400.0), "the steps before are on the way: {way:?}");
        // Slow at the ends, fast in the middle.
        assert!(way[1].0 - way[0].0 > way[0].0 && way[1].0 - way[0].0 > way[3].0 - way[2].0, "{way:?}");
    }

    #[test]
    fn the_cursor_visits_made_layers_top_level_first_then_named_ones() {
        let made = json!([{"id": 10, "children": [{"id": 11, "children": [{"id": 12}]}, {"id": 13}]}, {"ids": [20, 21]}]);
        let order = touched(&json!({"parent": 5, "ids": [21, 30]}), Some(&made));
        assert_eq!(order, vec![10, 20, 21, 11, 13, 12, 5, 30]);
    }

    #[test]
    fn document_names_the_open_file_by_portal_id_link_or_engine_id() {
        let (file, uid) = (Some("724f73bfe0435d0e"), Some(19));
        for same in [json!("724f73bfe0435d0e"), json!("figcraft://file/724f73bfe0435d0e"), json!(19), json!("figcraft://file/19"), json!(null)] {
            assert!(names_open_file(&same, file, uid), "{same}");
        }
        for other in [json!("c305214df094ee46"), json!("figcraft://file/c305214df094ee46"), json!(17), json!("figcraft://file/17"), json!([1])] {
            assert!(!names_open_file(&other, file, uid), "{other}");
        }
        assert!(!names_open_file(&json!("19"), file, None), "no engine id before the file is joined");
    }

    #[test]
    fn op_id_comes_off_the_arguments_and_must_be_short_text() {
        let mut a = json!({"opId": "abc", "x": 1});
        assert_eq!(take_op_id(&mut a).unwrap().as_deref(), Some("abc"));
        assert_eq!(a, json!({"x": 1}), "the engine never sees it");
        assert_eq!(take_op_id(&mut json!({})).unwrap(), None);
        for bad in [json!({"opId": 5}), json!({"opId": ""}), json!({"opId": "x".repeat(65)})] {
            assert!(take_op_id(&mut bad.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn agents_get_design_commands_only_also_inside_batches() {
        for ok in ["shape.rectangle", "node.set", "text.create", "file.export", "command.batch"] {
            assert!(allowed(ok, &json!({"commands": []})).is_ok(), "{ok}");
        }
        for no in [
            "file.open",
            "file.save",
            "pref.userName",
            "collab.join",
            "collab.leave",
            "plugin.run",
            "library.add",
            "image.editInPhotoCraft",
            "window.new",
            "",
        ] {
            assert!(allowed(no, &json!({})).is_err(), "{no}");
        }
        let hidden =
            json!({"commands": [{"command": "shape.rectangle"}, {"command": "command.batch", "params": {"commands": [{"command": "file.save"}]}}]});
        assert!(allowed("command.batch", &hidden).is_err(), "a forbidden step deep in a batch");
        let mut deep = json!({"commands": [{"command": "shape.rectangle"}]});
        for _ in 0..20 {
            deep = json!({"commands": [{"command": "command.batch", "params": deep}]});
        }
        assert!(allowed("command.batch", &deep).is_err(), "nesting has a limit");
    }
}
