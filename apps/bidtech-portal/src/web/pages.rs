//! The pages' frame and shared pieces. Text is escaped by maud; colours meet 4.5:1 on their
//! backgrounds; every control is a native form element, so keyboards and screen readers work.

use maud::{DOCTYPE, Markup, html};

use crate::i18n::Lang;
use crate::roles::Role;

const STYLE: &str = r#"
:root { color-scheme: light dark; --bg: #ffffff; --fg: #1d1d1f; --muted: #545458; --line: #d2d2d7; --accent: #0b57d0; --accent-fg: #ffffff; --bad: #b3261e; --panel: #f5f5f7; }
@media (prefers-color-scheme: dark) { :root { --bg: #1c1c1e; --fg: #f2f2f7; --muted: #aeaeb2; --line: #48484a; --accent: #8ab4f8; --accent-fg: #0b1a33; --bad: #f2b8b5; --panel: #2c2c2e; } }
* { box-sizing: border-box; }
body { margin: 0; font: 15px/1.5 system-ui, -apple-system, "Segoe UI", sans-serif; background: var(--bg); color: var(--fg); }
a { color: var(--accent); }
header { display: flex; gap: 1rem; align-items: center; padding: .6rem 1.2rem; border-bottom: 1px solid var(--line); flex-wrap: wrap; }
header .brand { font-weight: 600; color: var(--fg); text-decoration: none; margin-right: auto; }
header form { margin: 0; }
main { max-width: 64rem; margin: 0 auto; padding: 1.2rem; }
h1 { font-size: 1.5rem; margin: .2rem 0 1rem; }
h2 { font-size: 1.15rem; margin: 1.6rem 0 .6rem; }
table { width: 100%; border-collapse: collapse; }
th, td { text-align: left; padding: .45rem .5rem; border-bottom: 1px solid var(--line); vertical-align: middle; }
th { color: var(--muted); font-weight: 500; }
label { display: block; margin: .6rem 0 .2rem; }
input[type=text], input[type=email], input[type=password], select { font: inherit; padding: .4rem .5rem; border: 1px solid var(--muted); border-radius: 6px; background: var(--bg); color: var(--fg); min-width: 16rem; max-width: 100%; }
button, .button { font: inherit; padding: .4rem .9rem; border-radius: 6px; border: 1px solid var(--accent); background: var(--accent); color: var(--accent-fg); cursor: pointer; text-decoration: none; display: inline-block; }
button.quiet { background: transparent; color: var(--accent); }
:focus-visible { outline: 3px solid var(--accent); outline-offset: 2px; }
.row { display: flex; gap: .6rem; flex-wrap: wrap; align-items: end; margin: .4rem 0; }
.row label { margin: 0 0 .2rem; }
.panel { background: var(--panel); border-radius: 10px; padding: 1rem 1.2rem; margin: 1rem 0; }
.muted { color: var(--muted); }
.error { color: var(--bad); font-weight: 500; }
.note { border-left: 4px solid var(--accent); padding: .4rem .8rem; background: var(--panel); }
.crumbs { margin: 0 0 .4rem; }
.skip { position: absolute; left: -999px; } .skip:focus { left: 1rem; top: .5rem; background: var(--bg); padding: .3rem; }
code.link { word-break: break-all; user-select: all; }
"#;

/// A whole page. `who`: the signed-in person's name and CSRF token, for the header's sign-out.
pub fn page(lang: Lang, title: &str, who: Option<(&str, &str, bool)>, body: Markup) -> Markup {
    html! {
        (DOCTYPE)
        html lang=(lang.code()) {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="referrer" content="same-origin";
                title { (title) " · FigCraft Bidtech" }
                style { (maud::PreEscaped(STYLE)) }
            }
            body {
                a.skip href="#main" { (lang.t("Skip to content")) }
                header {
                    a.brand href="/" { "FigCraft Bidtech" }
                    @if let Some((name, csrf, admin)) = who {
                        nav aria-label="Portal" {
                            a href="/" { (lang.t("Files")) } " · "
                            a href="/search" { (lang.t("Search")) } " · "
                            a href="/trash" { (lang.t("Trash")) } " · "
                            @if admin {
                                a href="/admin/people" { (lang.t("People")) } " · "
                                a href="/admin/teams" { (lang.t("Teams")) } " · "
                                a href="/admin/audit" { (lang.t("Audit log")) } " · "
                            }
                            a href="/account" { (lang.t("Account")) } " · "
                            a href="/account/apps" { (lang.t("Connected apps")) }
                        }
                        span.muted { (lang.f("Signed in as {}", name)) }
                        form method="post" action="/logout" {
                            input type="hidden" name="csrf" value=(csrf);
                            button.quiet type="submit" { (lang.t("Sign out")) }
                        }
                    }
                }
                main id="main" { (body) }
            }
        }
    }
}

/// An error page (no header: it may come before anyone signed in).
pub fn problem(message: &str) -> Markup {
    html! {
        (DOCTYPE)
        html {
            head { meta charset="utf-8"; meta name="viewport" content="width=device-width, initial-scale=1"; title { "FigCraft Bidtech" } style { (maud::PreEscaped(STYLE)) } }
            body { main id="main" { p.error role="alert" { (message) } p { a href="/" { "FigCraft Bidtech" } } } }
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
