//! Renders that take long, off the agent's own thread (`render_start`, `render_result`): a copy of
//! the design goes to a thread of its own with an engine session of its own, so the agent keeps
//! working (and the connection never waits on a large render), and it asks for the picture later.
//! And `measure_text`: text measured in a spare session nobody sees.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use figcraft_engine::Session;
use figcraft_engine::file_access::Roots;
use figcraft_mcp::{Headless, Server, ToolResult};
use serde_json::{Value, json};

use super::{Guard, SCREENSHOT_MAX, Worker, annotations};
use crate::web::App;

/// Renders running at once per session.
const RUNNING: usize = 4;
/// A finished render's result is kept this long.
const KEPT: Duration = Duration::from_secs(10 * 60);
/// The longest `render_result` waits.
const MAX_WAIT: f64 = 25.0;
/// The longest text `measure_text` takes.
const MAX_TEXT: usize = 20_000;

/// A render on its thread, and its answer once it has one (an MCP tool result).
pub(super) struct Job {
    kind: &'static str,
    started: Instant,
    answer: mpsc::Receiver<Value>,
    done: Option<(Value, Instant)>,
}

pub(super) type Jobs = HashMap<String, Job>;

pub(super) const TOOLS: &[&str] = &["render_start", "render_result", "measure_text"];

pub(super) fn tools() -> Vec<Value> {
    vec![
        json!({
            "name": "render_start",
            "title": "Start a render",
            "description": "Render in the background, for large frames or long pages that would take long as a screenshot or export: returns a `job` at once; ask render_result for the picture. The render shows the design as it was when you started it. `kind` screenshot takes screenshot's arguments (maxSize at most 1400); export takes export's (ids, format, scale, size, quality); with `link: true` an export is kept on the portal and you get a download link for the person instead (SVG and PDF always so).",
            "inputSchema": {"type": "object", "properties": {
                "kind": {"type": "string", "enum": ["screenshot", "export"]},
                "args": {"type": "object", "description": "the arguments screenshot or export takes"},
                "link": {"type": "boolean", "description": "export: keep it for the person and return a link"},
                "public": {"type": "boolean", "description": "export: a link anyone who has it may open for 24 hours, without signing in (implies link)"},
            }, "required": ["kind"], "additionalProperties": false},
            "annotations": annotations("Start a render", true, false),
        }),
        json!({
            "name": "render_result",
            "title": "Get a render",
            "description": "The result of render_start's `job`: the picture (or link) once it is done, else {state: \"running\"}. Waits up to `wait` seconds (default 20, at most 25) for it. Results are kept 10 minutes.",
            "inputSchema": {"type": "object", "properties": {
                "job": {"type": "string"},
                "wait": {"type": "number"},
            }, "required": ["job"], "additionalProperties": false},
            "annotations": annotations("Get a render", true, true),
        }),
        json!({
            "name": "measure_text",
            "title": "Measure text",
            "description": "How large text sets with the portal's fonts, without adding it to the file: {width, height, lines, lineHeight, fontFound}. Give `width` to wrap it at that width (the height and lines then grow); without it the text is one line per paragraph. fontFound false: the family isn't on the server and another font stood in.",
            "inputSchema": {"type": "object", "properties": {
                "text": {"type": "string"},
                "fontFamily": {"type": "string"},
                "fontSize": {"type": "number"},
                "fontWeight": {"type": "number"},
                "fontStyle": {"type": "string", "description": "a style name, e.g. Italic, Bold Italic"},
                "lineHeight": {"description": "auto, pixels, or a percentage such as \"150%\""},
                "letterSpacing": {"description": "pixels, or a percentage such as \"2%\""},
                "width": {"type": "number", "description": "wrap at this width"},
            }, "required": ["text", "fontFamily", "fontSize"], "additionalProperties": false},
            "annotations": annotations("Measure text", true, true),
        }),
    ]
}

/// A screenshot as the agent sees it: a model shows the transparent parts of a picture as black,
/// so a frame without a fill or a picture with a clear background looked broken. Transparent parts
/// are drawn over a light checkerboard instead, with a word on it; files and exports keep theirs.
/// Takes the portal's own `transparent` argument out of a screenshot's arguments: true keeps the
/// picture's alpha as the design has it (for a picture to use as an asset), with no checkerboard.
pub(super) fn wants_transparent(args: &mut Value) -> bool {
    args.as_object_mut().and_then(|o| o.remove("transparent")).and_then(|v| v.as_bool()) == Some(true)
}

