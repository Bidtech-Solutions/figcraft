//! `/mcp`: the MCP Streamable HTTP endpoint. Every request carries an OAuth access token; a
//! session starts with `initialize` and is named by the `Mcp-Session-Id` header after it. Answers
//! are plain JSON (no server-sent events: the portal never calls the client first).

use std::time::Duration;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};

use super::oauth::resource_metadata_url;
use super::{Shared, blocking};
use crate::db::OAuthGrant;
use crate::mcp::Sessions;

const SESSION: &str = "mcp-session-id";
/// The longest a request waits for its worker (a large render or batch).
const ANSWER: Duration = Duration::from_secs(300);

fn rpc_error(status: StatusCode, code: i64, message: &str) -> Response {
    (status, axum::Json(json!({"jsonrpc": "2.0", "id": null, "error": {"code": code, "message": message}}))).into_response()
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
    let initialize = msg.get("method").and_then(Value::as_str) == Some("initialize");
    let (id, new) = match (session_of(&headers), initialize) {
        (Some(id), _) => (id, false),
        (None, true) => match Sessions::start(&app, grant.user, grant.id) {
            Ok(id) => (id, true),
            Err(e) => return rpc_error(StatusCode::SERVICE_UNAVAILABLE, -32000, &e),
        },
        (None, false) => return rpc_error(StatusCode::BAD_REQUEST, -32600, "no Mcp-Session-Id: start with initialize"),
    };
    let Some(answer) = app.mcp.send(&id, grant.id, msg) else {
        return rpc_error(StatusCode::NOT_FOUND, -32001, "no such session: start again with initialize");
    };
    let reply = match tokio::time::timeout(ANSWER, answer).await {
        Ok(Ok(r)) => r,
        _ => return rpc_error(StatusCode::GATEWAY_TIMEOUT, -32000, "the request took too long"),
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
