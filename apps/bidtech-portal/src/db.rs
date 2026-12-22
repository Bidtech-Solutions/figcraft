//! The portal's database: accounts, sessions, teams, folders, the files the store keeps, grants,
//! share links and the tickets a browser or an MCP worker joins a file with. One SQLite file;
//! every token is kept as a hash ([`crate::secret`]).

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::roles::{Grant, Object, Principal, Role, Subject, effective};
use crate::secret::{self, now};

mod brief;
mod proto_builds;
mod sharing;
pub use brief::{BriefAsk, BriefRow};
pub use sharing::{FileLink, Guest, GuestTicket, ProtoLink};

/// The schema, one entry per version: a database at version n runs the entries after n.
/// The blob a page snapshot uploaded through a link is kept as.
pub fn dom_upload_key(id: &str) -> String {
    format!("dom/{id}")
}

const MIGRATIONS: &[&str] = &[
    r"
CREATE TABLE users (
    id INTEGER PRIMARY KEY,
    email TEXT NOT NULL UNIQUE COLLATE NOCASE,
    name TEXT NOT NULL,
    password TEXT,
    admin INTEGER NOT NULL DEFAULT 0,
    disabled INTEGER NOT NULL DEFAULT 0,
    created INTEGER NOT NULL
);
CREATE TABLE invites (
    hash TEXT PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    expires INTEGER NOT NULL
);
CREATE TABLE sessions (
    hash TEXT PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    csrf TEXT NOT NULL,
    created INTEGER NOT NULL,
    expires INTEGER NOT NULL
);
CREATE TABLE teams (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE
);
CREATE TABLE team_members (
    team_id INTEGER NOT NULL REFERENCES teams(id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    PRIMARY KEY (team_id, user_id)
);
CREATE TABLE folders (
    id INTEGER PRIMARY KEY,
    parent_id INTEGER REFERENCES folders(id),
    name TEXT NOT NULL,
    created_by INTEGER REFERENCES users(id) ON DELETE SET NULL,
    created INTEGER NOT NULL,
    trashed INTEGER
);
CREATE TABLE files (
    id TEXT PRIMARY KEY,
    folder_id INTEGER REFERENCES folders(id),
    name TEXT NOT NULL,
    created_by INTEGER REFERENCES users(id) ON DELETE SET NULL,
    created INTEGER NOT NULL,
    trashed INTEGER
);
CREATE TABLE grants (
    subject_kind TEXT NOT NULL CHECK (subject_kind IN ('user', 'team')),
    subject_id INTEGER NOT NULL,
    object_kind TEXT NOT NULL CHECK (object_kind IN ('folder', 'file')),
    object_id TEXT NOT NULL,
    role TEXT NOT NULL,
    PRIMARY KEY (subject_kind, subject_id, object_kind, object_id)
);
CREATE INDEX grants_object ON grants (object_kind, object_id);
CREATE TABLE share_links (
    id INTEGER PRIMARY KEY,
    hash TEXT NOT NULL UNIQUE,
    file_id TEXT NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    role TEXT NOT NULL,
    created_by INTEGER REFERENCES users(id) ON DELETE SET NULL,
    created INTEGER NOT NULL,
    revoked INTEGER
);
CREATE TABLE share_visits (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    share_link_id INTEGER NOT NULL REFERENCES share_links(id) ON DELETE CASCADE,
    at INTEGER NOT NULL,
    PRIMARY KEY (user_id, share_link_id)
);
CREATE TABLE tickets (
    id INTEGER PRIMARY KEY,
    hash TEXT NOT NULL UNIQUE,
    file_id TEXT NOT NULL,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    share_link_id INTEGER REFERENCES share_links(id) ON DELETE CASCADE,
    session_hash TEXT,
    kind TEXT NOT NULL,
    created INTEGER NOT NULL,
    expires INTEGER NOT NULL,
    admitted TEXT
);
CREATE INDEX tickets_file ON tickets (file_id);
CREATE TABLE audit (
    id INTEGER PRIMARY KEY,
    at INTEGER NOT NULL,
    user_id INTEGER,
    action TEXT NOT NULL,
    target TEXT NOT NULL,
    detail TEXT NOT NULL
);
",
    r"
CREATE TABLE oauth_clients (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    redirect_uris TEXT NOT NULL,
    created INTEGER NOT NULL
);
CREATE TABLE oauth_codes (
    hash TEXT PRIMARY KEY,
    client_id TEXT NOT NULL REFERENCES oauth_clients(id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    redirect_uri TEXT NOT NULL,
    challenge TEXT NOT NULL,
    expires INTEGER NOT NULL
);
CREATE TABLE oauth_grants (
    id INTEGER PRIMARY KEY,
    client_id TEXT NOT NULL REFERENCES oauth_clients(id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created INTEGER NOT NULL,
    last_used INTEGER,
    revoked INTEGER
);
CREATE TABLE oauth_tokens (
    hash TEXT PRIMARY KEY,
    grant_id INTEGER NOT NULL REFERENCES oauth_grants(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('access', 'refresh')),
    expires INTEGER NOT NULL
);
CREATE INDEX oauth_tokens_grant ON oauth_tokens (grant_id);
ALTER TABLE tickets ADD COLUMN grant_id INTEGER REFERENCES oauth_grants(id) ON DELETE CASCADE;
",
    // 3: the files each person opened last (the home page's Recents).
    r"
CREATE TABLE recents (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    file_id TEXT NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    -- Milliseconds since 1970: two files opened within a second still keep their order.
    opened INTEGER NOT NULL,
    PRIMARY KEY (user_id, file_id)
);
CREATE INDEX recents_user ON recents (user_id, opened DESC);
",
    // 4: one-time codes for a forgotten password (hashed).
    r"
CREATE TABLE reset_codes (
    user_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    hash TEXT NOT NULL,
    expires INTEGER NOT NULL,
    tries INTEGER NOT NULL DEFAULT 0
);
",
    // 5: phase 4. Pictures kept for designs (in a folder, or someone's own at the top), one-time
    // upload links for agents, export downloads for agents, and the organization's fonts. Their
    // bytes are blobs (crate::blobs), named by these ids.
    r"
CREATE TABLE assets (
    id TEXT PRIMARY KEY,
    folder_id INTEGER REFERENCES folders(id),
    owner_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    mime TEXT NOT NULL,
    bytes INTEGER NOT NULL,
    width INTEGER NOT NULL,
    height INTEGER NOT NULL,
    sha256 TEXT NOT NULL,
    created INTEGER NOT NULL
);
CREATE INDEX assets_folder ON assets (folder_id);
CREATE TABLE upload_links (
    hash TEXT PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    folder_id INTEGER REFERENCES folders(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    expires INTEGER NOT NULL,
    asset_id TEXT
);
CREATE TABLE exports (
    hash TEXT PRIMARY KEY,
    blob TEXT NOT NULL,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    file_id TEXT NOT NULL,
    name TEXT NOT NULL,
    mime TEXT NOT NULL,
    expires INTEGER NOT NULL
);
CREATE TABLE fonts (
    id TEXT PRIMARY KEY,
    family TEXT NOT NULL,
    style TEXT NOT NULL,
    file_name TEXT NOT NULL,
    sha256 TEXT NOT NULL UNIQUE,
    bytes INTEGER NOT NULL,
    added_by INTEGER REFERENCES users(id) ON DELETE SET NULL,
    created INTEGER NOT NULL
);
",
    // The weights a library font draws (a variable font: its range) and whether it is italic, for
    // its preview on /admin/fonts.
    r"
ALTER TABLE fonts ADD COLUMN weight_min INTEGER NOT NULL DEFAULT 400;
ALTER TABLE fonts ADD COLUMN weight_max INTEGER NOT NULL DEFAULT 400;
ALTER TABLE fonts ADD COLUMN italic INTEGER NOT NULL DEFAULT 0;
",
    // 7: snapshots of a file an agent saved (`snapshot_save`), to go back to; the design is the
    // blob `snapshots/<id>` (a .figcraft file). The live session keeps no history of its own.
    r"
CREATE TABLE snapshots (
    id TEXT PRIMARY KEY,
    file_id TEXT NOT NULL,
    user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
    label TEXT NOT NULL,
    bytes INTEGER NOT NULL,
    created INTEGER NOT NULL
);
CREATE INDEX snapshots_file ON snapshots(file_id, created);
",
    // 8: upload links for a page snapshot (`import_dom`) as well as a picture, and the snapshots
    // uploaded by one, kept a day as the blob `dom/<id>`.
    r"
ALTER TABLE upload_links ADD COLUMN kind TEXT NOT NULL DEFAULT 'picture';
CREATE TABLE dom_uploads (
    id TEXT PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    bytes INTEGER NOT NULL,
    expires INTEGER NOT NULL
);
",
    // 9: one share link per file, kept readable so it can be shown and copied again, which its
    // owners turn off and on; guests who open it without an account; and a prototype link per
    // page. Links made before stay as they were until they are revoked.
    r"
ALTER TABLE share_links ADD COLUMN token TEXT;
ALTER TABLE share_links ADD COLUMN disabled INTEGER NOT NULL DEFAULT 0;
CREATE UNIQUE INDEX share_links_one ON share_links (file_id) WHERE token IS NOT NULL;
CREATE TABLE guests (
    id INTEGER PRIMARY KEY,
    hash TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    avatar INTEGER NOT NULL,
    created INTEGER NOT NULL,
    seen INTEGER NOT NULL
);
CREATE TABLE guest_visits (
    guest_id INTEGER NOT NULL REFERENCES guests(id) ON DELETE CASCADE,
    share_link_id INTEGER NOT NULL REFERENCES share_links(id) ON DELETE CASCADE,
    at INTEGER NOT NULL,
    PRIMARY KEY (guest_id, share_link_id)
);
CREATE TABLE guest_tickets (
    id INTEGER PRIMARY KEY,
    hash TEXT NOT NULL UNIQUE,
    file_id TEXT NOT NULL,
    guest_id INTEGER NOT NULL REFERENCES guests(id) ON DELETE CASCADE,
    share_link_id INTEGER NOT NULL REFERENCES share_links(id) ON DELETE CASCADE,
    created INTEGER NOT NULL,
    expires INTEGER NOT NULL,
    admitted TEXT
);
CREATE TABLE proto_links (
    code TEXT PRIMARY KEY,
    file_id TEXT NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    page_id INTEGER NOT NULL,
    page_name TEXT NOT NULL,
    created_by INTEGER REFERENCES users(id) ON DELETE SET NULL,
    created INTEGER NOT NULL,
    UNIQUE (file_id, page_id)
);
",
    // 10: a design brief per file, the agents' notes of what a design is for and looks like
    // (what people said, chose, or the agent assumed), and the questions an agent put to its
    // person in a form, each answered once.
    r"
CREATE TABLE briefs (
    file_id TEXT PRIMARY KEY REFERENCES files(id) ON DELETE CASCADE,
    mode TEXT NOT NULL DEFAULT 'guided',
    rounds INTEGER NOT NULL DEFAULT 0,
    data TEXT NOT NULL DEFAULT '{}',
    updated INTEGER NOT NULL,
    updated_by INTEGER REFERENCES users(id) ON DELETE SET NULL
);
CREATE TABLE brief_asks (
    hash TEXT PRIMARY KEY,
    file_id TEXT NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    questions TEXT NOT NULL,
    created INTEGER NOT NULL,
    expires INTEGER NOT NULL,
    used INTEGER
);
",
    // 11: the rounds of questions a person asked for past the usual two ("ask me more").
    r"
ALTER TABLE briefs ADD COLUMN extra INTEGER NOT NULL DEFAULT 0;
",
    // 12: prototype links' pages as HTML, built in the background (one per link and view).
    r"
CREATE TABLE proto_builds (
    code TEXT NOT NULL REFERENCES proto_links(code) ON DELETE CASCADE,
    view TEXT NOT NULL,
    html TEXT NOT NULL,
    left_out TEXT NOT NULL,
    built_at INTEGER NOT NULL,
    PRIMARY KEY (code, view)
);
",
    // 13: a brief's version, so a change made from an older one is refused.
    r"
ALTER TABLE briefs ADD COLUMN version INTEGER NOT NULL DEFAULT 0;
", // 14: the file each agent connection opened last, so its sessions find it after a restart.
    r"
ALTER TABLE oauth_grants ADD COLUMN last_file TEXT;
",
    // 15: an export anyone with its link may open (`export_link {public: true}`).
    r"
ALTER TABLE exports ADD COLUMN public INTEGER NOT NULL DEFAULT 0;
",
];

pub type Result<T> = std::result::Result<T, String>;

fn sql(e: rusqlite::Error) -> String {
    format!("database: {e}")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct User {
    pub id: i64,
    pub email: String,
    pub name: String,
    pub admin: bool,
    pub disabled: bool,
    pub has_password: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub user: i64,
    pub csrf: String,
    pub expires: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub id: i64,
    pub parent: Option<i64>,
    pub name: String,
    pub trashed: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRow {
    pub id: String,
    pub folder: Option<i64>,
    pub name: String,
    pub created_by: Option<i64>,
    pub created: i64,
    pub trashed: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Team {
    pub id: i64,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShareLink {
    pub id: i64,
    pub file: String,
    pub role: Role,
    pub created: i64,
    pub revoked: Option<i64>,
    /// The file's own link ([`Db::file_link`]) keeps its token to show again; older links don't.
    pub token: Option<String>,
    /// Turned off by the file's owners: it lets nobody in until it is turned on again.
    pub disabled: bool,
}

impl ShareLink {
    /// Whether it lets people in now.
    pub fn works(&self) -> bool {
        self.revoked.is_none() && !self.disabled
    }
}

const LINK_COLS: &str = "id, file_id, role, created, revoked, token, disabled";

fn link_row(r: &Row<'_>) -> rusqlite::Result<ShareLink> {
    Ok(ShareLink {
        id: r.get(0)?,
        file: r.get(1)?,
        role: role_col(r.get(2)?)?,
        created: r.get(3)?,
        revoked: r.get(4)?,
        token: r.get(5)?,
        disabled: r.get(6)?,
    })
}

/// What a ticket was made for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TicketKind {
    /// A browser tab of a signed-in person.
    Web,
    /// An MCP worker acting for a person.
    Mcp,
}

impl TicketKind {
    fn id(self) -> &'static str {
        match self {
            TicketKind::Web => "web",
            TicketKind::Mcp => "mcp",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ticket {
    pub id: i64,
    pub file: String,
    pub user: i64,
    pub share_link: Option<i64>,
    pub session_hash: Option<String>,
    pub expires: i64,
    /// The role it was last let in with (None: not used yet).
    pub admitted: Option<Role>,
    /// The OAuth grant an MCP worker's ticket acts under: it stops when the grant is revoked.
    pub grant: Option<i64>,
}

impl Ticket {
    /// The link id the hub knows the ticket's sessions by: revoking it disconnects them.
    pub fn link(&self) -> String {
        format!("t-{}", self.id)
    }
}

/// A grant as the dashboard shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrantRow {
    pub subject: Subject,
    pub subject_name: String,
    pub role: Role,
}

pub struct Db {
    conn: Mutex<Connection>,
}

fn user_row(r: &Row<'_>) -> rusqlite::Result<User> {
    Ok(User {
        id: r.get(0)?,
        email: r.get(1)?,
        name: r.get(2)?,
        has_password: r.get::<_, Option<String>>(3)?.is_some(),
        admin: r.get(4)?,
        disabled: r.get(5)?,
    })
}

const USER_COLS: &str = "id, email, name, password, admin, disabled";

fn file_row(r: &Row<'_>) -> rusqlite::Result<FileRow> {
    Ok(FileRow { id: r.get(0)?, folder: r.get(1)?, name: r.get(2)?, created_by: r.get(3)?, created: r.get(4)?, trashed: r.get(5)? })
}

const FILE_COLS: &str = "id, folder_id, name, created_by, created, trashed";

/// A link to upload one picture by ([`crate::assets::new_upload_link`]).
#[derive(Clone, Debug)]
pub struct UploadLink {
    pub user: i64,
    pub folder: Option<i64>,
    /// The asset's name when the upload gives none.
    pub name: String,
    pub expires: i64,
    /// The asset it made, once used.
    pub asset: Option<String>,
    /// What it takes: `picture` (an asset) or `snapshot` (a page snapshot for `import_dom`).
    pub kind: String,
}

/// A font file in the organisation's library ([`crate::fonts`]); its bytes are the blob
/// `fonts/<id>`.
#[derive(Clone, Debug)]
pub struct FontRow {
    pub id: String,
    pub family: String,
    pub style: String,
    pub file_name: String,
    pub sha256: String,
    pub bytes: i64,
    pub added_by: Option<i64>,
    pub created: i64,
    /// The weights it draws: one for a static font, a range for a variable one.
    pub weight_min: i64,
    pub weight_max: i64,
    pub italic: bool,
}

/// A snapshot of a file ([`crate::snapshots`]); the design is the blob `snapshots/<id>`.
#[derive(Clone, Debug)]
pub struct SnapshotRow {
    pub id: String,
    pub file: String,
    pub user: Option<i64>,
    pub label: String,
    pub bytes: i64,
    pub created: i64,
}

fn snapshot_row(r: &Row<'_>) -> rusqlite::Result<SnapshotRow> {
    Ok(SnapshotRow { id: r.get(0)?, file: r.get(1)?, user: r.get(2)?, label: r.get(3)?, bytes: r.get(4)?, created: r.get(5)? })
}

const SNAPSHOT_COLS: &str = "id, file_id, user_id, label, bytes, created";

const FONT_COLS: &str = "id, family, style, file_name, sha256, bytes, added_by, created, weight_min, weight_max, italic";

fn font_row(r: &Row<'_>) -> rusqlite::Result<FontRow> {
    Ok(FontRow {
        id: r.get(0)?,
        family: r.get(1)?,
        style: r.get(2)?,
        file_name: r.get(3)?,
        sha256: r.get(4)?,
        bytes: r.get(5)?,
        added_by: r.get(6)?,
        created: r.get(7)?,
        weight_min: r.get(8)?,
        weight_max: r.get(9)?,
        italic: r.get(10)?,
    })
}

/// A rendered export kept for its maker to download (`export_link`).
#[derive(Clone, Debug)]
pub struct ExportRow {
    pub blob: String,
    pub user: i64,
    pub file: String,
    /// The download's file name.
    pub name: String,
    pub mime: String,
    pub expires: i64,
    /// Anyone with the link may open it, signed in or not.
    pub public: bool,
}

/// A picture kept for designs ([`crate::assets`]); its bytes are the blob `assets/<id>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssetRow {
    pub id: String,
    /// Its folder; None: its owner's own, at their top level.
    pub folder: Option<i64>,
    pub owner: i64,
    pub name: String,
    pub mime: String,
    pub bytes: i64,
    /// In pixels; 0 for SVG.
    pub width: i64,
    pub height: i64,
    pub sha256: String,
    pub created: i64,
}

const ASSET_COLS: &str = "id, folder_id, owner_id, name, mime, bytes, width, height, sha256, created";

fn asset_row(r: &Row<'_>) -> rusqlite::Result<AssetRow> {
    Ok(AssetRow {
        id: r.get(0)?,
        folder: r.get(1)?,
        owner: r.get(2)?,
        name: r.get(3)?,
        mime: r.get(4)?,
        bytes: r.get(5)?,
        width: r.get(6)?,
        height: r.get(7)?,
        sha256: r.get(8)?,
        created: r.get(9)?,
    })
}

fn folder_row(r: &Row<'_>) -> rusqlite::Result<Folder> {
    Ok(Folder { id: r.get(0)?, parent: r.get(1)?, name: r.get(2)?, trashed: r.get(3)? })
}

fn role_col(s: String) -> rusqlite::Result<Role> {
    Role::parse(&s).ok_or_else(|| rusqlite::Error::InvalidColumnType(0, format!("role {s}"), rusqlite::types::Type::Text))
}

fn ticket_row(r: &Row<'_>) -> rusqlite::Result<Ticket> {
    Ok(Ticket {
        id: r.get(0)?,
        file: r.get(1)?,
        user: r.get(2)?,
        share_link: r.get(3)?,
        session_hash: r.get(4)?,
        expires: r.get(5)?,
        admitted: r.get::<_, Option<String>>(6)?.and_then(|s| Role::parse(&s)),
        grant: r.get(7)?,
    })
}

const TICKET_COLS: &str = "id, file_id, user_id, share_link_id, session_hash, expires, admitted, grant_id";

fn object_cols(o: &Object) -> (&'static str, String) {
    match o {
        Object::Folder(id) => ("folder", id.to_string()),
        Object::File(id) => ("file", id.clone()),
    }
}

fn subject_cols(s: Subject) -> (&'static str, i64) {
    match s {
        Subject::User(id) => ("user", id),
        Subject::Team(id) => ("team", id),
    }
}

/// A name for a file, folder or team: trimmed, one line, 1 to 200 characters.
pub fn clean_name(name: &str) -> Result<String> {
    let n: String = name.trim().chars().filter(|c| !c.is_control()).collect();
    match n.chars().count() {
        0 => Err("the name is empty".into()),
        1..=200 => Ok(n),
        _ => Err("the name is longer than 200 characters".into()),
    }
}

impl Db {
    /// Open (or make) the database at `path` and bring its schema up to date.
    pub fn open(path: &Path) -> Result<Db> {
        let conn = Connection::open(path).map_err(sql)?;
        Self::setup(conn)
    }

    /// A database in memory (tests).
    pub fn memory() -> Result<Db> {
        Self::setup(Connection::open_in_memory().map_err(sql)?)
    }

    fn setup(conn: Connection) -> Result<Db> {
        conn.busy_timeout(std::time::Duration::from_secs(5)).map_err(sql)?;
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON; PRAGMA synchronous = FULL;").map_err(sql)?;
        let version: usize = conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).map_err(sql)?.try_into().unwrap_or(0);
        if version > MIGRATIONS.len() {
            return Err(format!("the database is from a newer portal (schema {version}, this one knows {})", MIGRATIONS.len()));
        }
        for (i, m) in MIGRATIONS.iter().enumerate().skip(version) {
            conn.execute_batch(&format!("BEGIN; {m} PRAGMA user_version = {}; COMMIT;", i + 1)).map_err(sql)?;
        }
        Ok(Db { conn: Mutex::new(conn) })
    }

    fn c(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    // ---- users ----------------------------------------------------------------------------------

    pub fn user_count(&self) -> Result<i64> {
        self.c().query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0)).map_err(sql)
    }

    pub fn create_user(&self, email: &str, name: &str, admin: bool) -> Result<i64> {
        let email = email.trim();
        if !email.contains('@') || email.len() > 200 || email.contains(char::is_whitespace) {
            return Err("that isn't an email address".into());
        }
        let name = clean_name(name)?;
        let c = self.c();
        c.execute("INSERT INTO users (email, name, admin, created) VALUES (?1, ?2, ?3, ?4)", params![email, name, admin, now()]).map_err(|e| {
            if matches!(e, rusqlite::Error::SqliteFailure(ref f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation) {
                "someone already has that email address".to_string()
            } else {
                sql(e)
            }
        })?;
        Ok(c.last_insert_rowid())
    }

    pub fn user(&self, id: i64) -> Result<Option<User>> {
        self.c().query_row(&format!("SELECT {USER_COLS} FROM users WHERE id = ?1"), [id], user_row).optional().map_err(sql)
    }

    pub fn user_by_email(&self, email: &str) -> Result<Option<User>> {
        self.c().query_row(&format!("SELECT {USER_COLS} FROM users WHERE email = ?1"), [email.trim()], user_row).optional().map_err(sql)
    }

    pub fn users(&self) -> Result<Vec<User>> {
        let c = self.c();
        let mut st = c.prepare(&format!("SELECT {USER_COLS} FROM users ORDER BY name COLLATE NOCASE")).map_err(sql)?;
        st.query_map([], user_row).map_err(sql)?.collect::<rusqlite::Result<_>>().map_err(sql)
    }

    /// The stored password hash of the account with `email`.
    pub fn password_of(&self, email: &str) -> Result<Option<(User, Option<String>)>> {
        let c = self.c();
        c.query_row(&format!("SELECT {USER_COLS} FROM users WHERE email = ?1"), [email.trim()], |r| {
            Ok((user_row(r)?, r.get::<_, Option<String>>(3)?))
        })
        .optional()
        .map_err(sql)
    }

    pub fn set_password(&self, user: i64, hash: &str) -> Result<()> {
        self.c().execute("UPDATE users SET password = ?1 WHERE id = ?2", params![hash, user]).map_err(sql).map(|_| ())
    }

    pub fn set_user_flags(&self, user: i64, admin: bool, disabled: bool) -> Result<()> {
        self.c().execute("UPDATE users SET admin = ?1, disabled = ?2 WHERE id = ?3", params![admin, disabled, user]).map_err(sql).map(|_| ())
    }

    pub fn rename_user(&self, user: i64, name: &str) -> Result<()> {
        let name = clean_name(name)?;
        self.c().execute("UPDATE users SET name = ?1 WHERE id = ?2", params![name, user]).map_err(sql).map(|_| ())
    }

    /// Who `user` is to the permission rules (None: no such account).
    pub fn principal(&self, user: i64) -> Result<Option<Principal>> {
        let Some(u) = self.user(user)? else { return Ok(None) };
        let c = self.c();
        let mut st = c.prepare("SELECT team_id FROM team_members WHERE user_id = ?1 ORDER BY team_id").map_err(sql)?;
        let teams = st.query_map([user], |r| r.get(0)).map_err(sql)?.collect::<rusqlite::Result<_>>().map_err(sql)?;
        Ok(Some(Principal { user, teams, admin: u.admin, disabled: u.disabled }))
    }

    // ---- invites (one-time links to set a password) ----------------------------------------------

    /// A one-time link token for `user` to set a password, valid `ttl` seconds. Earlier ones stop
    /// working.
    pub fn create_invite(&self, user: i64, ttl: i64) -> Result<String> {
        let token = secret::token()?;
        let c = self.c();
        c.execute("DELETE FROM invites WHERE user_id = ?1", [user]).map_err(sql)?;
        c.execute("INSERT INTO invites (hash, user_id, expires) VALUES (?1, ?2, ?3)", params![secret::hash(&token), user, now() + ttl])
            .map_err(sql)?;
        Ok(token)
    }

    /// The account an invite token is for, if it is still valid (it stays valid until used).
    pub fn invite(&self, token: &str) -> Result<Option<i64>> {
        self.c()
            .query_row("SELECT user_id FROM invites WHERE hash = ?1 AND expires > ?2", params![secret::hash(token), now()], |r| r.get(0))
            .optional()
            .map_err(sql)
    }

    /// Use up an invite: the account it was for.
    pub fn take_invite(&self, token: &str) -> Result<Option<i64>> {
        let user = self.invite(token)?;
        self.c().execute("DELETE FROM invites WHERE hash = ?1", [secret::hash(token)]).map_err(sql)?;
        Ok(user)
    }

    // ---- sessions ---------------------------------------------------------------------------------

    /// A new sign-in for `user`: its cookie token.
    pub fn create_session(&self, user: i64, ttl: i64) -> Result<String> {
        let token = secret::token()?;
        let csrf = secret::token()?;
        let t = now();
        self.c()
            .execute(
                "INSERT INTO sessions (hash, user_id, csrf, created, expires) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![secret::hash(&token), user, csrf, t, t + ttl],
            )
            .map_err(sql)?;
        Ok(token)
    }

    /// The sign-in a cookie token stands for, if valid and its account is enabled.
    pub fn session(&self, token: &str) -> Result<Option<Session>> {
        self.c()
            .query_row(
                "SELECT s.user_id, s.csrf, s.expires FROM sessions s JOIN users u ON u.id = s.user_id
                 WHERE s.hash = ?1 AND s.expires > ?2 AND u.disabled = 0",
                params![secret::hash(token), now()],
                |r| Ok(Session { user: r.get(0)?, csrf: r.get(1)?, expires: r.get(2)? }),
            )
            .optional()
            .map_err(sql)
    }

    /// Whether the session with this hash is still valid (tickets made in it live as long).
    pub fn session_live(&self, hash: &str) -> Result<bool> {
        self.c()
            .query_row("SELECT 1 FROM sessions WHERE hash = ?1 AND expires > ?2", params![hash, now()], |_| Ok(()))
            .optional()
            .map(|o| o.is_some())
            .map_err(sql)
    }

    pub fn end_session(&self, token: &str) -> Result<()> {
        self.c().execute("DELETE FROM sessions WHERE hash = ?1", [secret::hash(token)]).map_err(sql).map(|_| ())
    }

    pub fn end_sessions_of(&self, user: i64) -> Result<()> {
        self.c().execute("DELETE FROM sessions WHERE user_id = ?1", [user]).map_err(sql).map(|_| ())
    }

    // ---- teams ------------------------------------------------------------------------------------

    pub fn create_team(&self, name: &str) -> Result<i64> {
        let name = clean_name(name)?;
        let c = self.c();
        c.execute("INSERT INTO teams (name) VALUES (?1)", [name]).map_err(|e| {
            if matches!(e, rusqlite::Error::SqliteFailure(ref f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation) {
                "a team with that name exists".to_string()
            } else {
                sql(e)
            }
        })?;
        Ok(c.last_insert_rowid())
    }

    pub fn teams(&self) -> Result<Vec<Team>> {
        let c = self.c();
        let mut st = c.prepare("SELECT id, name FROM teams ORDER BY name COLLATE NOCASE").map_err(sql)?;
        st.query_map([], |r| Ok(Team { id: r.get(0)?, name: r.get(1)? })).map_err(sql)?.collect::<rusqlite::Result<_>>().map_err(sql)
    }

    pub fn team(&self, id: i64) -> Result<Option<Team>> {
        self.c().query_row("SELECT id, name FROM teams WHERE id = ?1", [id], |r| Ok(Team { id: r.get(0)?, name: r.get(1)? })).optional().map_err(sql)
    }

    pub fn delete_team(&self, id: i64) -> Result<()> {
        let c = self.c();
        c.execute("DELETE FROM grants WHERE subject_kind = 'team' AND subject_id = ?1", [id]).map_err(sql)?;
        c.execute("DELETE FROM teams WHERE id = ?1", [id]).map_err(sql).map(|_| ())
    }

    pub fn team_members(&self, team: i64) -> Result<Vec<User>> {
        let c = self.c();
        let cols = USER_COLS.split(", ").map(|col| format!("u.{col}")).collect::<Vec<_>>().join(", ");
        let mut st = c
            .prepare(&format!(
                "SELECT {cols} FROM users u JOIN team_members m ON m.user_id = u.id WHERE m.team_id = ?1 ORDER BY u.name COLLATE NOCASE"
            ))
            .map_err(sql)?;
        st.query_map([team], user_row).map_err(sql)?.collect::<rusqlite::Result<_>>().map_err(sql)
    }

    pub fn set_member(&self, team: i64, user: i64, member: bool) -> Result<()> {
        let c = self.c();
        let q = if member {
            "INSERT OR IGNORE INTO team_members (team_id, user_id) VALUES (?1, ?2)"
        } else {
            "DELETE FROM team_members WHERE team_id = ?1 AND user_id = ?2"
        };
        c.execute(q, params![team, user]).map_err(sql).map(|_| ())
    }

    // ---- folders and files ------------------------------------------------------------------------

    pub fn create_folder(&self, parent: Option<i64>, name: &str, by: i64) -> Result<i64> {
        let name = clean_name(name)?;
        let c = self.c();
        c.execute("INSERT INTO folders (parent_id, name, created_by, created) VALUES (?1, ?2, ?3, ?4)", params![parent, name, by, now()])
            .map_err(sql)?;
        Ok(c.last_insert_rowid())
    }

    pub fn folder(&self, id: i64) -> Result<Option<Folder>> {
        self.c().query_row("SELECT id, parent_id, name, trashed FROM folders WHERE id = ?1", [id], folder_row).optional().map_err(sql)
    }

    /// Folders inside `parent` (None: at the top), trashed ones too when `trashed`.
    pub fn folders_in(&self, parent: Option<i64>) -> Result<Vec<Folder>> {
        let c = self.c();
        let mut st = c.prepare("SELECT id, parent_id, name, trashed FROM folders WHERE parent_id IS ?1 ORDER BY name COLLATE NOCASE").map_err(sql)?;
        st.query_map([parent], folder_row).map_err(sql)?.collect::<rusqlite::Result<_>>().map_err(sql)
    }

    pub fn all_folders(&self) -> Result<Vec<Folder>> {
        let c = self.c();
        let mut st = c.prepare("SELECT id, parent_id, name, trashed FROM folders ORDER BY name COLLATE NOCASE").map_err(sql)?;
        st.query_map([], folder_row).map_err(sql)?.collect::<rusqlite::Result<_>>().map_err(sql)
    }

    pub fn rename_folder(&self, id: i64, name: &str) -> Result<()> {
        let name = clean_name(name)?;
        self.c().execute("UPDATE folders SET name = ?1 WHERE id = ?2", params![name, id]).map_err(sql).map(|_| ())
    }

    /// Move folder `id` into `parent`, refusing a move into itself or a folder inside it.
    pub fn move_folder(&self, id: i64, parent: Option<i64>) -> Result<()> {
        if let Some(p) = parent
            && self.folder_chain(p)?.contains(&Object::Folder(id))
        {
            return Err("a folder can't go inside itself".into());
        }
        self.c().execute("UPDATE folders SET parent_id = ?1 WHERE id = ?2", params![parent, id]).map_err(sql).map(|_| ())
    }

    pub fn set_folder_trashed(&self, id: i64, trashed: bool) -> Result<()> {
        let at = trashed.then(now);
        self.c().execute("UPDATE folders SET trashed = ?1 WHERE id = ?2", params![at, id]).map_err(sql).map(|_| ())
    }

    /// Delete an empty folder for good (its grants with it).
    pub fn delete_folder(&self, id: i64) -> Result<()> {
        let c = self.c();
        let used: i64 = c
            .query_row("SELECT (SELECT COUNT(*) FROM folders WHERE parent_id = ?1) + (SELECT COUNT(*) FROM files WHERE folder_id = ?1)", [id], |r| {
                r.get(0)
            })
            .map_err(sql)?;
        if used > 0 {
            return Err("the folder isn't empty".into());
        }
        c.execute("DELETE FROM grants WHERE object_kind = 'folder' AND object_id = ?1", [id.to_string()]).map_err(sql)?;
        c.execute("DELETE FROM folders WHERE id = ?1", [id]).map_err(sql).map(|_| ())
    }

    pub fn add_file(&self, id: &str, folder: Option<i64>, name: &str, by: i64) -> Result<()> {
        let name = clean_name(name)?;
        self.c()
            .execute("INSERT INTO files (id, folder_id, name, created_by, created) VALUES (?1, ?2, ?3, ?4, ?5)", params![id, folder, name, by, now()])
            .map_err(sql)
            .map(|_| ())
    }

    pub fn file(&self, id: &str) -> Result<Option<FileRow>> {
        self.c().query_row(&format!("SELECT {FILE_COLS} FROM files WHERE id = ?1"), [id], file_row).optional().map_err(sql)
    }

    pub fn files_in(&self, folder: Option<i64>) -> Result<Vec<FileRow>> {
        let c = self.c();
        let mut st = c.prepare(&format!("SELECT {FILE_COLS} FROM files WHERE folder_id IS ?1 ORDER BY name COLLATE NOCASE")).map_err(sql)?;
        st.query_map([folder], file_row).map_err(sql)?.collect::<rusqlite::Result<_>>().map_err(sql)
    }

    pub fn all_files(&self) -> Result<Vec<FileRow>> {
        let c = self.c();
        let mut st = c.prepare(&format!("SELECT {FILE_COLS} FROM files ORDER BY name COLLATE NOCASE")).map_err(sql)?;
        st.query_map([], file_row).map_err(sql)?.collect::<rusqlite::Result<_>>().map_err(sql)
    }

    pub fn rename_file(&self, id: &str, name: &str) -> Result<()> {
        let name = clean_name(name)?;
        self.c().execute("UPDATE files SET name = ?1 WHERE id = ?2", params![name, id]).map_err(sql).map(|_| ())
    }

    pub fn move_file(&self, id: &str, folder: Option<i64>) -> Result<()> {
        self.c().execute("UPDATE files SET folder_id = ?1 WHERE id = ?2", params![folder, id]).map_err(sql).map(|_| ())
    }

    pub fn set_file_trashed(&self, id: &str, trashed: bool) -> Result<()> {
        let at = trashed.then(now);
        self.c().execute("UPDATE files SET trashed = ?1 WHERE id = ?2", params![at, id]).map_err(sql).map(|_| ())
    }

    /// Forget a file (after the store removed it): its grants, links and tickets go with it.
    pub fn delete_file(&self, id: &str) -> Result<()> {
        let c = self.c();
        c.execute("DELETE FROM grants WHERE object_kind = 'file' AND object_id = ?1", [id]).map_err(sql)?;
        c.execute("DELETE FROM tickets WHERE file_id = ?1", [id]).map_err(sql)?;
        c.execute("DELETE FROM recents WHERE file_id = ?1", [id]).map_err(sql)?;
        c.execute("DELETE FROM files WHERE id = ?1", [id]).map_err(sql).map(|_| ())
    }

    /// `user`'s one-time code for a new password is `code` (kept hashed) for `ttl` seconds; any
    /// earlier one stops working.
    pub fn set_reset_code(&self, user: i64, code: &str, ttl: i64) -> Result<()> {
        self.c()
            .execute(
                "INSERT INTO reset_codes (user_id, hash, expires, tries) VALUES (?1, ?2, ?3, 0)
                 ON CONFLICT (user_id) DO UPDATE SET hash = excluded.hash, expires = excluded.expires, tries = 0",
                params![user, secret::hash(code), now() + ttl],
            )
            .map_err(sql)
            .map(|_| ())
    }

    /// Whether `code` is `user`'s one-time code now. Every try counts: after `max` wrong ones, or
    /// once it expired, the code is gone. A right one is used up.
    pub fn try_reset_code(&self, user: i64, code: &str, max: i64) -> Result<bool> {
        let c = self.c();
        let row: Option<(String, i64, i64)> = c
            .query_row("SELECT hash, expires, tries FROM reset_codes WHERE user_id = ?1", [user], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()
            .map_err(sql)?;
        let Some((hash, expires, tries)) = row else { return Ok(false) };
        if expires <= now() || tries >= max {
            c.execute("DELETE FROM reset_codes WHERE user_id = ?1", [user]).map_err(sql)?;
            return Ok(false);
        }
        let right = secret::same(&secret::hash(code), &hash);
        if right || tries + 1 >= max {
            c.execute("DELETE FROM reset_codes WHERE user_id = ?1", [user]).map_err(sql)?;
        } else {
            c.execute("UPDATE reset_codes SET tries = tries + 1 WHERE user_id = ?1", [user]).map_err(sql)?;
        }
        Ok(right)
    }

    pub fn add_asset(&self, a: &AssetRow) -> Result<()> {
        self.c()
            .execute(
                "INSERT INTO assets (id, folder_id, owner_id, name, mime, bytes, width, height, sha256, created)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![a.id, a.folder, a.owner, a.name, a.mime, a.bytes, a.width, a.height, a.sha256, a.created],
            )
            .map_err(sql)
            .map(|_| ())
    }

    pub fn asset(&self, id: &str) -> Result<Option<AssetRow>> {
        self.c().query_row(&format!("SELECT {ASSET_COLS} FROM assets WHERE id = ?1"), [id], asset_row).optional().map_err(sql)
    }

    /// The assets in `folder`, or at the top level those of `owner`, newest first.
    pub fn assets_in(&self, folder: Option<i64>, owner: i64) -> Result<Vec<AssetRow>> {
        let c = self.c();
        let mut st = match folder {
            Some(_) => c.prepare(&format!("SELECT {ASSET_COLS} FROM assets WHERE folder_id = ?1 ORDER BY created DESC, name")),
            None => c.prepare(&format!("SELECT {ASSET_COLS} FROM assets WHERE folder_id IS NULL AND owner_id = ?1 ORDER BY created DESC, name")),
        }
        .map_err(sql)?;
        let key = folder.unwrap_or(owner);
        st.query_map([key], asset_row).map_err(sql)?.collect::<rusqlite::Result<_>>().map_err(sql)
    }

    pub fn rename_asset(&self, id: &str, name: &str) -> Result<()> {
        let name = clean_name(name)?;
        self.c().execute("UPDATE assets SET name = ?1 WHERE id = ?2", params![name, id]).map_err(sql).map(|_| ())
    }

    pub fn delete_asset(&self, id: &str) -> Result<()> {
        self.c().execute("DELETE FROM assets WHERE id = ?1", [id]).map_err(sql).map(|_| ())
    }

    pub fn add_upload_link(&self, hash: &str, user: i64, folder: Option<i64>, name: &str, kind: &str, expires: i64) -> Result<()> {
        self.c()
            .execute(
                "INSERT INTO upload_links (hash, user_id, folder_id, name, kind, expires) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![hash, user, folder, name, kind, expires],
            )
            .map_err(sql)
            .map(|_| ())
    }

    pub fn upload_link(&self, hash: &str) -> Result<Option<UploadLink>> {
        self.c()
            .query_row("SELECT user_id, folder_id, name, expires, asset_id, kind FROM upload_links WHERE hash = ?1", [hash], |r| {
                Ok(UploadLink { user: r.get(0)?, folder: r.get(1)?, name: r.get(2)?, expires: r.get(3)?, asset: r.get(4)?, kind: r.get(5)? })
            })
            .optional()
            .map_err(sql)
    }

    /// How many of `user`'s upload links still work at `now`.
    pub fn live_upload_links(&self, user: i64, now: i64) -> Result<i64> {
        self.c()
            .query_row("SELECT COUNT(*) FROM upload_links WHERE user_id = ?1 AND asset_id IS NULL AND expires > ?2", params![user, now], |r| r.get(0))
            .map_err(sql)
    }

    /// Mark the link used by `asset`, if it was still unused and current at `now`. False: it wasn't
    /// (another upload got there first, or it ran out).
    pub fn use_upload_link(&self, hash: &str, asset: &str, now: i64) -> Result<bool> {
        self.c()
            .execute("UPDATE upload_links SET asset_id = ?2 WHERE hash = ?1 AND asset_id IS NULL AND expires > ?3", params![hash, asset, now])
            .map_err(sql)
            .map(|n| n == 1)
    }

    pub fn add_font(&self, f: &FontRow) -> Result<()> {
        self.c()
            .execute(
                &format!("INSERT INTO fonts ({FONT_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)"),
                params![f.id, f.family, f.style, f.file_name, f.sha256, f.bytes, f.added_by, f.created, f.weight_min, f.weight_max, f.italic],
            )
            .map_err(sql)
            .map(|_| ())
    }

    /// The library's fonts by family and style.
    pub fn fonts(&self) -> Result<Vec<FontRow>> {
        let c = self.c();
        let mut st = c.prepare(&format!("SELECT {FONT_COLS} FROM fonts ORDER BY family, style")).map_err(sql)?;
        st.query_map([], font_row).map_err(sql)?.collect::<rusqlite::Result<_>>().map_err(sql)
    }

    pub fn font(&self, id: &str) -> Result<Option<FontRow>> {
        self.c().query_row(&format!("SELECT {FONT_COLS} FROM fonts WHERE id = ?1"), [id], font_row).optional().map_err(sql)
    }

    pub fn font_by_hash(&self, sha256: &str) -> Result<Option<FontRow>> {
        self.c().query_row(&format!("SELECT {FONT_COLS} FROM fonts WHERE sha256 = ?1"), [sha256], font_row).optional().map_err(sql)
    }

    /// Font `id`'s weights and italic, as read from its file.
    pub fn set_font_shape(&self, id: &str, weight_min: i64, weight_max: i64, italic: bool) -> Result<()> {
        self.c()
            .execute("UPDATE fonts SET weight_min = ?2, weight_max = ?3, italic = ?4 WHERE id = ?1", params![id, weight_min, weight_max, italic])
            .map_err(sql)
            .map(|_| ())
    }

    pub fn delete_font(&self, id: &str) -> Result<()> {
        self.c().execute("DELETE FROM fonts WHERE id = ?1", [id]).map_err(sql).map(|_| ())
    }

    pub fn add_snapshot(&self, r: &SnapshotRow) -> Result<()> {
        self.c()
            .execute(
                &format!("INSERT INTO snapshots ({SNAPSHOT_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6)"),
                params![r.id, r.file, r.user, r.label, r.bytes, r.created],
            )
            .map_err(sql)
            .map(|_| ())
    }

    /// File `file`'s snapshots, oldest first.
    pub fn snapshots(&self, file: &str) -> Result<Vec<SnapshotRow>> {
        let c = self.c();
        let mut st = c.prepare(&format!("SELECT {SNAPSHOT_COLS} FROM snapshots WHERE file_id = ?1 ORDER BY created, rowid")).map_err(sql)?;
        st.query_map([file], snapshot_row).map_err(sql)?.collect::<rusqlite::Result<_>>().map_err(sql)
    }

    pub fn snapshot(&self, id: &str) -> Result<Option<SnapshotRow>> {
        self.c().query_row(&format!("SELECT {SNAPSHOT_COLS} FROM snapshots WHERE id = ?1"), [id], snapshot_row).optional().map_err(sql)
    }

    pub fn delete_snapshot(&self, id: &str) -> Result<()> {
        self.c().execute("DELETE FROM snapshots WHERE id = ?1", [id]).map_err(sql).map(|_| ())
    }

    pub fn add_export(&self, hash: &str, e: &ExportRow) -> Result<()> {
        self.c()
            .execute(
                "INSERT INTO exports (hash, blob, user_id, file_id, name, mime, expires, public) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![hash, e.blob, e.user, e.file, e.name, e.mime, e.expires, e.public],
            )
            .map_err(sql)
            .map(|_| ())
    }

    pub fn export(&self, hash: &str) -> Result<Option<ExportRow>> {
        self.c()
            .query_row("SELECT blob, user_id, file_id, name, mime, expires, public FROM exports WHERE hash = ?1", [hash], |r| {
                Ok(ExportRow {
                    blob: r.get(0)?,
                    user: r.get(1)?,
                    file: r.get(2)?,
                    name: r.get(3)?,
                    mime: r.get(4)?,
                    expires: r.get(5)?,
                    public: r.get(6)?,
                })
            })
            .optional()
            .map_err(sql)
    }

    /// Forget export downloads and upload links past their time at `now`: the blobs of the
    /// exports, for the caller to delete.
    pub fn sweep_links(&self, now: i64) -> Result<Vec<String>> {
        let c = self.c();
        let blobs = c
            .prepare("SELECT blob FROM exports WHERE expires <= ?1")
            .map_err(sql)?
            .query_map([now], |r| r.get(0))
            .map_err(sql)?
            .collect::<rusqlite::Result<Vec<String>>>()
            .map_err(sql)?;
        c.execute("DELETE FROM exports WHERE expires <= ?1", [now]).map_err(sql)?;
        c.execute("DELETE FROM upload_links WHERE expires <= ?1", [now]).map_err(sql)?;
        let mut blobs = blobs;
        let snapshots = c
            .prepare("SELECT id FROM dom_uploads WHERE expires <= ?1")
            .map_err(sql)?
            .query_map([now], |r| r.get::<_, String>(0))
            .map_err(sql)?
            .collect::<rusqlite::Result<Vec<String>>>()
            .map_err(sql)?;
        blobs.extend(snapshots.iter().map(|id| dom_upload_key(id)));
        c.execute("DELETE FROM dom_uploads WHERE expires <= ?1", [now]).map_err(sql)?;
        Ok(blobs)
    }

    /// A page snapshot uploaded by `user` through a link, kept until `expires`.
    pub fn add_dom_upload(&self, id: &str, user: i64, bytes: i64, expires: i64) -> Result<()> {
        self.c()
            .execute("INSERT INTO dom_uploads (id, user_id, bytes, expires) VALUES (?1, ?2, ?3, ?4)", params![id, user, bytes, expires])
            .map_err(sql)
            .map(|_| ())
    }

    /// Who uploaded page snapshot `id`, and until when it is kept.
    pub fn dom_upload(&self, id: &str) -> Result<Option<(i64, i64)>> {
        self.c().query_row("SELECT user_id, expires FROM dom_uploads WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(sql)
    }

    /// `user` opened `file` now (the home page's Recents).
    pub fn opened(&self, user: i64, file: &str) -> Result<()> {
        self.c()
            .execute(
                // Later than anything they opened before, even within the same millisecond.
                "INSERT INTO recents (user_id, file_id, opened)
                 VALUES (?1, ?2, MAX(?3, COALESCE((SELECT MAX(opened) + 1 FROM recents WHERE user_id = ?1), 0)))
                 ON CONFLICT (user_id, file_id) DO UPDATE SET opened = excluded.opened",
                rusqlite::params![user, file, chrono::Utc::now().timestamp_millis()],
            )
            .map_err(sql)
            .map(|_| ())
    }

    /// The files `user` opened, latest first, at most `limit` (whether they may still open them is
    /// the caller's to check).
    pub fn recents(&self, user: i64, limit: usize) -> Result<Vec<FileRow>> {
        let c = self.c();
        let cols = FILE_COLS.split(", ").map(|col| format!("f.{col}")).collect::<Vec<_>>().join(", ");
        let mut st = c
            .prepare(&format!("SELECT {cols} FROM recents r JOIN files f ON f.id = r.file_id WHERE r.user_id = ?1 ORDER BY r.opened DESC LIMIT ?2"))
            .map_err(sql)?;
        let rows = st.query_map(rusqlite::params![user, i64::try_from(limit).unwrap_or(i64::MAX)], file_row).map_err(sql)?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(sql)
    }

    /// Folder `id` and the folders holding it, innermost first. Stops at a loop (which
    /// [`move_folder`](Self::move_folder) prevents) rather than running forever.
    pub fn folder_chain(&self, id: i64) -> Result<Vec<Object>> {
        let mut chain = Vec::new();
        let mut next = Some(id);
        while let Some(f) = next {
            if chain.contains(&Object::Folder(f)) || chain.len() > 1000 {
                break;
            }
            let Some(folder) = self.folder(f)? else { break };
            chain.push(Object::Folder(f));
            next = folder.parent;
        }
        Ok(chain)
    }

    /// Whether folder `id` or a folder holding it is in the trash.
    pub fn folder_trashed(&self, id: i64) -> Result<bool> {
        for o in self.folder_chain(id)? {
            if let Object::Folder(f) = o
                && self.folder(f)?.is_some_and(|f| f.trashed.is_some())
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The file and the folders holding it, innermost first (empty: no such file).
    pub fn file_chain(&self, id: &str) -> Result<Vec<Object>> {
        let Some(f) = self.file(id)? else { return Ok(Vec::new()) };
        let mut chain = vec![Object::File(f.id)];
        if let Some(folder) = f.folder {
            chain.extend(self.folder_chain(folder)?);
        }
        Ok(chain)
    }

    /// Whether the file, or a folder holding it, is in the trash.
    pub fn file_trashed(&self, id: &str) -> Result<bool> {
        let Some(f) = self.file(id)? else { return Ok(true) };
        Ok(f.trashed.is_some() || f.folder.map(|d| self.folder_trashed(d)).transpose()?.unwrap_or(false))
    }

    // ---- grants -----------------------------------------------------------------------------------

    /// The grants on any of `objects`.
    pub fn grants_on(&self, objects: &[Object]) -> Result<Vec<Grant>> {
        let c = self.c();
        let mut st = c.prepare("SELECT subject_kind, subject_id, role FROM grants WHERE object_kind = ?1 AND object_id = ?2").map_err(sql)?;
        let mut out = Vec::new();
        for o in objects {
            let (kind, id) = object_cols(o);
            let rows = st
                .query_map(params![kind, id], |r| {
                    let subject = match r.get::<_, String>(0)?.as_str() {
                        "team" => Subject::Team(r.get(1)?),
                        _ => Subject::User(r.get(1)?),
                    };
                    Ok(Grant { subject, object: o.clone(), role: role_col(r.get(2)?)? })
                })
                .map_err(sql)?;
            for g in rows {
                out.push(g.map_err(sql)?);
            }
        }
        Ok(out)
    }

    /// The grants on `object` itself, with the names of whom they are for.
    pub fn grant_rows(&self, object: &Object) -> Result<Vec<GrantRow>> {
        let (kind, id) = object_cols(object);
        let c = self.c();
        let mut st = c
            .prepare(
                "SELECT g.subject_kind, g.subject_id, g.role,
                        CASE g.subject_kind WHEN 'team' THEN (SELECT name FROM teams WHERE id = g.subject_id)
                                            ELSE (SELECT name || ' <' || email || '>' FROM users WHERE id = g.subject_id) END
                 FROM grants g WHERE g.object_kind = ?1 AND g.object_id = ?2 ORDER BY g.subject_kind DESC, 4",
            )
            .map_err(sql)?;
        st.query_map(params![kind, id], |r| {
            let subject = match r.get::<_, String>(0)?.as_str() {
                "team" => Subject::Team(r.get(1)?),
                _ => Subject::User(r.get(1)?),
            };
            Ok(GrantRow { subject, role: role_col(r.get(2)?)?, subject_name: r.get::<_, Option<String>>(3)?.unwrap_or_default() })
        })
        .map_err(sql)?
        .collect::<rusqlite::Result<_>>()
        .map_err(sql)
    }

    /// Give `subject` `role` on `object` (None: take its grant away).
    pub fn set_grant(&self, subject: Subject, object: &Object, role: Option<Role>) -> Result<()> {
        let (sk, sid) = subject_cols(subject);
        let (ok, oid) = object_cols(object);
        let c = self.c();
        match role {
            Some(r) => c.execute(
                "INSERT INTO grants (subject_kind, subject_id, object_kind, object_id, role) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (subject_kind, subject_id, object_kind, object_id) DO UPDATE SET role = excluded.role",
                params![sk, sid, ok, oid, r.id()],
            ),
            None => c.execute(
                "DELETE FROM grants WHERE subject_kind = ?1 AND subject_id = ?2 AND object_kind = ?3 AND object_id = ?4",
                params![sk, sid, ok, oid],
            ),
        }
        .map_err(sql)
        .map(|_| ())
    }

    /// The role `user` has on file `id` (None: none, or the file is gone or in the trash).
    pub fn file_role(&self, user: i64, id: &str) -> Result<Option<Role>> {
        let Some(who) = self.principal(user)? else { return Ok(None) };
        if self.file_trashed(id)? {
            return Ok(None);
        }
        let chain = self.file_chain(id)?;
        Ok(effective(&who, &chain, &self.grants_on(&chain)?))
    }

    /// The role `user` has on file `id` whether or not it is in the trash (for the trash view).
    pub fn file_role_any(&self, user: i64, id: &str) -> Result<Option<Role>> {
        let Some(who) = self.principal(user)? else { return Ok(None) };
        let chain = self.file_chain(id)?;
        Ok(effective(&who, &chain, &self.grants_on(&chain)?))
    }

    /// The role `user` has on folder `id` (None: none, or it is gone).
    pub fn folder_role(&self, user: i64, id: i64) -> Result<Option<Role>> {
        let Some(who) = self.principal(user)? else { return Ok(None) };
        let chain = self.folder_chain(id)?;
        Ok(effective(&who, &chain, &self.grants_on(&chain)?))
    }

    // ---- share links ------------------------------------------------------------------------------

    /// A link anyone signed in can open `file` with, as `role`: its token.
    pub fn create_share_link(&self, file: &str, role: Role, by: i64) -> Result<String> {
        let token = secret::token()?;
        self.c()
            .execute(
                "INSERT INTO share_links (hash, file_id, role, created_by, created) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![secret::hash(&token), file, role.id(), by, now()],
            )
            .map_err(sql)?;
        Ok(token)
    }

    /// The share link a token stands for, if it works (not revoked or turned off).
    pub fn share_link(&self, token: &str) -> Result<Option<ShareLink>> {
        self.c()
            .query_row(
                &format!("SELECT {LINK_COLS} FROM share_links WHERE hash = ?1 AND revoked IS NULL AND disabled = 0"),
                [secret::hash(token)],
                link_row,
            )
            .optional()
            .map_err(sql)
    }

    pub fn share_link_by_id(&self, id: i64) -> Result<Option<ShareLink>> {
        self.c().query_row(&format!("SELECT {LINK_COLS} FROM share_links WHERE id = ?1"), [id], link_row).optional().map_err(sql)
    }

    /// A file's links made before it had one of its own, that aren't revoked.
    pub fn share_links_of(&self, file: &str) -> Result<Vec<ShareLink>> {
        let c = self.c();
        let mut st = c
            .prepare(&format!("SELECT {LINK_COLS} FROM share_links WHERE file_id = ?1 AND revoked IS NULL AND token IS NULL ORDER BY id"))
            .map_err(sql)?;
        st.query_map([file], link_row).map_err(sql)?.collect::<rusqlite::Result<_>>().map_err(sql)
    }

    pub fn revoke_share_link(&self, id: i64) -> Result<()> {
        self.c().execute("UPDATE share_links SET revoked = ?1 WHERE id = ?2", params![now(), id]).map_err(sql).map(|_| ())
    }

    /// `user` opened share link `link`: it counts for them from now on, until it is revoked.
    pub fn visit_share_link(&self, user: i64, link: i64) -> Result<()> {
        self.c()
            .execute(
                "INSERT INTO share_visits (user_id, share_link_id, at) VALUES (?1, ?2, ?3)
                 ON CONFLICT (user_id, share_link_id) DO UPDATE SET at = excluded.at",
                params![user, link, now()],
            )
            .map_err(sql)
            .map(|_| ())
    }

    /// The best share link `user` opened for `file` that still works: its id and role.
    pub fn visited_link(&self, user: i64, file: &str) -> Result<Option<(i64, Role)>> {
        let c = self.c();
        let mut st = c
            .prepare(
                "SELECT l.id, l.role FROM share_visits v JOIN share_links l ON l.id = v.share_link_id
                 WHERE v.user_id = ?1 AND l.file_id = ?2 AND l.revoked IS NULL AND l.disabled = 0",
            )
            .map_err(sql)?;
        let links: Vec<(i64, Role)> = st
            .query_map(params![user, file], |r| Ok((r.get(0)?, role_col(r.get(1)?)?)))
            .map_err(sql)?
            .collect::<rusqlite::Result<_>>()
            .map_err(sql)?;
        Ok(links.into_iter().max_by_key(|(_, r)| *r))
    }

    /// The files `user` opened through share links that still work.
    pub fn visited_files(&self, user: i64) -> Result<Vec<String>> {
        let c = self.c();
        let mut st = c
            .prepare(
                "SELECT DISTINCT l.file_id FROM share_visits v JOIN share_links l ON l.id = v.share_link_id
                 WHERE v.user_id = ?1 AND l.revoked IS NULL AND l.disabled = 0",
            )
            .map_err(sql)?;
        st.query_map([user], |r| r.get(0)).map_err(sql)?.collect::<rusqlite::Result<_>>().map_err(sql)
    }

    // ---- tickets ----------------------------------------------------------------------------------

    /// A ticket for `user` to join `file` (through a share link, when `share_link` is set), valid
    /// `ttl` seconds and, when `session` names a sign-in's hash, only while it lasts.
    pub fn create_ticket(&self, file: &str, user: i64, share_link: Option<i64>, session: Option<&str>, kind: TicketKind, ttl: i64) -> Result<String> {
        let token = secret::token()?;
        let t = now();
        self.c()
            .execute(
                "INSERT INTO tickets (hash, file_id, user_id, share_link_id, session_hash, kind, created, expires) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![secret::hash(&token), file, user, share_link, session, kind.id(), t, t + ttl],
            )
            .map_err(sql)?;
        Ok(token)
    }

    /// A ticket for an MCP worker acting for `user` under OAuth grant `grant` to join `file`
    /// (through a share link, when `share_link` is set), valid `ttl` seconds and while the grant
    /// isn't revoked.
    pub fn create_mcp_ticket(&self, file: &str, user: i64, share_link: Option<i64>, grant: i64, ttl: i64) -> Result<String> {
        let token = secret::token()?;
        let t = now();
        self.c()
            .execute(
                "INSERT INTO tickets (hash, file_id, user_id, share_link_id, kind, created, expires, grant_id) VALUES (?1, ?2, ?3, ?4, 'mcp', ?5, ?6, ?7)",
                params![secret::hash(&token), file, user, share_link, t, t + ttl, grant],
            )
            .map_err(sql)?;
        Ok(token)
    }

    /// The unexpired ticket a token stands for.
    pub fn ticket(&self, token: &str) -> Result<Option<Ticket>> {
        self.c()
            .query_row(
                &format!("SELECT {TICKET_COLS} FROM tickets WHERE hash = ?1 AND expires > ?2"),
                params![secret::hash(token), now()],
                ticket_row,
            )
            .optional()
            .map_err(sql)
    }

    /// Tickets that were used and haven't expired: the sessions that may be open.
    pub fn admitted_tickets(&self) -> Result<Vec<Ticket>> {
        let c = self.c();
        let mut st = c.prepare(&format!("SELECT {TICKET_COLS} FROM tickets WHERE admitted IS NOT NULL AND expires > ?1")).map_err(sql)?;
        st.query_map([now()], ticket_row).map_err(sql)?.collect::<rusqlite::Result<_>>().map_err(sql)
    }

    pub fn set_admitted(&self, ticket: i64, role: Option<Role>) -> Result<()> {
        self.c().execute("UPDATE tickets SET admitted = ?1 WHERE id = ?2", params![role.map(Role::id), ticket]).map_err(sql).map(|_| ())
    }

    pub fn delete_ticket(&self, ticket: i64) -> Result<()> {
        self.c().execute("DELETE FROM tickets WHERE id = ?1", [ticket]).map_err(sql).map(|_| ())
    }

    /// Forget tickets that expired a day ago or more.
    pub fn sweep(&self) -> Result<()> {
        let c = self.c();
        let old = now() - 86_400;
        c.execute("DELETE FROM tickets WHERE expires < ?1", [old]).map_err(sql)?;
        c.execute("DELETE FROM sessions WHERE expires < ?1", [old]).map_err(sql)?;
        c.execute("DELETE FROM invites WHERE expires < ?1", [old]).map_err(sql)?;
        c.execute("DELETE FROM reset_codes WHERE expires < ?1", [now()]).map_err(sql)?;
        Ok(())
    }

    /// The role a ticket lets its holder in with now: their own role on the file, or the share
    /// link's when that is higher and the link isn't revoked. None: the ticket no longer lets
    /// anyone in (expired, its sign-in ended, the account disabled, the file trashed or gone, no
    /// role left).
    pub fn ticket_role(&self, t: &Ticket) -> Result<Option<Role>> {
        if t.expires <= now() {
            return Ok(None);
        }
        if let Some(s) = &t.session_hash
            && !self.session_live(s)?
        {
            return Ok(None);
        }
        if let Some(g) = t.grant
            && !self.grant(g)?.is_some_and(|g| g.revoked.is_none())
        {
            return Ok(None);
        }
        let Some(who) = self.principal(t.user)? else { return Ok(None) };
        if who.disabled || self.file_trashed(&t.file)? {
            return Ok(None);
        }
        let own = self.file_role(t.user, &t.file)?;
        let link = match t.share_link {
            Some(id) => self.share_link_by_id(id)?.filter(|l| l.works() && l.file == t.file).map(|l| l.role),
            None => None,
        };
        Ok(own.max(link))
    }

    // ---- OAuth (agents such as Claude acting for a person over MCP) --------------------------------

    /// Register a client (dynamic client registration): its id.
    pub fn create_client(&self, name: &str, redirect_uris: &[String]) -> Result<String> {
        let id = secret::token()?;
        let uris = serde_json::to_string(redirect_uris).map_err(|e| e.to_string())?;
        self.c()
            .execute("INSERT INTO oauth_clients (id, name, redirect_uris, created) VALUES (?1, ?2, ?3, ?4)", params![id, name, uris, now()])
            .map_err(sql)?;
        Ok(id)
    }

    pub fn client(&self, id: &str) -> Result<Option<OAuthClient>> {
        self.c()
            .query_row("SELECT id, name, redirect_uris FROM oauth_clients WHERE id = ?1", [id], |r| {
                let uris: String = r.get(2)?;
                Ok(OAuthClient { id: r.get(0)?, name: r.get(1)?, redirect_uris: serde_json::from_str(&uris).unwrap_or_default() })
            })
            .optional()
            .map_err(sql)
    }

    /// A one-time authorization code for `user` and `client`, valid `ttl` seconds: the code.
    pub fn create_code(&self, client: &str, user: i64, redirect_uri: &str, challenge: &str, ttl: i64) -> Result<String> {
        let code = secret::token()?;
        self.c()
            .execute(
                "INSERT INTO oauth_codes (hash, client_id, user_id, redirect_uri, challenge, expires) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![secret::hash(&code), client, user, redirect_uri, challenge, now() + ttl],
            )
            .map_err(sql)?;
        Ok(code)
    }

    /// Use up an authorization code: what it was issued for, if it is still valid.
    pub fn take_code(&self, code: &str) -> Result<Option<OAuthCode>> {
        let c = self.c();
        let h = secret::hash(code);
        let found = c
            .query_row(
                "SELECT client_id, user_id, redirect_uri, challenge FROM oauth_codes WHERE hash = ?1 AND expires > ?2",
                params![h, now()],
                |r| Ok(OAuthCode { client: r.get(0)?, user: r.get(1)?, redirect_uri: r.get(2)?, challenge: r.get(3)? }),
            )
            .optional()
            .map_err(sql)?;
        c.execute("DELETE FROM oauth_codes WHERE hash = ?1", [h]).map_err(sql)?;
        Ok(found)
    }

    pub fn create_grant(&self, client: &str, user: i64) -> Result<i64> {
        let c = self.c();
        c.execute("INSERT INTO oauth_grants (client_id, user_id, created) VALUES (?1, ?2, ?3)", params![client, user, now()]).map_err(sql)?;
        Ok(c.last_insert_rowid())
    }

    pub fn grant(&self, id: i64) -> Result<Option<OAuthGrant>> {
        self.c()
            .query_row(
                "SELECT g.id, g.client_id, c.name, g.user_id, g.created, g.last_used, g.revoked FROM oauth_grants g
                 JOIN oauth_clients c ON c.id = g.client_id WHERE g.id = ?1",
                [id],
                grant_row,
            )
            .optional()
            .map_err(sql)
    }

    /// `user`'s grants that aren't revoked, newest first.
    pub fn grants_of(&self, user: i64) -> Result<Vec<OAuthGrant>> {
        let c = self.c();
        let mut st = c
            .prepare(
                "SELECT g.id, g.client_id, c.name, g.user_id, g.created, g.last_used, g.revoked FROM oauth_grants g
                 JOIN oauth_clients c ON c.id = g.client_id WHERE g.user_id = ?1 AND g.revoked IS NULL ORDER BY g.id DESC",
            )
            .map_err(sql)?;
        st.query_map([user], grant_row).map_err(sql)?.collect::<rusqlite::Result<_>>().map_err(sql)
    }

    /// Revoke a grant: its tokens stop working (its workers' tickets with it, see
    /// [`ticket_role`](Self::ticket_role)).
    pub fn revoke_grant(&self, id: i64) -> Result<()> {
        let c = self.c();
        c.execute("UPDATE oauth_grants SET revoked = ?1 WHERE id = ?2 AND revoked IS NULL", params![now(), id]).map_err(sql)?;
        c.execute("DELETE FROM oauth_tokens WHERE grant_id = ?1", [id]).map_err(sql).map(|_| ())
    }

    /// A new token of `kind` ("access" or "refresh") for `grant`, valid `ttl` seconds.
    pub fn create_token(&self, grant: i64, kind: &str, ttl: i64) -> Result<String> {
        let token = secret::token()?;
        self.c()
            .execute(
                "INSERT INTO oauth_tokens (hash, grant_id, kind, expires) VALUES (?1, ?2, ?3, ?4)",
                params![secret::hash(&token), grant, kind, now() + ttl],
            )
            .map_err(sql)?;
        Ok(token)
    }

    /// The live grant a token of `kind` stands for: unexpired, the grant not revoked, its account
    /// enabled. An access token also marks the grant used.
    /// Remember `file` as the one agent connection `grant` opened last.
    pub fn set_grant_file(&self, grant: i64, file: &str) -> Result<()> {
        self.c().execute("UPDATE oauth_grants SET last_file = ?2 WHERE id = ?1", params![grant, file]).map_err(sql)?;
        Ok(())
    }

    /// The file agent connection `grant` opened last, if it opened one.
    pub fn grant_file(&self, grant: i64) -> Result<Option<String>> {
        self.c()
            .query_row("SELECT last_file FROM oauth_grants WHERE id = ?1", params![grant], |r| r.get::<_, Option<String>>(0))
            .optional()
            .map(Option::flatten)
            .map_err(sql)
    }

    pub fn token_grant(&self, token: &str, kind: &str) -> Result<Option<OAuthGrant>> {
        let id: Option<i64> = self
            .c()
            .query_row(
                "SELECT t.grant_id FROM oauth_tokens t JOIN oauth_grants g ON g.id = t.grant_id JOIN users u ON u.id = g.user_id
                 WHERE t.hash = ?1 AND t.kind = ?2 AND t.expires > ?3 AND g.revoked IS NULL AND u.disabled = 0",
                params![secret::hash(token), kind, now()],
                |r| r.get(0),
            )
            .optional()
            .map_err(sql)?;
        let Some(id) = id else { return Ok(None) };
        if kind == "access" {
            self.c().execute("UPDATE oauth_grants SET last_used = ?1 WHERE id = ?2", params![now(), id]).map_err(sql)?;
        }
        self.grant(id)
    }

    /// Use up a refresh token (rotation: each works once): the grant it was for.
    pub fn take_refresh(&self, token: &str) -> Result<Option<OAuthGrant>> {
        let g = self.token_grant(token, "refresh")?;
        self.c().execute("DELETE FROM oauth_tokens WHERE hash = ?1", [secret::hash(token)]).map_err(sql)?;
        Ok(g)
    }

    /// Forget expired codes and tokens, and clients registered over a day ago that nobody
    /// authorized.
    pub fn sweep_oauth(&self) -> Result<()> {
        let c = self.c();
        let t = now();
        c.execute("DELETE FROM oauth_codes WHERE expires < ?1", [t]).map_err(sql)?;
        c.execute("DELETE FROM oauth_tokens WHERE expires < ?1", [t]).map_err(sql)?;
        c.execute(
            "DELETE FROM oauth_clients WHERE created < ?1 AND NOT EXISTS (SELECT 1 FROM oauth_grants g WHERE g.client_id = oauth_clients.id)",
            [t - 86_400],
        )
        .map_err(sql)?;
        Ok(())
    }

    // ---- audit ------------------------------------------------------------------------------------

    pub fn audit(&self, user: Option<i64>, action: &str, target: &str, detail: &str) -> Result<()> {
        self.c()
            .execute(
                "INSERT INTO audit (at, user_id, action, target, detail) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![now(), user, action, target, detail],
            )
            .map_err(sql)
            .map(|_| ())
    }

    /// The latest `limit` audit entries, newest first.
    pub fn audit_log(&self, limit: i64) -> Result<Vec<AuditEntry>> {
        let c = self.c();
        let mut st = c
            .prepare(
                "SELECT a.at, COALESCE(u.email, ''), a.action, a.target, a.detail FROM audit a LEFT JOIN users u ON u.id = a.user_id
                 ORDER BY a.id DESC LIMIT ?1",
            )
            .map_err(sql)?;
        st.query_map([limit], |r| Ok(AuditEntry { at: r.get(0)?, email: r.get(1)?, action: r.get(2)?, target: r.get(3)?, detail: r.get(4)? }))
            .map_err(sql)?
            .collect::<rusqlite::Result<_>>()
            .map_err(sql)
    }
}

/// A registered OAuth client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OAuthClient {
    pub id: String,
    pub name: String,
    pub redirect_uris: Vec<String>,
}

/// What an authorization code was issued for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OAuthCode {
    pub client: String,
    pub user: i64,
    pub redirect_uri: String,
    /// The PKCE S256 challenge.
    pub challenge: String,
}

/// A person's permission for a client to act for them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OAuthGrant {
    pub id: i64,
    pub client: String,
    pub client_name: String,
    pub user: i64,
    pub created: i64,
    pub last_used: Option<i64>,
    pub revoked: Option<i64>,
}

fn grant_row(r: &Row<'_>) -> rusqlite::Result<OAuthGrant> {
    Ok(OAuthGrant {
        id: r.get(0)?,
        client: r.get(1)?,
        client_name: r.get(2)?,
        user: r.get(3)?,
        created: r.get(4)?,
        last_used: r.get(5)?,
        revoked: r.get(6)?,
    })
}

/// One audit log line; `email` is empty when nobody signed in did it.
#[derive(Clone, Debug)]
pub struct AuditEntry {
    pub at: i64,
    pub email: String,
    pub action: String,
    pub target: String,
    pub detail: String,
}
