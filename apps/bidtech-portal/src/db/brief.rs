//! A file's design brief as stored (its meaning is in [`crate::brief`]), and the questions an
//! agent put to its person in a form: each kept until it is answered once or expires.

use rusqlite::{OptionalExtension, params};

use super::{Db, Result, sql};
use crate::secret::{self, now};

/// A file's brief as stored: its mode, how many rounds of questions were asked, and its fields
/// as JSON.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BriefRow {
    pub mode: String,
    pub rounds: i64,
    /// Rounds the person asked for past the usual ones.
    pub extra: i64,
    pub data: String,
    pub updated: i64,
    pub updated_by: Option<i64>,
    /// Counts the saves.
    pub version: i64,
}

/// Questions an agent put in a form, waiting for their answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BriefAsk {
    pub file: String,
    pub user: i64,
    /// The questions as the agent sent them (JSON).
    pub questions: String,
    pub expires: i64,
    pub used: bool,
}

impl Db {
    /// `file`'s brief, if anyone has written one.
    pub fn brief(&self, file: &str) -> Result<Option<BriefRow>> {
        self.c()
            .query_row("SELECT mode, rounds, extra, data, updated, updated_by, version FROM briefs WHERE file_id = ?1", [file], |r| {
                Ok(BriefRow {
                    mode: r.get(0)?,
                    rounds: r.get(1)?,
                    extra: r.get(2)?,
                    data: r.get(3)?,
                    updated: r.get(4)?,
                    updated_by: r.get(5)?,
                    version: r.get(6)?,
                })
            })
            .optional()
            .map_err(sql)
    }

    /// Keep `file`'s brief as `mode`, `rounds` (and `extra` asked for) and `data`, written by `by`,
    /// when it is still at version `from` (what the writer read): false, and nothing kept, when
    /// someone saved it since.
    pub fn put_brief(&self, file: &str, mode: &str, rounds: (i64, i64), data: &str, by: i64, from: i64) -> Result<bool> {
        self.c()
            .execute(
                "INSERT INTO briefs (file_id, mode, rounds, extra, data, updated, updated_by, version) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1)
                 ON CONFLICT (file_id) DO UPDATE SET mode = ?2, rounds = ?3, extra = ?4, data = ?5, updated = ?6, updated_by = ?7,
                     version = briefs.version + 1
                 WHERE briefs.version = ?8",
                params![file, mode, rounds.0, rounds.1, data, now(), by, from],
            )
            .map(|n| n == 1)
            .map_err(sql)
    }

    /// Keep questions `user`'s agent put in a form about `file` for `ttl` seconds: the token that
    /// answers them once.
    pub fn create_brief_ask(&self, file: &str, user: i64, questions: &str, ttl: i64) -> Result<String> {
        let token = secret::token()?;
        let at = now();
        self.c()
            .execute(
                "INSERT INTO brief_asks (hash, file_id, user_id, questions, created, expires) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![secret::hash(&token), file, user, questions, at, at + ttl],
            )
            .map_err(sql)?;
        Ok(token)
    }

    /// The questions `token` answers, whether or not they were answered or have expired.
    pub fn brief_ask(&self, token: &str) -> Result<Option<BriefAsk>> {
        self.c()
            .query_row("SELECT file_id, user_id, questions, expires, used FROM brief_asks WHERE hash = ?1", [secret::hash(token)], |r| {
                Ok(BriefAsk {
                    file: r.get(0)?,
                    user: r.get(1)?,
                    questions: r.get(2)?,
                    expires: r.get(3)?,
                    used: r.get::<_, Option<i64>>(4)?.is_some(),
                })
            })
            .optional()
            .map_err(sql)
    }

    /// Mark the questions `token` answers as answered: false when they already were.
    pub fn use_brief_ask(&self, token: &str) -> Result<bool> {
        let n =
            self.c().execute("UPDATE brief_asks SET used = ?1 WHERE hash = ?2 AND used IS NULL", params![now(), secret::hash(token)]).map_err(sql)?;
        Ok(n == 1)
    }

    /// Forget questions that expired a day ago or more.
    pub fn sweep_brief_asks(&self) -> Result<()> {
        self.c().execute("DELETE FROM brief_asks WHERE expires < ?1", [now() - 86_400]).map(|_| ()).map_err(sql)
    }
}
