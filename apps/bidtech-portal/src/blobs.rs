//! Where the portal keeps bytes that aren't design files: assets, export downloads and fonts. Each
//! is a blob named by a key such as `assets/<id>`; the database says what it is and who may have
//! it, and every download goes through the portal, which checks that first.
//!
//! [`Disk`] keeps them under the data folder. Another store (S3) can take its place without the
//! rest of the portal changing.

use std::path::{Path, PathBuf};

/// A store of named bytes.
pub trait Blobs: Send + Sync {
    /// Keep `bytes` as `key`, replacing what was there; once it returns, the blob is complete.
    fn put(&self, key: &str, bytes: &[u8]) -> Result<(), String>;
    /// The blob `key`; None when there is none.
    fn get(&self, key: &str) -> Result<Option<Vec<u8>>, String>;
    /// Forget `key` (nothing when there is none).
    fn delete(&self, key: &str) -> Result<(), String>;
    /// The keys that start with `prefix` (such as `assets/`).
    fn list(&self, prefix: &str) -> Result<Vec<String>, String>;
    /// Where the blobs are, for the logs.
    fn describe(&self) -> String;
}

/// Whether `key` is a blob name: folders and a name of letters, digits, `.`, `_` and `-`, no empty
/// part and no `..`, at most 200 characters. Keys come from the portal, never from a request as is.
pub fn valid_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 200
        && key.split('/').all(|p| !p.is_empty() && p != "." && p != ".." && p.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)))
}

fn check(key: &str) -> Result<(), String> {
    if valid_key(key) { Ok(()) } else { Err(format!("not a blob name: {key:?}")) }
}

/// Blobs as files under a folder (the data volume): `<root>/<key>`.
pub struct Disk {
    root: PathBuf,
}

impl Disk {
    pub fn new(root: &Path) -> Disk {
        Disk { root: root.to_path_buf() }
    }

    fn path(&self, key: &str) -> PathBuf {
        key.split('/').fold(self.root.clone(), |p, part| p.join(part))
    }
}

impl Blobs for Disk {
    fn put(&self, key: &str, bytes: &[u8]) -> Result<(), String> {
        check(key)?;
        let path = self.path(key);
        let dir = path.parent().ok_or("a blob needs a folder")?;
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        // Written beside it, then renamed: a reader never sees half a blob.
        let tmp = dir.join(format!(".{}.{}.tmp", path.file_name().and_then(|n| n.to_str()).unwrap_or("blob"), std::process::id()));
        std::fs::write(&tmp, bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, &path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("{}: {e}", path.display())
        })
    }

    fn get(&self, key: &str) -> Result<Option<Vec<u8>>, String> {
        check(key)?;
        match std::fs::read(self.path(key)) {
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{key}: {e}")),
        }
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        check(key)?;
        match std::fs::remove_file(self.path(key)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("{key}: {e}")),
        }
    }

    fn list(&self, prefix: &str) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        let mut stack = vec![(self.root.clone(), String::new())];
        while let Some((dir, key)) = stack.pop() {
            let entries = match std::fs::read_dir(&dir) {
                Ok(e) => e,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(format!("{}: {e}", dir.display())),
            };
            for e in entries.filter_map(Result::ok) {
                let name = e.file_name().to_string_lossy().to_string();
                let k = if key.is_empty() { name.clone() } else { format!("{key}/{name}") };
                // Only folders on the way to the prefix, or inside it.
                if !(k.starts_with(prefix) || prefix.starts_with(&format!("{k}/"))) || name.starts_with('.') {
                    continue;
                }
                match e.file_type() {
                    Ok(t) if t.is_dir() => stack.push((e.path(), k)),
                    Ok(t) if t.is_file() && valid_key(&k) => out.push(k),
                    _ => {}
                }
            }
        }
        out.sort();
        Ok(out)
    }

    fn describe(&self) -> String {
        format!("disk ({})", self.root.display())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stay_inside_the_store() {
        for ok in ["assets/abc", "exports/x-1_2.png", "fonts/Inter.ttf"] {
            assert!(valid_key(ok), "{ok}");
        }
        for bad in ["", "/etc/passwd", "assets/../x", "assets//x", "a\\b", "assets/x y", "./a", &"a".repeat(201)] {
            assert!(!valid_key(bad), "{bad:?}");
        }
    }

    #[test]
    fn a_disk_keeps_lists_and_forgets_blobs() {
        let dir = tempfile::tempdir().unwrap();
        let d = Disk::new(dir.path());
        d.put("assets/a", b"one").unwrap();
        d.put("assets/b", b"two").unwrap();
        d.put("exports/c", b"three").unwrap();
        d.put("assets/a", b"again").unwrap();
        assert_eq!(d.get("assets/a").unwrap().as_deref(), Some(&b"again"[..]));
        assert_eq!(d.list("assets/").unwrap(), vec!["assets/a", "assets/b"]);
        d.delete("assets/a").unwrap();
        d.delete("assets/a").unwrap();
        assert_eq!(d.get("assets/a").unwrap(), None);
        assert!(d.put("../out", b"x").is_err());
    }
}
