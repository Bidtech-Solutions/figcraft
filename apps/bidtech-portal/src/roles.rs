//! Who may do what with a file or folder: roles, grants, and the one rule that turns them into a
//! person's role ([`effective`]). The hub, the dashboard and MCP all ask through it.

use figcraft_collab::message::Access;

/// What a person may do, from least to most. Each role includes the ones below it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    /// Open and look.
    Viewer,
    /// Look and comment.
    Commenter,
    /// Change the design.
    Editor,
    /// Change the design, rename, move, delete and share.
    Owner,
}

impl Role {
    pub const ALL: [Role; 4] = [Role::Viewer, Role::Commenter, Role::Editor, Role::Owner];

    /// The name kept in the database and used in forms.
    pub fn id(self) -> &'static str {
        match self {
            Role::Viewer => "viewer",
            Role::Commenter => "commenter",
            Role::Editor => "editor",
            Role::Owner => "owner",
        }
    }

    pub fn parse(s: &str) -> Option<Role> {
        Role::ALL.into_iter().find(|r| r.id() == s)
    }

    /// What the collaboration server lets a session with this role do.
    pub fn access(self) -> Access {
        match self {
            Role::Viewer => Access::View,
            Role::Commenter => Access::Comment,
            Role::Editor | Role::Owner => Access::Edit,
        }
    }

    pub fn can_edit(self) -> bool {
        self >= Role::Editor
    }

    pub fn can_manage(self) -> bool {
        self == Role::Owner
    }
}

/// Who a grant is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Subject {
    User(i64),
    Team(i64),
}

/// What a grant is on.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Object {
    Folder(i64),
    File(String),
}

/// A role given to a person or a team on a file or folder (and so on everything inside a folder).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant {
    pub subject: Subject,
    pub object: Object,
    pub role: Role,
}

/// The person asking.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Principal {
    pub user: i64,
    pub teams: Vec<i64>,
    /// Administrators own everything.
    pub admin: bool,
    /// Disabled accounts may do nothing.
    pub disabled: bool,
}

impl Principal {
    fn is(&self, s: Subject) -> bool {
        match s {
            Subject::User(u) => u == self.user,
            Subject::Team(t) => self.teams.contains(&t),
        }
    }
}

/// The role `who` has on the first object of `chain`, where `chain` is that object followed by the
/// folders holding it, innermost first: the highest role any grant to them or their teams gives
/// on any object of the chain. `None`: no access. `grants` may hold grants on other objects.
pub fn effective(who: &Principal, chain: &[Object], grants: &[Grant]) -> Option<Role> {
    if who.disabled || chain.is_empty() {
        return None;
    }
    if who.admin {
        return Some(Role::Owner);
    }
    grants.iter().filter(|g| who.is(g.subject) && chain.contains(&g.object)).map(|g| g.role).max()
}
