//! Agents over MCP as Claude reaches them: OAuth discovery, registration, PKCE and refresh, then
//! `/mcp` with the person's access only, the command allowlist, live edits, and disconnecting.

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use axum::response::Response;
use base64::Engine as _;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::util::{join, live, pump};
use crate::web::{SITE, Web, location, text, web, web_through_relay, web_with};

const REDIRECT: &str = "http://localhost:4567/callback";
const VERIFIER: &str = "a-verifier-of-enough-length-0123456789abcdefghijk";

fn challenge(verifier: &str) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

async fn json_of(r: Response) -> Value {
    serde_json::from_str(&text(r).await).unwrap()
}

async fn post_json(w: &Web, uri: &str, body: &Value, token: Option<&str>, session: Option<&str>) -> Response {
    let mut r = Request::builder().method(Method::POST).uri(uri).header(header::CONTENT_TYPE, "application/json");
    if let Some(t) = token {
        r = r.header(header::AUTHORIZATION, format!("Bearer {t}"));
    }
    if let Some(s) = session {
        r = r.header("mcp-session-id", s);
    }
    w.send(r.body(Body::from(body.to_string())).unwrap()).await
}

async fn post_form(w: &Web, uri: &str, form: &[(&str, &str)]) -> Response {
    let body: String =
        form.iter().map(|(k, v)| format!("{}={}", bidtech_portal::web::encode(k), bidtech_portal::web::encode(v))).collect::<Vec<_>>().join("&");
    let r = Request::builder().method(Method::POST).uri(uri).header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
    w.send(r.body(Body::from(body)).unwrap()).await
}

async fn register(w: &Web) -> String {
    let r = post_json(w, "/oauth/register", &json!({"redirect_uris": [REDIRECT], "client_name": "Claude Code"}), None, None).await;
    assert_eq!(r.status(), StatusCode::CREATED);
    json_of(r).await["client_id"].as_str().unwrap().to_string()
}

fn authorize_query(client: &str, verifier: &str) -> String {
    format!(
        "/oauth/authorize?response_type=code&client_id={client}&redirect_uri={}&code_challenge={}&code_challenge_method=S256&state=xyz&resource={}",
        bidtech_portal::web::encode(REDIRECT),
        challenge(verifier),
        bidtech_portal::web::encode(&format!("{SITE}/mcp"))
    )
}

/// `email` signs in and lets `client` act for them: the authorization code.
async fn code_for(w: &Web, email: &str, client: &str, verifier: &str) -> String {
    let (cookie, csrf) = w.sign_in(email).await;
    let q = authorize_query(client, verifier);
    assert_eq!(w.get(&q, Some(&cookie)).await.status(), StatusCode::OK, "the consent page");
    let mut form: Vec<(String, String)> = url::form_urlencoded::parse(q.split_once('?').unwrap().1.as_bytes()).into_owned().collect();
    form.push(("csrf".into(), csrf));
    form.push(("decision".into(), "allow".into()));
    let pairs: Vec<(&str, &str)> = form.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let r = w.post("/oauth/authorize", Some(&cookie), &pairs).await;
    let to = location(&r);
    assert!(to.starts_with(REDIRECT) && to.contains("state=xyz"), "{to}");
    url::Url::parse(&to).unwrap().query_pairs().find(|(k, _)| k == "code").unwrap().1.to_string()
}

/// An access token for `email` through the whole flow.
async fn token_for(w: &Web, email: &str) -> String {
    let client = register(w).await;
    let code = code_for(w, email, &client, VERIFIER).await;
    let r = post_form(
        w,
        "/oauth/token",
        &[("grant_type", "authorization_code"), ("code", &code), ("client_id", &client), ("redirect_uri", REDIRECT), ("code_verifier", VERIFIER)],
    )
    .await;
    assert_eq!(r.status(), StatusCode::OK);
    json_of(r).await["access_token"].as_str().unwrap().to_string()
}

/// An MCP session: its id.
async fn initialize(w: &Web, token: &str) -> String {
    initialize_with(w, token, json!({})).await
}

/// An MCP session of a client that says it can do `capabilities`: its id.
async fn initialize_with(w: &Web, token: &str, capabilities: Value) -> String {
    let init = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": capabilities, "clientInfo": {"name": "Claude Code"}}});
    let r = post_json(w, "/mcp", &init, Some(token), None).await;
    assert_eq!(r.status(), StatusCode::OK);
    let id = r.headers().get("mcp-session-id").expect("a session id").to_str().unwrap().to_string();
    let v = json_of(r).await;
    assert!(v["result"]["instructions"].as_str().unwrap().contains("list_files"));
    let done = post_json(w, "/mcp", &json!({"jsonrpc": "2.0", "method": "notifications/initialized"}), Some(token), Some(&id)).await;
    assert_eq!(done.status(), StatusCode::ACCEPTED);
    id
}

/// Call tool `name`: its result (`isError` set when it failed).
async fn tool(w: &Web, token: &str, session: &str, name: &str, args: Value) -> Value {
    let r = post_json(
        w,
        "/mcp",
        &json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": {"name": name, "arguments": args}}),
        Some(token),
        Some(session),
    )
    .await;
    assert_eq!(r.status(), StatusCode::OK);
    json_of(r).await
}

fn failed(v: &Value) -> bool {
    v["result"]["isError"] == json!(true) || v.get("error").is_some()
}

fn payload(v: &Value) -> Value {
    serde_json::from_str(v["result"]["content"][0]["text"].as_str().unwrap_or("null")).unwrap_or(Value::Null)
}

#[tokio::test(flavor = "multi_thread")]
async fn oauth_discovery_registration_pkce_and_refresh() {
    let w = web();
    let prm = json_of(w.get("/.well-known/oauth-protected-resource/mcp", None).await).await;
    assert_eq!((prm["resource"].as_str(), prm["authorization_servers"][0].as_str()), (Some("https://figcraft.test/mcp"), Some(SITE)));
    let asm = json_of(w.get("/.well-known/oauth-authorization-server", None).await).await;
    assert_eq!(asm["code_challenge_methods_supported"], json!(["S256"]));
    assert_eq!(asm["registration_endpoint"], json!(format!("{SITE}/oauth/register")));

    // Redirects go over HTTPS or to this computer only.
    let bad = post_json(&w, "/oauth/register", &json!({"redirect_uris": ["http://evil.example/cb"]}), None, None).await;
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);
    let client = register(&w).await;

    // Signing in comes first; a redirect the client didn't register is never followed.
    let q = authorize_query(&client, VERIFIER);
    assert!(location(&w.get(&q, None).await).starts_with("/login?next="));
    let (cookie, _) = w.sign_in("ada@example.com").await;
    let elsewhere = q.replace(&bidtech_portal::web::encode(REDIRECT), &bidtech_portal::web::encode("https://evil.example/cb"));
    let r = w.get(&elsewhere, Some(&cookie)).await;
    assert_eq!((r.status(), location(&r)), (StatusCode::BAD_REQUEST, String::new()));

    // The code works once, for the verifier it was made for.
    let code = code_for(&w, "ada@example.com", &client, VERIFIER).await;
    let exchange = |code: String, verifier: &'static str| {
        let (w, client) = (&w, client.clone());
        async move {
            post_form(
                w,
                "/oauth/token",
                &[
                    ("grant_type", "authorization_code"),
                    ("code", &code),
                    ("client_id", &client),
                    ("redirect_uri", REDIRECT),
                    ("code_verifier", verifier),
                ],
            )
            .await
        }
    };
    let wrong = exchange(code.clone(), "another-verifier-of-enough-length-0123456789abcdef").await;
    assert_eq!(json_of(wrong).await["error"], "invalid_grant");
    let code = code_for(&w, "ada@example.com", &client, VERIFIER).await;
    let tokens = json_of(exchange(code.clone(), VERIFIER).await).await;
    assert!(tokens["access_token"].is_string() && tokens["refresh_token"].is_string());
    assert_eq!(json_of(exchange(code, VERIFIER).await).await["error"], "invalid_grant", "a used code");

    // A refresh token works once and brings new tokens.
    let refresh = tokens["refresh_token"].as_str().unwrap();
    let r = post_form(&w, "/oauth/token", &[("grant_type", "refresh_token"), ("refresh_token", refresh), ("client_id", &client)]).await;
    let renewed = json_of(r).await;
    assert!(renewed["access_token"].is_string());
    let again = post_form(&w, "/oauth/token", &[("grant_type", "refresh_token"), ("refresh_token", refresh), ("client_id", &client)]).await;
    assert_eq!(json_of(again).await["error"], "invalid_grant");
    initialize(&w, renewed["access_token"].as_str().unwrap()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn mcp_needs_a_token_and_an_agent_reaches_only_its_person_s_files() {
    let w = web();
    let init = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}});
    let r = post_json(&w, "/mcp", &init, None, None).await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    let challenge = r.headers().get(header::WWW_AUTHENTICATE).unwrap().to_str().unwrap().to_string();
    assert!(challenge.contains("resource_metadata=\"https://figcraft.test/.well-known/oauth-protected-resource/mcp\""), "{challenge}");
    assert_eq!(post_json(&w, "/mcp", &init, Some("made-up"), None).await.status(), StatusCode::UNAUTHORIZED);

    let cy = token_for(&w, "cy@example.com").await;
    let cs = initialize(&w, &cy).await;
    let tools = json_of(post_json(&w, "/mcp", &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}), Some(&cy), Some(&cs)).await).await;
    let names: Vec<&str> = tools["result"]["tools"].as_array().unwrap().iter().filter_map(|t| t["name"].as_str()).collect();
    assert!(names.contains(&"open_file") && names.contains(&"list_files") && names.contains(&"run_command"));
    for gone in ["save_file", "pointer", "key", "type_text", "agent_folders"] {
        assert!(!names.contains(&gone), "{gone} isn't offered");
    }
    // Cy has no access to Ada's Poster: not listed, not opened.
    let listed = payload(&tool(&w, &cy, &cs, "list_files", json!({})).await);
    assert!(!listed.to_string().contains(&w.f.file));
    assert!(failed(&tool(&w, &cy, &cs, "open_file", json!({"file": w.f.file})).await));
    assert!(failed(&tool(&w, &cy, &cs, "run_command", json!({"command": "shape.rectangle", "params": {}})).await), "nothing open");

    // Another person's token doesn't reach Cy's session.
    let ada = token_for(&w, "ada@example.com").await;
    let r = post_json(&w, "/mcp", &json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list"}), Some(&ada), Some(&cs)).await;
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
    let s = initialize(&w, &ada).await;
    let listed = payload(&tool(&w, &ada, &s, "list_files", json!({})).await);
    assert!(listed.to_string().contains(&w.f.file), "{listed}");
    let opened = tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await;
    assert_eq!(payload(&opened)["access"], "owner", "{opened}");
}

#[tokio::test(flavor = "multi_thread")]
async fn forbidden_commands_fail_also_inside_a_batch() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let before = payload(&tool(&w, &ada, &s, "inspect_document", json!({})).await).to_string();
    for (cmd, params) in [("file.save", json!({"path": "/tmp/x.figcraft"})), ("pref.userName", json!({"name": "x"})), ("collab.leave", json!({}))] {
        assert!(failed(&tool(&w, &ada, &s, "run_command", json!({"command": cmd, "params": params})).await), "{cmd}");
    }
    let hidden = json!({"commands": [
        {"command": "shape.rectangle", "params": {"x": 0, "y": 0, "width": 10, "height": 10}},
        {"command": "command.batch", "params": {"commands": [{"command": "collab.leave"}]}},
    ]});
    assert!(failed(&tool(&w, &ada, &s, "batch", hidden).await), "a forbidden step anywhere fails the batch");
    let r = post_json(
        &w,
        "/mcp",
        &json!({"jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": {"name": "save_file", "arguments": {"path": "/tmp/x"}}}),
        Some(&ada),
        Some(&s),
    )
    .await;
    assert!(json_of(r).await.get("error").is_some(), "tools that aren't offered are refused");
    let after = payload(&tool(&w, &ada, &s, "inspect_document", json!({})).await).to_string();
    assert_eq!(before, after, "nothing changed: the batch's first step didn't run either");
    // A design command works.
    assert!(!failed(
        &tool(&w, &ada, &s, "run_command", json!({"command": "shape.rectangle", "params": {"x": 0, "y": 0, "width": 10, "height": 10}})).await
    ));
    // Offered tools that can write files don't write on the server: the portal gives agents no roots.
    let out = tempfile::tempdir().unwrap();
    let png = out.path().join("x.png");
    let png = png.to_str().unwrap();
    assert!(failed(&tool(&w, &ada, &s, "export", json!({"path": png})).await));
    assert!(failed(&tool(&w, &ada, &s, "run_command", json!({"command": "file.export", "params": {"path": png}})).await));
    assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 0, "nothing written");
    // Without a path the export comes back in the reply.
    let svg = tool(&w, &ada, &s, "export", json!({"format": "svg"})).await;
    assert!(!failed(&svg), "{svg}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_s_edits_show_live_and_disconnecting_it_stops_it() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    let mut a = join(&w.f.link(&w.f.file, &w.f.ticket(w.f.owner)), "Ada");
    pump(&mut [&mut a], "Ada in", |s| live(s[0]));
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    pump(&mut [&mut a], "the agent in Ada's file", |s| s[0].live().peers.values().any(|p| p.name == "Claude Code (Ada)"));

    let made = tool(&w, &ada, &s, "run_command", json!({"command": "shape.rectangle", "params": {"x": 5, "y": 5, "width": 30, "height": 30}})).await;
    assert!(!failed(&made), "{made}");
    let id = payload(&made)["id"].as_u64().unwrap();
    pump(&mut [&mut a], "the rectangle at Ada", |s| s[0].doc().unwrap().contains(figcraft_collab::NodeId(id)));

    // Disconnecting the app: its token stops working and it leaves the file.
    let (cookie, csrf) = w.sign_in("ada@example.com").await;
    assert!(text(w.get("/account/apps", Some(&cookie)).await).await.contains("Claude Code"));
    let grant = w.f.db.grants_of(w.f.owner).unwrap()[0].id;
    let r = w.post(&format!("/account/apps/{grant}"), Some(&cookie), &[("csrf", &csrf)]).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    pump(&mut [&mut a], "the agent gone", |s| !s[0].live().peers.values().any(|p| p.name == "Claude Code (Ada)"));
    let r = post_json(&w, "/mcp", &json!({"jsonrpc": "2.0", "id": 4, "method": "tools/list"}), Some(&ada), Some(&s)).await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
}

/// The data of the one event a streamed answer carries.
async fn streamed(r: Response) -> Value {
    let ct = r.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    assert!(ct.starts_with("text/event-stream"), "{ct}");
    let body = text(r).await;
    let data = body.lines().find_map(|l| l.strip_prefix("data:")).unwrap_or_else(|| panic!("no event in {body:?}"));
    serde_json::from_str(data.trim()).unwrap()
}

/// How many layers are named `name`.
async fn named(w: &Web, token: &str, session: &str, name: &str) -> u64 {
    let found = tool(w, token, session, "run_command", json!({"command": "node.find", "params": {"name": name}})).await;
    payload(&found)["total"].as_u64().unwrap_or_else(|| panic!("{found}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn agents_name_the_file_by_its_portal_id_retry_safely_and_hear_when_it_is_saved() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;

    // Reading tools say they only read (clients like Codex ask before the others); tools that change
    // the design take an opId.
    let tools = json_of(post_json(&w, "/mcp", &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}), Some(&ada), Some(&s)).await).await;
    let find = |n: &str| tools["result"]["tools"].as_array().unwrap().iter().find(|t| t["name"] == n).cloned().unwrap();
    assert_eq!(find("list_files")["annotations"]["readOnlyHint"], json!(true));
    assert_eq!(find("create_file")["annotations"]["readOnlyHint"], json!(false));
    assert!(find("batch")["inputSchema"]["properties"]["opId"].is_object());

    let opened = payload(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await);
    let link = opened["document"].as_str().unwrap().to_string();
    assert!(link.ends_with(&w.f.file), "{link}");
    for d in [json!(w.f.file), json!(link)] {
        let r = tool(&w, &ada, &s, "inspect_document", json!({"document": d})).await;
        assert!(!failed(&r), "{d}: {r}");
    }
    assert!(failed(&tool(&w, &ada, &s, "inspect_document", json!({"document": "c305214df094ee46"})).await), "another file");
    // Opened again, the same portal id still works (the engine's own id changes).
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    assert!(!failed(&tool(&w, &ada, &s, "inspect_document", json!({"document": link})).await));

    // A change says it reached the server; the same opId twice runs once.
    let once = json!({"opId": "make-once", "commands": [{"command": "node.create", "params": {"type": "rectangle", "name": "Once", "x": 0, "y": 0, "width": 10, "height": 10}}]});
    let first = tool(&w, &ada, &s, "batch", once.clone()).await;
    assert!(!failed(&first), "{first}");
    assert_eq!(saved_of(&first), Some(json!(true)), "{first}");
    let again = tool(&w, &ada, &s, "batch", once).await;
    assert_eq!(again["result"], first["result"], "the kept answer");
    assert_eq!(named(&w, &ada, &s, "Once").await, 1, "ran once");

    // Clients that take server-sent events get the answer as one.
    let call = json!({"jsonrpc": "2.0", "id": 11, "method": "tools/call", "params": {"name": "inspect_document", "arguments": {}}});
    let r = w
        .send(
            Request::builder()
                .method(Method::POST)
                .uri("/mcp")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::ACCEPT, "application/json, text/event-stream")
                .header(header::AUTHORIZATION, format!("Bearer {ada}"))
                .header("mcp-session-id", &s)
                .body(Body::from(call.to_string()))
                .unwrap(),
        )
        .await;
    assert_eq!(r.status(), StatusCode::OK);
    let v = streamed(r).await;
    assert_eq!(v["id"], json!(11));
    assert!(!failed(&v), "{v}");
}

