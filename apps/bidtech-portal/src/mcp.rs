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
use figcraft_engine::file_access::Roots;
use figcraft_mcp::{Backend, Headless, Server, ToolResult};
use serde_json::{Value, json};
use tokio::sync::oneshot;

use crate::browse;
use crate::roles::Role;
use crate::web::App;

/// MCP sessions per person, and in all.
const PER_USER: usize = 4;
const IN_ALL: usize = 32;
/// A session nobody used for this long ends.
const IDLE: Duration = Duration::from_secs(30 * 60);
/// How long a worker's ticket to a file works (opening the file again makes a new one).
const TICKET_SECS: i64 = 12 * 3600;
/// How long a tool call waits for the server to confirm the agent's changes.
const CONFIRM: Duration = Duration::from_secs(15);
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
/// The longest `opId`.
const MAX_OP_ID: usize = 64;
/// Tools that only read: no `saved` status after them, no cursor.
const READ_ONLY_TOOLS: &[&str] =
    &["list_commands", "inspect_document", "get_node", "design_context", "screenshot", "export", "export_assets", "wait_for_changes", "select"];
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
    "motion.",
    "node.",
    "object.",
    "page.",
    "paint.",
    "proto.",
    "section.",
    "select.",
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
const ALLOWED_EXACT: &[&str] = &["command.batch", "file.export", "file.exportAssets", "collab.peers", "version.list", "version.compare"];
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
            "name": "list_files",
            "title": "List files",
            "description": "List the folders and design files you may open on the Bidtech portal: the top level, or inside `folder` (an id). Each has its id and your access (viewer, commenter, editor, owner).",
            "inputSchema": {"type": "object", "properties": {"folder": {"type": "integer", "description": "a folder id from an earlier list_files"}}, "additionalProperties": false},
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
            "description": "Open a design file from list_files by its id and join it live: every other tool then works on it, and people who have it open see your changes as you make them. Your access is the person's who connected you.",
            "inputSchema": {"type": "object", "properties": {"file": {"type": "string", "description": "a file id from list_files or create_file"}}, "required": ["file"], "additionalProperties": false},
            "annotations": annotations("Open file", true, true),
        }),
    ]
}

fn op_id_schema() -> Value {
    json!({"type": "string", "maxLength": MAX_OP_ID, "description": "Any unique text for this change. Call again with the same opId after a lost answer: if the first call ran, its answer comes back and nothing runs twice."})
}

/// `tools/list` as agents here see it: the offered tools, with `opId` on those that change the
/// design and `document` described as the portal takes it.
fn adjust_tool(t: &mut Value) {
    let name = t.get("name").and_then(Value::as_str).unwrap_or("").to_string();
    let Some(props) = t.pointer_mut("/inputSchema/properties").and_then(Value::as_object_mut) else { return };
    if let Some(d) = props.get_mut("document") {
        d["description"] = json!("Leave out: you work on the file you opened. Its id or figcraft://file/<id> also works.");
    }
    if !READ_ONLY_TOOLS.contains(&name.as_str()) {
        props.insert("opId".into(), op_id_schema());
    }
    if name == "screenshot"
        && let Some(m) = props.get_mut("maxSize")
    {
        m["description"] = json!(format!("Largest side in pixels (default and most {SCREENSHOT_MAX})"));
    }
}

