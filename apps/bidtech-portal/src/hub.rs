//! The collaboration hub with the portal's authorization: [`PortalBackend`] keeps files exactly as
//! figcraft-server's [`Store`] does, but lets people in only with a portal ticket, and lets only the
//! portal itself manage files ([`HubClient`], over this machine's loopback with a secret that
//! lives in this process only).
//!
//! What the hub refuses that a figcraft-server allows: the store's own share links and owner
//! tokens, join codes, the team list and publishing to it, publishing without a key, team
//! libraries, the plugin directory, reports, and every operator request but those below. The
//! trait's defaults refuse most of them; nothing here delegates them to the store.

use std::net::{IpAddr, SocketAddr, TcpListener};
use std::sync::Arc;
use std::time::Duration;

use figcraft_collab::message::{Admin, AdminReply, ClientMsg, FileInfo, HostInfo};
use figcraft_collab::{Change, Server};
use figcraft_collab_net::hub::{Admission, Backend, Closing, Handled, Hosting, OpenFile};
use figcraft_collab_net::{Endpoint, NetLimits};
use figcraft_server::config::Config;
use figcraft_server::store::Store;

use crate::db::Db;
use crate::proto_html::Feed;
use crate::secret;

/// The store wrapped with the portal's rules (see the module docs).
pub struct PortalBackend {
    store: Store,
    db: Arc<Db>,
    /// The portal's managing secret.
    key: String,
    /// Files with prototype links get their pages built from each change.
    feed: Feed,
}

impl PortalBackend {
    pub fn new(store: Store, db: Arc<Db>, key: String, feed: Feed) -> Self {
        Self { store, db, key, feed }
    }

    fn admission(&self, file: &str, token: &str) -> Result<Admission, String> {
        const INVALID: &str = "this link to the file isn't valid any more: open the file again from the portal";
        let Some(ticket) = self.db.ticket(token)? else {
            // A guest's, who opened the file's share link without signing in.
            let t = self.db.guest_ticket(token)?.ok_or(INVALID)?;
            if t.file != file {
                return Err(INVALID.into());
            }
            let role = self.db.guest_ticket_role(&t)?.ok_or("the share link you opened this file with doesn't work any more")?;
            self.db.set_guest_admitted(t.id, Some(role))?;
            return Ok(Admission { access: role.access(), link: Some(t.link()) });
        };
        if ticket.file != file {
            return Err(INVALID.into());
        }
        let role = self.db.ticket_role(&ticket)?.ok_or("you don't have access to this file any more")?;
        self.db.set_admitted(ticket.id, Some(role))?;
        Ok(Admission { access: role.access(), link: Some(ticket.link()) })
    }
}

impl Backend for PortalBackend {
    fn admit(&mut self, file: &str, token: &str) -> Result<Admission, String> {
        self.admission(file, token).map_err(|e| {
            if e.starts_with("database:") {
                log::error!("admitting someone to {file}: {e}");
                "the portal couldn't check your access: try again in a moment".to_string()
            } else {
                e
            }
        })
    }

    fn open(&mut self, file: &str) -> Result<Server, String> {
        self.store.open(file)
    }

    fn changed(&mut self, file: &str, server: &mut Server) {
        self.store.changed(file, server);
        self.feed.changed(file, server.document());
    }

    fn flush(&mut self) -> Vec<String> {
        self.store.flush()
    }

    fn room(&mut self, file: &str, server: &Server, bytes: usize) -> Result<(), String> {
        self.store.room(file, server, bytes)
    }

    fn idle(&mut self, file: &str, server: &mut Server) -> bool {
        self.store.idle(file, server)
    }

    fn stop(&mut self, open: Vec<(&str, &mut Server)>) {
        self.store.stop(open);
    }

    fn manage(&mut self, key: &str) -> Result<(), String> {
        if secret::same(key, &self.key) { Ok(()) } else { Err("this server is managed by its portal".into()) }
    }

