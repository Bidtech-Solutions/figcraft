//! A file's own share link (one per file, shown again whenever its owners share), the guests who
//! open it without an account, and the prototype link of each page.

use rusqlite::{OptionalExtension, Row, params};

use super::{Db, LINK_COLS, Result, ShareLink, link_row, sql};
use crate::roles::Role;
use crate::secret::{self, now};

/// A file's own share link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileLink {
    pub id: i64,
    /// The token in its address (`/s/<token>`).
    pub token: String,
    pub role: Role,
    /// Anyone with the link gets `role`; when off it lets nobody in.
    pub enabled: bool,
}

/// Someone who opened a share link without signing in: known by a cookie, shown by a placeholder
/// name and picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Guest {
    pub id: i64,
    pub name: String,
    /// Which of the guest pictures.
    pub avatar: i64,
}

/// A guest's ticket to join a file through its share link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuestTicket {
    pub id: i64,
    pub file: String,
    pub guest: i64,
    pub share_link: i64,
    pub expires: i64,
    pub admitted: Option<Role>,
}

impl GuestTicket {
    /// The link id the hub knows the ticket's sessions by: revoking it disconnects them.
    pub fn link(&self) -> String {
        format!("g-{}", self.id)
    }
}

/// A page's prototype link: `/<code>/<file name>/<page name>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProtoLink {
    /// Eight hexadecimal digits, unique among the portal's prototype links.
    pub code: String,
    pub file: String,
    pub page: u64,
    /// The page's name when the link was last shown, for its address.
    pub page_name: String,
    pub created_by: Option<i64>,
}

fn guest_ticket_row(r: &Row<'_>) -> rusqlite::Result<GuestTicket> {
    Ok(GuestTicket {
        id: r.get(0)?,
        file: r.get(1)?,
        guest: r.get(2)?,
        share_link: r.get(3)?,
        expires: r.get(4)?,
        admitted: r.get::<_, Option<String>>(5)?.and_then(|s| Role::parse(&s)),
    })
}

const GUEST_TICKET_COLS: &str = "id, file_id, guest_id, share_link_id, expires, admitted";

fn proto_row(r: &Row<'_>) -> rusqlite::Result<ProtoLink> {
    Ok(ProtoLink {
        code: r.get(0)?,
        file: r.get(1)?,
        page: u64::try_from(r.get::<_, i64>(2)?).unwrap_or_default(),
        page_name: r.get(3)?,
        created_by: r.get(4)?,
    })
}

const PROTO_COLS: &str = "code, file_id, page_id, page_name, created_by";

