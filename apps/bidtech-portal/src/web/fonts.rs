//! The font library in the browser ([`crate::fonts`]): administrators add and delete fonts at
//! `/admin/fonts`; every signed-in person's editor loads them from `/fonts/{id}`.

use axum::Form;
use axum::extract::{Multipart, Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use maud::{Markup, html};
use serde::Deserialize;

use super::pages::{self, csrf, icon, page};
use super::{Problem, Shared, Signed, blocking, internal, no_store, see_other};
use crate::db::FontRow;
use crate::i18n::Lang;

/// `GET /admin/fonts`.
pub async fn list(State(app): State<Shared>, me: Signed) -> Result<Response, Problem> {
    me.admin_only()?;
    let db = app.db.clone();
    let fonts = blocking(move || db.fonts()).await?.map_err(internal)?;
    Ok(view(&me, &fonts, None, StatusCode::OK))
}

/// The weights to show a font in: a few common ones inside a variable font's range, or its one.
fn sample_weights(f: &FontRow) -> Vec<i64> {
    if f.weight_min == f.weight_max {
        return vec![f.weight_min];
    }
    let mut w: Vec<i64> = [300, 400, 600, 800].into_iter().filter(|w| (f.weight_min..=f.weight_max).contains(w)).collect();
    if w.is_empty() {
        w = vec![f.weight_min, f.weight_max];
    }
    w
}

/// How the font draws, in words: its style and weights.
fn shape(lang: Lang, f: &FontRow) -> String {
    if f.weight_min == f.weight_max {
        format!("{} · {}", f.style, f.weight_min)
    } else {
        lang.f("Variable · weights {}", &format!("{}–{}", f.weight_min, f.weight_max))
    }
}

fn card(lang: Lang, token: &str, f: &FontRow) -> Markup {
    let action = format!("/admin/font/{}", f.id);
    let ask_id = format!("delete-font-{}", f.id);
    let name = format!("{} {}", f.family, f.style);
    let ask = pages::Ask {
        id: &ask_id,
        question: &lang.f("Delete {}?", &name),
        detail: lang
            .t("A deleted font stays in use on the server until it restarts. Text that used it keeps its words and is drawn with another font."),
        action: &action,
        yes: lang.t("Delete"),
    };
    // Each card draws in its own font (the @font-face rules on the page); the family name is
    // the portal's own (`lib-<id>`), never the font's text.
    let face = format!("font-family: \"lib-{}\", system-ui, sans-serif;{}", f.id, if f.italic { " font-style: italic;" } else { "" });
    html! {
        li.item.font {
            div.specimen style=(face) aria-hidden="true" {
                span.aa { "Aa" }
                span.pangram { (lang.t("The quick brown fox jumps over the lazy dog")) }
                @if f.weight_min != f.weight_max {
                    span.weights { @for w in sample_weights(f) { span style={ "font-weight: " (w) } { (w) } } }
                }
            }
            div.meta {
                div {
                    strong.name { (f.family) }
                    span.sub { (shape(lang, f)) }
                    span.sub { (f.file_name) " · " (super::library::size(f.bytes)) " · " (pages::date(f.created)) }
                }
                div.acts {
                    (pages::confirm(
                        lang,
                        &ask,
                        html! { button.iconbtn type="button" popovertarget=(ask_id) aria-label=(lang.f("Delete {}", &name)) title=(lang.t("Delete")) { (icon("trash")) } },
                        html! { (csrf(token)) input type="hidden" name="action" value="delete"; },
                    ))
                }
            }
        }
    }
}

fn view(me: &Signed, fonts: &[FontRow], error: Option<&str>, status: StatusCode) -> Response {
    let lang = me.lang;
    let faces: String = fonts
        .iter()
        .map(|f| {
            format!(
                "@font-face {{ font-family: \"lib-{0}\"; src: url(\"/fonts/{0}\"); font-weight: {1} {2}; font-display: swap; }}\n",
                f.id, f.weight_min, f.weight_max
            )
        })
        .collect();
    let body = html! {
        @if !faces.is_empty() { style { (maud::PreEscaped(faces)) } }
        h1 { (lang.t("Fonts")) }
        p.muted.lead { (lang.t("Fonts here are used by everyone's editor, by the AI apps and by the pictures the portal makes, so designs look the same for everyone.")) }
        (pages::message(error, None))
        div.cards {
            details open[fonts.is_empty() || error.is_some()] {
                summary { span.ico { (icon("type")) } span { strong { (lang.t("Add a font")) } span.sub { (lang.t("TTF, OTF, TTC or OTC, up to 50 MB each")) } } }
                div.more {
                    form method="post" action="/admin/fonts" enctype="multipart/form-data" {
                        (csrf(&me.csrf))
                        label for="font-files" { (lang.t("Font files (TTF, OTF, TTC or OTC)")) }
                        input #font-files type="file" name="files" multiple required accept=".ttf,.otf,.ttc,.otc,font/ttf,font/otf,font/collection";
                        label.check { input type="checkbox" name="licence" value="1" required; span { (lang.t("Our licence lets us use these fonts on this server and share them with everyone in the organisation.")) } }
                        p { button type="submit" { (lang.t("Add")) } }
                    }
                }
            }
        }
        @if fonts.is_empty() {
            div.empty { (icon("type")) p { (lang.t("No fonts in the library yet.")) } p.muted { (lang.t("Add the typefaces your designs use, such as the brand font.")) } }
        } @else {
            h2 { (lang.f("In the library ({})", &fonts.len().to_string())) }
            ul.items.fonts role="list" { @for f in fonts { (card(lang, &me.csrf, f)) } }
        }
    };
    let mut r = (status, page(lang, lang.t("Fonts"), Some((&me.user.name, &me.csrf, me.user.admin)), body)).into_response();
    no_store(r.headers_mut());
    r
}

/// `POST /admin/fonts`: font files from the form.
pub async fn upload(State(app): State<Shared>, me: Signed, headers: HeaderMap, mut form: Multipart) -> Result<Response, Problem> {
    me.admin_only()?;
    let lang = me.lang;
    let too_big = || Problem::new(StatusCode::PAYLOAD_TOO_LARGE, lang.t("The font file is too large."));
    let (mut token, mut licence, mut files) = (String::new(), false, Vec::new());
    while let Some(field) = form.next_field().await.map_err(|_| too_big())? {
        match field.name() {
            Some("csrf") => token = field.text().await.unwrap_or_default(),
            Some("licence") => licence = field.text().await.unwrap_or_default() == "1",
            Some("files") => {
                let name = field.file_name().unwrap_or("").to_string();
                let bytes = field.bytes().await.map_err(|_| too_big())?;
                if !bytes.is_empty() {
                    files.push((name, bytes));
                }
            }
            _ => {}
        }
    }
    me.check(&token, &headers, &app)?;
    let refuse = |why: &str| -> Result<Response, Problem> { Err(Problem::new(StatusCode::BAD_REQUEST, why.to_string())) };
    if !licence {
        return refuse(lang.t("Confirm that your licence allows it."));
    }
    if files.is_empty() {
        return refuse(lang.t("Choose a file."));
    }
    let (a, user) = (app.clone(), me.user.id);
    let refused = blocking(move || -> Result<Vec<(String, &'static str)>, String> {
        let mut refused = Vec::new();
        for (name, bytes) in files {
            if let Err(why) = crate::fonts::add(&a.db, a.blobs.as_ref(), user, &name, &bytes)? {
                refused.push((name, why));
            }
        }
        Ok(refused)
    })
    .await?
    .map_err(internal)?;
    if refused.is_empty() {
        return Ok(see_other("/admin/fonts"));
    }
    let why: Vec<String> = refused.iter().map(|(n, w)| format!("{n}: {}", lang.t(w))).collect();
    let db = app.db.clone();
    let fonts = blocking(move || db.fonts()).await?.map_err(internal)?;
    Ok(view(&me, &fonts, Some(&why.join(" ")), StatusCode::BAD_REQUEST))
}

#[derive(Deserialize)]
pub struct Change {
    csrf: String,
    action: String,
}

/// `POST /admin/font/{id}`: delete.
pub async fn change(
    State(app): State<Shared>,
    me: Signed,
    headers: HeaderMap,
    Path(id): Path<String>,
    Form(f): Form<Change>,
) -> Result<Response, Problem> {
    me.admin_only()?;
    me.check(&f.csrf, &headers, &app)?;
    if f.action != "delete" {
        return Err(Problem::not_found(me.lang));
    }
    let (a, user) = (app.clone(), me.user.id);
    let done = blocking(move || crate::fonts::remove(&a.db, a.blobs.as_ref(), user, &id)).await?.map_err(internal)?;
    if done { Ok(see_other("/admin/fonts")) } else { Err(Problem::not_found(me.lang)) }
}

/// `GET /fonts/{id}`: a library font, for any signed-in person's editor. Its id names these bytes
/// only, so browsers keep it.
#[derive(Deserialize, Default)]
pub struct FontQuery {
    /// A prototype link's code: its page loads the fonts without anyone signed in.
    p: Option<String>,
}

/// `GET /fonts/{id}`: a font of the library, for the signed-in, a file's guests and the pages of
/// prototype links (the fonts their designs are set in).
pub async fn file(
    State(app): State<Shared>,
    me: Result<Signed, Response>,
    lang: Lang,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(q): Query<FontQuery>,
) -> Result<Response, Problem> {
    let signed = me.is_ok();
    let a = app.clone();
    let found = blocking(move || -> Result<Option<Vec<u8>>, String> {
        let allowed = signed || a.guest(&headers)?.is_some() || q.p.as_deref().map(|c| a.db.proto_link(c)).transpose()?.flatten().is_some();
        if !allowed || a.db.font(&id)?.is_none() {
            return Ok(None);
        }
        a.blobs.get(&crate::fonts::blob_key(&id))
    })
    .await?
    .map_err(internal)?;
    let Some(bytes) = found else { return Err(Problem::not_found(lang)) };
    let mut r = bytes.into_response();
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=31536000, immutable"));
    Ok(r)
}