    fn admin(&mut self, ip: IpAddr, req: Admin, open: &dyn Fn(&str) -> Option<OpenFile>) -> Handled {
        let failed = |reason: &str| Handled::from(AdminReply::Failed { reason: reason.to_string() });
        // The portal runs on this machine: the secret alone never manages from elsewhere.
        if !ip.is_loopback() {
            log::warn!("event=refused ip={ip} reason=manage_from_elsewhere");
            return failed("files are managed through the portal");
        }
        match req {
            Admin::Publish { name, snapshot } => match self.store.publish(&name, &snapshot) {
                // The store's own links are never used: tickets let people in.
                Ok((file, edit, view)) => AdminReply::Published { file, edit, view }.into(),
                Err(reason) => AdminReply::Failed { reason }.into(),
            },
            Admin::Files => AdminReply::Files(self.store.list(open)).into(),
            Admin::Rename { file, name } => {
                self.store.rename(&file, &name).map_or_else(|reason| AdminReply::Failed { reason }.into(), |()| AdminReply::Done.into())
            }
            // A ticket's sessions (`t-<id>`): disconnected; the store has nothing to forget.
            Admin::Revoke { file, link } if link.starts_with("t-") || link.starts_with("g-") => {
                Handled { reply: AdminReply::Done, revoked: vec![(file, link)], removed: None, blocked: None }
            }
            Admin::Remove { file } => {
                let reply = match self.store.remove(&file) {
                    Ok(()) => AdminReply::Done,
                    Err(reason) => AdminReply::Failed { reason },
                };
                Handled { reply, revoked: Vec::new(), removed: Some(file), blocked: None }
            }
            _ => failed("not through the portal"),
        }
    }

    // Everyone signed in: no per-address limits (an office behind one address would share them).
    fn connect(&mut self, _ip: IpAddr) -> Result<(), String> {
        Ok(())
    }

    fn message(&mut self, _ip: IpAddr, _msg: &ClientMsg) -> bool {
        true
    }

    fn hosting(&mut self, _file: &str) -> Option<HostInfo> {
        None
    }

    fn closing(&self) -> Closing {
        Closing::Restarting
    }
}

/// The settings the hub starts with.
pub struct HubSettings {
    /// Where the store keeps its files.
    pub data: std::path::PathBuf,
    /// Where the hub listens (the reverse proxy forwards `/ws/` here).
    pub listen: String,
    /// Largest file, in MiB.
    pub max_file_mb: u64,
    /// The reverse proxy's addresses.
    pub trusted_proxy: Option<String>,
}

/// The running hub and the portal's way to manage its files. Dropping it stops the hub, which
/// saves the open files.
pub struct RunningHub {
    pub hosting: Hosting,
    pub client: HubClient,
}

/// Start the hub on `settings.listen`, with the store in `settings.data`.
pub fn start(settings: &HubSettings, db: Arc<Db>) -> Result<RunningHub, String> {
    let cfg = Config {
        listen: settings.listen.clone(),
        data: settings.data.clone(),
        max_file_mb: Some(settings.max_file_mb),
        trusted_proxy: settings.trusted_proxy.clone(),
        ..Config::default()
    };
    cfg.check()?;
    std::fs::create_dir_all(&cfg.data).map_err(|e| format!("can't make {}: {e}", cfg.data.display()))?;
    let store = Store::open(&cfg.data, cfg.store())?;
    for p in store.problems() {
        log::warn!("{p}");
    }
    let addr = cfg.addr()?;
    let listener = TcpListener::bind(addr).map_err(|e| format!("can't listen on {addr}: {e}"))?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    let key = secret::token()?;
    let limits = cfg.net();
    let feed = Feed::default();
    let hosting = Hosting::serve(listener, PortalBackend::new(store, db, key.clone(), feed.clone()), limits)
        .map_err(|e| format!("can't start the hub: {e}"))?;
    log::info!("hub listening on {addr}, files in {}", cfg.data.display());
    Ok(RunningHub { hosting, client: HubClient { addr, key, limits, feed } })
}

