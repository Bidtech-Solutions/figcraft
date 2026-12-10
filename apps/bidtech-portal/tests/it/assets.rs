//! The asset library: pictures kept in a folder for its designs, seen by whoever may see the
//! folder and added only by whoever may edit it.

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::Response;
use bidtech_portal::roles::{Object, Role, Subject};

use crate::web::{SITE, Web, location, text, web};

/// A plain PNG of `w` × `h` pixels.
fn png(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbImage::from_pixel(w, h, image::Rgb([200, 40, 40]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

async fn upload(w: &Web, cookie: &str, csrf: &str, folder: &str, name: &str, bytes: &[u8]) -> Response {
    let boundary = "AsSeTboundary";
    let mut body = Vec::new();
    for (k, v) in [("csrf", csrf), ("folder", folder)] {
        body.extend(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").as_bytes());
    }
    body.extend(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend(bytes);
    body.extend(format!("\r\n--{boundary}--\r\n").as_bytes());
    let r = Request::post("/assets")
        .header(header::CONTENT_TYPE, format!("multipart/form-data; boundary={boundary}"))
        .header(header::ORIGIN, SITE)
        .header(header::COOKIE, cookie)
        .body(Body::from(body))
        .unwrap();
    w.send(r).await
}

#[tokio::test(flavor = "multi_thread")]
async fn editors_add_pictures_viewers_see_them_and_others_find_nothing() {
    let w = web();
    let (ada, csrf) = w.sign_in("ada@example.com").await;
    let (bo, bo_csrf) = w.sign_in("bo@example.com").await;
    let (cy, _) = w.sign_in("cy@example.com").await;
    let r = w.post("/folders", Some(&ada), &[("csrf", &csrf), ("name", "Brand")]).await;
    let folder = location(&r).trim_start_matches("/folder/").to_string();
    let id: i64 = folder.parse().unwrap();
    w.f.db.set_grant(Subject::User(w.f.viewer), &Object::Folder(id), Some(Role::Viewer)).unwrap();

    // A picture wider than the limit is kept smaller, with its shape.
    let r = upload(&w, &ada, &csrf, &folder, "Hero.png", &png(6000, 1500)).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER, "{}", text(r).await);
    let kept = w.f.db.assets_in(Some(id), w.f.owner).unwrap();
    assert_eq!(kept.len(), 1);
    let hero = &kept[0];
    assert!(hero.width < 6000 && hero.width >= hero.height * 3, "{}×{}", hero.width, hero.height);
    let got = w.get(&format!("/asset/{}", hero.id), Some(&ada)).await;
    assert_eq!(got.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(got.into_body(), usize::MAX).await.unwrap();
    assert_eq!(i64::from(image::load_from_memory(&bytes).unwrap().width()), hero.width);

    // Something that isn't a picture is refused and not kept.
    let r = upload(&w, &ada, &csrf, &folder, "notes.txt", b"just words").await;
    assert_eq!(r.status(), StatusCode::BAD_REQUEST);

    // Bo may view the folder: he sees the picture and its page, but can't add or delete.
    assert_eq!(w.get(&format!("/asset/{}", hero.id), Some(&bo)).await.status(), StatusCode::OK);
    assert!(text(w.get(&format!("/assets?folder={folder}"), Some(&bo)).await).await.contains("Hero"));
    let r = upload(&w, &bo, &bo_csrf, &folder, "Mine.png", &png(10, 10)).await;
    assert_ne!(r.status(), StatusCode::SEE_OTHER);
    let r = w.post(&format!("/asset/{}", hero.id), Some(&bo), &[("csrf", &bo_csrf), ("action", "delete")]).await;
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    assert_eq!(w.f.db.assets_in(Some(id), w.f.owner).unwrap().len(), 1);

    // Cy has no access: the picture and the folder's assets don't exist for him.
    assert_eq!(w.get(&format!("/asset/{}", hero.id), Some(&cy)).await.status(), StatusCode::NOT_FOUND);
    assert_eq!(w.get(&format!("/assets?folder={folder}"), Some(&cy)).await.status(), StatusCode::NOT_FOUND);

    // Deleting the folder for good takes its pictures with it.
    w.f.db.set_folder_trashed(id, true).unwrap();
    let r = w.post("/trash", Some(&ada), &[("csrf", &csrf), ("action", "delete"), ("item", &format!("folder:{folder}"))]).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER, "{}", text(r).await);
    assert!(w.f.db.asset(&hero.id).unwrap().is_none());
    assert_eq!(w.get(&format!("/asset/{}", hero.id), Some(&ada)).await.status(), StatusCode::NOT_FOUND);
}

#[tokio::test(flavor = "multi_thread")]
async fn editors_download_the_file_as_it_is_now_and_viewers_cannot() {
    let w = web();
    let (ada, _) = w.sign_in("ada@example.com").await;
    let (bo, _) = w.sign_in("bo@example.com").await;
    let (cy, _) = w.sign_in("cy@example.com").await;
    let r = w.get(&format!("/file/{}/download", w.f.file), Some(&ada)).await;
    assert_eq!(r.status(), StatusCode::OK);
    assert!(r.headers()[header::CONTENT_DISPOSITION].to_str().unwrap().contains("Poster.figcraft"));
    let bytes = axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap();
    let (doc, _) = figcraft_format::load_bytes(&bytes).unwrap();
    assert!(!doc.pages.is_empty(), "the download opens as a design");
    assert_eq!(w.get(&format!("/file/{}/download", w.f.file), Some(&bo)).await.status(), StatusCode::FORBIDDEN);
    assert_eq!(w.get(&format!("/file/{}/download", w.f.file), Some(&cy)).await.status(), StatusCode::NOT_FOUND);
}

/// A font file to add: the first built-in face (the tests are built with CRAFT_FONTS_DIR).
fn a_font() -> Vec<u8> {
    figcraft_text::CRAFT_FONTS.first().expect("build the tests with CRAFT_FONTS_DIR (packaging/bidtech/dev/cargo.sh)").bytes.to_vec()
}

async fn add_font(w: &Web, cookie: &str, csrf: &str, licence: bool, bytes: &[u8]) -> Response {
    let boundary = "FoNtboundary";
    let mut body = Vec::new();
    let mut fields = vec![("csrf", csrf)];
    if licence {
        fields.push(("licence", "1"));
    }
    for (k, v) in fields {
        body.extend(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").as_bytes());
    }
    body.extend(
        format!("--{boundary}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"Brand.ttf\"\r\nContent-Type: font/ttf\r\n\r\n")
            .as_bytes(),
    );
    body.extend(bytes);
    body.extend(format!("\r\n--{boundary}--\r\n").as_bytes());
    let r = Request::post("/admin/fonts")
        .header(header::CONTENT_TYPE, format!("multipart/form-data; boundary={boundary}"))
        .header(header::ORIGIN, SITE)
        .header(header::COOKIE, cookie)
        .body(Body::from(body))
        .unwrap();
    w.send(r).await
}

#[tokio::test(flavor = "multi_thread")]
async fn administrators_add_fonts_and_every_editor_page_names_them() {
    let w = web();
    w.f.db.set_user_flags(w.f.owner, true, false).unwrap();
    let (ada, csrf) = w.sign_in("ada@example.com").await;
    let (bo, bo_csrf) = w.sign_in("bo@example.com").await;
    let font = a_font();

    // Only administrators, only with the licence confirmed, only font files.
    assert_eq!(add_font(&w, &bo, &bo_csrf, true, &font).await.status(), StatusCode::FORBIDDEN);
    assert_eq!(add_font(&w, &ada, &csrf, false, &font).await.status(), StatusCode::BAD_REQUEST);
    assert_eq!(add_font(&w, &ada, &csrf, true, b"not a font").await.status(), StatusCode::BAD_REQUEST);
    assert!(w.f.db.fonts().unwrap().is_empty());
    let r = add_font(&w, &ada, &csrf, true, &font).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER, "{}", text(r).await);
    assert_eq!(add_font(&w, &ada, &csrf, true, &font).await.status(), StatusCode::BAD_REQUEST, "the same file once");
    let fonts = w.f.db.fonts().unwrap();
    assert_eq!(fonts.len(), 1);
    assert!(!fonts[0].family.is_empty());

    // Bo's editor page names it, and he can fetch it; signed out, nobody can.
    let page = text(w.get(&format!("/app/?file={}", w.f.file), Some(&bo)).await).await;
    let path = format!("/fonts/{}", fonts[0].id);
    assert!(crate::web::meta(&page, "bidtech-fonts").is_some_and(|m| m.split_whitespace().any(|p| p == path)), "{page}");
    let got = w.get(&path, Some(&bo)).await;
    assert_eq!(got.status(), StatusCode::OK);
    assert_eq!(axum::body::to_bytes(got.into_body(), usize::MAX).await.unwrap().to_vec(), font);
    assert_ne!(w.get(&path, None).await.status(), StatusCode::OK);

    // Deleting it takes it off the pages.
    let r = w.post(&format!("/admin/font/{}", fonts[0].id), Some(&ada), &[("csrf", &csrf), ("action", "delete")]).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    assert_eq!(w.get(&path, Some(&bo)).await.status(), StatusCode::NOT_FOUND);
}
