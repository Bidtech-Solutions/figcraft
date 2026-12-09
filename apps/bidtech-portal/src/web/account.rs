//! Signing in and out, invite links, and your own password.

use axum::Form;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use maud::{Markup, html};
use serde::Deserialize;

use super::pages::{csrf, message, page};
use super::{ClientIp, Problem, Shared, Signed, blocking, internal, no_store, same_origin, see_other, session_token};
use crate::auth;
use crate::hub::reconcile;
use crate::i18n::Lang;
use crate::secret::now;

/// Where to go after signing in: a path on this site only.
fn local_path(next: Option<&str>) -> String {
    match next {
        Some(n) if n.starts_with('/') && !n.starts_with("//") && !n.starts_with("/\\") && !n.contains(['\r', '\n']) => n.to_string(),
        _ => "/".into(),
    }
}

/// A response that sets the session cookie and goes to `to`.
fn signed_in(app: &Shared, token: &str, to: &str) -> Response {
    let mut r = see_other(to);
    if let Ok(v) = HeaderValue::from_str(&app.cookie(token, app.cfg.session_secs)) {
        r.headers_mut().insert(header::SET_COOKIE, v);
    }
    r
}

#[derive(Deserialize)]
pub struct Next {
    next: Option<String>,
}

fn login_form(lang: Lang, email: &str, next: &str, error: Option<&str>) -> Markup {
    page(
        lang,
        lang.t("Sign in"),
        None,
        html! {
            h1 { (lang.t("Sign in")) }
            (message(error, None))
            form method="post" action="/login" {
                input type="hidden" name="next" value=(next);
                label for="email" { (lang.t("Email")) }
                input #email type="email" name="email" value=(email) autocomplete="username" required autofocus[email.is_empty()];
                label for="password" { (lang.t("Password")) }
                input #password type="password" name="password" autocomplete="current-password" required autofocus[!email.is_empty()];
                p.forgot { a href="/forgot" { (lang.t("Forgot your password?")) } }
                p { button.wide type="submit" { (lang.t("Sign in")) } }
            }
            p.muted.centered { (lang.t("Ask an administrator for an invite link to get an account.")) }
        },
    )
}

pub async fn login_page(lang: Lang, Query(q): Query<Next>) -> Response {
    let mut r = login_form(lang, "", &local_path(q.next.as_deref()), None).into_response();
    no_store(r.headers_mut());
    r
}

#[derive(Deserialize)]
pub struct LoginForm {
    email: String,
    password: String,
    next: Option<String>,
}

pub async fn login(
    State(app): State<Shared>,
    lang: Lang,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Form(f): Form<LoginForm>,
) -> Result<Response, Problem> {
    let next = local_path(f.next.as_deref());
    let again = |status: StatusCode, error: &'static str| {
        let mut r = (status, login_form(lang, &f.email, &next, Some(lang.t(error)))).into_response();
        no_store(r.headers_mut());
        r
    };
    if !same_origin(&headers, &app) {
        return Ok(again(StatusCode::FORBIDDEN, "This form expired. Try again."));
    }
    if !app.limiter.allowed(&f.email, ip, now()) {
        log::warn!("sign-in refused for {ip}: too many attempts");
        return Ok(again(StatusCode::TOO_MANY_REQUESTS, "Too many attempts. Wait 15 minutes and try again."));
    }
    let (email, password, a) = (f.email.clone(), f.password.clone(), app.clone());
    let token = blocking(move || -> Result<Option<String>, String> {
        let found = a.db.password_of(&email)?;
        let user = match found {
            Some((user, Some(hash))) if auth::verify_password(&password, &hash) && !user.disabled => user,
            // A wrong password, or a disabled account (checked as long as a right one).
            Some((_, Some(_))) => return Ok(None),
            // No such account, or one whose invite isn't used yet.
            _ => {
                auth::verify_nobody(&password);
                return Ok(None);
            }
        };
        a.db.audit(Some(user.id), "sign-in", &user.email, "")?;
        a.db.create_session(user.id, a.cfg.session_secs).map(Some)
    })
    .await?
    .map_err(internal)?;
    match token {
        Some(t) => {
            app.limiter.succeeded(&f.email, ip);
            Ok(signed_in(&app, &t, &next))
        }
        None => {
            app.limiter.failed(&f.email, ip, now());
            Ok(again(StatusCode::UNAUTHORIZED, "The email or password is wrong."))
        }
    }
}

