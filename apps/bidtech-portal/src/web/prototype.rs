//! A page's prototype link: `/<code>/<file>/<page>` is its page built as HTML when there is one
//! that plays it ([`crate::proto_html`]), else the editor's page made to present only that
//! prototype, full-window ([`crate::prototype`]); `/p/<code>/file` is the copy of the file the
//! editor presents and `/p/<code>/a/<name>` the HTML page's pictures. None asks anyone to sign in:
//! the link is for showing the product to anyone.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Path, Query, RawQuery, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use figcraft_engine::doc::NodeId;
use serde::Deserialize;

use super::{App, Problem, Shared, blocking, internal};
use crate::db::ProtoLink;
use crate::i18n::Lang;
use crate::prototype::{self, View};
use crate::roles::Role;

/// How long making the file waits for its turn to join it.
const WAIT: Duration = Duration::from_secs(60);

#[derive(Deserialize, Default)]
pub struct ViewQuery {
    view: Option<String>,
    device: Option<String>,
}

impl ViewQuery {
    fn view(&self) -> View {
        View::parse(self.view.as_deref(), self.device.as_deref())
    }
}

/// The link's address for `link` of the file named `file_name`, shown as `view`.
pub fn address(public_url: &str, link: &ProtoLink, file_name: &str, view: &View) -> String {
    let base = format!("{public_url}/{}/{}/{}", link.code, prototype::slug(file_name), prototype::slug(&link.page_name));
    match view {
        View::Fill => base,
        View::Fit => format!("{base}?view=fit"),
        View::Device(None) => format!("{base}?view=device"),
        View::Device(Some(d)) => format!("{base}?view=device&device={}", super::encode(d)),
    }
}

fn gone(lang: Lang) -> Problem {
    Problem::new(StatusCode::NOT_FOUND, lang.t("This prototype link doesn't work any more."))
}

/// The link `code` names, when its file is still there; with the file's name.
fn find(app: &App, code: &str) -> Result<Option<(ProtoLink, String)>, String> {
    let Some(link) = app.db.proto_link(code)? else { return Ok(None) };
    if app.db.file_trashed(&link.file)? {
        return Ok(None);
    }
    let Some(file) = app.db.file(&link.file)? else { return Ok(None) };
    Ok(Some((link, file.name)))
}

/// `GET /{code}`: the link's code alone leads to its whole address, with the file's and the page's
/// names as they are now (the query, such as `?view=device`, kept). A path that names no link is
/// the portal's usual missing page.
pub async fn short(State(app): State<Shared>, lang: Lang, Path(code): Path<String>, RawQuery(q): RawQuery) -> Result<Response, Problem> {
    to_whole(app, lang, code, q).await
}

/// `GET /{code}/{file}`: as [`short`], for an address cut after the file's name.
pub async fn short_named(
    State(app): State<Shared>,
    lang: Lang,
    Path((code, _)): Path<(String, String)>,
    RawQuery(q): RawQuery,
) -> Result<Response, Problem> {
    to_whole(app, lang, code, q).await
}

async fn to_whole(app: Shared, lang: Lang, code: String, q: Option<String>) -> Result<Response, Problem> {
    let a = app.clone();
    let found = blocking(move || find(&a, &code)).await?.map_err(internal)?;
    let Some((link, name)) = found else { return Err(Problem::new(StatusCode::NOT_FOUND, lang.t("Page not found."))) };
    let to = format!("/{}/{}/{}", link.code, prototype::slug(&name), prototype::slug(&link.page_name));
    // Temporary: the names follow the file and the page when they are renamed.
    Ok(Redirect::temporary(&q.map_or(to.clone(), |q| format!("{to}?{q}"))).into_response())
}

