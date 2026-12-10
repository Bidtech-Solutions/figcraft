//! The file list: your top level, folders, new designs and boards, new folders, imports, and the
//! editor's own uploads (a document made or opened in the editor becomes a portal file).

use axum::Form;
use axum::body::Bytes;
use axum::extract::{Multipart, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use figcraft_collab::{Document, Replica};
use maud::{Markup, html};
use serde::Deserialize;
use serde_json::json;

use super::pages::{self, csrf, icon, page};
use super::{Problem, Shared, Signed, blocking, internal, no_store, see_other};
use crate::browse::{self, Listing};
use crate::db::{FileRow, Folder};
use crate::i18n::Lang;
use crate::roles::{Object, Role, Subject};

/// What a folder's card shows of what is inside: how many folders and files someone may open, and
/// the first few files.
#[derive(Default)]
struct Peek {
    folders: usize,
    files: usize,
    first: Vec<String>,
}

fn peek(db: &crate::db::Db, user: i64, folder: i64) -> Result<Peek, String> {
    Ok(match browse::inside(db, user, folder)? {
        Some(i) => Peek {
            folders: i.listing.folders.len(),
            files: i.listing.files.len(),
            first: i.listing.files.iter().take(4).map(|(f, _)| f.id.clone()).collect(),
        },
        None => Peek::default(),
    })
}

/// `n` things: `one` for one, `many` (with `{}`) for any other number.
fn count(lang: Lang, n: usize, one: &'static str, many: &'static str) -> String {
    if n == 1 { lang.t(one).to_string() } else { lang.f(many, &n.to_string()) }
}

/// Share and Move to trash for something its owner sees; the trash asks first.
fn owner_actions(lang: Lang, token: &str, kind: &str, id: &str, name: &str) -> Markup {
    let ask_id = format!("trash-{kind}-{id}");
    let action = format!("/{kind}/{id}/share");
    let ask = pages::Ask {
        id: &ask_id,
        question: &lang.f("Move {} to the trash?", name),
        detail: lang.t("You can restore it from the trash."),
        action: &action,
        yes: lang.t("Move to trash"),
    };
    html! {
        div.acts {
            a.iconbtn href=(action) aria-label=(lang.f("Share {}", name)) title=(lang.t("Share")) { (icon("share")) }
            (pages::confirm(
                lang,
                &ask,
                html! { button.iconbtn type="button" popovertarget=(ask_id) aria-label=(lang.f("Move {} to trash", name)) title=(lang.t("Move to trash")) { (icon("trash")) } },
                html! { (csrf(token)) input type="hidden" name="action" value="trash"; },
            ))
        }
    }
}

fn folder_card(lang: Lang, token: &str, f: &Folder, role: Role, p: &Peek) -> Markup {
    let contents = match (p.folders, p.files) {
        (0, 0) => lang.t("Empty folder").to_string(),
        (0, n) => count(lang, n, "1 file", "{} files"),
        (d, 0) => count(lang, d, "1 folder", "{} folders"),
        (d, n) => format!("{} · {}", count(lang, n, "1 file", "{} files"), count(lang, d, "1 folder", "{} folders")),
    };
    html! {
        li.item.folder {
            @if p.first.is_empty() {
                div.thumb.empty { (icon("folder")) }
            } @else {
                div.thumb {
                    div.stack {
                        @for id in &p.first { span { (icon("file")) img src={ "/thumb/" (id) } alt="" loading="lazy"; } }
                        @for _ in p.first.len()..4 { span {} }
                    }
                }
            }
            div.meta {
                span.kind { (icon("folder")) }
                div {
                    a.name href={ "/folder/" (f.id) } { (f.name) }
                    span.sub { (contents) " · " (pages::role_name(lang, role)) }
                }
                @if role.can_manage() { (owner_actions(lang, token, "folder", &f.id.to_string(), &f.name)) }
            }
        }
    }
}

fn file_card(lang: Lang, token: &str, f: &FileRow, role: Role) -> Markup {
    html! {
        li.item.project {
            div.thumb { (icon("file")) img src={ "/thumb/" (f.id) } alt="" loading="lazy"; }
            div.meta {
                div {
                    a.name href={ "/app/?file=" (f.id) } { (f.name) }
                    span.sub { (pages::role_name(lang, role)) " · " (pages::date(f.created)) }
                }
                @if role.can_manage() { (owner_actions(lang, token, "file", &f.id, &f.name)) }
            }
        }
    }
}

/// A listing as the pages show it: folders with what they hold, and files.
struct Shown {
    folders: Vec<(Folder, Role, Peek)>,
    files: Vec<(FileRow, Role)>,
}

/// Folders, then files, each under its heading when there are any.
fn sections(lang: Lang, token: &str, shown: &Shown) -> Markup {
    let (folders, files) = (&shown.folders, &shown.files);
    html! {
        @if folders.is_empty() && files.is_empty() {
            p.muted { (lang.t("Nothing here yet.")) }
        }
        @if !folders.is_empty() {
            h2 { (lang.t("Folders")) }
            ul.items role="list" { @for (f, role, p) in folders { (folder_card(lang, token, f, *role, p)) } }
        }
        @if !files.is_empty() {
            h2 { (lang.t("Files")) }
            ul.items role="list" { @for (f, role) in files { (file_card(lang, token, f, *role)) } }
        }
    }
}

/// `l`'s folders with what each holds, for [`sections`].
fn with_peeks(db: &crate::db::Db, user: i64, l: Listing) -> Result<Shown, String> {
    let mut folders = Vec::with_capacity(l.folders.len());
    for (f, r) in l.folders {
        let p = peek(db, user, f.id)?;
        folders.push((f, r, p));
    }
    Ok(Shown { folders, files: l.files })
}

/// The files `user` opened last and may still open, at most `limit`.
fn recent(db: &crate::db::Db, user: i64, limit: usize) -> Result<Vec<(FileRow, Role)>, String> {
    let mut out = Vec::new();
    for f in db.recents(user, limit * 3)? {
        if out.len() >= limit {
            break;
        }
        if let Some((r, _)) = browse::open_role(db, user, &f.id)? {
            out.push((f, r));
        }
    }
    Ok(out)
}

/// A transparent pixel: a file with no picture shows the icon under it.
const NO_PICTURE: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65,
    84, 120, 156, 99, 96, 96, 96, 96, 0, 0, 0, 5, 0, 1, 165, 246, 69, 64, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

/// `GET /thumb/{file}`: the file's picture for someone who may open it ([`crate::thumbs`]); a
/// transparent pixel when there is none (yet), so the card's icon shows.
pub async fn thumb(State(app): State<Shared>, me: Signed, Path(file): Path<String>) -> Response {
    let (a, user) = (app.clone(), me.user.id);
    let png = blocking(move || a.thumbs.png(&a, user, &file)).await;
    let (bytes, cache) = match png {
        Ok(Ok(Some(png))) => (png, "private, max-age=60"),
        Ok(Err(e)) => {
            log::warn!("thumbnail: {e}");
            (NO_PICTURE.to_vec(), "no-store")
        }
        // Not kept: the picture may be ready on the next visit.
        _ => (NO_PICTURE.to_vec(), "no-store"),
    };
    let mut r = bytes.into_response();
    r.headers_mut().insert(axum::http::header::CONTENT_TYPE, axum::http::HeaderValue::from_static("image/png"));
    r.headers_mut().insert(axum::http::header::CACHE_CONTROL, axum::http::HeaderValue::from_static(cache));
    r
}

/// The cards that add to `folder` (None: your top level): a new design or board straight away, a
/// named folder, an imported `.figcraft` file. The last two open in place (`details`), no scripts.
fn add_cards(lang: Lang, token: &str, folder: Option<i64>) -> Markup {
    let folder = folder.map(|f| f.to_string()).unwrap_or_default();
    let new = |kind: &str, ico: &str, title: &str, sub: &str| {
        html! {
            form method="post" action="/files" {
                (csrf(token))
                input type="hidden" name="folder" value=(folder);
                input type="hidden" name="kind" value=(kind);
                button.card type="submit" { span.ico { (icon(ico)) } span { strong { (title) } span.sub { (sub) } } }
            }
        }
    };
    html! {
        div.cards {
            (new("design", "design", lang.t("New design file"), lang.t("Start from a blank canvas")))
            (new("board", "board", lang.t("New board"), lang.t("Sticky notes, shapes and connectors")))
            details {
                summary { span.ico { (icon("folder")) } span { strong { (lang.t("New folder")) } span.sub { (lang.t("Keep files together")) } } }
                div.more {
                    form method="post" action="/folders" {
                        (csrf(token))
                        input type="hidden" name="folder" value=(folder);
                        label for="new-folder" { (lang.t("Folder name")) }
                        input #new-folder type="text" name="name" required maxlength="200";
                        p { button type="submit" { (lang.t("Create folder")) } }
                    }
                }
            }
            details {
                summary { span.ico { (icon("import")) } span { strong { (lang.t("Import file")) } span.sub { (lang.t("A .figcraft file from your computer")) } } }
                div.more {
                    form method="post" action="/files/import" enctype="multipart/form-data" {
                        (csrf(token))
                        input type="hidden" name="folder" value=(folder);
                        label for="import" { (lang.t("Choose a .figcraft file")) }
                        input #import type="file" name="file" accept=".figcraft" required;
                        p { button type="submit" { (lang.t("Import")) } }
                    }
                }
            }
        }
    }
}

pub async fn home(State(app): State<Shared>, me: Signed) -> Result<Response, Problem> {
    let (db, user) = (app.db.clone(), me.user.id);
    let (recents, mine, shared) = blocking(move || -> Result<_, String> {
        Ok((recent(&db, user, 8)?, with_peeks(&db, user, browse::top(&db, user)?)?, browse::shared_by_link(&db, user)?))
    })
    .await?
    .map_err(internal)?;
    let lang = me.lang;
    let token = me.csrf.as_str();
    let body = html! {
        h1 { (lang.t("My files")) }
        (add_cards(lang, token, None))
        @if !recents.is_empty() {
            h2 { (lang.t("Recents")) }
            ul.items role="list" { @for (f, role) in &recents { (file_card(lang, token, f, *role)) } }
        }
        (sections(lang, token, &mine))
        @if !shared.is_empty() {
            h2 { (lang.t("Shared with me")) }
            ul.items role="list" { @for (f, role) in &shared { (file_card(lang, token, f, *role)) } }
        }
    };
    let mut r = page(lang, lang.t("My files"), Some((&me.user.name, &me.csrf, me.user.admin)), body).into_response();
    no_store(r.headers_mut());
    Ok(r)
}

pub async fn folder(State(app): State<Shared>, me: Signed, Path(id): Path<i64>) -> Result<Response, Problem> {
    let (db, user) = (app.db.clone(), me.user.id);
    let found = blocking(move || -> Result<_, String> {
        let Some(i) = browse::inside(&db, user, id)? else { return Ok(None) };
        let (folder, role, above) = (i.folder, i.role, i.above);
        Ok(Some((folder, role, above, with_peeks(&db, user, i.listing)?)))
    })
    .await?
    .map_err(internal)?;
    let lang = me.lang;
    let Some((folder, role, above, shown)) = found else { return Err(Problem::not_found(lang)) };
    let body = html! {
        nav.crumbs aria-label=(lang.t("Folder")) {
            a href="/" { (lang.t("My files")) }
            @for f in &above { " › " a href={ "/folder/" (f.id) } { (f.name) } }
            " › "
        }
        h1 { (folder.name) }
        @if role.can_manage() { p { a href={ "/folder/" (folder.id) "/share" } { (lang.t("Share, rename, move or trash this folder")) } } }
        p { a href={ "/assets?folder=" (folder.id) } { (lang.t("Pictures for designs in this folder (assets)")) } }
        @if role.can_edit() { (add_cards(lang, &me.csrf, Some(folder.id))) }
        (sections(lang, &me.csrf, &shown))
    };
    let mut r = page(lang, &folder.name, Some((&me.user.name, &me.csrf, me.user.admin)), body).into_response();
    no_store(r.headers_mut());
    Ok(r)
}

fn search_form(lang: Lang, q: &str) -> Markup {
    html! {
        form role="search" method="get" action="/search" {
            div.row {
                div { label for="q" { (lang.t("Search files and folders")) } input #q type="search" name="q" value=(q) maxlength="200"; }
                button type="submit" { (lang.t("Search")) }
            }
        }
    }
}

#[derive(Deserialize)]
pub struct SearchQuery {
    q: Option<String>,
}

/// What `user` may open whose name holds `q` (any case), at most `limit` of each kind.
fn find_named(db: &crate::db::Db, user: i64, q: &str, limit: usize) -> Result<Listing, String> {
    let q = q.to_lowercase();
    let mut out = Listing::default();
    for f in db.all_folders()? {
        if out.folders.len() < limit
            && f.name.to_lowercase().contains(&q)
            && !db.folder_trashed(f.id)?
            && let Some(r) = db.folder_role(user, f.id)?
        {
            out.folders.push((f, r));
        }
    }
    for f in db.all_files()? {
        if out.files.len() < limit
            && f.name.to_lowercase().contains(&q)
            && let Some((r, _)) = browse::open_role(db, user, &f.id)?
        {
            out.files.push((f, r));
        }
    }
    Ok(out)
}

pub async fn search(State(app): State<Shared>, me: Signed, Query(sq): Query<SearchQuery>) -> Result<Response, Problem> {
    let q = sq.q.unwrap_or_default().trim().chars().take(200).collect::<String>();
    let lang = me.lang;
    let found = if q.is_empty() {
        None
    } else {
        let (db, user, q) = (app.db.clone(), me.user.id, q.clone());
        Some(blocking(move || find_named(&db, user, &q, 200).and_then(|l| with_peeks(&db, user, l))).await?.map_err(internal)?)
    };
    let body = html! {
        h1 { (lang.t("Search")) }
        (search_form(lang, &q))
        @if let Some(shown) = &found {
            p role="status" { (lang.f("Results for \"{}\"", &q)) }
            (sections(lang, &me.csrf, shown))
        }
    };
    let mut r = page(lang, lang.t("Search"), Some((&me.user.name, &me.csrf, me.user.admin)), body).into_response();
    no_store(r.headers_mut());
    Ok(r)
}

#[derive(Deserialize)]
pub struct NewForm {
    csrf: String,
    /// Empty or missing for a new design or board: it is named Untitled.
    #[serde(default)]
    name: String,
    folder: Option<String>,
    /// `board` for a board; anything else is a design file.
    kind: Option<String>,
}

/// The folder a form names (empty: the top level).
pub(crate) fn folder_field(f: Option<&str>) -> Result<Option<i64>, ()> {
    match f.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) => s.parse().map(Some).map_err(|_| ()),
    }
}

