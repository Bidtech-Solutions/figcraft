//! `/mcp`: the MCP Streamable HTTP endpoint. Every request carries an OAuth access token; a
//! session starts with `initialize` and is named by the `Mcp-Session-Id` header after it. A tool
//! call's answer comes as one server-sent event when the client accepts them (with keep-alives
//! while it runs), else as plain JSON. While a streamed tool call runs, the server may send the
//! client requests of its own on that stream (a form of questions, `elicitation/create`); the
//! client posts its answer, which goes to the waiting call. The portal opens no other stream (GET
//! is refused).

use std::time::Duration;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};

use super::oauth::resource_metadata_url;
use super::{Shared, blocking};
use crate::db::OAuthGrant;
use crate::mcp::Sessions;

const SESSION: &str = "mcp-session-id";
/// The longest a request waits for its worker (a large render or batch).
const ANSWER: Duration = Duration::from_secs(300);
/// How often a streamed answer sends a keep-alive comment while it waits.
const KEEP_ALIVE: Duration = Duration::from_secs(10);

fn rpc_error(status: StatusCode, code: i64, message: &str) -> Response {
    (status, axum::Json(json!({"jsonrpc": "2.0", "id": null, "error": {"code": code, "message": message}}))).into_response()
}

/// How long a client waits before trying again when the server is full.
const RETRY_AFTER_SECS: u64 = 30;

/// The server is full: try again after [`RETRY_AFTER_SECS`] (said in the header and the message).
fn busy(message: &str) -> Response {
    let mut r = rpc_error(StatusCode::SERVICE_UNAVAILABLE, -32000, &format!("{message} (retry after {RETRY_AFTER_SECS} seconds)"));
    r.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from(RETRY_AFTER_SECS));
    r
}

fn unauthorized(app: &Shared, error: Option<&str>) -> Response {
    let mut v = format!("Bearer resource_metadata=\"{}\", scope=\"figcraft\"", resource_metadata_url(app));
    if let Some(e) = error {
        v.push_str(&format!(", error=\"{e}\""));
    }
    let mut r = rpc_error(StatusCode::UNAUTHORIZED, -32001, "sign in through OAuth first");
    if let Ok(h) = HeaderValue::from_str(&v) {
        r.headers_mut().insert(header::WWW_AUTHENTICATE, h);
    }
    r
}

/// The grant the request's bearer token stands for. `Err`: the answer to send instead.
async fn grant_of(app: &Shared, headers: &HeaderMap) -> Result<OAuthGrant, Box<Response>> {
    // A page on another site must not drive an agent session from someone's browser.
    if let Some(o) = headers.get(header::ORIGIN)
        && o.to_str().map_or(true, |o| o != app.cfg.public_url)
    {
        return Err(Box::new(rpc_error(StatusCode::FORBIDDEN, -32600, "requests from other sites are refused")));
    }
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer ")))
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string);
    let Some(token) = token else { return Err(Box::new(unauthorized(app, None))) };
    let db = app.db.clone();
    match blocking(move || db.token_grant(&token, "access")).await {
        Ok(Ok(Some(g))) => Ok(g),
        Ok(Ok(None)) => Err(Box::new(unauthorized(app, Some("invalid_token")))),
        Ok(Err(e)) => Err(Box::new(super::internal(e).into_response())),
        Err(p) => Err(Box::new(p.into_response())),
    }
}

fn session_of(headers: &HeaderMap) -> Option<String> {
    headers.get(SESSION).and_then(|v| v.to_str().ok()).map(str::to_string)
}

