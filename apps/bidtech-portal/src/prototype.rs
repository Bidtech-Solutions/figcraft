//! A page's prototype link (`/<code>/<file>/<page>`): anyone with it, signed in or not, sees that
//! page's prototype full-window, as if it were the product. The page is FigCraft's own presenter
//! (the browser build), not generated HTML, so interactions, smart animate, video, scrolling frames
//! and fixed layers play exactly as in the editor. It presents a copy of the file made for the link
//! ([`prepare`]): the page only, without comments or anything only the file's people see.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use figcraft_engine::doc::proto::{PrototypeSettings, ScrollPosition};
use figcraft_engine::doc::{Document, NodeId, NodeKind};

/// How a prototype link shows its page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum View {
    /// The window's width, scrolling down: a web page.
    Fill,
    /// The whole frame in the window.
    Fit,
    /// On a device (by name; None: the page's own, else one that suits the frame).
    Device(Option<String>),
}

impl View {
    /// From the link's query: `view` (`fill`, `fit` or `device`) and `device` (a device's name).
    pub fn parse(view: Option<&str>, device: Option<&str>) -> View {
        match view.map(str::trim) {
            Some("fit") => View::Fit,
            Some("device") => {
                View::Device(device.map(str::trim).filter(|d| PrototypeSettings::DEVICES.iter().any(|x| x.name == *d)).map(str::to_string))
            }
            _ => View::Fill,
        }
    }

    /// Its id in the link (`?view=`).
    pub fn id(&self) -> &'static str {
        match self {
            View::Fill => "fill",
            View::Fit => "fit",
            View::Device(_) => "device",
        }
    }

    /// How the builder and the caches name it.
    pub fn key(&self) -> String {
        match self {
            View::Device(Some(d)) => format!("device:{d}"),
            v => v.id().to_string(),
        }
    }
}

/// The devices a link can show its page on, by name.
pub fn devices() -> impl Iterator<Item = &'static str> {
    PrototypeSettings::DEVICES.iter().map(|d| d.name)
}

/// A name as it goes in a link's address: lower case, words joined by `-`, letters and digits
/// only (`page` when nothing is left).
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
        if out.chars().count() >= 60 {
            break;
        }
    }
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() { "page".into() } else { out }
}

/// The copy of `doc` page `page`'s prototype link presents, shown as `view`:
///
/// - it opens on that page, and the page's device is the view's (none to fill or fit the window);
/// - other pages keep only what holds components (instances on the page may need their main
///   component), and comments, plug-in data and review records are left out, as are pictures
///   nothing uses any more;
/// - a full-height column at a top-level frame's left or right edge (a dashboard's sidebar) stays
///   put while the frame scrolls, as it does on the web, unless the design already says how it
///   scrolls.
///
/// None when `page` isn't one of the file's pages.
pub fn prepare(doc: &Document, page: NodeId, view: &View) -> Option<Document> {
    if !doc.pages.contains(&page) {
        return None;
    }
    let mut d = doc.clone();
    d.current_page = Some(page);
    for p in d.pages.clone() {
        if let Some(NodeKind::Page { opening, .. }) = d.node_mut(p).map(|n| &mut n.kind) {
            *opening = p == page;
        }
        if p == page {
            continue;
        }
        let top: Vec<NodeId> = d.node(p).map(|n| n.children.clone()).unwrap_or_default();
        for id in top {
            let keeps = d
                .subtree(id)
                .iter()
                .any(|n| d.node(*n).is_some_and(|n| matches!(n.kind, NodeKind::Component { .. } | NodeKind::ComponentSet { .. })));
            if !keeps {
                let _ = d.remove(id);
            }
        }
    }
    d.comments.clear();
    d.dev_snapshots.clear();
    d.plugin_data = Default::default();
    d.vote = None;
    d.votes = Default::default();
    d.vote_history.clear();
    d.timer = None;
    d.published = None;
    let used = figcraft_engine::doc::used_images(&d);
    d.images.retain(|hash, _| used.contains(hash));
    let first_width = d.node(page).and_then(|n| n.children.iter().find_map(|c| d.node(*c).filter(|c| c.visible)).map(|c| c.width));
    if let Some(NodeKind::Page { prototype, .. }) = d.node_mut(page).map(|n| &mut n.kind) {
        match view {
            View::Fill | View::Fit => prototype.device = "None".into(),
            View::Device(Some(name)) => prototype.device = name.clone(),
            View::Device(None) if prototype.model().is_none() => {
                prototype.device = match first_width {
                    Some(w) if w >= 1000.0 => "Desktop",
                    Some(w) if w >= 700.0 => "iPad mini",
                    _ => "iPhone 17",
                }
                .into();
            }
            View::Device(None) => {}
        }
    }
    pin_sidebars(&mut d, page);
    Some(d)
}

/// Keep each top-level frame's full-height side column in place while the frame scrolls.
fn pin_sidebars(d: &mut Document, page: NodeId) {
    let frames: Vec<NodeId> = d.node(page).map(|n| n.children.clone()).unwrap_or_default();
    for f in frames {
        let Some(fb) = d.world_bounds(f) else { continue };
        let Some(children) = d.node(f).filter(|n| n.visible && n.kind.is_container()).map(|n| n.children.clone()) else { continue };
        // A frame that says how any of its layers scroll is left as it is.
        if children.iter().any(|c| d.node(*c).is_some_and(|c| c.scroll_position != ScrollPosition::Scrolls)) {
            continue;
        }
        let (fw, fh) = (fb.x1 - fb.x0, fb.y1 - fb.y0);
        for c in children {
            let Some(cb) = d.world_bounds(c) else { continue };
            let Some(n) = d.node(c) else { continue };
            let (cw, ch) = (cb.x1 - cb.x0, cb.y1 - cb.y0);
            let side = (cb.x0 - fb.x0).abs() <= 1.0 || (fb.x1 - cb.x1).abs() <= 1.0;
            let column = ch >= fh * 0.95 && (cb.y0 - fb.y0).abs() <= 1.0 && cw <= fw * 0.35 && ch > cw;
            if n.visible
                && side
                && column
                && let Some(n) = d.node_mut(c)
            {
                n.scroll_position = ScrollPosition::Fixed;
            }
        }
    }
}

