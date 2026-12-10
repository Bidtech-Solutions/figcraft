//! Snapshots of a file an agent keeps to go back to (`snapshot_save`, `snapshot_restore`): the
//! design as a `.figcraft` file in the blob store, one row each. A live session keeps no version
//! history on the server, so the portal keeps these itself; they stay with the file until it is
//! deleted for good, at most [`PER_FILE`] of them (the oldest go first).

use figcraft_engine::doc::Document;

use crate::blobs::Blobs;
use crate::db::{Db, Result, SnapshotRow};

/// Snapshots kept per file.
pub const PER_FILE: usize = 50;
/// The longest label.
pub const MAX_LABEL: usize = 120;

fn blob_key(id: &str) -> String {
    format!("snapshots/{id}")
}

/// Keep `doc`, the design of `file` now, as a snapshot named `label`.
pub fn save(db: &Db, blobs: &dyn Blobs, user: i64, file: &str, label: &str, doc: &Document) -> Result<SnapshotRow> {
    let label: String = label.trim().chars().take(MAX_LABEL).collect();
    let label = if label.is_empty() { "Snapshot".to_string() } else { label };
    let bytes = figcraft_format::save_bytes(doc, None).map_err(|e| format!("the design couldn't be saved: {e}"))?;
    let row = SnapshotRow {
        id: crate::assets::new_id()?,
        file: file.into(),
        user: Some(user),
        label,
        bytes: i64::try_from(bytes.len()).unwrap_or(i64::MAX),
        created: crate::secret::now(),
    };
    blobs.put(&blob_key(&row.id), &bytes)?;
    if let Err(e) = db.add_snapshot(&row) {
        let _ = blobs.delete(&blob_key(&row.id));
        return Err(e);
    }
    let all = db.snapshots(file)?;
    for old in all.iter().take(all.len().saturating_sub(PER_FILE)) {
        remove(db, blobs, old)?;
    }
    Ok(row)
}

/// Snapshot `id` of `file`, with its design; None when there is none (or it is another file's).
pub fn load(db: &Db, blobs: &dyn Blobs, file: &str, id: &str) -> Result<Option<(SnapshotRow, Document)>> {
    let Some(row) = db.snapshot(id)?.filter(|r| r.file == file) else { return Ok(None) };
    let bytes = blobs.get(&blob_key(id))?.ok_or_else(|| format!("snapshot {id}: its design is missing from storage"))?;
    let (doc, _) = figcraft_format::load_bytes(&bytes).map_err(|e| format!("snapshot {id} can't be read: {e}"))?;
    Ok(Some((row, doc)))
}

fn remove(db: &Db, blobs: &dyn Blobs, row: &SnapshotRow) -> Result<()> {
    blobs.delete(&blob_key(&row.id))?;
    db.delete_snapshot(&row.id)
}

/// Forget every snapshot of `file` (it is being deleted for good).
pub fn forget_file(db: &Db, blobs: &dyn Blobs, file: &str) -> Result<()> {
    for row in db.snapshots(file)? {
        remove(db, blobs, &row)?;
    }
    Ok(())
}
