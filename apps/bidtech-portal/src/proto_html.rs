//! Prototype links as HTML pages, built in the background while people design
//! (docs/bidtech/rencana-prototype-dan-brief.md, A2). A page of plain HTML, CSS and pictures shows
//! at once and scrolls as any web page does, where the editor's presenter first loads the whole
//! editor.
//!
//! The hub hands [`Feed`] the latest document of every file that has a prototype link, after each
//! change. The builder thread ([`spawn`]) waits until a file has been quiet for [`QUIET`] (or
//! changing for [`MAX_WAIT`]), then exports each of its links' pages with FigCraft's HTML prototype
//! export, drawing again only the screens that changed ([`ScreenCache`]). Pictures are blobs named
//! by their content (`protos/<code>/<hash>.png`, served at `/p/<code>/a/<name>` for good), and the
//! page is a row in `proto_builds`. A link always shows the HTML (the presenter stays the editor's):
//! what it doesn't play yet is named on the page ([`notice`]), and a link without a page yet
//! shows that it is being prepared.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, PoisonError, RwLock, Weak};
use std::time::{Duration, Instant};

use figcraft_engine::doc::{Document, NodeId};
use figcraft_engine::{Assets, ScreenCache};
use sha2::{Digest, Sha256};

use crate::blobs::Blobs;
use crate::db::{Db, ProtoLink};
use crate::prototype::{self, View};
use crate::web::App;

/// How long a file stays unchanged before its prototype pages are built again.
pub const QUIET: Duration = Duration::from_secs(2);
/// The longest a file that keeps changing waits for its pages to be built again.
pub const MAX_WAIT: Duration = Duration::from_secs(10);
/// How long making a link's first page waits for its turn to join the file.
const JOIN_WAIT: Duration = Duration::from_secs(60);

/// The views built for every link as HTML: fill (a web page as wide as the window), fit, and on a
/// device (the page's own, else one that suits it). A link opened on another device is built for
/// it too from then on ([`Feed::want_view`]).
pub const VIEWS: &[View] = &[View::Fill, View::Fit, View::Device(None)];

/// What the builder is waiting to build: the files with prototype links and their latest
/// documents. Shared by the hub (which feeds it) and the builder.
#[derive(Clone, Default)]
pub struct Feed(Arc<FeedState>);

#[derive(Default)]
struct FeedState {
    /// Files with prototype links.
    watched: RwLock<HashSet<String>>,
    pending: Mutex<HashMap<String, Pending>>,
    /// The devices other than the page's own each file's links were opened on.
    devices: Mutex<HashMap<String, BTreeSet<String>>>,
    wake: Condvar,
}

struct Pending {
    /// The latest document; None: read the file when it is built (its first page).
    doc: Option<Document>,
    first: Instant,
    last: Instant,
}

impl Feed {
    /// Build `file`'s prototype pages from now on, as it changes.
    pub fn watch(&self, file: &str) {
        self.0.watched.write().unwrap_or_else(PoisonError::into_inner).insert(file.to_string());
    }

    fn unwatch(&self, file: &str) {
        self.0.watched.write().unwrap_or_else(PoisonError::into_inner).remove(file);
    }

    pub fn watches(&self, file: &str) -> bool {
        self.0.watched.read().unwrap_or_else(PoisonError::into_inner).contains(file)
    }

    /// `file` changed to `doc` (called by the hub after each change; nothing for a file without
    /// prototype links).
    pub fn changed(&self, file: &str, doc: &Document) {
        if !self.watches(file) {
            return;
        }
        let now = Instant::now();
        let mut pending = self.0.pending.lock().unwrap_or_else(PoisonError::into_inner);
        let p = pending.entry(file.to_string()).or_insert(Pending { doc: None, first: now, last: now });
        p.doc = Some(doc.clone());
        p.last = now;
        self.0.wake.notify_all();
    }

    /// Build `file`'s pages now (a link was made, or opened before its page was built).
    pub fn want(&self, file: &str) {
        self.watch(file);
        let due = Instant::now().checked_sub(MAX_WAIT).unwrap_or_else(Instant::now);
        let mut pending = self.0.pending.lock().unwrap_or_else(PoisonError::into_inner);
        let p = pending.entry(file.to_string()).or_insert(Pending { doc: None, first: due, last: due });
        p.first = due;
        self.0.wake.notify_all();
    }

