//! A file's or folder's own page, for its owners: who has access (people, teams, and for a file
//! its share links), rename, move and trash. Also the page a share link opens.
//!
//! Every change to who may do what reaches the open files at once ([`reconcile`]): a person whose
//! access went away is disconnected, one whose access changed joins again with the new one.

use axum::Form;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use maud::{Markup, html};
use serde::Deserialize;

use super::pages::{self, csrf, message, page};
use super::{Problem, Shared, Signed, blocking, internal, no_store, see_other};
use crate::db::{Db, FileRow, Folder, GrantRow, ShareLink, Team};
use crate::hub::reconcile;
use crate::i18n::Lang;
use crate::roles::{Object, Role, Subject};

/// Which page: a file's or a folder's.
#[derive(Clone, Debug)]
pub enum Which {
    File(String),
    Folder(i64),
}

#[derive(Clone, Debug)]
enum Item {
    File(FileRow),
    Folder(Folder),
}

impl Item {
    fn object(&self) -> Object {
        match self {
            Item::File(f) => Object::File(f.id.clone()),
            Item::Folder(f) => Object::Folder(f.id),
        }
    }

    fn name(&self) -> &str {
        match self {
            Item::File(f) => &f.name,
            Item::Folder(f) => &f.name,
        }
    }

    /// The folder holding it (None: the top level).
    fn parent(&self) -> Option<i64> {
        match self {
            Item::File(f) => f.folder,
            Item::Folder(f) => f.parent,
        }
    }

    /// This page's address.
    fn here(&self) -> String {
        match self {
            Item::File(f) => format!("/file/{}/share", f.id),
            Item::Folder(f) => format!("/folder/{}/share", f.id),
        }
    }

    /// Where the item itself opens.
    fn open(&self) -> String {
        match self {
            Item::File(f) => format!("/app/?file={}", f.id),
            Item::Folder(f) => format!("/folder/{}", f.id),
        }
    }
}

/// Everything the page shows.
struct View {
    item: Item,
    /// Grants on the item itself.
    grants: Vec<GrantRow>,
    /// Grants on the folders holding it, with the folder they are on, innermost first.
    inherited: Vec<(Folder, GrantRow)>,
    /// A file's share links that work.
    links: Vec<ShareLink>,
    /// Where the person may move it: the top level and the folders they may add to, by path.
    destinations: Vec<(Option<i64>, String)>,
    teams: Vec<Team>,
}

/// The item `which` names, if it exists and isn't in the trash.
fn find(db: &Db, which: &Which) -> Result<Option<Item>, String> {
    match which {
        // A file that doesn't exist counts as trashed.
        Which::File(id) => Ok(if db.file_trashed(id)? { None } else { db.file(id)?.map(Item::File) }),
        Which::Folder(id) => {
            let Some(f) = db.folder(*id)? else { return Ok(None) };
            Ok(if db.folder_trashed(*id)? { None } else { Some(Item::Folder(f)) })
        }
    }
}

/// `user`'s role on `item`.
fn role_on(db: &Db, user: i64, item: &Item) -> Result<Option<Role>, String> {
    match item {
        Item::File(f) => db.file_role(user, &f.id),
        Item::Folder(f) => db.folder_role(user, f.id),
    }
}

/// The folder's path as `user` may see it: the names of the folders holding it they may open.
fn path_of(db: &Db, user: i64, folder: i64) -> Result<String, String> {
    let mut names = Vec::new();
    for o in db.folder_chain(folder)? {
        if let Object::Folder(id) = o
            && db.folder_role(user, id)?.is_some()
            && let Some(f) = db.folder(id)?
        {
            names.push(f.name);
        }
    }
    names.reverse();
    Ok(names.join(" / "))
}

/// The page's contents for `user`, who must own the item. None: not found, or not theirs to
/// manage.
fn load(db: &Db, user: i64, which: &Which) -> Result<Option<View>, String> {
    let Some(item) = find(db, which)? else { return Ok(None) };
    if role_on(db, user, &item)? != Some(Role::Owner) {
        return Ok(None);
    }
    let grants = db.grant_rows(&item.object())?;
    let mut inherited = Vec::new();
    if let Some(p) = item.parent() {
        for o in db.folder_chain(p)? {
            if let Object::Folder(id) = o
                && let Some(f) = db.folder(id)?
            {
                for g in db.grant_rows(&o)? {
                    inherited.push((f.clone(), g));
                }
            }
        }
    }
    let links = match &item {
        Item::File(f) => db.share_links_of(&f.id)?,
        Item::Folder(_) => Vec::new(),
    };
    let mut destinations = vec![(None, String::new())];
    for f in db.all_folders()? {
        if f.trashed.is_some() || db.folder_trashed(f.id)? || !db.folder_role(user, f.id)?.is_some_and(Role::can_edit) {
            continue;
        }
        // A folder can't go inside itself or a folder inside it.
        if let Item::Folder(me) = &item
            && db.folder_chain(f.id)?.contains(&Object::Folder(me.id))
        {
            continue;
        }
        destinations.push((Some(f.id), path_of(db, user, f.id)?));
    }
    destinations.sort_by_key(|(_, path)| path.to_lowercase());
    Ok(Some(View { item, grants, inherited, links, destinations, teams: db.teams()? }))
}