pub(super) fn show_transparency(result: &mut Value) {
    use base64::Engine as _;
    let Some(content) = result.get_mut("content").and_then(Value::as_array_mut) else { return };
    let mut shown = false;
    for block in content.iter_mut() {
        if block.get("type").and_then(Value::as_str) != Some("image") || block.get("mimeType").and_then(Value::as_str) != Some("image/png") {
            continue;
        }
        let Some(data) = block.get("data").and_then(Value::as_str) else { continue };
        let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data) else { continue };
        let Ok(img) = image::load_from_memory(&bytes) else { continue };
        let mut img = img.to_rgba8();
        if img.pixels().all(|p| p[3] == 255) {
            continue;
        }
        for (x, y, p) in img.enumerate_pixels_mut() {
            let a = u32::from(p[3]);
            let under: u32 = if (x / 8 + y / 8) % 2 == 0 { 255 } else { 222 };
            for c in 0..3 {
                p[c] = u8::try_from((u32::from(p[c]) * a + under * (255 - a)) / 255).unwrap_or(255);
            }
            p[3] = 255;
        }
        let mut out = std::io::Cursor::new(Vec::new());
        if img.write_to(&mut out, image::ImageFormat::Png).is_ok() {
            block["data"] = json!(base64::engine::general_purpose::STANDARD.encode(out.into_inner()));
            shown = true;
        }
    }
    if shown {
        content.push(json!({"type": "text", "text": "Transparent parts of this screenshot are drawn over a light grey checkerboard (they are transparent in the design, not black or grey)."}));
    }
}

/// What `export` and `export_link` render with: the engine's `file.export` parameters, the
/// result's MIME type and file extension.
pub(super) fn export_params(args: &Value) -> Result<(Value, &'static str, &'static str), String> {
    let format = args.get("format").and_then(Value::as_str).unwrap_or("png").to_ascii_lowercase();
    let (mime, ext) = match format.as_str() {
        "png" => ("image/png", "png"),
        "jpg" | "jpeg" => ("image/jpeg", "jpg"),
        "webp" => ("image/webp", "webp"),
        "svg" => ("image/svg+xml", "svg"),
        "pdf" => ("application/pdf", "pdf"),
        other => return Err(format!("`format` {other} isn't one of png, jpg, webp, svg, pdf")),
    };
    let mut p = json!({"format": ext});
    for key in ["ids", "scale", "size", "quality"] {
        if let Some(v) = args.get(key).filter(|v| !v.is_null()) {
            p[key] = v.clone();
        }
    }
    Ok((p, mime, ext))
}

/// Keep what `file.export` returned for the person who connected the agent (`public`: for anyone
/// with the link); the link's details.
pub(super) fn keep_export(app: &App, user: i64, file: &str, rendered: &Value, mime: &str, ext: &str, public: bool) -> Result<Value, String> {
    use base64::Engine as _;
    let data = rendered.get("data").and_then(Value::as_str).ok_or("the export returned nothing")?;
    let data = data.split_once(',').map_or(data, |(_, b)| b);
    let bytes = base64::engine::general_purpose::STANDARD.decode(data.trim()).map_err(|e| format!("the export couldn't be read: {e}"))?;
    if public && bytes.len() > crate::exports::PUBLIC_MAX_BYTES {
        return Err(format!(
            "the export is {} MB: a public link takes at most {} MB (a smaller scale or JPG is lighter)",
            bytes.len().div_ceil(1024 * 1024),
            crate::exports::PUBLIC_MAX_BYTES / (1024 * 1024)
        ));
    }
    let name = format!("{}.{ext}", app.db.file(file)?.map(|f| f.name).unwrap_or_else(|| "Export".into()));
    let token = crate::exports::keep(&app.db, app.blobs.as_ref(), user, file, &name, mime, &bytes, public)?;
    let (path, who) = if public {
        ("p", "anyone who has the link, without signing in, for 24 hours: treat it as public")
    } else {
        ("x", "the person who connected you, signed in to the portal")
    };
    Ok(json!({
        "url": format!("{}/{path}/{token}", app.cfg.public_url),
        "name": name,
        "bytes": bytes.len(),
        "expiresInSeconds": crate::exports::EXPORT_SECS,
        "public": public,
        "who": who,
    }))
}

