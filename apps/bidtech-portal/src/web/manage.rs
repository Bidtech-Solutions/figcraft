//! A file's or folder's own page, for its owners: who has access (people, teams, and for a file
//! its share link), rename, move and trash. Also the page a share link opens.
//!
//! A file has one share link, which its owners give viewer, commenter or editor access or turn
//! off, and which shows again (to copy) whenever they share. Each page of a file has a prototype
//! link anyone can watch without signing in ([`crate::prototype`]); the file's editors see both
//! links here too (the editor's Share dialog), without the owners' settings.
//!
//! Every change to who may do what reaches the open files at once ([`reconcile`]): a person whose
//! access went away is disconnected, one whose access changed joins again with the new one.

use axum::Form;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use maud::{Markup, html};
use serde::Deserialize;

use super::pages::{self, csrf, message, page};
use super::{Problem, Shared, Signed, blocking, internal, no_store, see_other};
use crate::db::{Db, FileLink, FileRow, Folder, GrantRow, ProtoLink, ShareLink, Team};
use crate::hub::reconcile;
use crate::i18n::Lang;
use crate::prototype::View as ProtoView;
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
    /// The viewer's role on the item: an owner manages it, an editor sees its links.
    role: Role,
    /// A file's own share link (none yet: only for an editor, before an owner shared).
    link: Option<FileLink>,
    /// A file's links from before it had its own, that still work.
    links: Vec<ShareLink>,
    /// The prototype link of the page the editor shows, when it says which.
    proto: Option<ProtoLink>,
    /// How the prototype link shows its page (the page's query).
    proto_view: ProtoView,
    /// The file's other pages' prototype links.
    protos: Vec<ProtoLink>,
    /// Where the person may move it: the top level and the folders they may add to, by path.
    destinations: Vec<(Option<i64>, String)>,
    teams: Vec<Team>,
    /// This page's address: the item's share page, `?embed=1` in the editor's Share dialog.
    here: String,
    /// Shown in the editor's Share dialog: who has access and share links only.
    embed: bool,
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

/// The page's contents for `user`, who must own the item, or for a file may edit it. None: not
/// found, or not theirs to see. `q` says which page's prototype link to show.
fn load(db: &Db, user: i64, which: &Which, q: &EmbedQuery) -> Result<Option<View>, String> {
    let Some(item) = find(db, which)? else { return Ok(None) };
    let Some(role) = role_on(db, user, &item)? else { return Ok(None) };
    let sees = match item {
        Item::File(_) => role.can_edit(),
        Item::Folder(_) => role == Role::Owner,
    };
    if !sees {
        return Ok(None);
    }
    let (link, proto, protos) = match &item {
        Item::File(f) => {
            let link = if role == Role::Owner { Some(db.ensure_file_link(&f.id, user)?) } else { db.file_link(&f.id)? };
            let proto = match q.page() {
                Some((page, name)) => Some(db.ensure_proto_link(&f.id, page, &name, user)?),
                None => None,
            };
            let protos = db.proto_links_of(&f.id)?.into_iter().filter(|p| proto.as_ref().is_none_or(|c| c.code != p.code)).collect();
            (link, proto, protos)
        }
        Item::Folder(_) => (None, None, Vec::new()),
    };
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
    let here = item.here();
    Ok(Some(View {
        item,
        grants,
        inherited,
        role,
        link,
        links,
        proto,
        proto_view: q.view(),
        protos,
        destinations,
        teams: db.teams()?,
        here,
        embed: false,
    }))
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
    let here = v.here.clone();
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

/// Copying a link: the one script these pages have (Bidtech's exception, packaging/bidtech/README.md).
/// Without it the field still selects whole for copying by hand.
const COPY_SCRIPT: &str = "document.addEventListener('click',function(e){var b=e.target.closest('[data-copy]');if(!b)return;var i=document.getElementById(b.getAttribute('data-copy'));if(!i)return;i.select();var done=function(){b.textContent=b.getAttribute('data-done');var s=document.getElementById('copy-status');if(s)s.textContent=b.getAttribute('data-done');};if(navigator.clipboard&&window.isSecureContext){navigator.clipboard.writeText(i.value).then(done,function(){if(document.execCommand('copy'))done();});}else if(document.execCommand('copy')){done();}});";

/// A link to copy: the address in a read-only field, and a Copy button.
fn copy_field(lang: Lang, id: &str, label: &str, value: &str) -> Markup {
    html! {
        div.row.copy {
            div.grow {
                label for=(id) { (label) }
                input id=(id) type="text" readonly value=(value) onfocus="this.select()";
            }
            button.quiet type="button" data-copy=(id) data-done=(lang.t("Copied")) { (lang.t("Copy link")) }
        }
    }
}

/// The access a file's link gives, for the select: `off` when it is turned off.
fn link_choice(link: &FileLink) -> &'static str {
    if link.enabled { link.role.id() } else { "off" }
}

