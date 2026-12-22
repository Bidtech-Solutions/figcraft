//! `mockup.place`: a device drawn as a component on the design system page, an instance of it
//! beside the screen with the screen on it, in one undo step.

use figcraft_doc::{NodeId, NodeKind};
use serde_json::{Value, json};

use crate::Session;
use crate::params::id_of;

fn ex(s: &mut Session, cmd: &str, p: Value) -> Value {
    s.execute(cmd, &p).unwrap_or_else(|e| panic!("{cmd}: {e}"))
}

fn id(v: &Value) -> NodeId {
    id_of(v).unwrap_or_else(|| panic!("no id in {v}"))
}

/// Every text under `root`.
fn texts(s: &Session, root: NodeId) -> Vec<String> {
    let doc = s.doc().unwrap();
    doc.subtree(root)
        .into_iter()
        .filter_map(|n| match &doc.node(n)?.kind {
            NodeKind::Text(t) => Some(t.characters.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_screen_goes_on_a_phone_beside_it_and_the_phone_is_reused() {
    let mut s = Session::new();
    let home =
        id(&ex(&mut s, "node.create", json!({"type": "frame", "name": "Beranda", "width": 402, "height": 874, "props": {"fill": "#FFFFFF"}}))["id"]);
    ex(&mut s, "node.create", json!({"type": "rectangle", "parent": home.0, "width": 200, "height": 80, "props": {"fill": "#0F766E"}}));
    let page = s.page().unwrap();

    let placed = ex(&mut s, "mockup.place", json!({"device": "iphone", "screen": home.0}));
    assert_eq!(placed["content"], "picture", "{placed}");
    let (mockup, main, slot) = (id(&placed["id"]), id(&placed["component"]), id(&placed["slot"]));
    let doc = s.doc().unwrap();
    assert!(matches!(doc.get(mockup).unwrap().kind, NodeKind::Instance { .. }));
    assert_eq!(doc.page_of(mockup), Some(page), "the mockup is on the screen's page");
    assert_ne!(doc.page_of(main), Some(page), "its component is on the design system page");
    let (screen, device) = (doc.world_bounds(home).unwrap(), doc.world_bounds(mockup).unwrap());
    assert!(device.x0 > screen.x1, "beside the screen, not over it: {screen:?} {device:?}");
    let shown = doc.world_bounds(slot).unwrap();
    assert!(device.contains(shown.origin()) && device.width() > shown.width(), "the body is round the screen");
    // The screen as a picture, and the status bar's time over it.
    let picture = doc
        .get(slot)
        .unwrap()
        .children
        .iter()
        .any(|c| doc.node(*c).is_some_and(|n| n.fills.iter().any(|f| matches!(f.kind, figcraft_color::PaintKind::Image { .. }))));
    assert!(picture, "the screen shows on the device");
    assert!(texts(&s, slot).iter().any(|t| t == figcraft_doc::device_bars::TIME), "{:?}", texts(&s, slot));

    // Again: the same phone, a second instance; undo takes the second away whole.
    let again = ex(&mut s, "mockup.place", json!({"device": "iPhone 17", "screen": home.0, "bars": false}));
    assert_eq!(id(&again["component"]), main, "the device component is reused");
    assert!(texts(&s, id(&again["slot"])).is_empty(), "no bars asked for");
    ex(&mut s, "edit.undo", json!({}));
    let doc = s.doc().unwrap();
    assert!(doc.node(id(&again["id"])).is_none() && doc.node(mockup).is_some(), "one undo step per mockup");
}

#[test]
fn a_component_screen_goes_on_as_an_instance_and_a_wrong_device_is_refused() {
    let mut s = Session::new();
    let card = id(&ex(&mut s, "node.create", json!({"type": "component", "name": "Dashboard", "width": 1440, "height": 900}))["id"]);
    let placed = ex(&mut s, "mockup.place", json!({"device": "desktop", "screen": card.0}));
    assert_eq!(placed["content"], "instance", "{placed}");
    let doc = s.doc().unwrap();
    let inside = doc
        .get(id(&placed["slot"]))
        .unwrap()
        .children
        .iter()
        .any(|c| matches!(doc.node(*c).map(|n| &n.kind), Some(NodeKind::Instance { component, .. }) if *component == card));
    assert!(inside, "the screen's instance is on the device");
    assert!(texts(&s, id(&placed["slot"])).iter().any(|t| t.contains("Dashboard")), "the browser's tab names the screen");

    let wrong = s.execute("mockup.place", &json!({"device": "toaster", "screen": card.0}));
    assert!(wrong.is_err_and(|e| e.to_string().contains("iphone")), "the refusal says what it takes");
    let turned = s.execute("mockup.place", &json!({"device": "desktop", "screen": card.0, "landscape": true}));
    assert!(turned.is_err(), "a desktop doesn't turn");
}
