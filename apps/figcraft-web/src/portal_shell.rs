//! Portal mode in the browser ([`crate::portal`]): each frame, what [`Guard`] decides is done here.
//! A new document is written as a `.figcraft` file (`file.saveAs {data}`), posted to the portal
//! (`/api/files`, with the page's CSRF token) and opened from there; Home waits for the server to
//! have the last changes, then goes to the portal's home page. A Save (Ctrl+S) downloads nothing:
//! the file is on the server, so it is done once the server confirmed every change, and says why
//! not otherwise.

use std::cell::RefCell;
use std::rc::Rc;

use figcraft_engine::cmd::file::FileSnapshot;
use figcraft_engine::live::Status;
use figcraft_ui_egui::FigApp;
use figcraft_ui_egui::i18n::{tr, trf};
use serde_json::json;
use wasm_bindgen::JsCast as _;

use crate::portal::{Guard, Portal, Step};

/// How long Home waits for the server to confirm the last changes before it leaves anyway.
const LEAVE_WAIT_MS: u64 = 5_000;
/// How long a Save waits for the server to confirm the changes.
const SAVE_WAIT_MS: u64 = 30_000;

/// A Save handed over and not settled yet: the name, the file as it was, when (ms).
pub type SaveSlot = Rc<RefCell<Option<(String, FileSnapshot, u64)>>>;

pub struct PortalShell {
    portal: Portal,
    guard: Guard,
    ctx: egui::Context,
    /// Filled by [`crate::web::WebServices::deliver_document`].
    pub save: SaveSlot,
    /// What the portal answered to the document sent: the page to open, or why not.
    sent: Rc<RefCell<Option<Result<String, String>>>>,
    /// Home asked, since (ms); the page goes once the server has everything.
    leaving: Option<u64>,
    gone: bool,
}

impl PortalShell {
    pub fn new(portal: Portal, ctx: egui::Context) -> Self {
        PortalShell { portal, guard: Guard::default(), ctx, save: SaveSlot::default(), sent: Rc::default(), leaving: None, gone: false }
    }

    pub fn frame(&mut self, fig: &mut FigApp, now: u64) {
        if self.gone {
            return;
        }
        let answer = self.sent.borrow_mut().take();
        match answer {
            Some(Ok(url)) => return self.go(&url),
            Some(Err(why)) => {
                fig.show_error(trf("This document couldn't be kept on the portal: {why}", &[("why", &why)]));
                self.guard.failed();
            }
            None => {}
        }
        self.settle_save(fig, now);
        if let Some(since) = self.leaving {
            if settled(fig) || now.saturating_sub(since) > LEAVE_WAIT_MS {
                let home = self.portal.home.clone();
                self.go(&home);
            }
            return;
        }
        let s = &fig.session;
        let docs: Vec<u64> = s.docs.iter().map(|d| d.uid).collect();
        let synced: Vec<u64> = s.live.iter().filter_map(|l| l.doc_uid).collect();
        let home = fig.ui.home || !fig.has_files();
        match self.guard.step(home, &docs, &synced) {
            Step::Home => self.leaving = Some(now),
            Step::Keep(uid) => self.keep(fig, uid),
            Step::Stay => {}
        }
    }

    /// Send document `uid` to the portal as a new file.
    fn keep(&mut self, fig: &mut FigApp, uid: u64) {
        let Some(index) = fig.session.docs.iter().position(|d| d.uid == uid) else { return self.guard.failed() };
        let front = fig.session.active;
        fig.run("doc.switch", json!({ "index": index }));
        let written = fig.run("file.saveAs", json!({ "data": true }));
        fig.run("doc.switch", json!({ "index": front }));
        use base64::Engine as _;
        let file = written.as_ref().and_then(|r| {
            let bytes = base64::engine::general_purpose::STANDARD.decode(r["data"].as_str()?).ok()?;
            Some((r["name"].as_str().unwrap_or_default().to_string(), bytes))
        });
        let Some((name, bytes)) = file else {
            fig.show_error(tr("This document couldn't be written for the portal.").to_string());
            return self.guard.failed();
        };
        fig.toast(trf("Adding {name} to the portal…", &[("name", &name)]));
        let (url, csrf, sent, ctx) = (self.portal.upload_url(&name), self.portal.csrf.clone(), self.sent.clone(), self.ctx.clone());
        wasm_bindgen_futures::spawn_local(async move {
            let answer = post(&url, &csrf, &bytes).await;
            *sent.borrow_mut() = Some(answer);
            ctx.request_repaint();
        });
    }

