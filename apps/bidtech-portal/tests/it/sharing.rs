//! Sharing as owners do it from the pages: access for people and teams, share links, moving,
//! the trash and search, and what each change does to files people have open.

use axum::http::StatusCode;
use bidtech_portal::roles::{Object, Role, Subject};
use figcraft_collab::message::Access;
use figcraft_engine::Session;

use crate::util::{join, live, pump};
use crate::web::{SITE, Web, link_here, location, meta, text, web};

/// Open `file`'s editor page as `cookie` and join it: the session, live. None: no page for them.
async fn open(w: &Web, cookie: &str, file: &str, name: &str) -> Option<Session> {
    let r = w.get(&format!("/app/?file={file}"), Some(cookie)).await;
    if r.status() != StatusCode::OK {
        return None;
    }
    let html = text(r).await;
    let mut s = join(&link_here(w, &meta(&html, "bidtech-join")?), name);
    pump(&mut [&mut s], &format!("{name} in"), |s| live(s[0]));
    Some(s)
}

fn access(s: &Session) -> Access {
    s.live().info.as_ref().map(|i| i.access).unwrap_or(Access::View)
}

fn gone(s: &mut Session, what: &str) {
    pump(&mut [s], what, |s| !live(s[0]));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_owner_shares_from_the_file_s_page_and_taking_it_back_disconnects() {
    let w = web();
    let file = w.f.file.clone();
    let share = format!("/file/{file}/share");
    let (ada, csrf) = w.sign_in("ada@example.com").await;
    let (bo, bo_csrf) = w.sign_in("bo@example.com").await;
    let (cy, _) = w.sign_in("cy@example.com").await;
    assert!(open(&w, &cy, &file, "Cy").await.is_none(), "Cy has no access yet");

    // Only owners see the page or change anything on it; Bo may only view the file.
    assert_eq!(w.get(&share, Some(&bo)).await.status(), StatusCode::NOT_FOUND);
    let r = w.post(&share, Some(&bo), &[("csrf", &bo_csrf), ("action", "grant"), ("email", "cy@example.com"), ("role", "editor")]).await;
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
    assert_eq!(w.f.db.file_role(w.f.stranger, &file).unwrap(), None);

    assert_eq!(w.get(&share, Some(&ada)).await.status(), StatusCode::OK);
    let r = w.post(&share, Some(&ada), &[("csrf", &csrf), ("action", "grant"), ("email", "cy@example.com"), ("role", "editor")]).await;
    assert_eq!((r.status(), location(&r)), (StatusCode::SEE_OTHER, share.clone()));
    let mut c = open(&w, &cy, &file, "Cy").await.expect("Cy opens the file once it is shared");
    assert_eq!(access(&c), Access::Edit);

    // Nobody changes their own access by accident, and only grants on this page can be changed.
    let me = format!("user:{}", w.f.owner);
    let r = w.post(&share, Some(&ada), &[("csrf", &csrf), ("action", "setrole"), ("subject", &me), ("role", "viewer")]).await;
    assert_eq!(r.status(), StatusCode::BAD_REQUEST);
    assert_eq!(w.f.db.file_role(w.f.owner, &file).unwrap(), Some(Role::Owner));
    let r = w.post(&share, Some(&ada), &[("csrf", &csrf), ("action", "ungrant"), ("subject", "user:9999")]).await;
    assert_eq!(r.status(), StatusCode::NOT_FOUND);

    let them = format!("user:{}", w.f.stranger);
    let r = w.post(&share, Some(&ada), &[("csrf", &csrf), ("action", "ungrant"), ("subject", &them)]).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    gone(&mut c, "Cy disconnected");
    assert!(open(&w, &cy, &file, "Cy").await.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_share_link_gives_its_access_until_it_is_revoked() {
    let w = web();
    let file = w.f.file.clone();
    let share = format!("/file/{file}/share");
    let (ada, csrf) = w.sign_in("ada@example.com").await;
    let (cy, _) = w.sign_in("cy@example.com").await;

    // A link never makes anyone an owner.
    let r = w.post(&share, Some(&ada), &[("csrf", &csrf), ("action", "link"), ("role", "owner")]).await;
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
    let page = text(w.post(&share, Some(&ada), &[("csrf", &csrf), ("action", "link"), ("role", "editor")]).await).await;
    let at = page.find(&format!("{SITE}/s/")).expect("the new link on the page");
    let path = page[at..].split('<').next().unwrap().trim_start_matches(SITE).to_string();
    // Shown once: the page doesn't show it again.
    assert!(!text(w.get(&share, Some(&ada)).await).await.contains(&path));

    let r = w.get(&path, None).await;
    assert_eq!(location(&r), format!("/login?next={path}"), "signing in comes first");
    let r = w.get(&path, Some(&cy)).await;
    assert_eq!((r.status(), location(&r)), (StatusCode::SEE_OTHER, format!("/app/?file={file}")));
    assert!(text(w.get("/", Some(&cy)).await).await.contains("Poster"), "the file is in Cy's list");
    let mut c = open(&w, &cy, &file, "Cy").await.expect("the link opens the file");
    assert_eq!(access(&c), Access::Edit);

    let link = w.f.db.share_links_of(&file).unwrap()[0].id.to_string();
    let r = w.post(&share, Some(&ada), &[("csrf", &csrf), ("action", "unlink"), ("link", &link)]).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    gone(&mut c, "Cy disconnected");
    assert_eq!(w.get(&path, Some(&cy)).await.status(), StatusCode::NOT_FOUND);
    assert!(open(&w, &cy, &file, "Cy").await.is_none());
}

/// Make folder `name` at the top as `cookie`: its id.
async fn folder(w: &Web, cookie: &str, csrf: &str, name: &str, inside: Option<i64>) -> i64 {
    let parent = inside.map(|i| i.to_string()).unwrap_or_default();
    let r = w.post("/folders", Some(cookie), &[("csrf", csrf), ("name", name), ("folder", &parent)]).await;
    location(&r).trim_start_matches("/folder/").parse().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn moving_a_file_changes_who_reaches_it_through_folders() {
    let w = web();
    let file = w.f.file.clone();
    let share = format!("/file/{file}/share");
    let (ada, csrf) = w.sign_in("ada@example.com").await;
    let (cy, _) = w.sign_in("cy@example.com").await;
    let team = folder(&w, &ada, &csrf, "Campaign", None).await;
    let r = w
        .post(&format!("/folder/{team}/share"), Some(&ada), &[("csrf", &csrf), ("action", "grant"), ("email", "cy@example.com"), ("role", "viewer")])
        .await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    assert!(open(&w, &cy, &file, "Cy").await.is_none(), "the file isn't in the folder yet");

    let to = team.to_string();
    let r = w.post(&share, Some(&ada), &[("csrf", &csrf), ("action", "move"), ("folder", &to)]).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    let mut c = open(&w, &cy, &file, "Cy").await.expect("the folder's access reaches the file");
    assert_eq!(access(&c), Access::View);
    let r = w.post(&share, Some(&ada), &[("csrf", &csrf), ("action", "move"), ("folder", "")]).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    gone(&mut c, "Cy disconnected");

    // A folder can't go inside itself.
    let inner = folder(&w, &ada, &csrf, "Drafts", Some(team)).await;
    let r = w.post(&format!("/folder/{team}/share"), Some(&ada), &[("csrf", &csrf), ("action", "move"), ("folder", &inner.to_string())]).await;
    assert_eq!(r.status(), StatusCode::BAD_REQUEST);
    assert_eq!(w.f.db.folder(team).unwrap().unwrap().parent, None);

    // Bo owns the folder, not the file in it; moving the file out leaves Bo its owner.
    w.f.db.set_grant(Subject::User(w.f.viewer), &Object::Folder(team), Some(Role::Owner)).unwrap();
    w.f.db.set_grant(Subject::User(w.f.viewer), &Object::File(file.clone()), None).unwrap();
    w.f.db.move_file(&file, Some(team)).unwrap();
    let (bo, bo_csrf) = w.sign_in("bo@example.com").await;
    let r = w.post(&share, Some(&bo), &[("csrf", &bo_csrf), ("action", "move"), ("folder", "")]).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    assert_eq!(w.f.db.file(&file).unwrap().unwrap().folder, None);
    assert_eq!(w.f.db.file_role(w.f.viewer, &file).unwrap(), Some(Role::Owner));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_trash_hides_restores_and_deletes_for_good() {
    let w = web();
    let file = w.f.file.clone();
    let (ada, csrf) = w.sign_in("ada@example.com").await;
    let (bo, bo_csrf) = w.sign_in("bo@example.com").await;
    let mut b = open(&w, &bo, &file, "Bo").await.unwrap();

    let r = w.post(&format!("/file/{file}/share"), Some(&ada), &[("csrf", &csrf), ("action", "trash")]).await;
    assert_eq!((r.status(), location(&r)), (StatusCode::SEE_OTHER, "/".into()));
    gone(&mut b, "Bo disconnected");
    assert!(open(&w, &bo, &file, "Bo").await.is_none());
    assert!(!text(w.get("/", Some(&ada)).await).await.contains("Poster"), "gone from the list");
    assert!(text(w.get("/trash", Some(&ada)).await).await.contains("Poster"), "in its owner's trash");
    assert!(!text(w.get("/trash", Some(&bo)).await).await.contains("Poster"), "not in a viewer's trash");

    let item = format!("file:{file}");
    let r = w.post("/trash", Some(&bo), &[("csrf", &bo_csrf), ("action", "restore"), ("item", &item)]).await;
    assert_eq!(r.status(), StatusCode::NOT_FOUND, "only its owners restore it");
    let r = w.post("/trash", Some(&ada), &[("csrf", &csrf), ("action", "restore"), ("item", &item)]).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    assert!(open(&w, &bo, &file, "Bo").await.is_some(), "restored, it opens again");

    w.post(&format!("/file/{file}/share"), Some(&ada), &[("csrf", &csrf), ("action", "trash")]).await;
    let r = w.post("/trash", Some(&ada), &[("csrf", &csrf), ("action", "delete"), ("item", &item)]).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    assert!(w.f.db.file(&file).unwrap().is_none());
    assert!(!w.f.hub.client.files().unwrap().iter().any(|f| f.id == file), "deleted from the store too");
}

#[tokio::test(flavor = "multi_thread")]
async fn team_membership_reaches_open_files() {
    let w = web();
    let file = w.f.file.clone();
    w.f.db.set_user_flags(w.f.owner, true, false).unwrap();
    let (ada, csrf) = w.sign_in("ada@example.com").await;
    let (bo, _) = w.sign_in("bo@example.com").await;
    let (cy, _) = w.sign_in("cy@example.com").await;
    for page in ["/admin/teams", "/admin/audit"] {
        assert_eq!(w.get(page, Some(&bo)).await.status(), StatusCode::FORBIDDEN, "{page} is for administrators");
    }

    let r = w.post("/admin/teams", Some(&ada), &[("csrf", &csrf), ("name", "Design")]).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    let team = w.f.db.teams().unwrap()[0].id.to_string();
    let r =
        w.post(&format!("/file/{file}/share"), Some(&ada), &[("csrf", &csrf), ("action", "grant_team"), ("team", &team), ("role", "editor")]).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    assert!(open(&w, &cy, &file, "Cy").await.is_none(), "Cy isn't in the team yet");

    let members = format!("/admin/teams/{team}");
    let r = w.post(&members, Some(&ada), &[("csrf", &csrf), ("action", "add"), ("email", "cy@example.com")]).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    let mut c = open(&w, &cy, &file, "Cy").await.expect("the team's access");
    assert_eq!(access(&c), Access::Edit);
    let cy_id = w.f.stranger.to_string();
    w.post(&members, Some(&ada), &[("csrf", &csrf), ("action", "remove"), ("user", &cy_id)]).await;
    gone(&mut c, "Cy disconnected");

    let log = text(w.get("/admin/audit", Some(&ada)).await).await;
    assert!(log.contains("team member removed") && log.contains("cy@example.com"), "the audit log has it");
}

#[tokio::test(flavor = "multi_thread")]
async fn search_finds_only_what_you_may_open() {
    let w = web();
    let (ada, csrf) = w.sign_in("ada@example.com").await;
    let (bo, _) = w.sign_in("bo@example.com").await;
    w.post("/files", Some(&ada), &[("csrf", &csrf), ("name", "Secret plan")]).await;
    assert!(text(w.get("/search?q=PLAN", Some(&ada)).await).await.contains("Secret plan"));
    let bo_sees = text(w.get("/search?q=plan", Some(&bo)).await).await;
    assert!(!bo_sees.contains("Secret plan"), "Bo has no access to it");
    assert!(text(w.get("/search?q=post", Some(&bo)).await).await.contains("Poster"), "Bo may view Poster");
}

#[tokio::test(flavor = "multi_thread")]
async fn sharing_with_someone_new_invites_them_by_email() {
    let outbox = std::sync::Arc::new(bidtech_portal::mail::Kept::default());
    let w = crate::web::web_with(&[], Some(outbox.clone()));
    let (ada, csrf) = w.sign_in("ada@example.com").await;
    let page = format!("/file/{}/share?embed=1", w.f.file);
    let r = w.post(&page, Some(&ada), &[("csrf", &csrf), ("action", "grant"), ("email", "Dee@Example.com"), ("role", "editor")]).await;
    assert_eq!(r.status(), StatusCode::OK);
    let shown = text(r).await;
    // Still the dialog's page, its forms posting back to it.
    assert!(!shown.contains("class=\"side\"") && shown.contains("?embed=1"));
    // An account waits for them with the access given, and one email went out with the way in.
    let dee = w.f.db.user_by_email("dee@example.com").unwrap().expect("an account for them");
    assert_eq!(w.f.db.file_role(dee.id, &w.f.file).unwrap(), Some(Role::Editor));
    let sent = outbox.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to, "dee@example.com");
    assert!(sent[0].html.contains("Poster") && sent[0].text.contains("/invite/"));
    let link = sent[0].text.split_whitespace().find(|t| t.contains("/invite/")).unwrap();
    let invite = link.trim_start_matches(SITE);
    assert_eq!(w.get(invite, None).await.status(), StatusCode::OK, "the link in the email works");
    // Someone with an account is just given access: no email.
    let r = w.post(&page, Some(&ada), &[("csrf", &csrf), ("action", "grant"), ("email", "cy@example.com"), ("role", "viewer")]).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    assert_eq!(outbox.sent().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn invitations_without_a_mail_server_show_the_link_and_keep_to_the_allowed_domains() {
    let w = crate::web::web_with(&[("PORTAL_INVITE_DOMAINS", "bidtech.co.id")], None);
    let (ada, csrf) = w.sign_in("ada@example.com").await;
    let page = format!("/file/{}/share", w.f.file);
    let r = w.post(&page, Some(&ada), &[("csrf", &csrf), ("action", "grant"), ("email", "eve@elsewhere.example"), ("role", "viewer")]).await;
    assert_eq!(r.status(), StatusCode::BAD_REQUEST, "another domain");
    assert!(w.f.db.user_by_email("eve@elsewhere.example").unwrap().is_none());
    let r = w.post(&page, Some(&ada), &[("csrf", &csrf), ("action", "grant"), ("email", "fay@bidtech.co.id"), ("role", "viewer")]).await;
    assert_eq!(r.status(), StatusCode::OK);
    assert!(text(r).await.contains("/invite/"), "no mail server: the link to pass on");
    assert!(w.f.db.user_by_email("fay@bidtech.co.id").unwrap().is_some());
}
