//! Who the hub lets in, with what rights, and what it refuses (docs/bidtech/rencana-hosting.md,
//! "Izin").

use std::net::IpAddr;

use bidtech_portal::db::TicketKind;
use bidtech_portal::hub::{PortalBackend, reconcile};
use bidtech_portal::roles::{Object, Role, Subject};
use figcraft_collab::message::{self, Access, Admin, AdminReply, ClientMsg, Manage, OpenHosting, PROTOCOL, Resolve, ResolveTeam, ServerMsg};
use figcraft_collab::{Client, NodeId, VIEW_ONLY};
use figcraft_collab_net::hub::Backend;
use serde_json::json;

use crate::util::{Fixture, Raw, failed, join, live, pump};

fn id_of(v: &serde_json::Value) -> NodeId {
    NodeId(v["id"].as_u64().unwrap())
}

#[test]
fn a_join_without_a_valid_ticket_is_refused() {
    let f = Fixture::new();
    // Made up, and a ticket for someone with no access to the file.
    let made_up = f.link(&f.file, "notaticketnotaticketnotaticket");
    let stranger = f.link(&f.file, &f.ticket(f.stranger));
    let mut a = join(&made_up, "Someone");
    let mut b = join(&stranger, "Cy");
    pump(&mut [&mut a, &mut b], "both refused", |s| s.iter().all(|x| failed(x).is_some()));
    assert!(failed(&a).unwrap().contains("isn't valid"), "{:?}", failed(&a));
    assert!(failed(&b).unwrap().contains("don't have access"), "{:?}", failed(&b));
}

#[test]
fn a_ticket_opens_only_its_own_file() {
    let f = Fixture::new();
    let other = f.hub.client.publish("Other", figcraft_collab::Replica::new(figcraft_collab::Document::new("Other")).snapshot().unwrap()).unwrap();
    f.db.add_file(&other, None, "Other", f.owner).unwrap();
    f.db.set_grant(Subject::User(f.owner), &Object::File(other.clone()), Some(Role::Owner)).unwrap();
    // Ada's ticket for the poster, presented for the other file.
    let mut raw = Raw::connect(f.addr());
    raw.send(&Client::hello(&other, &f.ticket(f.owner), "Ada", ""));
    assert!(raw.refusal().contains("isn't valid"));
}

#[test]
fn owners_edit_viewers_only_look_even_when_they_skip_the_app() {
    let f = Fixture::new();
    let mut a = join(&f.link(&f.file, &f.ticket(f.owner)), "Ada");
    let bo_ticket = f.ticket(f.viewer);
    let mut b = join(&f.link(&f.file, &bo_ticket), "Bo");
    pump(&mut [&mut a, &mut b], "both in", |s| s.iter().all(|x| live(x)));
    assert_eq!(a.live().info.as_ref().unwrap().access, Access::Edit);
    assert_eq!(b.live().info.as_ref().unwrap().access, Access::View);

    // Ada's edit reaches Bo.
    let rect = id_of(&a.execute("shape.rectangle", &json!({"x": 0, "y": 0, "width": 40, "height": 40})).unwrap());
    pump(&mut [&mut a, &mut b], "Ada's rectangle at Bo", |s| s[1].doc().unwrap().contains(rect));

    // Bo's app refuses Bo's edits.
    assert!(b.execute("node.set", &json!({"ids": [rect.0], "props": {"name": "Bo's"}})).is_err());

    // A client that skips the app's check, with Bo's ticket, is refused by the server.
    let mut raw = Raw::connect(f.addr());
    raw.send(&Client::hello(&f.file, &bo_ticket, "Raw", ""));
    let welcome = loop {
        match raw.next() {
            Some(w @ ServerMsg::Welcome { .. }) => break w,
            Some(_) => {}
            None => panic!("closed before the welcome"),
        }
    };
    let mut client = Client::join(welcome).unwrap();
    assert_eq!(client.access(), Access::View);
    let mut d = client.document().clone();
    d.node_mut(rect).unwrap().name = "Sneaky".into();
    raw.send(&client.edit(&d).unwrap().unwrap());
    loop {
        match raw.next() {
            Some(ServerMsg::Reject { reason, .. }) => {
                assert_eq!(reason, VIEW_ONLY);
                break;
            }
            Some(_) => {}
            None => panic!("closed before the rejection"),
        }
    }
    // Ada's document never changed.
    a.execute("node.set", &json!({"ids": [rect.0], "props": {"name": "Card"}})).unwrap();
    pump(&mut [&mut a, &mut b], "Ada's name at Bo", |s| s[1].doc().unwrap().node(rect).is_some_and(|n| n.name == "Card"));
    assert_eq!(a.doc().unwrap().node(rect).unwrap().name, "Card");
}

#[test]
fn taking_access_away_disconnects_and_keeps_out() {
    let f = Fixture::new();
    let ticket = f.ticket(f.viewer);
    let link = f.link(&f.file, &ticket);
    let mut a = join(&f.link(&f.file, &f.ticket(f.owner)), "Ada");
    let mut b = join(&link, "Bo");
    pump(&mut [&mut a, &mut b], "both in", |s| s.iter().all(|x| live(x)));

    // Nothing changed: nobody is disconnected.
    assert_eq!(reconcile(&f.db, &f.hub.client).unwrap(), 0);

    f.db.set_grant(Subject::User(f.viewer), &Object::File(f.file.clone()), None).unwrap();
    assert_eq!(reconcile(&f.db, &f.hub.client).unwrap(), 1);
    pump(&mut [&mut a, &mut b], "Bo out", |s| !live(s[1]) && live(s[0]));

    // Joining again with the same ticket is refused (reconcile dropped it, so it is unknown now).
    let mut again = join(&link, "Bo");
    pump(&mut [&mut again], "refused", |s| failed(s[0]).is_some());
    assert!(f.db.ticket(&ticket).unwrap().is_none());
}

