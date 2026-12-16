//! `proto.wire` links many layers by rules, and `node.find` narrows by screen and depth.

use figcraft_engine::{Session, doc::NodeId};
use serde_json::{Value, json};

fn make(s: &mut Session, p: Value) -> u64 {
    s.execute("node.create", &p).unwrap()["id"].as_u64().unwrap()
}

/// Two screens, each with a sidebar holding "Home" and "Settings" texts.
fn app() -> (Session, [u64; 2], Vec<u64>) {
    let mut s = Session::new();
    let home = make(&mut s, json!({"type": "frame", "name": "Home", "x": 0, "y": 0, "width": 400, "height": 300}));
    let settings = make(&mut s, json!({"type": "frame", "name": "Settings page", "x": 500, "y": 0, "width": 400, "height": 300}));
    let mut items = Vec::new();
    for screen in [home, settings] {
        let side = make(&mut s, json!({"type": "frame", "name": "Sidebar", "parent": screen, "width": 100, "height": 300}));
        for label in ["Home", "Settings"] {
            items.push(make(&mut s, json!({"type": "text", "name": format!("Nav {label}"), "parent": side, "props": {"characters": label}})));
        }
    }
    (s, [home, settings], items)
}

fn links(s: &Session, id: u64) -> usize {
    s.doc().unwrap().node(NodeId(id)).unwrap().interactions.len()
}

#[test]
fn one_rule_links_a_named_layer_on_every_screen_and_wiring_again_replaces() {
    let (mut s, [_, settings], items) = app();
    let rules = json!({"rules": [{"from": {"name": "Nav Settings"}, "to": "settings"}]});
    let r = s.execute("proto.wire", &rules).unwrap();
    assert_eq!(r["total"], 2, "{r}");
    assert!(r["wired"].as_array().unwrap().iter().all(|w| w["to"] == settings));
    assert_eq!(links(&s, items[1]), 1);
    assert_eq!(links(&s, items[0]), 0, "other layers stay unlinked");
    s.execute("proto.wire", &rules).unwrap();
    assert_eq!(links(&s, items[1]), 1, "wiring again doesn't stack");
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(links(&s, items[1]), 1, "each call is one step");
}

#[test]
fn a_dry_run_changes_nothing_and_a_bad_rule_changes_nothing() {
    let (mut s, _, items) = app();
    let r = s.execute("proto.wire", &json!({"dryRun": true, "rules": [{"from": {"text": "home"}, "to": "Home"}]})).unwrap();
    assert_eq!(r["total"], 2);
    assert!(items.iter().all(|i| links(&s, *i) == 0));
    let bad = s.execute("proto.wire", &json!({"rules": [{"from": {"text": "home"}, "to": "Home"}, {"from": {"text": "home"}, "to": "Nowhere"}]}));
    assert!(bad.is_err());
    assert!(items.iter().all(|i| links(&s, *i) == 0));
}

#[test]
fn find_looks_inside_one_screen_by_name_and_to_a_depth() {
    let (mut s, [home, _], items) = app();
    let r = s.execute("node.find", &json!({"screen": "Home", "type": "TEXT"})).unwrap();
    assert_eq!(r["ids"], json!([items[0], items[1]]));
    let shallow = s.execute("node.find", &json!({"screen": home, "depth": 1})).unwrap();
    assert_eq!(shallow["total"], 1, "only the sidebar is a direct child: {shallow}");
}

#[test]
fn a_walk_through_follows_clicks_overlays_and_back_and_reports_what_fails() {
    let (mut s, [home, settings], _) = app();
    let dialog = make(&mut s, json!({"type": "frame", "name": "Dialog", "x": 1000, "y": 0, "width": 200, "height": 100}));
    make(&mut s, json!({"type": "text", "name": "Close", "parent": dialog, "props": {"characters": "Tutup"}}));
    s.execute(
        "proto.wire",
        &json!({"rules": [
            {"from": {"name": "Nav Settings"}, "to": "Settings page"},
            {"from": {"text": "Home", "screen": "Settings page"}, "to": "Dialog", "overlay": true},
            {"from": {"name": "Close"}, "action": {"type": "closeOverlay"}}
        ]}),
    )
    .unwrap();
    let r = s
        .execute(
            "proto.test",
            &json!({"start": "Home", "steps": [
                {"click": "Settings"},
                {"expect": {"screen": "Settings page", "overlay": null}},
                {"click": "Home"},
                {"expect": {"overlay": "Dialog", "text": "Tutup"}},
                {"click": "Tutup"},
                {"back": true},
                {"expect": {"screen": home}},
                {"click": "Home"},
                {"expect": {"screen": settings}}
            ]}),
        )
        .unwrap();
    assert_eq!(r["passed"], 7, "{r}");
    assert_eq!(r["failed"], 2, "Home on Home leads nowhere, so the screen stays: {r}");
    assert!(r["steps"][7]["error"].as_str().unwrap().contains("no click interaction"), "{r}");
    let g = s.execute("proto.graph", &json!({})).unwrap();
    assert!(g["links"].as_array().unwrap().iter().any(|l| l["from"] == settings && l["to"] == dialog && l["action"] == "openOverlay"), "{g}");
}
