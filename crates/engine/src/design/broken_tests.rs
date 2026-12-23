//! `design.lint` and the rules it adds to the audit: text cut off by a clipping frame above it,
//! layers outside their screen, text in a font that isn't there.

use figcraft_doc::NodeId;
use serde_json::{Value, json};

use crate::Session;
use crate::params::id_of;

fn make(s: &mut Session, p: Value) -> NodeId {
    id_of(&s.execute("node.create", &p).unwrap()["id"]).unwrap()
}

/// The layers the report names under `rule`.
fn flagged(report: &Value, rule: &str) -> Vec<NodeId> {
    report["findings"].as_array().unwrap().iter().filter(|f| f["rule"] == rule).filter_map(|f| id_of(&f["node"])).collect()
}

#[test]
fn lint_names_text_cut_by_a_clip_above_it_and_layers_outside_their_screen() {
    let mut s = Session::new();
    let screen = make(&mut s, json!({"type": "frame", "name": "Home", "width": 400, "height": 800}));
    let card = make(
        &mut s,
        json!({"type": "frame", "name": "Card", "parent": screen, "x": 20, "y": 20, "width": 200, "height": 100, "props": {"clip": true}}),
    );
    let row = make(&mut s, json!({"type": "frame", "name": "Row", "parent": card, "width": 400, "height": 40}));
    let cut = make(&mut s, json!({"type": "text", "name": "Long", "text": "A rather long title", "parent": row, "x": 180, "y": 0}));
    let fits = make(&mut s, json!({"type": "text", "name": "Short", "text": "Ok", "parent": row, "x": 0, "y": 0}));
    let away = make(&mut s, json!({"type": "frame", "name": "Stray", "parent": screen, "x": 600, "y": 0, "width": 100, "height": 100}));
    let inside_away = make(&mut s, json!({"type": "rectangle", "name": "Dot", "parent": away, "width": 10, "height": 10}));
    let past = make(&mut s, json!({"type": "rectangle", "name": "Wide", "parent": screen, "x": 300, "y": 300, "width": 200, "height": 20}));

    let r = s.execute("design.lint", &json!({"scope": "page"})).unwrap();
    let cut_off = flagged(&r, "layout.text-cut");
    assert!(cut_off.contains(&cut), "text past the card's clip, two levels up: {r}");
    assert!(!cut_off.contains(&fits), "text inside it: {r}");
    let outside = flagged(&r, "layout.outside-screen");
    assert!(outside.contains(&away) && outside.contains(&past), "wholly and partly outside the open screen: {r}");
    assert!(!outside.contains(&inside_away), "only the outermost layer outside is named: {r}");
    assert!(!outside.contains(&card), "the card is inside: {r}");
    // Text past the clipping frame it is in is text-outside's, named once.
    let edge = make(&mut s, json!({"type": "text", "name": "Edge", "text": "A rather long title", "parent": card, "x": 150, "y": 60}));
    let r = s.execute("design.lint", &json!({"scope": "page"})).unwrap();
    assert!(flagged(&r, "layout.text-outside").contains(&edge), "{r}");
    assert!(!flagged(&r, "layout.text-cut").contains(&edge), "its own frame is not named twice: {r}");
    assert!(flagged(&r, "layout.text-cut").contains(&cut), "the clip further up still is: {r}");
    let spills = r["findings"].as_array().unwrap().iter().filter(|f| f["rule"] == "layout.overlap").map(|f| f["message"].to_string());
    assert!(spills.into_iter().all(|m| !m.contains("Edge")), "nor as a spill of the card: {r}");
    s.execute("edit.delete", &json!({"ids": [edge]})).unwrap();
    let r = s.execute("design.lint", &json!({"scope": "page"})).unwrap();
    let rules: Vec<&str> = r["findings"].as_array().unwrap().iter().filter_map(|f| f["rule"].as_str()).collect();
    assert!(rules.iter().all(|r| crate::design::LINT_RULES.contains(r)), "lint reports only its rules: {rules:?}");

    // Moved inside, nothing is left to say about them.
    s.execute("node.set", &json!({"ids": [away], "props": {"x": 0, "y": 600}})).unwrap();
    s.execute("node.set", &json!({"ids": [cut], "props": {"x": 40}})).unwrap();
    let r = s.execute("design.lint", &json!({"scope": "page"})).unwrap();
    assert!(!flagged(&r, "layout.outside-screen").contains(&away), "{r}");
    assert!(!flagged(&r, "layout.text-cut").contains(&cut), "{r}");
}

#[test]
fn text_in_a_font_that_is_not_there_is_named_with_the_font_it_draws_in() {
    figcraft_text::scan_system_fonts_on_demand();
    let mut s = Session::new();
    let screen = make(&mut s, json!({"type": "frame", "name": "Home", "width": 400, "height": 400}));
    let gone = make(&mut s, json!({"type": "text", "text": "Halo", "parent": screen, "props": {"fontFamily": "Nowhere Sans Zq"}}));
    let fine = make(&mut s, json!({"type": "text", "text": "Halo", "parent": screen, "y": 100}));
    let r = s.execute("design.lint", &json!({"scope": "page"})).unwrap();
    let missing = flagged(&r, "type.missing-font");
    assert_eq!(missing, [gone], "only the text in the missing family: {r}");
    assert_ne!(missing.first(), Some(&fine));
    let audit = s.execute("design.audit", &json!({"scope": "page", "preset": "accessibility"})).unwrap();
    assert!(flagged(&audit, "type.missing-font").contains(&gone), "the audit's accessibility preset checks it too: {audit}");
}