#[test]
fn more_rights_disconnect_so_the_next_join_gets_them() {
    let f = Fixture::new();
    let ticket = f.ticket(f.viewer);
    let link = f.link(&f.file, &ticket);
    let mut b = join(&link, "Bo");
    pump(&mut [&mut b], "Bo in", |s| live(s[0]));
    f.db.set_grant(Subject::User(f.viewer), &Object::File(f.file.clone()), Some(Role::Editor)).unwrap();
    assert_eq!(reconcile(&f.db, &f.hub.client).unwrap(), 1);
    pump(&mut [&mut b], "Bo out", |s| !live(s[0]));
    let mut again = join(&link, "Bo");
    pump(&mut [&mut again], "Bo back", |s| live(s[0]));
    assert_eq!(again.live().info.as_ref().unwrap().access, Access::Edit);
}

#[test]
fn a_ticket_of_a_signed_out_session_stops_working() {
    let f = Fixture::new();
    let session = f.db.create_session(f.owner, 3600).unwrap();
    let hash = bidtech_portal::secret::hash(&session);
    let ticket = f.db.create_ticket(&f.file, f.owner, None, Some(&hash), TicketKind::Web, 3600).unwrap();
    let mut a = join(&f.link(&f.file, &ticket), "Ada");
    pump(&mut [&mut a], "Ada in", |s| live(s[0]));
    f.db.end_session(&session).unwrap();
    assert_eq!(reconcile(&f.db, &f.hub.client).unwrap(), 1);
    pump(&mut [&mut a], "Ada out", |s| !live(s[0]));
}

#[test]
fn trashing_a_file_disconnects_everyone_in_it() {
    let f = Fixture::new();
    let mut a = join(&f.link(&f.file, &f.ticket(f.owner)), "Ada");
    pump(&mut [&mut a], "Ada in", |s| live(s[0]));
    f.db.set_file_trashed(&f.file, true).unwrap();
    assert_eq!(reconcile(&f.db, &f.hub.client).unwrap(), 1);
    pump(&mut [&mut a], "Ada out", |s| !live(s[0]));
}

fn refused_first(f: &Fixture, first: &ClientMsg) -> String {
    let mut raw = Raw::connect(f.addr());
    raw.send(first);
    raw.refusal()
}

#[test]
fn every_other_way_in_is_refused() {
    let f = Fixture::new();
    let v = message::client_version();
    // Managing with a wrong key.
    assert!(refused_first(&f, &ClientMsg::Manage(Manage { protocol: PROTOCOL, key: "guess".into(), client_version: v.clone() })).contains("portal"));
    // Publishing without a key (the hosting connection).
    let _ = refused_first(
        &f,
        &ClientMsg::OpenHosting(OpenHosting { protocol: PROTOCOL, client_version: v.clone(), file: String::new(), owner: String::new() }),
    );
    // A join code and the team list.
    let _ = refused_first(&f, &ClientMsg::Resolve(Resolve { protocol: PROTOCOL, client_version: v.clone(), code: "ABCD-EFGH".into() }));
    let _ = refused_first(&f, &ClientMsg::ResolveTeam(ResolveTeam { protocol: PROTOCOL, client_version: v, file: f.file.clone() }));
}

#[test]
fn the_portal_manages_files_only_from_this_machine() {
    let f = Fixture::new();
    // The portal's own connection lists files.
    assert!(f.hub.client.files().unwrap().iter().any(|i| i.id == f.file));
    // The same requests from another address are refused, whatever the key.
    let dir = tempfile::tempdir().unwrap();
    let cfg = figcraft_server::config::Config { data: dir.path().to_path_buf(), ..Default::default() };
    let store = figcraft_server::store::Store::open(dir.path(), cfg.store()).unwrap();
    let mut backend = PortalBackend::new(store, f.db.clone(), "k".into(), Default::default());
    let elsewhere: IpAddr = "10.1.2.3".parse().unwrap();
    let here: IpAddr = "127.0.0.1".parse().unwrap();
    assert!(matches!(backend.admin(elsewhere, Admin::Files, &|_| None).reply, AdminReply::Failed { .. }));
    assert!(matches!(backend.admin(here, Admin::Files, &|_| None).reply, AdminReply::Files(_)));
    // Anything but the portal's few requests is refused even from here.
    assert!(matches!(backend.admin(here, Admin::Reports, &|_| None).reply, AdminReply::Failed { .. }));
    assert!(backend.manage("k").is_ok() && backend.manage("other").is_err());
    // The store still makes its own edit and view links when a file is kept: they never let
    // anyone in.
    let snapshot = figcraft_collab::Replica::new(figcraft_collab::Document::new("Kept")).snapshot().unwrap();
    let AdminReply::Published { file, edit, view } = backend.admin(here, Admin::Publish { name: "Kept".into(), snapshot }, &|_| None).reply else {
        panic!("not published")
    };
    assert!(backend.admit(&file.id, &edit.token).is_err());
    assert!(backend.admit(&file.id, &view.token).is_err());
}