fn subject_id(s: Subject) -> String {
    match s {
        Subject::User(u) => format!("user:{u}"),
        Subject::Team(t) => format!("team:{t}"),
    }
}

fn parse_subject(s: &str) -> Option<Subject> {
    let (kind, id) = s.split_once(':')?;
    let id = id.parse().ok()?;
    match kind {
        "user" => Some(Subject::User(id)),
        "team" => Some(Subject::Team(id)),
        _ => None,
    }
}

/// A `<select name="role">` of `roles`, `current` chosen.
fn role_select(lang: Lang, id: &str, label: &str, roles: &[Role], current: Role) -> Markup {
    html! {
        select id=(id) name="role" aria-label=(label) {
            @for r in roles { option value=(r.id()) selected[*r == current] { (pages::role_name(lang, *r)) } }
        }
    }
}

/// The roles a share link may give: never ownership.
const LINK_ROLES: [Role; 3] = [Role::Viewer, Role::Commenter, Role::Editor];

fn access_section(me: &Signed, v: &View) -> Markup {
    let lang = me.lang;
    let here = v.item.here();
    html! {
        h2 { (lang.t("Who has access")) }
        @if v.grants.is_empty() {
            p.muted { (lang.t("Nobody has access granted here.")) }
        } @else {
            table {
                thead { tr { th scope="col" { (lang.t("Name")) } th scope="col" { (lang.t("Access")) } th scope="col" { (lang.t("Actions")) } } }
                tbody {
                    @for (i, g) in v.grants.iter().enumerate() {
                        @let kind = if matches!(g.subject, Subject::Team(_)) { lang.t("Team") } else { lang.t("Person") };
                        tr {
                            td { (g.subject_name) span.muted { " · " (kind) } }
                            @if g.subject == Subject::User(me.user.id) {
                                td { (pages::role_name(lang, g.role)) }
                                td.muted { (lang.t("Your own access")) }
                            } @else {
                                td colspan="2" {
                                    form method="post" action=(here) {
                                        (csrf(&me.csrf))
                                        input type="hidden" name="subject" value=(subject_id(g.subject));
                                        div.row {
                                            (role_select(lang, &format!("role-{i}"), &lang.f("Access for {}", &g.subject_name), &Role::ALL, g.role))
                                            button.quiet type="submit" name="action" value="setrole" { (lang.t("Save")) }
                                            button.quiet type="submit" name="action" value="ungrant" { (lang.t("Remove")) }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        @if !v.inherited.is_empty() {
            h3 { (lang.t("From folders above")) }
            table {
                thead { tr { th scope="col" { (lang.t("Name")) } th scope="col" { (lang.t("Access")) } th scope="col" { (lang.t("Folder")) } } }
                tbody {
                    @for (f, g) in &v.inherited {
                        tr { td { (g.subject_name) } td { (pages::role_name(lang, g.role)) } td { (f.name) } }
                    }
                }
            }
        }
        div.panel {
            form method="post" action=(here) {
                (csrf(&me.csrf))
                div.row {
                    div { label for="grant-email" { (lang.t("Add a person by email")) } input #grant-email type="email" name="email" required maxlength="254"; }
                    div { label for="grant-role" { (lang.t("Access")) } (role_select(lang, "grant-role", lang.t("Access"), &Role::ALL, Role::Viewer)) }
                    button type="submit" name="action" value="grant" { (lang.t("Add")) }
                }
            }
            @if !v.teams.is_empty() {
                form method="post" action=(here) {
                    (csrf(&me.csrf))
                    div.row {
                        div {
                            label for="grant-team" { (lang.t("Add a team")) }
                            select #grant-team name="team" { @for t in &v.teams { option value=(t.id) { (t.name) } } }
                        }
                        div { label for="grant-team-role" { (lang.t("Access")) } (role_select(lang, "grant-team-role", lang.t("Access"), &Role::ALL, Role::Viewer)) }
                        button type="submit" name="action" value="grant_team" { (lang.t("Add")) }
                    }
                }
            }
        }
    }
}

fn links_section(me: &Signed, v: &View, new_link: Option<&str>) -> Markup {
    let lang = me.lang;
    let here = v.item.here();
    html! {
        h2 { (lang.t("Share links")) }
        p.muted { (lang.t("Anyone signed in to this portal who opens a share link gets its access to this file, until the link is revoked.")) }
        @if let Some(link) = new_link {
            div.note role="status" {
                p { (lang.t("The new share link (copy it now: it is shown only once):")) }
                p { code.link { (link) } }
            }
        }
        @if !v.links.is_empty() {
            table {
                thead { tr { th scope="col" { (lang.t("Access")) } th scope="col" { (lang.t("Created")) } th scope="col" { (lang.t("Actions")) } } }
                tbody {
                    @for l in &v.links {
                        tr {
                            td { (pages::role_name(lang, l.role)) }
                            td.muted { (pages::date(l.created)) }
                            td {
                                form method="post" action=(here) {
                                    (csrf(&me.csrf))
                                    input type="hidden" name="link" value=(l.id);
                                    button.quiet type="submit" name="action" value="unlink" { (lang.t("Revoke")) }
                                }
                            }
                        }
                    }
                }
            }
        }
        form.panel method="post" action=(here) {
            (csrf(&me.csrf))
            div.row {
                div { label for="link-role" { (lang.t("Access")) } (role_select(lang, "link-role", lang.t("Access"), &LINK_ROLES, Role::Viewer)) }
                button type="submit" name="action" value="link" { (lang.t("Create a share link")) }
            }
        }
    }
}

fn settings_section(me: &Signed, v: &View) -> Markup {
    let lang = me.lang;
    let here = v.item.here();
    let parent = v.item.parent();
    html! {
        h2 { (lang.t("Rename")) }
        form.panel method="post" action=(here) {
            (csrf(&me.csrf))
            div.row {
                div { label for="rename" { (lang.t("Name")) } input #rename type="text" name="name" required maxlength="200" value=(v.item.name()); }
                button type="submit" name="action" value="rename" { (lang.t("Rename")) }
            }
        }
        h2 { (lang.t("Move")) }
        form.panel method="post" action=(here) {
            (csrf(&me.csrf))
            div.row {
                div {
                    label for="move-to" { (lang.t("Move to")) }
                    select #move-to name="folder" {
                        @for (id, path) in &v.destinations {
                            option value=(id.map(|i| i.to_string()).unwrap_or_default()) selected[*id == parent] {
                                @if id.is_none() { (lang.t("My files (top level)")) } @else { (path) }
                            }
                        }
                    }
                }
                button type="submit" name="action" value="move" { (lang.t("Move")) }
            }
            p.muted { (lang.t("Moving changes who has access: the access of the folders it leaves no longer applies.")) }
        }
        h2 { (lang.t("Trash")) }
        form.panel method="post" action=(here) {
            (csrf(&me.csrf))
            p { (lang.t("In the trash nobody can open it; its owners can restore it from the trash page.")) }
            button type="submit" name="action" value="trash" { (lang.t("Move to trash")) }
        }
    }
}

fn view(me: &Signed, v: &View, error: Option<&str>, new_link: Option<&str>) -> Markup {
    let lang = me.lang;
    let back = v.item.parent().map_or_else(|| "/".to_string(), |p| format!("/folder/{p}"));
    let kind = match v.item {
        Item::File(_) => lang.t("File"),
        Item::Folder(_) => lang.t("Folder"),
    };
    html! {
        nav.crumbs aria-label=(lang.t("Back")) { a href=(back) { "‹ " (lang.t("Back")) } }
        h1 { (v.item.name()) span.muted { " · " (kind) } }
        p { a href=(v.item.open()) { (lang.t("Open")) } }
        (message(error, None))
        (access_section(me, v))
        @if matches!(v.item, Item::File(_)) { (links_section(me, v, new_link)) }
        (settings_section(me, v))
    }
}

async fn render(
    app: &Shared,
    me: &Signed,
    which: Which,
    status: StatusCode,
    error: Option<&str>,
    new_link: Option<&str>,
) -> Result<Response, Problem> {
    let (db, user) = (app.db.clone(), me.user.id);
    let found = blocking(move || load(&db, user, &which)).await?.map_err(internal)?;
    let lang = me.lang;
    let Some(v) = found else { return Err(Problem::not_found(lang)) };
    let title = lang.f("Share {}", v.item.name());
    let mut r = (status, page(lang, &title, Some((&me.user.name, &me.csrf, me.user.admin)), view(me, &v, error, new_link))).into_response();
    no_store(r.headers_mut());
    Ok(r)
}

pub async fn file_page(State(app): State<Shared>, me: Signed, Path(id): Path<String>) -> Result<Response, Problem> {
    render(&app, &me, Which::File(id), StatusCode::OK, None, None).await
}

pub async fn folder_page(State(app): State<Shared>, me: Signed, Path(id): Path<i64>) -> Result<Response, Problem> {
    render(&app, &me, Which::Folder(id), StatusCode::OK, None, None).await
}

#[derive(Deserialize)]
pub struct ActForm {
    csrf: String,
    action: String,
    email: Option<String>,
    team: Option<String>,
    subject: Option<String>,
    role: Option<String>,
    link: Option<String>,
    name: Option<String>,
    folder: Option<String>,
}

/// What an action came to.
enum Outcome {
    /// Done: show this page.
    Go(String),
    /// A new share link to show once.
    Link(String),
    /// The person asked for something they can't have: say why.
    Refused(&'static str),
    NotFound,
}

/// The change one form asks for, on an item `user` owns (`v`). Changes who may do what, so the
/// caller reconciles the open files afterwards.
fn change(app: &Shared, user: i64, admin: bool, v: &View, f: &ActForm) -> Result<Outcome, String> {
    let db = &app.db;
    let object = v.item.object();
    let target = match &object {
        Object::File(id) => id.clone(),
        Object::Folder(id) => format!("folder {id}"),
    };
    let role = f.role.as_deref().and_then(Role::parse);
    let here = Outcome::Go(v.item.here());
    match f.action.as_str() {
        "grant" | "grant_team" | "setrole" | "ungrant" => {
            let subject = match f.action.as_str() {
                "grant" => match db.user_by_email(f.email.as_deref().unwrap_or(""))? {
                    Some(u) => Subject::User(u.id),
                    None => return Ok(Outcome::Refused("No account has that email. An administrator can add it.")),
                },
                "grant_team" => match f.team.as_deref().and_then(|t| t.trim().parse().ok()).map(|t| db.team(t)).transpose()?.flatten() {
                    Some(t) => Subject::Team(t.id),
                    None => return Ok(Outcome::NotFound),
                },
                // Only the grants listed on this page.
                _ => match f.subject.as_deref().and_then(parse_subject).filter(|s| v.grants.iter().any(|g| g.subject == *s)) {
                    Some(s) => s,
                    None => return Ok(Outcome::NotFound),
                },
            };
            if subject == Subject::User(user) {
                return Ok(Outcome::Refused("You can't change your own access here."));
            }
            let new = if f.action == "ungrant" {
                None
            } else {
                match role {
                    Some(r) => Some(r),
                    None => return Ok(Outcome::NotFound),
                }
            };
            db.set_grant(subject, &object, new)?;
            db.audit(Some(user), "access changed", &target, &format!("{} {}", subject_id(subject), new.map_or("none", Role::id)))?;
            Ok(here)
        }
        "link" => {
            let (Item::File(file), Some(r)) = (&v.item, role.filter(|r| LINK_ROLES.contains(r))) else { return Ok(Outcome::NotFound) };
            let token = db.create_share_link(&file.id, r, user)?;
            db.audit(Some(user), "share link created", &target, r.id())?;
            Ok(Outcome::Link(format!("{}/s/{token}", app.cfg.public_url)))
        }
        "unlink" => {
            let Some(l) = f.link.as_deref().and_then(|l| l.trim().parse::<i64>().ok()).filter(|l| v.links.iter().any(|x| x.id == *l)) else {
                return Ok(Outcome::NotFound);
            };
            db.revoke_share_link(l)?;
            db.audit(Some(user), "share link revoked", &target, &l.to_string())?;
            Ok(here)
        }
        "rename" => {
            let Ok(name) = crate::db::clean_name(f.name.as_deref().unwrap_or("")) else {
                return Ok(Outcome::Refused("Write a name (at most 200 characters)."));
            };
            match &v.item {
                Item::File(file) => {
                    // The store's name is the one the editor shows.
                    app.hub.rename(&file.id, &name)?;
                    db.rename_file(&file.id, &name)?;
                }
                Item::Folder(folder) => db.rename_folder(folder.id, &name)?,
            }
            db.audit(Some(user), "renamed", &target, &name)?;
            Ok(here)
        }
        "move" => move_item(db, user, admin, v, f.folder.as_deref(), &target),
        "trash" => {
            match &v.item {
                Item::File(file) => db.set_file_trashed(&file.id, true)?,
                Item::Folder(folder) => db.set_folder_trashed(folder.id, true)?,
            }
            db.audit(Some(user), "moved to trash", &target, v.item.name())?;
            Ok(Outcome::Go(v.item.parent().map_or_else(|| "/".to_string(), |p| format!("/folder/{p}"))))
        }
        _ => Ok(Outcome::NotFound),
    }
}

fn move_item(db: &Db, user: i64, admin: bool, v: &View, to: Option<&str>, target: &str) -> Result<Outcome, String> {
    let to = match to.map(str::trim).filter(|s| !s.is_empty()) {
        None => None,
        Some(s) => match s.parse::<i64>() {
            Ok(id) => Some(id),
            Err(_) => return Ok(Outcome::NotFound),
        },
    };
    // Only where the page offered: the top level, or a folder they may add to (and, for a
    // folder, not inside itself).
    if !v.destinations.iter().any(|(id, _)| *id == to) {
        return Ok(Outcome::Refused("You can't move it there."));
    }
    match &v.item {
        Item::File(file) => db.move_file(&file.id, to)?,
        Item::Folder(folder) => db.move_folder(folder.id, to)?,
    }
    // Whoever moves it keeps owning it, whatever the folders it left gave them.
    if !admin && role_on(db, user, &v.item)? != Some(Role::Owner) {
        db.set_grant(Subject::User(user), &v.item.object(), Some(Role::Owner))?;
    }
    db.audit(Some(user), "moved", target, &to.map_or_else(|| "top level".to_string(), |t| format!("folder {t}")))?;
    Ok(Outcome::Go(v.item.here()))
}

async fn act(app: Shared, me: Signed, headers: HeaderMap, which: Which, f: ActForm) -> Result<Response, Problem> {
    me.check(&f.csrf, &headers, &app)?;
    let lang = me.lang;
    let (a, user, admin, w) = (app.clone(), me.user.id, me.user.admin, which.clone());
    let outcome = blocking(move || -> Result<Outcome, String> {
        let Some(v) = load(&a.db, user, &w)? else { return Ok(Outcome::NotFound) };
        let out = change(&a, user, admin, &v, &f)?;
        if matches!(out, Outcome::Go(_)) {
            reconcile(&a.db, &a.hub)?;
        }
        Ok(out)
    })
    .await?
    .map_err(internal)?;
    match outcome {
        Outcome::Go(to) => Ok(see_other(&to)),
        Outcome::Link(link) => render(&app, &me, which, StatusCode::OK, None, Some(&link)).await,
        Outcome::Refused(why) => render(&app, &me, which, StatusCode::BAD_REQUEST, Some(lang.t(why)), None).await,
        Outcome::NotFound => Err(Problem::not_found(lang)),
    }
}

pub async fn file_act(
    State(app): State<Shared>,
    me: Signed,
    Path(id): Path<String>,
    headers: HeaderMap,
    Form(f): Form<ActForm>,
) -> Result<Response, Problem> {
    act(app, me, headers, Which::File(id), f).await
}

pub async fn folder_act(
    State(app): State<Shared>,
    me: Signed,
    Path(id): Path<i64>,
    headers: HeaderMap,
    Form(f): Form<ActForm>,
) -> Result<Response, Problem> {
    act(app, me, headers, Which::Folder(id), f).await
}

/// `/s/<token>`: a share link. The signed-in person keeps the link's access to its file (it shows
/// under "Shared with me") and the file opens.
pub async fn open_link(State(app): State<Shared>, me: Signed, Path(token): Path<String>) -> Result<Response, Problem> {
    let (db, user) = (app.db.clone(), me.user.id);
    let file = blocking(move || -> Result<Option<String>, String> {
        let Some(link) = db.share_link(&token)? else { return Ok(None) };
        if db.file_trashed(&link.file)? {
            return Ok(None);
        }
        db.visit_share_link(user, link.id)?;
        db.audit(Some(user), "share link opened", &link.file, link.role.id())?;
        Ok(Some(link.file))
    })
    .await?
    .map_err(internal)?;
    match file {
        Some(f) => Ok(see_other(&format!("/app/?file={f}"))),
        None => Err(Problem::new(StatusCode::NOT_FOUND, me.lang.t("This share link doesn't work any more. Ask for a new one."))),
    }
}
