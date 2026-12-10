//! The trash: files and folders their owners moved there. Owners restore them or delete them for
//! good; deleting a folder deletes everything inside it.

use axum::Form;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use maud::html;
use serde::Deserialize;

use super::pages::{self, Ask, confirm, csrf, page};
use super::{Problem, Shared, Signed, blocking, internal, no_store, see_other};
use crate::db::{Db, FileRow, Folder};
use crate::hub::reconcile;
use crate::roles::{Object, Role};

/// What someone owns in the trash; with each, whether it sits inside a folder in the trash too.
struct Owned {
    folders: Vec<(Folder, bool)>,
    files: Vec<(FileRow, bool)>,
}

/// What `user` owns in the trash (put there themselves, not only inside a trashed folder).
fn owned_trash(db: &Db, user: i64) -> Result<Owned, String> {
    let mut folders = Vec::new();
    for f in db.all_folders()? {
        if f.trashed.is_some() && db.folder_role(user, f.id)? == Some(Role::Owner) {
            let above = f.parent.map(|p| db.folder_trashed(p)).transpose()?.unwrap_or(false);
            folders.push((f, above));
        }
    }
    let mut files = Vec::new();
    for f in db.all_files()? {
        if f.trashed.is_some() && db.file_role_any(user, &f.id)? == Some(Role::Owner) {
            let above = f.folder.map(|p| db.folder_trashed(p)).transpose()?.unwrap_or(false);
            files.push((f, above));
        }
    }
    Ok(Owned { folders, files })
}

pub async fn trash_page(State(app): State<Shared>, me: Signed) -> Result<Response, Problem> {
    let (db, user) = (app.db.clone(), me.user.id);
    let Owned { folders, files } = blocking(move || owned_trash(&db, user)).await?.map_err(internal)?;
    let lang = me.lang;
    let row = |kind: &str, id: String, name: &str, trashed: Option<i64>, above: bool| {
        html! {
            tr {
                td {
                    (name) span.muted { " · " (kind) }
                    @if above { br; span.muted { (lang.t("Inside a folder that is in the trash: restore that folder too.")) } }
                }
                td.muted { (trashed.map(pages::date).unwrap_or_default()) }
                td {
                    div.row {
                        form method="post" action="/trash" {
                            (csrf(&me.csrf))
                            input type="hidden" name="item" value=(id);
                            button.quiet type="submit" name="action" value="restore" aria-label=(lang.f("Restore {}", name)) { (lang.t("Restore")) }
                        }
                        @let ask_id = format!("delete-{}", id.replace(':', "-"));
                        (confirm(
                            lang,
                            &Ask {
                                id: &ask_id,
                                question: &lang.f("Delete {} forever?", name),
                                detail: lang.t("This can't be undone; a folder goes with everything inside it."),
                                action: "/trash",
                                yes: lang.t("Delete forever"),
                            },
                            html! { button.quiet type="button" popovertarget=(ask_id) aria-label=(lang.f("Delete {} forever", name)) { (lang.t("Delete forever")) } },
                            html! { (csrf(&me.csrf)) input type="hidden" name="item" value=(id); input type="hidden" name="action" value="delete"; },
                        ))
                    }
                }
            }
        }
    };
    let body = html! {
        h1 { (lang.t("Trash")) }
        p.muted { (lang.t("What you own and moved to the trash. Deleting forever can't be undone; a folder goes with everything inside it.")) }
        @if folders.is_empty() && files.is_empty() {
            p.muted { (lang.t("The trash is empty.")) }
        } @else {
            table {
                thead { tr { th scope="col" { (lang.t("Name")) } th scope="col" { (lang.t("Moved to trash")) } th scope="col" { (lang.t("Actions")) } } }
                tbody {
                    @for (f, above) in &folders { (row(lang.t("Folder"), format!("folder:{}", f.id), &f.name, f.trashed, *above)) }
                    @for (f, above) in &files { (row(lang.t("File"), format!("file:{}", f.id), &f.name, f.trashed, *above)) }
                }
            }
        }
    };
    let mut r = page(lang, lang.t("Trash"), Some((&me.user.name, &me.csrf, me.user.admin)), body).into_response();
    no_store(r.headers_mut());
    Ok(r)
}

#[derive(Deserialize)]
pub struct TrashForm {
    csrf: String,
    action: String,
    item: String,
}

/// Delete file `id` for good: from the store (whoever is in it is disconnected), then the portal
/// and its pictures.
fn delete_file(a: &super::App, id: &str) -> Result<(), String> {
    a.hub.remove(id)?;
    a.db.delete_file(id)?;
    a.thumbs.forget(id);
    crate::checkpoints::forget_file(&a.db, a.blobs.as_ref(), id)?;
    Ok(())
}

/// Delete folder `id` and everything inside it for good.
fn delete_folder(a: &super::App, id: i64, depth: usize) -> Result<(), String> {
    if depth > 1000 {
        return Err(format!("folder {id}: folders nested too deep to delete"));
    }
    for f in a.db.folders_in(Some(id))? {
        delete_folder(a, f.id, depth + 1)?;
    }
    for f in a.db.files_in(Some(id))? {
        delete_file(a, &f.id)?;
    }
    crate::assets::remove_folder(&a.db, a.blobs.as_ref(), id)?;
    a.db.delete_folder(id)
}

pub async fn act(State(app): State<Shared>, me: Signed, headers: HeaderMap, Form(f): Form<TrashForm>) -> Result<Response, Problem> {
    me.check(&f.csrf, &headers, &app)?;
    let lang = me.lang;
    let object = match f.item.split_once(':') {
        Some(("file", id)) => Object::File(id.to_string()),
        Some(("folder", id)) => match id.parse() {
            Ok(id) => Object::Folder(id),
            Err(_) => return Err(Problem::not_found(lang)),
        },
        _ => return Err(Problem::not_found(lang)),
    };
    let (a, user, action) = (app.clone(), me.user.id, f.action);
    let done = blocking(move || -> Result<bool, String> {
        let (db, hub) = (&a.db, &a.hub);
        // Only what the trash page lists for them.
        let Owned { folders, files } = owned_trash(db, user)?;
        let listed = match &object {
            Object::File(id) => files.iter().any(|(f, _)| f.id == *id),
            Object::Folder(id) => folders.iter().any(|(f, _)| f.id == *id),
        };
        if !listed {
            return Ok(false);
        }
        match (action.as_str(), &object) {
            ("restore", Object::File(id)) => db.set_file_trashed(id, false)?,
            ("restore", Object::Folder(id)) => db.set_folder_trashed(*id, false)?,
            ("delete", Object::File(id)) => delete_file(&a, id)?,
            ("delete", Object::Folder(id)) => delete_folder(&a, *id, 0)?,
            _ => return Ok(false),
        }
        let target = match &object {
            Object::File(id) => id.clone(),
            Object::Folder(id) => format!("folder {id}"),
        };
        db.audit(Some(user), if action == "restore" { "restored" } else { "deleted forever" }, &target, "")?;
        reconcile(db, hub)?;
        Ok(true)
    })
    .await?
    .map_err(internal)?;
    if done { Ok(see_other("/trash")) } else { Err(Problem::new(StatusCode::NOT_FOUND, lang.t("Not found, or you don't have access."))) }
}