    /// Build `file`'s pages now, shown as `view` too.
    pub fn want_view(&self, file: &str, view: &View) {
        if let View::Device(Some(d)) = view {
            self.0.devices.lock().unwrap_or_else(PoisonError::into_inner).entry(file.to_string()).or_default().insert(d.clone());
        }
        self.want(file);
    }

    /// The views `file`'s pages are built as.
    fn views(&self, file: &str) -> Vec<View> {
        let devices = self.0.devices.lock().unwrap_or_else(PoisonError::into_inner);
        VIEWS.iter().cloned().chain(devices.get(file).into_iter().flatten().map(|d| View::Device(Some(d.clone())))).collect()
    }

    /// The files due to be built, waiting up to `wait` for one.
    fn take_due(&self, wait: Duration) -> Vec<(String, Option<Document>)> {
        let mut pending = self.0.pending.lock().unwrap_or_else(PoisonError::into_inner);
        let start = Instant::now();
        loop {
            let now = Instant::now();
            let due: Vec<String> = pending
                .iter()
                .filter(|(_, p)| now.duration_since(p.last) >= QUIET || now.duration_since(p.first) >= MAX_WAIT)
                .map(|(f, _)| f.clone())
                .collect();
            if !due.is_empty() {
                return due.into_iter().filter_map(|f| pending.remove(&f).map(|p| (f, p.doc))).collect();
            }
            let left = wait.saturating_sub(start.elapsed());
            if left.is_zero() {
                return Vec::new();
            }
            // Wake for a change, or when the soonest file is due.
            let soonest = pending
                .values()
                .map(|p| QUIET.saturating_sub(now.duration_since(p.last)).min(MAX_WAIT.saturating_sub(now.duration_since(p.first))))
                .min();
            let nap = soonest.map_or(left, |s| s.min(left)).max(Duration::from_millis(10));
            pending = self.0.wake.wait_timeout(pending, nap).unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

/// A link's page as built.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Build {
    pub html: String,
    /// What the page can't play, as the export said (JSON list).
    pub left_out: Vec<String>,
    pub built_at: i64,
}

/// What the export reports left out that the presenter doesn't play either: links to frames that
/// aren't screens of the page (a hidden frame draws nothing there, and the link copies only the
/// page). They are dead links in the design, not something the page lacks.
const NOT_LOST: &[&str] = &["links to frames on other pages or hidden frames"];

/// Whether `build` plays the prototype as the presenter does: nothing left out that it plays.
pub fn served(build: &Build) -> bool {
    build.left_out.iter().all(|w| NOT_LOST.contains(&w.as_str()))
}

/// What `build` doesn't play yet, for the page to say.
pub fn lacking(build: &Build) -> Vec<&str> {
    build.left_out.iter().map(String::as_str).filter(|w| !NOT_LOST.contains(w)).collect()
}

/// When this run of the portal started building pages.
static STARTED: std::sync::OnceLock<i64> = std::sync::OnceLock::new();

/// Whether `build` was made by an earlier run of the portal, whose export may have played less:
/// it is made again the next time someone opens it.
pub fn stale(build: &Build) -> bool {
    STARTED.get().is_some_and(|s| build.built_at < *s)
}

/// Start the builder for `app` (it ends once the app is gone).
pub fn spawn(app: &Arc<App>) {
    STARTED.get_or_init(crate::secret::now);
    let feed = app.hub.feed().clone();
    match app.db.proto_link_files() {
        Ok(files) => files.iter().for_each(|f| feed.watch(f)),
        Err(e) => log::error!("prototype pages: {e}"),
    }
    let weak: Weak<App> = Arc::downgrade(app);
    let started = std::thread::Builder::new().name("proto-html".into()).spawn(move || {
        let mut caches: HashMap<(String, String), ScreenCache> = HashMap::new();
        loop {
            let due = feed.take_due(Duration::from_secs(1));
            let Some(app) = weak.upgrade() else { return };
            for (file, doc) in due {
                let started = Instant::now();
                match catch_unwind(AssertUnwindSafe(|| build_file(&app, &mut caches, &file, doc))) {
                    Ok(Ok(n)) if n > 0 => log::info!("prototype pages of {file}: {n} built in {} ms", started.elapsed().as_millis()),
                    Ok(Ok(_)) => {}
                    Ok(Err(e)) => log::warn!("prototype pages of {file}: {e}"),
                    Err(_) => log::error!("prototype pages of {file}: the export failed"),
                }
            }
        }
    });
    if let Err(e) = started {
        log::error!("prototype pages: no builder: {e}");
    }
}

/// Build every prototype page of `file` from `doc` (None: read the file): how many were built.
fn build_file(app: &App, caches: &mut HashMap<(String, String), ScreenCache>, file: &str, doc: Option<Document>) -> Result<usize, String> {
    let links = app.db.proto_links_of(file)?;
    if links.is_empty() || app.db.file_trashed(file)? {
        app.hub.feed().unwatch(file);
        return Ok(0);
    }
    let doc = match doc {
        Some(d) => d,
        None => {
            let Some(user) = links.iter().find_map(|l| crate::web::prototype::maker(app, l).ok().flatten()) else { return Ok(0) };
            let _turn = app.joins.turn(JOIN_WAIT).ok_or("the portal is busy joining files")?;
            crate::snapshot::document(app, user, file, "Prototype link")?.as_ref().clone()
        }
    };
    let mut n = 0;
    for link in &links {
        for view in &app.hub.feed().views(file) {
            let cache = caches.entry((link.code.clone(), view.key())).or_default();
            if build_link(app, &doc, link, view, cache)? {
                n += 1;
            }
        }
        sweep_link(&app.db, app.blobs.as_ref(), &link.code)?;
    }
    Ok(n)
}

/// What a build without a page holds as its `left_out`: the link's page is gone from the file, or
/// it has no screens.
pub const GONE: &str = "(the page is gone)";
pub const EMPTY: &str = "(nothing to show)";

/// Build `link`'s page from `doc` shown as `view`: false when the page has nothing to show (its
/// build then says why, [`GONE`] or [`EMPTY`], with no page).
fn build_link(app: &App, doc: &Document, link: &ProtoLink, view: &View, cache: &mut ScreenCache) -> Result<bool, String> {
    let page = NodeId(link.page);
    let built = prototype::prepare(doc, page, view).map(|d| {
        let mut assets = BlobAssets { blobs: app.blobs.as_ref(), code: &link.code, known: None };
        let layout = match view {
            View::Fill => figcraft_engine::ProtoLayout::Fill,
            View::Fit => figcraft_engine::ProtoLayout::Fit,
            View::Device(_) => figcraft_engine::ProtoLayout::Device,
        };
        figcraft_engine::prototype_page_as(&d, page, layout, &mut assets, cache)
    });
    match built {
        Some(Ok(p)) => {
            app.db.put_proto_build(&link.code, &view.key(), &p.html, &p.left_out)?;
            Ok(true)
        }
        Some(Err(e)) => {
            log::info!("prototype page {}: {e}", link.code);
            app.db.put_proto_build(&link.code, &view.key(), "", &[EMPTY.into()])?;
            Ok(false)
        }
        None => {
            app.db.put_proto_build(&link.code, &view.key(), "", &[GONE.into()])?;
            Ok(false)
        }
    }
}

/// A link's pictures as blobs named by their content.
struct BlobAssets<'a> {
    blobs: &'a dyn Blobs,
    code: &'a str,
    /// The link's blobs, listed once.
    known: Option<BTreeSet<String>>,
}

impl Assets for BlobAssets<'_> {
    fn put(&mut self, bytes: Vec<u8>, mime: &str) -> figcraft_engine::Result<String> {
        let ext = match mime {
            "image/png" => "png",
            "image/jpeg" => "jpg",
            "video/mp4" => "mp4",
            "video/webm" => "webm",
            _ => "bin",
        };
        let hash: String = Sha256::digest(&bytes).iter().take(16).map(|b| format!("{b:02x}")).collect();
        let name = format!("{hash}.{ext}");
        let key = format!("protos/{}/{name}", self.code);
        let fail = |e: String| figcraft_engine::EngineError::Other(format!("keeping a prototype picture: {e}"));
        if self.known.is_none() {
            self.known = Some(self.blobs.list(&format!("protos/{}/", self.code)).map_err(fail)?.into_iter().collect());
        }
        let known = self.known.get_or_insert_with(BTreeSet::new);
        if !known.contains(&key) {
            self.blobs.put(&key, &bytes).map_err(fail)?;
            known.insert(key);
        }
        Ok(asset_path(self.code, &name))
    }
}