fn links_section(me: &Signed, app_url: &str, v: &View) -> Markup {
    let lang = me.lang;
    let here = v.here.clone();
    let owner = v.role == Role::Owner;
    html! {
        h2 { (lang.t("Share link")) }
        @match &v.link {
            Some(link) => {
                @let url = format!("{app_url}/s/{}", link.token);
                @if link.enabled {
                    p.muted { (lang.f("Anyone with the link can open this file as {}, without an account: people who aren't signed in join as guests.", &pages::role_name(lang, link.role).to_lowercase())) }
                } @else {
                    p.muted { (lang.t("The link is turned off: only people added above can open this file.")) }
                }
                (copy_field(lang, "share-link", lang.t("Link to this file"), &url))
                @if owner {
                    form.panel method="post" action=(here) {
                        (csrf(&me.csrf))
                        div.row {
                            div {
                                label for="link-role" { (lang.t("Anyone with the link")) }
                                select #link-role name="role" {
                                    option value="off" selected[link_choice(link) == "off"] { (lang.t("Can't open it (link off)")) }
                                    @for r in LINK_ROLES { option value=(r.id()) selected[link_choice(link) == r.id()] { (pages::role_name(lang, r)) } }
                                }
                            }
                            button type="submit" name="action" value="linkrole" { (lang.t("Save")) }
                        }
                    }
                }
            }
            None => p.muted { (lang.t("The file's owners haven't shared a link to it yet.")) }
        }
        @if owner && !v.links.is_empty() {
            h3 { (lang.t("Older share links")) }
            p.muted { (lang.t("Links made before the file had its own still work until you revoke them.")) }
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
    }
}

/// The prototype links: the page the editor shows, with how it shows, then the file's others.
fn proto_section(me: &Signed, app_url: &str, v: &View) -> Markup {
    let lang = me.lang;
    let name = v.item.name();
    let (view, device) = match &v.proto_view {
        ProtoView::Device(d) => ("device", d.clone().unwrap_or_default()),
        other => (other.id(), String::new()),
    };
    html! {
        h2 { (lang.t("Prototype link")) }
        p.muted { (lang.t("Anyone with a page's prototype link sees its prototype full-screen, as the finished product, without signing in. Each page has its own link.")) }
        @match &v.proto {
            Some(p) => {
                @let url = super::prototype::address(app_url, p, name, &v.proto_view);
                h3 { (lang.f("Page {}", &p.page_name)) }
                form.panel method="get" action=(v.item.here()) {
                    @if v.embed { input type="hidden" name="embed" value="1"; }
                    input type="hidden" name="page" value=(p.page);
                    input type="hidden" name="pageName" value=(p.page_name);
                    div.row {
                        div {
                            label for="proto-view" { (lang.t("Show it")) }
                            select #proto-view name="view" {
                                option value="fill" selected[view == "fill"] { (lang.t("Fill the screen's width (web)")) }
                                option value="fit" selected[view == "fit"] { (lang.t("Fit the whole frame")) }
                                option value="device" selected[view == "device"] { (lang.t("On a device")) }
                            }
                        }
                        div {
                            label for="proto-device" { (lang.t("Device")) }
                            select #proto-device name="device" {
                                option value="" selected[device.is_empty()] { (lang.t("The page's own, or one that suits it")) }
                                @for d in crate::prototype::devices() { option value=(d) selected[device == d] { (d) } }
                            }
                        }
                        button.quiet type="submit" { (lang.t("Update the link")) }
                    }
                }
                (copy_field(lang, "proto-link", lang.t("Prototype link to this page"), &url))
                p { a href=(url) target="_blank" rel="noopener" { (lang.t("Open the prototype")) } }
            }
            None => p.muted { (lang.t("Open the file and use Share on a page to get its prototype link.")) }
        }
        @if !v.protos.is_empty() {
            h3 { (lang.t("Other pages")) }
            ul.plain {
                @for p in &v.protos {
                    @let url = super::prototype::address(app_url, p, name, &ProtoView::Fill);
                    li { (p.page_name) ": " a href=(url) target="_blank" rel="noopener" { (url) } }
                }
            }
        }
    }
}

