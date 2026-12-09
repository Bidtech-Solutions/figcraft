//! Pictures of files for the home page. The portal makes them itself: it joins the file through the
//! hub for a moment, as a person would, with a short ticket of the person asking, and renders the
//! first page (or the frame marked as the file's thumbnail) as FigCraft does when it saves a file
//! (`file::thumbnail`, on the CPU). A picture is kept per version of the file (the hub's `seq`)
//! under `<data>/thumbs`, so it is made again only after the file changed, and only while nobody is
//! in it: a moment's visitor would show in their list of people. Until then the last one is shown.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use figcraft_collab_net::Invite;
use figcraft_engine::Session;
use figcraft_engine::live::Status;
use serde_json::json;

use crate::browse;
use crate::web::App;

/// Pictures made at once (each joins the hub and renders).
const AT_ONCE: usize = 2;
/// How long a request waits for its turn to make one.
const WAIT: Duration = Duration::from_secs(20);
/// How long joining a file may take.
const JOIN: Duration = Duration::from_secs(20);
/// How long the hub's list of files (versions, people in them) is reused.
const LIST: Duration = Duration::from_secs(5);
/// The ticket a picture is made with lasts this long (seconds).
const TICKET_SECS: i64 = 120;

/// A file's version and the people in it now, as the hub lists them.
#[derive(Clone, Copy)]
struct State {
    seq: u64,
    people: u32,
}

pub struct Thumbs {
    dir: PathBuf,
    list: Mutex<Option<(Instant, HashMap<String, State>)>>,
    busy: Mutex<usize>,
    turn: Condvar,
}

impl Thumbs {
    pub fn new(data: &Path) -> Thumbs {
        Thumbs { dir: data.join("thumbs"), list: Mutex::new(None), busy: Mutex::new(0), turn: Condvar::new() }
    }

    /// The picture of `file` for `user`, a PNG; None when the file has none (an empty page), when
    /// `user` may not open it, or when it can't be made now.
    pub fn png(&self, app: &App, user: i64, file: &str) -> Result<Option<Vec<u8>>, String> {
        if browse::open_role(&app.db, user, file)?.is_none() || !valid(file) {
            return Ok(None);
        }
        let Some(state) = self.state(app, file)? else { return Ok(None) };
        if let Some(kept) = self.kept(file, state.seq) {
            return Ok(kept);
        }
        if state.people > 0 {
            return Ok(self.latest(file));
        }
        let Some(_turn) = self.wait_turn() else { return Ok(self.latest(file)) };
        // Another request may have made it while this one waited.
        if let Some(kept) = self.kept(file, state.seq) {
            return Ok(kept);
        }
        let made = match make(app, user, file) {
            Ok(m) => m,
            Err(e) => {
                log::warn!("no picture of {file}: {e}");
                return Ok(self.latest(file));
            }
        };
        self.keep(file, state.seq, made.as_deref());
        Ok(made)
    }

    fn state(&self, app: &App, file: &str) -> Result<Option<State>, String> {
        let mut list = self.list.lock().unwrap_or_else(PoisonError::into_inner);
        if list.as_ref().is_none_or(|(at, _)| at.elapsed() > LIST) {
            let files = app.hub.files()?.into_iter().map(|f| (f.id, State { seq: f.seq, people: f.people })).collect();
            *list = Some((Instant::now(), files));
        }
        Ok(list.as_ref().and_then(|(_, files)| files.get(file).copied()))
    }

    fn path(&self, file: &str, seq: u64, ext: &str) -> PathBuf {
        self.dir.join(format!("{file}.{seq}.{ext}"))
    }

    /// The picture kept for version `seq`: `Some(None)` when that version has none.
    fn kept(&self, file: &str, seq: u64) -> Option<Option<Vec<u8>>> {
        if let Ok(png) = std::fs::read(self.path(file, seq, "png")) {
            return Some(Some(png));
        }
        self.path(file, seq, "none").exists().then_some(None)
    }

    /// The newest picture kept of any version.
    fn latest(&self, file: &str) -> Option<Vec<u8>> {
        let prefix = format!("{file}.");
        let newest = std::fs::read_dir(&self.dir)
            .ok()?
            .filter_map(Result::ok)
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                let seq: u64 = name.strip_prefix(&prefix)?.strip_suffix(".png")?.parse().ok()?;
                Some((seq, e.path()))
            })
            .max_by_key(|(seq, _)| *seq)?;
        std::fs::read(newest.1).ok()
    }

    /// Keep the picture of version `seq` (None: it has none) and drop the older ones.
    fn keep(&self, file: &str, seq: u64, png: Option<&[u8]>) {
        let written = std::fs::create_dir_all(&self.dir).and_then(|()| {
            let (ext, bytes) = png.map_or(("none", &[][..]), |p| ("png", p));
            let tmp = self.path(file, seq, "tmp");
            std::fs::write(&tmp, bytes)?;
            std::fs::rename(&tmp, self.path(file, seq, ext))
        });
        if let Err(e) = written {
            log::warn!("couldn't keep the picture of {file}: {e}");
            return;
        }
        let prefix = format!("{file}.");
        let this = format!("{file}.{seq}.");
        if let Ok(entries) = std::fs::read_dir(&self.dir) {
            for e in entries.filter_map(Result::ok) {
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with(&prefix) && !name.starts_with(&this) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
    }

    /// Forget every picture of `file` (it was deleted).
    pub fn forget(&self, file: &str) {
        let prefix = format!("{file}.");
        if let Ok(entries) = std::fs::read_dir(&self.dir) {
            for e in entries.filter_map(Result::ok) {
                if e.file_name().to_string_lossy().starts_with(&prefix) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
    }

    fn wait_turn(&self) -> Option<Turn<'_>> {
        let busy = self.busy.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut busy, timeout) = self.turn.wait_timeout_while(busy, WAIT, |b| *b >= AT_ONCE).unwrap_or_else(PoisonError::into_inner);
        if timeout.timed_out() && *busy >= AT_ONCE {
            return None;
        }
        *busy += 1;
        Some(Turn(self))
    }
}

/// A turn at making a picture, given back when dropped.
struct Turn<'a>(&'a Thumbs);

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let mut busy = self.0.busy.lock().unwrap_or_else(PoisonError::into_inner);
        *busy = busy.saturating_sub(1);
        self.0.turn.notify_one();
    }
}

/// A file id as the store makes them (also names the picture on disk).
fn valid(file: &str) -> bool {
    !file.is_empty() && file.len() <= 64 && file.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Join `file` as `user` for a moment and render its picture.
fn make(app: &App, user: i64, file: &str) -> Result<Option<Vec<u8>>, String> {
    let (_, link) = browse::open_role(&app.db, user, file)?.ok_or("no access")?;
    let token = app.db.create_ticket(file, user, link, None, crate::db::TicketKind::Web, TICKET_SECS)?;
    let mut s = Session::empty();
    s.execute("pref.userName", &json!({ "name": "Preview" })).map_err(|e| e.to_string())?;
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
    Ok(doc.and_then(|d| figcraft_engine::cmd::file::thumbnail(&d)))
}
