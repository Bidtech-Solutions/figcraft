//! `design.tokenize`: the colours a design repeats (an imported page's red used on hundreds of
//! layers) become colour variables the layers are bound to, so one change of the variable changes
//! them all (Bidtech). A colour a variable already holds binds to that variable.

use std::collections::BTreeMap;

use figcraft_color::{Color, PaintKind};
use figcraft_doc::{Collection, Document, Mode, NodeId, VariableType, VariableValue};
use serde_json::{Value, json};

use crate::cmd::CommandSpec;
use crate::params::{boolean, get, string};
use crate::{Result, Session, bad, spec};

/// The paints of one colour: (layer, field) to bind.
type Uses = Vec<(NodeId, String)>;

/// The most colours one call makes variables of.
const MAX_NEW: usize = 64;

pub fn specs() -> Vec<CommandSpec> {
    vec![spec!(
        "design.tokenize",
        "Turn colours into variables",
        "{ids? (layers to look inside; default the page shown), minUses? (a colour used on at least this many paints becomes a new variable; default 3), collection? (where new variables go; default \"Colours\", made when missing), create? (default true; false: only bind to variables that exist), dryRun? (default false)} → {bound (paints bound), created: [{name, hex, uses}], reused: [{variable, hex, uses}], left: [{hex, uses}] (used too rarely), dryRun}. Every visible solid fill and stroke not bound yet whose colour a colour variable holds (in its collection's first mode) is bound to it; a colour used at least minUses times gets a new variable named by its hue and lightness (red-700, grey-200) and its paints are bound to it. One undo step; at most 64 new variables. Change a variable (variable.set) to change every layer that uses it.",
        true,
        tokenize
    )]
}

/// The paints still holding a raw colour, by colour (`RRGGBB`): (layer, field) to bind.
fn raw_paints(doc: &Document, roots: &[NodeId]) -> BTreeMap<String, Vec<(NodeId, String)>> {
    let mut out: BTreeMap<String, Vec<(NodeId, String)>> = BTreeMap::new();
    for root in roots {
        for id in doc.subtree(*root) {
            let Some(n) = doc.node(id) else { continue };
            for (list, paints) in [("fills", &n.fills), ("strokes", &n.strokes)] {
                for (i, p) in paints.iter().enumerate() {
                    let PaintKind::Solid { color } = &p.kind else { continue };
                    let bound = crate::cmd::lists::paint_binding_key(n, list == "fills", i).is_some();
                    if !p.visible || bound {
                        continue;
                    }
                    out.entry(color.to_hex()).or_default().push((id, format!("{list}/{i}/color")));
                }
            }
        }
    }
    out
}

/// Colour variables by the colour they hold in their collection's first mode (the first variable
/// of a colour wins).
fn held(doc: &Document) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for v in &doc.variables.variables {
        if v.kind != VariableType::Color {
            continue;
        }
        let mode = doc.variables.collection_by_id(&v.collection).and_then(Collection::default_mode);
        if let Some(VariableValue::Color(c)) = mode.and_then(|m| v.values.get(m)) {
            out.entry(c.to_hex()).or_insert_with(|| v.id.clone());
        }
    }
    out
}

/// A name for a colour: its hue family and a lightness step, as palettes name them.
pub(crate) fn colour_name(c: Color) -> String {
    let (r, g, b) = (f64::from(c.r), f64::from(c.g), f64::from(c.b));
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    let d = max - min;
    let s = if d < 1e-6 { 0.0 } else { d / (1.0 - (2.0 * l - 1.0).abs()) };
    let step = match ((1.0 - l) * 10.0).round() as i32 {
        ..=0 => "50".to_string(),
        k @ 1..=9 => format!("{}", k * 100),
        _ => "950".to_string(),
    };
    if l > 0.985 {
        return "white".into();
    }
    if l < 0.02 {
        return "black".into();
    }
    // Low chroma reads as grey even when HSL saturation is high (dark or
    // light slates such as #0F172A); pale tints such as #FEF2F2 keep their hue.
    if s < 0.12 || (d < 0.16 && s < 0.5) {
        return format!("grey-{step}");
    }
    let h = if d < 1e-6 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    const HUES: [(f64, &str); 14] = [
        (12.0, "red"),
        (35.0, "orange"),
        (48.0, "amber"),
        (62.0, "yellow"),
        (85.0, "lime"),
        (150.0, "green"),
        (175.0, "teal"),
        (195.0, "cyan"),
        (210.0, "sky"),
        (235.0, "blue"),
        (250.0, "indigo"),
        (275.0, "violet"),
        (300.0, "purple"),
        (335.0, "pink"),
    ];
    let family = match h {
        h if h >= 350.0 => "red",
        h if h >= 335.0 => "rose",
        h => HUES.iter().find(|(top, _)| h < *top).map_or("red", |(_, n)| n),
    };
    format!("{family}-{step}")
}