fn settings_section(me: &Signed, v: &View) -> Markup {
    let lang = me.lang;
    let here = v.here.clone();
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

/// What an action left to say: an invitation.
#[derive(Default)]
struct Said<'a> {
    invited: Option<(&'a str, Option<&'a str>)>,
}

fn invited_note(lang: Lang, email: &str, link: Option<&str>) -> Markup {
    html! {
        div.note role="status" {
            @match link {
                None => p { (lang.f("Invited {}. They got an email to join and open it.", email)) },
                Some(link) => {
                    p { (lang.f("Invited {}. No email could be sent: pass them this link to join (it works once):", email)) }
                    p { code.link { (link) } }
                }
            }
        }
    }
}

fn view(me: &Signed, app_url: &str, v: &View, error: Option<&str>, said: &Said<'_>) -> Markup {
    let lang = me.lang;
    let back = v.item.parent().map_or_else(|| "/".to_string(), |p| format!("/folder/{p}"));
    let kind = match v.item {
        Item::File(_) => lang.t("File"),
        Item::Folder(_) => lang.t("Folder"),
    };
    html! {
        @if v.embed {
            h1 { (lang.f("Share {}", v.item.name())) }
        } @else {
            nav.crumbs aria-label=(lang.t("Back")) { a href=(back) { "‹ " (lang.t("Back")) } }
            h1 { (v.item.name()) span.muted { " · " (kind) } }
            p { a href=(v.item.open()) { (lang.t("Open")) } }
        }
        (message(error, None))
        p.sr #copy-status role="status" aria-live="polite" {}
        @if let Some((email, link)) = said.invited { (invited_note(lang, email, link)) }
        @if v.role == Role::Owner { (access_section(me, v)) }
        @if matches!(v.item, Item::File(_)) {
            (links_section(me, app_url, v))
            (proto_section(me, app_url, v))
        }
        @if let Item::File(f) = &v.item {
            h2 { (lang.t("Download")) }
            p {
                a href={ "/file/" (f.id) "/download" } download { (lang.t("Download as .figcraft")) }
                " "
                span.muted { (lang.t("Editors and owners can download the file as it is now, to open in FigCraft or keep a copy.")) }
            }
        }
        @if !v.embed && v.role == Role::Owner { (settings_section(me, v)) }
        script { (maud::PreEscaped(COPY_SCRIPT)) }
    }
}

#[derive(Deserialize, Default, Clone)]
pub struct EmbedQuery {
    embed: Option<String>,
    /// The page the editor shows (its id) and its name: its prototype link shows.
    page: Option<String>,
    #[serde(rename = "pageName")]
    page_name: Option<String>,
    /// How that link shows the page ([`ProtoView`]).
    view: Option<String>,
    device: Option<String>,
}

