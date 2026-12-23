//! The browser editor: `/app/?file=<id>` is its page with the file's join link in it (a fresh
//! ticket each time), and `/app/<file>` its scripts and wasm.

use axum::body::Body;
use axum::extract::{Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use figcraft_collab_net::Invite;
use serde::Deserialize;
use tower::ServiceExt as _;
use tower_http::services::ServeDir;

use super::{Problem, Shared, Signed, blocking, internal, no_store, see_other};
use crate::browse;
use crate::db::TicketKind;
use crate::secret::now;

/// `s` for an HTML attribute value in double quotes.
pub(crate) fn attr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
    out
}

/// The editor's `index.html` with `metas` (`<meta name content>`) added at the end of its head,
/// and the portal's icon when the page names none (FigCraft's own page has no icon, so the tab
/// would show the browser's blank one). None: it has no `</head>`.
pub fn with_metas(index: &str, metas: &[(&str, &str)]) -> Option<String> {
    let at = index.find("</head>")?;
    let mut tags: String = metas.iter().map(|(n, c)| format!("<meta name=\"{}\" content=\"{}\">\n", attr(n), attr(c))).collect();
    if !index[..at].contains("rel=\"icon\"") {
        tags.push_str("<link rel=\"icon\" href=\"/static/logo.png\">\n");
    }
    Some(format!("{}{tags}{}", &index[..at], &index[at..]))
}

/// The join link for `file` on the hub at `ws` (`wss://host/ws/`) with `token`, as the app reads it.
pub fn join_link(ws: &str, file: &str, token: &str) -> Result<String, String> {
    Invite::parse(&format!("figcraft://join?server={ws}&file={file}&token={token}")).map(|i| i.link())
}

#[derive(Deserialize)]
pub struct FileQuery {
    file: Option<String>,
}

/// How long a guest's page may stay in the file before it has to be opened again.
const GUEST_SECS: i64 = 12 * 3600;

pub async fn page(
    State(app): State<Shared>,
    me: Result<Signed, Response>,
    headers: HeaderMap,
    Query(q): Query<FileQuery>,
) -> Result<Response, Problem> {
    let Some(file) = q.file.filter(|f| !f.is_empty() && f.len() <= 128) else { return Ok(see_other("/")) };
    let me = match me {
        Ok(me) => me,
        // Not signed in: a guest who opened the file's share link, else the sign-in page.
        Err(to_sign_in) => return guest_page(app, headers, file, to_sign_in).await,
    };
    let lang = me.lang;
    let (a, user, session, ttl) = (app.clone(), me.user.id, me.session_hash.clone(), (me.expires - now()).max(60));
    let f = file.clone();
    let opened = blocking(move || -> Result<_, String> {
        let Some((role, link)) = browse::open_role(&a.db, user, &f)? else { return Ok(None) };
        let Some(row) = a.db.file(&f)? else { return Ok(None) };
        // A ticket for this tab only, valid while the sign-in lasts.
        let ticket = a.db.create_ticket(&f, user, link, Some(&session), TicketKind::Web, ttl)?;
        a.db.opened(user, &f)?;
        // Where a document made in this page goes: beside this file when this person may add
        // there, else to their top level.
        let folder = match row.folder {
            Some(f) if super::files::may_add(&a.db, user, Some(f))? => f.to_string(),
            _ => String::new(),
        };
        // The organisation's fonts, for the page to load (`/fonts/<id>`).
        let fonts: Vec<String> = a.db.fonts()?.iter().map(|f| format!("/fonts/{}", f.id)).collect();
        Ok(Some((role, row.name, ticket, folder, fonts.join(" "))))
    })
    .await?
    .map_err(internal)?;
    let Some((role, name, ticket, folder, fonts)) = opened else { return Err(Problem::not_found(lang)) };
    let ws = app.cfg.ws_url();
    let link = join_link(&ws, &file, &ticket).map_err(internal)?;
    // Owners share from the editor; editors see the file's link and its pages' prototype links.
    let share = if role.can_edit() { format!("/file/{file}/share?embed=1") } else { String::new() };
    let access = access_id(role);
    let metas = [
        ("figcraft-server", ws.as_str()),
        ("bidtech-join", link.as_str()),
        ("bidtech-file-name", name.as_str()),
        ("bidtech-access", access),
        ("bidtech-user", me.user.name.as_str()),
        ("bidtech-home", "/"),
        // For keeping documents made in the page as portal files (`/api/files`).
        ("bidtech-csrf", me.csrf.as_str()),
        ("bidtech-folder", folder.as_str()),
        // Owners share from the editor: its Share button opens this page in a dialog.
        ("bidtech-share", share.as_str()),
        ("bidtech-fonts", fonts.as_str()),
    ];
    let Some(html) = with_metas(&app.index, &metas) else { return Err(internal("the editor's index.html has no </head>".into())) };
    let mut r = ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], html).into_response();
    // The page holds a ticket: never kept by a cache, never sent on as a referrer.
    no_store(r.headers_mut());
    r.headers_mut().insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    Ok(r)
}

