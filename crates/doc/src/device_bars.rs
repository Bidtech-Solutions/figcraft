//! What a device's system shows round a prototype, drawn as plain shapes and text so the presenter
//! and the HTML prototype export show the same: on a phone, the status bar (time, signal, Wi-Fi,
//! battery) over the top of the screen and the home bar over its bottom (the safe area); on a
//! tablet, the status bar; on a laptop or a desktop, a browser window round the screen (its tab
//! and address bars above it) and the system's bar (a menu bar above the laptop's browser, a task
//! bar under the desktop's). Simple drawings of each system's look, its marks included where the
//! operator asked (the desktop's start button), as this internal fork allows
//! (packaging/bidtech/README.md).
//!
//! Everything is in screen points with the screen's top-left corner at (0, 0), and every mark lies
//! on the screen, as on the device. A browser's bars take the top [`Bars::top`] and the bottom
//! [`Bars::bottom`] points of the screen: the page shows in the rest, a shorter viewport, while
//! the device keeps its size. A phone's and a tablet's lie over the page.

/// What paints a mark: the ink that reads on the screen's own colour (black or white, see [`ink`])
/// at an opacity, or a colour of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint {
    Ink(f32),
    Rgb([u8; 3]),
}

/// A rounded rectangle, filled and/or outlined (inside its edge).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub radius: f64,
    pub fill: Option<Paint>,
    pub stroke: Option<(f64, Paint)>,
}

/// Where a text's `x` is: its start, middle or end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Start,
    Middle,
    End,
}

/// One mark of the bars.
#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Rect(Shape),
    /// A pie slice round `(cx, cy)` of radius `r`, from angle `from` to `to` (radians, clockwise
    /// from the right, y down), as a polygon of its [`Mark::points`].
    Wedge {
        cx: f64,
        cy: f64,
        r: f64,
        from: f64,
        to: f64,
        paint: Paint,
    },
    /// Filled outlines (each may be concave), as points in order: a logo.
    Outline {
        rings: Vec<Vec<(f64, f64)>>,
        paint: Paint,
    },
    /// A line of text, its middle at `y`.
    Text {
        x: f64,
        y: f64,
        size: f64,
        bold: bool,
        text: String,
        paint: Paint,
        align: Align,
    },
}

impl Mark {
    /// The mark moved down by `dy`.
    fn lowered(mut self, dy: f64) -> Mark {
        match &mut self {
            Mark::Rect(s) => {
                s.y0 += dy;
                s.y1 += dy;
            }
            Mark::Wedge { cy, .. } => *cy += dy,
            Mark::Text { y, .. } => *y += dy,
            Mark::Outline { rings, .. } => rings.iter_mut().flatten().for_each(|p| p.1 += dy),
        }
        self
    }

    /// A wedge's outline: its centre, then points along its arc; an outline's points (none for
    /// other marks).
    pub fn points(&self) -> Vec<(f64, f64)> {
        if let Mark::Outline { rings, .. } = self {
            return rings.iter().flatten().copied().collect();
        }
        let Mark::Wedge { cx, cy, r, from, to, .. } = *self else { return Vec::new() };
        const STEPS: usize = 12;
        std::iter::once((cx, cy))
            .chain((0..=STEPS).map(|k| {
                let a = from + (to - from) * k as f64 / STEPS as f64;
                (cx + r * a.cos(), cy + r * a.sin())
            }))
            .collect()
    }
}

/// The bars on a device's screen: how much of its top and bottom they take from the page (a
/// browser's; a phone's lie over the page and take none) and their marks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bars {
    pub top: f64,
    pub bottom: f64,
    pub marks: Vec<Mark>,
}

/// Which bars a device shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A phone's or a tablet's status bar (and a phone's home bar) over the screen.
    SafeArea,
    /// A browser window on the screen, with the system's bar, round a shorter page.
    Browser,
}

/// The bars device `device` shows: none for a size of its own.
pub fn kind(device: &str) -> Option<Kind> {
    match device {
        "MacBook Air" | "Desktop" => Some(Kind::Browser),
        d if d.starts_with("iPhone") || d.starts_with("iPad") || d.starts_with("Android") => Some(Kind::SafeArea),
        _ => None,
    }
}

