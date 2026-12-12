//! Assets: pictures and videos kept on the portal for designs (logos, product photos, clips), uploaded by people in
//! the browser, by an agent through a one-time upload link, or fetched from an address. Agents
//! place them in a file by id, so the bytes never pass through a conversation.
//!
//! An asset lives in a folder and follows its access: anyone who may open the folder may see and
//! use its assets, editors and owners may add, rename and delete them. An asset at the top level is
//! its owner's own. Every picture coming in goes through [`ingest`]: only PNG, JPEG, WebP, GIF and
//! SVG, or a video FigCraft plays (MP4, MOV, WebM), and pictures larger than [`MAX_SIDE`] are scaled down, so one upload can't take the
//! server's memory when it is decoded (by the agents' engine, the browsers, the thumbnails).

use std::io::Cursor;

use image::{ImageFormat, ImageReader};
use sha2::{Digest, Sha256};

use crate::blobs::Blobs;
use crate::db::{AssetRow, Db, Result};
use crate::roles::Role;

/// The longest side a kept picture has, in pixels.
pub const MAX_SIDE: u32 = 4096;
/// The most pixels a picture coming in may have (before it is scaled down).
const MAX_PIXELS: u64 = 80_000_000;
/// The largest SVG kept.
pub const MAX_SVG: usize = 2 * 1024 * 1024;

/// A picture ready to keep.
#[derive(Debug)]
pub struct Picture {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
    /// In pixels; 0 for SVG.
    pub width: u32,
    pub height: u32,
}

impl Picture {
    pub fn is_svg(&self) -> bool {
        self.mime == "image/svg+xml"
    }
}

/// Whether an asset of type `mime` is a video.
pub fn is_video(mime: &str) -> bool {
    mime.starts_with("video/")
}

/// Why a picture was refused, as the person reads it (English: the key of its translation).
pub type Refused = &'static str;

pub const NOT_A_PICTURE: Refused = "That isn't a picture or video the portal keeps (PNG, JPEG, WebP, GIF, SVG, MP4, MOV or WebM).";
pub const NOT_A_VIDEO: Refused =
    "That video can't be played here: MP4 and MOV need H.264 or HEVC video, WebM VP9 or AV1, at most 8192 pixels a side.";
pub const TOO_LARGE: Refused = "The picture is too large.";

/// Whether `bytes` look like SVG markup.
fn looks_svg(bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else { return false };
    let head = text.trim_start_matches('\u{feff}').trim_start();
    (head.starts_with("<?xml") || head.starts_with("<svg") || head.starts_with("<!--") || head.starts_with("<!DOCTYPE svg")) && text.contains("<svg")
}

/// A video coming in, kept as it is when FigCraft plays it (its type from how the file starts).
fn video(bytes: &[u8]) -> std::result::Result<Picture, Refused> {
    let (width, height) = figcraft_format::video::size(bytes).ok_or(NOT_A_VIDEO)?;
    let mime = match bytes.get(..12) {
        Some([0x1a, 0x45, 0xdf, 0xa3, ..]) => "video/webm",
        Some(head) if &head[4..8] == b"ftyp" && &head[8..12] == b"qt  " => "video/quicktime",
        _ => "video/mp4",
    };
    Ok(Picture { bytes: bytes.to_vec(), mime, width, height })
}