/// The portal's managing connection to its own hub (blocking: call it off the async runtime).
#[derive(Clone)]
pub struct HubClient {
    addr: SocketAddr,
    key: String,
    limits: NetLimits,
    /// What the hub feeds the prototype page builder ([`crate::proto_html`]).
    feed: Feed,
}

const TIMEOUT: Duration = Duration::from_secs(60);

impl HubClient {
    /// The prototype page builder's feed.
    pub fn feed(&self) -> &Feed {
        &self.feed
    }

    fn endpoint(&self) -> Endpoint {
        Endpoint::plain(format!("127.0.0.1:{}", self.addr.port()))
    }

    fn one(&self, req: Admin) -> Result<AdminReply, String> {
        let mut replies = figcraft_collab_net::manage::request(&self.endpoint(), &self.key, vec![req], &self.limits, TIMEOUT)?;
        match replies.pop() {
            Some(AdminReply::Failed { reason }) => Err(reason),
            Some(r) => Ok(r),
            None => Err("the hub didn't answer".into()),
        }
    }

    /// Keep a new file: its id.
    pub fn publish(&self, name: &str, snapshot: Vec<Change>) -> Result<String, String> {
        match self.one(Admin::Publish { name: name.to_string(), snapshot })? {
            AdminReply::Published { file, .. } => Ok(file.id),
            other => Err(format!("the hub answered {other:?}")),
        }
    }

    pub fn files(&self) -> Result<Vec<FileInfo>, String> {
        match self.one(Admin::Files)? {
            AdminReply::Files(f) => Ok(f),
            other => Err(format!("the hub answered {other:?}")),
        }
    }

    pub fn rename(&self, file: &str, name: &str) -> Result<(), String> {
        self.one(Admin::Rename { file: file.to_string(), name: name.to_string() }).map(|_| ())
    }

    /// Remove a file for good: whoever is in it is disconnected.
    pub fn remove(&self, file: &str) -> Result<(), String> {
        self.one(Admin::Remove { file: file.to_string() }).map(|_| ())
    }

    /// Disconnect whoever joined `file` with ticket link `link` (`t-<id>`, a guest's `g-<id>`).
    pub fn revoke(&self, file: &str, link: &str) -> Result<(), String> {
        self.one(Admin::Revoke { file: file.to_string(), link: link.to_string() }).map(|_| ())
    }

    /// The managing endpoint (tests).
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// The same hub reached at `addr` instead: a relay in between that forwards to [`Self::addr`]
    /// (the tests' slow connection).
    pub fn through(&self, addr: SocketAddr) -> Self {
        Self { addr, key: self.key.clone(), limits: self.limits, feed: self.feed.clone() }
    }
}

/// Disconnect every session whose ticket no longer lets it in with the role it joined with (a
/// grant changed, a share link was revoked, an account was disabled, a file trashed, a sign-in
/// ended, a guest's share link turned off). Run after every change to who may do what. Returns how many were disconnected.
pub fn reconcile(db: &Db, hub: &HubClient) -> Result<usize, String> {
    let mut n = 0;
    for t in db.admitted_tickets()? {
        let now = db.ticket_role(&t)?;
        if now.map(|r| r.access()) == t.admitted.map(|r| r.access()) {
            continue;
        }
        hub.revoke(&t.file, &t.link())?;
        match now {
            // Still allowed, with other rights: the next join gets them.
            Some(_) => db.set_admitted(t.id, None)?,
            None => db.delete_ticket(t.id)?,
        }
        n += 1;
    }
    for t in db.admitted_guest_tickets()? {
        let now = db.guest_ticket_role(&t)?;
        if now.map(|r| r.access()) == t.admitted.map(|r| r.access()) {
            continue;
        }
        hub.revoke(&t.file, &t.link())?;
        match now {
            Some(_) => db.set_guest_admitted(t.id, None)?,
            None => db.delete_guest_ticket(t.id)?,
        }
        n += 1;
    }
    Ok(n)
}
