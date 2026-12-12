//! Prototype links' pages as the builder made them ([`crate::proto_html`]): one per link and view.

use rusqlite::{OptionalExtension, params};

use super::{Db, Result, sql};
use crate::proto_html::Build;
use crate::secret::now;

impl Db {
    /// Keep `html` as link `code`'s page shown as `view`, leaving out `left_out`.
    pub fn put_proto_build(&self, code: &str, view: &str, html: &str, left_out: &[String]) -> Result<()> {
        let left_out = serde_json::to_string(left_out).map_err(|e| e.to_string())?;
        self.c()
            .execute(
                "INSERT INTO proto_builds (code, view, html, left_out, built_at) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (code, view) DO UPDATE SET html = ?3, left_out = ?4, built_at = ?5",
                params![code, view, html, left_out, now()],
            )
            .map(|_| ())
            .map_err(sql)
    }

    pub fn delete_proto_build(&self, code: &str, view: &str) -> Result<()> {
        self.c().execute("DELETE FROM proto_builds WHERE code = ?1 AND view = ?2", params![code, view]).map(|_| ()).map_err(sql)
    }

    /// Link `code`'s page shown as `view`, if it was built.
    pub fn proto_build(&self, code: &str, view: &str) -> Result<Option<Build>> {
        let row: Option<(String, String, i64)> = self
            .c()
            .query_row("SELECT html, left_out, built_at FROM proto_builds WHERE code = ?1 AND view = ?2", params![code, view], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()
            .map_err(sql)?;
        Ok(row.map(|(html, left_out, built_at)| Build {
            html,
            // A list that can't be read leaves something out: the presenter shows the link.
            left_out: serde_json::from_str(&left_out).unwrap_or_else(|_| vec!["unreadable".into()]),
            built_at,
        }))
    }

    /// The pages built for link `code`, each view's.
    pub fn proto_builds_of(&self, code: &str) -> Result<Vec<String>> {
        let c = self.c();
        let mut st = c.prepare("SELECT html FROM proto_builds WHERE code = ?1").map_err(sql)?;
        st.query_map([code], |r| r.get(0)).map_err(sql)?.collect::<rusqlite::Result<_>>().map_err(sql)
    }

    /// The files with prototype links.
    pub fn proto_link_files(&self) -> Result<Vec<String>> {
        let c = self.c();
        let mut st = c.prepare("SELECT DISTINCT file_id FROM proto_links").map_err(sql)?;
        st.query_map([], |r| r.get(0)).map_err(sql)?.collect::<rusqlite::Result<_>>().map_err(sql)
    }
}
