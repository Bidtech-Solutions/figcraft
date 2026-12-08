//! The file list: your top level, folders, new files and folders, and importing `.figcraft` files.

use axum::Form;
use axum::extract::{Multipart, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use figcraft_collab::{Document, Replica};
use maud::{Markup, html};
use serde::Deserialize;

use super::pages::{self, csrf, page};
use super::{Problem, Shared, Signed, blocking, internal, no_store, see_other};
use crate::browse::{self, Listing};
use crate::db::{FileRow, Folder};
use crate::i18n::Lang;
use crate::roles::{Object, Role, Subject};

fn listing_table(lang: Lang, l: &Listing) -> Markup {
    html! {
        @if l.folders.is_empty() && l.files.is_empty() {
            p.muted { (lang.t("Nothing here yet.")) }
        } @else {
            table {
                thead { tr { th scope="col" { (lang.t("Name")) } th scope="col" { (lang.t("Your access")) } th scope="col" { (lang.t("Created")) } } }
                tbody {
                    @for (f, role) in &l.folders { (folder_row(lang, f, *role)) }
                    @for (f, role) in &l.files { (file_row(lang, f, *role)) }
                }
            }
        }
    }
}

fn folder_row(lang: Lang, f: &Folder, role: Role) -> Markup {
    html! {
        tr {
            td { span aria-hidden="true" { "▸ " } a href={ "/folder/" (f.id) } { (f.name) } span.muted { " · " (lang.t("Folder")) } }
            td { (pages::role_name(lang, role)) }
            td {}
        }
    }
}

fn file_row(lang: Lang, f: &FileRow, role: Role) -> Markup {
    html! {
        tr {
            td { a href={ "/app/?file=" (f.id) } { (f.name) } }
            td { (pages::role_name(lang, role)) }
            td.muted { (pages::date(f.created)) }
        }
    }
}

/// The forms for a new file, a new folder and an import, into `folder` (None: your top level).
fn add_forms(lang: Lang, token: &str, folder: Option<i64>) -> Markup {
    let folder = folder.map(|f| f.to_string()).unwrap_or_default();
    html! {
        div.panel {
            form method="post" action="/files" {
                (csrf(token))
                input type="hidden" name="folder" value=(folder);
                div.row {
                    div { label for="new-file" { (lang.t("New file")) } input #new-file type="text" name="name" required maxlength="200" placeholder=(lang.t("Untitled")); }
                    button type="submit" { (lang.t("Create")) }
                }
            }
            form method="post" action="/folders" {
                (csrf(token))
                input type="hidden" name="folder" value=(folder);
                div.row {
                    div { label for="new-folder" { (lang.t("New folder")) } input #new-folder type="text" name="name" required maxlength="200"; }
                    button type="submit" { (lang.t("Create")) }
                }
            }
            form method="post" action="/files/import" enctype="multipart/form-data" {
                (csrf(token))
                input type="hidden" name="folder" value=(folder);
                div.row {
                    div { label for="import" { (lang.t("Import a .figcraft file")) } input #import type="file" name="file" accept=".figcraft" required; }
                    button type="submit" { (lang.t("Import")) }
                }
            }
        }
    }
}

pub async fn home(State(app): State<Shared>, me: Signed) -> Result<Response, Problem> {
    let (db, user) = (app.db.clone(), me.user.id);
    let (mine, shared) =
        blocking(move || -> Result<_, String> { Ok((browse::top(&db, user)?, browse::shared_by_link(&db, user)?)) }).await?.map_err(internal)?;
    let lang = me.lang;
    let body = html! {
        h1 { (lang.t("My files")) }
        (add_forms(lang, &me.csrf, None))
        (listing_table(lang, &mine))
        @if !shared.is_empty() {
            h2 { (lang.t("Shared with me")) }
            (listing_table(lang, &Listing { folders: Vec::new(), files: shared }))
        }
    };
    let mut r = page(lang, lang.t("My files"), Some((&me.user.name, &me.csrf, me.user.admin)), body).into_response();
    no_store(r.headers_mut());
    Ok(r)
}

pub async fn folder(State(app): State<Shared>, me: Signed, Path(id): Path<i64>) -> Result<Response, Problem> {
    let (db, user) = (app.db.clone(), me.user.id);
    let found = blocking(move || browse::inside(&db, user, id)).await?.map_err(internal)?;
    let lang = me.lang;
    let Some(browse::Inside { folder, role, above, listing: l }) = found else { return Err(Problem::not_found(lang)) };
    let body = html! {
        nav.crumbs aria-label=(lang.t("Folder")) {
            a href="/" { (lang.t("My files")) }
            @for f in &above { " › " a href={ "/folder/" (f.id) } { (f.name) } }
            " › "
        }
        h1 { (folder.name) }
        @if role.can_edit() { (add_forms(lang, &me.csrf, Some(folder.id))) }
        (listing_table(lang, &l))
    };
    let mut r = page(lang, &folder.name, Some((&me.user.name, &me.csrf, me.user.admin)), body).into_response();
    no_store(r.headers_mut());
    Ok(r)
}

#[derive(Deserialize)]
pub struct NewForm {
    csrf: String,
    name: String,
    folder: Option<String>,
}

/// The folder a form names (empty: the top level).
fn folder_field(f: Option<&str>) -> Result<Option<i64>, ()> {
    match f.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) => s.parse().map(Some).map_err(|_| ()),
    }
}

/// Whether `user` may add to `folder`: anyone at their own top level, editors inside a folder.
fn may_add(db: &crate::db::Db, user: i64, folder: Option<i64>) -> Result<bool, String> {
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
fn add_document(app: &Shared, user: i64, folder: Option<i64>, name: &str, doc: Document) -> Result<Option<String>, String> {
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

pub async fn new_file(State(app): State<Shared>, me: Signed, headers: HeaderMap, Form(f): Form<NewForm>) -> Result<Response, Problem> {
    me.check(&f.csrf, &headers, &app)?;
    let lang = me.lang;
    let folder = folder_field(f.folder.as_deref()).map_err(|()| Problem::not_found(lang))?;
    let name = crate::db::clean_name(&f.name).map_err(|_| Problem::new(StatusCode::BAD_REQUEST, lang.t("Write a name (at most 200 characters).")))?;
    let (a, user) = (app.clone(), me.user.id);
    let made = blocking(move || add_document(&a, user, folder, &name, Document::new(&name))).await?.map_err(internal)?;
    match made {
        Some(id) => Ok(see_other(&format!("/app/?file={id}"))),
        None => Err(Problem::new(StatusCode::FORBIDDEN, lang.t("You can't add files here."))),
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
