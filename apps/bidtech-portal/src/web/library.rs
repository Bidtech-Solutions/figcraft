//! Assets in the browser ([`crate::assets`]): a folder's pictures (or your own at the top), uploading
//! several at once, renaming and deleting them, and each picture itself for whoever may see it.

use axum::Form;
use axum::extract::{Multipart, Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use maud::{Markup, html};
use serde::Deserialize;

use super::pages::{self, csrf, icon, page};
use super::{Problem, Shared, Signed, blocking, internal, no_store, see_other};
use crate::assets;
use crate::db::AssetRow;
use crate::i18n::Lang;
use crate::roles::Role;

#[derive(Deserialize)]
pub struct Where {
    folder: Option<String>,
}

fn folder_of(v: Option<&str>, lang: Lang) -> Result<Option<i64>, Problem> {
    super::files::folder_field(v).map_err(|()| Problem::not_found(lang))
}

fn back(folder: Option<i64>) -> String {
    folder.map_or_else(|| "/assets".into(), |f| format!("/assets?folder={f}"))
}

/// What the asset upload fields offer to pick: the pictures and videos [`assets::ingest`] keeps.
const ACCEPT: &str = "image/png,image/jpeg,image/webp,image/gif,image/svg+xml,.svg,video/mp4,video/quicktime,video/webm,.mp4,.m4v,.mov,.webm";

/// A size in bytes as people read it.
pub fn size(bytes: i64) -> String {
    match bytes {
        b if b >= 1024 * 1024 => format!("{:.1} MB", b as f64 / (1024.0 * 1024.0)),
        b if b >= 1024 => format!("{} KB", b / 1024),
        b => format!("{b} B"),
    }
}

/// What an asset is, in a few words: its kind, size in pixels and in bytes.
fn about(a: &AssetRow) -> String {
    let kind = match a.mime.as_str() {
        "video/quicktime" => "MOV".to_string(),
        m => m.strip_prefix("image/").or_else(|| m.strip_prefix("video/")).unwrap_or(m).trim_end_matches("+xml").to_uppercase(),
    };
    if a.width > 0 { format!("{kind} · {}×{} · {}", a.width, a.height, size(a.bytes)) } else { format!("{kind} · {}", size(a.bytes)) }
}

fn card(lang: Lang, token: &str, a: &AssetRow, role: Role) -> Markup {
    let action = format!("/asset/{}", a.id);
    let ask_id = format!("delete-asset-{}", a.id);
    let ask = pages::Ask {
        id: &ask_id,
        question: &lang.f("Delete {}?", &a.name),
        detail: lang.t("Designs that already use it keep their copy."),
        action: &action,
        yes: lang.t("Delete"),
    };
    html! {
        li.item {
            @if assets::is_video(&a.mime) {
                div.thumb { (icon("image")) video src=(action) muted preload="metadata" aria-hidden="true" {} }
            } @else {
                div.thumb { (icon("image")) img src=(action) alt="" loading="lazy"; }
            }
            div.meta {
                div {
                    a.name href=(action) target="_blank" rel="noopener" { (a.name) }
                    span.sub { (about(a)) }
                    span.sub { "ID " code { (a.id) } }
                }
                @if role.can_edit() {
                    div.acts {
                        (pages::confirm(
                            lang,
                            &ask,
                            html! { button.iconbtn type="button" popovertarget=(ask_id) aria-label=(lang.f("Delete {}", &a.name)) title=(lang.t("Delete")) { (icon("trash")) } },
                            html! { (csrf(token)) input type="hidden" name="action" value="delete"; },
                        ))
                    }
                }
            }
            @if role.can_edit() {
                details.rename {
                    summary { (lang.t("Rename")) }
                    form method="post" action=(action) {
                        (csrf(token))
                        input type="hidden" name="action" value="rename";
                        label for={ "name-" (a.id) } { (lang.t("Name")) }
                        input id={ "name-" (a.id) } type="text" name="name" value=(a.name) required maxlength="200";
                        p { button type="submit" { (lang.t("Save")) } }
                    }
                }
            }
        }
    }
}

/// `GET /assets[?folder=]`.
pub async fn list(State(app): State<Shared>, me: Signed, Query(w): Query<Where>) -> Result<Response, Problem> {
    let lang = me.lang;
    let folder = folder_of(w.folder.as_deref(), lang)?;
    let (db, user) = (app.db.clone(), me.user.id);
    let found = blocking(move || -> Result<_, String> {
        let Some((role, list)) = assets::list(&db, user, folder)? else { return Ok(None) };
        let named = match folder {
            Some(f) => db.folder(f)?.map(|f| f.name),
            None => None,
        };
        Ok(Some((role, list, named)))
    })
    .await?
    .map_err(internal)?;
    let Some((role, list, named)) = found else { return Err(Problem::not_found(lang)) };
    let title = match &named {
        Some(n) => lang.f("Assets in {}", n),
        None => lang.t("Assets").to_string(),
    };
    let token = me.csrf.as_str();
    let body = html! {
        @if let (Some(f), Some(n)) = (folder, &named) {
            nav.crumbs aria-label=(lang.t("Folder")) { a href="/" { (lang.t("My files")) } " › " a href={ "/folder/" (f) } { (n) } " › " }
        }
        h1 { (title) }
        p.muted {
            @if folder.is_some() { (lang.t("Everyone who can open this folder can use these pictures in designs, and so can the AI apps they connect.")) }
            @else { (lang.t("Your own pictures. Only you, and the AI apps you connect, can use them. Put pictures in a folder to share them.")) }
        }
        @if role.can_edit() {
            div.cards {
                details {
                    summary { span.ico { (icon("import")) } span { strong { (lang.t("Upload pictures")) } span.sub { (lang.t("PNG, JPEG, WebP, GIF, SVG, MP4, MOV or WebM")) } } }
                    div.more {
                        form method="post" action="/assets" enctype="multipart/form-data" {
                            (csrf(token))
                            input type="hidden" name="folder" value=(folder.map(|f| f.to_string()).unwrap_or_default());
                            label for="pictures" { (lang.t("Choose pictures")) }
                            input #pictures type="file" name="files" multiple required accept=(ACCEPT);
                            p.muted { (lang.f("Pictures larger than {} pixels are made smaller.", &assets::MAX_SIDE.to_string())) }
                            p { button type="submit" { (lang.t("Upload")) } }
                        }
                    }
                }
            }
        }
        @if list.is_empty() {
            p.muted { (lang.t("No assets here yet.")) }
        } @else {
            ul.items role="list" { @for a in &list { (card(lang, token, a, role)) } }
        }
    };
    let mut r = page(lang, &title, Some((&me.user.name, &me.csrf, me.user.admin)), body).into_response();
    no_store(r.headers_mut());
    Ok(r)
}

/// `POST /assets`: pictures from the upload form.
pub async fn upload(State(app): State<Shared>, me: Signed, headers: HeaderMap, mut form: Multipart) -> Result<Response, Problem> {
    let lang = me.lang;
    let max = app.cfg.max_file_mb.to_string();
    let too_big = || Problem::new(StatusCode::PAYLOAD_TOO_LARGE, lang.f("The file is larger than {} MB.", &max));
    let (mut token, mut folder, mut files) = (String::new(), None, Vec::new());
    while let Some(field) = form.next_field().await.map_err(|_| too_big())? {
        match field.name() {
            Some("csrf") => token = field.text().await.unwrap_or_default(),
            Some("folder") => folder = Some(field.text().await.unwrap_or_default()),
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
    let folder = folder_of(folder.as_deref(), lang)?;
    if files.is_empty() {
        return Err(Problem::new(StatusCode::BAD_REQUEST, lang.t("Choose a file.")));
    }
    let (a, user) = (app.clone(), me.user.id);
    let refused = blocking(move || -> Result<Vec<(String, &'static str)>, String> {
        let mut refused = Vec::new();
        for (name, bytes) in files {
            if let Err(why) = assets::add(&a.db, a.blobs.as_ref(), user, folder, &assets::name_from(&name), &bytes)? {
                refused.push((name, why));
            }
        }
        Ok(refused)
    })
    .await?
    .map_err(internal)?;
    if refused.is_empty() {
        return Ok(see_other(&back(folder)));
    }
    let why: Vec<String> = refused.iter().map(|(n, w)| format!("{n}: {}", lang.t(w))).collect();
    Err(Problem::new(StatusCode::BAD_REQUEST, why.join(" ")))
}

#[derive(Deserialize)]
pub struct Change {
    csrf: String,
    action: String,
    #[serde(default)]
    name: String,
}

/// `POST /asset/{id}`: rename or delete.
pub async fn change(
    State(app): State<Shared>,
    me: Signed,
    headers: HeaderMap,
    Path(id): Path<String>,
    Form(f): Form<Change>,
) -> Result<Response, Problem> {
    me.check(&f.csrf, &headers, &app)?;
    let lang = me.lang;
    let (a, user) = (app.clone(), me.user.id);
    let action = f.action.clone();
    let done = blocking(move || -> Result<Option<Option<i64>>, String> {
        let Some((asset, _)) = assets::find(&a.db, user, &id)? else { return Ok(None) };
        let ok = match action.as_str() {
            "rename" => assets::rename(&a.db, user, &id, &f.name)?,
            "delete" => assets::remove(&a.db, a.blobs.as_ref(), user, &id)?,
            _ => false,
        };
        Ok(ok.then_some(asset.folder))
    })
    .await?
    .map_err(internal)?;
    match done {
        Some(folder) => Ok(see_other(&back(folder))),
        None => Err(Problem::new(StatusCode::FORBIDDEN, lang.t("You can't change this asset."))),
    }
}

/// `GET /asset/{id}`: the picture itself, for whoever may see it.
pub async fn picture(State(app): State<Shared>, me: Signed, Path(id): Path<String>) -> Result<Response, Problem> {
    let lang = me.lang;
    let (a, user) = (app.clone(), me.user.id);
    let found = blocking(move || -> Result<_, String> {
        let Some((asset, _)) = assets::find(&a.db, user, &id)? else { return Ok(None) };
        let bytes = assets::bytes(a.blobs.as_ref(), &asset)?;
        Ok(Some((asset, bytes)))
    })
    .await?
    .map_err(internal)?;
    let Some((asset, bytes)) = found else { return Err(Problem::not_found(lang)) };
    Ok(picture_response(&asset.mime, &asset.name, bytes))
}

/// A kept picture as a response: never sniffed, kept private, and SVG unable to run anything.
pub fn picture_response(mime: &str, name: &str, bytes: Vec<u8>) -> Response {
    let mut r = bytes.into_response();
    let h = r.headers_mut();
    if let Ok(v) = HeaderValue::from_str(mime) {
        h.insert(header::CONTENT_TYPE, v);
    }
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=3600"));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'none'; style-src 'unsafe-inline'; sandbox"));
    let safe: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || " ._-".contains(*c)).collect();
    if let Ok(v) = HeaderValue::from_str(&format!("inline; filename=\"{}\"", if safe.is_empty() { "picture" } else { &safe })) {
        h.insert(header::CONTENT_DISPOSITION, v);
    }
    r
}

