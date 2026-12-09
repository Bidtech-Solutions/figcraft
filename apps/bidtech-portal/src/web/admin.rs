//! Administration: people, their invite links and who is an administrator; teams; the audit log.

use axum::Form;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use maud::{Markup, html};
use serde::Deserialize;

use super::pages::{self, csrf, message, page};
use super::{Problem, Shared, Signed, blocking, internal, no_store, see_other};
use crate::db::{Team, User};
use crate::hub::reconcile;

/// How long an invite link works: a week.
pub const INVITE_SECS: i64 = 7 * 86_400;

fn view(me: &Signed, people: &[User], error: Option<&str>, invite: Option<(&str, String)>) -> Markup {
    let lang = me.lang;
    html! {
        h1 { (lang.t("People")) }
        (message(error, None))
        @if let Some((who, link)) = &invite {
            div.note role="status" {
                p { (lang.f("Give this link to {} (it works once, for 7 days):", who)) }
                p { code.link { (link) } }
            }
        }
        h2 { (lang.t("Add a person")) }
        form.panel method="post" action="/admin/people" {
            (csrf(&me.csrf))
            div.row {
                div { label for="email" { (lang.t("Email")) } input #email type="email" name="email" required maxlength="254"; }
                div { label for="name" { (lang.t("Name")) } input #name type="text" name="name" required maxlength="200"; }
                div { label { input type="checkbox" name="admin" value="1"; " " (lang.t("Administrator")) } }
                button type="submit" { (lang.t("Add")) }
            }
        }
        table {
            thead { tr { th scope="col" { (lang.t("Name")) } th scope="col" { (lang.t("Email")) } th scope="col" { (lang.t("Status")) } th scope="col" { (lang.t("Actions")) } } }
            tbody {
                @for p in people {
                    tr {
                        td { (p.name) @if p.admin { span.muted { " · " (lang.t("Administrator")) } } }
                        td { (p.email) }
                        td {
                            @if p.disabled { (lang.t("Disabled")) }
                            @else if !p.has_password { (lang.t("Invite pending")) }
                            @else { (lang.t("Active")) }
                        }
                        td {
                            form method="post" action={ "/admin/people/" (p.id) } {
                                (csrf(&me.csrf))
                                div.row {
                                    button.quiet type="submit" name="action" value="invite" { (lang.t("New invite link")) }
                                    @if p.id != me.user.id {
                                        @if p.disabled { button.quiet type="submit" name="action" value="enable" { (lang.t("Enable")) } }
                                        @else { button.quiet type="submit" name="action" value="disable" { (lang.t("Disable")) } }
                                        @if p.admin { button.quiet type="submit" name="action" value="unadmin" { (lang.t("Remove administrator")) } }
                                        @else { button.quiet type="submit" name="action" value="admin" { (lang.t("Make administrator")) } }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

async fn render(app: &Shared, me: &Signed, status: StatusCode, error: Option<&str>, invite: Option<(&str, String)>) -> Result<Response, Problem> {
    let db = app.db.clone();
    let people = blocking(move || db.users()).await?.map_err(internal)?;
    let lang = me.lang;
    let mut r =
        (status, page(lang, lang.t("People"), Some((&me.user.name, &me.csrf, me.user.admin)), view(me, &people, error, invite))).into_response();
    no_store(r.headers_mut());
    Ok(r)
}

pub async fn people(State(app): State<Shared>, me: Signed) -> Result<Response, Problem> {
    me.admin_only()?;
    render(&app, &me, StatusCode::OK, None, None).await
}

/// An email address, roughly: one `@` with something on both sides, no spaces.
pub(crate) fn plausible_email(e: &str) -> bool {
    let e = e.trim();
    e.len() <= 254 && !e.contains(char::is_whitespace) && e.split_once('@').is_some_and(|(a, b)| !a.is_empty() && b.contains('.') && !b.contains('@'))
}

#[derive(Deserialize)]
pub struct AddForm {
    csrf: String,
    email: String,
    name: String,
    admin: Option<String>,
}

pub(crate) fn invite_url(app: &Shared, token: &str) -> String {
    format!("{}/invite/{token}", app.cfg.public_url)
}

pub async fn add_person(State(app): State<Shared>, me: Signed, headers: HeaderMap, Form(f): Form<AddForm>) -> Result<Response, Problem> {
    me.admin_only()?;
    me.check(&f.csrf, &headers, &app)?;
    let lang = me.lang;
    if !plausible_email(&f.email) {
        return render(&app, &me, StatusCode::BAD_REQUEST, Some(lang.t("That doesn't look like an email address.")), None).await;
    }
    let Ok(name) = crate::db::clean_name(&f.name) else {
        return render(&app, &me, StatusCode::BAD_REQUEST, Some(lang.t("Write a name (at most 200 characters).")), None).await;
    };
    let (a, by, email, admin) = (app.clone(), me.user.id, f.email.trim().to_string(), f.admin.is_some());
    let made = blocking(move || -> Result<Option<String>, String> {
        if a.db.user_by_email(&email)?.is_some() {
            return Ok(None);
        }
        let id = a.db.create_user(&email, &name, admin)?;
        a.db.audit(Some(by), "person added", &email, if admin { "administrator" } else { "" })?;
        a.db.create_invite(id, INVITE_SECS).map(Some)
    })
    .await?
    .map_err(internal)?;
    match made {
        Some(token) => render(&app, &me, StatusCode::OK, None, Some((f.email.trim(), invite_url(&app, &token)))).await,
        None => render(&app, &me, StatusCode::CONFLICT, Some(lang.t("Someone has that email already.")), None).await,
    }
}

#[derive(Deserialize)]
pub struct ChangeForm {
    csrf: String,
    action: String,
}

pub async fn change_person(
    State(app): State<Shared>,
    me: Signed,
    Path(id): Path<i64>,
    headers: HeaderMap,
    Form(f): Form<ChangeForm>,
) -> Result<Response, Problem> {
    me.admin_only()?;
    me.check(&f.csrf, &headers, &app)?;
    let lang = me.lang;
    if id == me.user.id && f.action != "invite" {
        return render(&app, &me, StatusCode::BAD_REQUEST, Some(lang.t("You can't disable or demote yourself.")), None).await;
    }
    let (a, by, action) = (app.clone(), me.user.id, f.action.clone());
    let done = blocking(move || -> Result<Option<(String, Option<String>)>, String> {
        let Some(p) = a.db.user(id)? else { return Ok(None) };
        let invite = match action.as_str() {
            "disable" | "enable" => {
                let disabled = action == "disable";
                a.db.set_user_flags(id, p.admin, disabled)?;
                if disabled {
                    a.db.end_sessions_of(id)?;
                    a.mcp.end_user(id);
                }
                None
            }
            "admin" | "unadmin" => {
                a.db.set_user_flags(id, action == "admin", p.disabled)?;
                None
            }
            "invite" => Some(a.db.create_invite(id, INVITE_SECS)?),
            _ => return Ok(None),
        };
        // Whatever changed about who may do what reaches the open files now.
        reconcile(&a.db, &a.hub)?;
        a.db.audit(Some(by), &format!("person {action}"), &p.email, "")?;
        Ok(Some((p.email, invite)))
    })
    .await?
    .map_err(internal)?;
    match done {
        Some((email, Some(token))) => render(&app, &me, StatusCode::OK, None, Some((&email, invite_url(&app, &token)))).await,
        Some((_, None)) => render(&app, &me, StatusCode::OK, None, None).await,
        None => Err(Problem::not_found(lang)),
    }
}

// ---- teams ------------------------------------------------------------------------------------

async fn render_teams(app: &Shared, me: &Signed, status: StatusCode, error: Option<&str>) -> Result<Response, Problem> {
    let db = app.db.clone();
    let teams = blocking(move || -> Result<Vec<(Team, Vec<User>)>, String> {
        db.teams()?.into_iter().map(|t| Ok((t.clone(), db.team_members(t.id)?))).collect()
    })
    .await?
    .map_err(internal)?;
    let lang = me.lang;
    let body = html! {
        h1 { (lang.t("Teams")) }
        p.muted { (lang.t("Give a team access to a folder or file from its share page: everyone in the team gets that access.")) }
        (message(error, None))
        form.panel method="post" action="/admin/teams" {
            (csrf(&me.csrf))
            div.row {
                div { label for="team-name" { (lang.t("New team")) } input #team-name type="text" name="name" required maxlength="200"; }
                button type="submit" { (lang.t("Create")) }
            }
        }
        @if teams.is_empty() { p.muted { (lang.t("No teams yet.")) } }
        @for (t, members) in &teams {
            h2 { (t.name) }
            @if members.is_empty() { p.muted { (lang.t("Nobody in this team yet.")) } }
            @else {
                table {
                    thead { tr { th scope="col" { (lang.t("Name")) } th scope="col" { (lang.t("Email")) } th scope="col" { (lang.t("Actions")) } } }
                    tbody {
                        @for m in members {
                            tr {
                                td { (m.name) } td { (m.email) }
                                td {
                                    form method="post" action={ "/admin/teams/" (t.id) } {
                                        (csrf(&me.csrf))
                                        input type="hidden" name="user" value=(m.id);
                                        button.quiet type="submit" name="action" value="remove" aria-label=(lang.f("Remove {} from the team", &m.name)) { (lang.t("Remove")) }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            form.panel method="post" action={ "/admin/teams/" (t.id) } {
                (csrf(&me.csrf))
                div.row {
                    div { label for={ "member-" (t.id) } { (lang.f("Add someone to {} by email", &t.name)) } input id={ "member-" (t.id) } type="email" name="email" required maxlength="254"; }
                    button type="submit" name="action" value="add" { (lang.t("Add")) }
                }
            }
            form method="post" action={ "/admin/teams/" (t.id) } {
                (csrf(&me.csrf))
                button.quiet type="submit" name="action" value="delete" aria-label=(lang.f("Delete the team {}", &t.name)) { (lang.t("Delete team")) }
            }
        }
    };
    let mut r = (status, page(lang, lang.t("Teams"), Some((&me.user.name, &me.csrf, me.user.admin)), body)).into_response();
    no_store(r.headers_mut());
    Ok(r)
}

pub async fn teams(State(app): State<Shared>, me: Signed) -> Result<Response, Problem> {
    me.admin_only()?;
    render_teams(&app, &me, StatusCode::OK, None).await
}

#[derive(Deserialize)]
pub struct TeamForm {
    csrf: String,
    name: String,
}

pub async fn add_team(State(app): State<Shared>, me: Signed, headers: HeaderMap, Form(f): Form<TeamForm>) -> Result<Response, Problem> {
    me.admin_only()?;
    me.check(&f.csrf, &headers, &app)?;
    let lang = me.lang;
    let Ok(name) = crate::db::clean_name(&f.name) else {
        return render_teams(&app, &me, StatusCode::BAD_REQUEST, Some(lang.t("Write a name (at most 200 characters)."))).await;
    };
    let (db, by) = (app.db.clone(), me.user.id);
    let made = blocking(move || -> Result<bool, String> {
        if db.teams()?.iter().any(|t| t.name.to_lowercase() == name.to_lowercase()) {
            return Ok(false);
        }
        db.create_team(&name)?;
        db.audit(Some(by), "team created", &name, "")?;
        Ok(true)
    })
    .await?
    .map_err(internal)?;
    if made {
        Ok(see_other("/admin/teams"))
    } else {
        render_teams(&app, &me, StatusCode::CONFLICT, Some(lang.t("A team has that name already."))).await
    }
}

#[derive(Deserialize)]
pub struct MemberForm {
    csrf: String,
    action: String,
    email: Option<String>,
    user: Option<String>,
}

pub async fn change_team(
    State(app): State<Shared>,
    me: Signed,
    Path(id): Path<i64>,
    headers: HeaderMap,
    Form(f): Form<MemberForm>,
) -> Result<Response, Problem> {
    me.admin_only()?;
    me.check(&f.csrf, &headers, &app)?;
    let lang = me.lang;
    let (a, by) = (app.clone(), me.user.id);
    // Ok(None): done; Ok(Some(why)): refused; Err: not found.
    let done = blocking(move || -> Result<Result<Option<&'static str>, ()>, String> {
        let db = &a.db;
        let Some(team) = db.team(id)? else { return Ok(Err(())) };
        match f.action.as_str() {
            "add" => match db.user_by_email(f.email.as_deref().unwrap_or(""))? {
                Some(u) => {
                    db.set_member(id, u.id, true)?;
                    db.audit(Some(by), "team member added", &team.name, &u.email)?;
                }
                None => return Ok(Ok(Some("No account has that email. Add the person first."))),
            },
            "remove" => {
                let Some(u) = f.user.as_deref().and_then(|u| u.parse::<i64>().ok()).map(|u| db.user(u)).transpose()?.flatten() else {
                    return Ok(Err(()));
                };
                db.set_member(id, u.id, false)?;
                db.audit(Some(by), "team member removed", &team.name, &u.email)?;
            }
            "delete" => {
                db.delete_team(id)?;
                db.audit(Some(by), "team deleted", &team.name, "")?;
            }
            _ => return Ok(Err(())),
        }
        // Team access changed: open files follow now.
        reconcile(db, &a.hub)?;
        Ok(Ok(None))
    })
    .await?
    .map_err(internal)?;
    match done {
        Ok(None) => Ok(see_other("/admin/teams")),
        Ok(Some(why)) => render_teams(&app, &me, StatusCode::BAD_REQUEST, Some(lang.t(why))).await,
        Err(()) => Err(Problem::not_found(lang)),
    }
}

// ---- audit log --------------------------------------------------------------------------------

pub async fn audit(State(app): State<Shared>, me: Signed) -> Result<Response, Problem> {
    me.admin_only()?;
    let db = app.db.clone();
    let entries = blocking(move || db.audit_log(500)).await?.map_err(internal)?;
    let lang = me.lang;
    let body = html! {
        h1 { (lang.t("Audit log")) }
        p.muted { (lang.t("The latest 500 changes to people, teams, access and files.")) }
        table {
            thead { tr { th scope="col" { (lang.t("When")) } th scope="col" { (lang.t("Who")) } th scope="col" { (lang.t("What")) } th scope="col" { (lang.t("On")) } th scope="col" { (lang.t("Details")) } } }
            tbody {
                @for e in &entries {
                    tr { td.muted { (pages::date(e.at)) } td { (e.email) } td { (e.action) } td { (e.target) } td { (e.detail) } }
                }
            }
        }
    };
    let mut r = page(lang, lang.t("Audit log"), Some((&me.user.name, &me.csrf, me.user.admin)), body).into_response();
    no_store(r.headers_mut());
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::plausible_email;

    #[test]
    fn an_email_needs_a_name_an_at_and_a_domain() {
        assert!(plausible_email("ada@bidtech.co.id"));
        for bad in ["ada", "@bidtech.co.id", "ada@", "ada@localhost", "a da@x.id", "a@b@c.id"] {
            assert!(!plausible_email(bad), "{bad}");
        }
    }
}