#[tokio::test(flavor = "multi_thread")]
async fn people_in_the_file_see_the_agent_s_cursor_on_what_it_made_and_svg_becomes_layers() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    let mut a = join(&w.f.link(&w.f.file, &w.f.ticket(w.f.owner)), "Ada");
    pump(&mut [&mut a], "Ada in", |s| live(s[0]));
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let agent = |s: &figcraft_engine::Session| s.live().peers.values().find(|p| p.name == "Claude Code (Ada)").map(|p| p.client_id);
    pump(&mut [&mut a], "the agent in", |s| agent(s[0]).is_some());

    let made = tool(
        &w,
        &ada,
        &s,
        "batch",
        json!({"commands": [{"command": "node.create", "params": {"type": "rectangle", "name": "Hero card", "x": 1000, "y": 2000, "width": 200, "height": 100}}]}),
    )
    .await;
    assert!(!failed(&made), "{made}");
    // The cursor goes to the middle of the new layer, saying what the agent did there.
    pump(&mut [&mut a], "the agent's cursor on the card", |s| {
        let id = agent(s[0]).unwrap();
        let at = s[0].live().presence.get(&id).and_then(|p| p.cursor);
        let said = s[0].live().chats.get(&id).cloned().unwrap_or_default();
        at.is_some_and(|(_, x, y)| (x - 1100.0).abs() < 1.0 && (y - 2050.0).abs() < 1.0) && said.contains("Hero card")
    });

    let svg =
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20" viewBox="0 0 40 20"><rect width="40" height="20" fill="#0d99ff"/></svg>"##;
    let placed = tool(&w, &ada, &s, "place_svg", json!({"svg": svg, "x": 300, "y": 400, "width": 120, "name": "Logo"})).await;
    assert!(!failed(&placed), "{placed}");
    let p = payload(&placed);
    assert!((p["width"].as_f64().unwrap() - 120.0).abs() < 0.5 && (p["height"].as_f64().unwrap() - 60.0).abs() < 0.5, "scaled in proportion: {p}");
    assert_eq!((p["x"].as_f64(), p["y"].as_f64()), (Some(300.0), Some(400.0)));
    assert_eq!(named(&w, &ada, &s, "Logo").await, 1);
    assert!(failed(&tool(&w, &ada, &s, "place_svg", json!({"svg": "not svg"})).await));
}

/// A plain PNG of `w` × `h` pixels.
fn png(w: u32, h: u32) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(w, h, image::Rgb([20, 120, 220])).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

async fn put(w: &Web, uri: &str, body: Vec<u8>) -> Response {
    w.send(Request::put(uri).header(header::CONTENT_TYPE, "image/png").body(Body::from(body)).unwrap()).await
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_uploads_a_picture_by_a_one_time_link_and_places_it() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    assert_eq!(payload(&tool(&w, &ada, &s, "list_assets", json!({})).await)["assets"], json!([]));

    let link = payload(&tool(&w, &ada, &s, "create_upload", json!({"name": "Logo"})).await);
    let path = link["url"].as_str().unwrap().strip_prefix(SITE).unwrap().to_string();
    assert!(path.starts_with("/u/"), "{link}");
    // A person can open it to pick the file; a shell sends the bytes, once.
    let form = w.get(&path, None).await;
    assert_eq!(form.status(), StatusCode::OK);
    assert!(text(form).await.contains("type=\"file\""));
    let r = put(&w, &path, png(300, 150)).await;
    assert_eq!(r.status(), StatusCode::OK);
    let asset = json_of(r).await["asset"].as_str().unwrap().to_string();
    assert_eq!(put(&w, &path, png(10, 10)).await.status(), StatusCode::GONE, "a link works once");
    assert_eq!(w.get(&path, None).await.status(), StatusCode::GONE);
    // A link past its time doesn't work.
    w.f.db.add_upload_link(&bidtech_portal::secret::hash("old-link"), w.f.owner, None, "", "picture", 1).unwrap();
    assert_eq!(put(&w, "/u/old-link", png(10, 10)).await.status(), StatusCode::GONE);

    let listed = payload(&tool(&w, &ada, &s, "list_assets", json!({})).await);
    assert_eq!(listed["assets"][0]["id"], json!(asset));
    assert_eq!(listed["assets"][0]["name"], json!("Logo"));

    let placed = tool(&w, &ada, &s, "place_asset", json!({"asset": asset, "x": 10, "y": 20, "width": 150})).await;
    assert!(!failed(&placed), "{placed}");
    let p = payload(&placed);
    assert!((p["height"].as_f64().unwrap() - 75.0).abs() < 0.5, "kept in proportion: {p}");
    assert_eq!(named(&w, &ada, &s, "Logo").await, 1);
    assert!(failed(&tool(&w, &ada, &s, "place_asset", json!({"asset": "0000000000000000"})).await));

    // Addresses inside the server's own network are never fetched.
    for url in ["https://127.0.0.1/a.png", "https://10.0.0.8/a.png", "http://example.com/a.png"] {
        let r = tool(&w, &ada, &s, "place_image_url", json!({"url": url})).await;
        assert!(failed(&r), "{url}: {r}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_uploads_a_video_by_a_one_time_link_places_it_and_edits_it() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let link = payload(&tool(&w, &ada, &s, "create_upload", json!({"name": "Clip"})).await);
    let path = link["url"].as_str().unwrap().strip_prefix(SITE).unwrap().to_string();
    let form = text(w.get(&path, None).await).await;
    assert!(form.contains("video/mp4"), "the link's page offers videos too");
    let clip = figcraft_format::video::test_clip(&[30, 120, 220]).unwrap();
    let r = put(&w, &path, clip).await;
    assert_eq!(r.status(), StatusCode::OK);
    let asset = json_of(r).await["asset"].as_str().unwrap().to_string();
    let listed = payload(&tool(&w, &ada, &s, "list_assets", json!({})).await);
    assert!(listed["assets"][0]["mime"].as_str().unwrap().starts_with("video/"), "{listed}");
    // Bytes that only start like a movie are refused saying why.
    let link = payload(&tool(&w, &ada, &s, "create_upload", json!({})).await);
    let junk = link["url"].as_str().unwrap().strip_prefix(SITE).unwrap().to_string();
    let mut fake = b"   ftypisom".to_vec();
    fake.resize(4096, 7);
    assert_ne!(put(&w, &junk, fake).await.status(), StatusCode::OK);

    let placed = tool(&w, &ada, &s, "place_asset", json!({"asset": asset, "x": 0, "y": 0, "width": 64})).await;
    assert!(!failed(&placed), "{placed}");
    let id = payload(&placed)["id"].as_u64().unwrap();
    let before = payload(&tool(&w, &ada, &s, "edit_video", json!({"id": id, "x": 100, "y": 40})).await);
    let b = &before["bounds"];
    let centre = (b["x"].as_f64().unwrap() + b["width"].as_f64().unwrap() / 2.0, b["y"].as_f64().unwrap() + b["height"].as_f64().unwrap() / 2.0);

    let done = tool(
        &w,
        &ada,
        &s,
        "edit_video",
        json!({"id": id, "scale": 2, "rotation": 30, "opacity": 0.5, "mode": "fit", "autoplay": false, "loop": false}),
    )
    .await;
    assert!(!failed(&done), "{done}");
    let after = payload(&done);
    let a = &after["bounds"];
    assert!(a["width"].as_f64().unwrap() > b["width"].as_f64().unwrap() * 1.5, "larger: {before} → {after}");
    let moved = (
        a["x"].as_f64().unwrap() + a["width"].as_f64().unwrap() / 2.0 - centre.0,
        a["y"].as_f64().unwrap() + a["height"].as_f64().unwrap() / 2.0 - centre.1,
    );
    assert!(moved.0.abs() < 0.5 && moved.1.abs() < 0.5, "scaled and turned about its centre: {before} → {after}");
    assert_eq!(after["playback"]["autoplay"], json!(false), "{after}");
    assert_eq!(after["playback"]["loop"], json!(false), "{after}");
    let node = payload(&tool(&w, &ada, &s, "get_node", json!({"id": id, "fields": ["fills"]})).await).to_string();
    assert!(node.contains("\"fit\""), "the video fits its layer now: {node}");

    // One undo step takes the whole edit back.
    assert!(!failed(&tool(&w, &ada, &s, "undo", json!({})).await));
    let back = payload(&tool(&w, &ada, &s, "edit_video", json!({"id": id, "name": "Clip"})).await);
    assert_eq!(back["bounds"], before["bounds"], "{back}");

    // A layer without a video is refused.
    let rect = json!({"command": "node.create", "params": {"type": "rectangle", "name": "Plain", "width": 10, "height": 10}});
    assert!(!failed(&tool(&w, &ada, &s, "batch", json!({"commands": [rect]})).await));
    let plain = payload(&tool(&w, &ada, &s, "find_nodes", json!({"name": "Plain"})).await)["layers"][0]["id"].as_u64().unwrap();
    assert!(failed(&tool(&w, &ada, &s, "edit_video", json!({"id": plain, "x": 5})).await));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_export_link_downloads_for_its_person_only_while_they_may_open_the_file() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let card = json!({"command": "node.create", "params": {"type": "rectangle", "name": "Card", "width": 40, "height": 30}});
    assert!(!failed(&tool(&w, &ada, &s, "batch", json!({"commands": [card]})).await));
    let made = tool(&w, &ada, &s, "export_link", json!({"format": "png"})).await;
    assert!(!failed(&made), "{made}");
    let path = payload(&made)["url"].as_str().unwrap().strip_prefix(SITE).unwrap().to_string();
    assert!(path.starts_with("/x/"));

    let (ada_web, _) = w.sign_in("ada@example.com").await;
    let (bo_web, _) = w.sign_in("bo@example.com").await;
    let r = w.get(&path, Some(&ada_web)).await;
    assert_eq!(r.status(), StatusCode::OK);
    assert!(r.headers()[header::CONTENT_DISPOSITION].to_str().unwrap().starts_with("attachment"));
    let bytes = axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap();
    assert!(image::load_from_memory(&bytes).is_ok());
    assert_eq!(w.get(&path, Some(&bo_web)).await.status(), StatusCode::NOT_FOUND, "only for its person");
    assert_ne!(w.get(&path, None).await.status(), StatusCode::OK, "only signed in");
    // Once Ada can't open the file (here: it is in the trash), the link stops working too.
    w.f.db.set_file_trashed(&w.f.file, true).unwrap();
    assert_eq!(w.get(&path, Some(&ada_web)).await.status(), StatusCode::NOT_FOUND);
}

#[tokio::test(flavor = "multi_thread")]
async fn only_an_administrator_s_agent_adds_fonts_and_only_with_the_licence_confirmed() {
    let w = web();
    let font =
        base64::engine::general_purpose::STANDARD.encode(figcraft_text::CRAFT_FONTS.first().expect("build the tests with CRAFT_FONTS_DIR").bytes);
    let bo = token_for(&w, "bo@example.com").await;
    let s = initialize(&w, &bo).await;
    let r = tool(&w, &bo, &s, "install_font", json!({"data": font, "licenceConfirmed": true})).await;
    assert!(failed(&r), "not an administrator: {r}");

    w.f.db.set_user_flags(w.f.owner, true, false).unwrap();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(failed(&tool(&w, &ada, &s, "install_font", json!({"data": font, "licenceConfirmed": false})).await));
    assert!(w.f.db.fonts().unwrap().is_empty());
    let r = tool(&w, &ada, &s, "install_font", json!({"data": font, "licenceConfirmed": true, "fileName": "Brand.ttf"})).await;
    assert!(!failed(&r), "{r}");
    assert_eq!(w.f.db.fonts().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_snapshot_brings_the_design_back_for_everyone_and_outlives_the_session() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let rect = |name: &str| json!({"commands": [{"command": "node.create", "params": {"type": "rectangle", "name": name, "x": 5, "y": 5, "width": 10, "height": 20}}]});
    assert!(!failed(&tool(&w, &ada, &s, "batch", rect("Kept")).await));
    let saved = tool(&w, &ada, &s, "snapshot_save", json!({"label": "Only Kept"})).await;
    assert!(!failed(&saved), "{saved}");
    let id = payload(&saved)["id"].as_str().unwrap().to_string();
    assert!(!failed(&tool(&w, &ada, &s, "batch", rect("Later")).await));

    // find_nodes describes what it finds.
    let found = payload(&tool(&w, &ada, &s, "find_nodes", json!({"name": "Kept"})).await);
    assert_eq!(found["total"], json!(1), "{found}");
    assert!(found["layers"][0]["bounds"]["height"].as_f64().unwrap() > found["layers"][0]["bounds"]["width"].as_f64().unwrap(), "{found}");

    let r = tool(&w, &ada, &s, "snapshot_restore", json!({"id": id})).await;
    assert!(!failed(&r), "{r}");
    assert_eq!(named(&w, &ada, &s, "Later").await, 0, "restored");
    assert_eq!(named(&w, &ada, &s, "Kept").await, 1);
    // One undo step back.
    assert!(!failed(&tool(&w, &ada, &s, "undo", json!({})).await));
    assert_eq!(named(&w, &ada, &s, "Later").await, 1, "undone");
    assert!(!failed(&tool(&w, &ada, &s, "redo", json!({})).await));

    // Another session sees the restored design, and both snapshots (the one restored, and the design
    // as it was before) are still there.
    let s2 = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s2, "open_file", json!({"file": w.f.file})).await));
    assert_eq!(named(&w, &ada, &s2, "Later").await, 0, "on the server");
    let list = payload(&tool(&w, &ada, &s2, "snapshot_list", json!({})).await);
    assert_eq!(list["snapshots"].as_array().unwrap().len(), 2, "{list}");
    assert!(failed(&tool(&w, &ada, &s2, "snapshot_restore", json!({"id": "0123456789abcdef"})).await), "not this file's");
}