/// The ink that reads on a screen of colour `rgb`: black on a light one, white on a dark one.
pub fn ink(rgb: [u8; 3]) -> [u8; 3] {
    let [r, g, b] = rgb.map(f64::from);
    if 0.299 * r + 0.587 * g + 0.114 * b >= 150.0 { [0, 0, 0] } else { [255, 255, 255] }
}

/// The address a browser's bars show for a file named `name` (a page served from a link shows
/// its own address instead).
pub fn address(name: &str) -> String {
    let n = name.trim();
    if n.is_empty() { "prototype".into() } else { n.to_lowercase().replace(' ', "-") }
}

/// The time the bars show, as device mockups usually do.
pub const TIME: &str = "9:41";

fn rect(x0: f64, y0: f64, x1: f64, y1: f64, radius: f64, fill: Paint) -> Mark {
    Mark::Rect(Shape { x0, y0, x1, y1, radius, fill: Some(fill), stroke: None })
}

fn text(x: f64, y: f64, size: f64, bold: bool, s: &str, paint: Paint, align: Align) -> Mark {
    Mark::Text { x, y, size, bold, text: s.into(), paint, align }
}

/// The apple logo of the laptop's menu bar (`apps/bidtech-portal/assets/apps/black-apple.svg`, the
/// operator's choice, see packaging/bidtech/README.md), `h` tall with its middle at `(cx, cy)`.
fn apple(cx: f64, cy: f64, h: f64, paint: Paint) -> Mark {
    const D: &str = "M788.1 340.9c-5.8 4.5-108.2 62.2-108.2 190.5 0 148.4 130.3 200.9 134.2 202.2-.6 3.2-20.7 71.9-68.7 141.9-42.8 61.6-87.5 123.1-155.5 123.1s-85.5-39.5-164-39.5c-76.5 0-103.7 40.8-165.9 40.8s-105.6-57-155.5-127C46.7 790.7 0 663 0 541.8c0-194.4 126.4-297.5 250.8-297.5 66.1 0 121.2 43.4 162.7 43.4 39.5 0 101.1-46 176.3-46 28.5 0 130.9 2.6 198.3 99.2zm-234-181.5c31.1-36.9 53.1-88.1 53.1-139.3 0-7.1-.6-14.3-1.9-20.1-50.6 1.9-110.8 33.7-147.1 75.8-28.5 32.4-55.1 83.6-55.1 135.5 0 7.8 1.3 15.6 1.9 18.1 3.2.6 8.4 1.3 13.6 1.3 45.4 0 102.5-30.4 135.5-71.3z";
    let k = h / 1000.0;
    let mut rings: Vec<Vec<(f64, f64)>> = Vec::new();
    if let Ok(path) = figcraft_geom::svg_path(D) {
        figcraft_geom::kurbo::flatten(&path, 4.0, |el| {
            use figcraft_geom::kurbo::PathEl;
            let at = |p: figcraft_geom::Point| (cx + (p.x - 407.0) * k, cy + (p.y - 500.0) * k);
            match el {
                PathEl::MoveTo(p) => rings.push(vec![at(p)]),
                PathEl::LineTo(p) => {
                    if let Some(r) = rings.last_mut() {
                        r.push(at(p));
                    }
                }
                _ => {}
            }
        });
    }
    for r in &mut rings {
        r.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6);
        if r.len() > 1 && r.first().zip(r.last()).is_some_and(|(a, b)| (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6) {
            r.pop();
        }
    }
    Mark::Outline { rings, paint }
}