/// Prototype files made lately, so a link opened by many people joins its file once in a while,
/// not for each of them.
#[derive(Default)]
pub struct Cache {
    made: Mutex<HashMap<(String, String), Made>>,
}

/// A prototype file and when it was made.
type Made = (Instant, Arc<Vec<u8>>);

/// How long a made prototype file is served before it is made again from the file.
pub const FRESH: Duration = Duration::from_secs(15);

impl Cache {
    /// The file made for link `code` shown as `view`, if made within [`FRESH`].
    pub fn get(&self, code: &str, view: &View) -> Option<Arc<Vec<u8>>> {
        let made = self.made.lock().unwrap_or_else(PoisonError::into_inner);
        made.get(&(code.to_string(), view.key())).filter(|(at, _)| at.elapsed() < FRESH).map(|(_, b)| b.clone())
    }

    pub fn put(&self, code: &str, view: &View, bytes: Arc<Vec<u8>>) {
        let mut made = self.made.lock().unwrap_or_else(PoisonError::into_inner);
        made.retain(|_, (at, _)| at.elapsed() < FRESH);
        made.insert((code.to_string(), view.key()), (Instant::now(), bytes));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slug_keeps_words_and_drops_the_rest() {
        assert_eq!(slug("Dashboard · Kos Melati"), "dashboard-kos-melati");
        assert_eq!(slug("  ··  "), "page");
        assert!(slug(&"x".repeat(500)).len() <= 60);
    }

    /// A dashboard page: a tall frame with a full-height sidebar and a body, a note on another
    /// page, and a component there.
    fn dashboard() -> (Document, NodeId, NodeId, NodeId, NodeId) {
        let mut d = Document::new("Kos");
        let page = d.pages[0];
        let frame = d.create(page, NodeKind::Frame, "Dashboard", 0.0, 0.0, 1440.0, 1336.0).unwrap();
        let side = d.create(frame, NodeKind::Frame, "Sidebar", 0.0, 0.0, 224.0, 1336.0).unwrap();
        let body = d.create(frame, NodeKind::Frame, "Main", 224.0, 0.0, 1216.0, 1336.0).unwrap();
        let other = d.add_page("Notes");
        d.create(other, NodeKind::Frame, "Private notes", 0.0, 0.0, 400.0, 300.0).unwrap();
        let kept = d.create(other, NodeKind::Frame, "Library", 500.0, 0.0, 400.0, 300.0).unwrap();
        let button = d
            .create(
                kept,
                NodeKind::Component { description: String::new(), props: Default::default(), prop_order: Vec::new() },
                "Button",
                0.0,
                0.0,
                80.0,
                30.0,
            )
            .unwrap();
        d.current_page = Some(other);
        (d, page, side, body, button)
    }

    #[test]
    fn the_copy_opens_on_its_page_keeps_the_sidebar_put_and_leaves_other_pages_out() {
        let (d, page, side, body, button) = dashboard();
        let p = prepare(&d, page, &View::Fill).unwrap();
        assert_eq!(p.current_page, Some(page));
        assert_eq!(p.node(side).unwrap().scroll_position, ScrollPosition::Fixed, "the sidebar stays put");
        assert_eq!(p.node(body).unwrap().scroll_position, ScrollPosition::Scrolls, "the body scrolls");
        let names: Vec<String> = p.nodes().map(|n| n.name.clone()).collect();
        assert!(!names.iter().any(|n| n == "Private notes"), "other pages' work stays out");
        assert!(p.node(button).is_some(), "components stay for the instances that need them");
        // A design that already says how its layers scroll is left as it is.
        let mut said = d.clone();
        said.node_mut(body).unwrap().scroll_position = ScrollPosition::Sticky;
        assert_eq!(prepare(&said, page, &View::Fill).unwrap().node(side).unwrap().scroll_position, ScrollPosition::Scrolls);
        // Not one of the file's pages: nothing.
        assert!(prepare(&d, side, &View::Fill).is_none());
    }

    #[test]
    fn on_a_device_the_page_has_one_and_otherwise_none() {
        let (d, page, ..) = dashboard();
        let device = |v: &View| match &prepare(&d, page, v).unwrap().node(page).unwrap().kind {
            NodeKind::Page { prototype, .. } => prototype.model().map(|m| m.name),
            _ => None,
        };
        assert_eq!(device(&View::Fill), None);
        assert!(device(&View::Device(None)).is_some(), "one that suits the frame");
        assert_eq!(device(&View::Device(Some("iPad mini".into()))), Some("iPad mini"));
    }

    #[test]
    fn a_view_names_only_devices_there_are() {
        assert_eq!(View::parse(Some("device"), Some("Desktop")), View::Device(Some("Desktop".into())));
        assert_eq!(View::parse(Some("device"), Some("Toaster")), View::Device(None));
        assert_eq!(View::parse(None, None), View::Fill);
    }
}