/// `GET /{code}/{file}/{page}`: the prototype, full-window. The names in the address are only for
/// people to read: the code alone finds the page.
pub async fn page(
    State(app): State<Shared>,
    lang: Lang,
    Path((code, _, _)): Path<(String, String, String)>,
    Query(q): Query<ViewQuery>,
) -> Result<Response, Problem> {
    let a = app.clone();
    let c = code.clone();
    let view = q.view();
    let v = view.clone();
    let found = blocking(move || -> Result<_, String> {
        let Some((link, name)) = find(&a, &c)? else { return Ok(None) };
        // The page built as HTML, when it plays this prototype; else the builder makes it now,
        // and again when an earlier run of the portal made it (its export may have played less).
        let built = a.db.proto_build(&link.code, &v.key())?;
        if built.as_ref().is_none_or(crate::proto_html::stale) {
            a.hub.feed().want_view(&link.file, &v);
        }
        let html = built.filter(crate::proto_html::served).map(|b| b.html);
        let fonts: Vec<String> = a.db.fonts()?.iter().map(|f| format!("/fonts/{}?p={}", f.id, link.code)).collect();
        Ok(Some((link, name, fonts.join(" "), html)))
    })
    .await?
    .map_err(internal)?;
    let Some((link, name, fonts, built)) = found else { return Err(gone(lang)) };
    if let Some(html) = built {
        let mut r = ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], html).into_response();
        let h = r.headers_mut();
        // `no-transform`: a proxy in front (Cloudflare) leaves the page as made; else it rewrites
        // the email addresses in the screens' selectable text and adds scripts the policy blocks.
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache, no-transform"));
        h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
        // The page's own script and style, its pictures from here; links leave it as links do.
        h.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(
                "default-src 'none'; img-src 'self' data:; media-src 'self'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; base-uri 'none'; form-action 'none'",
            ),
        );
        return Ok(r);
    }
    let file = match &view {
        View::Device(Some(d)) => format!("/p/{code}/file?view=device&device={}", super::encode(d)),
        v => format!("/p/{code}/file?view={}", v.id()),
    };
    let title = format!("{} – {}", link.page_name, name);
    let metas = [("bidtech-present", file.as_str()), ("bidtech-present-view", view.id()), ("bidtech-fonts", fonts.as_str())];
    let Some(html) = super::editor::with_metas(&app.index, &metas) else { return Err(internal("the editor's index.html has no </head>".into())) };
    // Its scripts and wasm are the editor's, beside `/app/`.
    let html = html.replacen("<head>", "<head>\n<base href=\"/app/\">", 1);
    let html = match (html.find("<title>"), html.find("</title>")) {
        (Some(a), Some(b)) if a < b => format!("{}<title>{}{}", &html[..a], super::editor::attr(&title), &html[b..]),
        _ => html,
    };
    let mut r = ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], html).into_response();
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    r.headers_mut().insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    Ok(r)
}

/// Who the portal joins the file as to make the prototype: whoever made the link while they may
/// still edit it, else the file's maker while they may.
pub(crate) fn maker(app: &App, link: &ProtoLink) -> Result<Option<i64>, String> {
    let file = app.db.file(&link.file)?;
    for who in [link.created_by, file.and_then(|f| f.created_by)].into_iter().flatten() {
        if app.db.file_role(who, &link.file)?.is_some_and(Role::can_edit) {
            return Ok(Some(who));
        }
    }
    Ok(None)
}

enum Made {
    Ready(Arc<Vec<u8>>),
    Gone,
    Busy,
}

/// `GET /p/{code}/file`: the copy of the file the prototype link presents.
pub async fn file(State(app): State<Shared>, lang: Lang, Path(code): Path<String>, Query(q): Query<ViewQuery>) -> Result<Response, Problem> {
    let view = q.view();
    let a = app.clone();
    let made = blocking(move || -> Result<Made, String> {
        let Some((link, _)) = find(&a, &code)? else { return Ok(Made::Gone) };
        if let Some(bytes) = a.protos.get(&code, &view) {
            return Ok(Made::Ready(bytes));
        }
        let Some(user) = maker(&a, &link)? else { return Ok(Made::Gone) };
        let Some(_turn) = a.joins.turn(WAIT) else { return Ok(Made::Busy) };
        let doc = crate::snapshot::document(&a, user, &link.file, "Prototype link")?;
        let Some(doc) = prototype::prepare(&doc, NodeId(link.page), &view) else { return Ok(Made::Gone) };
        let bytes = Arc::new(figcraft_format::save_bytes(&doc, None).map_err(|e| format!("couldn't save the prototype of {}: {e}", link.file))?);
        a.protos.put(&code, &view, bytes.clone());
        Ok(Made::Ready(bytes))
    })
    .await?
    .map_err(internal)?;
    match made {
        Made::Ready(bytes) => {
            let mut r = bytes.as_ref().clone().into_response();
            let h = r.headers_mut();
            h.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
            h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
            h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
            Ok(r)
        }
        Made::Gone => Err(gone(lang)),
        Made::Busy => Err(Problem::new(StatusCode::SERVICE_UNAVAILABLE, lang.t("The server is busy: try again in a minute."))),
    }
}

