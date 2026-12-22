//! The web pages as a browser uses them: signing in, forms from this site only, the editor's page
//! and its ticket, invites, administration, and what signing out or disabling does to open files.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use axum::response::Response;
use bidtech_portal::auth::hash_password;
use bidtech_portal::config::PortalConfig;
use bidtech_portal::roles::{Object, Role, Subject};
use bidtech_portal::web::{self, App};
use figcraft_collab::message::Access;
use tower::ServiceExt as _;

use crate::util::{Fixture, join, live, pump};

pub const SITE: &str = "https://figcraft.test";
pub const PASSWORD: &str = "a long enough password";

pub struct Web {
    pub f: Fixture,
    app: Arc<App>,
    _site: tempfile::TempDir,
}

pub fn web() -> Web {
    web_with(&[], None)
}

/// A relay between the portal and its hub that can hold back what the portal sends (a slow or
/// stalled connection); what the hub sends back always passes.
pub struct Relay {
    pub addr: std::net::SocketAddr,
    hold: Arc<std::sync::atomic::AtomicBool>,
}

impl Relay {
    fn start(to: std::net::SocketAddr) -> Relay {
        use std::io::{Read, Write};
        use std::sync::atomic::Ordering;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let hold = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let held = hold.clone();
        std::thread::spawn(move || {
            for client in listener.incoming().flatten() {
                let Ok(hub) = std::net::TcpStream::connect(to) else { continue };
                let (mut c_in, mut h_out, mut h_in, mut c_out) = (client.try_clone().unwrap(), hub.try_clone().unwrap(), hub, client);
                let held = held.clone();
                std::thread::spawn(move || {
                    let mut buf = [0u8; 16 * 1024];
                    while let Ok(n) = c_in.read(&mut buf) {
                        if n == 0 {
                            break;
                        }
                        while held.load(Ordering::SeqCst) {
                            std::thread::sleep(std::time::Duration::from_millis(5));
                        }
                        if h_out.write_all(&buf[..n]).is_err() {
                            break;
                        }
                    }
                    let _ = h_out.shutdown(std::net::Shutdown::Write);
                });
                std::thread::spawn(move || {
                    let _ = std::io::copy(&mut h_in, &mut c_out);
                    let _ = c_out.shutdown(std::net::Shutdown::Write);
                });
            }
        });
        Relay { addr, hold }
    }

    /// Hold back (true) or let through (false) what the portal sends the hub.
    pub fn hold(&self, on: bool) {
        self.hold.store(on, std::sync::atomic::Ordering::SeqCst);
    }
}

/// [`web`] with the hub reached through a [`Relay`].
pub fn web_through_relay() -> (Web, Relay) {
    let (w, relay) = web_built(&[], None, true);
    (w, relay.expect("a relay"))
}

/// [`web`] with more settings (`env`) and an outbox for its mail.
pub fn web_with(env: &[(&str, &str)], mail: Option<Arc<dyn bidtech_portal::mail::Outbox>>) -> Web {
    web_built(env, mail, false).0
}

fn web_built(env: &[(&str, &str)], mail: Option<Arc<dyn bidtech_portal::mail::Outbox>>, relayed: bool) -> (Web, Option<Relay>) {
    let f = Fixture::new();
    let relay = relayed.then(|| Relay::start(f.hub.client.addr()));
    let hub = relay.as_ref().map_or_else(|| f.hub.client.clone(), |r| f.hub.client.through(r.addr));
    let site = tempfile::tempdir().unwrap();
    std::fs::write(site.path().join("index.html"), "<html><head><title>FigCraft</title></head><body></body></html>").unwrap();
    std::fs::write(site.path().join("figcraft-web-0123abcd_bg.wasm"), b"\0asm").unwrap();
    let site_path = site.path().to_string_lossy().to_string();
    let cfg = PortalConfig::from_env(|k| match k {
        "PORTAL_PUBLIC_URL" => Some(SITE.into()),
        "PORTAL_SITE" => Some(site_path.clone()),
        "PORTAL_DATA" => Some(format!("{site_path}/data")),
        k => env.iter().find(|(name, _)| *name == k).map(|(_, v)| (*v).to_string()),
    })
    .unwrap();
    let mut app = App::new(cfg, f.db.clone(), hub, std::fs::read_to_string(site.path().join("index.html")).unwrap()).unwrap();
    app.mail = mail;
    let app = Arc::new(app);
    bidtech_portal::proto_html::spawn(&app);
    // The page names the public address; the test joins the hub on loopback (see `link_here`).
    for u in [f.owner, f.viewer, f.stranger] {
        f.db.set_password(u, &hash_password(PASSWORD).unwrap()).unwrap();
    }
    (Web { f, app, _site: site }, relay)
}

