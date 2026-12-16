//! The device round the screens in the device layout of the HTML prototype: its body (as the
//! presenter draws it), and the device's system bars ([`figcraft_doc::device_bars`]), which a
//! button on the page shows and hides. Both states are in the page, so the button needs no other
//! build: on a phone or a tablet the bars lie over the screen; on a laptop's or a desktop's the
//! browser takes the top of the screen (and the task bar its bottom), so the device keeps its size
//! and the prototype shows in the shorter page between them.

use std::fmt::Write as _;

use figcraft_doc::device_bars::{self, Align, Bars, Kind, Mark, Paint};
use figcraft_doc::device_body::{Part, body};
use figcraft_doc::proto::{Device, PrototypeSettings};

use super::{attr_escape, num, rounded_path};

/// The room kept round the device (the presenter's).
const PAD: f64 = 64.0;

fn rgb([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// SVG paint attributes for `p` (`attr` is `fill` or `stroke`): the screen's ink follows the
/// page's `currentColor`, which the page's script sets from the screen shown.
fn paint(attr: &str, p: Paint) -> String {
    match p {
        Paint::Ink(a) if a >= 0.999 => format!(" {attr}=\"currentColor\""),
        Paint::Ink(a) => format!(" {attr}=\"currentColor\" {attr}-opacity=\"{a:.2}\""),
        Paint::Rgb(c) => format!(" {attr}=\"{}\"", rgb(c)),
    }
}

/// The bars' marks as SVG; the address shows in an element the page's script fills (`.ad`).
fn marks_svg(bars: &Bars, address: &str) -> String {
    let mut out = String::new();
    for m in &bars.marks {
        let _ = match m {
            Mark::Rect(s) => {
                let r = s.radius.min((s.x1 - s.x0) / 2.0).min((s.y1 - s.y0) / 2.0).max(0.0);
                let (k, fill) = match (s.stroke, s.fill) {
                    (Some((w, _)), None) => (w / 2.0, " fill=\"none\"".to_string()),
                    (_, Some(f)) => (0.0, paint("fill", f)),
                    (_, None) => (0.0, " fill=\"none\"".to_string()),
                };
                let stroke = s.stroke.map_or(String::new(), |(w, p)| format!("{} stroke-width=\"{}\"", paint("stroke", p), num(w)));
                write!(
                    out,
                    "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\"{fill}{stroke}/>",
                    num(s.x0 + k),
                    num(s.y0 + k),
                    num(s.x1 - s.x0 - 2.0 * k),
                    num(s.y1 - s.y0 - 2.0 * k),
                    num((r - k).max(0.0))
                )
            }
            Mark::Wedge { paint: p, .. } => {
                let pts: Vec<String> = m.points().iter().map(|(x, y)| format!("{},{}", num(*x), num(*y))).collect();
                write!(out, "<polygon points=\"{}\"{}/>", pts.join(" "), paint("fill", *p))
            }
            Mark::Outline { rings, paint: p } => {
                let d: String = rings
                    .iter()
                    .map(|r| {
                        r.iter()
                            .enumerate()
                            .map(|(i, (x, y))| format!("{}{},{}", if i == 0 { "M" } else { "L" }, num(*x), num(*y)))
                            .collect::<String>()
                            + "Z"
                    })
                    .collect();
                write!(out, "<path d=\"{d}\"{}/>", paint("fill", *p))
            }
            Mark::Text { x, y, size, bold, text, paint: p, align } => {
                let anchor = match align {
                    Align::Start => "start",
                    Align::Middle => "middle",
                    Align::End => "end",
                };
                let class = if text == address { " class=\"ad\"" } else { "" };
                write!(
                    out,
                    "<text{class} x=\"{}\" y=\"{}\" font-size=\"{}\"{} text-anchor=\"{anchor}\" dominant-baseline=\"central\"{}>{}</text>",
                    num(*x),
                    num(*y),
                    num(*size),
                    if *bold { " font-weight=\"600\"" } else { "" },
                    paint("fill", *p),
                    attr_escape(text)
                )
            }
        };
    }
    out
}

/// One state of the device: its size, the page's place and size in it, and its SVG under and over
/// the page.
struct State {
    w: f64,
    h: f64,
    screen: (f64, f64),
    page: (f64, f64),
    radius: f64,
    under: String,
    over: String,
}

fn state(d: &Device, settings: &PrototypeSettings, bars: Option<&Bars>, browser: bool, address: &str) -> State {
    let (sw, sh) = (d.width, d.height);
    // The bars take the top and bottom of the screen from the page.
    let (above, below) = bars.map_or((0.0, 0.0), |b| (b.top, b.bottom));
    // Custom sizes are just a screen: no body.
    let shape = settings.device_color().map(|c| body(d.name, (sw, sh), settings.landscape(), c.rgb));
    let (x, top, bottom) = shape.as_ref().map_or((0.0, 0.0, 0.0), |b| b.outset);
    let (w, h) = (sw + 2.0 * x, sh + top + bottom);
    let svg = |parts: &[Part], marks: Option<String>| {
        let mut out = format!("viewBox=\"{} {} {} {}\" aria-hidden=\"true\">", num(-x), num(-top), num(w), num(h));
        // The bars, on the screen, under the device's glass marks (a phone's camera).
        if let Some(m) = marks {
            out.push_str(&m);
        }
        for p in parts {
            let _ = write!(out, "<path d=\"{}\" fill=\"{}\"/>", rounded_path(p), rgb(p.fill));
            // An outline inside the edge: SVG centres a stroke on the path.
            if let Some((width, col)) = p.stroke {
                let k = width / 2.0;
                let inner = Part { x0: p.x0 + k, y0: p.y0 + k, x1: p.x1 - k, y1: p.y1 - k, radius: p.radius.map(|r| (r - k).max(0.0)), ..*p };
                let _ = write!(out, "<path d=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{}\"/>", rounded_path(&inner), rgb(col), num(width));
            }
        }
        out.push_str("</svg>");
        out
    };
    let marks = bars.map(|b| marks_svg(b, address));
    let (under, over) = match &shape {
        Some(b) => (svg(&b.under, None), svg(&b.over, marks)),
        None => (svg(&[], None), svg(&[], marks)),
    };
    // Under a browser's bars the page's corners are square.
    let radius = if browser && above > 0.0 { 0.0 } else { shape.as_ref().map_or(0.0, |b| b.screen_radius) };
    State { w, h, screen: (x, top + above), page: (sw, sh - above - below), radius, under, over }
}

/// The style of a state (`k`: its number) as CSS variables: the device's aspect and width fitted
/// to the window, and the screen's place in it.
fn vars(s: &State, k: u8) -> String {
    let pct = |v: f64, of: f64| num(v / of * 100.0);
    let (w, h) = (num(s.w), num(s.h));
    format!(
        "--ar{k}:{w}/{h};--w{k}:min({w}px,calc(100vw - {PAD}px),calc((100vh - {PAD}px)*{w}/{h}));--sl{k}:{}%;--st{k}:{}%;--sw{k}:{}%;--sh{k}:{}%;--sr{k}:{}%/{}%;",
        pct(s.screen.0, s.w),
        pct(s.screen.1, s.h),
        pct(s.page.0, s.w),
        pct(s.page.1, s.h),
        pct(s.radius, s.page.0),
        pct(s.radius, s.page.1),
    )
}

/// The device `d` round `screens`, with and without its system bars (a browser shows `title` at
/// `address`), the button that shows and hides the bars, and the page's script for them.
pub(super) fn device_shell(
    d: &Device,
    settings: &PrototypeSettings,
    background: figcraft_color::Color,
    screens: &str,
    title: &str,
    address: &str,
) -> String {
    let landscape = settings.landscape();
    let kind = settings.device_color().and(device_bars::kind(d.name));
    let bars = kind.map(|_| device_bars::bars(d.name, (d.width, d.height), landscape, title, address));
    let browser = kind == Some(Kind::Browser);
    let plain = state(d, settings, None, browser, address);
    let with = state(d, settings, bars.as_ref(), browser, address);
    let label = match kind {
        Some(Kind::SafeArea) => "Safe area",
        Some(Kind::Browser) => "Browser preview",
        None => "",
    };
    let bg = background.to_css_hex();
    let mut out = format!(
        "<div class=\"dv{}\" style=\"--band:{bg};{}{}\"><svg class=\"b0\" {}<svg class=\"b1\" {}<div class=\"bd\"></div><div class=\"scr\" style=\"background:{}\">{screens}</div><svg class=\"gl b0\" {}<svg class=\"gl b1\" {}</div>",
        if browser { " br" } else { "" },
        vars(&plain, 0),
        vars(&with, 1),
        plain.under,
        with.under,
        bg,
        plain.over,
        with.over,
    );
    if kind.is_some() {
        let _ = write!(out, "<button type=\"button\" class=\"bt\" aria-pressed=\"false\">{label}</button>");
    }
    out
}

/// The CSS of the device shell: each state's size and screen, the bars' state on the body. Under a
/// browser's bars the page is shorter than the screen: a screen that scrolls in a box of its own
/// fits its box to the page, any other scrolls in the page, as a web page does in a browser.
pub(super) const SHELL_CSS: &str = ".dv{position:relative;flex:none;aspect-ratio:var(--ar0);width:var(--w0)}body.bars .dv{aspect-ratio:var(--ar1);width:var(--w1)}\
.dv>svg{position:absolute;inset:0;width:100%;height:100%;pointer-events:none;font-family:system-ui,-apple-system,'Segoe UI',sans-serif}.dv>svg.gl{z-index:2}\
.dv .b1,body.bars .dv .b0{display:none}body.bars .dv .b1{display:block}\
.scr{position:absolute;overflow:hidden;display:flex;align-items:center;justify-content:center;left:var(--sl0);top:var(--st0);width:var(--sw0);height:var(--sh0);border-radius:var(--sr0)}\
.bd{display:none;position:absolute;left:var(--sl0);top:var(--st0);width:var(--sw0);height:var(--sh0);border-radius:var(--sr0);background:var(--band)}body.bars .dv:not(.br) .bd{display:block}\
body.bars .scr{left:var(--sl1);top:var(--st1);width:var(--sw1);height:var(--sh1);border-radius:var(--sr1)}\
body.bars .dv.br .scr{align-items:safe center;overflow-y:auto;overscroll-behavior:contain}body.bars .dv.br .s:has(>.v){max-height:100%}\
.bt{position:fixed;right:12px;bottom:12px;z-index:6;padding:6px 12px;border-radius:16px;border:1px solid #fff4;background:#000a;color:#fff;font:13px system-ui,sans-serif;cursor:pointer}\
.bt[aria-pressed=true]{background:#0d99ff;border-color:#0d99ff}.bt:focus-visible{outline:2px solid #fff;outline-offset:2px}";

/// The page's script for the bars: they start as the link (`?bars=1` or `0`) or the file says
/// (`on`), the button turns them on and off, the ink follows the screen shown (`data-ink`), and
/// the browser shows the page's own address.
pub(super) fn shell_script(on: bool) -> String {
    format!(
        "(()=>{{const t=document.querySelector('.bt'),v=document.querySelector('.dv');if(!t||!v)return;const q=new URLSearchParams(location.search).get('bars');\
let on=q==null?{on}:q==='1';const set=x=>{{on=x;document.body.classList.toggle('bars',on);t.setAttribute('aria-pressed',on)}};set(on);\
t.addEventListener('click',()=>set(!on));const ink=()=>{{const s=document.querySelector('.s:target')||document.querySelector('.start');if(s&&s.dataset.ink)v.style.color=s.dataset.ink;if(s&&s.dataset.bg)v.style.setProperty('--band',s.dataset.bg)}};\
addEventListener('hashchange',ink);ink();if(location.protocol.startsWith('http'))for(const a of v.querySelectorAll('.ad'))a.textContent=location.host+location.pathname}})();"
    )
}

/// The `data-ink` of top-level `frame`'s screen: the ink that reads on its colour (its first
/// solid fill, else the page's background behind it).
pub(super) fn ink_attr(doc: &super::Document, frame: super::NodeId, background: figcraft_color::Color) -> String {
    use figcraft_color::PaintKind;
    let fill = doc.node(frame).and_then(|n| {
        n.fills.iter().rev().filter(|p| p.visible && p.opacity > 0.5).find_map(|p| match &p.kind {
            PaintKind::Solid { color } if color.a > 0.5 => Some(*color),
            _ => None,
        })
    });
    let [r, g, b, _] = fill.unwrap_or(background).to_rgba8();
    format!(" data-ink=\"{}\" data-bg=\"{}\"", rgb(device_bars::ink([r, g, b])), rgb([r, g, b]))
}
