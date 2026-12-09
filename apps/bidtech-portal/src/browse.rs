//! What each person sees: the folders and files they may open, where they find them, and the
//! role a file opens with.
//!
//! The top of someone's list holds whatever they may open whose folder they may not: a file shared
//! with them alone shows at their top, a folder shared with them shows there with everything in it.

use crate::db::{Db, FileRow, Folder, Result};
use crate::roles::Role;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    pub folders: Vec<(Folder, Role)>,
    pub files: Vec<(FileRow, Role)>,
}

/// A folder as someone who may open it sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inside {
    pub folder: Folder,
    /// Their role on it.
    pub role: Role,
    /// The folders holding it that they may open, outermost first.
    pub above: Vec<Folder>,
    pub listing: Listing,
}

/// The top of `user`'s list.
pub fn top(db: &Db, user: i64) -> Result<Listing> {
    let mut out = Listing::default();
    for f in db.all_folders()? {
        if f.trashed.is_some() || db.folder_trashed(f.id)? {
            continue;
        }
        let Some(role) = db.folder_role(user, f.id)? else { continue };
        let parent_visible = match f.parent {
            Some(p) => db.folder_role(user, p)?.is_some(),
            None => false,
        };
        if !parent_visible {
            out.folders.push((f, role));
        }
    }
    for f in db.all_files()? {
        let Some(role) = db.file_role(user, &f.id)? else { continue };
        let folder_visible = match f.folder {
            Some(d) => db.folder_role(user, d)?.is_some(),
            None => false,
        };
        if !folder_visible {
            out.files.push((f, role));
        }
    }
    Ok(out)
}

/// Folder `id` as `user` sees it. None: they may not open it, or it is in the trash.
pub fn inside(db: &Db, user: i64, id: i64) -> Result<Option<Inside>> {
    let Some(folder) = db.folder(id)? else { return Ok(None) };
    if db.folder_trashed(id)? {
        return Ok(None);
    }
    let Some(role) = db.folder_role(user, id)? else { return Ok(None) };
    // Everything inside a folder you may open is yours to open too (roles reach down).
    let mut out = Listing::default();
    for f in db.folders_in(Some(id))? {
        if f.trashed.is_none()
            && let Some(r) = db.folder_role(user, f.id)?
        {
            out.folders.push((f, r));
        }
    }
    for f in db.files_in(Some(id))? {
        if let Some(r) = db.file_role(user, &f.id)? {
            out.files.push((f, r));
        }
    }
    let mut above = Vec::new();
    let mut next = folder.parent;
    while let Some(p) = next {
        if above.len() > 1000 || db.folder_role(user, p)?.is_none() {
            break;
        }
        let Some(f) = db.folder(p)? else { break };
        next = f.parent;
        above.push(f);
    }
    above.reverse();
    Ok(Some(Inside { folder, role, above, listing: out }))
}

/// Files `user` opened through a share link and has no role of their own on.
pub fn shared_by_link(db: &Db, user: i64) -> Result<Vec<(FileRow, Role)>> {
    let mut out = Vec::new();
    for id in db.visited_files(user)? {
        if db.file_role(user, &id)?.is_some() || db.file_trashed(&id)? {
            continue;
        }
        if let (Some(f), Some((_, role))) = (db.file(&id)?, db.visited_link(user, &id)?) {
            out.push((f, role));
        }
    }
    out.sort_by_key(|(f, _)| f.name.to_lowercase());
    Ok(out)
}