/// Signal, Wi-Fi and battery, `k` times their phone size, ending at `right` with their middle at
/// `cy`, in `paint`.
fn status_icons(out: &mut Vec<Mark>, right: f64, cy: f64, k: f64, paint: Paint) {
    let faint = match paint {
        Paint::Ink(a) => Paint::Ink(a * 0.4),
        p => p,
    };
    // The battery, its tip at the right.
    let (bw, bh) = (25.0 * k, 12.0 * k);
    let x1 = right - 2.0 * k;
    out.push(Mark::Rect(Shape {
        x0: x1 - bw,
        y0: cy - bh / 2.0,
        x1,
        y1: cy + bh / 2.0,
        radius: 3.5 * k,
        fill: None,
        stroke: Some((1.0 * k, faint)),
    }));
    // The charge fills from the left, four fifths full, so it reads as a level across.
    let (c0, c1) = (x1 - bw + 2.0 * k, x1 - 2.0 * k);
    out.push(rect(c0, cy - bh / 2.0 + 2.0 * k, c0 + (c1 - c0) * 0.8, cy + bh / 2.0 - 2.0 * k, 1.0 * k, paint));
    out.push(rect(x1 + 0.5 * k, cy - 2.0 * k, right, cy + 2.0 * k, 1.0 * k, faint));
    // Wi-Fi: a fan opening upwards.
    let r = 11.0 * k;
    let wx = x1 - bw - 6.0 * k - r * std::f64::consts::FRAC_1_SQRT_2;
    let base = cy + 5.5 * k;
    out.push(Mark::Wedge { cx: wx, cy: base, r, from: -std::f64::consts::FRAC_PI_4 * 3.0, to: -std::f64::consts::FRAC_PI_4, paint });
    // Signal: four bars rising to the right.
    let mut x = wx - r * std::f64::consts::FRAC_1_SQRT_2 - 6.0 * k;
    for h in [11.0, 8.5, 6.0, 4.0] {
        out.push(rect(x - 3.0 * k, base - h * k, x, base, 1.0 * k, paint));
        x -= 4.5 * k;
    }
}

/// A phone's or a tablet's status and home bars over its screen of `(w, h)`.
fn safe_area(device: &str, (w, h): (f64, f64), landscape: bool) -> Bars {
    let ink = Paint::Ink(1.0);
    let mut marks = Vec::new();
    let upright = if landscape { h } else { w };
    // The page lies between the status bar and the home bar: neither covers the design.
    let (top, bottom);
    if device.starts_with("iPhone") {
        // Turned, an iPhone hides its status bar; upright, it sits either side of the camera,
        // centred on the camera pill's line.
        if landscape {
            top = 0.0;
        } else {
            let cy = upright * 0.045 + crate::device_body::ISLAND_DROP;
            let pill = upright * 0.15;
            marks.push(text((w / 2.0 - pill) / 2.0, cy, 17.0, true, TIME, ink, Align::Middle));
            let right = w - (w / 2.0 - pill) / 2.0 + 34.0;
            status_icons(&mut marks, right.min(w - 12.0), cy, 1.0, ink);
            // Below the pill (half its height is upright * 0.0425), with a little room.
            top = (cy + upright * 0.0425 + 6.0).ceil();
        }
        let bar = (w * if landscape { 0.24 } else { 0.35 }).min(if landscape { 210.0 } else { 140.0 });
        marks.push(rect(w / 2.0 - bar / 2.0, h - 13.0, w / 2.0 + bar / 2.0, h - 8.0, 2.5, ink));
        bottom = if landscape { 21.0 } else { 34.0 };
    } else if device.starts_with("Android") {
        let cy = 14.0;
        marks.push(text(16.0, cy, 14.0, false, TIME, ink, Align::Start));
        status_icons(&mut marks, w - 16.0, cy, 0.85, ink);
        let bar = (w * 0.28).min(120.0);
        marks.push(rect(w / 2.0 - bar / 2.0, h - 10.0, w / 2.0 + bar / 2.0, h - 6.0, 2.0, ink));
        (top, bottom) = (28.0, 20.0);
    } else {
        // A tablet: the status bar only.
        let cy = 12.0;
        marks.push(text(20.0, cy, 13.0, true, TIME, ink, Align::Start));
        status_icons(&mut marks, w - 20.0, cy, 0.8, ink);
        (top, bottom) = (24.0, 0.0);
    }
    Bars { top, bottom, marks }
}

