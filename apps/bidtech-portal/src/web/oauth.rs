//! The portal's OAuth server, for agents (Claude and other MCP clients) acting for a person:
//! discovery (RFC 8414, RFC 9728), dynamic client registration (RFC 7591), authorization code with
//! PKCE S256 only (RFC 7636), refresh tokens that work once, and the page where people see and
//! revoke the apps they connected.

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::{Form, Json};
use maud::{Markup, html};
use serde::Deserialize;
use serde_json::{Value, json};

use super::pages::{self, csrf, page};
use super::{ClientIp, Problem, Shared, Signed, blocking, internal, no_store, see_other};
use crate::hub::reconcile;
use crate::oauth::{self, ACCESS_SECS, CODE_SECS, MAX_REDIRECTS, REFRESH_SECS};
use crate::secret::now;

/// The MCP endpoint, the resource tokens are for.
pub fn resource(app: &Shared) -> String {
    format!("{}/mcp", app.cfg.public_url)
}

/// Where the protected resource's metadata is (the `WWW-Authenticate` of `/mcp` names it).
pub fn resource_metadata_url(app: &Shared) -> String {
    format!("{}/.well-known/oauth-protected-resource/mcp", app.cfg.public_url)
}

fn json_no_store(status: StatusCode, v: Value) -> Response {
    let mut r = (status, Json(v)).into_response();
    no_store(r.headers_mut());
    r
}

pub async fn protected_resource(State(app): State<Shared>) -> Response {
    Json(json!({
        "resource": resource(&app),
        "authorization_servers": [app.cfg.public_url],
        "bearer_methods_supported": ["header"],
        "scopes_supported": ["figcraft"],
        "resource_name": "FigCraft Bidtech",
    }))
    .into_response()
}

