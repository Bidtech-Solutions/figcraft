//! A file's document as it is now, for the portal itself (thumbnails, downloads): the portal joins
//! the file through the hub for a moment, as a person would, with a short ticket of the person
//! asking, and leaves. [`Joins`] keeps how many of these run at once small.

use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use figcraft_collab::Document;
use figcraft_collab_net::Invite;
use figcraft_engine::Session;
use figcraft_engine::live::Status;
use serde_json::json;

use crate::browse;
use crate::web::App;

/// Joins at once.
const AT_ONCE: usize = 2;
/// How long joining a file may take.
const JOIN: Duration = Duration::from_secs(20);
/// The ticket a join uses lasts this long (seconds).
const TICKET_SECS: i64 = 120;

/// Turns at joining a file, shared by everything that does.
pub struct Joins {
    busy: Mutex<usize>,
    turn: Condvar,
}

impl Default for Joins {
    fn default() -> Self {
        Joins { busy: Mutex::new(0), turn: Condvar::new() }
    }
}

impl Joins {
    /// A turn, waiting at most `wait`; None: all were taken all that time.
    pub fn turn(&self, wait: Duration) -> Option<Turn<'_>> {
        let busy = self.busy.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut busy, timeout) = self.turn.wait_timeout_while(busy, wait, |b| *b >= AT_ONCE).unwrap_or_else(PoisonError::into_inner);
        if timeout.timed_out() && *busy >= AT_ONCE {
            return None;
        }
        *busy += 1;
        Some(Turn(self))
    }
}

/// A turn at joining, given back when dropped.
pub struct Turn<'a>(&'a Joins);

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let mut busy = self.0.busy.lock().unwrap_or_else(PoisonError::into_inner);
        *busy = busy.saturating_sub(1);
        self.0.turn.notify_one();
    }
}

/// Join `file` as `user` for a moment (`shown_as`: the name people in it see) and take its
/// document. The caller holds a [`Joins`] turn.
pub fn document(app: &App, user: i64, file: &str, shown_as: &str) -> Result<Arc<Document>, String> {
    let (_, link) = browse::open_role(&app.db, user, file)?.ok_or("no access")?;
    let token = app.db.create_ticket(file, user, link, None, crate::db::TicketKind::Web, TICKET_SECS)?;
    let mut s = Session::empty();
    s.execute("pref.userName", &json!({ "name": shown_as })).map_err(|e| e.to_string())?;
    s.live.install(Box::new(figcraft_collab_net::NetLink::new(Arc::new(|| {}))));
    let invite = Invite::new(format!("127.0.0.1:{}", app.hub.addr().port()), file, &token).link();
    s.execute("collab.join", &json!({ "link": invite })).map_err(|e| e.to_string())?;
    let start = Instant::now();
    loop {
        while s.live_poll() && s.live_backlog() {}
        s.live_sync();
        let l = s.live();
        if l.status == Status::Live && l.syncing() {
            break;
        }
        if matches!(l.status, Status::Failed { .. }) || start.elapsed() > JOIN {
            let _ = s.execute("collab.leave", &json!({}));
            return Err("couldn't join the file".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let uid = s.live().doc_uid;
    let doc = s.docs.iter().find(|d| Some(d.uid) == uid).map(|d| d.doc.clone());
    let _ = s.execute("collab.leave", &json!({}));
    doc.ok_or_else(|| "the file had no document".into())
}