/// A laptop's browser under its menu bar at the top of its screen of width `w`, showing `title`
/// at `address`. Drawn above `y = 0`, then lowered onto the screen.
fn laptop(w: f64, title: &str, address: &str) -> Bars {
    let (menu, tools) = (24.0, 52.0);
    let top = menu + tools;
    let dark = Paint::Rgb([0x1D, 0x1D, 0x1F]);
    let grey = Paint::Rgb([0x6E, 0x6E, 0x73]);
    let mut marks =
        vec![rect(0.0, -top, w, -tools, 0.0, Paint::Rgb([0xE8, 0xE8, 0xEB])), rect(0.0, -tools, w, 0.0, 0.0, Paint::Rgb([0xF6, 0xF6, 0xF7]))];
    marks.push(rect(0.0, -1.0, w, 0.0, 0.0, Paint::Rgb([0xD9, 0xD9, 0xDC])));
    // The menu bar: the app's name and menus at the left, status and time at the right.
    let my = -top + menu / 2.0;
    marks.push(apple(18.0, my - 0.5, 15.0, dark));
    marks.push(text(34.0, my, 13.0, true, "Browser", dark, Align::Start));
    let mut x = 100.0;
    for m in ["File", "Edit", "View", "History", "Window", "Help"] {
        if x + 60.0 > w * 0.6 {
            break;
        }
        marks.push(text(x, my, 13.0, false, m, dark, Align::Start));
        x += 7.2 * m.chars().count() as f64 + 18.0;
    }
    marks.push(text(w - 14.0, my, 13.0, false, TIME, dark, Align::End));
    status_icons(&mut marks, w - 56.0, my, 0.75, dark);
    // The window's buttons, back and forward, and the address in the middle.
    let ty = -tools / 2.0;
    for (i, rgb) in [[0xFF, 0x5F, 0x57], [0xFE, 0xBC, 0x2E], [0x28, 0xC8, 0x40]].into_iter().enumerate() {
        let cx = 20.0 + 20.0 * i as f64;
        marks.push(rect(cx - 6.0, ty - 6.0, cx + 6.0, ty + 6.0, 6.0, Paint::Rgb(rgb)));
    }
    marks.push(text(96.0, ty, 22.0, false, "‹", grey, Align::Middle));
    marks.push(text(120.0, ty, 22.0, false, "›", grey, Align::Middle));
    let field = (w * 0.45).clamp(200.0, 620.0).min(w - 300.0).max(120.0);
    marks.push(rect(w / 2.0 - field / 2.0, ty - 15.0, w / 2.0 + field / 2.0, ty + 15.0, 8.0, Paint::Rgb([0xE6, 0xE6, 0xE9])));
    marks.push(text(w / 2.0, ty, 13.0, false, address, Paint::Rgb([0x3A, 0x3A, 0x3C]), Align::Middle));
    if w - 70.0 > w / 2.0 + field / 2.0 + 40.0 {
        marks.push(text(w - 20.0, ty, 12.0, false, title, grey, Align::End));
    }
    Bars { top, bottom: 0.0, marks: marks.into_iter().map(|m| m.lowered(top)).collect() }
}