impl Web {
    /// Cut everyone joined to `file` off for good, as a lost connection does: their tickets are
    /// revoked at the hub and forgotten, so they can't come back with them.
    pub fn cut_off(&self, file: &str) {
        for t in self.app.db.admitted_tickets().unwrap().into_iter().filter(|t| t.file == file) {
            self.f.hub.client.revoke(&t.file, &t.link()).unwrap();
            self.app.db.delete_ticket(t.id).unwrap();
        }
    }

    /// Agent sessions open on the server.
    pub fn mcp_open(&self) -> usize {
        self.app.mcp.count()
    }

    /// End agent session `id` as a restart would: the server no longer knows it.
    pub fn forget_mcp(&self, id: &str) -> bool {
        self.app.mcp.drop_session(id)
    }

    pub async fn send(&self, r: Request<Body>) -> Response {
        web::router(self.app.clone()).oneshot(r).await.unwrap()
    }

    pub async fn get(&self, uri: &str, cookie: Option<&str>) -> Response {
        let mut r = Request::get(uri);
        if let Some(c) = cookie {
            r = r.header(header::COOKIE, c);
        }
        self.send(r.body(Body::empty()).unwrap()).await
    }

    /// A form post from this site (`origin`: the Origin header it carries).
    pub async fn post_from(&self, uri: &str, cookie: Option<&str>, origin: &str, form: &[(&str, &str)]) -> Response {
        let body: String = form.iter().map(|(k, v)| format!("{}={}", web::encode(k), web::encode(v))).collect::<Vec<_>>().join("&");
        let mut r = Request::builder()
            .method(Method::POST)
            .uri(uri)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(header::ORIGIN, origin);
        if let Some(c) = cookie {
            r = r.header(header::COOKIE, c);
        }
        self.send(r.body(Body::from(body)).unwrap()).await
    }

    pub async fn post(&self, uri: &str, cookie: Option<&str>, form: &[(&str, &str)]) -> Response {
        self.post_from(uri, cookie, SITE, form).await
    }

    /// Sign in as `email`: the cookie to send and the page's CSRF token.
    pub async fn sign_in(&self, email: &str) -> (String, String) {
        let r = self.post("/login", None, &[("email", email), ("password", PASSWORD)]).await;
        assert_eq!(r.status(), StatusCode::SEE_OTHER, "signing in {email}");
        let cookie = cookie_of(&r).expect("a session cookie");
        let page = text(self.get("/", Some(&cookie)).await).await;
        (cookie, csrf_in(&page))
    }
}

pub fn cookie_of(r: &Response) -> Option<String> {
    let set = r.headers().get(header::SET_COOKIE)?.to_str().ok()?;
    let pair = set.split(';').next()?.to_string();
    pair.split_once('=').is_some_and(|(_, v)| !v.is_empty()).then_some(pair)
}

pub async fn text(r: Response) -> String {
    String::from_utf8(axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap().to_vec()).unwrap()
}

pub fn csrf_in(page: &str) -> String {
    let at = page.find("name=\"csrf\" value=\"").expect("a CSRF field") + "name=\"csrf\" value=\"".len();
    page[at..].split('"').next().unwrap().to_string()
}

pub fn location(r: &Response) -> String {
    r.headers().get(header::LOCATION).map(|v| v.to_str().unwrap().to_string()).unwrap_or_default()
}

