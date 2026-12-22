//! The organisation's font library: font files an administrator added, kept as blobs
//! (`fonts/<id>`), so text in Bidtech's typefaces looks the same for everyone, the agents and the
//! pictures the portal makes.
//!
//! The portal loads every library font into the fonts of its own process at start and when one is
//! added ([`load_all`], [`add`]): the agents' sessions, thumbnails and downloads all lay text out
//! with them. Browsers get the list on the editor's page and load each file themselves. A font
//! deleted from the library stays loaded in the portal until it restarts; files already using it
//! keep their text and draw it with another font once it is gone.

use std::sync::Arc;

use sha2::{Digest, Sha256};

use crate::blobs::Blobs;
use crate::db::{Db, FontRow, Result};

/// The largest font file kept.
pub const MAX_BYTES: usize = 50 * 1024 * 1024;

/// Why a font file was refused, as the person reads it (English: the key of its translation).
pub type Refused = &'static str;

pub fn blob_key(id: &str) -> String {
    format!("fonts/{id}")
}

/// What a font file holds, from its first face.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontInfo {
    pub family: String,
    pub style: String,
    /// The weights it draws: one for a static font, the `wght` axis's range for a variable one.
    pub weight_min: i64,
    pub weight_max: i64,
    pub italic: bool,
}

/// What the first face in `bytes` (a .ttf, .otf, .ttc or .otc file) is.
pub fn read_names(bytes: &[u8]) -> std::result::Result<FontInfo, Refused> {
    if bytes.len() > MAX_BYTES {
        return Err("The font file is too large.");
    }
    let shared = figcraft_text::fontdb::FontBytes::Shared(Arc::new(bytes.to_vec()));
    let face = figcraft_text::fontdb::Face::from_bytes(shared, 0, None, None).ok_or("That isn't a font file (TTF, OTF, TTC or OTC).")?;
    let (weight_min, weight_max) = match face.axes.iter().find(|a| a.tag == "wght") {
        // Whole weights, within what CSS takes.
        Some(a) => (a.min.round().clamp(1.0, 1000.0) as i64, a.max.round().clamp(1.0, 1000.0) as i64),
        None => (i64::from(face.weight), i64::from(face.weight)),
    };
    Ok(FontInfo { family: face.family.clone(), style: face.style.clone(), weight_min, weight_max, italic: face.italic })
}

/// Add a font file `user` (an administrator) uploaded, and load it. `Ok(Err)`: refused, with why.
pub fn add(db: &Db, blobs: &dyn Blobs, user: i64, file_name: &str, bytes: &[u8]) -> Result<std::result::Result<FontRow, Refused>> {
    let info = match read_names(bytes) {
        Ok(n) => n,
        Err(why) => return Ok(Err(why)),
    };
    let sha256: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
    if db.font_by_hash(&sha256)?.is_some() {
        return Ok(Err("That font file is in the library already."));
    }
    let base = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    let f = FontRow {
        id: crate::assets::new_id()?,
        family: info.family,
        style: info.style,
        file_name: crate::db::clean_name(base).unwrap_or_else(|_| "font".into()),
        sha256,
        bytes: i64::try_from(bytes.len()).unwrap_or(i64::MAX),
        added_by: Some(user),
        created: crate::secret::now(),
        weight_min: info.weight_min,
        weight_max: info.weight_max,
        italic: info.italic,
    };
    blobs.put(&blob_key(&f.id), bytes)?;
    if let Err(e) = db.add_font(&f) {
        let _ = blobs.delete(&blob_key(&f.id));
        return Err(e);
    }
    db.audit(Some(user), "font added", &f.id, &format!("{} {}", f.family, f.style))?;
    figcraft_text::load_font_bytes(bytes.to_vec());
    Ok(Ok(f))
}

/// Take font `id` out of the library (it stays loaded in this process until it restarts).
pub fn remove(db: &Db, blobs: &dyn Blobs, user: i64, id: &str) -> Result<bool> {
    let Some(f) = db.font(id)? else { return Ok(false) };
    db.delete_font(id)?;
    blobs.delete(&blob_key(id))?;
    db.audit(Some(user), "font deleted", id, &format!("{} {}", f.family, f.style))?;
    Ok(true)
}

/// Load every library font into this process's fonts; the families loaded. A font whose file
/// can't be read is skipped with a log line, so one bad file doesn't stop the portal.
pub fn load_all(db: &Db, blobs: &dyn Blobs) -> Result<Vec<String>> {
    // The machine's fonts first: the image installs Bidtech's brand typefaces there
    // (packaging/bidtech/fonts.lock). Indexed now rather than when a file first loads, so every
    // font the portal has is known from the start, and a family outside them is missing
    // (design.lint's type.missing-font), not merely not scanned yet.
    figcraft_text::scan_system_fonts();
    let mut families = Vec::new();
    for f in db.fonts()? {
        match blobs.get(&blob_key(&f.id)) {
            Ok(Some(bytes)) => {
                // Fonts added before the weights were kept get them now.
                if let Ok(i) = read_names(&bytes)
                    && (i.weight_min, i.weight_max, i.italic) != (f.weight_min, f.weight_max, f.italic)
                {
                    db.set_font_shape(&f.id, i.weight_min, i.weight_max, i.italic)?;
                }
                families.extend(figcraft_text::load_font_bytes(bytes));
            }
            Ok(None) => log::warn!("font {} ({} {}) has no file in {}", f.id, f.family, f.style, blobs.describe()),
            Err(e) => log::warn!("font {} ({} {}): {e}", f.id, f.family, f.style),
        }
    }
    families.sort();
    families.dedup();
    Ok(families)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_font_files_come_in() {
        assert!(read_names(b"not a font at all").is_err());
        assert!(read_names(&[0u8; 64]).is_err());
    }
}