/// Whether `user` may add to `folder`: anyone at their own top level, editors inside a folder.
pub(crate) fn may_add(db: &crate::db::Db, user: i64, folder: Option<i64>) -> Result<bool, String> {
    match folder {
        None => Ok(true),
        Some(f) => Ok(!db.folder_trashed(f)? && db.folder_role(user, f)?.is_some_and(Role::can_edit)),
    }
}

pub async fn new_folder(State(app): State<Shared>, me: Signed, headers: HeaderMap, Form(f): Form<NewForm>) -> Result<Response, Problem> {
    me.check(&f.csrf, &headers, &app)?;
    let lang = me.lang;
    let parent = folder_field(f.folder.as_deref()).map_err(|()| Problem::not_found(lang))?;
    let name = crate::db::clean_name(&f.name).map_err(|_| Problem::new(StatusCode::BAD_REQUEST, lang.t("Write a name (at most 200 characters).")))?;
    let (db, user) = (app.db.clone(), me.user.id);
    let made = blocking(move || -> Result<Option<i64>, String> {
        if !may_add(&db, user, parent)? {
            return Ok(None);
        }
        let id = db.create_folder(parent, &name, user)?;
        // The maker owns what they make; inside a folder they also keep what it gives them.
        db.set_grant(Subject::User(user), &Object::Folder(id), Some(Role::Owner))?;
        db.audit(Some(user), "folder created", &id.to_string(), &name)?;
        Ok(Some(id))
    })
    .await?
    .map_err(internal)?;
    match made {
        Some(id) => Ok(see_other(&format!("/folder/{id}"))),
        None => Err(Problem::new(StatusCode::FORBIDDEN, lang.t("You can't add files here."))),
    }
}