/// Where the page loads asset `name` of link `code`.
pub fn asset_path(code: &str, name: &str) -> String {
    format!("/p/{code}/a/{name}")
}

/// Whether `name` is an asset's name as [`BlobAssets`] makes them.
pub fn asset_name(name: &str) -> bool {
    let Some((hash, ext)) = name.split_once('.') else { return false };
    hash.len() == 32 && hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) && matches!(ext, "png" | "jpg" | "mp4" | "webm")
}

/// Forget link `code`'s pictures that none of its pages use any more.
fn sweep_link(db: &Db, blobs: &dyn Blobs, code: &str) -> Result<(), String> {
    let pages = db.proto_builds_of(code)?;
    let prefix = format!("protos/{code}/");
    for key in blobs.list(&prefix)? {
        let name = key.trim_start_matches(&prefix);
        let path = asset_path(code, name);
        if !pages.iter().any(|html| html.contains(&path)) {
            blobs.delete(&key)?;
        }
    }
    Ok(())
}

/// Forget the pictures of links that are gone (housekeeping).
pub fn sweep(db: &Db, blobs: &dyn Blobs) -> Result<(), String> {
    let mut codes = BTreeSet::new();
    for key in blobs.list("protos/")? {
        if let Some(code) = key.strip_prefix("protos/").and_then(|k| k.split('/').next()) {
            codes.insert(code.to_string());
        }
    }
    for code in codes {
        if db.proto_link(&code)?.is_none() {
            for key in blobs.list(&format!("protos/{code}/"))? {
                blobs.delete(&key)?;
            }
        } else {
            sweep_link(db, blobs, &code)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_to_a_hidden_frame_still_serves_the_page_but_a_feature_it_lacks_does_not() {
        use serde_json::json;
        let mut s = figcraft_engine::Session::new();
        let id = |s: &mut figcraft_engine::Session, cmd: &str, p: serde_json::Value| s.execute(cmd, &p).unwrap()["id"].as_u64().unwrap();
        let a = id(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 100, "height": 100}));
        let b = id(&mut s, "frame.create", json!({"x": 200, "y": 0, "width": 100, "height": 100}));
        let button = id(&mut s, "shape.rectangle", json!({"x": 10, "y": 10, "width": 20, "height": 20, "parent": a}));
        s.execute("proto.interaction.add", &json!({"id": button, "dest": b})).unwrap();
        s.execute("node.set", &json!({"ids": [b], "props": {"visible": false}})).unwrap();
        let build = |s: &figcraft_engine::Session| {
            let page = s.doc().unwrap().current_page.unwrap();
            let mut cache = ScreenCache::default();
            let p = figcraft_engine::prototype_page_as(
                s.doc().unwrap(),
                page,
                figcraft_engine::ProtoLayout::Fill,
                &mut figcraft_engine::Inline,
                &mut cache,
            )
            .unwrap();
            Build { html: p.html, left_out: p.left_out, built_at: 0 }
        };
        let dead = build(&s);
        assert!(!dead.left_out.is_empty(), "the export says the link goes nowhere");
        assert!(served(&dead), "{:?}", dead.left_out);
        s.execute("proto.interaction.add", &json!({"id": button, "action": {"type": "openUrl", "url": "javascript:alert(1)"}})).unwrap();
        let lacking = build(&s);
        assert!(!served(&lacking), "{:?}", lacking.left_out);
    }

    #[test]
    fn a_file_is_built_once_it_is_quiet_and_a_wanted_one_at_once() {
        let feed = Feed::default();
        let doc = Document::new("Kos");
        feed.changed("a", &doc);
        assert!(feed.take_due(Duration::ZERO).is_empty(), "a file without links isn't built");
        feed.watch("a");
        feed.changed("a", &doc);
        assert!(feed.take_due(Duration::from_millis(50)).is_empty(), "it is still changing");
        feed.want("b");
        let due = feed.take_due(Duration::from_millis(50));
        assert_eq!(due.len(), 1);
        assert!(due[0].0 == "b" && due[0].1.is_none(), "a wanted file is read when built");
        let due = feed.take_due(QUIET + Duration::from_millis(500));
        assert!(due.len() == 1 && due[0].1.is_some(), "the changed file, with its latest document, once quiet");
    }

    #[test]
    fn only_names_the_builder_makes_are_assets() {
        assert!(asset_name("0123456789abcdef0123456789abcdef.png"));
        for bad in ["../x.png", "0123456789ABCDEF0123456789abcdef.png", "0123.png", "0123456789abcdef0123456789abcdef.html", "x"] {
            assert!(!asset_name(bad), "{bad}");
        }
    }
}
