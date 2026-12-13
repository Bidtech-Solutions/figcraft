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