pub async fn post(State(app): State<Shared>, headers: HeaderMap, body: Bytes) -> Response {
    let grant = match grant_of(&app, &headers).await {
        Ok(g) => g,
        Err(r) => return *r,
    };
    if let Some(v) = headers.get("mcp-protocol-version").and_then(|v| v.to_str().ok())
        && !figcraft_mcp::SUPPORTED_VERSIONS.contains(&v)
    {
        return rpc_error(StatusCode::BAD_REQUEST, -32600, "unsupported MCP-Protocol-Version");
    }
    let Ok(msg) = serde_json::from_slice::<Value>(&body) else { return rpc_error(StatusCode::BAD_REQUEST, -32700, "the body isn't JSON") };
    if !msg.is_object() {
        return rpc_error(StatusCode::BAD_REQUEST, -32600, "send one JSON-RPC message per request");
    }
    // The client's answer to a request the server sent it during a tool call.
    if msg.get("method").is_none()
        && (msg.get("result").is_some() || msg.get("error").is_some())
        && let Some(session) = session_of(&headers)
        && app.mcp.respond(&session, grant.id, msg.clone())
    {
        return StatusCode::ACCEPTED.into_response();
    }
    let initialize = msg.get("method").and_then(Value::as_str) == Some("initialize");
    let (id, new) = match (session_of(&headers), initialize) {
        (Some(id), _) => (id, false),
        (None, true) => match Sessions::start(&app, grant.user, grant.id) {
            Ok(id) => (id, true),
            Err(e) => return busy(&e),
        },
        (None, false) => return rpc_error(StatusCode::BAD_REQUEST, -32600, "no Mcp-Session-Id: start with initialize"),
    };
    // A tool call can take minutes (a large render or batch). Answered as server-sent events, the
    // connection carries a keep-alive comment every few seconds meanwhile, so proxies on the way
    // (Traefik, the connector's own) don't close it as idle.
    let streams = headers.get(header::ACCEPT).and_then(|v| v.to_str().ok()).is_some_and(|a| a.contains("text/event-stream"));
    let tool_call = msg.get("method").and_then(Value::as_str) == Some("tools/call");
    let request_id = msg.get("id").cloned().unwrap_or(Value::Null);
    let stream = streams && tool_call && !new;
    let (events, queued) = tokio::sync::mpsc::unbounded_channel::<Value>();
    // A session the server doesn't know (the portal restarted since, or it ended) starts again
    // under the same id, on the file the connection opened last, so the client goes on.
    if !new && !app.mcp.has(&id, grant.id) {
        match Sessions::resume(&app, grant.user, grant.id, &id) {
            Ok(()) => log::info!("mcp: a session the server didn't know started again for connection {}", grant.id),
            Err(e) if e.contains("too many") => return busy(&e),
            Err(_) => {}
        }
    }
    let Some(answer) = app.mcp.send(&id, grant.id, msg, stream.then(|| events.clone())) else {
        return rpc_error(StatusCode::NOT_FOUND, -32001, "no such session: start again with initialize");
    };
    if stream {
        tokio::spawn(async move {
            let v = match tokio::time::timeout(ANSWER, answer).await {
                Ok(Ok(Some(v))) => v,
                Ok(Ok(None)) => {
                    json!({"jsonrpc": "2.0", "id": request_id, "error": {"code": -32603, "message": "the request failed on the server"}})
                }
                // The worker went away with the request (the portal restarted, or the session
                // ended): a new session is the way on.
                Ok(Err(_)) => json!({"jsonrpc": "2.0", "id": request_id, "error": {"code": -32001,
                    "message": "the agent session ended on the server: start again with initialize (reconnect the connector)"}}),
                Err(_) => json!({"jsonrpc": "2.0", "id": request_id, "error": {"code": -32000, "message": "the request took too long"}}),
            };
            let _ = events.send(v);
        });
        // The server's requests to the client while the call runs, then its answer, which ends
        // the stream.
        let messages = futures_util::stream::unfold((queued, false), |(mut queued, done)| async move {
            if done {
                return None;
            }
            let v = queued.recv().await?;
            let last = v.get("method").is_none();
            Some((Ok::<_, std::convert::Infallible>(Event::default().event("message").data(v.to_string())), (queued, last)))
        });
        let mut r = Sse::new(messages).keep_alive(KeepAlive::new().interval(KEEP_ALIVE)).into_response();
        r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        // Nginx-style proxies would otherwise hold the events back.
        r.headers_mut().insert("x-accel-buffering", HeaderValue::from_static("no"));
        return r;
    }
    let reply = match tokio::time::timeout(ANSWER, answer).await {
        Ok(Ok(r)) => r,
        Ok(Err(_)) => {
            return rpc_error(
                StatusCode::NOT_FOUND,
                -32001,
                "the agent session ended on the server: start again with initialize (reconnect the connector)",
            );
        }
        Err(_) => return rpc_error(StatusCode::GATEWAY_TIMEOUT, -32000, "the request took too long"),
    };
    let mut r = match reply {
        Some(v) => (StatusCode::OK, axum::Json(v)).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    };
    if new && let Ok(h) = HeaderValue::from_str(&id) {
        r.headers_mut().insert(SESSION, h);
    }
    r
}

/// The portal opens no stream of its own.
pub async fn get() -> Response {
    let mut r = StatusCode::METHOD_NOT_ALLOWED.into_response();
    r.headers_mut().insert(header::ALLOW, HeaderValue::from_static("POST, DELETE"));
    r
}

pub async fn delete(State(app): State<Shared>, headers: HeaderMap) -> Response {
    let grant = match grant_of(&app, &headers).await {
        Ok(g) => g,
        Err(r) => return *r,
    };
    match session_of(&headers) {
        Some(id) if app.mcp.end(&id, grant.id) => StatusCode::NO_CONTENT.into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}
