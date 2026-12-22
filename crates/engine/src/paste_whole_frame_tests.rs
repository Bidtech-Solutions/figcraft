//! A frame copied with `edit.copy` and pasted with `edit.paste` comes back whole: every layer under
//! it, with its text (an agent found a mobile screen's title missing from the copy).

use serde_json::{Value, json};

use crate::Session;
use crate::params::id_of;
use figcraft_doc::{NodeId, NodeKind};

fn create(s: &mut Session, p: Value) -> NodeId {
    id_of(&s.execute("node.create", &p).unwrap()["id"]).unwrap()
}

/// Every layer under `root` as (depth, name, type, text), in order.
fn outline(s: &Session, root: NodeId) -> Vec<(usize, String, String, String)> {
    let doc = s.doc().unwrap();
    let mut out = Vec::new();
    let mut stack = vec![(root, 0)];
    while let Some((id, depth)) = stack.pop() {
        let n = doc.node(id).unwrap();
        let text = match &n.kind {
            NodeKind::Text(t) => t.characters.clone(),
            _ => String::new(),
        };
        out.push((depth, n.name.clone(), n.kind.type_name().to_string(), text));
        for c in n.children.iter().rev() {
            stack.push((*c, depth + 1));
        }
    }
    out
}

/// A phone screen as agents build it: an auto layout frame, a header with the title, an instance
/// whose label is overridden, a sticky header and content below.
fn screen(s: &mut Session) -> NodeId {
    let home = create(
        s,
        json!({"type": "frame", "name": "Beranda", "x": 0, "y": 0, "width": 390, "height": 844,
        "props": {"layoutMode": "VERTICAL", "itemSpacing": 12, "paddingTop": 48}}),
    );
    let header = create(
        s,
        json!({"type": "frame", "name": "Header", "parent": home, "width": 390, "height": 56,
        "props": {"layoutMode": "HORIZONTAL", "paddingLeft": 16, "counterAxisAlignItems": "CENTER"}}),
    );
    create(s, json!({"type": "text", "name": "Judul", "parent": header, "characters": "Beranda", "props": {"fontSize": 22}}));
    let button = create(
        s,
        json!({"type": "frame", "name": "Tombol", "x": 600, "y": 0, "width": 120, "height": 40,
        "props": {"layoutMode": "HORIZONTAL"}}),
    );
    create(s, json!({"type": "text", "name": "Label", "parent": button, "characters": "Pesan"}));
    let main = id_of(&s.execute("component.create", &json!({"ids": [button]})).unwrap()["id"]).unwrap();
    let inst = id_of(&s.execute("instance.create", &json!({"component": main, "parent": home})).unwrap()["id"]).unwrap();
    let label = s.doc().unwrap().node(inst).unwrap().children[0];
    s.execute("node.set", &json!({"ids": [label], "props": {"characters": "Pesan sekarang"}})).unwrap();
    let list = create(
        s,
        json!({"type": "frame", "name": "Daftar", "parent": home, "width": 390, "height": 400,
        "props": {"layoutMode": "VERTICAL"}}),
    );
    for i in 0..3 {
        create(s, json!({"type": "text", "name": format!("Item {i}"), "parent": list, "characters": format!("Kamar {i}")}));
    }
    home
}

#[test]
fn a_copied_screen_pastes_with_every_layer_and_its_text() {
    let mut s = Session::new();
    let home = screen(&mut s);
    let before = outline(&s, home);
    s.execute("edit.copy", &json!({"ids": [home]})).unwrap();
    // As an agent does it: the selection is wherever the last command left it.
    for selection in [json!([]), json!([home])] {
        s.execute("select.set", &json!({"ids": selection})).unwrap();
        let r = s.execute("edit.paste", &json!({})).unwrap();
        let pasted = id_of(&r["ids"][0]).unwrap();
        let after = outline(&s, pasted);
        assert_eq!(after, before, "the copy has every layer, in place, with its text (selection {selection})");
    }
}

#[test]
fn a_copied_screen_holding_a_main_component_pastes_with_its_title() {
    // `tidy_structure {components: true}` turns the first screen's top bar into the main, in place.
    let mut s = Session::new();
    let home = create(
        &mut s,
        json!({"type": "frame", "name": "Beranda", "x": 0, "y": 0, "width": 390, "height": 844,
        "props": {"layoutMode": "VERTICAL"}}),
    );
    let bar = create(
        &mut s,
        json!({"type": "frame", "name": "Top bar", "parent": home, "width": 390, "height": 56,
        "props": {"layoutMode": "HORIZONTAL"}}),
    );
    create(&mut s, json!({"type": "text", "name": "Title", "parent": bar, "characters": "Beranda"}));
    s.execute("component.create", &json!({"ids": [bar]})).unwrap();
    create(&mut s, json!({"type": "text", "name": "Body", "parent": home, "characters": "Isi"}));
    let before = outline(&s, home);
    s.execute("edit.copy", &json!({"ids": [home]})).unwrap();
    s.execute("select.set", &json!({"ids": []})).unwrap();
    let r = s.execute("edit.paste", &json!({})).unwrap();
    let after = outline(&s, id_of(&r["ids"][0]).unwrap());
    let texts = |o: &[(usize, String, String, String)]| o.iter().map(|l| l.3.clone()).filter(|t| !t.is_empty()).collect::<Vec<_>>();
    assert_eq!(texts(&after), texts(&before), "every text comes along: {after:#?}");
}

#[test]
fn absolute_layers_and_mixed_style_text_come_along() {
    // What a page import makes: a title placed absolutely over an auto layout frame, with two runs.
    let mut s = Session::new();
    let home = create(
        &mut s,
        json!({"type": "frame", "name": "Beranda", "x": 0, "y": 0, "width": 390, "height": 844,
        "props": {"layoutMode": "VERTICAL", "clipsContent": true}}),
    );
    let title = create(&mut s, json!({"type": "text", "name": "Title", "parent": home, "characters": "Beranda Kos"}));
    s.execute("node.set", &json!({"ids": [title], "props": {"absolute": true, "x": 16, "y": 12}})).unwrap();
    s.execute("text.style", &json!({"id": title, "start": 0, "end": 7, "fontSize": 28})).unwrap();
    create(&mut s, json!({"type": "text", "name": "Body", "parent": home, "characters": "Isi"}));
    let before = outline(&s, home);
    s.execute("edit.copy", &json!({"ids": [home]})).unwrap();
    s.execute("select.set", &json!({"ids": []})).unwrap();
    let r = s.execute("edit.paste", &json!({})).unwrap();
    assert_eq!(outline(&s, id_of(&r["ids"][0]).unwrap()), before);
}
