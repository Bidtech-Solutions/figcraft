//! The portal's web pages: sign-in, the file list, sharing, the trash, the editor's page and
//! administration. Pages are
//! HTML made on the server ([`maud`]), with no scripts; forms post back with a CSRF token.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use axum::Router;
use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use figcraft_collab_net::ProxyRange;

use crate::auth::Limiter;
use crate::config::PortalConfig;
use crate::db::{Db, User};
use crate::hub::HubClient;
use crate::i18n::Lang;

mod account;
mod admin;
mod assets;
mod downloads;
mod editor;
pub(crate) mod files;
mod fonts;
mod library;
mod manage;
mod mcp;
mod oauth;
pub mod pages;
pub(crate) mod prototype;
mod trash;

/// Everything a request may need.
pub struct App {
    pub cfg: PortalConfig,
    pub db: Arc<Db>,
    pub hub: HubClient,
    pub limiter: Limiter,
    pub proxy: Option<ProxyRange>,
    /// The editor's `index.html`, read once at start.
    pub index: String,
    /// OAuth client registrations, per address.
    pub registrations: Limiter,
    /// Agents' MCP sessions.
    pub mcp: crate::mcp::Sessions,
    /// Pictures of files for the home page.
    pub thumbs: crate::thumbs::Thumbs,
    /// Turns at joining a file for the portal itself (thumbnails, downloads).
    pub joins: crate::snapshot::Joins,
    /// Assets, export downloads and fonts ([`crate::blobs`]).
    pub blobs: Arc<dyn crate::blobs::Blobs>,
    /// Where invitation emails go; none without a mail server (the link is shown instead).
    pub mail: Option<Arc<dyn crate::mail::Outbox>>,
    /// Invitations each person sends, an hour.
    pub invites: Limiter,
    /// Password codes asked for and wrong codes typed, per email and per address, an hour.
    pub resets: Limiter,
    /// Prototype links' files made lately ([`crate::prototype::Cache`]).
    pub protos: crate::prototype::Cache,
    /// Guests made, per address, an hour.
    pub guests: Limiter,
}

pub type Shared = Arc<App>;

impl App {
    pub fn new(cfg: PortalConfig, db: Arc<Db>, hub: HubClient, index: String) -> Result<App, String> {
        let proxy = match cfg.trusted_proxy.as_deref() {
            Some(p) => Some(ProxyRange::parse(p).ok_or("PORTAL_TRUSTED_PROXY must be an address or a range like 172.16.0.0/12")?),
            None => None,
        };
        let thumbs = crate::thumbs::Thumbs::new(&cfg.data);
        let blobs: Arc<dyn crate::blobs::Blobs> = match &cfg.s3 {
            Some(s3) => Arc::new(crate::s3::S3::new(s3.clone())),
            None => Arc::new(crate::blobs::Disk::new(&cfg.data)),
        };
        // The organisation's fonts, for every text this process lays out (agents, pictures).
        match crate::fonts::load_all(&db, blobs.as_ref()) {
            Ok(f) if !f.is_empty() => log::info!("font library: {}", f.join(", ")),
            Ok(_) => {}
            Err(e) => log::error!("font library not loaded: {e}"),
        }
        let mail = crate::mail::outbox(cfg.smtp.as_ref())?;
        // Ten wrong passwords per email, fifty per address, in 15 minutes.
        Ok(App {
            cfg,
            db,
            hub,
            limiter: Limiter::new(15 * 60, 10, 50),
            proxy,
            index,
            // Thirty registrations per address an hour (one per connection an app makes).
            registrations: Limiter::new(3600, 30, 30),
            mcp: crate::mcp::Sessions::default(),
            blobs,
            thumbs,
            joins: crate::snapshot::Joins::default(),
            mail,
            // Twenty invitations a person an hour: enough for a team, too few for spam.
            invites: Limiter::new(3600, 20, u32::MAX),
            resets: Limiter::new(3600, 10, 60),
            protos: crate::prototype::Cache::default(),
            // Sixty guests per address an hour: a classroom opening one link, not a flood.
            guests: Limiter::new(3600, 60, 60),
        })
    }