/// `GET /p/{code}/a/{name}`: a picture of the link's HTML page. Named by its content, so it never
/// changes: browsers keep it.
pub async fn asset(
    State(app): State<Shared>,
    lang: Lang,
    Path((code, name)): Path<(String, String)>,
    headers: axum::http::HeaderMap,
) -> Result<Response, Problem> {
    if !crate::proto_html::asset_name(&name) {
        return Err(gone(lang));
    }
    let a = app.clone();
    let n = name.clone();
    let bytes = blocking(move || -> Result<Option<Vec<u8>>, String> {
        if find(&a, &code)?.is_none() {
            return Ok(None);
        }
        a.blobs.get(&format!("protos/{code}/{n}"))
    })
    .await?
    .map_err(internal)?;
    let Some(bytes) = bytes else { return Err(gone(lang)) };
    let kind = match name.rsplit('.').next() {
        Some("jpg") => "image/jpeg",
        Some("mp4") => "video/mp4",
        Some("webm") => "video/webm",
        _ => "image/png",
    };
    // Videos are read in parts as they play and seek.
    let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok()).and_then(|v| byte_range(v, bytes.len()));
    let total = bytes.len();
    let mut r = match range {
        Some((from, to)) => {
            let mut r = (StatusCode::PARTIAL_CONTENT, bytes[from..=to].to_vec()).into_response();
            if let Ok(v) = HeaderValue::from_str(&format!("bytes {from}-{to}/{total}")) {
                r.headers_mut().insert(header::CONTENT_RANGE, v);
            }
            r
        }
        None => bytes.into_response(),
    };
    let h = r.headers_mut();
    h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=31536000, immutable"));
    Ok(r)
}

/// The bytes `from..=to` a `Range: bytes=…` header asks for in a file of `len` bytes (one range,
/// `a-b`, `a-` or `-n`); None for anything else, which gets the whole file.
fn byte_range(v: &str, len: usize) -> Option<(usize, usize)> {
    let spec = v.trim().strip_prefix("bytes=")?;
    if spec.contains(',') || len == 0 {
        return None;
    }
    let (a, b) = spec.split_once('-')?;
    let (a, b) = (a.trim(), b.trim());
    let (from, to) = if a.is_empty() {
        let n: usize = b.parse().ok()?;
        (len.saturating_sub(n), len - 1)
    } else {
        let from: usize = a.parse().ok()?;
        let to = if b.is_empty() { len - 1 } else { b.parse::<usize>().ok()?.min(len - 1) };
        (from, to)
    };
    (from <= to && from < len).then_some((from, to))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_range_asks_for_the_bytes_it_names_inside_the_file() {
        use super::byte_range;
        assert_eq!(byte_range("bytes=0-", 10), Some((0, 9)));
        assert_eq!(byte_range("bytes=2-4", 10), Some((2, 4)));
        assert_eq!(byte_range("bytes=-3", 10), Some((7, 9)));
        assert_eq!(byte_range("bytes=5-99", 10), Some((5, 9)), "up to the end");
        for whole in ["bytes=12-", "bytes=4-2", "bytes=0-1,4-5", "items=0-1", "bytes=x-"] {
            assert_eq!(byte_range(whole, 10), None, "{whole}");
        }
    }
}