#[derive(Deserialize)]
pub struct CsrfForm {
    csrf: String,
}

pub async fn logout(State(app): State<Shared>, me: Signed, headers: HeaderMap, Form(f): Form<CsrfForm>) -> Result<Response, Problem> {
    me.check(&f.csrf, &headers, &app)?;
    let token = session_token(&headers, &app).unwrap_or_default();
    let a = app.clone();
    blocking(move || -> Result<(), String> {
        a.db.end_session(&token)?;
        // The editor tabs this sign-in opened are disconnected.
        reconcile(&a.db, &a.hub).map(|_| ())
    })
    .await?
    .map_err(internal)?;
    let mut r = see_other("/login");
    if let Ok(v) = HeaderValue::from_str(&app.cookie("", 0)) {
        r.headers_mut().insert(header::SET_COOKIE, v);
    }
    Ok(r)
}

fn invite_form(lang: Lang, token: &str, name: &str, email: &str, error: Option<&str>) -> Markup {
    page(
        lang,
        lang.t("Set up your account"),
        None,
        html! {
            h1 { (lang.t("Set up your account")) }
            p { (email) }
            (message(error, None))
            form method="post" action={ "/invite/" (token) } {
                label for="name" { (lang.t("Your name")) }
                input #name type="text" name="name" value=(name) autocomplete="name" required maxlength="200";
                (password_fields(lang))
                p { button type="submit" { (lang.t("Save and sign in")) } }
            }
        },
    )
}

fn password_fields(lang: Lang) -> Markup {
    html! {
        label for="password" { (lang.t("New password")) }
        input #password type="password" name="password" autocomplete="new-password" required minlength=(auth::MIN_PASSWORD) maxlength=(auth::MAX_PASSWORD);
        label for="repeat" { (lang.t("Repeat the password")) }
        input #repeat type="password" name="repeat" autocomplete="new-password" required minlength=(auth::MIN_PASSWORD) maxlength=(auth::MAX_PASSWORD);
    }
}

/// Why a new password and its repeat can't be used.
fn new_password_problem(password: &str, repeat: &str) -> Option<&'static str> {
    if password != repeat { Some("The passwords don't match.") } else { auth::password_problem(password) }
}

pub async fn invite_page(State(app): State<Shared>, lang: Lang, Path(token): Path<String>) -> Result<Response, Problem> {
    let a = app.clone();
    let t = token.clone();
    let user = blocking(move || -> Result<_, String> {
        let Some(id) = a.db.invite(&t)? else { return Ok(None) };
        a.db.user(id)
    })
    .await?
    .map_err(internal)?;
    let Some(user) = user.filter(|u| !u.disabled) else {
        return Err(Problem::new(StatusCode::NOT_FOUND, lang.t("This invite link isn't valid any more. Ask for a new one.")));
    };
    let mut r = invite_form(lang, &token, &user.name, &user.email, None).into_response();
    no_store(r.headers_mut());
    Ok(r)
}

#[derive(Deserialize)]
pub struct InviteForm {
    name: String,
    password: String,
    repeat: String,
}

