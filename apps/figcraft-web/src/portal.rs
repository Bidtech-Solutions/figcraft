//! Portal mode (Bidtech's portal, `apps/bidtech-portal`): the portal serves this page for one file
//! and names it in meta tags:
//!
//! - `bidtech-join`: the invite link to the file, with a ticket for this page only;
//! - `bidtech-user`: the signed-in person's name, which signs their edits and comments.
//!
//! - `bidtech-home`: the portal's home page, where Home and closing the file go;
//! - `bidtech-csrf`, `bidtech-folder`: what keeping a new document as a portal file takes.
//! - `bidtech-fonts`: the organisation's font files, paths on this site separated by spaces, which
//!   the page loads (`text.loadFont`) so text looks as it does for everyone else.
//!
//! The page then starts with no document and joins that file straight away. The Join dialog is
//! skipped: it would show the link, and with it the ticket. The link is followed only when it
//! names the page's own server (`figcraft-server`), so a page can't send its people elsewhere.
//!
//! Every file lives on the portal, so the page keeps no document of its own ([`Guard`]): a
//! document made or opened here (a new design or board, a file from the computer, the tab bar's
//! +) is sent to the portal as a new file and opened from there, and Home goes back to the
//! portal's home page.
//!
//! A page's prototype link (`/<code>/<file>/<page>`) is served differently: `bidtech-present`
//! names the prototype's file (a path on this site) and `bidtech-present-view` how it shows
//! ([`prototype_view`]); the page then only presents it, full-window with no bars, like the
//! website it stands for. `bidtech-fonts` names the fonts it loads ([`PrototypeFonts`]).

#[cfg(target_arch = "wasm32")]
use std::cell::RefCell;
use std::collections::BTreeSet;
#[cfg(target_arch = "wasm32")]
use std::rc::Rc;

#[cfg(target_arch = "wasm32")]
use figcraft_ui_egui::present::{PresentScale, PresentView};

use figcraft_collab_net::{Endpoint, Invite};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Portal {
    /// The invite link to join.
    pub join: String,
    /// The name to work under (empty: keep the one the browser has).
    pub user: String,
    /// The portal's home page, a path on this site.
    pub home: String,
    /// The page's CSRF token for the portal.
    pub csrf: String,
    /// The folder a new document goes to (empty: the person's top level).
    pub folder: String,
    /// The file's share page for its Share dialog, a path on this site (the dialog adds the page
    /// shown, for its prototype link); empty when this person may not edit the file.
    pub share: String,
    /// The organisation's font files to load, paths on this site.
    pub fonts: Vec<String>,
}

impl Portal {
    /// Portal mode, when the page asks for it: `meta` reads a meta tag's content, `page_server` is
    /// the page's own server ([`crate::query::page_server`]).
    pub fn read(meta: impl Fn(&str) -> Option<String>, page_server: &str) -> Option<Portal> {
        let join = meta("bidtech-join")?.trim().to_string();
        let invite = Invite::parse(&join).ok()?;
        let (own, _) = Endpoint::parse(page_server).ok()?;
        if invite.server.url() != own.url() {
            log::warn!("the page's join link names another server; not joining");
            return None;
        }
        let user: String = meta("bidtech-user").unwrap_or_default().trim().chars().filter(|c| !c.is_control()).take(100).collect();
        // A path on this site only (`//elsewhere` is another site).
        let home = meta("bidtech-home").map(|h| h.trim().to_string()).filter(|h| on_this_site(h)).unwrap_or_else(|| "/".into());
        let csrf = meta("bidtech-csrf").unwrap_or_default().trim().to_string();
        let folder = meta("bidtech-folder").unwrap_or_default().trim().to_string();
        let share = meta("bidtech-share").map(|h| h.trim().to_string()).filter(|h| on_this_site(h)).unwrap_or_default();
        let fonts = meta("bidtech-fonts").unwrap_or_default().split_whitespace().filter(|p| on_this_site(p)).take(200).map(str::to_string).collect();
        Some(Portal { join, user, home, csrf, folder, share, fonts })
    }