/// Check a picture or video coming in, and scale a picture down past [`MAX_SIDE`].
pub fn ingest(bytes: &[u8]) -> std::result::Result<Picture, Refused> {
    if figcraft_format::video::looks_like_movie(bytes) {
        return video(bytes);
    }
    if looks_svg(bytes) {
        if bytes.len() > MAX_SVG {
            return Err(TOO_LARGE);
        }
        return Ok(Picture { bytes: bytes.to_vec(), mime: "image/svg+xml", width: 0, height: 0 });
    }
    let reader = || ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|_| NOT_A_PICTURE);
    let format = reader()?.format().ok_or(NOT_A_PICTURE)?;
    let mime = match format {
        ImageFormat::Png => "image/png",
        ImageFormat::Jpeg => "image/jpeg",
        ImageFormat::WebP => "image/webp",
        ImageFormat::Gif => "image/gif",
        _ => return Err(NOT_A_PICTURE),
    };
    let (w, h) = reader()?.into_dimensions().map_err(|_| NOT_A_PICTURE)?;
    if w == 0 || h == 0 {
        return Err(NOT_A_PICTURE);
    }
    if u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err(TOO_LARGE);
    }
    if w.max(h) <= MAX_SIDE {
        return Ok(Picture { bytes: bytes.to_vec(), mime, width: w, height: h });
    }
    let img = reader()?.decode().map_err(|_| NOT_A_PICTURE)?;
    let small = img.resize(MAX_SIDE, MAX_SIDE, image::imageops::FilterType::Lanczos3);
    let mut out = Cursor::new(Vec::new());
    // A photo stays a JPEG; anything else becomes PNG (it may have transparency).
    let mime = if format == ImageFormat::Jpeg {
        let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90);
        small.to_rgb8().write_with_encoder(enc).map_err(|_| NOT_A_PICTURE)?;
        "image/jpeg"
    } else {
        small.write_to(&mut out, ImageFormat::Png).map_err(|_| NOT_A_PICTURE)?;
        "image/png"
    };
    Ok(Picture { bytes: out.into_inner(), mime, width: small.width(), height: small.height() })
}

/// The blob an asset's bytes are kept as.
pub fn blob_key(id: &str) -> String {
    format!("assets/{id}")
}

/// 64 random bits as hex: an asset's id.
pub fn new_id() -> Result<String> {
    let mut b = [0u8; 8];
    getrandom::fill(&mut b).map_err(|e| format!("no secure random numbers: {e}"))?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// `user`'s role on the assets of `folder` (None: their own, at the top level). None: they may not
/// see them (or the folder is in the trash).
pub fn place_role(db: &Db, user: i64, folder: Option<i64>) -> Result<Option<Role>> {
    match folder {
        None => Ok(Some(Role::Owner)),
        Some(f) => {
            if db.folder(f)?.is_none() || db.folder_trashed(f)? {
                return Ok(None);
            }
            db.folder_role(user, f)
        }
    }
}

/// `user`'s role on asset `a`.
pub fn role_on(db: &Db, user: i64, a: &AssetRow) -> Result<Option<Role>> {
    match a.folder {
        Some(f) => place_role(db, user, Some(f)),
        None => Ok((a.owner == user).then_some(Role::Owner)),
    }
}

/// The assets of `folder` as `user` sees them, with their role there. None: they may not.
pub fn list(db: &Db, user: i64, folder: Option<i64>) -> Result<Option<(Role, Vec<AssetRow>)>> {
    let Some(role) = place_role(db, user, folder)? else { return Ok(None) };
    Ok(Some((role, db.assets_in(folder, user)?)))
}

/// Asset `id` if `user` may see it, with their role on it.
pub fn find(db: &Db, user: i64, id: &str) -> Result<Option<(AssetRow, Role)>> {
    let Some(a) = db.asset(id)? else { return Ok(None) };
    Ok(role_on(db, user, &a)?.map(|r| (a, r)))
}

/// An asset's name from a file name: without folders or extension.
pub fn name_from(file_name: &str) -> String {
    let base = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    let stem = base.rsplit_once('.').map_or(base, |(s, _)| s);
    crate::db::clean_name(stem).unwrap_or_else(|_| "Image".into())
}

/// Keep `bytes` as an asset of `user` in `folder`. `Ok(Err)`: refused (they may not add there, or
/// it isn't a picture), with why.
pub fn add(db: &Db, blobs: &dyn Blobs, user: i64, folder: Option<i64>, name: &str, bytes: &[u8]) -> Result<std::result::Result<AssetRow, Refused>> {
    if !place_role(db, user, folder)?.is_some_and(Role::can_edit) {
        return Ok(Err("You can't add assets here."));
    }
    let pic = match ingest(bytes) {
        Ok(p) => p,
        Err(why) => return Ok(Err(why)),
    };
    let a = AssetRow {
        id: new_id()?,
        folder,
        owner: user,
        name: crate::db::clean_name(name).unwrap_or_else(|_| "Image".into()),
        mime: pic.mime.into(),
        bytes: i64::try_from(pic.bytes.len()).unwrap_or(i64::MAX),
        width: pic.width.into(),
        height: pic.height.into(),
        sha256: Sha256::digest(&pic.bytes).iter().map(|b| format!("{b:02x}")).collect(),
        created: crate::secret::now(),
    };
    blobs.put(&blob_key(&a.id), &pic.bytes)?;
    if let Err(e) = db.add_asset(&a) {
        let _ = blobs.delete(&blob_key(&a.id));
        return Err(e);
    }
    db.audit(Some(user), "asset added", &a.id, &a.name)?;
    Ok(Ok(a))
}

/// The bytes of asset `a`.
pub fn bytes(blobs: &dyn Blobs, a: &AssetRow) -> Result<Vec<u8>> {
    blobs.get(&blob_key(&a.id))?.ok_or_else(|| format!("asset {} has no bytes", a.id))
}

/// Delete asset `id` if `user` may (editor or owner where it is). False: they may not, or it isn't.
pub fn remove(db: &Db, blobs: &dyn Blobs, user: i64, id: &str) -> Result<bool> {
    let Some((a, role)) = find(db, user, id)? else { return Ok(false) };
    if !role.can_edit() {
        return Ok(false);
    }
    db.delete_asset(&a.id)?;
    blobs.delete(&blob_key(&a.id))?;
    db.audit(Some(user), "asset deleted", &a.id, &a.name)?;
    Ok(true)
}

/// Rename asset `id` if `user` may.
pub fn rename(db: &Db, user: i64, id: &str, name: &str) -> Result<bool> {
    let Some((a, role)) = find(db, user, id)? else { return Ok(false) };
    if !role.can_edit() {
        return Ok(false);
    }
    db.rename_asset(&a.id, name)?;
    Ok(true)
}

/// How long an upload link works, in seconds.
pub const UPLOAD_LINK_SECS: i64 = 10 * 60;
/// The most upload links one person has working at once.
pub const UPLOAD_LINKS_AT_ONCE: i64 = 20;

/// How long a page snapshot uploaded through a link is kept for `import_dom`, in seconds.
pub const DOM_UPLOAD_SECS: i64 = 24 * 60 * 60;
/// The largest page snapshot an upload link takes, in bytes.
pub const MAX_DOM_UPLOAD: usize = 30 * 1024 * 1024;

/// What an upload link takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    /// A picture, kept as an asset of the link's folder.
    Picture,
    /// A page snapshot (dom_snapshot_script's JSON), kept a day for `import_dom`.
    Snapshot,
}