const INSTRUCTIONS: &str = "This is the Bidtech FigCraft portal. Files live on the portal, not on this computer: \
call list_files, then open_file with a file's id (or create_file) before using the other tools. You act with the access of \
the person who connected you; people in the file see your edits live. Paths on disk, other servers and UI input are not \
available.\n\
- Saving: changes save to the portal automatically. A call that changes the design ends with `{\"saved\": true}` once the \
server has them; `saved: false` with a `stage` means they are still on their way.\n\
- Retrying: give a call that changes the design an `opId` (any unique text). If the answer is lost (a dropped connection, \
a gateway error), call again with the same `opId`: when the first call already ran, you get its answer and nothing runs \
twice.\n\
- `document`: you work on one file at a time, the one you opened; leave `document` out, or pass the file's id or its \
link figcraft://file/<id>.\n\
- Pictures for yourself: screenshot is capped at 1400 pixels on its longest side. For a frame full of photos, \
export with {\"format\": \"jpg\", \"quality\": 80} is much smaller. Render one section at a time on long pages.";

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
        Worker { app, user, grant, agent: "Claude".into(), headless, server, file: None, answers: VecDeque::new(), tag }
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
                }
                Some(r)
            }
            "tools/call" => Some(self.tool(&id, msg)),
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
        let r = self.run_tool(id, &name, args, &mut msg);
        let ok = r.get("error").is_none() && r.pointer("/result/isError") != Some(&json!(true));
        log::info!("mcp {} {name}: {} ms, {}", self.tag, start.elapsed().as_millis(), if ok { "ok" } else { "error" });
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
            "list_files" => Some(self.list_files(&args)),
            "create_file" => Some(self.create_file(&args)),
            "open_file" => Some(self.open_file(&args)),
            _ => None,
        };
        if let Some(r) = portal {
            return match r {
                Ok(v) => tool_json(id, &v),
                Err(e) => tool_error(id, e),
            };
        }
        if !ALLOWED_TOOLS.contains(&name) {
            return json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32602, "message": format!("unknown tool `{name}`")}});
        }
        if name != "list_commands" {
            if self.file.is_none() {
                return tool_error(id, "Open a file first: list_files, then open_file with its id.");
            }
            if !self.live() {
                return tool_error(id, "You are no longer in the file (your access changed, or the connection ended): call open_file again.");
            }
        }
        if let Err(e) = self.own_document(&mut args) {
            return tool_error(id, e);
        }
        if name == "screenshot" {
            let asked = args.get("maxSize").and_then(Value::as_f64).unwrap_or(SCREENSHOT_MAX);
            args["maxSize"] = json!(asked.min(SCREENSHOT_MAX));
        }
        msg["params"]["arguments"] = args;
        let mut r = if RENDER_TOOLS.contains(&name) {
            let app = self.app.clone();
            let Some(_turn) = app.mcp.render_turn() else {
                return tool_error(
                    id,
                    "The server is busy rendering for other people: try again in a minute, or ask for a smaller picture (maxSize).",
                );
            };
            self.server.handle(msg.take()).unwrap_or(Value::Null)
        } else {
            self.server.handle(msg.take()).unwrap_or(Value::Null)
        };
        if !READ_ONLY_TOOLS.contains(&name) {
            let saved = self.confirm();
            if let Some(content) = r.pointer_mut("/result/content").and_then(Value::as_array_mut) {
                content.push(json!({"type": "text", "text": saved.to_string()}));
            }
        }
        r
    }

    /// Take `document` off `args` when it names the open file (its portal id, its link, or the
    /// engine's own id for it): the worker holds that file only. Another file is refused.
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

    /// Wait (a while) until the server has confirmed the agent's changes: `{"saved": true}`, or
    /// `{"saved": false, "stage": …}` with how far they got.
    fn confirm(&mut self) -> Value {
        let start = Instant::now();
        loop {
            self.poll();
            let upload = self.headless.borrow().session.live_summary().get("upload").cloned();
            let stage = upload.as_ref().and_then(|u| u.get("stage")).and_then(Value::as_str);
            if matches!(stage, None | Some("saved")) {
                return json!({"saved": true});
            }
            if !self.live() || start.elapsed() >= CONFIRM {
                let mut v = upload.unwrap_or(Value::Null);
                v["saved"] = json!(false);
                if !self.live() {
                    v["note"] = json!("you left the file before the server confirmed these changes: call open_file again and check them");
                }
                return v;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn poll(&mut self) {
        if self.file.is_some() {
            let mut h = self.headless.borrow_mut();
            while h.session.live_poll() && h.session.live_backlog() {}
            h.session.live_sync();
        }
    }

    fn list_files(&mut self, args: &Value) -> Result<Value, String> {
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

    fn create_file(&mut self, args: &Value) -> Result<Value, String> {
        let name = crate::db::clean_name(args.get("name").and_then(Value::as_str).unwrap_or(""))?;
        let folder = args.get("folder").and_then(Value::as_i64);
        let made = crate::web::files::add_document(&self.app, self.user, folder, &name, crate::web::files::blank(false, &name))?;
        let id = made.ok_or("you can't add files there")?;
        Ok(json!({"id": id, "name": name}))
    }

    fn open_file(&mut self, args: &Value) -> Result<Value, String> {
        let file = args.get("file").and_then(Value::as_str).ok_or("`file` must be a file id")?.to_string();
        let db = &self.app.db;
        let (role, link) = browse::open_role(db, self.user, &file)?.ok_or("no such file, or you don't have access")?;
        let name = db.file(&file)?.map(|f| f.name).unwrap_or_default();
        let person = db.user(self.user)?.map(|u| u.name).unwrap_or_default();
        let token = db.create_mcp_ticket(&file, self.user, link, self.grant, TICKET_SECS)?;
        db.audit(Some(self.user), "agent opened file", &file, &self.agent)?;
        self.leave();
        // A fresh engine session per file: nothing of the last one lingers.
        let mut session = Session::new();
        session.execute("pref.userName", &json!({"name": format!("{} ({person})", self.agent)})).map_err(|e| e.to_string())?;
        *self.headless.borrow_mut() = Headless::with_session(session);
        let invite = Invite::new(format!("127.0.0.1:{}", self.app.hub.addr().port()), &file, &token).link();
        self.headless.borrow_mut().session.execute("collab.join", &json!({"link": invite})).map_err(|e| e.to_string())?;
        self.file = Some(file.clone());
        let start = Instant::now();
        loop {
            self.poll();
            let (live, failed) = {
                let h = self.headless.borrow();
                let l = h.session.live();
                (l.status == figcraft_engine::live::Status::Live && l.syncing(), matches!(l.status, figcraft_engine::live::Status::Failed { .. }))
            };
            if live {
                return Ok(json!({"file": file, "name": name, "access": role.id(), "document": format!("{}{file}", Session::FILE_LINK_PREFIX)}));
            }
            if failed || start.elapsed() > Duration::from_secs(30) {
                self.file = None;
                return Err("couldn't join the file: try again".into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn leave(&mut self) {
        if self.file.take().is_some() {
            let _ = self.headless.borrow_mut().session.execute("collab.leave", &json!({}));
        }
    }
}

enum Job {
    Message(Value, oneshot::Sender<Option<Value>>),
    Stop,
}

struct Handle {
    user: i64,
    grant: i64,
    jobs: mpsc::Sender<Job>,
}

/// The MCP sessions open now.
#[derive(Default)]
pub struct Sessions {
    open: Mutex<HashMap<String, Handle>>,
    /// Renders running now, across sessions ([`RENDERS_AT_ONCE`]).
    renders: Mutex<usize>,
    render_done: Condvar,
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

    /// Start a session for `user` under `grant`: its id. Refused past the limits.
    pub fn start(app: &Arc<App>, user: i64, grant: i64) -> Result<String, String> {
        let id = crate::secret::token()?;
        let (tx, rx) = mpsc::channel();
        {
            let mut open = app.mcp.open();
            if open.len() >= IN_ALL || open.values().filter(|h| h.user == user).count() >= PER_USER {
                return Err("too many agent sessions are open: close one, or wait for idle ones to end".into());
            }
            open.insert(id.clone(), Handle { user, grant, jobs: tx });
        }
        let (a, sid) = (app.clone(), id.clone());
        let spawned = std::thread::Builder::new().name("mcp-worker".into()).spawn(move || {
            let mut w = Worker::new(a.clone(), user, grant, &sid);
            let mut last = Instant::now();
            loop {
                match rx.recv_timeout(Duration::from_millis(200)) {
                    Ok(Job::Message(m, reply)) => {
                        last = Instant::now();
                        // The client gave up waiting (its connection closed) before this request's
                        // turn: don't run it, so its retry doesn't queue behind work nobody reads.
                        if reply.is_closed() {
                            log::info!("mcp {}: skipped a request whose client had left", w.tag);
                            continue;
                        }
                        let id = m.get("id").cloned().filter(|i| !i.is_null());
                        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| w.handle(m))).unwrap_or_else(|_| {
                            log::error!("mcp {}: a request panicked", w.tag);
                            // A request (it has an id) always gets an answer.
                            id.map(|id| json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32603, "message": "internal error: the request failed on the server"}}))
                        });
                        let _ = reply.send(r);
                    }
                    Ok(Job::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => {
                        w.poll();
                        if last.elapsed() > IDLE {
                            break;
                        }
                    }
                }
            }
            w.leave();
            a.mcp.open().remove(&sid);
        });
        if let Err(e) = spawned {
            app.mcp.open().remove(&id);
            return Err(format!("can't start an agent session: {e}"));
        }
        Ok(id)
    }

    /// Hand `msg` to session `id` if it belongs to `grant`: its answer comes on the receiver.
    pub fn send(&self, id: &str, grant: i64, msg: Value) -> Option<oneshot::Receiver<Option<Value>>> {
        let open = self.open();
        let h = open.get(id).filter(|h| h.grant == grant)?;
        let (tx, rx) = oneshot::channel();
        h.jobs.send(Job::Message(msg, tx)).ok()?;
        Some(rx)
    }

    /// End session `id` if it belongs to `grant`.
    pub fn end(&self, id: &str, grant: i64) -> bool {
        let open = self.open();
        open.get(id).filter(|h| h.grant == grant).is_some_and(|h| h.jobs.send(Job::Stop).is_ok())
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

    /// How many sessions are open (tests).
    pub fn count(&self) -> usize {
        self.open().len()
    }
}

#[cfg(test)]
mod tests {
    use super::{allowed, names_open_file, take_op_id};
    use serde_json::json;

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