    /// The session cookie's name: `__Host-` makes browsers keep it to this exact site over HTTPS.
    pub fn cookie_name(&self) -> &'static str {
        if self.cfg.secure() { "__Host-bt_session" } else { "bt_session" }
    }

    /// The cookie a guest ([`crate::db::Guest`]) is known by.
    pub fn guest_cookie_name(&self) -> &'static str {
        if self.cfg.secure() { "__Host-bt_guest" } else { "bt_guest" }
    }

    /// The `Set-Cookie` value that keeps guest `token` for 90 days.
    pub fn guest_cookie(&self, token: &str) -> String {
        let secure = if self.cfg.secure() { "; Secure" } else { "" };
        format!("{}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}{secure}", self.guest_cookie_name(), 90 * 86_400)
    }

    /// The guest the request's cookie names (and they were seen now).
    pub fn guest(&self, headers: &HeaderMap) -> Result<Option<crate::db::Guest>, String> {
        match cookie(headers, self.guest_cookie_name()) {
            Some(t) => self.db.guest_by_token(&t),
            None => Ok(None),
        }
    }

    fn cookie(&self, token: &str, max_age: i64) -> String {
        let secure = if self.cfg.secure() { "; Secure" } else { "" };
        format!("{}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure}", self.cookie_name())
    }
}

/// The routes. Static editor files come from `cfg.site`.
pub fn router(app: Shared) -> Router {
    let max_upload = usize::try_from(app.cfg.max_file_mb.saturating_mul(1024 * 1024)).unwrap_or(usize::MAX).saturating_add(64 * 1024);
    Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .route("/login", get(account::login_page).post(account::login))
        .route("/logout", post(account::logout))
        .route("/invite/{token}", get(account::invite_page).post(account::invite))
        .route("/forgot", get(account::forgot_page).post(account::forgot))
        .route("/forgot/code", get(account::code_page).post(account::reset))
        .route("/account", get(account::account_page))
        .route("/account/password", post(account::change_password))
        .route("/", get(files::home))
        .route("/folder/{id}", get(files::folder))
        .route("/folders", post(files::new_folder))
        .route("/files", post(files::new_file))
        .route("/files/import", post(files::import).layer(DefaultBodyLimit::max(max_upload)))
        .route("/api/files", post(files::upload).layer(DefaultBodyLimit::max(max_upload)))
        .route("/thumb/{file}", get(files::thumb))
        .route("/static/logo.png", get(assets::logo))
        .route("/static/bidtech.webp", get(assets::bidtech))
        .route("/static/apps/{name}", get(assets::app_logo))
        .route("/static/fonts/{name}", get(assets::font))
        .route("/search", get(files::search))
        .route("/assets", get(library::list).post(library::upload).layer(DefaultBodyLimit::max(max_upload.saturating_mul(4))))
        .route("/asset/{id}", get(library::picture).post(library::change))
        .route("/u/{token}", get(library::link_page).post(library::link_upload).put(library::link_upload).layer(DefaultBodyLimit::max(max_upload)))
        .route("/file/{id}/share", get(manage::file_page).post(manage::file_act))
        .route("/file/{id}/download", get(downloads::file))
        .route("/x/{token}", get(downloads::export))
        .route("/p/{token}", get(downloads::public_export))
        .route("/folder/{id}/share", get(manage::folder_page).post(manage::folder_act))
        .route("/s/{token}", get(manage::open_link))
        .route("/trash", get(trash::trash_page).post(trash::act))
        .route("/app/", get(editor::page))
        .route("/app/index.html", get(|| async { Redirect::to("/") }))
        .route("/app/{*path}", get(editor::asset))
        .route("/app", get(|| async { Redirect::to("/app/") }))
        .route("/admin/people", get(admin::people).post(admin::add_person))
        .route("/admin/people/{id}", post(admin::change_person))
        .route("/admin/teams", get(admin::teams).post(admin::add_team))
        .route("/admin/teams/{id}", post(admin::change_team))
        .route("/admin/audit", get(admin::audit))
        .route("/admin/fonts", get(fonts::list).post(fonts::upload).layer(DefaultBodyLimit::max(crate::fonts::MAX_BYTES.saturating_mul(4))))
        .route("/admin/font/{id}", post(fonts::change))
        .route("/fonts/{id}", get(fonts::file))
        .route("/.well-known/oauth-protected-resource", get(oauth::protected_resource))
        .route("/.well-known/oauth-protected-resource/mcp", get(oauth::protected_resource))
        .route("/.well-known/oauth-authorization-server", get(oauth::authorization_server))
        .route("/oauth/register", post(oauth::register))
        .route("/oauth/authorize", get(oauth::authorize_page).post(oauth::authorize))
        .route("/oauth/token", post(oauth::token))
        .route("/account/apps", get(oauth::apps_page))
        .route("/account/apps/{id}", post(oauth::disconnect))
        .route("/p/{code}/file", get(prototype::file))
        .route("/p/{code}/a/{name}", get(prototype::asset))
        .route("/{code}/{file}/{page}", get(prototype::page))
        .route("/{code}", get(prototype::short))
        .route("/{code}/{file}", get(prototype::short_named))
        .route("/mcp", post(mcp::post).get(mcp::get).delete(mcp::delete).layer(DefaultBodyLimit::max(max_upload)))
        .fallback(|lang: Lang| async move { Problem::new(StatusCode::NOT_FOUND, lang.t("Page not found.")) })
        .with_state(app)
}