#[tokio::test(flavor = "multi_thread")]
async fn compare_reference_finds_what_changed_since_the_reference_was_taken() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let made = tool(
        &w,
        &ada,
        &s,
        "batch",
        json!({"commands": [
            {"command": "node.create", "as": "card", "params": {"type": "frame", "name": "Card", "x": 0, "y": 0, "width": 200, "height": 120, "props": {"fill": "#FFFFFF"}}},
            {"command": "node.create", "as": "badge", "params": {"type": "rectangle", "name": "Badge", "parent": {"$ref": "card"}, "x": 20, "y": 20, "width": 80, "height": 40, "props": {"fill": "#1E40AF"}}},
        ]}),
    )
    .await;
    assert!(!failed(&made), "{made}");
    let card = payload(&tool(&w, &ada, &s, "find_nodes", json!({"name": "Card"})).await)["layers"][0]["id"].as_u64().unwrap();
    let badge = payload(&tool(&w, &ada, &s, "find_nodes", json!({"name": "Badge"})).await)["layers"][0]["id"].as_u64().unwrap();
    let shot = payload(&tool(&w, &ada, &s, "run_command", json!({"command": "file.export", "params": {"ids": [card], "format": "png"}})).await);
    let data = shot["data"].as_str().unwrap().to_string();

    let same = payload(&tool(&w, &ada, &s, "compare_reference", json!({"id": card, "data": data})).await);
    let recolour = json!({"command": "node.set", "params": {"ids": [badge], "props": {"fills": ["#DC2626"]}}});
    assert!(!failed(&tool(&w, &ada, &s, "run_command", recolour).await));
    let changed = payload(&tool(&w, &ada, &s, "compare_reference", json!({"id": card, "data": data})).await);
    assert!(changed["changedPercent"].as_f64().unwrap() > same["changedPercent"].as_f64().unwrap(), "{same} / {changed}");
    assert!(changed["differences"].as_array().unwrap().iter().any(|d| d["id"] == json!(badge)), "{changed}");
    assert!(failed(&tool(&w, &ada, &s, "compare_reference", json!({"id": card})).await), "no picture");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_render_runs_in_the_background_while_the_agent_works_on() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let card = json!({"commands": [{"command": "node.create", "params": {"type": "rectangle", "name": "Card", "width": 300, "height": 200, "props": {"fill": "#1E40AF"}}}]});
    assert!(!failed(&tool(&w, &ada, &s, "batch", card).await));

    let started = tool(&w, &ada, &s, "render_start", json!({"kind": "screenshot", "args": {"maxSize": 4000}})).await;
    assert!(!failed(&started), "{started}");
    let job = payload(&started)["job"].as_str().unwrap().to_string();
    let link =
        payload(&tool(&w, &ada, &s, "render_start", json!({"kind": "export", "args": {"format": "pdf"}})).await)["job"].as_str().unwrap().to_string();
    // The agent goes on meanwhile.
    assert!(!failed(&tool(&w, &ada, &s, "find_nodes", json!({"name": "Card"})).await));

    let shot = tool(&w, &ada, &s, "render_result", json!({"job": job, "wait": 25})).await;
    let image = shot["result"]["content"].as_array().unwrap().iter().find(|c| c["type"] == "image").unwrap_or_else(|| panic!("{shot}")).clone();
    use base64::Engine as _;
    let png = image::load_from_memory(&base64::engine::general_purpose::STANDARD.decode(image["data"].as_str().unwrap()).unwrap()).unwrap();
    assert!(png.width().max(png.height()) <= 1400, "capped like screenshot");
    let pdf = payload(&tool(&w, &ada, &s, "render_result", json!({"job": link, "wait": 25})).await);
    assert!(pdf["url"].as_str().unwrap().contains("/x/"), "{pdf}");
    assert!(failed(&tool(&w, &ada, &s, "render_result", json!({"job": "nope"})).await));
}

#[tokio::test(flavor = "multi_thread")]
async fn measured_text_wraps_at_a_width() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    let family = figcraft_text::CRAFT_FONTS.first().expect("build the tests with CRAFT_FONTS_DIR").family;
    let text = "Design files live on the portal and agents edit them live with everyone else";
    let free = payload(&tool(&w, &ada, &s, "measure_text", json!({"text": text, "fontFamily": family, "fontSize": 16})).await);
    let narrow = payload(&tool(&w, &ada, &s, "measure_text", json!({"text": text, "fontFamily": family, "fontSize": 16, "width": 120})).await);
    assert_eq!(free["fontFound"], json!(true), "{free}");
    assert!(narrow["lines"].as_f64().unwrap() > free["lines"].as_f64().unwrap(), "{free} / {narrow}");
    assert!(narrow["height"].as_f64().unwrap() > free["height"].as_f64().unwrap());
    assert!(free["width"].as_f64().unwrap() > 120.0);
    let bigger = payload(&tool(&w, &ada, &s, "measure_text", json!({"text": text, "fontFamily": family, "fontSize": 32})).await);
    assert!(bigger["width"].as_f64().unwrap() > free["width"].as_f64().unwrap());
    let missing = payload(&tool(&w, &ada, &s, "measure_text", json!({"text": "x", "fontFamily": "No Such Family Here", "fontSize": 16})).await);
    assert_eq!(missing["fontFound"], json!(false), "{missing}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_snapshot_becomes_frames_text_and_pictures_in_one_undo_step() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    let script = payload(&tool(&w, &ada, &s, "dom_snapshot_script", json!({})).await);
    assert!(script["script"].as_str().unwrap().contains("getComputedStyle"));
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));

    let photo = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png(64, 32)));
    let family = figcraft_text::CRAFT_FONTS.first().unwrap().family;
    let text = |t: &str, x: f64, y: f64, w: f64, size: f64| {
        json!({"tag": "#text", "text": t, "box": {"x": x, "y": y, "w": w, "h": size * 1.2},
               "style": {"family": format!("\"Brand Sans\", {family}, sans-serif"), "size": size, "weight": 700, "style": "normal", "lineHeight": "normal", "letterSpacing": "normal", "align": "left", "transform": "none", "decoration": "none", "color": "rgb(255, 255, 255)"}})
    };
    let plain = json!({"background": "rgba(0, 0, 0, 0)", "backgroundImage": "none", "opacity": 1, "radius": [0, 0, 0, 0], "border": {"width": 0, "color": "rgb(0, 0, 0)"}, "shadow": "none", "overflow": "visible", "objectFit": "fill"});
    let mut header = plain.clone();
    header["background"] = json!("rgb(30, 64, 175)");
    header["radius"] = json!([8, 8, 8, 8]);
    header["shadow"] = json!("rgba(0, 0, 0, 0.1) 0px 4px 6px -1px");
    let snapshot = json!({
        "version": 1, "url": "https://example.com/", "title": "Example", "viewport": {"width": 800, "height": 600}, "page": {"width": 800, "height": 600},
        "root": {"tag": "body", "name": "body", "box": {"x": 0, "y": 0, "w": 800, "h": 600}, "style": plain, "children": [
            {"tag": "header", "name": "header.top", "box": {"x": 20, "y": 30, "w": 760, "h": 80}, "style": header, "children": [text("Hello there", 40.0, 50.0, 200.0, 24.0)]},
            // Nothing of its own to draw: its one child goes straight into the page.
            {"tag": "div", "name": "div.wrap", "box": {"x": 20, "y": 140, "w": 760, "h": 100}, "style": plain, "children": [
                {"tag": "img", "name": "img.photo", "box": {"x": 20, "y": 140, "w": 128, "h": 64}, "style": plain, "img": photo, "children": []},
            ]},
        ]},
    });
    let r = tool(&w, &ada, &s, "import_dom", json!({"snapshot": snapshot.to_string(), "x": 1000, "y": 0})).await;
    assert!(!failed(&r), "{r}");
    let done = payload(&r);
    assert_eq!(done["pictures"]["placed"], json!(1), "{done}");

    let one = |found: Value| found["layers"][0].clone();
    let header = one(payload(&tool(&w, &ada, &s, "find_nodes", json!({"name": "header.top"})).await));
    assert_eq!(header["bounds"], json!({"x": 1020.0, "y": 30.0, "width": 760.0, "height": 80.0}), "{header}");
    let title = one(payload(&tool(&w, &ada, &s, "find_nodes", json!({"text": "Hello there"})).await));
    assert_eq!(title["type"], "TEXT");
    let (tb, hb) = (&title["bounds"], &header["bounds"]);
    assert!(
        tb["x"].as_f64().unwrap() > hb["x"].as_f64().unwrap() && tb["y"].as_f64().unwrap() > hb["y"].as_f64().unwrap(),
        "inside the header: {title}"
    );
    let got = payload(&tool(&w, &ada, &s, "get_node", json!({"id": title["id"], "fields": ["fontFamily", "fontSize"]})).await);
    assert!(got.to_string().contains(family), "the family the server has: {got}");
    assert_eq!(
        payload(&tool(&w, &ada, &s, "find_nodes", json!({"name": "div.wrap"})).await)["total"],
        json!(0),
        "a box that draws nothing isn't a layer"
    );
    let photo = one(payload(&tool(&w, &ada, &s, "find_nodes", json!({"name": "img.photo"})).await));
    assert_eq!(photo["bounds"]["width"], json!(128.0));

    // One undo step takes it all away.
    assert!(!failed(&tool(&w, &ada, &s, "undo", json!({})).await));
    assert_eq!(payload(&tool(&w, &ada, &s, "find_nodes", json!({"name": "Example"})).await)["total"], json!(0));
    // A page address alone can't be imported.
    assert!(failed(&tool(&w, &ada, &s, "import_dom", json!({"snapshot": "https://example.com/"})).await));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_cut_off_from_its_file_is_joined_again_by_its_next_call() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let make =
        |name: &'static str| json!({"commands": [{"command": "node.create", "params": {"type": "frame", "name": name, "width": 10, "height": 10}}]});
    assert!(!failed(&tool(&w, &ada, &s, "batch", make("Before")).await));
    // The connection ends for good (its ticket can't bring it back).
    w.cut_off(&w.f.file);
    // Once the portal sees the connection has gone (how soon depends on the machine), a call
    // joins again by itself and says so; no open_file needed.
    let mut rejoined = false;
    for _ in 0..100 {
        let r = tool(&w, &ada, &s, "find_nodes", json!({"name": "Before"})).await;
        assert!(!failed(&r), "{r}");
        if r.to_string().contains("rejoined") {
            rejoined = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(rejoined, "a call said it joined again");
    let r = tool(&w, &ada, &s, "batch", make("After")).await;
    assert!(!failed(&r), "{r}");
    let found = payload(&tool(&w, &ada, &s, "find_nodes", json!({"name": "After"})).await);
    assert_eq!(found["total"], json!(1), "{found}");
    // What was there before is still there: the file, not a fresh one.
    assert_eq!(payload(&tool(&w, &ada, &s, "find_nodes", json!({"name": "Before"})).await)["total"], json!(1));
}

/// Where an answer says the agent's changes stand (its `saved` block), if it says.
fn saved_of(v: &Value) -> Option<Value> {
    v["result"]["content"]
        .as_array()?
        .iter()
        .filter_map(|c| serde_json::from_str::<Value>(c["text"].as_str()?).ok())
        .find_map(|b| b.get("saved").cloned())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slow_server_doesnt_hold_up_the_next_call_and_the_changes_arrive_in_order() {
    let (w, relay) = web_through_relay();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let make = |name: &str| json!({"commands": [{"command": "node.create", "params": {"type": "frame", "name": name, "width": 10, "height": 10}}]});
    // The server stops hearing from the agent: A and B are answered without waiting for it.
    relay.hold(true);
    let t = std::time::Instant::now();
    let a = tool(&w, &ada, &s, "batch", make("Change A")).await;
    let b = tool(&w, &ada, &s, "batch", make("Change B")).await;
    let waited = t.elapsed();
    assert!(!failed(&a) && !failed(&b), "{a} {b}");
    assert_eq!(saved_of(&a), Some(json!("pending")), "{a}");
    assert_eq!(saved_of(&b), Some(json!("pending")), "{b}");
    assert!(waited < std::time::Duration::from_secs(5), "two answers in {waited:?}: neither waited for the server");
    // The server hears again: a later answer, even of a tool that only reads, says they are saved.
    relay.hold(false);
    let mut later = Value::Null;
    for _ in 0..100 {
        later = tool(&w, &ada, &s, "find_nodes", json!({"name": "Change"})).await;
        if saved_of(&later) == Some(json!(true)) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(saved_of(&later), Some(json!(true)), "{later}");
    // Someone opening the file has both, A before B.
    let s2 = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s2, "open_file", json!({"file": w.f.file})).await));
    let found = payload(&tool(&w, &ada, &s2, "find_nodes", json!({"name": "Change"})).await);
    let names: Vec<&str> = found["layers"].as_array().unwrap().iter().filter_map(|l| l["name"].as_str()).collect();
    assert_eq!(names, ["Change A", "Change B"], "{found}");
}

#[tokio::test(flavor = "multi_thread")]
async fn changes_lost_with_a_connection_are_reported_as_failed() {
    let (w, relay) = web_through_relay();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    relay.hold(true);
    let a = tool(
        &w,
        &ada,
        &s,
        "batch",
        json!({"commands": [{"command": "node.create", "params": {"type": "frame", "name": "Never arrives", "width": 10, "height": 10}}]}),
    )
    .await;
    assert_eq!(saved_of(&a), Some(json!("pending")), "{a}");
    // The connection ends for good before the server had it.
    w.cut_off(&w.f.file);
    relay.hold(false);
    // Later answers say it is still on its way until the portal sees the connection has gone
    // (how soon depends on the machine), then that it was lost; never that it was saved.
    let mut next = Value::Null;
    for _ in 0..200 {
        next = tool(&w, &ada, &s, "find_nodes", json!({"name": "Never arrives"})).await;
        let saved = saved_of(&next);
        assert_ne!(saved, Some(json!(true)), "it never reached the server: {next}");
        if saved == Some(json!("failed")) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(saved_of(&next), Some(json!("failed")), "an answer says so: {next}");
    assert!(next.to_string().contains("redo"), "and what to do: {next}");
}

/// An icon folder for this test run with one Phosphor icon of our own (`house`), and no Bootstrap.
fn icons_here() {
    static DIR: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    let dir = DIR.get_or_init(|| {
        let d = tempfile::tempdir().unwrap();
        let regular = d.path().join("phosphor").join("regular");
        std::fs::create_dir_all(&regular).unwrap();
        std::fs::write(
            regular.join("house.svg"),
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256"><path d="M32 120 128 32l96 88v104H32Z" fill="currentColor"/></svg>"#,
        )
        .unwrap();
        d
    });
    figcraft_engine::icons::use_dir(dir.path().to_path_buf());
}

#[tokio::test(flavor = "multi_thread")]
async fn many_svgs_are_one_call_and_one_undo_step() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 12"><path d="M0 0h24v12H0z" fill="red"/></svg>"#;
    let items: Vec<Value> = (0..20).map(|i| json!({"svg": svg, "name": format!("Glyph {i}"), "x": i * 40, "y": 0, "width": 32})).collect();
    let r = tool(&w, &ada, &s, "place_svg", json!({"items": items})).await;
    assert!(!failed(&r), "{r}");
    let placed = payload(&r)["placed"].as_array().unwrap().clone();
    assert_eq!(placed.len(), 20);
    // Sized in proportion: 32 wide, half as tall.
    let first = &placed[0];
    assert!((first["width"].as_f64().unwrap() - 32.0).abs() < 0.5 && (first["height"].as_f64().unwrap() - 16.0).abs() < 0.5, "{first}");
    assert_eq!(payload(&tool(&w, &ada, &s, "find_nodes", json!({"name": "Glyph"})).await)["total"], json!(20));
    assert!(!failed(&tool(&w, &ada, &s, "undo", json!({})).await));
    assert_eq!(payload(&tool(&w, &ada, &s, "find_nodes", json!({"name": "Glyph"})).await)["total"], json!(0), "one undo takes them all");
}

#[tokio::test(flavor = "multi_thread")]
async fn icons_go_into_their_frames_and_a_missing_library_is_said_plainly() {
    icons_here();
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let card = tool(&w, &ada, &s, "create_node", json!({"type": "frame", "name": "Card", "x": 500, "y": 300, "width": 200, "height": 100})).await;
    let card =
        payload(&tool(&w, &ada, &s, "find_nodes", json!({"name": "Card"})).await)["layers"][0]["id"].as_u64().unwrap_or_else(|| panic!("{card}"));
    let r = tool(
        &w,
        &ada,
        &s,
        "place_icon",
        json!({"items": [
            {"name": "house", "size": 20, "color": "#1E40AF", "parent": card, "x": 16, "y": 16},
            {"name": "house", "size": 32, "parent": card, "x": 60, "y": 16},
        ]}),
    )
    .await;
    assert!(!failed(&r), "{r}");
    let placed = payload(&r)["placed"].as_array().unwrap().clone();
    assert_eq!(placed[0]["width"].as_f64().map(f64::round), Some(20.0), "{r}");
    assert_eq!((placed[0]["x"].as_f64(), placed[0]["y"].as_f64()), (Some(516.0), Some(316.0)), "inside the card, where asked: {r}");
    assert_eq!((placed[1]["x"].as_f64(), placed[1]["y"].as_f64()), (Some(560.0), Some(316.0)), "{r}");
    // In the agent's own batch too.
    let b = tool(
        &w,
        &ada,
        &s,
        "batch",
        json!({"commands": [
            {"command": "icons.insert", "as": "i", "params": {"library": "phosphor", "name": "house", "size": 16}},
            {"command": "node.reparent", "params": {"ids": [{"$ref": "i"}], "parent": card}},
        ]}),
    )
    .await;
    assert!(!failed(&b), "{b}");
    // A library the server doesn't have: a plain answer, also inside a batch.
    let missing = tool(&w, &ada, &s, "place_icon", json!({"name": "house", "library": "bootstrap"})).await;
    assert!(failed(&missing) && missing.to_string().contains("isn't available on this server"), "{missing}");
    let in_batch =
        tool(&w, &ada, &s, "batch", json!({"commands": [{"command": "icons.insert", "params": {"library": "bootstrap", "name": "house"}}]})).await;
    assert!(failed(&in_batch) && in_batch.to_string().contains("place_svg"), "{in_batch}");
}

#[tokio::test(flavor = "multi_thread")]
async fn pictures_by_address_that_cant_be_fetched_are_listed_not_fatal() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let r = tool(&w, &ada, &s, "place_image_url", json!({"items": [{"url": "http://example.com/a.png"}, {"url": "https://127.0.0.1/b.png"}]})).await;
    assert!(!failed(&r), "{r}");
    let out = payload(&r);
    assert_eq!(out["placed"], json!([]));
    assert_eq!(out["failed"].as_array().map(Vec::len), Some(2), "{out}");
}