/// Keep `doc` as a new file named `name` in `folder`, owned by `user`: its id. None: `user` may
/// not add files there.
pub(crate) fn add_document(app: &Shared, user: i64, folder: Option<i64>, name: &str, doc: Document) -> Result<Option<String>, String> {
    if !may_add(&app.db, user, folder)? {
        return Ok(None);
    }
    let snapshot = Replica::new(doc).snapshot().map_err(|e| e.to_string())?;
    let id = app.hub.publish(name, snapshot)?;
    let kept = (|| -> Result<(), String> {
        app.db.add_file(&id, folder, name, user)?;
        app.db.set_grant(Subject::User(user), &Object::File(id.clone()), Some(Role::Owner))?;
        app.db.audit(Some(user), "file created", &id, name)
    })();
    if let Err(e) = kept {
        // The store has a file nobody can reach: remove it rather than leave it behind.
        if let Err(r) = app.hub.remove(&id) {
            log::error!("file {id} is in the store but not the portal: {r}");
        }
        return Err(e);
    }
    Ok(Some(id))
}

/// A new, empty design file or board named `name`, as the editor makes one (`file.new`,
/// `file.newBoard`: a board's page is light).
pub(crate) fn blank(board: bool, name: &str) -> Document {
    let mut s = figcraft_engine::Session::empty();
    let cmd = if board { "file.newBoard" } else { "file.new" };
    match s.execute(cmd, &json!({ "name": name })) {
        Ok(_) => s.docs.pop().map_or_else(|| Document::new(name), |d| (*d.doc).clone()),
        Err(e) => {
            log::warn!("{cmd} failed ({e}); a plain document instead");
            Document::new(name)
        }
    }
}