/// Whether `code` looks like a prototype link's code.
pub fn proto_code(code: &str) -> bool {
    code.len() == 8 && code.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

impl Db {
    /// `file`'s own share link, if it has one yet.
    pub fn file_link(&self, file: &str) -> Result<Option<FileLink>> {
        let link = self
            .c()
            .query_row(&format!("SELECT {LINK_COLS} FROM share_links WHERE file_id = ?1 AND token IS NOT NULL AND revoked IS NULL"), [file], link_row)
            .optional()
            .map_err(sql)?;
        Ok(link.and_then(file_link))
    }

    /// `file`'s own share link, made (turned off, for viewers) when it has none yet.
    pub fn ensure_file_link(&self, file: &str, by: i64) -> Result<FileLink> {
        if let Some(l) = self.file_link(file)? {
            return Ok(l);
        }
        let token = secret::token()?;
        self.c()
            .execute(
                "INSERT INTO share_links (hash, file_id, role, created_by, created, token, disabled) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1)
                 ON CONFLICT DO NOTHING",
                params![secret::hash(&token), file, Role::Viewer.id(), by, now(), token],
            )
            .map_err(sql)?;
        self.file_link(file)?.ok_or_else(|| format!("database: no share link for {file}"))
    }

    /// Give anyone with `file`'s own link `role`, or (None) turn it off.
    pub fn set_file_link(&self, file: &str, role: Option<Role>, by: i64) -> Result<FileLink> {
        let l = self.ensure_file_link(file, by)?;
        let c = self.c();
        match role {
            Some(r) => c.execute("UPDATE share_links SET role = ?1, disabled = 0 WHERE id = ?2", params![r.id(), l.id]),
            None => c.execute("UPDATE share_links SET disabled = 1 WHERE id = ?1", [l.id]),
        }
        .map_err(sql)?;
        drop(c);
        self.file_link(file)?.ok_or_else(|| format!("database: no share link for {file}"))
    }

    // ---- guests -----------------------------------------------------------------------------------

    /// A new guest named `name` with picture `avatar`: its id and the token its cookie keeps.
    pub fn create_guest(&self, name: &str, avatar: i64) -> Result<(i64, String)> {
        let token = secret::token()?;
        let t = now();
        let c = self.c();
        c.execute(
            "INSERT INTO guests (hash, name, avatar, created, seen) VALUES (?1, ?2, ?3, ?4, ?4)",
            params![secret::hash(&token), name, avatar, t],
        )
        .map_err(sql)?;
        Ok((c.last_insert_rowid(), token))
    }

    /// The guest a cookie's token stands for (and it was seen now).
    pub fn guest_by_token(&self, token: &str) -> Result<Option<Guest>> {
        let c = self.c();
        let h = secret::hash(token);
        let g = c
            .query_row("SELECT id, name, avatar FROM guests WHERE hash = ?1", [&h], |r| {
                Ok(Guest { id: r.get(0)?, name: r.get(1)?, avatar: r.get(2)? })
            })
            .optional()
            .map_err(sql)?;
        if let Some(g) = &g {
            c.execute("UPDATE guests SET seen = ?1 WHERE id = ?2", params![now(), g.id]).map_err(sql)?;
        }
        Ok(g)
    }

    pub fn guest(&self, id: i64) -> Result<Option<Guest>> {
        self.c()
            .query_row("SELECT id, name, avatar FROM guests WHERE id = ?1", [id], |r| Ok(Guest { id: r.get(0)?, name: r.get(1)?, avatar: r.get(2)? }))
            .optional()
            .map_err(sql)
    }

    /// Guest `guest` opened share link `link`.
    pub fn visit_guest(&self, guest: i64, link: i64) -> Result<()> {
        self.c()
            .execute(
                "INSERT INTO guest_visits (guest_id, share_link_id, at) VALUES (?1, ?2, ?3)
                 ON CONFLICT (guest_id, share_link_id) DO UPDATE SET at = excluded.at",
                params![guest, link, now()],
            )
            .map_err(sql)
            .map(|_| ())
    }

    /// The best working share link of `file` guest `guest` opened: its id and role.
    pub fn guest_link(&self, guest: i64, file: &str) -> Result<Option<(i64, Role)>> {
        let c = self.c();
        let mut st = c
            .prepare(
                "SELECT l.id, l.role FROM guest_visits v JOIN share_links l ON l.id = v.share_link_id
                 WHERE v.guest_id = ?1 AND l.file_id = ?2 AND l.revoked IS NULL AND l.disabled = 0",
            )
            .map_err(sql)?;
        let links: Vec<(i64, Role)> = st
            .query_map(params![guest, file], |r| Ok((r.get(0)?, super::role_col(r.get(1)?)?)))
            .map_err(sql)?
            .collect::<rusqlite::Result<_>>()
            .map_err(sql)?;
        Ok(links.into_iter().max_by_key(|(_, r)| *r))
    }

    /// A ticket for guest `guest` to join `file` through share link `link`, valid `ttl` seconds.
    pub fn create_guest_ticket(&self, file: &str, guest: i64, link: i64, ttl: i64) -> Result<String> {
        let token = secret::token()?;
        let t = now();
        self.c()
            .execute(
                "INSERT INTO guest_tickets (hash, file_id, guest_id, share_link_id, created, expires) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![secret::hash(&token), file, guest, link, t, t + ttl],
            )
            .map_err(sql)?;
        Ok(token)
    }

    /// The unexpired guest ticket a token stands for.
    pub fn guest_ticket(&self, token: &str) -> Result<Option<GuestTicket>> {
        self.c()
            .query_row(
                &format!("SELECT {GUEST_TICKET_COLS} FROM guest_tickets WHERE hash = ?1 AND expires > ?2"),
                params![secret::hash(token), now()],
                guest_ticket_row,
            )
            .optional()
            .map_err(sql)
    }

    /// Guest tickets that were used and haven't expired.
    pub fn admitted_guest_tickets(&self) -> Result<Vec<GuestTicket>> {
        let c = self.c();
        let mut st = c.prepare(&format!("SELECT {GUEST_TICKET_COLS} FROM guest_tickets WHERE admitted IS NOT NULL AND expires > ?1")).map_err(sql)?;
        st.query_map([now()], guest_ticket_row).map_err(sql)?.collect::<rusqlite::Result<_>>().map_err(sql)
    }

    pub fn set_guest_admitted(&self, ticket: i64, role: Option<Role>) -> Result<()> {
        self.c().execute("UPDATE guest_tickets SET admitted = ?1 WHERE id = ?2", params![role.map(Role::id), ticket]).map_err(sql).map(|_| ())
    }

    pub fn delete_guest_ticket(&self, ticket: i64) -> Result<()> {
        self.c().execute("DELETE FROM guest_tickets WHERE id = ?1", [ticket]).map_err(sql).map(|_| ())
    }

    /// The role a guest ticket lets its holder in with now: its link's, while the link works and
    /// the file isn't trashed. Never more than editing.
    pub fn guest_ticket_role(&self, t: &GuestTicket) -> Result<Option<Role>> {
        if t.expires <= now() || self.guest(t.guest)?.is_none() || self.file_trashed(&t.file)? {
            return Ok(None);
        }
        let link = self.share_link_by_id(t.share_link)?.filter(|l| l.works() && l.file == t.file);
        Ok(link.map(|l| l.role.min(Role::Editor)))
    }

    /// Forget expired guest tickets and guests not seen for `idle` seconds.
    pub fn sweep_guests(&self, idle: i64) -> Result<()> {
        let c = self.c();
        c.execute("DELETE FROM guest_tickets WHERE expires < ?1", [now() - 86_400]).map_err(sql)?;
        c.execute("DELETE FROM guests WHERE seen < ?1", [now() - idle]).map_err(sql)?;
        Ok(())
    }

    // ---- prototype links ------------------------------------------------------------------------

    /// Page `page` of `file`'s prototype link, made when it has none yet; its name is brought up
    /// to date with `page_name`.
    pub fn ensure_proto_link(&self, file: &str, page: u64, page_name: &str, by: i64) -> Result<ProtoLink> {
        let page_id = i64::try_from(page).map_err(|_| "database: page id out of range".to_string())?;
        let name: String = page_name.trim().chars().filter(|c| !c.is_control()).take(200).collect();
        {
            let c = self.c();
            let found: Option<String> = c
                .query_row("SELECT code FROM proto_links WHERE file_id = ?1 AND page_id = ?2", params![file, page_id], |r| r.get(0))
                .optional()
                .map_err(sql)?;
            match found {
                Some(code) => {
                    c.execute("UPDATE proto_links SET page_name = ?1 WHERE code = ?2", params![name, code]).map_err(sql)?;
                }
                None => {
                    // The first eight hex digits of a fresh secret's SHA-256; another on the
                    // rare clash.
                    let mut made = false;
                    for _ in 0..8 {
                        let code: String = secret::hash(&secret::token()?).chars().take(8).collect();
                        let n = c
                            .execute(
                                "INSERT INTO proto_links (code, file_id, page_id, page_name, created_by, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                                 ON CONFLICT DO NOTHING",
                                params![code, file, page_id, name, by, now()],
                            )
                            .map_err(sql)?;
                        if n == 1 {
                            made = true;
                            break;
                        }
                    }
                    if !made {
                        return Err("database: couldn't make a prototype link".into());
                    }
                }
            }
        }
        self.proto_link_of(file, page)?.ok_or_else(|| "database: no prototype link".into())
    }

    pub fn proto_link_of(&self, file: &str, page: u64) -> Result<Option<ProtoLink>> {
        let page_id = i64::try_from(page).unwrap_or(-1);
        self.c()
            .query_row(&format!("SELECT {PROTO_COLS} FROM proto_links WHERE file_id = ?1 AND page_id = ?2"), params![file, page_id], proto_row)
            .optional()
            .map_err(sql)
    }

    /// The prototype link `code` names.
    pub fn proto_link(&self, code: &str) -> Result<Option<ProtoLink>> {
        if !proto_code(code) {
            return Ok(None);
        }
        self.c().query_row(&format!("SELECT {PROTO_COLS} FROM proto_links WHERE code = ?1"), [code], proto_row).optional().map_err(sql)
    }

    /// A file's prototype links, by page name.
    pub fn proto_links_of(&self, file: &str) -> Result<Vec<ProtoLink>> {
        let c = self.c();
        let mut st = c.prepare(&format!("SELECT {PROTO_COLS} FROM proto_links WHERE file_id = ?1 ORDER BY page_name, code")).map_err(sql)?;
        st.query_map([file], proto_row).map_err(sql)?.collect::<rusqlite::Result<_>>().map_err(sql)
    }
}

fn file_link(l: ShareLink) -> Option<FileLink> {
    Some(FileLink { id: l.id, enabled: !l.disabled, role: l.role, token: l.token? })
}