#[tokio::test(flavor = "multi_thread")]
async fn two_agents_of_one_person_build_in_one_file_at_once() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let (one, two) = (initialize(&w, &ada).await, initialize(&w, &ada).await);
    assert!(!failed(&tool(&w, &ada, &one, "open_file", json!({"file": w.f.file, "as": "Builder-1"})).await));
    assert!(!failed(&tool(&w, &ada, &two, "open_file", json!({"file": w.f.file, "as": "Builder-2"})).await));
    let fifty = |who: &str| {
        let steps: Vec<Value> = (0..50).map(|i| json!({"command": "node.create", "params": {"type": "frame", "name": format!("{who} {i}"), "x": i * 12, "y": 0, "width": 10, "height": 10}})).collect();
        json!({"commands": steps})
    };
    let (a, b) = tokio::join!(tool(&w, &ada, &one, "batch", fifty("Left")), tool(&w, &ada, &two, "batch", fifty("Right")));
    assert!(!failed(&a) && !failed(&b), "{a} {b}");
    // Each sees the other by its name.
    let peers = tool(&w, &ada, &one, "run_command", json!({"command": "collab.peers", "params": {}})).await;
    assert!(peers.to_string().contains("Builder-2"), "{peers}");
    // Someone opening the file after has all of both, each layer once.
    let three = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &three, "open_file", json!({"file": w.f.file})).await));
    let mut ids = Vec::new();
    for who in ["Left", "Right"] {
        let found = payload(&tool(&w, &ada, &three, "find_nodes", json!({"name": who, "limit": 200})).await);
        assert_eq!(found["total"], json!(50), "{who}: {found}");
        ids.extend(found["layers"].as_array().unwrap().iter().map(|l| l["id"].as_u64().unwrap()));
    }
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 100, "no two layers share an id");
}

#[tokio::test(flavor = "multi_thread")]
async fn past_the_limit_a_persons_quietest_session_makes_room() {
    let w = web_with(&[("PORTAL_MCP_PER_USER", "2")], None);
    let ada = token_for(&w, "ada@example.com").await;
    let first = initialize(&w, &ada).await;
    let second = initialize(&w, &ada).await;
    // The first is busy again; the second is now the quietest.
    assert!(!failed(&tool(&w, &ada, &first, "list_files", json!({})).await));
    let third = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &third, "list_files", json!({})).await));
    assert!(!failed(&tool(&w, &ada, &first, "list_files", json!({})).await), "the busy one stays");
    let call = json!({"jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": {"name": "list_files", "arguments": {}}});
    let gone = post_json(&w, "/mcp", &call, Some(&ada), Some(&second)).await;
    assert_eq!(gone.status(), StatusCode::NOT_FOUND, "the quietest one ended");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_search_finds_a_file_in_a_folder_and_says_when_one_is_in_the_trash() {
    use bidtech_portal::roles::{Object, Role, Subject};
    let w = web();
    let db = &w.f.db;
    let outer = db.create_folder(None, "Studio", w.f.owner).unwrap();
    db.set_grant(Subject::User(w.f.owner), &Object::Folder(outer), Some(Role::Owner)).unwrap();
    let inner = db.create_folder(Some(outer), "Drafts", w.f.owner).unwrap();
    db.add_file("f-deep", Some(inner), "Quarterly plan", w.f.owner).unwrap();
    db.add_file("f-binned", None, "Old sketch", w.f.owner).unwrap();
    db.set_grant(Subject::User(w.f.owner), &Object::File("f-binned".into()), Some(Role::Owner)).unwrap();
    db.set_file_trashed("f-binned", true).unwrap();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    // Not at the top level, so a plain list doesn't show it.
    assert!(!tool(&w, &ada, &s, "list_files", json!({})).await.to_string().contains("f-deep"));
    let found = payload(&tool(&w, &ada, &s, "list_files", json!({"search": "quarterly"})).await);
    assert_eq!(found["files"][0]["id"], "f-deep", "{found}");
    assert_eq!(found["files"][0]["folder"], "Studio / Drafts", "{found}");
    let binned = payload(&tool(&w, &ada, &s, "list_files", json!({"search": "f-binned"})).await);
    assert_eq!(binned["files"], json!([]), "{binned}");
    assert_eq!(binned["inTrash"]["name"], "Old sketch", "{binned}");
    // Someone without access learns nothing of it.
    let cy = token_for(&w, "cy@example.com").await;
    let cs = initialize(&w, &cy).await;
    let theirs = payload(&tool(&w, &cy, &cs, "list_files", json!({"search": "f-binned"})).await);
    assert!(theirs.get("inTrash").is_none() && theirs["files"] == json!([]), "{theirs}");
}

/// A block of an answer (by its key), if it has one.
fn block_of(v: &Value, key: &str) -> Option<Value> {
    v["result"]["content"]
        .as_array()?
        .iter()
        .filter_map(|c| serde_json::from_str::<Value>(c["text"].as_str()?).ok())
        .find_map(|b| b.get(key).cloned())
}

#[tokio::test(flavor = "multi_thread")]
async fn answers_say_how_long_the_server_took_and_warn_of_fonts_it_lacks() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    let listed = tool(&w, &ada, &s, "list_files", json!({})).await;
    assert!(block_of(&listed, "durationMs").and_then(|d| d.as_u64()).is_some(), "{listed}");
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let family = figcraft_text::CRAFT_FONTS.first().unwrap().family;
    let have = tool(&w, &ada, &s, "create_node", json!({"type": "text", "text": "Hi", "props": {"fontFamily": family}})).await;
    assert!(block_of(&have, "warnings").is_none(), "a font the server has: {have}");
    let lacking = tool(&w, &ada, &s, "create_node", json!({"type": "text", "text": "Hi", "props": {"fontFamily": "Nowhere Grotesk"}})).await;
    assert!(block_of(&lacking, "warnings").is_some_and(|w| w.to_string().contains("Nowhere Grotesk")), "{lacking}");
    // measure_text says the same of it.
    let measured = payload(&tool(&w, &ada, &s, "measure_text", json!({"text": "Hi", "fontFamily": "Nowhere Grotesk", "fontSize": 16})).await);
    assert_eq!(measured["fontFound"], json!(false), "{measured}");
    // A dry run changes nothing and doesn't say it saved.
    let frame = tool(&w, &ada, &s, "create_node", json!({"type": "frame", "name": "Dry", "width": 100, "height": 100})).await;
    let id =
        payload(&tool(&w, &ada, &s, "find_nodes", json!({"name": "Dry"})).await)["layers"][0]["id"].as_u64().unwrap_or_else(|| panic!("{frame}"));
    let dry = tool(&w, &ada, &s, "tidy_structure", json!({"id": id, "dryRun": true})).await;
    assert_eq!(saved_of(&dry), None, "{dry}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_svg_picture_on_a_frame_goes_inside_it() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let card = tool(&w, &ada, &s, "create_node", json!({"type": "frame", "name": "Logo slot", "x": 300, "y": 200, "width": 64, "height": 32})).await;
    let card = payload(&tool(&w, &ada, &s, "find_nodes", json!({"name": "Logo slot"})).await)["layers"][0]["id"]
        .as_u64()
        .unwrap_or_else(|| panic!("{card}"));
    // An SVG asset, placed with target: in the frame, as wide as it.
    let link = payload(&tool(&w, &ada, &s, "create_upload", json!({"name": "Mark"})).await);
    let path = link["url"].as_str().unwrap().strip_prefix(SITE).unwrap().to_string();
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 10"><rect width="20" height="10" fill="red"/></svg>"#;
    let up = json_of(put(&w, &path, svg.to_vec()).await).await;
    let r = tool(&w, &ada, &s, "place_asset", json!({"asset": up["asset"], "target": card})).await;
    assert!(!failed(&r), "{r}");
    let placed = payload(&r);
    assert_eq!((placed["x"].as_f64(), placed["y"].as_f64()), (Some(300.0), Some(200.0)), "in the frame, at its top left: {placed}");
    assert!((placed["width"].as_f64().unwrap() - 64.0).abs() < 0.5, "as wide as the frame: {placed}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_import_brings_turned_dashed_patterned_and_embedded_things_and_names_fonts_as_people_do() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let family = figcraft_text::CRAFT_FONTS.first().unwrap().family;
    // How Next.js names a font in CSS: underscores and a hash.
    let css_name = format!("__{}_a1b2c3, \"__{}_Fallback_a1b2c3\", sans-serif", family.replace(' ', "_"), family.replace(' ', "_"));
    let snapshot = json!({
        "version": 3, "title": "Shapes", "viewport": {"width": 800, "height": 600}, "page": {"width": 800, "height": 600},
        "root": {"tag": "body", "name": "Page", "box": {"x": 0, "y": 0, "w": 800, "h": 600}, "style": {}, "children": [
            {"tag": "div", "name": "Turned card", "rotate": 10, "box": {"x": 40, "y": 40, "w": 200, "h": 120}, "style": {"background": "rgb(255, 255, 255)"}, "children": []},
            {"tag": "div", "name": "Dashed", "box": {"x": 300, "y": 40, "w": 200, "h": 120},
             "style": {"border": {"widths": [2, 2, 2, 2], "colors": ["rgb(0, 0, 0)", "rgb(0, 0, 0)", "rgb(0, 0, 0)", "rgb(0, 0, 0)"], "styles": ["dashed", "dashed", "dashed", "dashed"]}}, "children": []},
            {"tag": "div", "name": "Grid pattern", "box": {"x": 0, "y": 200, "w": 400, "h": 200},
             "style": {"backgroundImage": "linear-gradient(to right, rgba(0, 0, 0, 0.1) 1px, rgba(0, 0, 0, 0) 1px), linear-gradient(rgba(0, 0, 0, 0.1) 1px, rgba(0, 0, 0, 0) 1px)",
                       "backgroundSize": "40px 40px", "backgroundRepeat": "repeat"}, "children": []},
            {"tag": "iframe", "name": "Frame", "embed": {"kind": "iframe", "host": "maps.example.com"}, "box": {"x": 420, "y": 200, "w": 300, "h": 200}, "style": {}, "children": []},
            {"tag": "#text", "text": "Heading", "box": {"x": 40, "y": 450, "w": 300, "h": 40},
             "style": {"family": css_name, "size": 32, "weight": 800, "style": "normal", "lineHeight": "normal", "letterSpacing": "normal", "align": "left", "transform": "none", "decoration": "none", "color": "rgb(0, 0, 0)"}},
        ]},
    });
    let r = tool(&w, &ada, &s, "import_dom", json!({"snapshot": snapshot})).await;
    assert!(!failed(&r), "{r}");
    assert_eq!(payload(&r)["pictures"]["placed"], json!(1), "the grid pattern, drawn as a picture: {r}");
    let get = |name: &'static str, fields: Value| {
        let (w, ada, s) = (&w, &ada, &s);
        async move {
            let id = payload(&tool(w, ada, s, "find_nodes", json!({"name": name})).await)["layers"][0]["id"].clone();
            payload(&tool(w, ada, s, "get_node", json!({"id": id, "fields": fields})).await).to_string()
        }
    };
    assert!(get("Turned card", json!(["rotation"])).await.contains("-10"), "turned as on the page");
    assert!(get("Dashed", json!(["dashes"])).await.contains("[6.0,4.0]"), "dashed");
    assert!(get("Grid pattern", json!(["fills"])).await.to_lowercase().contains("image"), "a picture fill");
    assert!(payload(&tool(&w, &ada, &s, "find_nodes", json!({"name": "maps.example.com"})).await)["total"].as_u64() >= Some(1), "an embed is named");
    let heading = get("Heading", json!(["fontFamily"])).await;
    assert!(heading.contains(family), "the family the CSS name stands for: {heading}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_decoration_placed_on_its_own_stays_put_in_a_grid() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let card = |name: &str, x: f64| json!({"tag": "div", "name": name, "box": {"x": x, "y": 32, "w": 200, "h": 100}, "style": {"background": "rgb(241, 245, 249)"}, "children": []});
    let snapshot = json!({
        "version": 3, "title": "Deco", "viewport": {"width": 800, "height": 400}, "page": {"width": 800, "height": 400},
        "root": {"tag": "body", "name": "Page", "box": {"x": 0, "y": 0, "w": 800, "h": 400}, "style": {}, "children": [
            {"tag": "section", "name": "Cards", "box": {"x": 0, "y": 0, "w": 496, "h": 164},
             "style": {"position": "relative", "layout": {"display": "grid", "gap": [0, 32], "padding": [32, 32, 32, 32], "columns": "200px 200px", "rows": "100px"}},
             "children": [
                card("Card one", 32.0), card("Card two", 264.0),
                {"tag": "div", "name": "Glow", "box": {"x": 380, "y": -20, "w": 150, "h": 150}, "style": {"background": "rgba(37, 99, 235, 0.2)", "position": "absolute", "zIndex": "-1"}, "children": []},
             ]},
        ]},
    });
    let r = tool(&w, &ada, &s, "import_dom", json!({"snapshot": snapshot})).await;
    assert!(!failed(&r), "{r}");
    let at = |name: &'static str| {
        let (w, ada, s) = (&w, &ada, &s);
        async move { payload(&tool(w, ada, s, "find_nodes", json!({"name": name})).await)["layers"][0]["bounds"].clone() }
    };
    assert_eq!(at("Glow").await, json!({"x": 380.0, "y": -20.0, "width": 150.0, "height": 150.0}), "where the page has it");
    assert_eq!(at("Card two").await["x"], json!(264.0), "and the cards in their cells");
}

#[tokio::test(flavor = "multi_thread")]
async fn agents_find_the_portals_guides_and_task_templates() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    let rpc = |method: &'static str, params: Value| {
        let (w, ada, s) = (&w, &ada, &s);
        async move {
            let r = post_json(w, "/mcp", &json!({"jsonrpc": "2.0", "id": 21, "method": method, "params": params}), Some(ada), Some(s)).await;
            json_of(r).await
        }
    };
    // Guides, beside FigCraft's own resources, read as Markdown.
    let listed = rpc("resources/list", json!({})).await;
    let uris: Vec<&str> = listed["result"]["resources"].as_array().unwrap().iter().filter_map(|r| r["uri"].as_str()).collect();
    assert!(uris.contains(&"bidtech://guide/sub-agents") && uris.contains(&"bidtech://guide/sharing"), "{listed}");
    let read = rpc("resources/read", json!({"uri": "bidtech://guide/prototyping"})).await;
    assert_eq!(read["result"]["contents"][0]["mimeType"], "text/markdown");
    assert!(read["result"]["contents"][0]["text"].as_str().unwrap().contains("proto.interaction.add"), "{read}");
    assert!(rpc("resources/read", json!({"uri": "bidtech://guide/nothing"})).await.get("error").is_some());
    // Task templates: the portal's first, FigCraft's after them.
    let prompts = rpc("prompts/list", json!({})).await;
    let names: Vec<&str> = prompts["result"]["prompts"].as_array().unwrap().iter().filter_map(|p| p["name"].as_str()).collect();
    assert_eq!(names.first(), Some(&"build_page_from_url"), "{names:?}");
    assert!(names.contains(&"parallel_agents") && names.contains(&"design_review"), "{names:?}");
    let got = rpc("prompts/get", json!({"name": "build_page_from_url", "arguments": {"url": "https://example.com/"}})).await;
    let text = got["result"]["messages"][0]["content"]["text"].as_str().unwrap_or_else(|| panic!("{got}"));
    assert!(text.contains("https://example.com/") && text.contains("1440"), "the address and the default width: {text}");
    assert!(rpc("prompts/get", json!({"name": "build_page_from_url", "arguments": {}})).await.get("error").is_some(), "the address is needed");
    // FigCraft's own templates still answer.
    assert!(rpc("prompts/get", json!({"name": "design_review", "arguments": {}})).await["result"]["messages"].is_array());
    // Tool descriptions carry examples.
    let tools = rpc("tools/list", json!({})).await;
    let batch = tools["result"]["tools"].as_array().unwrap().iter().find(|t| t["name"] == "batch").unwrap().clone();
    assert!(batch["description"].as_str().unwrap().contains("Example"), "{batch}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_that_starts_a_session_for_every_call_still_works_on_its_file() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    // As ChatGPT's connector did: every call in a session of its own.
    let opening = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &opening, "open_file", json!({"file": w.f.file})).await));
    // A new session without `document`: the file this connection opened last.
    let next = initialize(&w, &ada).await;
    let read = tool(&w, &ada, &next, "inspect_document", json!({"depth": 1})).await;
    assert!(!failed(&read), "{read}");
    assert!(read.to_string().contains("opened"), "it says it opened the file: {read}");
    // Another, naming the file: its own file, and a change made there stays.
    let made = initialize(&w, &ada).await;
    let link = format!("figcraft://file/{}", w.f.file);
    let r = tool(&w, &ada, &made, "batch", json!({"document": link, "commands": [{"command": "node.create", "params": {"type": "frame", "name": "From a fresh session", "width": 10, "height": 10}}]})).await;
    assert!(!failed(&r), "{r}");
    let check = initialize(&w, &ada).await;
    assert_eq!(
        payload(&tool(&w, &ada, &check, "find_nodes", json!({"document": w.f.file, "name": "From a fresh session"})).await)["total"],
        json!(1)
    );
    // Someone else naming it gets no further than open_file would.
    let cy = token_for(&w, "cy@example.com").await;
    let theirs = initialize(&w, &cy).await;
    let refused = tool(&w, &cy, &theirs, "inspect_document", json!({"document": w.f.file})).await;
    assert!(failed(&refused) && refused.to_string().contains("Couldn't open"), "{refused}");
    // And a connection that never opened a file is still told to.
    let fresh = initialize(&w, &cy).await;
    let none = tool(&w, &cy, &fresh, "inspect_document", json!({})).await;
    assert!(failed(&none) && none.to_string().contains("Open a file first"), "{none}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_the_agent_just_made_opens_and_takes_a_design() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    // As Codex did: make a file no one has opened yet, open it, build in it, list the files.
    let made = tool(&w, &ada, &s, "create_file", json!({"name": "Contoh — Desain Dashboard"})).await;
    assert!(!failed(&made), "{made}");
    let file = payload(&made)["id"].as_str().unwrap().to_string();
    let opened = tool(&w, &ada, &s, "open_file", json!({"file": file})).await;
    assert!(!failed(&opened), "{opened}");
    let r = tool(
        &w,
        &ada,
        &s,
        "batch",
        json!({"commands": [{"command": "node.create", "params": {"type": "frame", "name": "Dashboard", "width": 1440, "height": 900}}]}),
    )
    .await;
    assert!(!failed(&r), "{r}");
    let listed = tool(&w, &ada, &s, "list_files", json!({})).await;
    assert!(!failed(&listed) && listed.to_string().contains(&file), "{listed}");
}

