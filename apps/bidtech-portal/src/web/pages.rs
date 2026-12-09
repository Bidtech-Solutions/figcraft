//! The pages' frame and shared pieces, in FigCraft's own look: its home screen's tab bar and
//! sidebar, its theme colours (light or dark with the system) and its typefaces (Inter, and Archivo
//! for the wordmark, served from the fonts built into the portal, [`super::assets`]). Text is
//! escaped by maud; text meets 4.5:1 and control edges 3:1 on their backgrounds in both themes;
//! every control is a native form element, so keyboards and screen readers work.

use maud::{DOCTYPE, Markup, PreEscaped, html};

use crate::i18n::Lang;
use crate::roles::Role;

/// FigCraft's theme tokens (`crates/ui-egui/src/theme.rs`): light, and dark with the system.
/// Error text and field edges are the only colours of our own, picked for contrast (`--bad`
/// 5.8:1 and 6.1:1, `--field-line` 3.7:1 and 3.3:1).
const STYLE: &str = r#"
@font-face { font-family: "FigCraft Inter"; src: url(/static/fonts/inter-regular); font-weight: 400; font-display: swap; }
@font-face { font-family: "FigCraft Inter"; src: url(/static/fonts/inter-semibold); font-weight: 600; font-display: swap; }
@font-face { font-family: "FigCraft Archivo"; src: url(/static/fonts/archivo-semibold); font-weight: 600; font-display: swap; }
:root { color-scheme: light dark;
  --bg: #ffffff; --panel: #ffffff; --canvas: #f5f5f5; --line: #e6e6e6; --line-strong: #d9d9d9; --fg: #1e1e1e; --muted: #6e6e6e;
  --hover: #f5f5f5; --field: #f5f5f5; --field-line: #848484; --brand: #02da96; --brand-hover: #00ad78; --on-brand: #07352a;
  --link: #007a56; --selected: #e0fbf1; --bad: #c5221f; --tabbar: #e8e8e8; --tab: #ffffff; --focus: #007a56; }
@media (prefers-color-scheme: dark) { :root {
  --bg: #2c2c2c; --panel: #2c2c2c; --canvas: #1e1e1e; --line: #444444; --line-strong: #555555; --fg: #ffffff; --muted: #d0d0d0;
  --hover: #383838; --field: #383838; --field-line: #888888; --brand: #02da96; --brand-hover: #52e9b7; --on-brand: #07352a;
  --link: #52e9b7; --selected: #164236; --bad: #ff8a70; --tabbar: #1e1e1e; --tab: #2c2c2c; --focus: #02da96; } }
* { box-sizing: border-box; }
body { margin: 0; font: 13px/1.5 "FigCraft Inter", Inter, system-ui, -apple-system, "Segoe UI", sans-serif; background: var(--bg); color: var(--fg); }
a { color: var(--link); }
:focus-visible { outline: 2px solid var(--focus); outline-offset: 2px; }
.sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
.skip { position: absolute; left: -999px; z-index: 9; } .skip:focus { left: 1rem; top: .5rem; background: var(--bg); padding: .3rem .6rem; }
svg.i { width: 18px; height: 18px; flex: none; fill: none; stroke: currentColor; stroke-width: 1.6; stroke-linecap: round; stroke-linejoin: round; }

.topbar { height: 40px; display: flex; align-items: stretch; background: var(--tabbar); border-bottom: 1px solid var(--line); }
.hometab { width: 56px; display: flex; align-items: center; justify-content: center; background: var(--tab); color: var(--fg); border-right: 1px solid var(--line); }
.topbar .right { margin-left: auto; display: flex; gap: 12px; align-items: center; padding: 0 12px; }
.topbar form { margin: 0; }
.shell { display: grid; grid-template-columns: 240px minmax(0, 1fr); min-height: calc(100vh - 41px); }
.side { border-right: 1px solid var(--line); padding: 16px 10px; display: flex; flex-direction: column; gap: 2px; background: var(--panel);
  position: sticky; top: 0; align-self: start; height: calc(100vh - 41px); overflow-y: auto; }
.brandmark { display: flex; align-items: center; gap: 10px; padding: 2px 8px 14px; color: var(--fg); text-decoration: none; }
.brandmark img { width: 32px; height: 32px; border-radius: 6px; }
.wordmark { font: 600 20px/1 "FigCraft Archivo", "FigCraft Inter", system-ui, sans-serif; letter-spacing: -.01em; }
.wordmark span { color: var(--link); }
.side form { margin: 0 0 10px; }
.side input[type=search] { width: 100%; min-width: 0; }
.side a.nav { display: flex; align-items: center; gap: 10px; padding: 8px 10px; border-radius: 6px; color: var(--fg); text-decoration: none; }
.side a.nav:hover { background: var(--hover); }
.side a.nav[aria-current=page] { background: var(--selected); }
.side .group { margin: 16px 10px 4px; color: var(--muted); font-size: 11px; font-weight: 600; letter-spacing: .04em; text-transform: uppercase; }
.side .bottom { margin-top: auto; padding-top: 8px; border-top: 1px solid var(--line); }
main { padding: 28px 40px 48px; max-width: 1240px; }

h1 { font-size: 22px; font-weight: 600; margin: 2px 0 20px; }
h2 { font-size: 15px; font-weight: 600; margin: 28px 0 12px; }
label { display: block; margin: 10px 0 4px; color: var(--fg); }
input[type=text], input[type=email], input[type=password], input[type=search], select {
  font: inherit; padding: 7px 10px; border: 1px solid var(--field-line); border-radius: 6px; background: var(--field); color: var(--fg); min-width: 16rem; max-width: 100%; }
input[type=file] { font: inherit; color: var(--fg); max-width: 100%; }
button, .button { font: 600 13px/1.4 inherit; font-family: inherit; padding: 7px 14px; border-radius: 6px; border: 1px solid var(--brand); background: var(--brand); color: var(--on-brand); cursor: pointer; text-decoration: none; display: inline-block; }
button:hover, .button:hover { background: var(--brand-hover); border-color: var(--brand-hover); }
button.quiet { background: transparent; color: var(--fg); border-color: var(--field-line); font-weight: 400; }
button.quiet:hover { background: var(--hover); }
table { width: 100%; border-collapse: collapse; }
th, td { text-align: left; padding: 8px 10px; border-bottom: 1px solid var(--line); vertical-align: middle; }
th { color: var(--muted); font-weight: 600; }
.row { display: flex; gap: 10px; flex-wrap: wrap; align-items: end; margin: 6px 0; }
.row label { margin: 0 0 4px; }
.panel { background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 16px 20px; margin: 16px 0; }
.muted { color: var(--muted); }
.error { color: var(--bad); font-weight: 600; }
.note { border-left: 3px solid var(--brand); padding: 6px 12px; background: var(--canvas); border-radius: 0 6px 6px 0; }
.crumbs { margin: 0 0 6px; color: var(--muted); }
code.link { word-break: break-all; user-select: all; }

.cards { display: grid; grid-template-columns: repeat(auto-fill, minmax(230px, 1fr)); gap: 16px; margin: 0 0 32px; align-items: start; }
.cards form { margin: 0; }
.card, .cards summary { width: 100%; display: flex; gap: 14px; align-items: center; padding: 18px; border: 1px solid var(--line); border-radius: 8px;
  background: var(--panel); color: var(--fg); font: inherit; text-align: left; cursor: pointer; list-style: none; }
.cards summary::-webkit-details-marker { display: none; }
.card:hover, .cards summary:hover { background: var(--hover); border-color: var(--line-strong); }
.card .ico, .cards summary .ico { width: 40px; height: 40px; border-radius: 8px; background: var(--brand); color: var(--on-brand); display: grid; place-items: center; flex: none; }
.card strong, .cards summary strong { display: block; font-size: 14px; font-weight: 600; }
.card .sub, .cards summary .sub { display: block; color: var(--muted); font-weight: 400; }
.cards details[open] summary { border-radius: 8px 8px 0 0; }
.cards details .more { border: 1px solid var(--line); border-top: 0; border-radius: 0 0 8px 8px; padding: 4px 18px 16px; background: var(--panel); }
.cards details .more input[type=text] { min-width: 0; width: 100%; }

.items { list-style: none; padding: 0; margin: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); gap: 16px; }
.item { position: relative; border: 1px solid var(--line); border-radius: 8px; overflow: hidden; background: var(--panel); }
.item:hover { border-color: var(--line-strong); }
.item .thumb { aspect-ratio: 16 / 10; background: var(--canvas); display: grid; place-items: center; color: var(--muted); border-bottom: 1px solid var(--line); }
.item .thumb svg.i { width: 36px; height: 36px; stroke-width: 1.2; }
.item .meta { padding: 10px 12px; display: flex; gap: 8px; align-items: start; }
.item .meta div { flex: 1; min-width: 0; }
.item a.name { color: var(--fg); font-weight: 600; text-decoration: none; display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.item a.name::after { content: ""; position: absolute; inset: 0; }
.item a.name:focus-visible { outline: none; }
.item:has(a.name:focus-visible) { outline: 2px solid var(--focus); outline-offset: 2px; }
.item .sub { color: var(--muted); }
.item a.act { position: relative; z-index: 1; color: var(--link); white-space: nowrap; }

.center { min-height: 100vh; display: grid; place-items: center; padding: 24px; background: var(--canvas); }
.authbox { width: min(420px, 100%); background: var(--panel); border: 1px solid var(--line); border-radius: 12px; padding: 28px 32px; }
.authbox .brandmark { padding: 0 0 18px; }
.authbox input[type=text], .authbox input[type=email], .authbox input[type=password] { width: 100%; min-width: 0; }
.authbox.wide { width: min(640px, 100%); }
@media (max-width: 760px) { .shell { grid-template-columns: 1fr; } .side { border-right: 0; border-bottom: 1px solid var(--line); position: static; height: auto; } main { padding: 20px 16px 40px; } }
"#;

/// A line icon of our own (24-unit grid), hidden from screen readers: the text beside it names it.
pub fn icon(name: &str) -> Markup {
    let paths = match name {
        "home" => r#"<path d="M4 11.5 12 5l8 6.5"/><path d="M6.5 10v9h11v-9"/><path d="M10 19v-5h4v5"/>"#,
        "file" => r#"<path d="M7 3.5h7l4 4V20.5H7z"/><path d="M14 3.5v4h4"/>"#,
        "design" => r#"<path d="M5 19l3.5-1 9-9a1.8 1.8 0 0 0-2.5-2.5l-9 9z"/><path d="M14 8.5l1.5 1.5"/>"#,
        "board" => r#"<rect x="4.5" y="4.5" width="15" height="15" rx="2"/><path d="M8 9h8M8 12.5h8M8 16h5"/>"#,
        "folder" => r#"<path d="M3.5 7.5a2 2 0 0 1 2-2h4l2 2h7a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z"/>"#,
        "import" => r#"<path d="M12 4v11"/><path d="M7.5 10.5 12 15l4.5-4.5"/><path d="M5 19.5h14"/>"#,
        "trash" => r#"<path d="M5 7h14"/><path d="M9.5 7V4.5h5V7"/><path d="M7 7l1 12.5h8L17 7"/>"#,
        "people" => {
            r#"<circle cx="9" cy="9" r="3"/><path d="M3.5 19a5.5 5.5 0 0 1 11 0"/><circle cx="17" cy="9.5" r="2.4"/><path d="M15.5 14.2A4.5 4.5 0 0 1 21 18.5"/>"#
        }
        "teams" => {
            r#"<circle cx="12" cy="7.5" r="2.6"/><circle cx="6" cy="15" r="2.3"/><circle cx="18" cy="15" r="2.3"/><path d="M10 10l-2.4 3M14 10l2.4 3M8.3 15h7.4"/>"#
        }
        "log" => r#"<path d="M6 4.5h12v15H6z"/><path d="M9 9h6M9 12h6M9 15h4"/>"#,
        "account" => r#"<circle cx="12" cy="9" r="3.5"/><path d="M5 20a7 7 0 0 1 14 0"/>"#,
        "apps" => {
            r#"<rect x="4.5" y="4.5" width="6" height="6" rx="1.2"/><rect x="13.5" y="4.5" width="6" height="6" rx="1.2"/><rect x="4.5" y="13.5" width="6" height="6" rx="1.2"/><path d="M16.5 13.5v6M13.5 16.5h6"/>"#
        }
        "share" => {
            r#"<circle cx="7" cy="12" r="2.5"/><circle cx="17" cy="6.5" r="2.5"/><circle cx="17" cy="17.5" r="2.5"/><path d="M9.2 10.8l5.6-3M9.2 13.2l5.6 3"/>"#
        }
        _ => "",
    };
    html! { (PreEscaped(format!(r#"<svg class="i" viewBox="0 0 24 24" aria-hidden="true" focusable="false">{paths}</svg>"#))) }
}

/// FigCraft's mark and wordmark, linking home.
fn brand() -> Markup {
    html! {
        a.brandmark href="/" {
            img src="/static/logo.png" alt="" width="32" height="32";
            span.wordmark { "Fig" span { "Craft" } }
            span.sr { " Bidtech" }
        }
    }
}

fn head(title: &str) -> Markup {
    html! {
        head {
            meta charset="utf-8";
            meta name="viewport" content="width=device-width, initial-scale=1";
            meta name="referrer" content="same-origin";
            title { (title) " · FigCraft Bidtech" }
            link rel="icon" href="/static/logo.png";
            style { (PreEscaped(STYLE)) }
        }
    }
}

/// A link in the sidebar; the page whose title is its label is the current one.
fn nav(href: &str, label: &str, icon_name: &str, title: &str) -> Markup {
    html! {
        a.nav href=(href) aria-current=[(label == title).then_some("page")] { (icon(icon_name)) span { (label) } }
    }
}

/// A whole page. `who`: the signed-in person's name, CSRF token and whether they administer the
/// portal; without it the page is a sign-in style box (sign-in, invites, errors).
pub fn page(lang: Lang, title: &str, who: Option<(&str, &str, bool)>, body: Markup) -> Markup {
    html! {
        (DOCTYPE)
        html lang=(lang.code()) {
            (head(title))
            body {
                a.skip href="#main" { (lang.t("Skip to content")) }
                @if let Some((name, csrf, admin)) = who {
                    header.topbar {
                        a.hometab href="/" aria-label=(lang.t("Home")) title=(lang.t("Home")) { (icon("home")) }
                        div.right {
                            span.muted { (lang.f("Signed in as {}", name)) }
                            form method="post" action="/logout" {
                                input type="hidden" name="csrf" value=(csrf);
                                button.quiet type="submit" { (lang.t("Sign out")) }
                            }
                        }
                    }
                    div.shell {
                        nav.side aria-label="Portal" {
                            (brand())
                            form role="search" method="get" action="/search" {
                                label.sr for="side-q" { (lang.t("Search files and folders")) }
                                input #side-q type="search" name="q" maxlength="200" placeholder=(lang.t("Search files and folders"));
                            }
                            (nav("/", lang.t("My files"), "home", title))
                            (nav("/trash", lang.t("Trash"), "trash", title))
                            @if admin {
                                p.group { (lang.t("Administration")) }
                                (nav("/admin/people", lang.t("People"), "people", title))
                                (nav("/admin/teams", lang.t("Teams"), "teams", title))
                                (nav("/admin/audit", lang.t("Audit log"), "log", title))
                            }
                            div.bottom {
                                (nav("/account", lang.t("Account"), "account", title))
                                (nav("/account/apps", lang.t("Connected apps"), "apps", title))
                            }
                        }
                        main id="main" { (body) }
                    }
                } @else {
                    div.center {
                        main.authbox id="main" { (brand()) (body) }
                    }
                }
            }
        }
    }
}

/// An error page (no sidebar: it may come before anyone signed in).
pub fn problem(message: &str) -> Markup {
    html! {
        (DOCTYPE)
        html {
            (head("FigCraft Bidtech"))
            body {
                div.center {
                    main.authbox id="main" { (brand()) p.error role="alert" { (message) } p { a href="/" { "FigCraft Bidtech" } } }
                }
            }
        }
    }
}

pub fn csrf(token: &str) -> Markup {
    html! { input type="hidden" name="csrf" value=(token); }
}

/// An error or notice at the top of a form, announced when the page loads.
pub fn message(error: Option<&str>, note: Option<&str>) -> Markup {
    html! {
        @if let Some(e) = error { p.error role="alert" { (e) } }
        @if let Some(n) = note { p.note role="status" { (n) } }
    }
}

pub fn role_name(lang: Lang, r: Role) -> &'static str {
    lang.t(match r {
        Role::Viewer => "Viewer",
        Role::Commenter => "Commenter",
        Role::Editor => "Editor",
        Role::Owner => "Owner",
    })
}

/// A date for people (UTC; the server keeps no time zone per person).
pub fn date(secs: i64) -> String {
    chrono::DateTime::from_timestamp(secs, 0).map_or_else(String::new, |d| d.format("%Y-%m-%d %H:%M UTC").to_string())
}