fn tokenize(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "design.tokenize";
    let min_uses = match get(p, "minUses") {
        None => 3,
        Some(v) => v.as_u64().filter(|n| *n >= 1).ok_or_else(|| bad(CMD, "`minUses` must be a whole number from 1"))? as usize,
    };
    let create = boolean(p, "create").unwrap_or(true);
    let dry = boolean(p, "dryRun").unwrap_or(false);
    let collection = string(p, "collection").unwrap_or_else(|| "Colours".into());
    let roots: Vec<NodeId> = match get(p, "ids").and_then(Value::as_array) {
        Some(ids) => ids.iter().filter_map(Value::as_u64).map(NodeId).collect(),
        None => vec![s.page()?],
    };
    let doc = s.doc()?;
    if let Some(r) = roots.iter().find(|r| !doc.contains(**r)) {
        return Err(bad(CMD, format!("no layer {r}")));
    }
    let raw = raw_paints(doc, &roots);
    let mut held = held(doc);
    let mut reused = Vec::new();
    let mut created = Vec::new();
    let mut left = Vec::new();
    // The colours to bind, most used first, with the variable they go to (None: make it).
    let mut order: Vec<(&String, &Uses)> = raw.iter().collect();
    order.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(b.0)));
    let mut plan: Vec<(String, Option<String>, &Uses)> = Vec::new();
    for (hex, uses) in order {
        match held.get(hex) {
            Some(var) => {
                let name = doc.variables.get_by_id(var).map_or(var.clone(), |v| v.name.clone());
                reused.push(json!({"variable": name, "hex": format!("#{hex}"), "uses": uses.len()}));
                plan.push((hex.clone(), Some(var.clone()), uses));
            }
            None if create && uses.len() >= min_uses => {
                if created.len() >= MAX_NEW {
                    left.push(json!({"hex": format!("#{hex}"), "uses": uses.len(), "why": "past the 64 new variables of one call"}));
                    continue;
                }
                plan.push((hex.clone(), None, uses));
                created.push(json!({"hex": format!("#{hex}"), "uses": uses.len()}));
            }
            None => left.push(json!({"hex": format!("#{hex}"), "uses": uses.len()})),
        }
    }
    // Names for the new ones, unique among the collection's variables and each other.
    let coll_id = doc.variables.collection(&collection).map(|c| c.id.clone());
    let mut taken: Vec<String> = doc.variables.variables.iter().filter(|v| Some(&v.collection) == coll_id.as_ref()).map(|v| v.name.clone()).collect();
    let mut k = 0;
    for (hex, var, _) in &plan {
        if var.is_some() {
            continue;
        }
        let colour = figcraft_color::Color::from_hex(hex).unwrap_or_default();
        let base = colour_name(colour);
        let mut name = base.clone();
        let mut n = 2;
        while taken.contains(&name) {
            name = format!("{base}-{n}");
            n += 1;
        }
        taken.push(name.clone());
        created[k]["name"] = json!(name);
        k += 1;
    }
    let bound: usize = plan.iter().map(|(_, _, uses)| uses.len()).sum();
    let out = json!({"bound": bound, "created": created, "reused": reused, "left": left, "dryRun": dry});
    if dry || plan.is_empty() {
        return Ok(out);
    }
    let plan: Vec<(String, Option<String>, Uses)> = plan.into_iter().map(|(h, v, u)| (h, v, u.clone())).collect();
    if coll_id.is_none() && plan.iter().any(|(_, v, _)| v.is_none()) {
        let doc = s.doc_mut()?;
        let id = doc.new_collection_id();
        let modes = vec![Mode { id: format!("{id}/mode1"), name: "Mode 1".into() }];
        doc.variables.collections.push(Collection { id, name: collection.clone(), modes, extends: None });
    }
    let mut k = 0;
    for (hex, var, uses) in plan {
        let vid = match var {
            Some(v) => v,
            None => {
                let name = created[k]["name"].as_str().unwrap_or_default().to_string();
                k += 1;
                let made =
                    crate::cmd::styles::var_create(s, &json!({"collection": collection, "name": name, "type": "color", "value": format!("#{hex}")}))?;
                let id = made["id"].as_str().ok_or_else(|| bad(CMD, "a new variable came back without an id"))?.to_string();
                held.insert(hex, id.clone());
                id
            }
        };
        let doc = s.doc_mut()?;
        for (node, field) in uses {
            crate::cmd::styles::bind_variable(CMD, doc, &[node], &field, Some(&vid))?;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::colour_name;
    use figcraft_color::Color;

    fn name(hex: &str) -> String {
        Color::from_hex(hex).map(colour_name).unwrap_or_default()
    }

    /// Slate greys (blue-tinted, low chroma) are greys, while pale tints of a hue keep it.
    #[test]
    fn slates_are_grey_and_pale_tints_keep_their_hue() {
        for slate in ["#0F172A", "#334155", "#64748B", "#94A3B8", "#E2E8F0", "#F8FAFC"] {
            assert!(name(slate).starts_with("grey-"), "{slate} named {}", name(slate));
        }
        for (tint, hue) in [("#FEF2F2", "red-"), ("#DAFBE1", "green-"), ("#1D4ED8", "blue-")] {
            assert!(name(tint).starts_with(hue), "{tint} named {}", name(tint));
        }
    }
}
