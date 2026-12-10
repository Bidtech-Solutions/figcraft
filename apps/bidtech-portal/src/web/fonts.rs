//! The font library in the browser ([`crate::fonts`]): administrators add and delete fonts at
//! `/admin/fonts`; every signed-in person's editor loads them from `/fonts/{id}`.

use axum::Form;
use axum::extract::{Multipart, Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use maud::html;
use serde::Deserialize;

use super::pages::{self, csrf, page};
use super::{Problem, Shared, Signed, blocking, internal, no_store, see_other};
use crate::db::FontRow;

/// `GET /admin/fonts`.
pub async fn list(State(app): State<Shared>, me: Signed) -> Result<Response, Problem> {
    me.admin_only()?;
    let db = app.db.clone();
    let fonts = blocking(move || db.fonts()).await?.map_err(internal)?;
    Ok(view(&me, &fonts, None, StatusCode::OK))
}

fn view(me: &Signed, fonts: &[FontRow], error: Option<&str>, status: StatusCode) -> Response {
    let lang = me.lang;
    let body = html! {
        h1 { (lang.t("Fonts")) }
        p.muted { (lang.t("Fonts here are used by everyone's editor, by the AI apps and by the pictures the portal makes, so designs look the same for everyone.")) }
        (pages::message(error, None))
        h2 { (lang.t("Add a font")) }
        form.panel method="post" action="/admin/fonts" enctype="multipart/form-data" {
            (csrf(&me.csrf))
            label for="font-files" { (lang.t("Font files (TTF, OTF, TTC or OTC)")) }
            input #font-files type="file" name="files" multiple required accept=".ttf,.otf,.ttc,.otc,font/ttf,font/otf,font/collection";
            p { label { input type="checkbox" name="licence" value="1" required; " " (lang.t("Our licence lets us use these fonts on this server and share them with everyone in the organisation.")) } }
            p { button type="submit" { (lang.t("Add")) } }
        }
        @if fonts.is_empty() {
            p.muted { (lang.t("No fonts in the library yet.")) }
        } @else {
            table {
                thead { tr { th scope="col" { (lang.t("Family")) } th scope="col" { (lang.t("Style")) } th scope="col" { (lang.t("File")) } th scope="col" { (lang.t("Added")) } th scope="col" { (lang.t("Actions")) } } }
                tbody {
                    @for f in fonts {
                        tr {
                            td { (f.family) }
                            td { (f.style) }
                            td.muted { (f.file_name) " · " (super::library::size(f.bytes)) }
                            td.muted { (pages::date(f.created)) }
                            td {
                                form method="post" action={ "/admin/font/" (f.id) } {
                                    (csrf(&me.csrf))
                                    button.quiet type="submit" name="action" value="delete" aria-label=(lang.f("Delete {}", &format!("{} {}", f.family, f.style))) { (lang.t("Delete")) }
                                }
                            }
                        }
                    }
                }
            }
            p.muted { (lang.t("A deleted font stays in use on the server until it restarts. Text that used it keeps its words and is drawn with another font.")) }
        }
    };
    let mut r = (status, page(lang, lang.t("Fonts"), Some((&me.user.name, &me.csrf, me.user.admin)), body)).into_response();
    no_store(r.headers_mut());
    r
}

/// `POST /admin/fonts`: font files from the form.
pub async fn upload(State(app): State<Shared>, me: Signed, headers: HeaderMap, mut form: Multipart) -> Result<Response, Problem> {
    me.admin_only()?;
    let lang = me.lang;
    let too_big = || Problem::new(StatusCode::PAYLOAD_TOO_LARGE, lang.t("The font file is too large."));
    let (mut token, mut licence, mut files) = (String::new(), false, Vec::new());
    while let Some(field) = form.next_field().await.map_err(|_| too_big())? {
        match field.name() {
            Some("csrf") => token = field.text().await.unwrap_or_default(),
            Some("licence") => licence = field.text().await.unwrap_or_default() == "1",
            Some("files") => {
                let name = field.file_name().unwrap_or("").to_string();
                let bytes = field.bytes().await.map_err(|_| too_big())?;
                if !bytes.is_empty() {
                    files.push((name, bytes));
                }
            }
            _ => {}
        }
    }
    me.check(&token, &headers, &app)?;
    let refuse = |why: &str| -> Result<Response, Problem> { Err(Problem::new(StatusCode::BAD_REQUEST, why.to_string())) };
    if !licence {
        return refuse(lang.t("Confirm that your licence allows it."));
    }
    if files.is_empty() {
        return refuse(lang.t("Choose a file."));
    }
    let (a, user) = (app.clone(), me.user.id);
    let refused = blocking(move || -> Result<Vec<(String, &'static str)>, String> {
        let mut refused = Vec::new();
        for (name, bytes) in files {
            if let Err(why) = crate::fonts::add(&a.db, a.blobs.as_ref(), user, &name, &bytes)? {
                refused.push((name, why));
            }
        }
        Ok(refused)
    })
    .await?
    .map_err(internal)?;
    if refused.is_empty() {
        return Ok(see_other("/admin/fonts"));
    }
    let why: Vec<String> = refused.iter().map(|(n, w)| format!("{n}: {}", lang.t(w))).collect();
    let db = app.db.clone();
    let fonts = blocking(move || db.fonts()).await?.map_err(internal)?;
    Ok(view(&me, &fonts, Some(&why.join(" ")), StatusCode::BAD_REQUEST))
}

#[derive(Deserialize)]
pub struct Change {
    csrf: String,
    action: String,
}

/// `POST /admin/font/{id}`: delete.
pub async fn change(
    State(app): State<Shared>,
    me: Signed,
    headers: HeaderMap,
    Path(id): Path<String>,
    Form(f): Form<Change>,
) -> Result<Response, Problem> {
    me.admin_only()?;
    me.check(&f.csrf, &headers, &app)?;
    if f.action != "delete" {
        return Err(Problem::not_found(me.lang));
    }
    let (a, user) = (app.clone(), me.user.id);
    let done = blocking(move || crate::fonts::remove(&a.db, a.blobs.as_ref(), user, &id)).await?.map_err(internal)?;
    if done { Ok(see_other("/admin/fonts")) } else { Err(Problem::not_found(me.lang)) }
}

/// `GET /fonts/{id}`: a library font, for any signed-in person's editor. Its id names these bytes
/// only, so browsers keep it.
pub async fn file(State(app): State<Shared>, me: Signed, Path(id): Path<String>) -> Result<Response, Problem> {
    let a = app.clone();
    let found = blocking(move || -> Result<Option<Vec<u8>>, String> {
        if a.db.font(&id)?.is_none() {
            return Ok(None);
        }
        a.blobs.get(&crate::fonts::blob_key(&id))
    })
    .await?
    .map_err(internal)?;
    let Some(bytes) = found else { return Err(Problem::not_found(me.lang)) };
    let mut r = bytes.into_response();
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=31536000, immutable"));
    Ok(r)
}