#[tokio::test(flavor = "multi_thread")]
async fn flex_and_grid_come_in_as_auto_layout_and_grid_with_everything_where_the_page_had_it() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let boxed = |name: &str, x: f64, y: f64, ww: f64, h: f64| json!({"tag": "div", "name": name, "box": {"x": x, "y": y, "w": ww, "h": h}, "style": {"background": "rgb(241, 245, 249)"}, "children": []});
    let snapshot = json!({
        "version": 2, "title": "Grid page", "viewport": {"width": 800, "height": 600}, "page": {"width": 800, "height": 600},
        "root": {"tag": "body", "name": "Page", "box": {"x": 0, "y": 0, "w": 800, "h": 600}, "style": {}, "children": [
            {"tag": "nav", "name": "Navigation", "box": {"x": 0, "y": 0, "w": 800, "h": 64},
             "style": {"background": "rgb(255, 255, 255)", "layout": {"display": "flex", "direction": "row", "wrap": "nowrap", "gap": [0, 24], "padding": [16, 32, 16, 32]}},
             "children": [boxed("Link one", 32.0, 20.0, 80.0, 24.0), boxed("Link two", 136.0, 20.0, 80.0, 24.0), boxed("Link three", 240.0, 16.0, 120.0, 32.0)]},
            {"tag": "section", "name": "Cards", "box": {"x": 0, "y": 64, "w": 800, "h": 400},
             "style": {"layout": {"display": "grid", "gap": [24, 24], "padding": [32, 32, 32, 32], "columns": "229.333px 229.333px 229.333px", "rows": "160px 160px"}},
             "children": [boxed("Card wide", 32.0, 96.0, 482.667, 160.0), boxed("Card two", 538.667, 96.0, 229.333, 160.0),
                          boxed("Card three", 32.0, 280.0, 229.333, 160.0), boxed("Card four", 285.333, 280.0, 229.333, 120.0)]},
        ]},
    });
    let r = tool(&w, &ada, &s, "import_dom", json!({"snapshot": snapshot, "x": 0, "y": 0})).await;
    assert!(!failed(&r), "{r}");
    assert_eq!(payload(&r)["autoLayouts"], json!(2), "{r}");
    let get = |name: &'static str, fields: Value| {
        let (w, ada, s) = (&w, &ada, &s);
        async move {
            let found = payload(&tool(w, ada, s, "find_nodes", json!({"name": name})).await);
            let id = found["layers"][0]["id"].clone();
            (found["layers"][0]["bounds"].clone(), payload(&tool(w, ada, s, "get_node", json!({"id": id, "fields": fields})).await))
        }
    };
    assert!(get("Navigation", json!(["layout"])).await.1.to_string().to_lowercase().contains("horizontal"));
    assert!(get("Cards", json!(["layout"])).await.1.to_string().to_lowercase().contains("grid"));
    // Laid out by the engine, every item is where the page had it (within a pixel).
    let near = |b: &Value, x: f64, y: f64, ww: f64, h: f64| {
        let d = |k: &str, v: f64| (b[k].as_f64().unwrap() - v).abs() <= 1.0;
        d("x", x) && d("y", y) && d("width", ww) && d("height", h)
    };
    for (name, x, y, ww, h) in [
        ("Link one", 32.0, 20.0, 80.0, 24.0),
        ("Link three", 240.0, 16.0, 120.0, 32.0),
        ("Card wide", 32.0, 96.0, 482.667, 160.0),
        ("Card two", 538.667, 96.0, 229.333, 160.0),
        ("Card four", 285.333, 280.0, 229.333, 120.0),
    ] {
        let (b, _) = get(name, json!([])).await;
        assert!(near(&b, x, y, ww, h), "{name}: {b}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_uploaded_snapshot_imports_a_band_of_the_page_stacked_as_the_page_stacks_it() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let block = |name: &str, y: f64, h: f64, style: Value| json!({"tag": "div", "name": name, "box": {"x": 0, "y": y, "w": 400, "h": h}, "style": style, "children": []});
    let snapshot = json!({
        "version": 2, "title": "Shop", "viewport": {"width": 400, "height": 800}, "page": {"width": 400, "height": 3000},
        "root": {"tag": "body", "name": "Page", "box": {"x": 0, "y": 0, "w": 400, "h": 3000}, "style": {}, "children": [
            // First in the page, but fixed on top of what follows.
            block("Navigation", 0.0, 60.0, json!({"background": "rgb(255, 255, 255)", "position": "fixed", "zIndex": "50"})),
            block("Hero", 0.0, 500.0, json!({"background": "rgb(0, 0, 0)", "backgroundImage": "linear-gradient(to right, rgb(37, 99, 235), rgb(147, 51, 234))"})),
            block("Row", 500.0, 80.0, json!({"border": {"widths": [0, 0, 1, 0], "colors": ["rgb(0, 0, 0)", "rgb(0, 0, 0)", "rgb(226, 232, 240)", "rgb(0, 0, 0)"]}})),
            // Below the band imported.
            block("Footer", 2800.0, 200.0, json!({"background": "rgb(15, 23, 42)"})),
            {"tag": "a", "name": "Link “WhatsApp”", "box": {"x": 330, "y": 730, "w": 56, "h": 56}, "style": {"background": "rgb(34, 197, 94)", "position": "fixed", "zIndex": "60"}, "children": []},
        ]},
    });

    // Too big to pass as an argument: up through a snapshot link, as curl -T sends it.
    let link = payload(&tool(&w, &ada, &s, "create_upload", json!({"kind": "snapshot"})).await);
    let path = link["url"].as_str().unwrap().strip_prefix(SITE).unwrap().to_string();
    assert_eq!(put(&w, &path, b"not a snapshot".to_vec()).await.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let up = put(&w, &path, snapshot.to_string().into_bytes()).await;
    assert_eq!(up.status(), StatusCode::OK);
    let id = json_of(up).await["snapshot"].as_str().unwrap().to_string();
    assert_eq!(put(&w, &path, snapshot.to_string().into_bytes()).await.status(), StatusCode::GONE, "the link works once");

    let r = tool(&w, &ada, &s, "import_dom", json!({"upload": id, "range": {"y0": 0, "y1": 900}})).await;
    assert!(!failed(&r), "{r}");
    let done = payload(&r);
    assert_eq!(done["height"], json!(900.0), "the band asked for: {done}");
    assert_eq!(done["fixedLeftOut"]["layers"], json!(["Link “WhatsApp”"]), "{done}");
    let names: Vec<String> = payload(&tool(&w, &ada, &s, "find_nodes", json!({"type": "FRAME"})).await)["layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["name"].as_str().unwrap().to_string())
        .collect();
    assert!(!names.iter().any(|n| n == "Footer"), "below the band: {names:?}");
    let at = |n: &str| names.iter().position(|x| x == n).unwrap_or_else(|| panic!("{n} in {names:?}"));
    assert!(at("Navigation") > at("Hero"), "the fixed bar stacks over the hero: {names:?}");

    let node = |name: &'static str, fields: Value| {
        let (w, ada, s) = (&w, &ada, &s);
        async move {
            let id = payload(&tool(w, ada, s, "find_nodes", json!({"name": name})).await)["layers"][0]["id"].clone();
            payload(&tool(w, ada, s, "get_node", json!({"id": id, "fields": fields})).await)
        }
    };
    let hero = node("Hero", json!(["fills"])).await;
    assert!(hero.to_string().to_lowercase().contains("linear"), "the gradient over its colour: {hero}");
    let row = node("Row", json!(["strokeSides"])).await;
    assert!(row.to_string().contains("[0.0,0.0,1.0,0.0]"), "a border on the bottom only: {row}");

    // Someone else can't import Ada's upload.
    let cy = token_for(&w, "cy@example.com").await;
    let cs = initialize(&w, &cy).await;
    let theirs = tool(&w, &cy, &cs, "import_dom", json!({"upload": id})).await;
    assert!(failed(&theirs), "{theirs}");
}

#[tokio::test(flavor = "multi_thread")]
async fn cards_in_rows_and_columns_become_a_grid_with_spacing_on_the_scale() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    // Four cards two by two, drawn by hand: 23 apart across, 25 down, 31 in from the edge.
    let mut steps = vec![
        json!({"command": "node.create", "as": "board", "params": {"type": "frame", "name": "Board", "x": 0, "y": 0, "width": 485, "height": 347, "props": {"fill": "#F8FAFC"}}}),
    ];
    for (i, (x, y)) in [(31, 31), (254, 31), (31, 186), (254, 186)].iter().enumerate() {
        steps.push(json!({"command": "node.create", "params": {"type": "rectangle", "name": format!("Card {i}"), "parent": {"$ref": "board"}, "x": x, "y": y, "width": 200, "height": 130, "props": {"fill": "#FFFFFF"}}}));
    }
    assert!(!failed(&tool(&w, &ada, &s, "batch", json!({"commands": steps})).await));
    let board = payload(&tool(&w, &ada, &s, "find_nodes", json!({"name": "Board"})).await)["layers"][0]["id"].as_u64().unwrap();
    let plan = payload(&tool(&w, &ada, &s, "tidy_structure", json!({"id": board, "dryRun": true, "components": false})).await);
    assert_eq!(plan["autoLayout"][0]["as"], "grid", "{plan}");
    let done = tool(&w, &ada, &s, "tidy_structure", json!({"id": board, "components": false, "spacingScale": 8})).await;
    assert!(!failed(&done), "{done}");
    assert!(payload(&done)["spacing"]["rounded"].as_u64().unwrap() >= 1, "{done}");
    let layout = payload(&tool(&w, &ada, &s, "get_node", json!({"id": board, "fields": ["layout"]})).await);
    let l = &layout["layout"];
    assert!(l.to_string().to_lowercase().contains("grid"), "{layout}");
    for k in ["gap", "crossGap"] {
        let v = l[k].as_f64().unwrap_or_else(|| panic!("{k} in {layout}"));
        assert_eq!(v % 8.0, 0.0, "{k} on the scale: {layout}");
    }
    assert!(l["padding"].as_array().unwrap().iter().all(|p| p.as_f64().unwrap() % 8.0 == 0.0), "{layout}");
}

#[tokio::test(flavor = "multi_thread")]
async fn repeated_cards_become_one_component_and_instances_that_keep_their_text() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let mut steps = vec![
        json!({"command": "node.create", "as": "list", "params": {"type": "frame", "name": "List", "x": 0, "y": 0, "width": 240, "height": 380, "props": {"fill": "#F1F5F9"}}}),
    ];
    for (i, title) in ["Card one", "Card two", "Card three"].iter().enumerate() {
        let card = format!("card{i}");
        steps.push(json!({"command": "node.create", "as": card, "params": {"type": "frame", "name": format!("Card {i}"), "parent": {"$ref": "list"}, "x": 20, "y": 20 + i * 120, "width": 200, "height": 100, "props": {"fill": "#FFFFFF", "cornerRadius": 8}}}));
        steps.push(json!({"command": "node.create", "params": {"type": "rectangle", "name": "Badge", "parent": {"$ref": card}, "x": 16, "y": 16, "width": 24, "height": 24, "props": {"fill": "#1E40AF"}}}));
        steps.push(json!({"command": "node.create", "params": {"type": "text", "text": title, "name": "Title", "parent": {"$ref": card}, "x": 56, "y": 18, "props": {"fontSize": 16}}}));
    }
    assert!(!failed(&tool(&w, &ada, &s, "batch", json!({"commands": steps})).await));
    let list = payload(&tool(&w, &ada, &s, "find_nodes", json!({"name": "List"})).await)["layers"][0]["id"].as_u64().unwrap();
    let before =
        payload(&tool(&w, &ada, &s, "run_command", json!({"command": "file.export", "params": {"ids": [list], "format": "png"}})).await)["data"]
            .as_str()
            .unwrap()
            .to_string();
    let count = |ty: &'static str| {
        let (w, ada, s) = (&w, &ada, &s);
        async move { payload(&tool(w, ada, s, "find_nodes", json!({"type": ty})).await)["total"].as_u64().unwrap() }
    };

    let plan = payload(&tool(&w, &ada, &s, "tidy_structure", json!({"id": list, "dryRun": true})).await);
    assert_eq!(plan["components"].as_array().unwrap().len(), 1, "{plan}");
    assert_eq!(plan["components"][0]["instances"].as_array().unwrap().len(), 2, "{plan}");
    assert_eq!(count("INSTANCE").await, 0, "a dry run changes nothing");

    let done = tool(&w, &ada, &s, "tidy_structure", json!({"id": list})).await;
    assert!(!failed(&done), "{done}");
    assert_eq!(count("COMPONENT").await, 1);
    assert_eq!(count("INSTANCE").await, 2);
    for title in ["Card one", "Card two", "Card three"] {
        assert_eq!(payload(&tool(&w, &ada, &s, "find_nodes", json!({"text": title})).await)["total"], json!(1), "{title} kept");
    }
    let laid = payload(&tool(&w, &ada, &s, "get_node", json!({"id": list, "fields": ["layout"]})).await);
    assert!(!laid["layout"].is_null(), "auto layout: {laid}");
    // It looks as it did: at most layers lined up a little (auto layout aligns them where the
    // gaps were uneven), nothing recoloured or lost.
    let same = payload(&tool(&w, &ada, &s, "compare_reference", json!({"id": list, "data": before})).await);
    for d in same["differences"].as_array().unwrap() {
        assert_eq!(d["kind"], "position", "{same}");
        assert!(d["offset"]["x"].as_f64().unwrap().abs() <= 2.0 && d["offset"]["y"].as_f64().unwrap().abs() <= 2.0, "{same}");
    }

    // One undo step back.
    assert!(!failed(&tool(&w, &ada, &s, "undo", json!({})).await));
    assert_eq!(count("INSTANCE").await, 0);
    assert_eq!(count("COMPONENT").await, 0);
}

/// A WebP picture whose left half is opaque red and right half fully transparent: lossless, or
/// lossy with a separate alpha channel (VP8X + ALPH + VP8, as sites serve photos and mockups; made
/// for this test with `cwebp -q 80 -alpha_q 100` from that picture as PNG).
fn half_clear_webp(lossy: bool) -> Vec<u8> {
    if lossy {
        return base64::engine::general_purpose::STANDARD.decode(HALF_CLEAR_LOSSY_WEBP).unwrap();
    }
    let img = image::RgbaImage::from_fn(40, 20, |x, _| if x < 20 { image::Rgba([220, 30, 30, 255]) } else { image::Rgba([0, 0, 0, 0]) });
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::WebP).unwrap();
    out.into_inner()
}