impl EmbedQuery {
    fn on(&self) -> bool {
        self.embed.as_deref() == Some("1")
    }

    fn page(&self) -> Option<(u64, String)> {
        let id = self.page.as_deref()?.trim().parse::<u64>().ok().filter(|id| *id > 0)?;
        let name = self.page_name.as_deref().map(str::trim).filter(|n| !n.is_empty()).unwrap_or("Page");
        Some((id, name.to_string()))
    }

    fn view(&self) -> ProtoView {
        ProtoView::parse(self.view.as_deref(), self.device.as_deref().filter(|d| !d.is_empty()))
    }

    /// The query that keeps this page's choices (the dialog, the page) on its address.
    fn keep(&self) -> String {
        let mut q = Vec::new();
        if self.on() {
            q.push("embed=1".to_string());
        }
        if let Some((id, name)) = self.page() {
            q.push(format!("page={id}&pageName={}", super::encode(&name)));
        }
        if q.is_empty() { String::new() } else { format!("?{}", q.join("&")) }
    }
}

async fn render(
    app: &Shared,
    me: &Signed,
    which: Which,
    q: &EmbedQuery,
    status: StatusCode,
    error: Option<&str>,
    said: &Said<'_>,
) -> Result<Response, Problem> {
    let (db, user, q2) = (app.db.clone(), me.user.id, q.clone());
    let found = blocking(move || load(&db, user, &which, &q2)).await?.map_err(internal)?;
    let lang = me.lang;
    let Some(mut v) = found else { return Err(Problem::not_found(lang)) };
    embedded(&mut v, q);
    let embed = q.on();
    let title = lang.f("Share {}", v.item.name());
    let body = view(me, &app.cfg.public_url, &v, error, said);
    let markup = if embed { pages::embedded(lang, &title, body) } else { page(lang, &title, Some((&me.user.name, &me.csrf, me.user.admin)), body) };
    let mut r = (status, markup).into_response();
    no_store(r.headers_mut());
    Ok(r)
}

/// In the editor's Share dialog the page keeps to it, and to the page it was opened on.
fn embedded(v: &mut View, q: &EmbedQuery) {
    v.embed = q.on();
    v.here = format!("{}{}", v.item.here(), q.keep());
}

pub async fn file_page(State(app): State<Shared>, me: Signed, Path(id): Path<String>, Query(q): Query<EmbedQuery>) -> Result<Response, Problem> {
    render(&app, &me, Which::File(id), &q, StatusCode::OK, None, &Said::default()).await
}

