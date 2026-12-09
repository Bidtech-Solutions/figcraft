//! The home page's cards and the editor's own uploads: a new board is a board, and a document made
//! or opened in the editor becomes a portal file where its page says, for those who may add there.

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use bidtech_portal::roles::{Object, Role, Subject};
use figcraft_collab::Document;
use figcraft_engine::doc::FileKind;

use crate::util::{join, live, pump};
use crate::web::{SITE, Web, link_here, location, meta, text, web};

/// Post `bytes` to `/api/files` as the editor's page does (`token`: its CSRF token, if any).
async fn upload(w: &Web, cookie: &str, token: Option<&str>, query: &str, bytes: Vec<u8>) -> axum::response::Response {
    let mut r = Request::post(format!("/api/files?{query}"))
        .header(header::COOKIE, cookie)
        .header(header::ORIGIN, SITE)
        .header(header::CONTENT_TYPE, "application/octet-stream");
    if let Some(t) = token {
        r = r.header("x-csrf-token", t);
    }
    w.send(r.body(Body::from(bytes)).unwrap()).await
}

fn figcraft_file(name: &str) -> Vec<u8> {
    figcraft_format::save_bytes(&Document::new(name), None).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_document_made_in_the_editor_becomes_a_file_beside_the_one_open() {
    let w = web();
    let (ada, csrf) = w.sign_in("ada@example.com").await;
    let r = w.post("/folders", Some(&ada), &[("csrf", &csrf), ("name", "Work")]).await;
    let folder = location(&r).trim_start_matches("/folder/").to_string();
    let r = w.post("/files", Some(&ada), &[("csrf", &csrf), ("folder", &folder)]).await;
    let page = text(w.get(&location(&r), Some(&ada)).await).await;
    // The page says where its new documents go, with the token to send them.
    assert_eq!(meta(&page, "bidtech-folder").as_deref(), Some(folder.as_str()));
    let token = meta(&page, "bidtech-csrf").unwrap();

    let before = w.f.db.all_files().unwrap().len();
    let refused = upload(&w, &ada, None, &format!("name=Sketch.figcraft&folder={folder}"), figcraft_file("Sketch")).await;
    assert_eq!(refused.status(), StatusCode::FORBIDDEN, "no token, no file");
    assert_eq!(w.f.db.all_files().unwrap().len(), before);

    let r = upload(&w, &ada, Some(&token), &format!("name=Sketch.figcraft&folder={folder}"), figcraft_file("Sketch")).await;
    assert_eq!(r.status(), StatusCode::CREATED);
    let made: serde_json::Value = serde_json::from_str(&text(r).await).unwrap();
    let id = made["id"].as_str().unwrap().to_string();
    let row = w.f.db.file(&id).unwrap().unwrap();
    assert_eq!((row.name.as_str(), row.folder.map(|f| f.to_string())), ("Sketch", Some(folder.clone())));
    assert!(text(w.get(&format!("/folder/{folder}"), Some(&ada)).await).await.contains("Sketch"));
    let opened = w.get(made["url"].as_str().unwrap(), Some(&ada)).await;
    assert_eq!(opened.status(), StatusCode::OK, "it opens in the editor");

    // Bo may only view the folder: his page sends new documents to his own top level, and adding to
    // the folder is refused.
    let folder_id: i64 = folder.parse().unwrap();
    w.f.db.set_grant(Subject::User(w.f.viewer), &Object::Folder(folder_id), Some(Role::Viewer)).unwrap();
    let (bo, _) = w.sign_in("bo@example.com").await;
    let page = text(w.get(&format!("/app/?file={id}"), Some(&bo)).await).await;
    assert_eq!(meta(&page, "bidtech-folder").as_deref(), Some(""));
    let bo_token = meta(&page, "bidtech-csrf").unwrap();
    let r = upload(&w, &bo, Some(&bo_token), &format!("name=Mine&folder={folder}"), figcraft_file("Mine")).await;
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    let r = upload(&w, &bo, Some(&bo_token), "name=Mine", figcraft_file("Mine")).await;
    assert_eq!(r.status(), StatusCode::CREATED, "his own top level takes it");
    // Something that isn't a FigCraft file is refused.
    let r = upload(&w, &bo, Some(&bo_token), "name=Junk", b"not a design".to_vec()).await;
    assert_eq!(r.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_board_is_a_board() {
    let w = web();
    let (ada, csrf) = w.sign_in("ada@example.com").await;
    let r = w.post("/files", Some(&ada), &[("csrf", &csrf), ("kind", "board")]).await;
    let page = text(w.get(&location(&r), Some(&ada)).await).await;
    let mut s = join(&link_here(&w, &meta(&page, "bidtech-join").unwrap()), "Ada");
    pump(&mut [&mut s], "Ada in the board", |s| live(s[0]));
    assert_eq!(s.doc().unwrap().kind, FileKind::Board);
    // And a design file is not.
    let r = w.post("/files", Some(&ada), &[("csrf", &csrf), ("kind", "design")]).await;
    let page = text(w.get(&location(&r), Some(&ada)).await).await;
    let mut d = join(&link_here(&w, &meta(&page, "bidtech-join").unwrap()), "Ada");
    pump(&mut [&mut d], "Ada in the design", |s| live(s[0]));
    assert_ne!(d.doc().unwrap().kind, FileKind::Board);
}