/// Run a blocking job (the database, the hub) off the async threads.
pub async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, Problem> {
    tokio::task::spawn_blocking(f).await.map_err(|e| {
        log::error!("a request's job stopped: {e}");
        Problem::internal()
    })
}

/// An error page.
#[derive(Debug)]
pub struct Problem {
    pub status: StatusCode,
    pub message: String,
}

impl Problem {
    pub fn new(status: StatusCode, message: impl Into<String>) -> Problem {
        Problem { status, message: message.into() }
    }

    /// Something broke on our side: the details go to the log, not the page.
    pub fn internal() -> Problem {
        Problem::new(StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong. Try again, or tell an administrator.")
    }

    pub fn not_found(lang: Lang) -> Problem {
        Problem::new(StatusCode::NOT_FOUND, lang.t("Not found, or you don't have access."))
    }
}

/// A database or hub error: logged, and shown as [`Problem::internal`].
pub fn internal(e: String) -> Problem {
    log::error!("{e}");
    Problem::internal()
}

impl IntoResponse for Problem {
    fn into_response(self) -> Response {
        // The message is already in the page's language, except the internal one (a key).
        let body = pages::problem(&self.message);
        let mut r = (self.status, body).into_response();
        no_store(r.headers_mut());
        r
    }
}

pub fn no_store(h: &mut HeaderMap) {
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
}

impl<S: Send + Sync> FromRequestParts<S> for Lang {
    type Rejection = std::convert::Infallible;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        Ok(Lang::from_accept(parts.headers.get(header::ACCEPT_LANGUAGE).and_then(|v| v.to_str().ok())))
    }
}

/// The address the request came from (through the trusted proxy, the one it saw).
pub struct ClientIp(pub IpAddr);

impl FromRequestParts<Shared> for ClientIp {
    type Rejection = std::convert::Infallible;
    async fn from_request_parts(parts: &mut Parts, app: &Shared) -> Result<Self, Self::Rejection> {
        let peer = parts.extensions.get::<ConnectInfo<SocketAddr>>().map_or(IpAddr::from([0, 0, 0, 0]), |c| c.0.ip());
        let fwd = parts.headers.get("x-forwarded-for").and_then(|v| v.to_str().ok());
        Ok(ClientIp(crate::auth::client_ip(peer, fwd, app.proxy.as_ref())))
    }
}