const HALF_CLEAR_LOSSY_WEBP: &str = "UklGRpoAAABXRUJQVlA4WAoAAAAQAAAAJwAAEwAAQUxQSBQAAAABDzD/ERFCIEA48F9rQEBE/6OEPVZQOCBgAAAA0AMAnQEqKAAUAD5tLJJFpCKhmAQAQAbEoAvf6Vsr/AlThRwmkpsAAP7vKUf+A4p2NO7/9zgf+zgf+zgfxkf2gFNL8pB2UdXPwV/28x7kxvf/28x7hZYLqP1O0BsAAAAA";

/// Layer `id` rendered alone as PNG.
async fn rendered(w: &Web, token: &str, session: &str, id: u64) -> image::RgbaImage {
    let shot = payload(&tool(w, token, session, "run_command", json!({"command": "file.export", "params": {"ids": [id], "format": "png"}})).await);
    let png = base64::engine::general_purpose::STANDARD.decode(shot["data"].as_str().unwrap()).unwrap();
    image::load_from_memory(&png).unwrap().to_rgba8()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_transparent_webp_stays_transparent_and_a_new_picture_replaces_the_old_one() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let mut id = 0;
    let mut asset = String::new();
    for lossy in [false, true] {
        let link = payload(&tool(&w, &ada, &s, "create_upload", json!({"name": "Clear"})).await);
        let path = link["url"].as_str().unwrap().strip_prefix(SITE).unwrap().to_string();
        asset = json_of(put(&w, &path, half_clear_webp(lossy)).await).await["asset"].as_str().unwrap().to_string();
        let placed = payload(&tool(&w, &ada, &s, "place_asset", json!({"asset": asset, "x": 0, "y": 0, "width": 40})).await);
        id = placed["id"].as_u64().unwrap();
        let img = rendered(&w, &ada, &s, id).await;
        let (left, right) = (img.get_pixel(img.width() / 4, img.height() / 2), img.get_pixel(img.width() * 3 / 4, img.height() / 2));
        assert!(left[3] > 200 && left[0] > 150, "lossy {lossy}: the red half: {left:?}");
        assert!(right[3] < 30, "lossy {lossy}: the clear half stays clear: {right:?}");
    }
    // The agent's own screenshot shows the clear half light (over a checkerboard), never black.
    let shot = tool(&w, &ada, &s, "screenshot", json!({"ids": [id]})).await;
    let block = shot["result"]["content"].as_array().unwrap().iter().find(|c| c["type"] == "image").unwrap().clone();
    let seen =
        image::load_from_memory(&base64::engine::general_purpose::STANDARD.decode(block["data"].as_str().unwrap()).unwrap()).unwrap().to_rgba8();
    let p = seen.get_pixel(seen.width() * 3 / 4, seen.height() / 2);
    assert!(p[3] == 255 && p[0] > 200 && p[1] > 200 && p[2] > 200, "light, not black: {p:?}");
    assert!(shot.to_string().contains("checkerboard"), "and said so");
    // Asked for, the screenshot keeps the clear half clear, as an asset needs.
    let clear = tool(&w, &ada, &s, "screenshot", json!({"ids": [id], "transparent": true})).await;
    assert!(!failed(&clear), "{clear}");
    let block = clear["result"]["content"].as_array().unwrap().iter().find(|c| c["type"] == "image").unwrap().clone();
    let kept =
        image::load_from_memory(&base64::engine::general_purpose::STANDARD.decode(block["data"].as_str().unwrap()).unwrap()).unwrap().to_rgba8();
    let p = kept.get_pixel(kept.width() * 3 / 4, kept.height() / 2);
    assert!(p[3] < 30, "the clear half stays clear: {p:?}");
    assert!(!clear.to_string().contains("checkerboard"), "and no checkerboard is mentioned");

    // Placing on a layer that has a picture swaps the picture; `append` adds one over it.
    let fills = |v: &Value| v["fills"].as_array().map(Vec::len).unwrap_or(0);
    let again = tool(&w, &ada, &s, "place_asset", json!({"asset": asset, "target": id})).await;
    assert!(!failed(&again), "{again}");
    let got = payload(&tool(&w, &ada, &s, "get_node", json!({"id": id, "fields": ["fills"]})).await);
    assert_eq!(fills(&got), 1, "replaced: {got}");
    assert!(!failed(&tool(&w, &ada, &s, "place_asset", json!({"asset": asset, "target": id, "append": true})).await));
    let got = payload(&tool(&w, &ada, &s, "get_node", json!({"id": id, "fields": ["fills"]})).await);
    assert_eq!(fills(&got), 2, "added: {got}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_shares_the_file_by_its_link_and_a_page_as_a_public_prototype() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let read = payload(&tool(&w, &ada, &s, "share_link", json!({})).await);
    assert_eq!(read["on"], false, "a file's link starts off: {read}");
    let on = payload(&tool(&w, &ada, &s, "share_link", json!({"access": "commenter"})).await);
    assert_eq!((on["on"].as_bool(), on["access"].as_str()), (Some(true), Some("commenter")), "{on}");
    assert_eq!(on["link"], read["link"], "the file keeps one address");
    assert!(failed(&tool(&w, &ada, &s, "share_link", json!({"access": "owner"})).await), "a link never makes owners");
    assert_eq!(payload(&tool(&w, &ada, &s, "share_link", json!({"access": "off"})).await)["on"], false);

    let proto = payload(&tool(&w, &ada, &s, "prototype_link", json!({})).await);
    let link = proto["link"].as_str().unwrap_or_else(|| panic!("{proto}"));
    let path = link.strip_prefix(SITE).unwrap().to_string();
    assert!(path.contains("/poster/"), "the file's name is in the address: {path}");
    assert_eq!(w.get(&path, None).await.status(), StatusCode::OK, "anyone opens it without signing in");
    let again = payload(&tool(&w, &ada, &s, "prototype_link", json!({"view": "device", "device": "iPhone 17"})).await);
    let device = again["link"].as_str().unwrap();
    assert!(device.starts_with(link) && device.contains("view=device"), "the same page keeps its code: {device}");
    assert!(failed(&tool(&w, &ada, &s, "prototype_link", json!({"page": 999_999})).await), "not a page");

    // A viewer's agent sees neither link.
    let bo = token_for(&w, "bo@example.com").await;
    let bs = initialize(&w, &bo).await;
    assert!(!failed(&tool(&w, &bo, &bs, "open_file", json!({"file": w.f.file})).await));
    assert!(failed(&tool(&w, &bo, &bs, "share_link", json!({})).await));
    assert!(failed(&tool(&w, &bo, &bs, "prototype_link", json!({})).await));
}

// ---- design brief and questions ---------------------------------------------------------------

/// A JSON-RPC call in session `s`: the whole answer.
async fn rpc(w: &Web, token: &str, s: &str, method: &str, params: Value) -> Value {
    json_of(post_json(w, "/mcp", &json!({"jsonrpc": "2.0", "id": 31, "method": method, "params": params}), Some(token), Some(s)).await).await
}

fn tool_named(list: &Value, name: &str) -> Option<Value> {
    list["result"]["tools"].as_array()?.iter().find(|t| t["name"] == name).cloned()
}

/// The design-system example of the design-brief guide, as the guide shows it.
async fn design_system_example(w: &Web, token: &str, s: &str) -> Value {
    let guide = rpc(w, token, s, "resources/read", json!({"uri": "bidtech://guide/design-brief"})).await;
    let text = guide["result"]["contents"][0]["text"].as_str().unwrap_or_else(|| panic!("{guide}")).to_string();
    let at = text.find("```json\n").expect("an example in the guide") + "```json\n".len();
    let end = at + text[at..].find("\n```").expect("the example's end");
    serde_json::from_str(&text[at..end]).unwrap_or_else(|e| panic!("the guide's example is JSON: {e}"))
}

/// The worked examples of portal guide `guide`: its JSON blocks that are `{"example", "calls"}`.
async fn guide_examples(w: &Web, token: &str, s: &str, guide: &str) -> Vec<Value> {
    let r = rpc(w, token, s, "resources/read", json!({"uri": format!("bidtech://guide/{guide}")})).await;
    let text = r["result"]["contents"][0]["text"].as_str().unwrap_or_else(|| panic!("{r}")).to_string();
    text.split("```json\n")
        .skip(1)
        .filter_map(|b| b.split("\n```").next())
        .filter(|b| b.trim_start().starts_with("{\"example\""))
        .map(|b| serde_json::from_str(b).unwrap_or_else(|e| panic!("an example of {guide} isn't JSON ({e}): {b}")))
        .collect()
}

/// `v` with each `"$path"` string replaced by the value at that path in `prev`, an agent's
/// previous answer, as the guide's examples say.
fn filled(v: &Value, prev: &Value) -> Value {
    match v {
        Value::String(s) if s.len() > 1 && s.starts_with('$') => {
            prev.pointer(&format!("/{}", s[1..].replace('.', "/"))).cloned().unwrap_or_else(|| panic!("{s} isn't in the previous answer: {prev}"))
        }
        Value::Array(a) => Value::Array(a.iter().map(|x| filled(x, prev)).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), filled(x, prev))).collect()),
        other => other.clone(),
    }
}

