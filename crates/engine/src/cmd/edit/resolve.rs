//! Layers named by what they are called instead of their id: `"Judul"` or a path from the screen
//! down, `"Beranda/Header/Judul"` (`node.resolve`). An agent that names layers can't reach the wrong
//! one by a stale or mistyped id, and the answer gives each layer's path, so a wrong target shows.

use figcraft_doc::{Document, NodeId};
use serde_json::{Value, json};

use super::fold;
use crate::params::{boolean, get, id_of};
use crate::{EngineError, Result, Session, bad};

/// The most matches an ambiguous selector lists in its error.
const LISTED: usize = 8;

/// A layer's path: the names from the top of its page down to it, joined by `/`.
pub fn layer_path(doc: &Document, id: NodeId) -> String {
    let mut names: Vec<&str> =
        doc.ancestors(id).iter().rev().filter_map(|a| doc.node(*a)).filter(|n| !n.is_page()).map(|n| n.name.as_str()).collect();
    if let Some(n) = doc.node(id) {
        names.push(&n.name);
    }
    names.join("/")
}

/// The layers below `scope` called `name` (any case): its children when one of them is, else any
/// layer deeper down, so `"Header/Judul"` reaches a title inside the header's own groups.
fn named_below(doc: &Document, scope: NodeId, name: &str) -> Vec<NodeId> {
    let Some(n) = doc.node(scope) else { return Vec::new() };
    let is = |id: &NodeId| doc.node(*id).is_some_and(|c| fold(&c.name) == name);
    let direct: Vec<NodeId> = n.children.iter().copied().filter(is).collect();
    if !direct.is_empty() {
        return direct;
    }
    let mut out = Vec::new();
    let mut stack: Vec<NodeId> = n.children.iter().rev().copied().collect();
    while let Some(id) = stack.pop() {
        if is(&id) {
            out.push(id);
        }
        if let Some(c) = doc.node(id) {
            stack.extend(c.children.iter().rev());
        }
    }
    out
}

/// Every layer below `scope` that the path `segs` names. A layer's own name may hold a `/` (a
/// variant such as `Button/Primary`), so each step tries the longest run of segments first.
fn walk(doc: &Document, scope: NodeId, segs: &[String], out: &mut Vec<NodeId>) {
    for k in (1..=segs.len()).rev() {
        let name = segs[..k].join("/");
        for m in named_below(doc, scope, &name) {
            if k == segs.len() {
                if !out.contains(&m) {
                    out.push(m);
                }
            } else {
                walk(doc, m, &segs[k..], out);
            }
        }
    }
}

/// The layers on `page` that `selector` (a name or a `/` path) names.
pub fn select_by_name(doc: &Document, page: NodeId, selector: &str) -> Vec<NodeId> {
    let segs: Vec<String> = fold(selector).split('/').map(|s| s.trim().to_string()).collect();
    if segs.iter().any(String::is_empty) {
        return Vec::new();
    }
    let mut out = Vec::new();
    walk(doc, page, &segs, &mut out);
    out
}

/// The one layer `selector` names, searched on `pages` in order, or an error that says why not:
/// nothing has that name, or several do (listed with their ids and paths).
pub fn resolve_one(cmd: &str, doc: &Document, pages: &[NodeId], selector: &str) -> Result<NodeId> {
    let found: Vec<NodeId> = pages.iter().flat_map(|p| select_by_name(doc, *p, selector)).collect();
    match found.as_slice() {
        [one] => Ok(*one),
        [] => Err(bad(cmd, format!("no layer is named \"{selector}\" (a name, or a path such as \"Screen/Header/Title\")"))),
        many => {
            let listed: Vec<String> = many.iter().take(LISTED).map(|id| format!("{id} \"{}\"", layer_path(doc, *id))).collect();
            let more = if many.len() > LISTED { format!(" and {} more", many.len() - LISTED) } else { String::new() };
            Err(bad(cmd, format!("\"{selector}\" names {} layers: {}{more}; give an id or a longer path", many.len(), listed.join(", "))))
        }
    }
}

/// `node.resolve`: ids, names and paths to the layers they are, each with its name and path.
pub(crate) fn node_resolve(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "node.resolve";
    let all = boolean(p, "allPages").unwrap_or(false);
    let asked: Vec<Value> = match get(p, "ids") {
        Some(Value::Array(a)) => a.clone(),
        Some(v) => vec![v.clone()],
        None => return Err(bad(cmd, "`ids`: give the layers, as ids, names or paths")),
    };
    let page = s.page()?;
    let doc = s.doc()?;
    let pages: Vec<NodeId> = if all { std::iter::once(page).chain(doc.pages.iter().copied().filter(|p| *p != page)).collect() } else { vec![page] };
    let mut ids = Vec::new();
    let mut layers = Vec::new();
    for v in &asked {
        let id = match (id_of(v), v.as_str()) {
            (Some(id), _) => id,
            (None, Some(sel)) => resolve_one(cmd, doc, &pages, sel)?,
            (None, None) => return Err(bad(cmd, format!("`ids`: each entry is an id, a name or a path (got {v})"))),
        };
        let n = doc.node(id).ok_or(EngineError::NoNode(id))?;
        let mut layer = json!({"id": id, "name": n.name, "path": layer_path(doc, id)});
        if let Some(on) = doc.page_of(id).filter(|on| *on != page) {
            layer["page"] = json!(doc.node(on).map(|n| n.name.as_str()));
        }
        ids.push(id);
        layers.push(layer);
    }
    Ok(json!({"ids": ids, "layers": layers}))
}
