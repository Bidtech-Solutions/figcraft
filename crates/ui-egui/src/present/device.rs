use figcraft_doc::device_bars::{Align, Bars, Mark, Paint};
use figcraft_doc::device_body::{GLASS, Part, body};

use super::{Color32, CornerRadius, DeviceColor, Rect, Stroke, StrokeKind, pos2, vec2};

fn rgb([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Paint `part` of a body round the screen at `s`.
fn paint(p: &egui::Painter, s: Rect, part: &Part) {
    let r = Rect::from_min_max(pos2(s.min.x + part.x0 as f32, s.min.y + part.y0 as f32), pos2(s.min.x + part.x1 as f32, s.min.y + part.y1 as f32));
    let c = |v: f64| v.clamp(0.0, 255.0) as u8;
    let [nw, ne, se, sw] = part.radius;
    let radius = CornerRadius { nw: c(nw), ne: c(ne), se: c(se), sw: c(sw) };
    p.rect_filled(r, radius, rgb(part.fill));
    if let Some((w, col)) = part.stroke {
        p.rect_stroke(r, radius, Stroke::new(w as f32, rgb(col)), StrokeKind::Inside);
    }
}

fn size(s: Rect) -> (f64, f64) {
    (f64::from(s.width()), f64::from(s.height()))
}

/// Body of the presentation device behind the screen `s` (drawn in code from
/// [`figcraft_doc::device_body`]: rounded slabs in the device's colour with black glass round the
/// screen).
pub(super) fn device_body(p: &egui::Painter, device: &str, s: Rect, landscape: bool, color: DeviceColor) {
    for part in &body(device, size(s), landscape, color.rgb).under {
        paint(p, s, part);
    }
}

/// What sits on top of the screen: rounded screen corners (glass masks the frame's square
/// corners) and a phone's camera pill (at the left when turned to landscape).
pub(super) fn device_glass(p: &egui::Painter, device: &str, s: Rect, landscape: bool) {
    let b = body(device, size(s), landscape, GLASS);
    if b.screen_radius <= 0.0 {
        return;
    }
    p.add(corner_masks(s, b.screen_radius as f32, rgb(GLASS)));
    for part in &b.over {
        paint(p, s, part);
    }
}

/// Fill what lies between each corner of `s` and its rounding of radius `r` (fans of triangles
/// from the corner to the arc).
fn corner_masks(s: Rect, r: f32, color: Color32) -> egui::Shape {
    const SEGMENTS: usize = 12;
    if !(r.is_finite() && r > 0.0) {
        return egui::Shape::Noop;
    }
    let mut mesh = egui::Mesh::default();
    // (corner, centre of its arc, angle the arc starts at).
    let corners = [
        (s.left_top(), s.left_top() + vec2(r, r), std::f32::consts::PI),
        (s.right_top(), s.right_top() + vec2(-r, r), std::f32::consts::FRAC_PI_2 * 3.0),
        (s.right_bottom(), s.right_bottom() + vec2(-r, -r), 0.0),
        (s.left_bottom(), s.left_bottom() + vec2(r, -r), std::f32::consts::FRAC_PI_2),
    ];
    for (corner, centre, start) in corners {
        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex(corner, color);
        for k in 0..=SEGMENTS {
            let a = start + std::f32::consts::FRAC_PI_2 * k as f32 / SEGMENTS as f32;
            mesh.colored_vertex(centre + r * vec2(a.cos(), a.sin()), color);
        }
        for k in 0..SEGMENTS as u32 {
            mesh.add_triangle(base, base + 1 + k, base + 2 + k);
        }
    }
    egui::Shape::mesh(mesh)
}

/// The ink of the bars over top-level `frame`'s screen: what reads on its colour (its first solid
/// fill, else the page's background `bg`).
pub(super) fn frame_ink(doc: &figcraft_doc::Document, frame: figcraft_doc::NodeId, bg: Color32) -> Color32 {
    let c = frame_fill(doc, frame, bg);
    rgb(figcraft_doc::device_bars::ink([c.r(), c.g(), c.b()]))
}

/// The colour of top-level `frame`'s screen: its first solid fill, else the page's `bg`. It fills
/// the bands the system bars keep, so they read as the screen's own.
pub(super) fn frame_fill(doc: &figcraft_doc::Document, frame: figcraft_doc::NodeId, bg: Color32) -> Color32 {
    use figcraft_color::PaintKind;
    let fill = doc.node(frame).and_then(|n| {
        n.fills.iter().rev().filter(|p| p.visible && p.opacity > 0.5).find_map(|p| match &p.kind {
            PaintKind::Solid { color } if color.a > 0.5 => Some(color.to_rgba8()),
            _ => None,
        })
    });
    fill.map_or(bg, |[r, g, b, _]| rgb([r, g, b]))
}

/// Paint the device's system `bars` round the screen `s` shown at `scale` (screen points to
/// pixels), the screen's own marks in `ink`.
pub(super) fn device_bars(p: &egui::Painter, bars: &Bars, s: Rect, scale: f64, ink: Color32) {
    let at = |x: f64, y: f64| pos2(s.min.x + (x * scale) as f32, s.min.y + (y * scale) as f32);
    let colour = |paint: Paint| match paint {
        Paint::Ink(a) => ink.gamma_multiply(a),
        Paint::Rgb(c) => rgb(c),
    };
    for m in &bars.marks {
        match m {
            Mark::Rect(r) => {
                let rect = Rect::from_min_max(at(r.x0, r.y0), at(r.x1, r.y1));
                let radius = CornerRadius::same((r.radius * scale).clamp(0.0, 255.0) as u8);
                if let Some(f) = r.fill {
                    p.rect_filled(rect, radius, colour(f));
                }
                if let Some((w, c)) = r.stroke {
                    p.rect_stroke(rect, radius, Stroke::new((w * scale) as f32, colour(c)), StrokeKind::Inside);
                }
            }
            Mark::Wedge { paint, .. } => {
                let points = m.points().into_iter().map(|(x, y)| at(x, y)).collect();
                p.add(egui::Shape::convex_polygon(points, colour(*paint), Stroke::NONE));
            }
            Mark::Outline { rings, paint } => {
                let c = colour(*paint);
                for ring in rings {
                    let v: Vec<egui::Pos2> = ring.iter().map(|(x, y)| at(*x, *y)).collect();
                    let mut mesh = egui::Mesh { indices: crate::icons::triangulate(&v), ..Default::default() };
                    v.into_iter().for_each(|p| mesh.colored_vertex(p, c));
                    p.add(egui::Shape::mesh(mesh));
                }
            }
            Mark::Text { x, y, size, text, paint, align, .. } => {
                let anchor = match align {
                    Align::Start => egui::Align2::LEFT_CENTER,
                    Align::Middle => egui::Align2::CENTER_CENTER,
                    Align::End => egui::Align2::RIGHT_CENTER,
                };
                p.text(at(*x, *y), anchor, text, egui::FontId::proportional((size * scale) as f32), colour(*paint));
            }
        }
    }
}