/// The signed-in person. Pages that need one send everyone else to the sign-in page.
pub struct Signed {
    pub user: User,
    /// The session token's hash (tickets are tied to it).
    pub session_hash: String,
    pub csrf: String,
    pub expires: i64,
    pub lang: Lang,
}

impl Signed {
    /// Refuse a form whose CSRF token isn't this session's, or that came from another site.
    pub fn check(&self, form_csrf: &str, headers: &HeaderMap, app: &App) -> Result<(), Problem> {
        if crate::secret::same(form_csrf, &self.csrf) && same_origin(headers, app) {
            Ok(())
        } else {
            Err(Problem::new(StatusCode::FORBIDDEN, self.lang.t("This form expired. Try again.")))
        }
    }

    pub fn admin_only(&self) -> Result<(), Problem> {
        if self.user.admin { Ok(()) } else { Err(Problem::new(StatusCode::FORBIDDEN, self.lang.t("Only administrators can do that."))) }
    }
}

/// A form post from this site: `Origin` (or, without it, `Sec-Fetch-Site`) must say so. Browsers
/// that send neither are let through: the CSRF token still has to match.
pub fn same_origin(headers: &HeaderMap, app: &App) -> bool {
    if let Some(origin) = headers.get(header::ORIGIN) {
        return origin.to_str().is_ok_and(|o| o == app.cfg.public_url);
    }
    headers.get("sec-fetch-site").is_none_or(|s| s == "same-origin" || s == "none")
}

/// The session cookie's token.
pub fn session_token(headers: &HeaderMap, app: &App) -> Option<String> {
    cookie(headers, app.cookie_name())
}

/// The value of cookie `name`.
fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|c| {
        let (k, v) = c.trim().split_once('=')?;
        (k == name && !v.is_empty()).then(|| v.to_string())
    })
}

/// Send to the sign-in page, coming back to `back` (a path on this site) afterwards.
pub struct ToSignIn(pub String);

impl IntoResponse for ToSignIn {
    fn into_response(self) -> Response {
        let back =
            if self.0.starts_with('/') && !self.0.starts_with("//") && self.0 != "/" { format!("?next={}", encode(&self.0)) } else { String::new() };
        Redirect::to(&format!("/login{back}")).into_response()
    }
}

impl FromRequestParts<Shared> for Signed {
    type Rejection = Response;
    async fn from_request_parts(parts: &mut Parts, app: &Shared) -> Result<Self, Self::Rejection> {
        let lang = Lang::from_accept(parts.headers.get(header::ACCEPT_LANGUAGE).and_then(|v| v.to_str().ok()));
        let here = parts.uri.path_and_query().map_or("/".to_string(), |p| p.as_str().to_string());
        let Some(token) = session_token(&parts.headers, app) else { return Err(ToSignIn(here).into_response()) };
        let db = app.db.clone();
        let found = blocking(move || -> Result<_, String> {
            let Some(s) = db.session(&token)? else { return Ok(None) };
            let Some(user) = db.user(s.user)? else { return Ok(None) };
            Ok((!user.disabled).then(|| (user, s, crate::secret::hash(&token))))
        })
        .await
        .map_err(IntoResponse::into_response)?
        .map_err(|e| internal(e).into_response())?;
        match found {
            Some((user, s, session_hash)) => Ok(Signed { user, session_hash, csrf: s.csrf, expires: s.expires, lang }),
            None => Err(ToSignIn(here).into_response()),
        }
    }
}

/// Percent-encode `s` for a query value.
pub fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// A redirect after a form post (303: the browser follows it with a GET).
pub fn see_other(to: &str) -> Response {
    Redirect::to(to).into_response()
}