pub async fn invite(
    State(app): State<Shared>,
    lang: Lang,
    Path(token): Path<String>,
    headers: HeaderMap,
    Form(f): Form<InviteForm>,
) -> Result<Response, Problem> {
    if !same_origin(&headers, &app) {
        return Err(Problem::new(StatusCode::FORBIDDEN, lang.t("This form expired. Try again.")));
    }
    let a = app.clone();
    let t = token.clone();
    let user = blocking(move || -> Result<_, String> {
        let Some(id) = a.db.invite(&t)? else { return Ok(None) };
        a.db.user(id)
    })
    .await?
    .map_err(internal)?;
    let Some(user) = user.filter(|u| !u.disabled) else {
        return Err(Problem::new(StatusCode::NOT_FOUND, lang.t("This invite link isn't valid any more. Ask for a new one.")));
    };
    let name = crate::db::clean_name(&f.name);
    let problem = new_password_problem(&f.password, &f.repeat).or_else(|| name.is_err().then_some("Write your name (at most 200 characters)."));
    if let Some(p) = problem {
        let mut r = (StatusCode::BAD_REQUEST, invite_form(lang, &token, &f.name, &user.email, Some(lang.t(p)))).into_response();
        no_store(r.headers_mut());
        return Ok(r);
    }
    let (a, name, password) = (app.clone(), name.unwrap_or_default(), f.password);
    let session = blocking(move || -> Result<Option<String>, String> {
        let hash = auth::hash_password(&password)?;
        // Taken once: a second use of the link finds nothing.
        let Some(id) = a.db.take_invite(&token)? else { return Ok(None) };
        a.db.set_password(id, &hash)?;
        a.db.rename_user(id, &name)?;
        // A reset ends whatever sign-ins the account had.
        a.db.end_sessions_of(id)?;
        reconcile(&a.db, &a.hub)?;
        a.db.audit(Some(id), "account set up", &user.email, "")?;
        a.db.create_session(id, a.cfg.session_secs).map(Some)
    })
    .await?
    .map_err(internal)?;
    match session {
        Some(t) => Ok(signed_in(&app, &t, "/")),
        None => Err(Problem::new(StatusCode::NOT_FOUND, lang.t("This invite link isn't valid any more. Ask for a new one."))),
    }
}

fn account_view(me: &Signed, error: Option<&str>, note: Option<&str>) -> Markup {
    let lang = me.lang;
    page(
        lang,
        lang.t("Account"),
        Some((&me.user.name, &me.csrf, me.user.admin)),
        html! {
            h1 { (lang.t("Account")) }
            p { (me.user.name) " · " (me.user.email) }
            h2 { (lang.t("Change password")) }
            (message(error, note))
            form method="post" action="/account/password" {
                (csrf(&me.csrf))
                label for="current" { (lang.t("Current password")) }
                input #current type="password" name="current" autocomplete="current-password" required;
                (password_fields(lang))
                p { button type="submit" { (lang.t("Change password")) } }
            }
        },
    )
}

pub async fn account_page(me: Signed) -> Response {
    let mut r = account_view(&me, None, None).into_response();
    no_store(r.headers_mut());
    r
}

#[derive(Deserialize)]
pub struct PasswordForm {
    csrf: String,
    current: String,
    password: String,
    repeat: String,
}

pub async fn change_password(
    State(app): State<Shared>,
    me: Signed,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Form(f): Form<PasswordForm>,
) -> Result<Response, Problem> {
    me.check(&f.csrf, &headers, &app)?;
    let lang = me.lang;
    let fail = |status: StatusCode, e: &'static str| {
        let mut r = (status, account_view(&me, Some(lang.t(e)), None)).into_response();
        no_store(r.headers_mut());
        r
    };
    if let Some(p) = new_password_problem(&f.password, &f.repeat) {
        return Ok(fail(StatusCode::BAD_REQUEST, p));
    }
    // Guessing the current password here counts as guessing it at sign-in.
    if !app.limiter.allowed(&me.user.email, ip, now()) {
        return Ok(fail(StatusCode::TOO_MANY_REQUESTS, "Too many attempts. Wait 15 minutes and try again."));
    }
    let (a, user) = (app.clone(), me.user.clone());
    let session = blocking(move || -> Result<Option<String>, String> {
        let ok = a.db.password_of(&user.email)?.and_then(|(_, h)| h).is_some_and(|h| auth::verify_password(&f.current, &h));
        if !ok {
            return Ok(None);
        }
        a.db.set_password(user.id, &auth::hash_password(&f.password)?)?;
        a.db.end_sessions_of(user.id)?;
        reconcile(&a.db, &a.hub)?;
        a.db.audit(Some(user.id), "password changed", &user.email, "")?;
        a.db.create_session(user.id, a.cfg.session_secs).map(Some)
    })
    .await?
    .map_err(internal)?;
    let Some(token) = session else {
        app.limiter.failed(&me.user.email, ip, now());
        return Ok(fail(StatusCode::UNAUTHORIZED, "The current password is wrong."));
    };
    // The new session's own CSRF token is on the next page; this one shows the note.
    let a = app.clone();
    let t = token.clone();
    let csrf = blocking(move || a.db.session(&t)).await?.map_err(internal)?.map(|s| s.csrf).unwrap_or_default();
    let me = Signed { csrf, ..me };
    let mut r = account_view(&me, None, Some(lang.t("Password changed. Other sign-ins were ended."))).into_response();
    no_store(r.headers_mut());
    if let Ok(v) = HeaderValue::from_str(&app.cookie(&token, app.cfg.session_secs)) {
        r.headers_mut().insert(header::SET_COOKIE, v);
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::local_path;

    #[test]
    fn sign_in_returns_only_to_this_site() {
        assert_eq!(local_path(Some("/folder/3")), "/folder/3");
        for away in ["//evil.example/x", "/\\evil.example", "https://evil.example/", "evil", "/x\r\nSet-Cookie: a=b"] {
            assert_eq!(local_path(Some(away)), "/", "{away}");
        }
        assert_eq!(local_path(None), "/");
    }
}