    /// Where a document named `name` is sent to become a portal file.
    pub fn upload_url(&self, name: &str) -> String {
        let mut url = format!("{}/api/files?name={}", self.home.trim_end_matches('/'), query_encode(name));
        if !self.folder.is_empty() {
            url.push_str(&format!("&folder={}", query_encode(&self.folder)));
        }
        url
    }
}

/// A path on this site (`//elsewhere` is another site).
fn on_this_site(path: &str) -> bool {
    path.starts_with('/') && !path.starts_with("//")
}

/// `s` for a query string (RFC 3986 unreserved characters kept, the rest percent-encoded).
fn query_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Where the page's file stands on the server, as the header says it ([`save_state`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveState {
    /// Not in the file yet.
    Connecting,
    /// Changes are on their way, or waiting for the server to confirm them.
    Saving,
    /// The server has every change.
    Saved,
    /// Not connected; `unsent` changes the server hasn't confirmed (they stay in the page and go
    /// when the connection is back, if the page stays open).
    Offline { unsent: usize },
}

impl SaveState {
    /// Leaving now would lose changes the server doesn't have.
    pub fn unsaved(self) -> bool {
        match self {
            SaveState::Saving => true,
            SaveState::Offline { unsent } => unsent > 0,
            SaveState::Connecting | SaveState::Saved => false,
        }
    }
}

/// The save state from the file's live session: `live` (connected and in it), `joined` (it was
/// in the file at some point) and its `upload` as `collab.peers` gives it (`stage`, and `changes`
/// for the stages that count them).
pub fn save_state(live: bool, joined: bool, upload: &serde_json::Value) -> SaveState {
    let changes = upload.get("changes").and_then(serde_json::Value::as_u64).map_or(0, |c| usize::try_from(c).unwrap_or(usize::MAX));
    match upload.get("stage").and_then(serde_json::Value::as_str) {
        Some("retrying") => SaveState::Offline { unsent: changes },
        // Stopped: what wasn't confirmed isn't on the server. At least one change is at stake.
        Some("failed") => SaveState::Offline { unsent: changes.max(1) },
        _ if !live => {
            if joined {
                SaveState::Offline { unsent: changes }
            } else {
                SaveState::Connecting
            }
        }
        Some("preparing" | "uploading" | "waiting") => SaveState::Saving,
        _ => SaveState::Saved,
    }
}

/// What the page does next ([`Guard::step`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Stay,
    /// Back to the portal's home page.
    Home,
    /// Send this document (its `DocState::uid`) to the portal as a new file.
    Keep(u64),
}

/// Keeps the page to its one portal file. One thing at a time: while a document is on its way or
/// the page is leaving, nothing else starts.
#[derive(Debug, Default)]
pub struct Guard {
    /// The portal's file in this page, from the moment it joined. It is never sent as a new file,
    /// even when its session ends (access taken away): that would hand a copy to someone who just
    /// lost it.
    file: Option<u64>,
    /// Documents already sent (or tried): each once.
    seen: BTreeSet<u64>,
    busy: bool,
}

impl Guard {
    /// After a frame: `home` is whether the app shows its own home screen, `docs` the open
    /// documents and `synced` those a live session syncs.
    pub fn step(&mut self, home: bool, docs: &[u64], synced: &[u64]) -> Step {
        if self.file.is_none() {
            self.file = synced.first().copied();
        }
        if self.busy {
            return Step::Stay;
        }
        let new = docs.iter().copied().find(|u| Some(*u) != self.file && !synced.contains(u) && !self.seen.contains(u));
        if let Some(uid) = new {
            self.seen.insert(uid);
            self.busy = true;
            return Step::Keep(uid);
        }
        // Not before the file is in: the page starts on the home screen while it joins.
        if home && self.file.is_some() {
            self.busy = true;
            return Step::Home;
        }
        Step::Stay
    }

    /// Sending a document failed, or leaving was called off: the page carries on (a document
    /// tried isn't sent again).
    pub fn resume(&mut self) {
        self.busy = false;
    }

