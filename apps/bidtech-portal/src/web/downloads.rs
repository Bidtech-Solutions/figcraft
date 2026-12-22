//! Downloads: a design file as `.figcraft` for those who may edit it, and the exports agents made
//! (`export_link`) for the person who connected them, or public ones for anyone with the link.

use std::time::Duration;

use axum::extract::{Path, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

use super::{Problem, Shared, Signed, blocking, internal, no_store};

/// How long a download waits for its turn to join the file.
const WAIT: Duration = Duration::from_secs(60);

/// `bytes` as a download named `name`.
pub fn attachment(name: &str, mime: &str, bytes: Vec<u8>) -> Response {
    let mut r = bytes.into_response();
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_str(mime).unwrap_or(HeaderValue::from_static("application/octet-stream")));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    let plain: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || " ._-()".contains(c) { c } else { '_' }).collect();
    let disposition = format!("attachment; filename=\"{plain}\"; filename*=UTF-8''{}", super::encode(name).replace('/', "%2F"));
    if let Ok(v) = HeaderValue::from_str(&disposition) {
        h.insert(header::CONTENT_DISPOSITION, v);
    }
    no_store(h);
    r
}

/// What a download of a file came to.
enum Download {
    Ready(String, Vec<u8>),
    Hidden,
    Refused,
    Busy,
}

/// `GET /file/{id}/download`: the file as it is now, as a `.figcraft` file, for its editors and
/// owners (not through a share link).
pub async fn file(State(app): State<Shared>, me: Signed, Path(id): Path<String>) -> Result<Response, Problem> {
    let lang = me.lang;
    let (a, user) = (app.clone(), me.user.id);
    let done = blocking(move || -> Result<Download, String> {
        let Some((role, link)) = crate::browse::open_role(&a.db, user, &id)? else { return Ok(Download::Hidden) };
        if link.is_some() || !role.can_edit() {
            return Ok(Download::Refused);
        }
        let name = a.db.file(&id)?.map(|f| f.name).unwrap_or_else(|| "Design".into());
        let Some(_turn) = a.joins.turn(WAIT) else { return Ok(Download::Busy) };
        let doc = crate::snapshot::document(&a, user, &id, "Download")?;
        let thumb = figcraft_engine::cmd::file::thumbnail(&doc);
        let bytes = figcraft_format::save_bytes(&doc, thumb.as_deref()).map_err(|e| format!("couldn't save {id}: {e}"))?;
        a.db.audit(Some(user), "file downloaded", &id, &name)?;
        Ok(Download::Ready(format!("{name}.figcraft"), bytes))
    })
    .await?
    .map_err(internal)?;
    match done {
        Download::Ready(name, bytes) => Ok(attachment(&name, "application/octet-stream", bytes)),
        Download::Hidden => Err(Problem::not_found(lang)),
        Download::Refused => Err(Problem::new(StatusCode::FORBIDDEN, lang.t("Only the file's editors and owners can download it."))),
        Download::Busy => Err(Problem::new(StatusCode::SERVICE_UNAVAILABLE, lang.t("The server is busy: try again in a minute."))),
    }
}

/// `GET /p/{token}`: an export an agent made public, for anyone with the link, signed in or not,
/// while it lasts. Shown in place (a document or a chat fetches the picture), never run: a sandbox
/// keeps an SVG's or PDF's scripts from acting on the portal, and search engines don't keep it.
pub async fn public_export(State(app): State<Shared>, Path(token): Path<String>) -> Response {
    let a = app.clone();
    let found = match blocking(move || crate::exports::find_public(&a.db, a.blobs.as_ref(), &token)).await {
        Ok(Ok(f)) => f,
        Ok(Err(e)) => return internal(e).into_response(),
        Err(p) => return p.into_response(),
    };
    let Some((e, bytes)) = found else { return StatusCode::NOT_FOUND.into_response() };
    let mut r = bytes.into_response();
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_str(&e.mime).unwrap_or(HeaderValue::from_static("application/octet-stream")));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-transform"));
    h.insert("x-robots-tag", HeaderValue::from_static("noindex, nofollow"));
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'none'; img-src data:; style-src 'unsafe-inline'; sandbox"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    let plain: String = e.name.chars().map(|c| if c.is_ascii_alphanumeric() || " ._-()".contains(c) { c } else { '_' }).collect();
    if let Ok(v) = HeaderValue::from_str(&format!("inline; filename=\"{plain}\"")) {
        h.insert(header::CONTENT_DISPOSITION, v);
    }
    r
}

/// `GET /x/{token}`: an export an agent made, for the person who connected it, while they may
/// still open its file.
pub async fn export(State(app): State<Shared>, me: Signed, Path(token): Path<String>) -> Result<Response, Problem> {
    let lang = me.lang;
    let (a, user) = (app.clone(), me.user.id);
    let found = blocking(move || crate::exports::find(&a.db, a.blobs.as_ref(), user, &token)).await?.map_err(internal)?;
    let Some((e, bytes)) = found else { return Err(Problem::not_found(lang)) };
    Ok(attachment(&e.name, &e.mime, bytes))
}