fn access_id(role: crate::roles::Role) -> &'static str {
    match role.access() {
        figcraft_collab::message::Access::Edit => "edit",
        figcraft_collab::message::Access::Comment => "comment",
        figcraft_collab::message::Access::View => "view",
    }
}

/// The editor's page for a guest of `file` (`to_sign_in` for anyone else): joined with the
/// access of the share link they opened, under their dish's name. Nothing of the portal's own
/// (keeping new documents, sharing) is offered.
async fn guest_page(app: Shared, headers: HeaderMap, file: String, to_sign_in: Response) -> Result<Response, Problem> {
    let (a, f) = (app.clone(), file.clone());
    let opened = blocking(move || -> Result<_, String> {
        let Some(guest) = a.guest(&headers)? else { return Ok(None) };
        if a.db.file_trashed(&f)? {
            return Ok(None);
        }
        let Some((link, role)) = a.db.guest_link(guest.id, &f)? else { return Ok(None) };
        let Some(row) = a.db.file(&f)? else { return Ok(None) };
        let ticket = a.db.create_guest_ticket(&f, guest.id, link, GUEST_SECS)?;
        let fonts: Vec<String> = a.db.fonts()?.iter().map(|f| format!("/fonts/{}", f.id)).collect();
        Ok(Some((role.min(crate::roles::Role::Editor), row.name, ticket, guest.name, fonts.join(" "))))
    })
    .await?
    .map_err(internal)?;
    let Some((role, name, ticket, guest, fonts)) = opened else { return Ok(to_sign_in) };
    let ws = app.cfg.ws_url();
    let link = join_link(&ws, &file, &ticket).map_err(internal)?;
    let metas = [
        ("figcraft-server", ws.as_str()),
        ("bidtech-join", link.as_str()),
        ("bidtech-file-name", name.as_str()),
        ("bidtech-access", access_id(role)),
        ("bidtech-user", guest.as_str()),
        ("bidtech-home", "/"),
        ("bidtech-fonts", fonts.as_str()),
    ];
    let Some(html) = with_metas(&app.index, &metas) else { return Err(internal("the editor's index.html has no </head>".into())) };
    let mut r = ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], html).into_response();
    no_store(r.headers_mut());
    r.headers_mut().insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    Ok(r)
}

/// A file of the built editor (`/app/<file>`). Trunk names scripts and wasm by their hash, so
/// those are kept by browsers for good; `.gz` copies beside them are sent to browsers that take
/// gzip.
pub async fn asset(State(app): State<Shared>, req: Request) -> Response {
    let (mut parts, body) = req.into_parts();
    let rest = parts.uri.path().strip_prefix("/app").unwrap_or("/").to_string();
    let Ok(uri) = rest.parse::<Uri>() else { return StatusCode::NOT_FOUND.into_response() };
    parts.uri = uri;
    let immutable = rest.ends_with(".wasm") || rest.ends_with(".js");
    let served = ServeDir::new(&app.cfg.site).precompressed_gzip().oneshot(Request::from_parts(parts, body)).await;
    let mut r = match served {
        Ok(r) => r.map(Body::new),
        Err(e) => match e {},
    };
    if r.status().is_success() {
        let cache = if immutable { "public, max-age=31536000, immutable" } else { "no-cache" };
        r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metas_go_in_the_head_escaped() {
        let page = with_metas("<html><head><title>x</title></head><body></body></html>", &[("bidtech-user", "A \"B\" <c>")]).unwrap();
        let (head, body) = page.split_once("</head>").unwrap();
        assert!(head.contains("content=\"A &quot;B&quot; &lt;c&gt;\""), "{head}");
        assert!(!body.contains("bidtech-user"));
        assert!(head.contains("rel=\"icon\""), "the tab shows the portal's icon: {head}");
        let own = with_metas("<html><head><link rel=\"icon\" href=\"/a.png\"></head></html>", &[]).unwrap();
        assert_eq!(own.matches("rel=\"icon\"").count(), 1, "a page's own icon stays the only one: {own}");
        assert!(with_metas("<html>no head end", &[]).is_none());
    }

    #[test]
    fn the_join_link_names_the_portal_s_hub_and_reads_back() {
        let token = "A".repeat(43);
        let link = join_link("wss://figcraft.localhost/ws/", "f1abc", &token).unwrap();
        let back = Invite::parse(&link).unwrap();
        assert_eq!((back.file.as_str(), back.token.as_str()), ("f1abc", token.as_str()));
        // The endpoint spells out the default port.
        let at = back.endpoint();
        assert!(at.starts_with("wss://figcraft.localhost") && at.ends_with("/ws/"), "{at}");
    }
}