pub async fn authorization_server(State(app): State<Shared>) -> Response {
    let base = &app.cfg.public_url;
    Json(json!({
        "issuer": base,
        "authorization_endpoint": format!("{base}/oauth/authorize"),
        "token_endpoint": format!("{base}/oauth/token"),
        "registration_endpoint": format!("{base}/oauth/register"),
        "response_types_supported": ["code"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "code_challenge_methods_supported": ["S256"],
        "token_endpoint_auth_methods_supported": ["none"],
        "scopes_supported": ["figcraft"],
        "authorization_response_iss_parameter_supported": true,
    }))
    .into_response()
}

fn register_error(why: &str) -> Response {
    json_no_store(StatusCode::BAD_REQUEST, json!({"error": "invalid_client_metadata", "error_description": why}))
}

/// Dynamic client registration: public clients (no secret), the authorization code grant only.
pub async fn register(State(app): State<Shared>, ClientIp(ip): ClientIp, Json(body): Json<Value>) -> Response {
    // Each registration counts against its address (App::registrations).
    let key = format!("register {ip}");
    if !app.registrations.allowed(&key, ip, now()) {
        return json_no_store(StatusCode::TOO_MANY_REQUESTS, json!({"error": "slow_down"}));
    }
    app.registrations.failed(&key, ip, now());
    let uris: Vec<String> = body
        .get("redirect_uris")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default();
    if uris.is_empty() || uris.len() > MAX_REDIRECTS {
        return register_error("give one to five redirect_uris");
    }
    if let Some(bad) = uris.iter().find(|u| !oauth::redirect_allowed(u)) {
        return register_error(&format!("redirect URI not allowed (HTTPS, or HTTP to localhost only): {bad}"));
    }
    let method = body.get("token_endpoint_auth_method").and_then(Value::as_str).unwrap_or("none");
    if method != "none" {
        return register_error("only public clients (token_endpoint_auth_method none) with PKCE");
    }
    let name: String =
        body.get("client_name").and_then(Value::as_str).unwrap_or("MCP client").trim().chars().filter(|c| !c.is_control()).take(100).collect();
    let name = if name.is_empty() { "MCP client".to_string() } else { name };
    let (db, n, u) = (app.db.clone(), name.clone(), uris.clone());
    match blocking(move || db.create_client(&n, &u)).await {
        Ok(Ok(id)) => json_no_store(
            StatusCode::CREATED,
            json!({
                "client_id": id,
                "client_id_issued_at": now(),
                "client_name": name,
                "redirect_uris": uris,
                "grant_types": ["authorization_code", "refresh_token"],
                "response_types": ["code"],
                "token_endpoint_auth_method": "none",
            }),
        ),
        Ok(Err(e)) => internal(e).into_response(),
        Err(p) => p.into_response(),
    }
}

#[derive(Deserialize, Clone)]
pub struct AuthorizeQuery {
    response_type: Option<String>,
    client_id: Option<String>,
    redirect_uri: Option<String>,
    code_challenge: Option<String>,
    code_challenge_method: Option<String>,
    state: Option<String>,
    resource: Option<String>,
    scope: Option<String>,
}

/// A checked authorization request.
struct Request {
    client: crate::db::OAuthClient,
    redirect: String,
    challenge: String,
    state: Option<String>,
}

/// What an authorization request comes to before anyone is asked.
enum Checked {
    Ok(Request),
    /// The client or its redirect isn't valid: say so here, never redirect.
    Page(&'static str),
    /// Valid client and redirect, bad request: tell the client at its redirect.
    Redirect(String),
}

fn check(app: &Shared, q: &AuthorizeQuery) -> Result<Checked, String> {
    let Some(client) = q.client_id.as_deref().map(|c| app.db.client(c)).transpose()?.flatten() else {
        return Ok(Checked::Page("This app isn't registered with the portal. Connect it again from the app."));
    };
    let redirect = match q.redirect_uri.as_deref() {
        Some(r) if oauth::redirect_matches(&client.redirect_uris, r) => r.to_string(),
        // One registered address: it may be left out.
        None if client.redirect_uris.len() == 1 => client.redirect_uris[0].clone(),
        _ => return Ok(Checked::Page("This app asked to return to an address it didn't register.")),
    };
    let fail = |error: &str| {
        let mut p = vec![("error", error)];
        if let Some(s) = q.state.as_deref() {
            p.push(("state", s));
        }
        Checked::Redirect(oauth::with_params(&redirect, &p).unwrap_or_else(|| redirect.clone()))
    };
    if q.response_type.as_deref() != Some("code") {
        return Ok(fail("unsupported_response_type"));
    }
    let challenge = q.code_challenge.clone().unwrap_or_default();
    if q.code_challenge_method.as_deref() != Some("S256") || !oauth::challenge_ok(&challenge) {
        return Ok(fail("invalid_request"));
    }
    if let Some(r) = q.resource.as_deref()
        && r.trim_end_matches('/') != resource(app)
    {
        return Ok(fail("invalid_target"));
    }
    let _ = &q.scope;
    Ok(Checked::Ok(Request { client, redirect, challenge, state: q.state.clone() }))
}

fn consent(me: &Signed, q: &AuthorizeQuery, client_name: &str) -> Markup {
    let lang = me.lang;
    let hidden = |name: &str, v: &Option<String>| html! { @if let Some(v) = v { input type="hidden" name=(name) value=(v); } };
    html! {
        h1 { (lang.f("Connect {}?", client_name)) }
        p { (lang.f("{} will be able to open, change and create the design files you have access to, as you, until you disconnect it on the Connected apps page.", client_name)) }
        p.muted { (lang.t("Only connect apps you started connecting yourself.")) }
        form.panel method="post" action="/oauth/authorize" {
            (csrf(&me.csrf))
            (hidden("response_type", &q.response_type)) (hidden("client_id", &q.client_id)) (hidden("redirect_uri", &q.redirect_uri))
            (hidden("code_challenge", &q.code_challenge)) (hidden("code_challenge_method", &q.code_challenge_method))
            (hidden("state", &q.state)) (hidden("resource", &q.resource)) (hidden("scope", &q.scope))
            div.row {
                button type="submit" name="decision" value="allow" { (lang.t("Connect")) }
                button.quiet type="submit" name="decision" value="deny" { (lang.t("Cancel")) }
            }
        }
    }
}

/// Pages that grant access are never shown inside another site's frame.
fn no_frames(r: &mut Response) {
    r.headers_mut().insert("x-frame-options", HeaderValue::from_static("DENY"));
    r.headers_mut().insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("frame-ancestors 'none'"));
}

pub async fn authorize_page(State(app): State<Shared>, me: Signed, Query(q): Query<AuthorizeQuery>) -> Result<Response, Problem> {
    let (a, q2) = (app.clone(), q.clone());
    let checked = blocking(move || check(&a, &q2)).await?.map_err(internal)?;
    let lang = me.lang;
    match checked {
        Checked::Page(why) => Err(Problem::new(StatusCode::BAD_REQUEST, lang.t(why))),
        Checked::Redirect(to) => Ok(see_other(&to)),
        Checked::Ok(req) => {
            let mut r = page(
                lang,
                &lang.f("Connect {}?", &req.client.name),
                Some((&me.user.name, &me.csrf, me.user.admin)),
                consent(&me, &q, &req.client.name),
            )
            .into_response();
            no_store(r.headers_mut());
            no_frames(&mut r);
            Ok(r)
        }
    }
}

#[derive(Deserialize)]
pub struct DecisionForm {
    csrf: String,
    decision: String,
    #[serde(flatten)]
    q: AuthorizeQuery,
}

pub async fn authorize(State(app): State<Shared>, me: Signed, headers: HeaderMap, Form(f): Form<DecisionForm>) -> Result<Response, Problem> {
    me.check(&f.csrf, &headers, &app)?;
    let lang = me.lang;
    let (a, user, q, allow) = (app.clone(), me.user.id, f.q, f.decision == "allow");
    let to = blocking(move || -> Result<Result<String, &'static str>, String> {
        let req = match check(&a, &q)? {
            Checked::Ok(r) => r,
            Checked::Page(why) => return Ok(Err(why)),
            Checked::Redirect(to) => return Ok(Ok(to)),
        };
        let mut params = Vec::new();
        let code;
        if allow {
            code = a.db.create_code(&req.client.id, user, &req.redirect, &req.challenge, CODE_SECS)?;
            a.db.audit(Some(user), "app connected", &req.client.name, &req.client.id)?;
            params.push(("code", code.as_str()));
        } else {
            params.push(("error", "access_denied"));
        }
        if let Some(s) = req.state.as_deref() {
            params.push(("state", s));
        }
        params.push(("iss", a.cfg.public_url.as_str()));
        Ok(Ok(oauth::with_params(&req.redirect, &params).unwrap_or(req.redirect.clone())))
    })
    .await?
    .map_err(internal)?;
    match to {
        Ok(to) => Ok(see_other(&to)),
        Err(why) => Err(Problem::new(StatusCode::BAD_REQUEST, lang.t(why))),
    }
}