/// What a render thread does: the render, as an MCP tool result.
enum Work {
    /// An MCP tool (screenshot, export) and its arguments.
    Tool(&'static str, Value),
    /// `file.export` kept behind a link.
    Link { params: Value, mime: &'static str, ext: &'static str, user: i64, file: String, public: bool },
}

fn run(app: &App, doc: figcraft_engine::doc::Document, page: figcraft_engine::doc::NodeId, work: Work) -> Value {
    let mut session = Session::with_document(doc);
    if let Ok(ds) = session.ds_mut()
        && ds.doc.node(page).is_some()
    {
        ds.page = page;
    }
    let Some(_turn) = app.mcp.render_turn() else {
        return ToolResult::error("The server is busy rendering for other people: start the render again in a minute.").to_value();
    };
    match work {
        Work::Tool(name, args) => {
            let headless = Rc::new(RefCell::new(Headless::with_session(session)));
            let mut server = Server::new(Box::new(Guard { inner: headless })).with_roots(Some(Roots::none()));
            // `screenshot_clear`: a screenshot that keeps its transparency.
            let tool = if name == "screenshot_clear" { "screenshot" } else { name };
            let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}});
            let mut r = server
                .handle(msg)
                .and_then(|mut r| r.get_mut("result").map(Value::take))
                .unwrap_or_else(|| ToolResult::error("the render returned nothing").to_value());
            if name == "screenshot" {
                show_transparency(&mut r);
            }
            r
        }
        Work::Link { params, mime, ext, user, file, public } => {
            let done =
                session.execute("file.export", &params).map_err(|e| e.to_string()).and_then(|r| keep_export(app, user, &file, &r, mime, ext, public));
            match done {
                Ok(v) => ToolResult::json(&v).to_value(),
                Err(e) => ToolResult::error(e).to_value(),
            }
        }
    }
}

impl Worker {
    /// The render tools' answers: an MCP tool result.
    pub(super) fn render_tool(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        self.renders.retain(|_, j| j.done.as_ref().is_none_or(|(_, at)| at.elapsed() < KEPT));
        match name {
            "render_start" => self.render_start(args).map(|v| ToolResult::json(&v).to_value()),
            "render_result" => self.render_result(args),
            "measure_text" => self.measure_text(args).map(|v| ToolResult::json(&v).to_value()),
            other => Err(format!("unknown tool `{other}`")),
        }
    }