    /// The portal's file in this page, once joined.
    pub fn file(&self) -> Option<u64> {
        self.file
    }
}

/// How a page's prototype link shows its prototype (`view`: `bidtech-present-view`): `fit` the
/// whole frame in the window; `device` on its device; anything else (`fill`, the default) fills
/// the window's width and scrolls down, as a web page does. Never with the presenter's bars.
#[cfg(target_arch = "wasm32")]
pub fn prototype_view(v: &mut PresentView, view: Option<&str>) {
    let (scale, device_frame) = match view.map(str::trim) {
        Some("fit") => (PresentScale::Fit, false),
        Some("device") => (PresentScale::Fit, true),
        _ => (PresentScale::FitWidth, false),
    };
    *v = PresentView { scale, device_frame, hide_ui: true, comments: false, inspect: false, ..PresentView::default() };
}

/// The organisation's fonts a prototype page loads, as they arrive (the browser build only: the
/// native build of this crate is for its tests).
#[cfg(target_arch = "wasm32")]
pub struct PrototypeFonts {
    arrived: Rc<RefCell<Vec<Vec<u8>>>>,
}

#[cfg(target_arch = "wasm32")]
impl PrototypeFonts {
    /// Fetch the fonts `meta` (`bidtech-fonts`: paths on this site separated by spaces) names.
    pub fn start(meta: &str, ctx: &egui::Context) -> Self {
        let arrived: Rc<RefCell<Vec<Vec<u8>>>> = Rc::default();
        for path in meta.split_whitespace().filter(|p| on_this_site(p)).take(200) {
            let (path, into, ctx) = (path.to_string(), arrived.clone(), ctx.clone());
            wasm_bindgen_futures::spawn_local(async move {
                match crate::web::fetch_bytes(path.clone(), path.clone()).await {
                    Ok(bytes) => {
                        into.borrow_mut().push(bytes);
                        ctx.request_repaint();
                    }
                    Err(e) => log::warn!("font {path} not loaded: {e}"),
                }
            });
        }
        Self { arrived }
    }