/// Run a guide's example in a file of its own: each call as written, each answer as it expects.
async fn run_example(example: &Value) {
    let name = example["example"].as_str().unwrap_or_default();
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    if name == "older-frame" {
        // The file as older files are: a frame named "Design System" beside the screens.
        let s = initialize(&w, &ada).await;
        tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await;
        let old = json!({"command": "node.create", "params": {"type": "frame", "name": "Design System", "x": -2000, "y": 0, "width": 800, "height": 600,
            "children": [{"type": "rectangle", "name": "Primary", "width": 80, "height": 80, "props": {"fill": "#B91C1C"}}]}});
        assert!(!failed(&tool(&w, &ada, &s, "run_command", old).await));
    }
    let mut agents: std::collections::HashMap<String, (String, Value)> = std::collections::HashMap::new();
    for (i, call) in example["calls"].as_array().unwrap_or_else(|| panic!("{name} has calls")).iter().enumerate() {
        let agent = call["agent"].as_str().unwrap_or("A").to_string();
        if !agents.contains_key(&agent) {
            let s = initialize(&w, &ada).await;
            let opened = tool(&w, &ada, &s, "open_file", json!({"file": w.f.file, "as": format!("Agent {agent}")})).await;
            assert!(!failed(&opened), "{opened}");
            agents.insert(agent.clone(), (s, Value::Null));
        }
        let (s, prev) = agents[&agent].clone();
        let args = filled(&call["args"], &prev);
        let r = tool(&w, &ada, &s, call["tool"].as_str().unwrap_or_default(), args).await;
        assert!(!failed(&r), "{name}, call {i}: {r}");
        let answer = payload(&r);
        for (path, want) in call["expect"].as_object().into_iter().flatten() {
            let got = answer.pointer(&format!("/{}", path.replace('.', "/")));
            match want {
                Value::Null => assert!(got.is_none_or(Value::is_null), "{name}, call {i}: {path} is there: {answer}"),
                Value::String(s) if s == "*" => assert!(got.is_some_and(|g| !g.is_null()), "{name}, call {i}: no {path}: {answer}"),
                _ => assert_eq!(got, Some(want), "{name}, call {i}: {path} in {answer}"),
            }
        }
        if let Some(a) = agents.get_mut(&agent) {
            a.1 = answer;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_guides_worked_examples_run_as_written() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    let mut examples = guide_examples(&w, &ada, &s, "design-brief").await;
    examples.extend(guide_examples(&w, &ada, &s, "design-system").await);
    let names: Vec<&str> = examples.iter().filter_map(|e| e["example"].as_str()).collect();
    assert_eq!(names, ["guided", "autopilot", "systematic", "two-agents", "older-frame", "extra-component"]);
    for example in &examples {
        run_example(example).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_design_brief_outlives_its_session_and_leads_from_questions_to_the_design_system_to_building() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let first = payload(&tool(&w, &ada, &s, "design_brief", json!({})).await);
    assert_eq!(first["mode"], "guided");
    assert_eq!(first["next"]["step"], "ask", "{first}");
    let core_missing = first["readiness"]["missing"]["core"].as_array().unwrap().len();
    assert!(core_missing > 0);

    // A bad field or an unknown key changes nothing at all.
    for bad in [
        json!({"set": {"purpose": "Kos", "platform": "toaster"}}),
        json!({"set": {"purpose": "Kos", "colour": "red"}}),
        json!({"set": {"purpose": "x".repeat(5000)}}),
        json!({"set": {"pages": (0..100).map(|i| format!("p{i}")).collect::<Vec<_>>()}}),
        json!({"mode": "chaos"}),
    ] {
        assert!(failed(&tool(&w, &ada, &s, "design_brief", bad.clone()).await), "{bad}");
    }
    let same = payload(&tool(&w, &ada, &s, "design_brief", json!({})).await);
    assert_eq!(same["brief"], first["brief"], "nothing was kept");

    let set = json!({"set": {"purpose": "Kelola kos: kamar, penyewa, tagihan", "audience": "pemilik kos", "platform": "web",
        "features": ["Tagihan otomatis", "Daftar kamar"], "pages": ["Beranda", "Kamar"]}, "asked": true});
    let after = payload(&tool(&w, &ada, &s, "design_brief", set).await);
    assert!(after["readiness"]["missing"]["core"].as_array().unwrap().is_empty(), "{after}");
    assert_eq!(after["brief"]["core"]["purpose"]["source"], "user");
    assert_eq!(after["next"]["step"], "ask", "identity is still open");

    // A second round, then the agent assumes the rest instead of asking a third time.
    tool(&w, &ada, &s, "design_brief", json!({"set": {"palette": {"value": "Teal tenang", "source": "chosen"}}, "asked": true})).await;
    let later = initialize(&w, &ada).await;
    tool(&w, &ada, &later, "open_file", json!({"file": w.f.file})).await;
    let kept = payload(&tool(&w, &ada, &later, "design_brief", json!({})).await);
    assert_eq!(kept["brief"]["identity"]["palette"]["source"], "chosen", "a new session reads the same brief: {kept}");
    assert_eq!(kept["rounds"], 2);
    assert_eq!(kept["next"]["step"], "assume", "{kept}");

    let rest = json!({"set": {"appName": "KosKu", "logo": "wordmark", "fonts": "Plus Jakarta Sans", "style": "tenang, rapi", "references": ["mamikos"]}, "source": "assumed"});
    let ready = payload(&tool(&w, &ada, &later, "design_brief", rest).await);
    assert_eq!(ready["readiness"]["ready"], true, "{ready}");
    assert!(ready["readiness"]["assumed"].as_array().unwrap().iter().any(|f| f == "fonts"));
    assert_eq!(ready["next"]["step"], "design-system", "no design system page yet: {ready}");

    // The guide's own example makes the design system, and building comes next.
    let example = design_system_example(&w, &ada, &later).await;
    let made = tool(&w, &ada, &later, "batch", example).await;
    assert!(!failed(&made), "the guide's example runs: {made}");
    let built = payload(&tool(&w, &ada, &later, "design_brief", json!({})).await);
    assert!(built["readiness"]["designSystem"]["variables"].as_u64().unwrap() > 0, "{built}");
    assert!(!built["readiness"]["designSystem"]["page"].is_null(), "{built}");
    assert_eq!(built["readiness"]["designSystem"]["guidelines"], true, "{built}");
    assert!(built["readiness"]["designSystem"]["components"].as_u64().unwrap() >= 3, "{built}");
    // Run again, it keeps what is there.
    let again = tool(&w, &ada, &later, "batch", design_system_example(&w, &ada, &later).await).await;
    assert!(!failed(&again), "{again}");
    let same = payload(&tool(&w, &ada, &later, "design_brief", json!({})).await);
    assert_eq!(same["readiness"]["designSystem"], built["readiness"]["designSystem"], "nothing made twice");

    // A change from an older version is refused with the brief as it is; from the current one it is kept.
    let at = same["version"].as_i64().unwrap();
    assert!(at > 0, "{same}");
    let stale = payload(&tool(&w, &ada, &later, "design_brief", json!({"set": {"usability": "Huruf besar"}, "version": at - 1})).await);
    assert!(stale["refused"].is_string() && stale["brief"]["detail"].get("usability").is_none(), "{stale}");
    let kept = payload(&tool(&w, &ada, &later, "design_brief", json!({"set": {"usability": "Huruf besar"}, "version": at})).await);
    assert_eq!(kept["version"], at + 1, "{kept}");
    // The brief shows as a layer on the design system page; a line the person edits there is theirs.
    let layer = kept["layer"].as_u64().expect("a brief layer once the design system page exists");
    // Reading it changes nothing, so another agent's read doesn't make a change refused.
    let read = payload(&tool(&w, &ada, &later, "design_brief", json!({})).await);
    let again = payload(&tool(&w, &ada, &later, "design_brief", json!({})).await);
    assert_eq!(read["version"], again["version"], "{again}");
    let node = payload(&tool(&w, &ada, &later, "get_node", json!({"id": layer})).await);
    let md = node["markdown"].as_str().unwrap_or_else(|| panic!("{node}")).to_string();
    assert!(md.contains("- **usability**: Huruf besar"), "{md}");
    let edited = md.replace("- **usability**: Huruf besar _(said)_", "- **usability**: Huruf besar, kontras tinggi");
    assert_ne!(edited, md);
    tool(&w, &ada, &later, "run_command", json!({"command": "node.set", "params": {"ids": [layer], "props": {"markdown": edited}}})).await;
    let adopted = payload(&tool(&w, &ada, &later, "design_brief", json!({})).await);
    let usability = &adopted["brief"]["detail"]["usability"];
    assert_eq!(usability["value"], "Huruf besar, kontras tinggi", "{adopted}");
    assert_eq!(usability["via"], "editor");
    assert_eq!(usability["source"], "user");

    // A placeholder isn't an answer.
    assert!(failed(&tool(&w, &ada, &later, "design_brief", json!({"set": {"rules": "terserah"}})).await));

    // A frame named like a page counts as built; then the check comes.
    let home = tool(
        &w,
        &ada,
        &later,
        "run_command",
        json!({"command": "node.create", "params": {"type": "frame", "name": "Beranda — Desktop", "width": 1440, "height": 900}}),
    )
    .await;
    assert!(!failed(&home), "{home}");
    let after_home = payload(&tool(&w, &ada, &later, "design_brief", json!({})).await);
    assert_eq!(after_home["next"]["pages"], json!(["Kamar"]), "{after_home}");
    let id = payload(&home)["id"].clone();
    let checked = payload(&tool(&w, &ada, &later, "design_brief", json!({"set": {"built": {"Kamar": [id]}}, "source": "assumed"})).await);
    assert_eq!(checked["next"]["step"], "check", "{checked}");
    let audit = tool(&w, &ada, &later, "run_command", json!({"command": "proto.check", "params": {}})).await;
    assert!(!failed(&audit), "portal agents may check the prototype: {audit}");
    assert_eq!(built["next"]["step"], "build", "{built}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_viewer_reads_the_brief_but_only_editors_change_it_or_are_asked() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let a = initialize(&w, &ada).await;
    tool(&w, &ada, &a, "open_file", json!({"file": w.f.file})).await;
    assert!(!failed(&tool(&w, &ada, &a, "design_brief", json!({"set": {"purpose": "Kos"}})).await));

    let bo = token_for(&w, "bo@example.com").await;
    let b = initialize(&w, &bo).await;
    assert!(!failed(&tool(&w, &bo, &b, "open_file", json!({"file": w.f.file})).await));
    let read = payload(&tool(&w, &bo, &b, "design_brief", json!({})).await);
    assert_eq!(read["brief"]["core"]["purpose"]["value"], "Kos", "{read}");
    assert!(failed(&tool(&w, &bo, &b, "design_brief", json!({"set": {"purpose": "Hotel"}})).await));
    assert!(failed(&tool(&w, &bo, &b, "design_brief", json!({"mode": "autopilot"})).await));
    let q = json!({"questions": [{"id": "a", "question": "?", "options": [{"label": "x"}, {"label": "y"}]}]});
    assert!(failed(&tool(&w, &bo, &b, "ask_user", q).await));

    let cy = token_for(&w, "cy@example.com").await;
    let c = initialize(&w, &cy).await;
    assert!(failed(&tool(&w, &cy, &c, "design_brief", json!({"document": w.f.file})).await), "no access, no brief");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_first_build_with_an_empty_brief_is_reminded_once_and_a_systematic_brief_never() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await;
    let rect = json!({"commands": [{"command": "shape.rectangle", "params": {"x": 0, "y": 0, "width": 10, "height": 10}}]});
    let first = tool(&w, &ada, &s, "batch", rect.clone()).await;
    assert!(!failed(&first), "a reminder never fails the call: {first}");
    assert!(block_of(&first, "brief").is_some_and(|h| h.as_str().unwrap().contains("design_brief")), "{first}");
    let second = tool(&w, &ada, &s, "batch", rect.clone()).await;
    assert!(block_of(&second, "brief").is_none(), "once a session: {second}");

    tool(&w, &ada, &s, "design_brief", json!({"mode": "systematic"})).await;
    let fresh = initialize(&w, &ada).await;
    tool(&w, &ada, &fresh, "open_file", json!({"file": w.f.file})).await;
    let built = tool(&w, &ada, &fresh, "batch", rect).await;
    assert!(!failed(&built) && block_of(&built, "brief").is_none(), "{built}");

    // The guide and the task template are listed, and the build tools point to the brief.
    let resources = rpc(&w, &ada, &s, "resources/list", json!({})).await.to_string();
    assert!(resources.contains("bidtech://guide/design-brief"), "{resources}");
    let prompts = rpc(&w, &ada, &s, "prompts/list", json!({})).await.to_string();
    assert!(prompts.contains("design_from_brief"), "{prompts}");
    let got = rpc(&w, &ada, &s, "prompts/get", json!({"name": "design_from_brief", "arguments": {"idea": "aplikasi kos"}})).await;
    assert!(got["result"]["messages"][0]["content"]["text"].as_str().unwrap_or_default().contains("aplikasi kos"), "{got}");
    let tools = rpc(&w, &ada, &s, "tools/list", json!({})).await;
    assert!(tool_named(&tools, "batch").unwrap()["description"].as_str().unwrap().contains("design_brief"));
    // An agent learns the brief's fields from this text: a field added to FIELDS shows in it.
    let described = tool_named(&tools, "design_brief").unwrap()["description"].as_str().unwrap().to_string();
    let missing: Vec<&str> = bidtech_portal::brief::FIELDS.iter().map(|f| f.key).filter(|k| !described.contains(&format!("{k}: "))).collect();
    assert!(missing.is_empty(), "design_brief's description leaves out {missing:?}");
}

const ROUND: &str = r##"{"lang": "id", "questions": [
    {"id": "palette", "field": "palette", "question": "Warna?", "options": [
        {"label": "Teal tenang", "preview": {"type": "palette", "colors": ["#0F766E", "#F0FDFA"]}},
        {"label": "Biru profesional", "preview": {"type": "palette", "colors": ["#1D4ED8", "#EFF6FF"]}}]},
    {"id": "pages", "field": "pages", "kind": "multi", "question": "Halaman?", "options": [
        {"label": "Beranda"}, {"label": "Kamar"}, {"label": "Tagihan"}]},
    {"id": "name", "field": "appName", "kind": "text", "question": "Nama aplikasi?"}]}"##;

#[tokio::test(flavor = "multi_thread")]
async fn a_client_without_forms_gets_the_questions_as_numbered_text() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await;
    let tools = rpc(&w, &ada, &s, "tools/list", json!({})).await;
    assert!(tool_named(&tools, "ask_user").unwrap().get("_meta").is_none());
    assert!(tool_named(&tools, "brief_answers").is_none(), "only the form calls it");
    let asked = payload(&tool(&w, &ada, &s, "ask_user", serde_json::from_str(ROUND).unwrap()).await);
    assert_eq!(asked["via"], "text", "{asked}");
    let text = asked["text"].as_str().unwrap();
    assert!(text.contains("1. Warna?") && text.contains("A. Teal tenang") && text.contains("#0F766E"), "{text}");
    let six: Vec<Value> = (0..6).map(|i| json!({"id": format!("q{i}"), "question": "?", "kind": "text"})).collect();
    assert!(failed(&tool(&w, &ada, &s, "ask_user", json!({"questions": six})).await), "at most 5 a round");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_host_that_shows_apps_gets_the_form_and_its_answers_are_kept_once() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let apps = json!({"extensions": {"io.modelcontextprotocol/ui": {"mimeTypes": ["text/html;profile=mcp-app"]}}});
    let s = initialize_with(&w, &ada, apps).await;
    tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await;
    let tools = rpc(&w, &ada, &s, "tools/list", json!({})).await;
    assert_eq!(tool_named(&tools, "ask_user").unwrap()["_meta"]["ui"]["resourceUri"], "ui://bidtech/ask-form");
    assert_eq!(tool_named(&tools, "brief_answers").unwrap()["_meta"]["ui"]["visibility"], json!(["app"]));
    let listed = rpc(&w, &ada, &s, "resources/list", json!({})).await.to_string();
    assert!(listed.contains("ui://bidtech/ask-form"), "{listed}");
    let form = rpc(&w, &ada, &s, "resources/read", json!({"uri": "ui://bidtech/ask-form"})).await;
    assert_eq!(form["result"]["contents"][0]["mimeType"], "text/html;profile=mcp-app");
    let page = form["result"]["contents"][0]["text"].as_str().unwrap();
    assert!(page.contains("ui/initialize") && page.contains("brief_answers"), "the form talks to its host");
    assert!(!page.contains("src=\"http") && !page.contains("href=\"http"), "the form loads nothing from elsewhere");

    let asked = payload(&tool(&w, &ada, &s, "ask_user", serde_json::from_str(ROUND).unwrap()).await);
    assert_eq!(asked["via"], "form", "{asked}");
    let token = asked["ask"].as_str().unwrap().to_string();
    assert!(asked["text"].as_str().is_some(), "text to fall back on");

    assert!(failed(&tool(&w, &ada, &s, "brief_answers", json!({"ask": "made-up", "answers": {}})).await));
    let wrong = json!({"ask": token, "answers": {"palette": {"choices": ["Ungu"]}}});
    assert!(failed(&tool(&w, &ada, &s, "brief_answers", wrong).await), "not one of its options");
    let cy = token_for(&w, "cy@example.com").await;
    let c = initialize(&w, &cy).await;
    assert!(failed(&tool(&w, &cy, &c, "brief_answers", json!({"ask": token, "answers": {}})).await), "asked of someone else");

    let answers = json!({"ask": token, "answers": {
        "palette": {"choices": ["Teal tenang"]},
        "pages": {"choices": ["Beranda", "Tagihan"], "other": "Laporan"},
        "name": {"other": "KosKu"}}});
    let kept = tool(&w, &ada, &s, "brief_answers", answers.clone()).await;
    assert!(!failed(&kept), "a mistake didn't spend the token: {kept}");
    assert!(failed(&tool(&w, &ada, &s, "brief_answers", answers).await), "answered once");
    let brief = payload(&tool(&w, &ada, &s, "design_brief", json!({})).await);
    assert_eq!(brief["brief"]["identity"]["palette"]["source"], "chosen", "{brief}");
    assert!(brief["brief"]["identity"]["palette"]["value"].as_str().unwrap().contains("#0F766E"));
    assert_eq!(brief["brief"]["core"]["pages"]["value"], json!(["Beranda", "Tagihan", "Laporan"]));
    assert_eq!(brief["brief"]["identity"]["appName"]["source"], "user", "their own words");
    assert_eq!(brief["rounds"], 1);

    // Skipping the form puts the brief in autopilot.
    let again = payload(&tool(&w, &ada, &s, "ask_user", serde_json::from_str(ROUND).unwrap()).await);
    let skipped = payload(&tool(&w, &ada, &s, "brief_answers", json!({"ask": again["ask"], "skipped": true})).await);
    assert_eq!(skipped["mode"], "autopilot", "{skipped}");
    assert_eq!(payload(&tool(&w, &ada, &s, "design_brief", json!({})).await)["next"]["step"], "decide");
}

/// The next server-sent event's message on `body`, skipping keep-alive comments.
async fn next_event(body: &mut axum::body::BodyDataStream, buf: &mut String) -> Value {
    use futures_util::StreamExt as _;
    loop {
        if let Some(end) = buf.find("\n\n") {
            let event: String = buf.drain(..end + 2).collect();
            if let Some(data) = event.lines().find_map(|l| l.strip_prefix("data:")) {
                return serde_json::from_str(data.trim()).unwrap();
            }
            continue;
        }
        let chunk = tokio::time::timeout(std::time::Duration::from_secs(30), body.next()).await.expect("an event in time");
        buf.push_str(std::str::from_utf8(&chunk.expect("the stream goes on").unwrap()).unwrap());
    }
}

/// `ask_user` on a stream: the client's form request, answered with `reply`; the call's answer.
async fn elicited(w: &Web, token: &str, s: &str, reply: Value) -> (Value, Value) {
    let call = json!({"jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": {"name": "ask_user", "arguments": serde_json::from_str::<Value>(ROUND).unwrap()}});
    let r = Request::builder()
        .method(Method::POST)
        .uri("/mcp")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::ACCEPT, "application/json, text/event-stream")
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header("mcp-session-id", s)
        .body(Body::from(call.to_string()))
        .unwrap();
    let mut body = w.send(r).await.into_body().into_data_stream();
    let mut buf = String::new();
    let request = next_event(&mut body, &mut buf).await;
    assert_eq!(request["method"], "elicitation/create", "{request}");
    let answer = json!({"jsonrpc": "2.0", "id": request["id"], "result": reply});
    assert_eq!(post_json(w, "/mcp", &answer, Some(token), Some(s)).await.status(), StatusCode::ACCEPTED);
    (request, next_event(&mut body, &mut buf).await)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_that_draws_forms_is_asked_on_the_call_s_stream_and_its_answers_come_straight_back() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let both = json!({"elicitation": {}, "extensions": {"io.modelcontextprotocol/ui": {"mimeTypes": ["text/html;profile=mcp-app"]}}});
    let s = initialize_with(&w, &ada, both).await;
    tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await;
    let tools = rpc(&w, &ada, &s, "tools/list", json!({})).await;
    assert!(tool_named(&tools, "ask_user").unwrap().get("_meta").is_none(), "its own forms come first");

    let content = json!({"palette": "Biru profesional", "pages__0": true, "pages__2": true, "pages__other": "Laporan", "name": "KosKu"});
    let (request, done) = elicited(&w, &ada, &s, json!({"action": "accept", "content": content})).await;
    let schema = &request["params"]["requestedSchema"]["properties"];
    assert_eq!(schema["palette"]["enum"], json!(["Teal tenang", "Biru profesional"]));
    assert!(schema.get("palette__other").is_some() && schema.get("pages__1").is_some(), "{schema}");
    assert_eq!(done["id"], 9, "{done}");
    let out = payload(&done);
    assert_eq!(out["via"], "elicitation", "{out}");
    let brief = payload(&tool(&w, &ada, &s, "design_brief", json!({})).await);
    assert_eq!(brief["brief"]["identity"]["palette"]["source"], "chosen", "{brief}");
    assert_eq!(brief["brief"]["identity"]["palette"]["via"], "elicitation", "the person's own answer, provably");
    assert_eq!(brief["brief"]["core"]["pages"]["value"], json!(["Beranda", "Tagihan", "Laporan"]));
    let allowed = brief["roundsAllowed"].as_i64().unwrap();

    // Declining the client's form isn't a skip: the questions come back as text for the chat.
    let (_, declined) = elicited(&w, &ada, &s, json!({"action": "decline"})).await;
    let declined = payload(&declined);
    assert_eq!(declined["via"], "text", "{declined}");
    assert!(declined["text"].as_str().is_some_and(|t| !t.is_empty()), "{declined}");
    assert_eq!(payload(&tool(&w, &ada, &s, "design_brief", json!({})).await)["mode"], "guided");

    // Asking for more allows another round; choosing skip switches to autopilot.
    let (_, more) = elicited(&w, &ada, &s, json!({"action": "accept", "content": {"name": "KosKu", "__more": true}})).await;
    assert_eq!(payload(&more)["more"], true, "{more}");
    let brief = payload(&tool(&w, &ada, &s, "design_brief", json!({})).await);
    assert!(brief["roundsAllowed"].as_i64().unwrap() > allowed, "{brief}");
    let (_, skipped) = elicited(&w, &ada, &s, json!({"action": "accept", "content": {"__skip": true}})).await;
    assert_eq!(payload(&skipped)["mode"], "autopilot", "{skipped}");
}