/// The `content` of `<meta name="name">` in `page`, unescaped.
pub fn meta(page: &str, name: &str) -> Option<String> {
    let at = page.find(&format!("<meta name=\"{name}\" content=\""))? + name.len() + "<meta name=\"\" content=\"".len();
    Some(page[at..].split('"').next()?.replace("&amp;", "&").replace("&quot;", "\""))
}

/// The page's join link, pointed at the test hub on loopback instead of the public address.
pub fn link_here(w: &Web, link: &str) -> String {
    let invite = figcraft_collab_net::Invite::parse(link).unwrap();
    w.f.link(&invite.file, &invite.token)
}

#[tokio::test(flavor = "multi_thread")]
async fn signing_in_needs_the_right_password_and_stops_after_many_wrong_ones() {
    let w = web();
    let wrong = w.post("/login", None, &[("email", "ada@example.com"), ("password", "not the password")]).await;
    assert_eq!(wrong.status(), StatusCode::UNAUTHORIZED);
    assert!(cookie_of(&wrong).is_none());
    let nobody = w.post("/login", None, &[("email", "nobody@example.com"), ("password", PASSWORD)]).await;
    assert_eq!(nobody.status(), StatusCode::UNAUTHORIZED, "the same answer as a wrong password");
    let right = w.post("/login", None, &[("email", "ADA@example.com"), ("password", PASSWORD), ("next", "/folder/1")]).await;
    assert_eq!((right.status(), location(&right)), (StatusCode::SEE_OTHER, "/folder/1".into()));
    let cookie = cookie_of(&right).unwrap();
    assert!(cookie.starts_with("__Host-"), "an HTTPS site's cookie stays on it: {cookie}");
    let set = right.headers().get(header::SET_COOKIE).unwrap().to_str().unwrap();
    assert!(set.contains("HttpOnly") && set.contains("Secure") && set.contains("SameSite=Lax"), "{set}");
    // Another site's form can't sign anyone in.
    let away = w.post_from("/login", None, "https://evil.example", &[("email", "ada@example.com"), ("password", PASSWORD)]).await;
    assert!(cookie_of(&away).is_none());
    // Guessing locks the account for a while, the right password too.
    for _ in 0..10 {
        w.post("/login", None, &[("email", "bo@example.com"), ("password", "guess guess guess")]).await;
    }
    let locked = w.post("/login", None, &[("email", "bo@example.com"), ("password", PASSWORD)]).await;
    assert_eq!(locked.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(cookie_of(&locked).is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn pages_need_a_sign_in_and_forms_need_this_site_s_token() {
    let w = web();
    let r = w.get("/folder/3", None).await;
    assert_eq!((r.status(), location(&r)), (StatusCode::SEE_OTHER, "/login?next=/folder/3".into()));
    let r = w.get("/", Some("__Host-bt_session=made-up")).await;
    assert!(location(&r).starts_with("/login"));

    let (cookie, csrf) = w.sign_in("ada@example.com").await;
    let before = w.f.db.all_files().unwrap().len();
    let no_token = w.post("/files", Some(&cookie), &[("csrf", "wrong"), ("name", "A")]).await;
    let other_site = w.post_from("/files", Some(&cookie), "https://evil.example", &[("csrf", &csrf), ("name", "B")]).await;
    assert_eq!((no_token.status(), other_site.status()), (StatusCode::FORBIDDEN, StatusCode::FORBIDDEN));
    assert_eq!(w.f.db.all_files().unwrap().len(), before, "nothing was made");
    let made = w.post("/files", Some(&cookie), &[("csrf", &csrf), ("name", "Banner")]).await;
    assert_eq!(made.status(), StatusCode::SEE_OTHER);
    assert!(location(&made).starts_with("/app/?file="));
    assert_eq!(w.f.db.all_files().unwrap().len(), before + 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_editor_page_holds_a_ticket_for_whoever_may_open_the_file() {
    let w = web();
    let (ada, csrf) = w.sign_in("ada@example.com").await;
    let made = w.post("/files", Some(&ada), &[("csrf", &csrf), ("name", "Banner")]).await;
    let page_url = location(&made);
    let file = page_url.trim_start_matches("/app/?file=").to_string();

    let page = w.get(&page_url, Some(&ada)).await;
    assert_eq!(page.status(), StatusCode::OK);
    assert_eq!(page.headers().get(header::CACHE_CONTROL).unwrap(), "no-store", "the ticket is never cached");
    let html = text(page).await;
    assert_eq!(meta(&html, "figcraft-server").as_deref(), Some("wss://figcraft.test/ws/"));
    assert_eq!(meta(&html, "bidtech-access").as_deref(), Some("edit"));
    let link = meta(&html, "bidtech-join").expect("a join link");
    let mut a = join(&link_here(&w, &link), "Ada");
    pump(&mut [&mut a], "Ada in", |s| live(s[0]));
    assert_eq!(a.live().info.as_ref().unwrap().access, Access::Edit);

    // Bo has no role on the new file: no page, no ticket.
    let (bo, _) = w.sign_in("bo@example.com").await;
    assert_eq!(w.get(&page_url, Some(&bo)).await.status(), StatusCode::NOT_FOUND);
    // Given view access, Bo gets a page that only lets them look.
    w.f.db.set_grant(Subject::User(w.f.viewer), &Object::File(file.clone()), Some(Role::Viewer)).unwrap();
    let html = text(w.get(&page_url, Some(&bo)).await).await;
    assert_eq!(meta(&html, "bidtech-access").as_deref(), Some("view"));
    let mut b = join(&link_here(&w, &meta(&html, "bidtech-join").unwrap()), "Bo");
    pump(&mut [&mut b], "Bo in", |s| live(s[0]));
    assert_eq!(b.live().info.as_ref().unwrap().access, Access::View);
    // Each page load has its own ticket.
    let again = text(w.get(&page_url, Some(&ada)).await).await;
    assert_ne!(meta(&again, "bidtech-join"), Some(link));
}

#[tokio::test(flavor = "multi_thread")]
async fn signing_out_disconnects_the_files_it_opened() {
    let w = web();
    let (ada, csrf) = w.sign_in("ada@example.com").await;
    let html = text(w.get(&format!("/app/?file={}", w.f.file), Some(&ada)).await).await;
    let mut a = join(&link_here(&w, &meta(&html, "bidtech-join").unwrap()), "Ada");
    pump(&mut [&mut a], "Ada in", |s| live(s[0]));
    let out = w.post("/logout", Some(&ada), &[("csrf", &csrf)]).await;
    assert_eq!(out.status(), StatusCode::SEE_OTHER);
    pump(&mut [&mut a], "Ada out", |s| !live(s[0]));
    // The old cookie no longer signs in.
    assert!(location(&w.get("/", Some(&ada)).await).starts_with("/login"));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_administrator_invites_and_an_invite_works_once() {
    let w = web();
    w.f.db.set_user_flags(w.f.owner, true, false).unwrap();
    let (ada, csrf) = w.sign_in("ada@example.com").await;
    // Only administrators manage people.
    let (bo, bo_csrf) = w.sign_in("bo@example.com").await;
    assert_eq!(w.get("/admin/people", Some(&bo)).await.status(), StatusCode::FORBIDDEN);
    let r = w.post("/admin/people", Some(&bo), &[("csrf", &bo_csrf), ("email", "x@example.com"), ("name", "X")]).await;
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    assert!(w.f.db.user_by_email("x@example.com").unwrap().is_none());

    let page = text(w.post("/admin/people", Some(&ada), &[("csrf", &csrf), ("email", "dee@example.com"), ("name", "Dee")]).await).await;
    let at = page.find(&format!("{SITE}/invite/")).expect("an invite link on the page");
    let link = page[at..].split('<').next().unwrap().to_string();
    let path = link.trim_start_matches(SITE).to_string();
    assert_eq!(w.get(&path, None).await.status(), StatusCode::OK);
    let mismatch = w.post(&path, None, &[("name", "Dee"), ("password", PASSWORD), ("repeat", "something else")]).await;
    assert_eq!(mismatch.status(), StatusCode::BAD_REQUEST);
    let set = w.post(&path, None, &[("name", "Dee D."), ("password", PASSWORD), ("repeat", PASSWORD)]).await;
    assert_eq!(set.status(), StatusCode::SEE_OTHER);
    assert!(cookie_of(&set).is_some());
    assert_eq!(w.f.db.user_by_email("dee@example.com").unwrap().unwrap().name, "Dee D.");
    // Used: the link is dead.
    assert_eq!(w.get(&path, None).await.status(), StatusCode::NOT_FOUND);
    let again = w.post(&path, None, &[("name", "Mallory"), ("password", "another long password"), ("repeat", "another long password")]).await;
    assert_eq!(again.status(), StatusCode::NOT_FOUND);
    w.sign_in("dee@example.com").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn disabling_someone_ends_their_sign_in_and_disconnects_their_files() {
    let w = web();
    w.f.db.set_user_flags(w.f.owner, true, false).unwrap();
    let (ada, csrf) = w.sign_in("ada@example.com").await;
    let (bo, _) = w.sign_in("bo@example.com").await;
    let html = text(w.get(&format!("/app/?file={}", w.f.file), Some(&bo)).await).await;
    let mut b = join(&link_here(&w, &meta(&html, "bidtech-join").unwrap()), "Bo");
    pump(&mut [&mut b], "Bo in", |s| live(s[0]));
    let viewer = w.f.viewer.to_string();
    let r = w.post(&format!("/admin/people/{viewer}"), Some(&ada), &[("csrf", &csrf), ("action", "disable")]).await;
    assert_eq!(r.status(), StatusCode::OK);
    pump(&mut [&mut b], "Bo out", |s| !live(s[0]));
    assert!(location(&w.get("/", Some(&bo)).await).starts_with("/login"));
    let locked_out = w.post("/login", None, &[("email", "bo@example.com"), ("password", PASSWORD)]).await;
    assert_eq!(locked_out.status(), StatusCode::UNAUTHORIZED);
    // An administrator can't lock themselves out.
    let me = w.f.owner.to_string();
    let r = w.post(&format!("/admin/people/{me}"), Some(&ada), &[("csrf", &csrf), ("action", "disable")]).await;
    assert_eq!(r.status(), StatusCode::BAD_REQUEST);
    assert!(!w.f.db.user(w.f.owner).unwrap().unwrap().disabled);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_imported_file_opens_as_it_was_saved() {
    let w = web();
    let (ada, csrf) = w.sign_in("ada@example.com").await;
    let mut doc = figcraft_collab::Document::new("Flyer");
    let page = doc.pages[0];
    doc.node_mut(page).unwrap().name = "Front".into();
    let bytes = figcraft_format::save_bytes(&doc, None).unwrap();
    let boundary = "XyZboundary";
    let mut body = Vec::new();
    for (k, v) in [("csrf", csrf.as_str()), ("folder", "")] {
        body.extend(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").as_bytes());
    }
    body.extend(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"Flyer A5.figcraft\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes());
    body.extend(&bytes);
    body.extend(format!("\r\n--{boundary}--\r\n").as_bytes());
    let r = Request::post("/files/import")
        .header(header::CONTENT_TYPE, format!("multipart/form-data; boundary={boundary}"))
        .header(header::ORIGIN, SITE)
        .header(header::COOKIE, &ada)
        .body(Body::from(body))
        .unwrap();
    let r = w.send(r).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER, "{}", text(r).await);
    let file = location(&r).trim_start_matches("/app/?file=").to_string();
    assert_eq!(w.f.db.file(&file).unwrap().unwrap().name, "Flyer A5");
    let html = text(w.get(&location(&r), Some(&ada)).await).await;
    let mut a = join(&link_here(&w, &meta(&html, "bidtech-join").unwrap()), "Ada");
    pump(&mut [&mut a], "Ada in", |s| live(s[0]));
    let d = a.doc().unwrap();
    assert!(d.pages.iter().any(|p| d.node(*p).is_some_and(|n| n.name == "Front")));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_editor_s_files_are_served_and_kept_by_browsers() {
    let w = web();
    let r = w.get("/app/figcraft-web-0123abcd_bg.wasm", None).await;
    assert_eq!(r.status(), StatusCode::OK);
    assert!(r.headers().get(header::CACHE_CONTROL).unwrap().to_str().unwrap().contains("immutable"));
    assert_eq!(w.get("/app/../portal.db", None).await.status(), StatusCode::NOT_FOUND);
    assert_eq!(w.get("/app/nothing.js", None).await.status(), StatusCode::NOT_FOUND);
}

/// The six-digit code in a password email.
fn code_in(mail: &bidtech_portal::mail::Mail) -> String {
    mail.text.split_whitespace().find(|w| w.len() == 6 && w.bytes().all(|b| b.is_ascii_digit())).expect("a code").to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_forgotten_password_is_reset_with_an_emailed_code_and_signs_in() {
    let outbox = Arc::new(bidtech_portal::mail::Kept::default());
    let w = web_with(&[], Some(outbox.clone()));
    let (old_cookie, _) = w.sign_in("ada@example.com").await;

    // Unknown and known emails get the same answer; only the account gets mail.
    let unknown = w.post("/forgot", None, &[("email", "nobody@example.com")]).await;
    let known = w.post("/forgot", None, &[("email", "Ada@Example.com")]).await;
    assert_eq!((unknown.status(), known.status()), (StatusCode::SEE_OTHER, StatusCode::SEE_OTHER));
    assert!(location(&known).starts_with("/forgot/code?email="));
    let sent = outbox.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to, "ada@example.com");
    let code = code_in(&sent[0]);

    // A wrong code doesn't; the right one sets the password and signs this browser in.
    let new = "a brand new long password";
    let wrong = if code == "000000" { "111111" } else { "000000" };
    let r = w.post("/forgot/code", None, &[("email", "ada@example.com"), ("code", wrong), ("password", new), ("repeat", new)]).await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    let r = w.post("/forgot/code", None, &[("email", "ada@example.com"), ("code", &code), ("password", new), ("repeat", new)]).await;
    assert_eq!((r.status(), location(&r).as_str()), (StatusCode::SEE_OTHER, "/"));
    let cookie = cookie_of(&r).expect("signed in");
    assert_eq!(w.get("/", Some(&cookie)).await.status(), StatusCode::OK);
    // Other sign-ins ended; the new password works, the old doesn't, and the code is used up.
    assert_ne!(w.get("/", Some(&old_cookie)).await.status(), StatusCode::OK);
    assert_eq!(w.post("/login", None, &[("email", "ada@example.com"), ("password", new)]).await.status(), StatusCode::SEE_OTHER);
    assert_eq!(w.post("/login", None, &[("email", "ada@example.com"), ("password", PASSWORD)]).await.status(), StatusCode::UNAUTHORIZED);
    let again = w.post("/forgot/code", None, &[("email", "ada@example.com"), ("code", &code), ("password", PASSWORD), ("repeat", PASSWORD)]).await;
    assert_eq!(again.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_password_code_stops_working_after_five_wrong_tries() {
    let outbox = Arc::new(bidtech_portal::mail::Kept::default());
    let w = web_with(&[], Some(outbox.clone()));
    w.post("/forgot", None, &[("email", "bo@example.com")]).await;
    let code = code_in(&outbox.sent()[0]);
    let wrong = if code == "000000" { "111111" } else { "000000" };
    let pw = "another long password";
    for _ in 0..5 {
        w.post("/forgot/code", None, &[("email", "bo@example.com"), ("code", wrong), ("password", pw), ("repeat", pw)]).await;
    }
    let r = w.post("/forgot/code", None, &[("email", "bo@example.com"), ("code", &code), ("password", pw), ("repeat", pw)]).await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED, "the right code, too late");
}