impl LinkKind {
    pub fn id(self) -> &'static str {
        match self {
            Self::Picture => "picture",
            Self::Snapshot => "snapshot",
        }
    }
}

/// A new link (its token) for `user` to upload one picture into `folder` by, named `name` unless
/// the upload names it, or one page snapshot. `Ok(Err)`: refused (they may not add there, or
/// have too many links open).
pub fn new_upload_link(db: &Db, user: i64, folder: Option<i64>, name: &str, kind: LinkKind) -> Result<std::result::Result<String, Refused>> {
    if kind == LinkKind::Picture && !place_role(db, user, folder)?.is_some_and(Role::can_edit) {
        return Ok(Err("You can't add assets here."));
    }
    let now = crate::secret::now();
    if db.live_upload_links(user, now)? >= UPLOAD_LINKS_AT_ONCE {
        return Ok(Err("Too many upload links are open: use or let some run out first."));
    }
    let token = crate::secret::token()?;
    let name = crate::db::clean_name(name).unwrap_or_default();
    db.add_upload_link(&crate::secret::hash(&token), user, folder, &name, kind.id(), now + UPLOAD_LINK_SECS)?;
    Ok(Ok(token))
}

/// What an upload through a link came to.
#[derive(Debug)]
pub enum LinkUpload {
    Kept(AssetRow),
    /// A page snapshot, by the id `import_dom` takes as `upload`.
    Snapshot(String),
    /// The link doesn't exist, was used, or ran out.
    Gone,
    Refused(Refused),
}

/// Whether link `token` still works, and where it puts the picture.
pub fn upload_link(db: &Db, token: &str) -> Result<Option<crate::db::UploadLink>> {
    let link = db.upload_link(&crate::secret::hash(token))?;
    Ok(link.filter(|l| l.asset.is_none() && l.expires > crate::secret::now()))
}