/// A desktop's browser at the top of its screen of `(w, h)`, showing `title` at `address`, and the
/// system's task bar at the bottom. Drawn round a page from `y = 0` to `h` less the bars, then
/// lowered onto the screen.
fn desktop((w, full): (f64, f64), title: &str, address: &str) -> Bars {
    let (tabs, tools, task) = (34.0, 40.0, 48.0);
    let top = tabs + tools;
    let h = full - top - task;
    let dark = Paint::Rgb([0x20, 0x21, 0x24]);
    let grey = Paint::Rgb([0x5F, 0x63, 0x68]);
    let mut marks =
        vec![rect(0.0, -top, w, -tools, 0.0, Paint::Rgb([0xDF, 0xE3, 0xE8])), rect(0.0, -tools, w, 0.0, 0.0, Paint::Rgb([0xFF, 0xFF, 0xFF]))];
    marks.push(rect(0.0, -1.0, w, 0.0, 0.0, Paint::Rgb([0xDA, 0xDC, 0xE0])));
    // The tab, and the window's buttons at the right.
    let tab = (w * 0.2).clamp(140.0, 240.0);
    marks.push(rect(8.0, -top + 6.0, 8.0 + tab, -tools + 4.0, 8.0, Paint::Rgb([0xFF, 0xFF, 0xFF])));
    marks.push(text(20.0, -tools - tabs / 2.0 + 3.0, 12.0, false, title, dark, Align::Start));
    marks.push(text(8.0 + tab + 18.0, -tools - tabs / 2.0 + 3.0, 16.0, false, "+", grey, Align::Middle));
    let wy = -tools - tabs / 2.0;
    for (dx, s) in [(116.0, "–"), (70.0, "□"), (24.0, "×")] {
        marks.push(text(w - dx, wy, 15.0, false, s, dark, Align::Middle));
    }
    // Back, forward, reload and the address.
    let ty = -tools / 2.0;
    for (x, s) in [(22.0, "←"), (50.0, "→"), (78.0, "↻")] {
        marks.push(text(x, ty, 16.0, false, s, grey, Align::Middle));
    }
    marks.push(rect(100.0, ty - 14.0, (w - 24.0).max(140.0), ty + 14.0, 14.0, Paint::Rgb([0xF1, 0xF3, 0xF4])));
    marks.push(text(116.0, ty, 13.0, false, address, dark, Align::Start));
    // The task bar, dark: the start button, the search field and a folder in the middle; the
    // tray (more, Wi-Fi, sound, battery) and the time and date at the right.
    let (light, muted) = (Paint::Rgb([0xF3, 0xF3, 0xF3]), Paint::Rgb([0xC8, 0xC8, 0xC8]));
    marks.push(rect(0.0, h, w, h + task, 0.0, Paint::Rgb([0x1C, 0x1C, 0x1C])));
    marks.push(rect(0.0, h, w, h + 1.0, 0.0, Paint::Rgb([0x2E, 0x2E, 0x2E])));
    let cy = h + task / 2.0;
    let (search, start) = (270.0_f64.min(w * 0.3), 30.0);
    let row = start + 10.0 + search + 14.0 + 32.0;
    let mut x = w / 2.0 - row / 2.0;
    // Start: the system's four blue panes (the operator's choice for the desktop mockup, see
    // packaging/bidtech/README.md), lighter at the top as on the real bar.
    for (dx, dy, rgb) in
        [(0.0, 0.0, [0x4C, 0xC2, 0xFF]), (15.5, 0.0, [0x4C, 0xC2, 0xFF]), (0.0, 15.5, [0x1E, 0x9B, 0xF0]), (15.5, 15.5, [0x1E, 0x9B, 0xF0])]
    {
        let (x0, y0) = (x + 1.0 + dx, cy - 14.5 + dy);
        marks.push(rect(x0, y0, x0 + 13.5, y0 + 13.5, 1.0, Paint::Rgb(rgb)));
    }
    x += start + 10.0;
    marks.push(Mark::Rect(Shape {
        x0: x,
        y0: cy - 20.0,
        x1: x + search,
        y1: cy + 20.0,
        radius: 20.0,
        fill: Some(Paint::Rgb([0x2D, 0x2D, 0x2D])),
        stroke: Some((1.0, Paint::Rgb([0x3A, 0x3A, 0x3A]))),
    }));
    // A magnifier: a ring and its handle.
    marks.push(Mark::Rect(Shape { x0: x + 14.0, y0: cy - 8.0, x1: x + 28.0, y1: cy + 6.0, radius: 7.0, fill: None, stroke: Some((2.0, light)) }));
    marks.push(rect(x + 26.0, cy + 4.0, x + 30.0, cy + 8.0, 2.0, light));
    marks.push(text(x + 44.0, cy, 15.0, false, "Search", Paint::Rgb([0xD0, 0xD0, 0xD0]), Align::Start));
    x += search + 14.0;
    // A folder: its tab, its body and a blue band.
    marks.push(rect(x, cy - 12.0, x + 13.0, cy - 6.0, 2.0, Paint::Rgb([0xE8, 0xA8, 0x1E])));
    marks.push(rect(x, cy - 9.0, x + 32.0, cy + 12.0, 2.5, Paint::Rgb([0xF8, 0xC8, 0x3A])));
    marks.push(rect(x + 10.0, cy + 5.0, x + 22.0, cy + 9.0, 1.5, Paint::Rgb([0x1F, 0x6F, 0xD8])));
    // The time and date, then the tray to their left.
    let clock = w - 14.0;
    marks.push(text(clock, cy - 9.0, 12.5, false, "9:41 AM", light, Align::End));
    marks.push(text(clock, cy + 9.0, 12.5, false, "1/1/2026", light, Align::End));
    let mut t = clock - 86.0;
    // Battery.
    marks.push(Mark::Rect(Shape { x0: t - 20.0, y0: cy - 6.0, x1: t - 2.0, y1: cy + 6.0, radius: 2.5, fill: None, stroke: Some((1.4, light)) }));
    marks.push(rect(t - 17.5, cy - 3.5, t - 8.0, cy + 3.5, 1.0, light));
    marks.push(rect(t - 1.5, cy - 2.5, t, cy + 2.5, 1.0, light));
    t -= 34.0;
    // Sound: a speaker and its waves.
    marks.push(rect(t - 16.0, cy - 3.5, t - 11.0, cy + 3.5, 1.0, light));
    marks.push(Mark::Wedge { cx: t - 13.0, cy, r: 9.0, from: -std::f64::consts::FRAC_PI_4, to: std::f64::consts::FRAC_PI_4, paint: light });
    t -= 30.0;
    // Wi-Fi.
    marks.push(Mark::Wedge {
        cx: t - 9.0,
        cy: cy + 6.0,
        r: 13.0,
        from: -std::f64::consts::FRAC_PI_4 * 3.0,
        to: -std::f64::consts::FRAC_PI_4,
        paint: light,
    });
    t -= 34.0;
    // More: a chevron pointing up.
    marks.push(text(t - 8.0, cy + 2.0, 16.0, false, "^", muted, Align::Middle));
    Bars { top, bottom: task, marks: marks.into_iter().map(|m| m.lowered(top)).collect() }
}

