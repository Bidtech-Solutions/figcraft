//! The body of a presentation device drawn round its screen, as plain shapes: the presenter paints
//! them with its painter and the HTML prototype export writes them as SVG, so both show the same
//! device. Everything is in screen points with the screen's top-left corner at (0, 0).

/// One rounded rectangle of a device's body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    /// Corner radii: top-left, top-right, bottom-right, bottom-left.
    pub radius: [f64; 4],
    pub fill: [u8; 3],
    /// An outline drawn inside the edge: its width and colour.
    pub stroke: Option<(f64, [u8; 3])>,
}

impl Part {
    fn new(x0: f64, y0: f64, x1: f64, y1: f64, r: f64, fill: [u8; 3]) -> Part {
        let r = r.max(0.0);
        Part { x0, y0, x1, y1, radius: [r; 4], fill, stroke: None }
    }

    pub fn width(&self) -> f64 {
        self.x1 - self.x0
    }

    pub fn height(&self) -> f64 {
        self.y1 - self.y0
    }
}

/// A device's body round a screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    /// How far the body reaches past the screen: each side, top, bottom.
    pub outset: (f64, f64, f64),
    /// What lies under the screen, bottom-most first.
    pub under: Vec<Part>,
    /// The screen's corner radius (the glass covers its square corners).
    pub screen_radius: f64,
    /// What lies over the screen: a phone's camera pill.
    pub over: Vec<Part>,
}

/// How far a phone's camera pill sits in from the screen's top edge past its own half height
/// (points), so the status bar's time and icons line up with it.
pub const ISLAND_DROP: f64 = 12.0;

/// The black glass round a device's screen.
pub const GLASS: [u8; 3] = [0x16, 0x16, 0x18];

/// The width of a device's screen of `(w, h)` held upright (its short side when turned).
pub fn upright_w((w, h): (f64, f64), landscape: bool) -> f64 {
    if landscape { h } else { w }
}

/// The bezel round device `device`'s screen of upright width `w`, and the screen's corner radius.
pub fn bezel(device: &str, w: f64) -> (f64, f64) {
    match device {
        "MacBook Air" => ((w * 0.025).max(6.0), 0.0),
        "Desktop" => ((w * 0.02).max(6.0), 0.0),
        d if d.starts_with("iPad") => ((w * 0.05).max(8.0), w * 0.04),
        _ => ((w * 0.06).max(6.0), w * 0.13),
    }
}

/// How far a device's body reaches past its screen of `size`: (each side, top, bottom). A phone
/// turned to landscape has its side buttons above and below.
pub fn outset(device: &str, size: (f64, f64), landscape: bool) -> (f64, f64, f64) {
    let w = upright_w(size, landscape);
    let (b, _) = bezel(device, w);
    match device {
        "MacBook Air" => (b + w * 0.08, b, b + (w * 0.022).max(6.0)),
        "Desktop" => (b, b, b + w * 0.08 + 6.0),
        _ if landscape => (b, b + 3.0, b + 3.0),
        _ => (b + 3.0, b, b),
    }
}

/// A device colour lighter (`k` > 0, towards white) or darker (`k` < 0, towards black).
pub fn shade(rgb: [u8; 3], k: f64) -> [u8; 3] {
    let k = k.clamp(-1.0, 1.0);
    rgb.map(|c| {
        let c = f64::from(c);
        (if k >= 0.0 { c + (255.0 - c) * k } else { c * (1.0 + k) }).round().clamp(0.0, 255.0) as u8
    })
}

