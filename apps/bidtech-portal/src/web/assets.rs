//! The pages' own files: FigCraft's app icon (`assets/app-icon`, the project's own artwork under
//! its licence) and the typefaces FigCraft's interface uses, from the craft-fonts built into this
//! binary (`CRAFT_FONTS_DIR` at build time, as the editor's). Without them the pages fall back to
//! the system's fonts and these answer 404.

use axum::extract::Path;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

const LOGO: &[u8] = include_bytes!("../../../../assets/app-icon/figcraft-64.png");
/// Bidtech's logo (Bidtech's own mark; see ATTRIBUTION.md).
const BIDTECH: &[u8] = include_bytes!("../../assets/bidtech-logo.webp");
/// The marks of the AI apps people connect (their owners' trademarks; see ATTRIBUTION.md).
const CLAUDE: &[u8] = include_bytes!("../../assets/apps/claude.svg");
const CODEX: &[u8] = include_bytes!("../../assets/apps/codex.svg");
const GEMINI: &[u8] = include_bytes!("../../assets/apps/gemini.svg");

/// A day: the files change only with a new release.
const CACHE: &str = "public, max-age=86400";

fn file(bytes: &'static [u8], kind: &'static str) -> Response {
    let mut r = bytes.into_response();
    r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static(CACHE));
    r
}

pub async fn logo() -> Response {
    file(LOGO, "image/png")
}

pub async fn bidtech() -> Response {
    file(BIDTECH, "image/webp")
}

/// The mark for an app named `client_name`: which AI app it is, by its name (Claude when unknown).
pub fn app_mark(client_name: &str) -> &'static str {
    let n = client_name.to_lowercase();
    if n.contains("codex") || n.contains("openai") || n.contains("chatgpt") {
        "codex"
    } else if n.contains("gemini") || n.contains("google") {
        "gemini"
    } else {
        "claude"
    }
}

pub async fn app_logo(Path(name): Path<String>) -> Response {
    let bytes = match name.as_str() {
        "claude.svg" => CLAUDE,
        "codex.svg" => CODEX,
        "gemini.svg" => GEMINI,
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    let mut r = file(bytes, "image/svg+xml");
    // Pictures only: an SVG opened on its own runs nothing.
    r.headers_mut().insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'none'; style-src 'unsafe-inline'"));
    r
}

/// The face a font name stands for, as (family, style).
fn face(name: &str) -> Option<(&'static str, &'static str)> {
    match name {
        "inter-regular" => Some(("Inter", "Regular")),
        "inter-semibold" => Some(("Inter", "SemiBold")),
        "archivo-semibold" => Some(("Archivo", "SemiBold")),
        _ => None,
    }
}

/// The file's media type, from its first bytes.
fn font_kind(bytes: &[u8]) -> &'static str {
    match bytes.get(..4) {
        Some(b"OTTO") => "font/otf",
        Some(b"wOF2") => "font/woff2",
        Some(b"wOFF") => "font/woff",
        _ => "font/ttf",
    }
}

pub async fn font(Path(name): Path<String>) -> Response {
    let found = face(&name).and_then(|(family, style)| figcraft_text::CRAFT_FONTS.iter().find(|f| f.family == family && f.style == style));
    match found {
        Some(f) => file(f.bytes, font_kind(f.bytes)),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}