#[derive(Deserialize)]
pub struct TokenForm {
    grant_type: String,
    code: Option<String>,
    redirect_uri: Option<String>,
    client_id: Option<String>,
    code_verifier: Option<String>,
    refresh_token: Option<String>,
    resource: Option<String>,
}

fn token_error(error: &str, why: &str) -> Response {
    json_no_store(StatusCode::BAD_REQUEST, json!({"error": error, "error_description": why}))
}

/// Tokens for `grant`: a new access token and refresh token.
fn issue(db: &crate::db::Db, grant: i64) -> Result<Value, String> {
    let access = db.create_token(grant, "access", ACCESS_SECS)?;
    let refresh = db.create_token(grant, "refresh", REFRESH_SECS)?;
    Ok(json!({"access_token": access, "token_type": "Bearer", "expires_in": ACCESS_SECS, "refresh_token": refresh, "scope": "figcraft"}))
}

pub async fn token(State(app): State<Shared>, Form(f): Form<TokenForm>) -> Response {
    if let Some(r) = f.resource.as_deref()
        && r.trim_end_matches('/') != resource(&app)
    {
        return token_error("invalid_target", "tokens are for this portal's /mcp only");
    }
    let a = app.clone();
    let answer = blocking(move || -> Result<Result<Value, (&'static str, &'static str)>, String> {
        let db = &a.db;
        let client = f.client_id.as_deref().unwrap_or("");
        match f.grant_type.as_str() {
            "authorization_code" => {
                let Some(code) = db.take_code(f.code.as_deref().unwrap_or(""))? else {
                    return Ok(Err(("invalid_grant", "the code is unknown, used or expired")));
                };
                if code.client != client {
                    return Ok(Err(("invalid_grant", "the code is for another client")));
                }
                if f.redirect_uri.as_deref().is_some_and(|r| r != code.redirect_uri) {
                    return Ok(Err(("invalid_grant", "redirect_uri differs from the authorization request")));
                }
                if !oauth::pkce_ok(f.code_verifier.as_deref().unwrap_or(""), &code.challenge) {
                    return Ok(Err(("invalid_grant", "the code verifier doesn't match")));
                }
                let grant = db.create_grant(client, code.user)?;
                issue(db, grant).map(Ok)
            }
            "refresh_token" => {
                let Some(g) = db.take_refresh(f.refresh_token.as_deref().unwrap_or(""))? else {
                    return Ok(Err(("invalid_grant", "the refresh token is unknown, used, expired or revoked")));
                };
                if g.client != client {
                    db.revoke_grant(g.id)?;
                    return Ok(Err(("invalid_grant", "the refresh token is for another client")));
                }
                issue(db, g.id).map(Ok)
            }
            _ => Ok(Err(("unsupported_grant_type", "authorization_code or refresh_token"))),
        }
    })
    .await;
    match answer {
        Ok(Ok(Ok(v))) => json_no_store(StatusCode::OK, v),
        Ok(Ok(Err((e, why)))) => token_error(e, why),
        Ok(Err(e)) => internal(e).into_response(),
        Err(p) => p.into_response(),
    }
}