pub async fn new_file(State(app): State<Shared>, me: Signed, headers: HeaderMap, Form(f): Form<NewForm>) -> Result<Response, Problem> {
    me.check(&f.csrf, &headers, &app)?;
    let lang = me.lang;
    let folder = folder_field(f.folder.as_deref()).map_err(|()| Problem::not_found(lang))?;
    let board = f.kind.as_deref() == Some("board");
    let wanted = if f.name.trim().is_empty() { lang.t(if board { "Untitled board" } else { "Untitled" }) } else { f.name.as_str() };
    let name = crate::db::clean_name(wanted).map_err(|_| Problem::new(StatusCode::BAD_REQUEST, lang.t("Write a name (at most 200 characters).")))?;
    let (a, user) = (app.clone(), me.user.id);
    let made = blocking(move || add_document(&a, user, folder, &name, blank(board, &name))).await?.map_err(internal)?;
    match made {
        Some(id) => Ok(see_other(&format!("/app/?file={id}"))),
        None => Err(Problem::new(StatusCode::FORBIDDEN, lang.t("You can't add files here."))),
    }
}

#[derive(Deserialize)]
pub struct UploadQuery {
    name: Option<String>,
    folder: Option<String>,
}

/// `POST /api/files?name=&folder=`, body a `.figcraft` file: the editor's page keeps a document made
/// or opened in it (a new design, a board, a file from the computer) as a portal file, then opens
/// that. The page's CSRF token comes in `X-CSRF-Token`; the answer is JSON, `{id, url}` or
/// `{error}`.
pub async fn upload(State(app): State<Shared>, me: Signed, headers: HeaderMap, Query(q): Query<UploadQuery>, body: Bytes) -> Response {
    let lang = me.lang;
    let answer = |status: StatusCode, v: serde_json::Value| {
        let mut r = (status, axum::Json(v)).into_response();
        no_store(r.headers_mut());
        r
    };
    let token = headers.get("x-csrf-token").and_then(|v| v.to_str().ok()).unwrap_or_default();
    if me.check(token, &headers, &app).is_err() {
        return answer(StatusCode::FORBIDDEN, json!({ "error": lang.t("This form expired. Try again.") }));
    }
    let Ok(folder) = folder_field(q.folder.as_deref()) else { return answer(StatusCode::NOT_FOUND, json!({ "error": lang.t("Page not found.") })) };
    let name = q.name.as_deref().map(name_of_upload).unwrap_or_else(|| lang.t("Untitled").to_string());
    if body.is_empty() {
        return answer(StatusCode::BAD_REQUEST, json!({ "error": lang.t("Choose a file.") }));
    }
    let (a, user) = (app.clone(), me.user.id);
    let made = blocking(move || -> Result<Result<Option<String>, ()>, String> {
        let Ok((doc, warnings)) = figcraft_format::load_bytes(&body) else { return Ok(Err(())) };
        for w in warnings {
            log::info!("upload of {name}: {w}");
        }
        add_document(&a, user, folder, &name, doc).map(Ok)
    })
    .await;
    match made {
        Ok(Ok(Ok(Some(id)))) => answer(StatusCode::CREATED, json!({ "id": id, "url": format!("/app/?file={id}") })),
        Ok(Ok(Ok(None))) => answer(StatusCode::FORBIDDEN, json!({ "error": lang.t("You can't add files here.") })),
        Ok(Ok(Err(()))) => answer(StatusCode::BAD_REQUEST, json!({ "error": lang.t("That isn't a FigCraft file it can read.") })),
        Ok(Err(e)) => {
            log::error!("upload: {e}");
            answer(StatusCode::INTERNAL_SERVER_ERROR, json!({ "error": lang.t("Something went wrong. Try again, or tell an administrator.") }))
        }
        Err(p) => answer(p.status, json!({ "error": p.message })),
    }
}

