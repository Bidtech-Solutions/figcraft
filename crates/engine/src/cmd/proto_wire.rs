//! `proto.wire`: many prototype links in one step, by rules that find their layers by name, text or
//! type (on every screen or one) and name where they lead, instead of one interaction per call
//! (Bidtech).

use figcraft_doc::NodeId;
use serde_json::{Value, json};

use super::CommandSpec;
use crate::params::{boolean, get};
use crate::{Result, Session, bad, spec};

/// The most layers one call wires.
const MAX_WIRED: usize = 2000;

pub fn specs() -> Vec<CommandSpec> {
    vec![spec!(
        "proto.wire",
        "Wire prototype links",
        "{rules: [{from: {name?, text?, type?, component?, screen? (a top-level frame by id or name: only layers on it), depth?, ids?} (as node.find: which layers start the link; every layer that matches, on every screen of the page shown unless `screen`), to? (where a click goes: a top-level frame by id or name, exact else the only one containing it), overlay? (true: open `to` as an overlay instead of navigating), action? (instead of `to`: any action proto.interaction.add takes, e.g. {type: back} or {type: closeOverlay}), trigger?, transition?, durationMs?, easing? (as proto.interaction.add), keep? (true: keep the layers' interactions with the same trigger; default they are replaced, so wiring again doesn't stack)}], dryRun? (true: say what would be wired, change nothing)} → {wired: [{rule, id, name, screen, to?}], total, skipped: [{rule, reason}]}. One undo step; at most 2000 layers.",
        true,
        wire
    )]
}

fn wire(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "proto.wire";
    let rules = get(p, "rules")
        .and_then(Value::as_array)
        .filter(|r| !r.is_empty())
        .ok_or_else(|| bad(CMD, "`rules` must be a list of {from, to | action}"))?
        .clone();
    let dry = boolean(p, "dryRun").unwrap_or(false);
    // Resolve every rule before changing anything, so a bad rule changes nothing.
    let mut plan: Vec<(usize, Vec<NodeId>, Value, bool)> = Vec::new();
    let mut skipped = Vec::new();
    for (k, rule) in rules.iter().enumerate() {
        let from = rule
            .get("from")
            .filter(|f| f.is_object())
            .ok_or_else(|| bad(CMD, format!("rule {k}: `from` must be {{name?, text?, type?, screen?, ids?}}")))?;
        let ids: Vec<NodeId> = match from.get("ids").and_then(Value::as_array) {
            Some(ids) => ids.iter().filter_map(Value::as_u64).map(NodeId).collect(),
            None => {
                let mut q = json!({"limit": 10000});
                for key in ["name", "text", "type", "component", "screen", "depth"] {
                    if let Some(v) = from.get(key).filter(|v| !v.is_null()) {
                        q[key] = v.clone();
                    }
                }
                if q.as_object().is_some_and(|o| o.len() == 1) {
                    return Err(bad(CMD, format!("rule {k}: `from` names no layers (give name, text, type, component, screen or ids)")));
                }
                let found = super::edit::node_find(s, &q).map_err(|e| bad(CMD, format!("rule {k}: {e}")))?;
                found["ids"].as_array().map(|a| a.iter().filter_map(Value::as_u64).map(NodeId).collect()).unwrap_or_default()
            }
        };
        if ids.is_empty() {
            skipped.push(json!({"rule": k, "reason": "no layer matches `from`"}));
            continue;
        }
        let mut it = json!({});
        for key in ["trigger", "transition", "durationMs", "easing"] {
            if let Some(v) = rule.get(key).filter(|v| !v.is_null()) {
                it[key] = v.clone();
            }
        }
        match (rule.get("to").filter(|v| !v.is_null()), rule.get("action").filter(|v| !v.is_null())) {
            (Some(to), None) => {
                let dest = super::edit::screen_on_page(CMD, s, to).map_err(|e| bad(CMD, format!("rule {k}: {e}")))?;
                it["action"] = if rule.get("overlay").and_then(Value::as_bool).unwrap_or(false) {
                    json!({"type": "openOverlay", "dest": dest.0})
                } else {
                    json!({"type": "navigate", "dest": dest.0})
                };
            }
            (None, Some(action)) => it["action"] = action.clone(),
            _ => return Err(bad(CMD, format!("rule {k}: give `to` (a screen) or `action`, one of them"))),
        }
        plan.push((k, ids, it, rule.get("keep").and_then(Value::as_bool).unwrap_or(false)));
    }
    let total: usize = plan.iter().map(|(_, ids, ..)| ids.len()).sum();
    if total > MAX_WIRED {
        return Err(bad(CMD, format!("the rules match {total} layers, more than {MAX_WIRED}: narrow `from` (screen, type, depth)")));
    }
    let mut wired = Vec::new();
    for (k, ids, it, keep) in &plan {
        let doc = s.doc()?;
        for id in ids {
            let n = doc.get(*id)?;
            let screen = std::iter::once(*id).chain(doc.ancestors(*id)).collect::<Vec<_>>().into_iter().rev().nth(1).and_then(|f| doc.node(f));
            let mut w = json!({"rule": k, "id": id.0, "name": n.name});
            if let Some(f) = screen {
                w["screen"] = json!({"id": f.id.0, "name": f.name});
            }
            if let Some(dest) = it["action"].get("dest") {
                w["to"] = dest.clone();
            }
            wired.push(w);
        }
        if dry {
            continue;
        }
        if !keep {
            let trigger = it.get("trigger").and_then(|t| t.get("type")).and_then(Value::as_str).unwrap_or("onClick").to_ascii_lowercase();
            for id in ids {
                let n = s.doc_mut()?.get_mut(*id)?;
                n.interactions.retain(|i| {
                    serde_json::to_value(&i.trigger).ok().and_then(|t| t.get("type").and_then(Value::as_str).map(str::to_ascii_lowercase)).as_deref()
                        != Some(trigger.as_str())
                });
            }
        }
        let mut params = it.clone();
        params["ids"] = json!(ids.iter().map(|i| i.0).collect::<Vec<_>>());
        super::proto::add(s, &params).map_err(|e| bad(CMD, format!("rule {k}: {e}")))?;
    }
    Ok(json!({"wired": wired, "total": total, "skipped": skipped, "dryRun": dry}))
}