/// `GET /u/{token}`: the form to upload one picture by a link an agent made (the link is the
/// permission: no sign-in).
pub async fn link_page(State(app): State<Shared>, lang: Lang, Path(token): Path<String>) -> Result<Response, Problem> {
    let db = app.db.clone();
    let link = blocking(move || assets::upload_link(&db, &token)).await?.map_err(internal)?;
    let Some(link) = link else { return Err(link_gone(lang)) };
    if link.kind == assets::LinkKind::Snapshot.id() {
        let title = lang.t("Upload a page snapshot");
        let body = html! {
            h1 { (title) }
            p.muted { (lang.t("An AI app asked for this page snapshot (the JSON its page script made). It is kept for a day; this link works once.")) }
            form method="post" enctype="multipart/form-data" {
                label for="picture" { (lang.t("Choose the snapshot file")) }
                input #picture type="file" name="file" required accept="application/json,.json";
                p { button type="submit" { (lang.t("Upload")) } }
            }
        };
        return Ok(private(page(lang, title, None, body).into_response()));
    }
    let title = lang.t("Upload a picture");
    let body = html! {
        h1 { (title) }
        p.muted { (lang.t("An AI app asked for this picture. It is kept as an asset on the portal; this link works once.")) }
        form method="post" enctype="multipart/form-data" {
            label for="picture" { (lang.t("Choose a picture")) }
            input #picture type="file" name="file" required accept=(ACCEPT);
            p.muted { (lang.f("Pictures larger than {} pixels are made smaller.", &assets::MAX_SIDE.to_string())) }
            p { button type="submit" { (lang.t("Upload")) } }
        }
    };
    Ok(private(page(lang, title, None, body).into_response()))
}

