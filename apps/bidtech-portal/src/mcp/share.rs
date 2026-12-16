//! Sharing the open file from an agent, as the Share dialog does: the file's one share link (read
//! it; its owners set who it lets in or turn it off) and a page's public prototype link (anyone
//! may open it without an account, full-window, filled, fitted or on a device).

use figcraft_engine::doc::NodeId;
use serde_json::{Value, json};

use super::Worker;
use crate::prototype::{self, View};
use crate::roles::Role;

/// The tools, as `tools/list` offers them.
pub(super) fn tools() -> Vec<Value> {
    vec![
        json!({
            "name": "share_link",
            "title": "File share link",
            "description": "The open file's one share link, as the Share dialog shows it: its address, the access it gives (viewer, commenter or editor) and whether it is on. Anyone with the link opens the file with that access; people who aren't signed in join as guests named after an Indonesian dish (\"Rendang (Tamu)\"), each with its own picture. Editors and owners may read it; only owners change it: `access` viewer, commenter or editor turns it on with that access, `off` turns it off (it then lets nobody in, and the same address works again when turned back on). Invitations by email are separate and unchanged.\n\nExamples: `share_link {}` reads it; `share_link {\"access\": \"commenter\"}` lets anyone with the link comment; `share_link {\"access\": \"off\"}` stops it.",
            "inputSchema": {"type": "object", "properties": {
                "access": {"type": "string", "enum": ["viewer", "commenter", "editor", "off"], "description": "owners only: the access the link gives, or off. Leave out to read it."},
            }, "additionalProperties": false},
            "annotations": super::annotations("File share link", false, true),
        }),
        json!({
            "name": "prototype_link",
            "title": "Public prototype link",
            "description": "A page's public prototype link: `<portal>/<8-character code>/<file name>/<page name>`. Anyone may open it without an account; it shows the page's prototype full-window with no header, from the page's flow start (else its first frame), clicks and scrolling working as in Present. Each page has one link (the same code every time); the names in it follow renames. Editors and owners may get it. `view`: fill (the default; the screen's width fills the window and the page scrolls), fit (the whole screen fits the window) or device (in a device frame: `device` names one, else the page's own or one that suits the screen's width). A side column the full height of a screen (a sidebar) stays in place while the rest scrolls; give it `scrollPosition: fixed` yourself for any other layer that must stay put.\n\nExamples: `prototype_link {}` for the page you are on; `prototype_link {\"page\": 12, \"view\": \"device\", \"device\": \"iPhone 17\"}`.",
            "inputSchema": {"type": "object", "properties": {
                "page": {"type": "integer", "description": "the page's id (default the page you are on; inspect_document lists pages)"},
                "view": {"type": "string", "enum": ["fill", "fit", "device"], "description": "how the link shows the prototype (default fill)"},
                "device": {"type": "string", "enum": prototype::devices().collect::<Vec<_>>(), "description": "with view device: the device frame"},
            }, "additionalProperties": false},
            "annotations": super::annotations("Public prototype link", true, true),
        }),
    ]
}

fn db_err(e: impl std::fmt::Display) -> String {
    format!("the portal couldn't do that: {e}")
}

impl Worker {
    /// The person's access to the open file, which must let them edit.
    fn editing_role(&self, file: &str) -> Result<Role, String> {
        let role = self.app.db.file_role(self.user, file).map_err(db_err)?.ok_or("You can't open this file any more")?;
        if !role.can_edit() {
            return Err("Only the file's editors and owners see its links".into());
        }
        Ok(role)
    }