/// The bars of `device` on its screen of `size` (turned to landscape or not); a browser shows
/// `title` at `address`.
pub fn bars(device: &str, size: (f64, f64), landscape: bool, title: &str, address: &str) -> Bars {
    match (kind(device), device) {
        (Some(Kind::SafeArea), _) => safe_area(device, size, landscape),
        (Some(Kind::Browser), "MacBook Air") => laptop(size.0, title, address),
        (Some(Kind::Browser), _) => desktop(size, title, address),
        (None, _) => Bars::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::PrototypeSettings;

    fn bounds(m: &Mark) -> (f64, f64, f64, f64) {
        match m {
            Mark::Rect(s) => (s.x0, s.y0, s.x1, s.y1),
            Mark::Wedge { .. } | Mark::Outline { .. } => {
                let p = m.points();
                let f = |g: fn(&(f64, f64)) -> f64, max: bool| {
                    p.iter().map(g).fold(if max { f64::MIN } else { f64::MAX }, if max { f64::max } else { f64::min })
                };
                (f(|p| p.0, false), f(|p| p.1, false), f(|p| p.0, true), f(|p| p.1, true))
            }
            Mark::Text { x, y, size, .. } => (*x, y - size / 2.0, *x, y + size / 2.0),
        }
    }

    #[test]
    fn every_devices_bars_lie_on_its_screen_and_a_browsers_leave_a_page_between_them() {
        for d in PrototypeSettings::DEVICES {
            for landscape in [false, true].into_iter().filter(|l| !l || d.rotates) {
                let size = if landscape { (d.height, d.width) } else { (d.width, d.height) };
                let b = bars(d.name, size, landscape, "Home", "example.com");
                assert!(!b.marks.is_empty(), "{} shows bars", d.name);
                for m in &b.marks {
                    let (x0, y0, x1, y1) = bounds(m);
                    let inside = x0 >= -1e-9 && x1 <= size.0 + 1e-9 && y0 >= -1e-9 && y1 <= size.1 + 1e-9;
                    assert!(inside, "{} landscape {landscape}: {m:?} outside", d.name);
                }
                // Every device's bars take part of the screen from the page, and no mark lies on
                // the page left between them.
                assert!(b.top + b.bottom > 0.0, "{}: the bars keep room", d.name);
                assert!(b.top + b.bottom < size.1 / 2.0, "{}: the page keeps most of the screen", d.name);
                {
                    for m in &b.marks {
                        let (_, y0, _, y1) = bounds(m);
                        assert!(y1 <= b.top + 1e-9 || y0 >= size.1 - b.bottom - 1e-9, "{}: {m:?} on the page", d.name);
                    }
                }
            }
        }
    }
}