    fn render_start(&mut self, args: &Value) -> Result<Value, String> {
        let running = self.renders.values().filter(|j| j.done.is_none()).count();
        if running >= RUNNING {
            return Err(format!("{RUNNING} renders are running already: collect them with render_result first"));
        }
        let given = args.get("args").cloned().filter(|a| !a.is_null()).unwrap_or(json!({}));
        if !given.is_object() {
            return Err("`args` must be an object".into());
        }
        let public = args.get("public").and_then(Value::as_bool) == Some(true);
        let link = public || args.get("link").and_then(Value::as_bool) == Some(true);
        let (kind, work) = match args.get("kind").and_then(Value::as_str) {
            Some("screenshot") => {
                let mut a = given;
                let clear = wants_transparent(&mut a);
                let asked = a.get("maxSize").and_then(Value::as_f64).unwrap_or(SCREENSHOT_MAX);
                a["maxSize"] = json!(asked.min(SCREENSHOT_MAX));
                ("screenshot", Work::Tool(if clear { "screenshot_clear" } else { "screenshot" }, a))
            }
            Some("export") => {
                let (params, mime, ext) = export_params(&given)?;
                if link || matches!(ext, "svg" | "pdf") {
                    let file = self.file.clone().ok_or("Open a file first")?;
                    if public {
                        self.count_public_link()?;
                    }
                    ("export", Work::Link { params, mime, ext, user: self.user, file, public })
                } else {
                    ("export", Work::Tool("export", given))
                }
            }
            _ => return Err("`kind` must be screenshot or export".into()),
        };
        let (doc, page) = {
            let h = self.headless.borrow();
            let ds = h.session.ds().map_err(|e| e.to_string())?;
            (ds.doc.as_ref().clone(), ds.page)
        };
        let id = crate::assets::new_id()?;
        let (tx, rx) = mpsc::channel();
        let app: Arc<App> = self.app.clone();
        std::thread::Builder::new()
            .name(format!("render-{id}"))
            .spawn(move || {
                let answer = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&app, doc, page, work)))
                    .unwrap_or_else(|_| ToolResult::error("the render failed").to_value());
                let _ = tx.send(answer);
            })
            .map_err(|e| format!("couldn't start the render: {e}"))?;
        self.renders.insert(id.clone(), Job { kind, started: Instant::now(), answer: rx, done: None });
        Ok(json!({"job": id, "kind": kind, "state": "running", "next": "render_result with this job"}))
    }

    fn render_result(&mut self, args: &Value) -> Result<Value, String> {
        let id = args.get("job").and_then(Value::as_str).ok_or("`job` must be a job from render_start")?;
        let wait = Duration::from_secs_f64(args.get("wait").and_then(Value::as_f64).unwrap_or(20.0).clamp(0.0, MAX_WAIT));
        let job = self.renders.get_mut(id).ok_or("no such render job (results are kept 10 minutes)")?;
        if job.done.is_none() {
            match job.answer.recv_timeout(wait) {
                Ok(v) => job.done = Some((v, Instant::now())),
                Err(RecvTimeoutError::Timeout) => {
                    return Ok(ToolResult::json(
                        &json!({"job": id, "kind": job.kind, "state": "running", "seconds": job.started.elapsed().as_secs()}),
                    )
                    .to_value());
                }
                Err(RecvTimeoutError::Disconnected) => job.done = Some((ToolResult::error("the render stopped").to_value(), Instant::now())),
            }
        }
        Ok(job.done.as_ref().map(|(v, _)| v.clone()).unwrap_or(Value::Null))
    }

    fn measure_text(&mut self, args: &Value) -> Result<Value, String> {
        let text = args.get("text").and_then(Value::as_str).ok_or("`text` must be the text to measure")?;
        if text.chars().count() > MAX_TEXT {
            return Err(format!("`text` is longer than {MAX_TEXT} characters"));
        }
        let family = args.get("fontFamily").and_then(Value::as_str).ok_or("`fontFamily` must be a font family name")?;
        let size = args.get("fontSize").and_then(Value::as_f64).filter(|s| *s > 0.0 && *s <= 2000.0).ok_or("`fontSize` must be a size in pixels")?;
        let width = args.get("width").and_then(Value::as_f64).filter(|w| *w > 0.0);
        let mut props = json!({"fontFamily": family, "fontSize": size, "textAutoResize": if width.is_some() { "height" } else { "widthAndHeight" }});
        for key in ["fontWeight", "fontStyle", "lineHeight", "letterSpacing"] {
            if let Some(v) = args.get(key).filter(|v| !v.is_null()) {
                props[key] = v.clone();
            }
        }
        let missing = self.missing_fonts(&json!({"fontFamily": family}));
        let mut face: Option<Value> = None;
        let session = self.measurer.get_or_insert_with(Session::new);
        let mut size_of = |t: &str| -> Result<(f64, f64), String> {
            let mut p = json!({"type": "text", "text": t, "x": 0, "y": 0, "props": props});
            if let Some(w) = width {
                p["width"] = json!(w);
            }
            let made = session.execute("node.create", &p).map_err(|e| e.to_string())?;
            let id = made.get("id").and_then(Value::as_u64).ok_or("no text layer")?;
            let b = session.doc().ok().and_then(|d| d.world_bounds(figcraft_engine::doc::NodeId(id)));
            if face.is_none() {
                face = session.execute("node.get", &json!({"id": id, "fields": ["fontFamily", "fontStyle", "fontWeight"]})).ok();
            }
            let _ = session.execute("edit.delete", &json!({"ids": [id]}));
            let b = b.ok_or("the text has no size")?;
            Ok((b.width(), b.height()))
        };
        let (w, h) = size_of(text)?;
        let (_, line) = size_of("Hg")?;
        let found = session
            .execute("text.fonts", &json!({"family": family}))
            .ok()
            .is_some_and(|v| v.as_array().is_none_or(|a| !a.is_empty()) && !v.is_null());
        let lines = if line > 0.0 { (h / line).round().max(1.0) } else { 1.0 };
        let mut out = json!({"width": w, "height": h, "lines": lines, "lineHeight": line, "fontFound": found && missing.is_empty()});
        // The face it was set in, as set_properties would set it.
        if let Some(f) = face {
            out["setIn"] = f;
        }
        if !missing.is_empty() {
            out["warnings"] = json!(missing);
        }
        Ok(out)
    }
}