    pub(super) fn share_link(&mut self, args: &Value) -> Result<Value, String> {
        let file = self.file.clone().ok_or("Open a file first")?;
        let role = self.editing_role(&file)?;
        let db = &self.app.db;
        let link = match args.get("access").and_then(Value::as_str) {
            None => {
                if role == Role::Owner {
                    Some(db.ensure_file_link(&file, self.user).map_err(db_err)?)
                } else {
                    db.file_link(&file).map_err(db_err)?
                }
            }
            Some(access) => {
                if role != Role::Owner {
                    return Err("Only the file's owners change its share link".into());
                }
                let to = match access {
                    "off" => None,
                    "viewer" => Some(Role::Viewer),
                    "commenter" => Some(Role::Commenter),
                    "editor" => Some(Role::Editor),
                    other => return Err(format!("`access` is viewer, commenter, editor or off, not `{other}`")),
                };
                let link = db.set_file_link(&file, to, self.user).map_err(db_err)?;
                db.audit(Some(self.user), "share link changed", &file, to.map_or("off", Role::id)).map_err(db_err)?;
                Some(link)
            }
        };
        Ok(match link {
            Some(l) => json!({
                "link": format!("{}/s/{}", self.app.cfg.public_url, l.token),
                "access": l.role.id(),
                "on": l.enabled,
                "guests": "people who aren't signed in join as guests named after an Indonesian dish",
            }),
            None => json!({"link": null, "on": false, "note": "The file's owners haven't shared a link to it yet."}),
        })
    }

    pub(super) fn prototype_link(&mut self, args: &Value) -> Result<Value, String> {
        let file = self.file.clone().ok_or("Open a file first")?;
        self.editing_role(&file)?;
        let (page, page_name, start) = {
            let h = self.headless.borrow();
            let doc = h.session.doc().map_err(|e| e.to_string())?;
            let page = match args.get("page") {
                None | Some(Value::Null) => doc.current_page.filter(|p| doc.node(*p).is_some()).or_else(|| doc.first_open_page()),
                Some(v) => Some(NodeId(v.as_u64().ok_or("`page` must be a page's id")?)),
            }
            .ok_or("This file has no pages")?;
            let name = doc.node(page).filter(|n| n.is_page()).map(|n| n.name.clone());
            let Some(name) = name else {
                let pages: Vec<Value> = doc.pages.iter().filter_map(|p| doc.node(*p).map(|n| json!({"id": p.0, "name": n.name}))).collect();
                return Err(format!("`page` {} isn't a page of this file; its pages: {}", page.0, Value::Array(pages)));
            };
            // Where the link starts, so a wrong start shows before anyone opens it.
            let start = match figcraft_engine::prototype_start(doc, page) {
                Some((f, flow)) => json!({
                    "id": f.0,
                    "name": doc.node(f).map(|n| n.name.clone()).unwrap_or_default(),
                    "why": if flow { "the start of the page's first flow" } else { "the page's first frame (no flow starts on a frame here: proto.flow.add {start} sets one)" },
                }),
                None => Value::Null,
            };
            (page, name, start)
        };
        let view = match args.get("view").and_then(Value::as_str) {
            None | Some("fill" | "fit" | "device") => {
                View::parse(args.get("view").and_then(Value::as_str), args.get("device").and_then(Value::as_str))
            }
            Some(other) => return Err(format!("`view` is fill, fit or device, not `{other}`")),
        };
        if let Some(d) = args.get("device").and_then(Value::as_str)
            && !prototype::devices().any(|x| x == d)
        {
            return Err(format!("`device` is one of {}", prototype::devices().collect::<Vec<_>>().join(", ")));
        }
        let db = &self.app.db;
        let link = db.ensure_proto_link(&file, page.0, &page_name, self.user).map_err(db_err)?;
        // Its HTML page is built from now on, ready by the time the link is opened.
        self.app.hub.feed().want(&file);
        let file_name = db.file(&file).map_err(db_err)?.map(|f| f.name).unwrap_or_default();
        Ok(json!({
            "link": crate::web::prototype::address(&self.app.cfg.public_url, &link, &file_name, &view),
            "page": {"id": page.0, "name": page_name},
            "view": view.id(),
            "start": start,
            "public": "anyone with the link may open it, without an account",
        }))
    }
}