    /// Settle a Save of the portal's file: done once the server has every change, refused when the
    /// page isn't connected or the document is not the portal's file.
    fn settle_save(&mut self, fig: &mut FigApp, now: u64) {
        let Some((name, file, since)) = self.save.borrow_mut().take() else { return };
        let front = fig.session.docs.get(fig.session.active).map(|d| d.uid);
        if front.is_none() || front != self.guard.file() {
            return fig.document_not_stored(&name, tr("it is being added to the portal as a new file"));
        }
        if fig.session.live().status != Status::Live {
            return fig.document_not_stored(&name, tr("the page isn't connected to the server; your changes are sent when it is back"));
        }
        if settled(fig) {
            fig.document_stored(&name, file);
        } else if now.saturating_sub(since) > SAVE_WAIT_MS {
            fig.document_not_stored(&name, tr("the server hasn't confirmed the changes yet"));
        } else {
            *self.save.borrow_mut() = Some((name, file, since));
            self.ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
    }

    /// Open `url`, a page on this site.
    fn go(&mut self, url: &str) {
        if !url.starts_with('/') || url.starts_with("//") {
            log::warn!("not following {url}: not a page on this site");
            return;
        }
        self.gone = true;
        if let Some(location) = web_sys::window().map(|w| w.location())
            && let Err(e) = location.assign(url)
        {
            log::error!("couldn't open {url}: {e:?}");
            self.gone = false;
        }
    }
}

/// The server has every change of the file in front (or the page has none to send).
fn settled(fig: &FigApp) -> bool {
    let summary = fig.session.live_summary();
    matches!(summary.pointer("/upload/stage").and_then(|v| v.as_str()), None | Some("saved"))
}

/// Post `bytes` to `url` on this site with the page's CSRF token: the page to open, or why not.
async fn post(url: &str, csrf: &str, bytes: &[u8]) -> Result<String, String> {
    use wasm_bindgen_futures::JsFuture;
    let js = |e: wasm_bindgen::JsValue| e.as_string().unwrap_or_else(|| format!("{e:?}"));
    let window = web_sys::window().ok_or("no window")?;
    let init = web_sys::RequestInit::new();
    init.set_method("POST");
    init.set_mode(web_sys::RequestMode::SameOrigin);
    init.set_credentials(web_sys::RequestCredentials::SameOrigin);
    let headers = web_sys::Headers::new().map_err(js)?;
    headers.set("x-csrf-token", csrf).map_err(js)?;
    headers.set("content-type", "application/octet-stream").map_err(js)?;
    init.set_headers(&headers);
    init.set_body(&js_sys::Uint8Array::from(bytes));
    let response: web_sys::Response = JsFuture::from(window.fetch_with_str_and_init(url, &init)).await.map_err(js)?.dyn_into().map_err(js)?;
    let text = JsFuture::from(response.text().map_err(js)?).await.map_err(js)?.as_string().unwrap_or_default();
    let body: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    if response.status() == 201 {
        body["url"].as_str().map(str::to_string).ok_or_else(|| "the portal didn't say where the file is".to_string())
    } else {
        Err(body["error"].as_str().map_or_else(|| format!("{} {}", response.status(), response.status_text()), str::to_string))
    }
}