pub async fn folder_page(State(app): State<Shared>, me: Signed, Path(id): Path<i64>, Query(q): Query<EmbedQuery>) -> Result<Response, Problem> {
    render(&app, &me, Which::Folder(id), &q, StatusCode::OK, None, &Said::default()).await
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
    /// The person asked for something they can't have: say why.
    Refused(&'static str),
    /// Someone new was invited: their email, and the link to pass on when no email went out.
    Invited(String, Option<String>),
    NotFound,
}

/// Give `email`, who has no account, `role` on the item: an account waiting for them, and an
/// invitation by email (or a link to pass on). Within the portal's invitation limits.
fn invite(app: &Shared, user: i64, admin: bool, lang: Lang, v: &View, email: &str, role: Option<Role>) -> Result<Outcome, String> {
    let email = email.trim().to_lowercase();
    if !super::admin::plausible_email(&email) {
        return Ok(Outcome::Refused("That doesn't look like an email address."));
    }
    let Some(role) = role else { return Ok(Outcome::NotFound) };
    let domain = email.rsplit('@').next().unwrap_or_default();
    if !admin && !app.cfg.invite_domains.is_empty() && !app.cfg.invite_domains.iter().any(|d| d == domain) {
        return Ok(Outcome::Refused("People with that email can't be invited here. An administrator can add them."));
    }
    let (key, nowhere, now) = (format!("invites:{user}"), std::net::IpAddr::from([0, 0, 0, 0]), crate::secret::now());
    if !app.invites.allowed(&key, nowhere, now) {
        return Ok(Outcome::Refused("You sent many invitations in the last hour. Try again later."));
    }
    app.invites.failed(&key, nowhere, now);
    let db = &app.db;
    let name = crate::db::clean_name(email.split('@').next().unwrap_or(&email)).unwrap_or_else(|_| email.clone());
    let id = db.create_user(&email, &name, false)?;
    let token = db.create_invite(id, super::admin::INVITE_SECS)?;
    db.set_grant(Subject::User(id), &v.item.object(), Some(role))?;
    db.audit(Some(user), "invited", &email, role.id())?;
    let link = super::admin::invite_url(app, &token);
    let sent = app.mail.as_ref().is_some_and(|out| {
        let inviter = db.user(user).ok().flatten().map(|u| u.name).unwrap_or_default();
        let mail = crate::mail::invitation(
            lang,
            &crate::mail::Invitation {
                to: &email,
                from_name: &inviter,
                item: Some((v.item.name(), pages::role_name(lang, role))),
                link: &link,
                days: super::admin::INVITE_SECS / 86_400,
            },
        );
        out.send(&mail).inspect_err(|e| log::warn!("the invitation to {email} wasn't sent: {e}")).is_ok()
    });
    Ok(Outcome::Invited(email, (!sent).then_some(link)))
}

/// The change one form asks for, on an item `user` owns (`v`). Changes who may do what, so the
/// caller reconciles the open files afterwards.
fn change(app: &Shared, user: i64, admin: bool, lang: Lang, v: &View, f: &ActForm) -> Result<Outcome, String> {
    let db = &app.db;
    let object = v.item.object();
    let target = match &object {
        Object::File(id) => id.clone(),
        Object::Folder(id) => format!("folder {id}"),
    };
    let role = f.role.as_deref().and_then(Role::parse);
    let here = Outcome::Go(v.here.clone());
    match f.action.as_str() {
        "grant" | "grant_team" | "setrole" | "ungrant" => {
            let subject = match f.action.as_str() {
                "grant" => match db.user_by_email(f.email.as_deref().unwrap_or(""))? {
                    Some(u) => Subject::User(u.id),
                    None => return invite(app, user, admin, lang, v, f.email.as_deref().unwrap_or(""), role),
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
        "linkrole" => {
            let Item::File(file) = &v.item else { return Ok(Outcome::NotFound) };
            let to = match f.role.as_deref() {
                Some("off") => None,
                _ => match role.filter(|r| LINK_ROLES.contains(r)) {
                    Some(r) => Some(r),
                    None => return Ok(Outcome::NotFound),
                },
            };
            db.set_file_link(&file.id, to, user)?;
            db.audit(Some(user), "share link changed", &target, to.map_or("off", Role::id))?;
            Ok(here)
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
    Ok(Outcome::Go(v.here.clone()))
}

async fn act(app: Shared, me: Signed, headers: HeaderMap, which: Which, q: EmbedQuery, f: ActForm) -> Result<Response, Problem> {
    me.check(&f.csrf, &headers, &app)?;
    let lang = me.lang;
    let (a, user, admin, w, q2) = (app.clone(), me.user.id, me.user.admin, which.clone(), q.clone());
    let outcome = blocking(move || -> Result<Outcome, String> {
        // Only owners change anything here.
        let Some(mut v) = load(&a.db, user, &w, &q2)?.filter(|v| v.role == Role::Owner) else { return Ok(Outcome::NotFound) };
        embedded(&mut v, &q2);
        let out = change(&a, user, admin, lang, &v, &f)?;
        if matches!(out, Outcome::Go(_)) {
            reconcile(&a.db, &a.hub)?;
        }
        Ok(out)
    })
    .await?
    .map_err(internal)?;
    match outcome {
        Outcome::Go(to) => Ok(see_other(&to)),
        Outcome::Invited(email, link) => render(&app, &me, which, &q, StatusCode::OK, None, &Said { invited: Some((&email, link.as_deref())) }).await,
        Outcome::Refused(why) => render(&app, &me, which, &q, StatusCode::BAD_REQUEST, Some(lang.t(why)), &Said::default()).await,
        Outcome::NotFound => Err(Problem::not_found(lang)),
    }
}

pub async fn file_act(
    State(app): State<Shared>,
    me: Signed,
    Path(id): Path<String>,
    Query(q): Query<EmbedQuery>,
    headers: HeaderMap,
    Form(f): Form<ActForm>,
) -> Result<Response, Problem> {
    act(app, me, headers, Which::File(id), q, f).await
}

pub async fn folder_act(
    State(app): State<Shared>,
    me: Signed,
    Path(id): Path<i64>,
    Query(q): Query<EmbedQuery>,
    headers: HeaderMap,
    Form(f): Form<ActForm>,
) -> Result<Response, Problem> {
    act(app, me, headers, Which::Folder(id), q, f).await
}

/// `/s/<token>`: a share link. The signed-in person keeps the link's access to its file (it shows
/// under "Shared with me") and the file opens. Anyone else opens it as a guest: named after a
/// dish, known by a cookie, with the link's access while it works.
pub async fn open_link(
    State(app): State<Shared>,
    me: Result<Signed, Response>,
    lang: Lang,
    ip: super::ClientIp,
    headers: HeaderMap,
    Path(token): Path<String>,
) -> Result<Response, Problem> {
    let Ok(me) = me else { return open_as_guest(app, lang, ip.0, headers, token).await };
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

/// What opening a share link as a guest came to.
enum AsGuest {
    /// The file to open, and the new guest's cookie token.
    Open(String, Option<String>),
    Gone,
    TooMany,
}

async fn open_as_guest(app: Shared, lang: Lang, ip: std::net::IpAddr, headers: HeaderMap, token: String) -> Result<Response, Problem> {
    let a = app.clone();
    let done = blocking(move || -> Result<AsGuest, String> {
        let Some(link) = a.db.share_link(&token)? else { return Ok(AsGuest::Gone) };
        if a.db.file_trashed(&link.file)? {
            return Ok(AsGuest::Gone);
        }
        let (guest, new) = match a.guest(&headers)? {
            Some(g) => (g.id, None),
            None => {
                let now = crate::secret::now();
                if !a.guests.allowed("guests", ip, now) {
                    return Ok(AsGuest::TooMany);
                }
                a.guests.failed("guests", ip, now);
                let mut b = [0u8; 2];
                getrandom::fill(&mut b).map_err(|e| format!("no secure random numbers: {e}"))?;
                let pick = usize::from(u16::from_le_bytes(b));
                let dish = pick % figcraft_engine::figcraft_collab::guest::DISHES.len();
                let (id, t) = a.db.create_guest(&figcraft_engine::figcraft_collab::guest::name(dish), i64::try_from(dish).unwrap_or(0))?;
                (id, Some(t))
            }
        };
        a.db.visit_guest(guest, link.id)?;
        a.db.audit(None, "share link opened by a guest", &link.file, link.role.id())?;
        Ok(AsGuest::Open(link.file, new))
    })
    .await?
    .map_err(internal)?;
    match done {
        AsGuest::Open(file, new) => {
            let mut r = see_other(&format!("/app/?file={file}"));
            if let Some(t) = new
                && let Ok(v) = axum::http::HeaderValue::from_str(&app.guest_cookie(&t))
            {
                r.headers_mut().append(axum::http::header::SET_COOKIE, v);
            }
            no_store(r.headers_mut());
            Ok(r)
        }
        AsGuest::Gone => Err(Problem::new(StatusCode::NOT_FOUND, lang.t("This share link doesn't work any more. Ask for a new one."))),
        AsGuest::TooMany => Err(Problem::new(
            StatusCode::TOO_MANY_REQUESTS,
            lang.t("Too many guests came from your network in the last hour. Sign in, or try again later."),
        )),
    }
}
