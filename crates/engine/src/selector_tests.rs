//! Layers named by name or path (`node.resolve`) and a search across every page (`node.find
//! {allPages}`): an agent reaches the layer it means, and an ambiguous name is refused, not guessed.

use figcraft_doc::NodeId;
use serde_json::{Value, json};

use crate::Session;
use crate::params::id_of;

fn make(s: &mut Session, kind: &str, name: &str, parent: Option<NodeId>) -> NodeId {
    let mut p = json!({"type": kind, "name": name, "width": 100, "height": 40});
    if let Some(parent) = parent {
        p["parent"] = json!(parent);
    }
    id_of(&s.execute("node.create", &p).unwrap()["id"]).unwrap()
}

fn resolve(s: &mut Session, sel: &str) -> crate::Result<Value> {
    s.execute("node.resolve", &json!({"ids": [sel]}))
}

/// Two screens, each with a header holding a title inside a group; the second screen's title is
/// called the same, and a variant-like name holds a slash.
fn two_screens(s: &mut Session) -> (NodeId, NodeId, NodeId) {
    let home = make(s, "frame", "Home", None);
    let header = make(s, "frame", "Header", Some(home));
    let group = make(s, "frame", "Inner", Some(header));
    let home_title = make(s, "text", "Title", Some(group));
    let about = make(s, "frame", "About", None);
    let about_header = make(s, "frame", "Header", Some(about));
    make(s, "text", "Title", Some(about_header));
    let button = make(s, "rectangle", "Button/Primary", Some(home));
    (home_title, button, about)
}

#[test]
fn a_path_reaches_the_layer_it_names_and_an_ambiguous_name_is_refused() {
    let mut s = Session::new();
    let (home_title, button, about) = two_screens(&mut s);

    let r = resolve(&mut s, "Home/Header/Title").unwrap();
    assert_eq!(id_of(&r["ids"][0]), Some(home_title), "the title deeper inside Home's header: {r}");
    assert_eq!(r["layers"][0]["path"], "Home/Header/Inner/Title", "the answer gives the whole path");

    assert_eq!(id_of(&resolve(&mut s, "home/header/title").unwrap()["ids"][0]), Some(home_title), "in any case");
    assert_eq!(id_of(&resolve(&mut s, "Home/Button/Primary").unwrap()["ids"][0]), Some(button), "a name with a slash in it");
    assert_eq!(id_of(&resolve(&mut s, "About").unwrap()["ids"][0]), Some(about), "a whole name on its own");

    let e = resolve(&mut s, "Title").unwrap_err().to_string();
    assert!(e.contains("Home/Header/Inner/Title") && e.contains("About/Header/Title"), "the error lists both: {e}");
    assert!(resolve(&mut s, "Home/Footer").is_err(), "a path to nothing is an error");
    assert!(resolve(&mut s, "Tit").is_err(), "a part of a name is not a name");
}

#[test]
fn a_search_across_pages_finds_layers_on_every_page_and_says_where() {
    let mut s = Session::new();
    let first = s.page().unwrap();
    make(&mut s, "frame", "Card", None);
    let second = id_of(&s.execute("page.add", &json!({"name": "Second"})).unwrap()["id"]).unwrap();
    s.execute("page.select", &json!({"id": second})).unwrap();
    let there = make(&mut s, "frame", "Card", None);
    s.execute("page.select", &json!({"id": first})).unwrap();

    assert_eq!(s.execute("node.find", &json!({"name": "card"})).unwrap()["total"], 1, "the page shown only, by default");
    let r = s.execute("node.find", &json!({"name": "card", "allPages": true})).unwrap();
    assert_eq!(r["total"], 2, "{r}");
    let pages: Vec<Option<NodeId>> = r["pages"].as_array().unwrap().iter().map(|p| id_of(&p["id"])).collect();
    assert_eq!(pages, [Some(first), Some(second)], "the page shown first: {r}");
    assert!(s.execute("node.find", &json!({"allPages": true, "screen": "Card"})).is_err(), "every page and one screen don't mix");

    let e = resolve(&mut s, "Card").unwrap();
    assert_ne!(id_of(&e["ids"][0]), Some(there), "names resolve on the page shown");
    let r = s.execute("node.resolve", &json!({"ids": [there], "allPages": true})).unwrap();
    assert_eq!(r["layers"][0]["page"], "Second", "a layer on another page says which: {r}");
}
