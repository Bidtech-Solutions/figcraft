//! Guests' pictures: each guest is named after an Indonesian dish (`figcraft_collab::guest`), and
//! their avatar is that dish's illustration, `assets/guest-avatars/<dish>.svg` (the project's own
//! drawings, ATTRIBUTION.md). Each is drawn once by FigCraft's own SVG import and renderer at the
//! size avatars take, kept as a texture, and shown inside a ring of the guest's colour.

use egui::{Color32, ColorImage, Painter, Pos2, Rect, Stroke, TextureHandle, TextureOptions, pos2, vec2};
use figcraft_engine::doc::Document;
use figcraft_engine::figcraft_collab::guest;

/// The illustrations, in `guest::DISHES` order.
const PICTURES: [&[u8]; 12] = [
    include_bytes!("../../../assets/guest-avatars/rendang.svg"),
    include_bytes!("../../../assets/guest-avatars/nasi-goreng.svg"),
    include_bytes!("../../../assets/guest-avatars/soto.svg"),
    include_bytes!("../../../assets/guest-avatars/sate.svg"),
    include_bytes!("../../../assets/guest-avatars/bakso.svg"),
    include_bytes!("../../../assets/guest-avatars/gado-gado.svg"),
    include_bytes!("../../../assets/guest-avatars/martabak.svg"),
    include_bytes!("../../../assets/guest-avatars/pempek.svg"),
    include_bytes!("../../../assets/guest-avatars/rawon.svg"),
    include_bytes!("../../../assets/guest-avatars/gudeg.svg"),
    include_bytes!("../../../assets/guest-avatars/klepon.svg"),
    include_bytes!("../../../assets/guest-avatars/cendol.svg"),
];

/// The illustrations' own size (their viewBox).
const SIDE: f64 = 64.0;

/// Draw `name`'s dish as their avatar when they are a guest; false (nothing drawn) otherwise, or
/// when the picture couldn't be made (the caller then draws initials).
pub fn draw(painter: &Painter, center: Pos2, r: f32, name: &str, fill: Color32) -> bool {
    let Some(dish) = guest::dish(name) else { return false };
    // Two sizes cover the avatars on screen: crisp without a texture per zoom step.
    let px = if 2.0 * r * painter.ctx().pixels_per_point() <= 64.0 { 64 } else { 128 };
    let Some(tex) = texture(painter.ctx(), dish, px) else { return false };
    let rect = Rect::from_center_size(center, vec2(2.0 * r, 2.0 * r));
    painter.image(tex.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    painter.circle_stroke(center, r - 0.75, Stroke::new(1.5, fill));
    true
}

/// Dish `dish`'s picture `px` pixels square, made the first time it is asked for.
fn texture(ctx: &egui::Context, dish: usize, px: u32) -> Option<TextureHandle> {
    let id = egui::Id::unique(("guest_avatar", dish, px));
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(t);
    }
    let image = picture(dish, px)?;
    let t = ctx.load_texture(format!("guest-avatar-{dish}-{px}"), image, TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    Some(t)
}

/// Dish `dish`'s illustration drawn `px` pixels square.
pub(crate) fn picture(dish: usize, px: u32) -> Option<ColorImage> {
    let svg = PICTURES.get(dish)?;
    let mut doc = Document::new("Guest");
    let page = doc.pages.first().copied()?;
    let id = figcraft_svg::import_svg(&mut doc, svg, page, 0.0, 0.0, "Guest").ok()?;
    let pix = figcraft_render::render_node(&doc, id, f64::from(px) / SIDE)?;
    let size = [pix.width() as usize, pix.height() as usize];
    Some(ColorImage::from_rgba_premultiplied(size, pix.data()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every dish has its picture, drawn at the size asked for, and pictures differ.
    #[test]
    fn every_guest_dish_has_a_picture_of_its_own() {
        assert_eq!(PICTURES.len(), guest::DISHES.len());
        let mut seen = Vec::new();
        for dish in 0..guest::DISHES.len() {
            let p = picture(dish, 64).unwrap_or_else(|| panic!("{} has no picture", guest::DISHES[dish]));
            assert!(p.size[0] >= 60 && p.size[1] >= 60, "{}: {:?}", guest::DISHES[dish], p.size);
            // Something is drawn: not all transparent.
            assert!(p.pixels.iter().any(|c| c.a() > 0), "{}", guest::DISHES[dish]);
            assert!(!seen.contains(&p.pixels), "{} looks like another dish", guest::DISHES[dish]);
            seen.push(p.pixels);
        }
    }
}
