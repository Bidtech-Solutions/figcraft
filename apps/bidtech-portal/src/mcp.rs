//! Remote MCP: each MCP session (one agent, such as Claude, acting for one person under one OAuth
//! grant) gets its own worker thread with an engine session. The worker joins a file on the hub
//! with a ticket of that person, like an editor page, so the agent has exactly the person's access
//! and its edits show live to everyone in the file under "<agent> (<person>)".
//!
//! What an agent may do is narrower than the stdio MCP server: no files on this machine
//! ([`Roots::none`]), no other servers, no UI input, and only engine commands on the allowlist
//! ([`allowed`]), checked again for every step of a `command.batch`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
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

/// The tools the portal answers itself.
fn portal_tools() -> Vec<Value> {
    vec![
        json!({
            "name": "list_files",
            "description": "List the folders and design files you may open on the Bidtech portal: the top level, or inside `folder` (an id). Each has its id and your access (viewer, commenter, editor, owner).",
            "inputSchema": {"type": "object", "properties": {"folder": {"type": "integer", "description": "a folder id from an earlier list_files"}}, "additionalProperties": false},
        }),
        json!({
            "name": "create_file",
            "description": "Make a new, empty design file on the portal, at your top level or inside `folder` (you need editor access there). Returns its id; open it with open_file.",
            "inputSchema": {"type": "object", "properties": {"name": {"type": "string"}, "folder": {"type": "integer"}}, "required": ["name"], "additionalProperties": false},
        }),
        json!({
            "name": "open_file",
            "description": "Open a design file from list_files by its id and join it live: every other tool then works on it, and people who have it open see your changes as you make them. Your access is the person's who connected you.",
            "inputSchema": {"type": "object", "properties": {"file": {"type": "string", "description": "a file id from list_files or create_file"}}, "required": ["file"], "additionalProperties": false},
        }),
    ]
}

const INSTRUCTIONS: &str = "This is the Bidtech FigCraft portal. Files live on the portal, not on this computer: \
call list_files, then open_file with a file's id (or create_file) before using the other tools. You act with the access of \
the person who connected you; people in the file see your edits live. Paths on disk, other servers and UI input are not \
available.";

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
}

fn tool_error(id: &Value, text: impl Into<String>) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": ToolResult::error(text).to_value()})
}

fn tool_json(id: &Value, v: &Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": ToolResult::json(v).to_value()})
}

impl Worker {
    fn new(app: Arc<App>, user: i64, grant: i64) -> Worker {
        let headless = Rc::new(RefCell::new(Headless::with_session(Session::new())));
        let server = Server::new(Box::new(Guard { inner: headless.clone() })).with_roots(Some(Roots::none()));
        Worker { app, user, grant, agent: "Claude".into(), headless, server, file: None }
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
                    tools.extend(portal_tools());
                }
                Some(r)
            }
            "tools/call" => Some(self.tool(&id, msg)),
            _ => self.server.handle(msg),
        }
    }

    fn tool(&mut self, id: &Value, msg: Value) -> Value {
        let name = msg.pointer("/params/name").and_then(Value::as_str).unwrap_or("").to_string();
        let args = msg.pointer("/params/arguments").cloned().unwrap_or(json!({}));
        let portal = match name.as_str() {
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
        if !ALLOWED_TOOLS.contains(&name.as_str()) {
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
        let r = self.server.handle(msg).unwrap_or(Value::Null);
        self.confirm();
        r
    }

    fn live(&self) -> bool {
        let h = self.headless.borrow();
        h.session.live().status == figcraft_engine::live::Status::Live
    }

    /// Wait (a while) until the server has confirmed the agent's changes.
    fn confirm(&mut self) {
        let start = Instant::now();
        while start.elapsed() < CONFIRM {
            self.poll();
            let stage = self.headless.borrow().session.live_summary().pointer("/upload/stage").and_then(Value::as_str).map(str::to_string);
            if !self.live() || matches!(stage.as_deref(), None | Some("saved")) {
                return;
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
                return Ok(json!({"file": file, "name": name, "access": role.id()}));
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
}

impl Sessions {
    fn open(&self) -> std::sync::MutexGuard<'_, HashMap<String, Handle>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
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
            let mut w = Worker::new(a.clone(), user, grant);
            let mut last = Instant::now();
            loop {
                match rx.recv_timeout(Duration::from_millis(200)) {
                    Ok(Job::Message(m, reply)) => {
                        last = Instant::now();
                        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| w.handle(m))).unwrap_or_else(|_| {
                            log::error!("an MCP worker's request panicked");
                            None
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
    use super::allowed;
    use serde_json::json;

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