/// How long a one-time code for a new password works, and how many tries it gets.
const RESET_MINUTES: i64 = 10;
const RESET_TRIES: i64 = 5;

#[derive(Deserialize)]
pub struct EmailQuery {
    email: Option<String>,
}

fn forgot_form(app: &Shared, lang: Lang, email: &str, error: Option<&str>) -> Markup {
    page(
        lang,
        lang.t("Forgot your password?"),
        None,
        html! {
            h1 { (lang.t("Forgot your password?")) }
            @if app.mail.is_none() {
                p { (lang.t("This portal can't send email. Ask an administrator for a new invite link.")) }
            } @else {
                p.muted { (lang.f("Write your account's email: we send a code to it, valid for {} minutes.", &RESET_MINUTES.to_string())) }
                (message(error, None))
                form method="post" action="/forgot" {
                    label for="email" { (lang.t("Email")) }
                    input #email type="email" name="email" value=(email) autocomplete="username" required autofocus;
                    p { button.wide type="submit" { (lang.t("Send the code")) } }
                }
            }
            p.centered { a href="/login" { (lang.t("Back to sign in")) } }
        },
    )
}

pub async fn forgot_page(State(app): State<Shared>, lang: Lang, Query(q): Query<EmailQuery>) -> Response {
    let mut r = forgot_form(&app, lang, q.email.as_deref().unwrap_or(""), None).into_response();
    no_store(r.headers_mut());
    r
}

#[derive(Deserialize)]
pub struct ForgotForm {
    email: String,
}

/// Send a code to `email` when it has an account that may sign in. The answer is the same either
/// way, so the page tells nobody which emails have accounts.
pub async fn forgot(
    State(app): State<Shared>,
    lang: Lang,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Form(f): Form<ForgotForm>,
) -> Result<Response, Problem> {
    let email = f.email.trim().to_lowercase();
    let again = |status: StatusCode, error: &'static str| {
        let mut r = (status, forgot_form(&app, lang, &email, Some(lang.t(error)))).into_response();
        no_store(r.headers_mut());
        r
    };
    if !same_origin(&headers, &app) {
        return Ok(again(StatusCode::FORBIDDEN, "This form expired. Try again."));
    }
    let Some(outbox) = app.mail.clone() else { return Ok(again(StatusCode::SERVICE_UNAVAILABLE, "This portal can't send email.")) };
    if !app.resets.allowed(&email, ip, now()) {
        return Ok(again(StatusCode::TOO_MANY_REQUESTS, "Too many attempts. Wait 15 minutes and try again."));
    }
    app.resets.failed(&email, ip, now());
    let (a, e) = (app.clone(), email.clone());
    blocking(move || -> Result<(), String> {
        let Some((user, Some(_))) = a.db.password_of(&e)? else { return Ok(()) };
        if user.disabled {
            return Ok(());
        }
        let code = crate::secret::code()?;
        a.db.set_reset_code(user.id, &code, RESET_MINUTES * 60)?;
        a.db.audit(Some(user.id), "password code sent", &user.email, "")?;
        let mail = crate::mail::reset_code(lang, &user.email, &user.name, &code, RESET_MINUTES);
        if let Err(err) = outbox.send(&mail) {
            log::warn!("the password code for {} wasn't sent: {err}", user.email);
        }
        Ok(())
    })
    .await?
    .map_err(internal)?;
    Ok(see_other(&format!("/forgot/code?email={}", super::encode(&email))))
}