/// Keep `bytes` through upload link `token` (`file_name`: what the upload called it, if anything).
/// The person who made the link must still be able to add assets where it points.
pub fn upload_by_link(db: &Db, blobs: &dyn Blobs, token: &str, file_name: &str, bytes: &[u8]) -> Result<LinkUpload> {
    let Some(link) = upload_link(db, token)? else { return Ok(LinkUpload::Gone) };
    if link.kind == LinkKind::Snapshot.id() {
        return snapshot_by_link(db, blobs, token, link.user, bytes);
    }
    let name = if !link.name.is_empty() {
        link.name.clone()
    } else if !file_name.trim().is_empty() {
        name_from(file_name)
    } else {
        "Upload".into()
    };
    let a = match add(db, blobs, link.user, link.folder, &name, bytes)? {
        Ok(a) => a,
        Err(why) => return Ok(LinkUpload::Refused(why)),
    };
    // Two uploads at once: only the first keeps its picture.
    if !db.use_upload_link(&crate::secret::hash(token), &a.id, crate::secret::now())? {
        db.delete_asset(&a.id)?;
        blobs.delete(&blob_key(&a.id))?;
        return Ok(LinkUpload::Gone);
    }
    Ok(LinkUpload::Kept(a))
}

/// Keep a page snapshot uploaded through link `token` (made by `user`) for `import_dom`.
fn snapshot_by_link(db: &Db, blobs: &dyn Blobs, token: &str, user: i64, bytes: &[u8]) -> Result<LinkUpload> {
    if bytes.len() > MAX_DOM_UPLOAD {
        return Ok(LinkUpload::Refused("The snapshot is larger than 30 MB."));
    }
    let snapshot_like = serde_json::from_slice::<serde_json::Value>(bytes).is_ok_and(|v| v.get("root").is_some_and(serde_json::Value::is_object));
    if !snapshot_like {
        return Ok(LinkUpload::Refused("This link takes the page snapshot dom_snapshot_script's script returns (JSON with a root)."));
    }
    let id = new_id()?;
    let key = crate::db::dom_upload_key(&id);
    blobs.put(&key, bytes)?;
    let now = crate::secret::now();
    if !db.use_upload_link(&crate::secret::hash(token), &id, now)? {
        blobs.delete(&key)?;
        return Ok(LinkUpload::Gone);
    }
    let size = i64::try_from(bytes.len()).unwrap_or(i64::MAX);
    if let Err(e) = db.add_dom_upload(&id, user, size, now + DOM_UPLOAD_SECS) {
        let _ = blobs.delete(&key);
        return Err(e);
    }
    Ok(LinkUpload::Snapshot(id))
}

/// A page snapshot `user` uploaded through a link (`import_dom {upload}`): None when there is no
/// such upload of theirs, or it has run out.
pub fn dom_upload(db: &Db, blobs: &dyn Blobs, user: i64, id: &str) -> Result<Option<Vec<u8>>> {
    let ok = db.dom_upload(id)?.is_some_and(|(by, expires)| by == user && expires > crate::secret::now());
    if !ok {
        return Ok(None);
    }
    blobs.get(&crate::db::dom_upload_key(id))
}

/// Delete every asset of `folder` (it is being deleted for good).
pub fn remove_folder(db: &Db, blobs: &dyn Blobs, folder: i64) -> Result<()> {
    for a in db.assets_in(Some(folder), 0)? {
        db.delete_asset(&a.id)?;
        blobs.delete(&blob_key(&a.id))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba([13, 153, 255, 255]));
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn large_pictures_come_in_scaled_down_in_proportion() {
        let big = ingest(&png(6000, 1500)).unwrap();
        assert_eq!((big.width, big.height), (MAX_SIDE, 1024));
        assert!(image::load_from_memory(&big.bytes).is_ok_and(|i| i.width() == MAX_SIDE), "the bytes are the smaller picture");
        let small = png(300, 200);
        let kept = ingest(&small).unwrap();
        assert_eq!(kept.bytes, small, "a picture within the limit is kept as it came");
    }

    #[test]
    fn only_pictures_come_in() {
        let svg = br#"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"/>"#;
        assert!(ingest(svg).unwrap().is_svg());
        for bad in [&b"hello"[..], b"<html><body></body></html>", b"%PDF-1.7", b""] {
            assert_eq!(ingest(bad).unwrap_err(), NOT_A_PICTURE, "{:?}", String::from_utf8_lossy(bad));
        }
        let mut huge_svg = svg.to_vec();
        huge_svg.resize(MAX_SVG + 1, b' ');
        assert_eq!(ingest(&huge_svg).unwrap_err(), TOO_LARGE);
    }
}
