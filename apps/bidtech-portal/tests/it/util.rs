//! What the tests share: a hub with a portal database, people, a file, and clients that join it
//! over loopback as the app does.

use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bidtech_portal::db::{Db, TicketKind};
use bidtech_portal::hub::{self, HubSettings, RunningHub};
use bidtech_portal::roles::{Object, Role, Subject};
use figcraft_collab::message::{self, ClientMsg, ServerMsg};
use figcraft_collab::{Document, Replica};
use figcraft_collab_net::guest::GuestConfig;
use figcraft_collab_net::{Invite, NetLink};
use figcraft_engine::Session;
use figcraft_engine::live::Status;
use serde_json::json;
use tungstenite::{Bytes, Message, WebSocket};

pub struct Fixture {
    _dir: tempfile::TempDir,
    pub db: Arc<Db>,
    pub hub: RunningHub,
    pub file: String,
    pub owner: i64,
    pub viewer: i64,
    pub stranger: i64,
}

impl Fixture {
    /// A hub with one file: `owner` owns it, `viewer` may view it, `stranger` has no access.
    pub fn new() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::memory().unwrap());
        let settings = HubSettings { data: dir.path().join("store"), listen: "127.0.0.1:0".into(), max_file_mb: 64, trusted_proxy: None };
        let hub = hub::start(&settings, db.clone()).unwrap();
        let owner = db.create_user("ada@example.com", "Ada", false).unwrap();
        let viewer = db.create_user("bo@example.com", "Bo", false).unwrap();
        let stranger = db.create_user("cy@example.com", "Cy", false).unwrap();
        let snapshot = Replica::new(Document::new("Poster")).snapshot().unwrap();
        let file = hub.client.publish("Poster", snapshot).unwrap();
        db.add_file(&file, None, "Poster", owner).unwrap();
        db.set_grant(Subject::User(owner), &Object::File(file.clone()), Some(Role::Owner)).unwrap();
        db.set_grant(Subject::User(viewer), &Object::File(file.clone()), Some(Role::Viewer)).unwrap();
        Fixture { _dir: dir, db, hub, file, owner, viewer, stranger }
    }

    pub fn addr(&self) -> SocketAddr {
        self.hub.hosting.addr()
    }

    /// A web ticket for `user` on the fixture's file.
    pub fn ticket(&self, user: i64) -> String {
        self.db.create_ticket(&self.file, user, None, None, TicketKind::Web, 3600).unwrap()
    }

    /// The invite link a browser would join `file` with `token` by.
    pub fn link(&self, file: &str, token: &str) -> String {
        Invite::new(format!("127.0.0.1:{}", self.addr().port()), file, token).link()
    }
}

/// Joins quickly; gives up soon (a refused join is final anyway).
fn quick(mut c: GuestConfig) -> GuestConfig {
    c.backoff = Duration::from_millis(20);
    c.max_backoff = Duration::from_millis(200);
    c.attempts = 20;
    c.limits.hello_timeout = Duration::from_secs(5);
    c
}

/// An engine session with the network link, named `name`.
pub fn session(name: &str) -> Session {
    let mut s = Session::new();
    s.live.install(Box::new(NetLink::new(Arc::new(|| {})).with_guest_config(quick)));
    s.execute("pref.userName", &json!({"name": name})).unwrap();
    s
}

pub fn join(link: &str, name: &str) -> Session {
    let mut s = session(name);
    s.execute("collab.join", &json!({"link": link})).unwrap();
    s
}

/// Pump every session (as their windows would each frame) until `f` holds.
pub fn pump(sessions: &mut [&mut Session], what: &str, f: impl Fn(&[&mut Session]) -> bool) {
    let start = Instant::now();
    loop {
        for s in sessions.iter_mut() {
            s.live_poll();
            s.live_sync();
        }
        if f(sessions) {
            return;
        }
        let states: Vec<String> = sessions.iter().map(|s| s.live_summary().to_string()).collect();
        assert!(start.elapsed() < Duration::from_secs(20), "timed out waiting for {what}: {states:#?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub fn live(s: &Session) -> bool {
    s.live().status == Status::Live && s.live().syncing()
}

/// Why the session failed, once it has.
pub fn failed(s: &Session) -> Option<String> {
    match &s.live().status {
        Status::Failed { reason } => Some(reason.clone()),
        _ => None,
    }
}

/// A bare client that skips the app's own checks.
pub struct Raw(WebSocket<TcpStream>);

impl Raw {
    pub fn connect(addr: SocketAddr) -> Raw {
        let s = TcpStream::connect(addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        Raw(tungstenite::client::client(format!("ws://{addr}/"), s).unwrap().0)
    }

    pub fn send(&mut self, m: &ClientMsg) {
        self.0.send(Message::Binary(Bytes::from(message::encode(m).unwrap()))).unwrap();
    }

    /// The next message, or None once the server closed the connection.
    pub fn next(&mut self) -> Option<ServerMsg> {
        loop {
            match self.0.read() {
                Ok(Message::Binary(b)) => {
                    let mut m = message::decode(&b, usize::MAX).unwrap();
                    message::unpack(&mut m, usize::MAX).unwrap();
                    return Some(m);
                }
                Ok(Message::Close(_)) | Err(_) => return None,
                Ok(_) => {}
            }
        }
    }

    /// The reason the server refused this connection's first message (panics if it didn't).
    pub fn refusal(&mut self) -> String {
        match self.next() {
            Some(ServerMsg::Refused { reason }) => reason,
            Some(ServerMsg::Welcome { .. }) => panic!("let in"),
            Some(other) => panic!("unexpected {other:?}"),
            None => panic!("closed without a reason"),
        }
    }
}