/// The file's name without its folder or `.figcraft`.
fn name_of_upload(file_name: &str) -> String {
    let base = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    let stem = base.strip_suffix(".figcraft").or_else(|| base.strip_suffix(".FIGCRAFT")).unwrap_or(base);
    crate::db::clean_name(stem).unwrap_or_else(|_| "Imported".into())
}

pub async fn import(State(app): State<Shared>, me: Signed, headers: HeaderMap, mut form: Multipart) -> Result<Response, Problem> {
    let lang = me.lang;
    let bad = |m: &'static str| Problem::new(StatusCode::BAD_REQUEST, lang.t(m));
    let (mut token, mut folder, mut upload) = (String::new(), None, None);
    while let Some(field) = form.next_field().await.map_err(|_| bad("Choose a file."))? {
        match field.name() {
            Some("csrf") => token = field.text().await.unwrap_or_default(),
            Some("folder") => folder = Some(field.text().await.unwrap_or_default()),
            Some("file") => {
                let name = field.file_name().unwrap_or("").to_string();
                let max = app.cfg.max_file_mb.to_string();
                let bytes =
                    field.bytes().await.map_err(|_| Problem::new(StatusCode::PAYLOAD_TOO_LARGE, lang.f("The file is larger than {} MB.", &max)))?;
                upload = Some((name, bytes));
            }
            _ => {}
        }
    }
    me.check(&token, &headers, &app)?;
    let folder = folder_field(folder.as_deref()).map_err(|()| Problem::not_found(lang))?;
    let Some((file_name, bytes)) = upload.filter(|(_, b)| !b.is_empty()) else { return Err(bad("Choose a file.")) };
    let name = name_of_upload(&file_name);
    let (a, user) = (app.clone(), me.user.id);
    let made = blocking(move || -> Result<Result<Option<String>, ()>, String> {
        let Ok((doc, warnings)) = figcraft_format::load_bytes(&bytes) else { return Ok(Err(())) };
        for w in warnings {
            log::info!("import of {name}: {w}");
        }
        add_document(&a, user, folder, &name, doc).map(Ok)
    })
    .await?
    .map_err(internal)?;
    match made {
        Ok(Some(id)) => Ok(see_other(&format!("/app/?file={id}"))),
        Ok(None) => Err(Problem::new(StatusCode::FORBIDDEN, lang.t("You can't add files here."))),
        Err(()) => Err(bad("That isn't a FigCraft file it can read.")),
    }
}

#[cfg(test)]
mod tests {
    use super::{folder_field, name_of_upload};

    #[test]
    fn an_upload_is_named_after_its_file() {
        assert_eq!(name_of_upload("C:\\Users\\a\\Poster v2.figcraft"), "Poster v2");
        assert_eq!(name_of_upload("logo.figcraft"), "logo");
        assert_eq!(name_of_upload(".figcraft"), "Imported");
    }

    #[test]
    fn a_folder_field_is_empty_or_a_number() {
        assert_eq!(folder_field(Some("")), Ok(None));
        assert_eq!(folder_field(None), Ok(None));
        assert_eq!(folder_field(Some(" 12 ")), Ok(Some(12)));
        assert!(folder_field(Some("12; DROP")).is_err());
    }
}