fn code_form(lang: Lang, email: &str, error: Option<&str>) -> Markup {
    page(
        lang,
        lang.t("Choose a new password"),
        None,
        html! {
            h1 { (lang.t("Choose a new password")) }
            p.muted { (lang.f("If {} has an account, a code is on its way there.", email)) }
            (message(error, None))
            form method="post" action="/forgot/code" {
                input type="hidden" name="email" value=(email);
                label for="code" { (lang.t("Code from the email")) }
                input #code type="text" name="code" inputmode="numeric" autocomplete="one-time-code" pattern="[0-9 ]{6,8}" maxlength="8" required autofocus;
                label for="password" { (lang.t("New password")) }
                input #password type="password" name="password" autocomplete="new-password" required minlength=(auth::MIN_PASSWORD) maxlength=(auth::MAX_PASSWORD);
                label for="repeat" { (lang.t("Repeat the password")) }
                input #repeat type="password" name="repeat" autocomplete="new-password" required minlength=(auth::MIN_PASSWORD) maxlength=(auth::MAX_PASSWORD);
                p { button.wide type="submit" { (lang.t("Save and sign in")) } }
            }
            p.centered { a href={ "/forgot?email=" (super::encode(email)) } { (lang.t("Send a new code")) } }
        },
    )
}

pub async fn code_page(lang: Lang, Query(q): Query<EmailQuery>) -> Response {
    let mut r = code_form(lang, q.email.as_deref().unwrap_or("").trim(), None).into_response();
    no_store(r.headers_mut());
    r
}

#[derive(Deserialize)]
pub struct ResetForm {
    email: String,
    code: String,
    password: String,
    repeat: String,
}

/// A right code sets the new password, ends every other sign-in of the account (and the editors
/// they opened), and signs this browser in.
pub async fn reset(
    State(app): State<Shared>,
    lang: Lang,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Form(f): Form<ResetForm>,
) -> Result<Response, Problem> {
    let email = f.email.trim().to_lowercase();
    let again = |status: StatusCode, error: &'static str| {
        let mut r = (status, code_form(lang, &email, Some(lang.t(error)))).into_response();
        no_store(r.headers_mut());
        r
    };
    if !same_origin(&headers, &app) {
        return Ok(again(StatusCode::FORBIDDEN, "This form expired. Try again."));
    }
    if let Some(problem) = new_password_problem(&f.password, &f.repeat) {
        return Ok(again(StatusCode::BAD_REQUEST, problem));
    }
    if !app.resets.allowed(&email, ip, now()) {
        return Ok(again(StatusCode::TOO_MANY_REQUESTS, "Too many attempts. Wait 15 minutes and try again."));
    }
    let code: String = f.code.chars().filter(char::is_ascii_digit).collect();
    let (a, e, password) = (app.clone(), email.clone(), f.password.clone());
    let token = blocking(move || -> Result<Option<String>, String> {
        let Some((user, _)) = a.db.password_of(&e)? else { return Ok(None) };
        if user.disabled || !a.db.try_reset_code(user.id, &code, RESET_TRIES)? {
            return Ok(None);
        }
        let hash = auth::hash_password(&password)?;
        a.db.set_password(user.id, &hash)?;
        a.db.end_sessions_of(user.id)?;
        a.db.audit(Some(user.id), "password reset", &user.email, "")?;
        reconcile(&a.db, &a.hub)?;
        a.db.create_session(user.id, a.cfg.session_secs).map(Some)
    })
    .await?
    .map_err(internal)?;
    match token {
        Some(t) => Ok(signed_in(&app, &t, "/")),
        None => {
            app.resets.failed(&email, ip, now());
            Ok(again(StatusCode::UNAUTHORIZED, "The code is wrong or has expired. Ask for a new one."))
        }
    }
}
