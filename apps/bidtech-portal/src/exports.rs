//! Renders an agent made for a person to download (`export_link`): kept as a blob for a day, behind
//! a link only that person can use, and only while they may still open the file it came from; or,
//! asked for as public, behind a link anyone who has it may open for that day, signed in or not
//! (for a document or a chat that fetches the picture), while the file is there and not in the trash.

use crate::blobs::Blobs;
use crate::db::{Db, ExportRow, Result};

/// How long an export link works, in seconds.
pub const EXPORT_SECS: i64 = 24 * 3600;

/// The largest export kept behind a public link.
pub const PUBLIC_MAX_BYTES: usize = 25 * 1024 * 1024;

/// Keep `bytes` rendered from `file` for `user` as `name` (`public`: for anyone with the link); the
/// link's token.
pub fn keep(db: &Db, blobs: &dyn Blobs, user: i64, file: &str, name: &str, mime: &str, bytes: &[u8], public: bool) -> Result<String> {
    let token = crate::secret::token()?;
    let blob = format!("exports/{}", crate::assets::new_id()?);
    blobs.put(&blob, bytes)?;
    let row = ExportRow {
        blob: blob.clone(),
        user,
        file: file.into(),
        name: name.into(),
        mime: mime.into(),
        expires: crate::secret::now() + EXPORT_SECS,
        public,
    };
    if let Err(e) = db.add_export(&crate::secret::hash(&token), &row) {
        let _ = blobs.delete(&blob);
        return Err(e);
    }
    Ok(token)
}

/// The export behind `token` for `user`, with its bytes: None when it isn't theirs, has run out, or
/// they may no longer open its file.
pub fn find(db: &Db, blobs: &dyn Blobs, user: i64, token: &str) -> Result<Option<(ExportRow, Vec<u8>)>> {
    let Some(e) = db.export(&crate::secret::hash(token))? else { return Ok(None) };
    if e.user != user || e.expires <= crate::secret::now() || crate::browse::open_role(db, user, &e.file)?.is_none() {
        return Ok(None);
    }
    let Some(bytes) = blobs.get(&e.blob)? else { return Ok(None) };
    Ok(Some((e, bytes)))
}

/// The public export behind `token`, with its bytes: None when there is none, it isn't public, has
/// run out, or its file is gone or in the trash.
pub fn find_public(db: &Db, blobs: &dyn Blobs, token: &str) -> Result<Option<(ExportRow, Vec<u8>)>> {
    let Some(e) = db.export(&crate::secret::hash(token))? else { return Ok(None) };
    if !e.public || e.expires <= crate::secret::now() || db.file(&e.file)?.is_none_or(|f| f.trashed.is_some()) {
        return Ok(None);
    }
    let Some(bytes) = blobs.get(&e.blob)? else { return Ok(None) };
    Ok(Some((e, bytes)))
}

/// Forget exports and upload links past their time.
pub fn sweep(db: &Db, blobs: &dyn Blobs) -> Result<()> {
    for blob in db.sweep_links(crate::secret::now())? {
        blobs.delete(&blob)?;
    }
    Ok(())
}