/// The body of `device` in colour `rgb` round its screen of `size`: rounded slabs in the device's
/// colour with black glass round the screen. Turned to landscape (a quarter turn
/// counter-clockwise), a phone's left side is at the bottom.
pub fn body(device: &str, size: (f64, f64), landscape: bool, rgb: [u8; 3]) -> Body {
    let (sw, sh) = size;
    let (main, edge, metal) = (shade(rgb, 0.0), shade(rgb, -0.3), shade(rgb, 0.12));
    let w = upright_w(size, landscape);
    let (b, screen_r) = bezel(device, w);
    // The coloured band round the glass.
    let band = (w * 0.016).clamp(1.5, (b * 0.5).max(1.5));
    let shrink = |p: Part, by: f64, r: f64, fill| Part::new(p.x0 + by, p.y0 + by, p.x1 - by, p.y1 - by, r, fill);
    let slab = Part::new(-b, -b, sw + b, sh + b, 0.0, main);
    let mut under = Vec::new();
    let mut over = Vec::new();
    match device {
        "MacBook Air" => {
            // The lid's coloured edge round black glass, then the base: a thin slab wider than
            // the lid, with a finger notch.
            let lid = Part { radius: [b * 1.2; 4], ..slab };
            under.push(lid);
            under.push(shrink(lid, band, b * 1.2 - band, GLASS));
            let base = Part {
                radius: [2.0, 2.0, 10.0, 10.0],
                ..Part::new(lid.x0 - w * 0.08, lid.y1, lid.x1 + w * 0.08, lid.y1 + (w * 0.022).max(6.0), 0.0, metal)
            };
            let cx = (base.x0 + base.x1) / 2.0;
            under.push(base);
            under.push(Part::new(cx - w * 0.06, base.y0, cx + w * 0.06, base.y0 + 3.0, 2.0, edge));
        }
        "Desktop" => {
            let screen = Part { radius: [8.0; 4], ..slab };
            under.push(screen);
            under.push(shrink(screen, band, 8.0 - band, GLASS));
            let cx = (screen.x0 + screen.x1) / 2.0;
            let neck = Part::new(cx - w * 0.06, screen.y1, cx + w * 0.06, screen.y1 + w * 0.08, 0.0, metal);
            under.push(neck);
            under.push(Part::new(neck.x0 - w * 0.06, neck.y1, neck.x1 + w * 0.06, neck.y1 + 6.0, 3.0, edge));
        }
        _ => {
            // Phones and tablets: a rounded slab (phones with side buttons).
            if !device.starts_with("iPad") {
                // (on the left side, from the top, length) as fractions of the upright side.
                for (left, f0, h) in [(true, 0.18, 0.06), (true, 0.27, 0.1), (false, 0.24, 0.13)] {
                    let btn = if landscape {
                        let y = if left { slab.y1 - 0.5 } else { slab.y0 - 2.5 };
                        let x = slab.x0 + slab.width() * f0;
                        Part::new(x, y, x + slab.width() * h, y + 2.5, 1.0, edge)
                    } else {
                        let x = if left { slab.x0 - 2.0 } else { slab.x1 };
                        let y = slab.y0 + slab.height() * f0;
                        Part::new(x, y, x + 2.5, y + slab.height() * h, 1.0, edge)
                    };
                    under.push(btn);
                }
            }
            under.push(Part { radius: [screen_r + b; 4], stroke: Some((1.0, edge)), ..slab });
            // The glass reaches round the screen's square corners.
            let glass = b - band;
            under.push(shrink(slab, band, (screen_r + glass).min(glass * 3.4), GLASS));
            if device.starts_with("iPhone") {
                // The camera sits a little way in from the screen's edge, as on the phone.
                let (cx, cy) = if landscape { (w * 0.045 + ISLAND_DROP, sh / 2.0) } else { (sw / 2.0, w * 0.045 + ISLAND_DROP) };
                let (pw, ph) = if landscape { (w * 0.085, w * 0.3) } else { (w * 0.3, w * 0.085) };
                over.push(Part::new(cx - pw / 2.0, cy - ph / 2.0, cx + pw / 2.0, cy + ph / 2.0, w * 0.0425, [0, 0, 0]));
            }
        }
    }
    let screen_radius = screen_r.min(sw / 2.0).min(sh / 2.0).max(0.0);
    Body { outset: outset(device, size, landscape), under, screen_radius, over }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::PrototypeSettings;

    #[test]
    fn every_body_lies_within_its_outset_round_the_screen() {
        for d in PrototypeSettings::DEVICES {
            for landscape in [false, true] {
                let size = if landscape { (d.height, d.width) } else { (d.width, d.height) };
                let b = body(d.name, size, landscape, [0x80; 3]);
                let (x, top, bottom) = b.outset;
                for p in b.under.iter().chain(&b.over) {
                    let inside = p.x0 >= -x - 1e-9 && p.y0 >= -top - 1e-9 && p.x1 <= size.0 + x + 1e-9 && p.y1 <= size.1 + bottom + 1e-9;
                    assert!(inside && p.width() > 0.0 && p.height() > 0.0, "{} landscape {landscape}: {p:?} outside {:?}", d.name, b.outset);
                }
                assert!(!b.under.is_empty() && b.screen_radius <= size.0.min(size.1) / 2.0, "{}", d.name);
            }
        }
    }
}