    /// Load the fonts that arrived since the last frame.
    pub fn frame(&self, fig: &mut figcraft_ui_egui::FigApp) {
        let fonts: Vec<Vec<u8>> = std::mem::take(&mut *self.arrived.borrow_mut());
        for bytes in fonts {
            use base64::Engine as _;
            if let Err(e) =
                fig.session.execute("text.loadFont", &serde_json::json!({"data": base64::engine::general_purpose::STANDARD.encode(&bytes)}))
            {
                log::warn!("a font of the organisation's library didn't load: {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SERVER: &str = "wss://figcraft.example.id/ws/";

    fn link(server: &str) -> String {
        format!("figcraft://join?server={server}&file=f1&token={}", "T".repeat(43))
    }

    fn page(join: &str, user: &str) -> impl Fn(&str) -> Option<String> {
        let (join, user) = (join.to_string(), user.to_string());
        move |name| match name {
            "bidtech-join" => Some(join.clone()),
            "bidtech-user" => Some(user.clone()),
            _ => None,
        }
    }

    #[test]
    fn a_portal_page_joins_its_own_server_s_file_under_the_account_s_name() {
        let p = Portal::read(page(&link(SERVER), " Ada\u{7} "), SERVER).unwrap();
        assert_eq!((p.join, p.user.as_str()), (link(SERVER), "Ada"));
    }

    #[test]
    fn home_and_the_folder_come_from_the_page_and_home_stays_on_this_site() {
        let meta = |home: &'static str| {
            move |name: &str| match name {
                "bidtech-join" => Some(link(SERVER)),
                "bidtech-home" => Some(home.to_string()),
                "bidtech-folder" => Some("12".to_string()),
                "bidtech-share" => Some(home.to_string()),
                _ => None,
            }
        };
        let p = Portal::read(meta("/"), SERVER).unwrap();
        assert_eq!(p.upload_url("Poster v2"), "/api/files?name=Poster%20v2&folder=12");
        assert_eq!(Portal::read(meta("//elsewhere.example/"), SERVER).unwrap().home, "/");
        assert_eq!(Portal::read(meta("https://elsewhere.example/"), SERVER).unwrap().home, "/");
        // The Share dialog's page too.
        assert_eq!(Portal::read(meta("//elsewhere.example/"), SERVER).unwrap().share, "");
        assert_eq!(Portal::read(meta("/file/a/share?embed=1"), SERVER).unwrap().share, "/file/a/share?embed=1");
        // Fonts come from this site only.
        let fonts = |list: &'static str| {
            move |name: &str| match name {
                "bidtech-join" => Some(link(SERVER)),
                "bidtech-fonts" => Some(list.to_string()),
                _ => None,
            }
        };
        assert_eq!(
            Portal::read(fonts("/fonts/a  /fonts/b //evil.example/f https://evil.example/f"), SERVER).unwrap().fonts,
            ["/fonts/a", "/fonts/b"]
        );
    }

    #[test]
    fn the_portal_file_is_never_sent_as_a_new_one() {
        let mut g = Guard::default();
        assert_eq!(g.step(false, &[1], &[1]), Step::Stay);
        // Its session ended (access taken away): it stays this page's file, not a new document.
        assert_eq!(g.step(false, &[1], &[]), Step::Stay);
        assert_eq!(g.file(), Some(1));
    }

    #[test]
    fn new_documents_go_to_the_portal_one_at_a_time_and_once() {
        let mut g = Guard::default();
        g.step(false, &[1], &[1]);
        assert_eq!(g.step(false, &[1, 2, 3], &[1]), Step::Keep(2));
        assert_eq!(g.step(false, &[1, 2, 3], &[1]), Step::Stay, "one on its way");
        g.resume();
        assert_eq!(g.step(false, &[1, 2, 3], &[1]), Step::Keep(3), "the failed one isn't sent again");
        g.resume();
        // A tab another live session syncs (a branch) is a portal file already.
        assert_eq!(g.step(false, &[1, 2, 3, 4], &[1, 4]), Step::Stay);
    }

    #[test]
    fn home_goes_to_the_portal_once_the_file_is_in() {
        let mut g = Guard::default();
        assert_eq!(g.step(true, &[], &[]), Step::Stay, "the page starts on the home screen while it joins");
        g.step(false, &[1], &[1]);
        assert_eq!(g.step(true, &[1], &[1]), Step::Home);
        assert_eq!(g.step(true, &[1], &[1]), Step::Stay, "leaving");
    }

    #[test]
    fn the_header_says_saved_only_once_the_server_has_every_change() {
        use serde_json::json;
        assert_eq!(save_state(false, false, &json!(null)), SaveState::Connecting);
        assert_eq!(save_state(true, true, &json!({ "stage": "saved" })), SaveState::Saved);
        assert_eq!(save_state(true, true, &json!(null)), SaveState::Saved, "nothing sent yet");
        assert_eq!(save_state(true, true, &json!({ "stage": "waiting", "changes": 3 })), SaveState::Saving);
        let dropped = save_state(false, true, &json!({ "stage": "retrying", "attempt": 2, "changes": 3 }));
        assert_eq!(dropped, SaveState::Offline { unsent: 3 });
        assert!(dropped.unsaved());
        // Offline with nothing to send: leaving loses nothing.
        assert!(!save_state(false, true, &json!({ "stage": "retrying", "attempt": 1, "changes": 0 })).unsaved());
        assert!(save_state(false, true, &json!({ "stage": "failed", "reason": "gone" })).unsaved());
        assert!(save_state(true, true, &json!({ "stage": "waiting", "changes": 1 })).unsaved());
        assert!(!save_state(true, true, &json!({ "stage": "saved" })).unsaved());
    }

    #[test]
    fn a_link_to_another_server_is_not_followed() {
        assert!(Portal::read(page(&link("wss://elsewhere.example/ws/"), "Ada"), SERVER).is_none());
        assert!(Portal::read(page("not a link", "Ada"), SERVER).is_none());
        assert!(Portal::read(|_| None, SERVER).is_none(), "an ordinary page");
    }
}