// ---- connected apps ---------------------------------------------------------------------------

/// An app's mark, by its name (Claude when unknown); decorative, the name is beside it.
fn badge(name: &str) -> Markup {
    html! { span.badge { img src={ "/static/apps/" (super::assets::app_mark(name)) ".svg" } alt="" width="22" height="22"; } }
}

pub async fn apps_page(State(app): State<Shared>, me: Signed) -> Result<Response, Problem> {
    let (db, user) = (app.db.clone(), me.user.id);
    let grants = blocking(move || db.grants_of(user)).await?.map_err(internal)?;
    let lang = me.lang;
    let body = html! {
        h1 { (lang.t("Connected apps")) }
        p.muted { (lang.t("Apps such as Claude that you let work on your design files, as you. Disconnecting one stops it at once.")) }
        p { (lang.f("The address to give an app: {}", &resource(&app))) }
        @if grants.is_empty() { p.muted { (lang.t("No apps connected.")) } }
        @else {
            table {
                thead { tr { th scope="col" { (lang.t("Name")) } th scope="col" { (lang.t("Connected")) } th scope="col" { (lang.t("Last used")) } th scope="col" { (lang.t("Actions")) } } }
                tbody {
                    @for g in &grants {
                        tr {
                            td { div.appname { (badge(&g.client_name)) span { (g.client_name) } } }
                            td.muted { (pages::date(g.created)) }
                            td.muted { (g.last_used.map(pages::date).unwrap_or_default()) }
                            td {
                                form method="post" action={ "/account/apps/" (g.id) } {
                                    (csrf(&me.csrf))
                                    button.quiet type="submit" aria-label=(lang.f("Disconnect {}", &g.client_name)) { (lang.t("Disconnect")) }
                                }
                            }
                        }
                    }
                }
            }
        }
    };
    let mut r = page(lang, lang.t("Connected apps"), Some((&me.user.name, &me.csrf, me.user.admin)), body).into_response();
    no_store(r.headers_mut());
    Ok(r)
}

#[derive(Deserialize)]
pub struct CsrfOnly {
    csrf: String,
}

pub async fn disconnect(
    State(app): State<Shared>,
    me: Signed,
    Path(id): Path<i64>,
    headers: HeaderMap,
    Form(f): Form<CsrfOnly>,
) -> Result<Response, Problem> {
    me.check(&f.csrf, &headers, &app)?;
    let lang = me.lang;
    let (a, user) = (app.clone(), me.user.id);
    let done = blocking(move || -> Result<bool, String> {
        let Some(g) = a.db.grant(id)?.filter(|g| g.user == user && g.revoked.is_none()) else { return Ok(false) };
        a.db.revoke_grant(g.id)?;
        a.mcp.end_grant(g.id);
        // Files its workers have open: they leave now.
        reconcile(&a.db, &a.hub)?;
        a.db.audit(Some(user), "app disconnected", &g.client_name, &g.client)?;
        Ok(true)
    })
    .await?
    .map_err(internal)?;
    if done { Ok(see_other("/account/apps")) } else { Err(Problem::not_found(lang)) }
}