#[derive(Deserialize)]
pub struct LinkQuery {
    name: Option<String>,
}

/// `PUT` or `POST /u/{token}`: one picture through an upload link. A form from [`link_page`] gets a
/// page back; a raw body (`curl -T picture.png URL`) gets JSON with the asset's id.
pub async fn link_upload(
    State(app): State<Shared>,
    lang: Lang,
    Path(token): Path<String>,
    Query(q): Query<LinkQuery>,
    request: axum::extract::Request,
) -> Result<Response, Problem> {
    let form = request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|t| t.trim_start().to_ascii_lowercase().starts_with("multipart/form-data"));
    let max = app.cfg.max_file_mb.to_string();
    let too_big = || Problem::new(StatusCode::PAYLOAD_TOO_LARGE, lang.f("The file is larger than {} MB.", &max));
    let (file_name, bytes) = if form {
        let mut parts = <Multipart as axum::extract::FromRequest<_>>::from_request(request, &()).await.map_err(|_| too_big())?;
        let mut found = None;
        while let Some(field) = parts.next_field().await.map_err(|_| too_big())? {
            if field.name() == Some("file") {
                let name = field.file_name().unwrap_or("").to_string();
                found = Some((name, field.bytes().await.map_err(|_| too_big())?));
                break;
            }
        }
        found.ok_or_else(|| Problem::new(StatusCode::BAD_REQUEST, lang.t("Choose a file.")))?
    } else {
        let bytes = axum::body::to_bytes(request.into_body(), usize::MAX).await.map_err(|_| too_big())?;
        (q.name.unwrap_or_default(), bytes)
    };
    if bytes.is_empty() {
        return Err(Problem::new(StatusCode::BAD_REQUEST, lang.t("Choose a file.")));
    }
    let a = app.clone();
    let done = blocking(move || assets::upload_by_link(&a.db, a.blobs.as_ref(), &token, &file_name, &bytes)).await?.map_err(internal)?;
    let kept = match done {
        assets::LinkUpload::Kept(k) => k,
        assets::LinkUpload::Snapshot(id) => {
            if !form {
                return Ok(private(axum::Json(serde_json::json!({"snapshot": id})).into_response()));
            }
            let title = lang.t("Snapshot uploaded");
            let body = html! {
                h1 { (title) }
                p { (lang.t("Tell the AI app it is done. Snapshot ID")) " " code { (id) } }
            };
            return Ok(private(page(lang, title, None, body).into_response()));
        }
        assets::LinkUpload::Gone => return Err(link_gone(lang)),
        assets::LinkUpload::Refused(why) => return Err(Problem::new(StatusCode::UNPROCESSABLE_ENTITY, lang.t(why))),
    };
    if !form {
        let v = serde_json::json!({"asset": kept.id, "name": kept.name, "mime": kept.mime, "width": kept.width, "height": kept.height});
        return Ok(private(axum::Json(v).into_response()));
    }
    let title = lang.t("Picture uploaded");
    let body = html! {
        h1 { (title) }
        p { (lang.f("“{}” is kept as an asset. Tell the AI app it is done.", &kept.name)) }
        p.muted { (lang.t("Asset ID")) " " code { (kept.id) } }
    };
    Ok(private(page(lang, title, None, body).into_response()))
}

fn link_gone(lang: Lang) -> Problem {
    Problem::new(StatusCode::GONE, lang.t("This upload link was used already or has run out. Ask the AI app for a new one."))
}

/// Not kept by browsers, and the link's token never sent on as a referrer.
fn private(mut r: Response) -> Response {
    no_store(r.headers_mut());
    r.headers_mut().insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    r
}