/// The role `user` opens file `id` with, and the share link it comes from when that gives more
/// than their own role. None: they may not open it.
pub fn open_role(db: &Db, user: i64, id: &str) -> Result<Option<(Role, Option<i64>)>> {
    if db.file_trashed(id)? {
        return Ok(None);
    }
    let own = db.file_role(user, id)?;
    let link = db.visited_link(user, id)?;
    Ok(match (own, link) {
        (Some(o), Some((l, lr))) if lr > o => Some((lr, Some(l))),
        (Some(o), _) => Some((o, None)),
        (None, Some((l, lr))) => Some((lr, Some(l))),
        (None, None) => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roles::{Object, Subject};

    struct World {
        db: Db,
        ada: i64,
        bo: i64,
    }

    /// Ada owns /Brand (with /Brand/Logos inside) and a loose file; Bo may view /Brand/Logos only.
    fn world() -> (World, i64, i64, String, String) {
        let db = Db::memory().unwrap();
        let ada = db.create_user("ada@x.id", "Ada", false).unwrap();
        let bo = db.create_user("bo@x.id", "Bo", false).unwrap();
        let brand = db.create_folder(None, "Brand", ada).unwrap();
        let logos = db.create_folder(Some(brand), "Logos", ada).unwrap();
        db.set_grant(Subject::User(ada), &Object::Folder(brand), Some(Role::Owner)).unwrap();
        db.set_grant(Subject::User(bo), &Object::Folder(logos), Some(Role::Viewer)).unwrap();
        db.add_file("f-logo", Some(logos), "Logo", ada).unwrap();
        db.add_file("f-loose", None, "Loose", ada).unwrap();
        db.set_grant(Subject::User(ada), &Object::File("f-loose".into()), Some(Role::Owner)).unwrap();
        (World { db, ada, bo }, brand, logos, "f-logo".into(), "f-loose".into())
    }

    fn names(l: &Listing) -> (Vec<&str>, Vec<&str>) {
        (l.folders.iter().map(|(f, _)| f.name.as_str()).collect(), l.files.iter().map(|(f, _)| f.name.as_str()).collect())
    }

    #[test]
    fn each_person_s_top_holds_what_they_may_open_whose_folder_they_may_not() {
        let (w, _, _, _, _) = world();
        assert_eq!(names(&top(&w.db, w.ada).unwrap()), (vec!["Brand"], vec!["Loose"]));
        // Bo sees Logos at the top: Bo may not open Brand.
        assert_eq!(names(&top(&w.db, w.bo).unwrap()), (vec!["Logos"], vec![]));
    }

    #[test]
    fn inside_a_folder_shows_only_the_folders_above_you_may_open() {
        let (w, brand, logos, _, _) = world();
        let i = inside(&w.db, w.bo, logos).unwrap().unwrap();
        assert_eq!((i.role, i.above.len(), names(&i.listing)), (Role::Viewer, 0, (vec![], vec!["Logo"])));
        let above = inside(&w.db, w.ada, logos).unwrap().unwrap().above;
        assert_eq!(above.iter().map(|f| f.id).collect::<Vec<_>>(), vec![brand]);
        assert!(inside(&w.db, w.bo, brand).unwrap().is_none(), "Bo can't open Brand");
    }

    #[test]
    fn trash_hides_a_folder_and_everything_in_it() {
        let (w, brand, logos, logo, _) = world();
        w.db.set_folder_trashed(brand, true).unwrap();
        assert!(inside(&w.db, w.bo, logos).unwrap().is_none());
        assert!(top(&w.db, w.bo).unwrap().folders.is_empty());
        assert!(open_role(&w.db, w.bo, &logo).unwrap().is_none());
        assert_eq!(names(&top(&w.db, w.ada).unwrap()), (vec![], vec!["Loose"]));
    }

    #[test]
    fn a_share_link_opens_with_its_role_only_while_it_works_and_never_lowers_yours() {
        let (w, _, _, logo, loose) = world();
        assert!(open_role(&w.db, w.bo, &loose).unwrap().is_none());
        let token = w.db.create_share_link(&loose, Role::Editor, w.ada).unwrap();
        let link = w.db.share_link(&token).unwrap().unwrap();
        w.db.visit_share_link(w.bo, link.id).unwrap();
        assert_eq!(open_role(&w.db, w.bo, &loose).unwrap(), Some((Role::Editor, Some(link.id))));
        assert_eq!(shared_by_link(&w.db, w.bo).unwrap().len(), 1);
        // A viewer link to a file Ada owns leaves Ada an owner.
        let view = w.db.create_share_link(&loose, Role::Viewer, w.ada).unwrap();
        w.db.visit_share_link(w.ada, w.db.share_link(&view).unwrap().unwrap().id).unwrap();
        assert_eq!(open_role(&w.db, w.ada, &loose).unwrap(), Some((Role::Owner, None)));
        // A link above Bo's own role on a file wins; revoked, it is gone.
        let edit_logo = w.db.create_share_link(&logo, Role::Editor, w.ada).unwrap();
        let l2 = w.db.share_link(&edit_logo).unwrap().unwrap();
        w.db.visit_share_link(w.bo, l2.id).unwrap();
        assert_eq!(open_role(&w.db, w.bo, &logo).unwrap(), Some((Role::Editor, Some(l2.id))));
        w.db.revoke_share_link(l2.id).unwrap();
        assert_eq!(open_role(&w.db, w.bo, &logo).unwrap(), Some((Role::Viewer, None)));
        w.db.revoke_share_link(link.id).unwrap();
        assert!(open_role(&w.db, w.bo, &loose).unwrap().is_none());
        assert!(shared_by_link(&w.db, w.bo).unwrap().is_empty());
    }
}