/// Every text under the layer `id` in `doc`, in order.
fn texts_under(doc: &figcraft_collab::Document, id: figcraft_collab::NodeId) -> Vec<String> {
    doc.subtree(id).into_iter().filter_map(|n| Some(doc.node(n)?.kind.text()?.characters.clone())).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_screen_an_agent_copies_and_pastes_keeps_its_title_for_everyone() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    let mut a = join(&w.f.link(&w.f.file, &w.f.ticket(w.f.owner)), "Ada");
    pump(&mut [&mut a], "Ada in", |s| live(s[0]));
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    // A phone screen as an agent builds one: its top bar made a component in place, as
    // tidy_structure does, with the title in it, and content below.
    let built = tool(&w, &ada, &s, "batch", json!({"commands": [
        {"command": "node.create", "params": {"type": "frame", "name": "Beranda", "width": 390, "height": 844, "props": {"layoutMode": "VERTICAL"}}},
        {"command": "node.create", "params": {"type": "frame", "name": "Top bar", "parent": {"$step": 0}, "width": 390, "height": 56, "props": {"layoutMode": "HORIZONTAL"}}},
        {"command": "node.create", "params": {"type": "text", "name": "Title", "parent": {"$step": 1}, "characters": "Beranda"}},
        {"command": "component.create", "params": {"ids": [{"$step": 1}]}},
        {"command": "node.create", "params": {"type": "text", "name": "Body", "parent": {"$step": 0}, "characters": "Kamar tersedia"}}
    ]})).await;
    assert!(!failed(&built), "{built}");
    let home = figcraft_collab::NodeId(payload(&built)[0]["id"].as_u64().unwrap_or_else(|| panic!("{built}")));
    let pasted = tool(
        &w,
        &ada,
        &s,
        "batch",
        json!({"commands": [
            {"command": "edit.copy", "params": {"ids": [home.0]}},
            {"command": "select.set", "params": {"ids": []}},
            {"command": "edit.paste", "params": {}}
        ]}),
    )
    .await;
    assert!(!failed(&pasted), "{pasted}");
    let copy = figcraft_collab::NodeId(payload(&pasted)[2]["ids"][0].as_u64().unwrap_or_else(|| panic!("{pasted}")));
    let want = vec!["Beranda".to_string(), "Kamar tersedia".to_string()];
    pump(&mut [&mut a], "the copy at Ada with its title", |s| {
        let d = s[0].doc().unwrap();
        d.contains(copy) && texts_under(d, copy) == want
    });
    let doc = a.doc().unwrap();
    assert_eq!(texts_under(doc, home), want, "the original keeps its texts too");
}

#[tokio::test(flavor = "multi_thread")]
async fn writing_to_a_folder_is_refused_with_the_way_to_get_the_file() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let made = tool(&w, &ada, &s, "run_command", json!({"command": "shape.rectangle", "params": {"width": 30, "height": 30}})).await;
    let id = payload(&made)["id"].as_u64().unwrap();
    assert!(!failed(&tool(&w, &ada, &s, "run_command", json!({"command": "export.add", "params": {"ids": [id]}})).await));
    let r = tool(&w, &ada, &s, "export_assets", json!({"ids": [id], "dir": "/tmp/out"})).await;
    assert!(failed(&r), "{r}");
    assert!(r.to_string().contains("export_link"), "it names the way to a file: {r}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_recolours_every_layer_of_a_placed_group_in_two_calls() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    // An icon as placed: a frame of black vector layers.
    let made = tool(&w, &ada, &s, "batch", json!({"commands": [
        {"command": "node.create", "params": {"type": "frame", "name": "icon", "width": 24, "height": 24, "props": {"fills": []}}},
        {"command": "node.create", "params": {"type": "rectangle", "parent": {"$step": 0}, "width": 10, "height": 10, "props": {"fill": "#000000"}}},
        {"command": "node.create", "params": {"type": "ellipse", "parent": {"$step": 0}, "x": 12, "width": 10, "height": 10, "props": {"fill": "#000000"}}}
    ]})).await;
    assert!(!failed(&made), "{made}");
    let icon = payload(&made)[0]["id"].as_u64().unwrap();
    let colours = tool(&w, &ada, &s, "run_command", json!({"command": "selection.colors", "params": {"ids": [icon]}})).await;
    assert!(!failed(&colours), "{colours}");
    let targets = payload(&colours)["colors"][0]["targets"].clone();
    let set = tool(&w, &ada, &s, "run_command", json!({"command": "selection.setPaint", "params": {"targets": targets, "paint": "#1256AB"}})).await;
    assert!(!failed(&set), "{set}");
    let after = payload(&tool(&w, &ada, &s, "run_command", json!({"command": "selection.colors", "params": {"ids": [icon]}})).await);
    let list = after["colors"].as_array().unwrap();
    assert_eq!(list.len(), 1, "one colour left: {after}");
    let c = &list[0]["paint"]["color"];
    assert!(c["b"].as_f64().unwrap() > 0.6 && c["r"].as_f64().unwrap() < 0.1, "the new blue: {after}");
    assert_eq!(list[0]["targets"].as_array().map(Vec::len), Some(2), "on both layers: {after}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dry_run_batch_shows_its_results_and_leaves_the_file_alone() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let steps = json!([
        {"command": "node.create", "params": {"type": "frame", "name": "Trial", "width": 10, "height": 10}},
        {"command": "edit.duplicate", "params": {"ids": [{"$step": 0}]}},
        {"command": "node.set", "params": {"ids": [{"$step": 1}], "name": "Trial copy"}}
    ]);
    let tried = tool(&w, &ada, &s, "batch", json!({"commands": steps, "dryRun": true})).await;
    assert!(!failed(&tried), "{tried}");
    let r = payload(&tried);
    assert_eq!(r["dryRun"], json!(true), "{r}");
    assert_eq!(r["results"].as_array().map(Vec::len), Some(3), "{r}");
    assert_eq!(named(&w, &ada, &s, "Trial").await, 0, "nothing was made");
    // The same steps for real: the duplicate's lone id is what the reference took.
    let done = tool(&w, &ada, &s, "batch", json!({"commands": steps})).await;
    assert!(!failed(&done), "{done}");
    assert_eq!(named(&w, &ada, &s, "Trial copy").await, 1);
}

/// The text parts of a tool's answer, parsed: the payload first, then what the portal added.
fn parts(v: &Value) -> Vec<Value> {
    v["result"]["content"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).filter_map(|t| serde_json::from_str(t).ok()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_names_a_layer_by_its_path_and_the_answer_says_which_layer_changed() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let made = tool(
        &w,
        &ada,
        &s,
        "batch",
        json!({"commands": [
            {"command": "node.create", "params": {"type": "frame", "name": "Beranda", "width": 400, "height": 400}},
            {"command": "node.create", "params": {"type": "frame", "name": "Header", "parent": {"$step": 0}, "width": 400, "height": 80}},
            {"command": "node.create", "params": {"type": "text", "name": "Judul", "text": "Halo", "parent": {"$step": 1}}},
            {"command": "node.create", "params": {"type": "frame", "name": "Profil", "width": 400, "height": 400}},
            {"command": "node.create", "params": {"type": "text", "name": "Judul", "text": "Profil", "parent": {"$step": 3}}}
        ]}),
    )
    .await;
    assert!(!failed(&made), "{made}");
    let title = payload(&made)[2]["id"].as_u64().unwrap();

    let set = tool(&w, &ada, &s, "set_properties", json!({"ids": ["Beranda/Header/Judul"], "props": {"opacity": 0.5}})).await;
    assert!(!failed(&set), "{set}");
    let said = parts(&set).into_iter().find_map(|p| p.get("layers").cloned()).unwrap_or_else(|| panic!("the answer names the layers: {set}"));
    assert_eq!(said[0]["id"].as_u64(), Some(title), "{said}");
    assert_eq!(said[0]["path"], "Beranda/Header/Judul", "{said}");

    let both = tool(&w, &ada, &s, "set_properties", json!({"ids": ["Judul"], "props": {"opacity": 0.2}})).await;
    assert!(failed(&both), "two layers are called Judul: the call is refused, nothing guessed: {both}");
    assert!(both.to_string().contains("Profil/Judul"), "the refusal lists them: {both}");

    let found = payload(&tool(&w, &ada, &s, "find_nodes", json!({"name": "judul"})).await);
    let paths: Vec<&str> = found["layers"].as_array().unwrap().iter().filter_map(|l| l["path"].as_str()).collect();
    assert!(paths.contains(&"Beranda/Header/Judul") && paths.contains(&"Profil/Judul"), "find_nodes gives the paths: {found}");
}

#[tokio::test(flavor = "multi_thread")]
async fn lint_tells_an_agent_what_is_broken_on_its_screen() {
    let w = web();
    // The machine's fonts are indexed: the image installs the brand typefaces there, and a portal
    // that skipped them drew Plus Jakarta Sans and the others with a stand-in.
    assert!(figcraft_text::system_fonts_scanned(), "the portal indexes the fonts installed on its machine");
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let made = tool(&w, &ada, &s, "batch", json!({"commands": [
        {"command": "node.create", "params": {"type": "frame", "name": "Beranda", "width": 390, "height": 800}},
        {"command": "node.create", "params": {"type": "frame", "name": "Promo", "parent": {"$step": 0}, "x": 420, "width": 200, "height": 100}},
        {"command": "node.create", "params": {"type": "text", "text": "Sewa", "parent": {"$step": 0}, "y": 200, "props": {"fontFamily": "Nowhere Sans Zq"}}}
    ]})).await;
    assert!(!failed(&made), "{made}");
    let screen = payload(&made)[0]["id"].as_u64().unwrap();
    let lint = tool(&w, &ada, &s, "run_command", json!({"command": "design.lint", "params": {"ids": [screen]}})).await;
    assert!(!failed(&lint), "{lint}");
    let rules: Vec<String> = payload(&lint)["findings"].as_array().unwrap().iter().filter_map(|f| f["rule"].as_str().map(str::to_string)).collect();
    assert!(rules.iter().any(|r| r == "layout.outside-screen"), "the promo is beside the screen: {lint}");
    assert!(rules.iter().any(|r| r == "type.missing-font"), "the server lacks the font: {lint}");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_an_agent_copied_in_one_file_pastes_in_the_next() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let built = tool(
        &w,
        &ada,
        &s,
        "batch",
        json!({"commands": [
            {"command": "node.create", "params": {"type": "frame", "name": "Tombol", "width": 120, "height": 40, "props": {"fill": "#0F766E"}}},
            {"command": "component.create", "params": {"ids": [{"$step": 0}]}},
            {"command": "node.create", "params": {"type": "frame", "name": "Kartu", "x": 300, "width": 320, "height": 200}},
            {"command": "instance.create", "params": {"component": {"$step": 1}, "parent": {"$step": 2}}},
            // The main with the card that uses it.
            {"command": "edit.copy", "params": {"ids": [{"$step": 1}, {"$step": 2}]}}
        ]}),
    )
    .await;
    assert!(!failed(&built), "{built}");

    let made = tool(&w, &ada, &s, "create_file", json!({"name": "Salinan"})).await;
    let other = payload(&made)["id"].as_str().unwrap_or_else(|| panic!("{made}")).to_string();
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": other})).await));
    let pasted = tool(&w, &ada, &s, "run_command", json!({"command": "edit.paste", "params": {}})).await;
    assert!(!failed(&pasted), "the clipboard came along to the next file: {pasted}");
    let card = payload(&tool(&w, &ada, &s, "find_nodes", json!({"name": "Kartu"})).await);
    assert_eq!(card["layers"].as_array().map(Vec::len), Some(1), "{card}");
    let button = payload(&tool(&w, &ada, &s, "find_nodes", json!({"name": "Tombol"})).await);
    let kinds: Vec<&str> = button["layers"].as_array().unwrap().iter().filter_map(|l| l["type"].as_str()).collect();
    assert!(kinds.iter().any(|k| k.eq_ignore_ascii_case("instance")), "the button came as an instance: {button}");
    // The main came along with them, so the instance is of this file's copy of it, not missing.
    let comps = payload(&tool(&w, &ada, &s, "run_command", json!({"command": "component.list", "params": {}})).await);
    let main = comps.as_array().unwrap().iter().find(|c| c["name"] == "Tombol").unwrap_or_else(|| panic!("{comps}")).clone();
    assert_eq!(main["instances"], json!(1), "{comps}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_puts_a_screen_on_a_phone() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let made = tool(
        &w,
        &ada,
        &s,
        "batch",
        json!({"commands": [
            {"command": "node.create", "params": {"type": "frame", "name": "Beranda", "width": 402, "height": 874, "props": {"fill": "#FFFFFF"}}}
        ]}),
    )
    .await;
    let screen = payload(&made)[0]["id"].as_u64().unwrap_or_else(|| panic!("{made}"));
    let placed = tool(&w, &ada, &s, "run_command", json!({"command": "mockup.place", "params": {"device": "iphone", "screen": "Beranda"}})).await;
    assert!(!failed(&placed), "{placed}");
    let r = payload(&placed);
    assert_eq!(r["content"], "picture", "{r}");
    assert_ne!(r["id"].as_u64(), Some(screen), "a new layer beside the screen: {r}");
    let shot = tool(&w, &ada, &s, "screenshot", json!({"ids": [r["id"]]})).await;
    assert!(!failed(&shot), "the mockup draws: {shot}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ping_says_whether_the_session_is_alive_and_what_it_has_open() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    let before = payload(&tool(&w, &ada, &s, "ping", json!({})).await);
    assert_eq!(before["ok"], json!(true), "{before}");
    assert!(before["file"].is_null(), "nothing open yet: {before}");
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let after = payload(&tool(&w, &ada, &s, "ping", json!({})).await);
    assert_eq!(after["file"], json!(w.f.file), "{after}");
    assert!(after.get("saved").is_some(), "it says whether the changes are saved: {after}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_the_server_lost_goes_on_with_its_file_and_one_closed_on_purpose_does_not() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    // As after a restart: the server forgets the session, the client still has its id.
    assert!(w.forget_mcp(&s), "the session was open");
    let mut waited = 0;
    while w.mcp_open() > 0 && waited < 100 {
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        waited += 1;
    }
    let found = tool(&w, &ada, &s, "find_nodes", json!({})).await;
    assert!(!failed(&found), "the same id goes on: {found}");
    assert!(found.to_string().contains("opened"), "on the file the connection had open: {found}");

    // Closed by its client: it stays closed.
    let close =
        Request::builder().method(Method::DELETE).uri("/mcp").header(header::AUTHORIZATION, format!("Bearer {ada}")).header("mcp-session-id", &s);
    assert_eq!(w.send(close.body(Body::empty()).unwrap()).await.status(), StatusCode::NO_CONTENT);
    let call = json!({"jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": {"name": "ping", "arguments": {}}});
    assert_eq!(post_json(&w, "/mcp", &call, Some(&ada), Some(&s)).await.status(), StatusCode::NOT_FOUND);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_full_server_says_when_to_try_again() {
    let w = web_with(&[("PORTAL_MCP_SESSIONS", "1")], None);
    let ada = token_for(&w, "ada@example.com").await;
    let cy = token_for(&w, "cy@example.com").await;
    let _first = initialize(&w, &ada).await;
    let init = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "Claude Code"}}});
    let r = post_json(&w, "/mcp", &init, Some(&cy), None).await;
    assert_eq!(r.status(), StatusCode::SERVICE_UNAVAILABLE);
    let after: u64 = r.headers().get(header::RETRY_AFTER).and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).expect("Retry-After");
    assert!(after > 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_public_export_link_opens_for_anyone_with_it_and_is_shown_not_run() {
    let w = web();
    let ada = token_for(&w, "ada@example.com").await;
    let s = initialize(&w, &ada).await;
    assert!(!failed(&tool(&w, &ada, &s, "open_file", json!({"file": w.f.file})).await));
    let card = json!({"command": "node.create", "params": {"type": "rectangle", "name": "Card", "width": 40, "height": 30}});
    assert!(!failed(&tool(&w, &ada, &s, "batch", json!({"commands": [card]})).await));
    let made = tool(&w, &ada, &s, "export_link", json!({"format": "svg", "public": true})).await;
    assert!(!failed(&made), "{made}");
    let r = payload(&made);
    assert_eq!(r["public"], json!(true), "{r}");
    assert!(r["who"].as_str().unwrap_or_default().contains("anyone"), "it says who can open it: {r}");
    let path = r["url"].as_str().unwrap().strip_prefix(SITE).unwrap().to_string();

    // No sign-in, shown in place, kept from search engines, its scripts sandboxed.
    let got = w.get(&path, None).await;
    assert_eq!(got.status(), StatusCode::OK);
    let h = got.headers();
    assert!(h[header::CONTENT_DISPOSITION].to_str().unwrap().starts_with("inline"));
    assert!(h["x-robots-tag"].to_str().unwrap().contains("noindex"));
    assert!(h[header::CONTENT_SECURITY_POLICY].to_str().unwrap().contains("sandbox"));
    assert!(h[header::CACHE_CONTROL].to_str().unwrap().contains("no-transform"));
    // A private link's token isn't a public one, and the trash ends the public link.
    let private = payload(&tool(&w, &ada, &s, "export_link", json!({"format": "png"})).await);
    let token = private["url"].as_str().unwrap().rsplit('/').next().unwrap().to_string();
    assert_eq!(w.get(&format!("/p/{token}"), None).await.status(), StatusCode::NOT_FOUND);
    w.f.db.set_file_trashed(&w.f.file, true).unwrap();
    assert_eq!(w.get(&path, None).await.status(), StatusCode::NOT_FOUND);
}
