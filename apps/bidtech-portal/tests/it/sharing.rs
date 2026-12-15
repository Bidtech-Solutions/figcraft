//! Sharing as owners do it from the pages: access for people and teams, share links, moving,
//! the trash and search, and what each change does to files people have open.

use axum::http::StatusCode;
use bidtech_portal::roles::{Object, Role, Subject};
use figcraft_collab::message::Access;
use figcraft_engine::Session;

use crate::util::{join, live, pump};
use crate::web::{SITE, Web, cookie_of, link_here, location, meta, text, web};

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

/// The file's own share link on its page (the address in the field to copy).
fn shown_link(page: &str) -> Option<String> {
    let at = page.find(&format!("value=\"{SITE}/s/"))? + "value=\"".len();
    Some(page[at..].split('"').next()?.trim_start_matches(SITE).to_string())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_s_one_share_link_shows_again_and_its_owner_sets_its_access_or_turns_it_off() {
    let w = web();
    let file = w.f.file.clone();
    let share = format!("/file/{file}/share");
    let (ada, csrf) = w.sign_in("ada@example.com").await;
    let (cy, _) = w.sign_in("cy@example.com").await;

    // One link, shown again every time, off until the owner gives it access.
    let path = shown_link(&text(w.get(&share, Some(&ada)).await).await).expect("the link on the page");
    assert_eq!(shown_link(&text(w.get(&share, Some(&ada)).await).await).as_deref(), Some(path.as_str()));
    assert_eq!(w.get(&path, Some(&cy)).await.status(), StatusCode::NOT_FOUND, "off: it opens nothing");

    // A link never makes anyone an owner.
    let r = w.post(&share, Some(&ada), &[("csrf", &csrf), ("action", "linkrole"), ("role", "owner")]).await;
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
    let r = w.post(&share, Some(&ada), &[("csrf", &csrf), ("action", "linkrole"), ("role", "editor")]).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    let r = w.get(&path, Some(&cy)).await;
    assert_eq!((r.status(), location(&r)), (StatusCode::SEE_OTHER, format!("/app/?file={file}")));
    assert!(text(w.get("/", Some(&cy)).await).await.contains("Poster"), "the file is in Cy's list");
    let mut c = open(&w, &cy, &file, "Cy").await.expect("the link opens the file");
    assert_eq!(access(&c), Access::Edit);

    // Less access: those in it join again with it. The same link still.
    let r = w.post(&share, Some(&ada), &[("csrf", &csrf), ("action", "linkrole"), ("role", "viewer")]).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    gone(&mut c, "Cy disconnected");
    let c = open(&w, &cy, &file, "Cy").await.expect("still through the link");
    assert_eq!(access(&c), Access::View);
    assert_eq!(shown_link(&text(w.get(&share, Some(&ada)).await).await).as_deref(), Some(path.as_str()));

    // Off: nobody gets in through it, until it is on again.
    let mut c = c;
    w.post(&share, Some(&ada), &[("csrf", &csrf), ("action", "linkrole"), ("role", "off")]).await;
    gone(&mut c, "Cy disconnected");
    assert!(open(&w, &cy, &file, "Cy").await.is_none());
    assert_eq!(w.get(&path, Some(&cy)).await.status(), StatusCode::NOT_FOUND);
    w.post(&share, Some(&ada), &[("csrf", &csrf), ("action", "linkrole"), ("role", "commenter")]).await;
    assert_eq!(access(&open(&w, &cy, &file, "Cy").await.expect("on again")), Access::Comment);

    // A link made before the file had its own still works until it is revoked.
    let old = w.f.db.create_share_link(&file, Role::Editor, w.f.owner).unwrap();
    assert_eq!(w.get(&format!("/s/{old}"), Some(&cy)).await.status(), StatusCode::SEE_OTHER);
    let id = w.f.db.share_links_of(&file).unwrap()[0].id.to_string();
    let r = w.post(&share, Some(&ada), &[("csrf", &csrf), ("action", "unlink"), ("link", &id)]).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    assert_eq!(w.get(&format!("/s/{old}"), Some(&cy)).await.status(), StatusCode::NOT_FOUND);
}

#[tokio::test(flavor = "multi_thread")]
async fn someone_without_an_account_opens_the_link_as_a_guest_named_after_a_dish() {
    let w = web();
    let file = w.f.file.clone();
    let share = format!("/file/{file}/share");
    let (ada, csrf) = w.sign_in("ada@example.com").await;
    let path = shown_link(&text(w.get(&share, Some(&ada)).await).await).unwrap();
    // Off: a stranger isn't let in, nor given a guest's cookie.
    let r = w.get(&path, None).await;
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
    assert!(cookie_of(&r).is_none());
    w.post(&share, Some(&ada), &[("csrf", &csrf), ("action", "linkrole"), ("role", "editor")]).await;

    let r = w.get(&path, None).await;
    assert_eq!((r.status(), location(&r)), (StatusCode::SEE_OTHER, format!("/app/?file={file}")));
    let guest = cookie_of(&r).expect("a guest's cookie");
    let page = text(w.get(&format!("/app/?file={file}"), Some(&guest)).await).await;
    let name = meta(&page, "bidtech-user").expect("a name for the guest");
    assert!(figcraft_engine::figcraft_collab::guest::dish(&name).is_some(), "{name}");
    assert!(meta(&page, "bidtech-csrf").is_none() && meta(&page, "bidtech-share").is_none(), "nothing of the portal's own");
    let mut g = join(&link_here(&w, &meta(&page, "bidtech-join").unwrap()), &name);
    pump(&mut [&mut g], "the guest in", |s| live(s[0]));
    assert_eq!(access(&g), Access::Edit);
    // The same guest the next time, with the same name.
    let again = text(w.get(&format!("/app/?file={file}"), Some(&guest)).await).await;
    assert_eq!(meta(&again, "bidtech-user"), Some(name));
    // Another file isn't theirs to open, and the portal's pages ask them to sign in.
    assert!(location(&w.get("/app/?file=elsewhere", Some(&guest)).await).starts_with("/login"));
    assert!(location(&w.get("/", Some(&guest)).await).starts_with("/login"));

    // Turned off: the guest is out.
    w.post(&share, Some(&ada), &[("csrf", &csrf), ("action", "linkrole"), ("role", "off")]).await;
    gone(&mut g, "the guest disconnected");
    assert!(location(&w.get(&format!("/app/?file={file}"), Some(&guest)).await).starts_with("/login"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_s_prototype_link_shows_it_to_anyone_and_only_editors_see_it() {
    let w = web();
    let file = w.f.file.clone();
    let page = figcraft_engine::doc::Document::new("Poster").pages[0].0;
    let dialog = format!("/file/{file}/share?embed=1&page={page}&pageName=Landing%20page");
    let (ada, _) = w.sign_in("ada@example.com").await;
    let (bo, _) = w.sign_in("bo@example.com").await;
    assert_eq!(w.get(&dialog, Some(&bo)).await.status(), StatusCode::NOT_FOUND, "a viewer doesn't share");

    let shown = text(w.get(&dialog, Some(&ada)).await).await;
    let at = shown.find(&format!("value=\"{SITE}/")).map(|i| i + "value=\"".len()).expect("links on the page");
    let links: Vec<String> = shown[at..].split("value=\"").filter_map(|v| v.split('"').next()).map(str::to_string).collect();
    let proto = links.iter().find(|l| l.ends_with("/poster/landing-page")).expect("the page's prototype link").trim_start_matches(SITE).to_string();
    let code = proto.split('/').nth(1).unwrap().to_string();
    assert!(code.len() == 8 && code.chars().all(|c| c.is_ascii_hexdigit()), "{code}");
    // One link per page: the same again.
    assert!(text(w.get(&dialog, Some(&ada)).await).await.contains(&proto));
    // An editor sees it too.
    w.f.db.set_grant(Subject::User(w.f.viewer), &Object::File(file.clone()), Some(Role::Editor)).unwrap();
    assert!(text(w.get(&dialog, Some(&bo)).await).await.contains(&proto));

    // Nobody signs in to watch it, and it never loads the editor: until its page is built it
    // says it is being prepared and loads again by itself.
    let html = text(w.get(&proto, None).await).await;
    assert!(!html.contains("<base href=\"/app/\">"), "{html}");
    assert!(html.contains("http-equiv=\"refresh\"") || html.contains("<section") || html.contains("no screens"), "{html}");
    let r = w.get(&format!("/p/{code}/file"), None).await;
    assert_eq!(r.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap();
    let (doc, _) = figcraft_format::load_bytes(&bytes).expect("a FigCraft file");
    assert_eq!(doc.current_page.map(|p| p.0), Some(page));
    // The code alone, or cut after the file's name, leads to the whole address, its query kept.
    for short in [format!("/{code}"), format!("/{code}/old-name")] {
        let r = w.get(&format!("{short}?view=device"), None).await;
        assert!(r.status().is_redirection(), "{short}: {}", r.status());
        assert_eq!(r.headers()[axum::http::header::LOCATION], format!("{proto}?view=device").as_str());
    }
    assert_eq!(w.get("/0000000a", None).await.status(), StatusCode::NOT_FOUND);
    // A code that names nothing, or a file in the trash, shows nothing.
    assert_eq!(w.get("/0000000a/x/y", None).await.status(), StatusCode::NOT_FOUND);
    w.f.db.set_file_trashed(&file, true).unwrap();
    assert_eq!(w.get(&proto, None).await.status(), StatusCode::NOT_FOUND);
}

/// The prototype page at `proto` once `ready` holds for it, waiting for the builder.
async fn page_when(w: &Web, proto: &str, what: &str, ready: impl Fn(&str) -> bool) -> String {
    for _ in 0..80 {
        let html = text(w.get(proto, None).await).await;
        if ready(&html) {
            return html;
        }
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }
    panic!("timed out waiting for {what}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_prototype_link_is_built_as_html_while_people_design_and_says_what_it_does_not_play() {
    let w = web();
    let file = w.f.file.clone();
    let page = figcraft_engine::doc::Document::new("Poster").pages[0].0;
    let (ada, _) = w.sign_in("ada@example.com").await;
    let mut s = open(&w, &ada, &file, "Ada").await.expect("the owner's editor");
    let id = |v: serde_json::Value| v["id"].as_u64().unwrap();
    let home = id(s.execute("frame.create", &serde_json::json!({"x": 0, "y": 0, "width": 200, "height": 300, "name": "Home"})).unwrap());
    let next = id(s.execute("frame.create", &serde_json::json!({"x": 300, "y": 0, "width": 200, "height": 300, "name": "Next"})).unwrap());
    s.execute("proto.interaction.add", &serde_json::json!({"id": home, "action": {"type": "navigate", "dest": next}})).unwrap();
    pump(&mut [&mut s], "the frames sent", |s| live(s[0]));

    let dialog = format!("/file/{file}/share?embed=1&page={page}&pageName=Landing%20page");
    let shown = text(w.get(&dialog, Some(&ada)).await).await;
    let at = shown.find(&format!("value=\"{SITE}/")).map(|i| i + "value=\"".len()).expect("links on the page");
    let proto = shown[at..].split("value=\"").filter_map(|v| v.split('"').next()).find(|l| l.ends_with("/poster/landing-page")).unwrap();
    let proto = format!("{}?view=fit", proto.trim_start_matches(SITE));
    let code = proto.split('/').nth(1).unwrap().to_string();

    // Nobody signs in: the page is HTML once built, its pictures from the portal for good.
    let built = page_when(&w, &proto, "the HTML page", |h| h.contains("<section id=\"s0\"")).await;
    assert!(!built.contains("<base href=\"/app/\">"), "not the editor");
    // The bare link, the fill view, is a web page as wide as the window; the device view draws a
    // device round the screen, and a device the link names is built once someone opens it.
    let bare = proto.trim_end_matches("?view=fit").to_string();
    page_when(&w, &bare, "the fill page", |h| h.contains("<body class=\"fill\">")).await;
    page_when(&w, &format!("{bare}?view=device"), "the device page", |h| h.contains("<div class=\"dv\"")).await;
    let ipad = format!("{bare}?view=device&device=iPad%20mini");
    page_when(&w, &ipad, "the iPad page", |h| h.contains("<div class=\"dv\"") && h.contains("<section id=\"s0\"")).await;
    let src = built.split("src=\"").nth(1).and_then(|s| s.split('"').next()).unwrap().to_string();
    assert!(src.starts_with(&format!("/p/{code}/a/")), "{src}");
    let r = w.get(&src, None).await;
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(r.headers()["content-type"], "image/png");
    assert!(r.headers()["cache-control"].to_str().unwrap().contains("immutable"));
    assert_eq!(w.get(&format!("/p/{code}/a/../../x.png"), None).await.status(), StatusCode::NOT_FOUND);

    // An edit builds it again, drawing the screen that changed.
    s.execute("shape.rectangle", &serde_json::json!({"x": 10, "y": 10, "width": 50, "height": 50, "parent": next})).unwrap();
    pump(&mut [&mut s], "the edit sent", |s| live(s[0]));
    let again = page_when(&w, &proto, "the page built again", |h| h.contains("<section id=\"s0\"") && h != built).await;
    let picture = |html: &str, screen: usize| {
        let at = html.find(&format!("<section id=\"s{screen}\"")).unwrap();
        html[at..].split("src=\"").nth(1).and_then(|s| s.split('"').next()).unwrap().to_string()
    };
    assert_eq!(picture(&again, 0), picture(&built, 0), "the screen that didn't change keeps its picture");
    assert_ne!(picture(&again, 1), picture(&built, 1), "the one that changed is drawn again");

    // Something the HTML page can't play yet: the page says so, and still plays the rest.
    let bad = id(s.execute("shape.rectangle", &serde_json::json!({"x": 10, "y": 200, "width": 20, "height": 20, "parent": home})).unwrap());
    s.execute("proto.interaction.add", &serde_json::json!({"id": bad, "action": {"type": "openUrl", "url": "javascript:alert(1)"}})).unwrap();
    pump(&mut [&mut s], "the link sent", |s| live(s[0]));
    let noted = page_when(&w, &proto, "the note", |h| h.contains("class=\"lo\"")).await;
    assert!(noted.contains("<section id=\"s0\"") && !noted.contains("<base href=\"/app/\">"), "{noted}");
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
