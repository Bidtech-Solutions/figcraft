//! `proto.graph` and `proto.test`: a page's prototype as a map (which layer leads where), and a
//! walk through it by clicks, keys and waits with checks of where it lands, played without a
//! window on a copy of the document (Bidtech).

use std::collections::{BTreeMap, HashMap};

use figcraft_doc::proto::{Action, Expr, Trigger, walk};
use figcraft_doc::{Document, NodeId, NodeKind};
use serde_json::{Value, json};

use super::CommandSpec;
use crate::params::{get, id};
use crate::proto_run;
use crate::{Result, Session, bad, spec};

/// The most steps one test runs, and actions one step runs (a loop of conditionals stops there).
const MAX_STEPS: usize = 500;
const MAX_ACTIONS: usize = 200;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "proto.graph",
            "Prototype map",
            "{page? (default the page on screen)} → {screens: [{id, name}], starts: [{flow, screen}], links: [{from (screen id), via (layer id), name (layer name), trigger, action, to? (screen or overlay id)}]}: every interaction of the page's screens and where it leads, changes nothing. With proto.check for what leaves people stuck.",
            false,
            graph
        ),
        spec!(
            "proto.test",
            "Test prototype",
            "{steps: [ {click: id | \"name or text\"} | {key: \"Shift+K\"} | {wait: ms} (after-delay interactions due by then) | {back: true} | {outside: true} (a click outside the top overlay) | {expect: {screen? (id or name), overlay? (id, name, or null for none), text? (shown on the screen or its overlays), variable? {name: value}}} ], start? (a screen id or name; default the first flow's start, else the first frame), page?} → {ok, passed, failed, steps: [{step, ok, screen {id, name}, overlays, error?}], urls}. Plays the prototype on a copy of the file, as the presenter does (navigate, back, overlays, change to, variables, conditionals), changes nothing. A click finds the layer on the top screen or overlay and runs the click interaction of it or the nearest layer around it; a failed click or expect is reported and the walk goes on. At most 500 steps.",
            false,
            test
        ),
    ]
}

/// The page to look at: `page`, else the one on screen.
fn page_of(cmd: &str, s: &Session, p: &Value) -> Result<NodeId> {
    let page = match id(p, "page") {
        Some(page) => page,
        None => s.page()?,
    };
    match s.doc()?.node(page).map(|n| &n.kind) {
        Some(NodeKind::Page { .. }) => Ok(page),
        _ => Err(bad(cmd, "`page` isn't a page")),
    }
}

fn named(doc: &Document, id: NodeId) -> Value {
    json!({"id": id.0, "name": doc.node(id).map_or("", |n| n.name.as_str())})
}

fn trigger_name(t: &Trigger) -> String {
    serde_json::to_value(t).ok().and_then(|v| v.get("type").and_then(Value::as_str).map(str::to_string)).unwrap_or_default()
}

fn action_name(a: &Action) -> String {
    serde_json::to_value(a).ok().and_then(|v| v.get("type").and_then(Value::as_str).map(str::to_string)).unwrap_or_default()
}

fn graph(s: &mut Session, p: &Value) -> Result<Value> {
    let page = page_of("proto.graph", s, p)?;
    let doc = s.doc()?;
    let screens = doc.top_frames(page);
    let mut links = Vec::new();
    for screen in &screens {
        for id in doc.subtree(*screen) {
            let Some(n) = doc.node(id) else { continue };
            for it in &n.interactions {
                for a in walk(&it.actions) {
                    let mut l =
                        json!({"from": screen.0, "via": id.0, "name": n.name, "trigger": trigger_name(&it.trigger), "action": action_name(a)});
                    let to = match a {
                        Action::Navigate { dest, .. } => proto_run::navigate_target(doc, *dest, &HashMap::new()),
                        Action::OpenOverlay { dest, .. } | Action::SwapOverlay { dest } => Some(*dest),
                        _ => None,
                    };
                    if let Some(to) = to {
                        l["to"] = json!(to.0);
                    }
                    links.push(l);
                }
            }
        }
    }
    let starts: Vec<Value> = match doc.node(page).map(|n| &n.kind) {
        Some(NodeKind::Page { flows, .. }) => flows.iter().map(|f| json!({"flow": f.name, "screen": f.start.0})).collect(),
        _ => Vec::new(),
    };
    Ok(json!({"screens": screens.iter().map(|f| named(doc, *f)).collect::<Vec<_>>(), "starts": starts, "links": links}))
}

/// The prototype as the presenter plays it, on its own copy of the document.
struct Player {
    doc: Document,
    screen: NodeId,
    overlays: Vec<(NodeId, bool)>,
    history: Vec<NodeId>,
    sections: HashMap<NodeId, NodeId>,
    urls: Vec<String>,
    /// After-delay interactions already run on the screen or overlay shown (cleared on arrival).
    waited: Vec<(NodeId, usize)>,
}

impl Player {
    /// The screen or overlay that takes input.
    fn top(&self) -> NodeId {
        self.overlays.last().map_or(self.screen, |o| o.0)
    }

    fn go(&mut self, screen: NodeId) {
        self.history.push(self.screen);
        self.screen = screen;
        self.overlays.clear();
        self.waited.clear();
        proto_run::remember_sections(&self.doc, screen, &mut self.sections);
    }

    /// Run `actions` from layer `node`; how many ran.
    fn run(&mut self, node: NodeId, actions: &[Action], budget: &mut usize) {
        for a in actions {
            if *budget == 0 {
                return;
            }
            *budget -= 1;
            match a {
                Action::Navigate { dest, .. } => {
                    if let Some(f) = proto_run::navigate_target(&self.doc, *dest, &self.sections) {
                        self.go(f);
                    }
                }
                Action::Back => {
                    if self.overlays.pop().is_none()
                        && let Some(prev) = self.history.pop()
                    {
                        self.screen = prev;
                        self.waited.clear();
                    }
                }
                Action::OpenOverlay { dest, close_on_outside, .. } => {
                    self.overlays.push((*dest, *close_on_outside));
                    self.waited.clear();
                }
                Action::SwapOverlay { dest } => {
                    match self.overlays.last_mut() {
                        Some(top) => top.0 = *dest,
                        None => self.overlays.push((*dest, true)),
                    }
                    self.waited.clear();
                }
                Action::CloseOverlay => {
                    self.overlays.pop();
                }
                Action::OpenUrl { url, .. } => self.urls.push(url.clone()),
                Action::ChangeTo { dest } => {
                    if let Some(target) = proto_run::change_to_target(&self.doc, node, *dest) {
                        let before = self.doc.clone();
                        if let Some(NodeKind::Instance { component, .. }) = self.doc.node_mut(target).map(|n| &mut n.kind) {
                            *component = *dest;
                        }
                        crate::derived::normalize(&mut self.doc, &before);
                        proto_run::play_interactions(&mut self.doc);
                    }
                }
                Action::SetVariable { variable, value, expr } => {
                    proto_run::set_variable(&mut self.doc, node, variable, value, expr.as_ref());
                }
                Action::SetVariableMode { collection, mode } => {
                    proto_run::set_mode_by_id(&mut self.doc, self.screen, collection, mode);
                }
                Action::Conditional { blocks } => {
                    let chosen = proto_run::branch(&self.doc, node, blocks);
                    self.run(node, &chosen, budget);
                }
                Action::ScrollTo { .. } | Action::Video { .. } => {}
            }
        }
    }

    /// The visible layers of `root`, in reading order (top-most last).
    fn visible(&self, root: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            let Some(n) = self.doc.node(id) else { continue };
            if !n.visible {
                continue;
            }
            out.push(id);
            stack.extend(n.children.iter().rev().copied());
        }
        out
    }

    /// The layer on the top screen a click step names: an id, else a name (exact, any case), else a
    /// text shown, else part of a name; the top-most of them.
    fn find(&self, what: &Value) -> Option<NodeId> {
        let layers = self.visible(self.top());
        if let Some(n) = what.as_u64() {
            return layers.into_iter().find(|l| l.0 == n);
        }
        let q = what.as_str()?.to_lowercase();
        let by = |f: &dyn Fn(&figcraft_doc::Node) -> bool| layers.iter().rev().copied().find(|l| self.doc.node(*l).is_some_and(f));
        by(&|n| n.name.to_lowercase() == q)
            .or_else(|| by(&|n| matches!(&n.kind, NodeKind::Text(t) if t.characters.to_lowercase().contains(&q))))
            .or_else(|| by(&|n| n.name.to_lowercase().contains(&q)))
    }

    /// Run the first interaction of `layer` or a layer around it (inside the top screen) whose
    /// trigger `fits`; the layer that had it.
    fn fire(&mut self, layer: NodeId, fits: &dyn Fn(&Trigger) -> bool) -> Option<NodeId> {
        let top = self.top();
        let chain: Vec<NodeId> = std::iter::once(layer).chain(self.doc.ancestors(layer)).collect();
        for id in chain {
            let found = self.doc.node(id).and_then(|n| n.interactions.iter().find(|it| fits(&it.trigger)).map(|it| it.actions.clone()));
            if let Some(actions) = found {
                self.run(id, &actions, &mut MAX_ACTIONS.clone());
                return Some(id);
            }
            if id == top {
                break;
            }
        }
        None
    }

    /// Run the after-delay interactions of the top screen due within `ms`, each once.
    fn wait(&mut self, ms: u64) -> usize {
        let top = self.top();
        let mut due = Vec::new();
        for id in self.visible(top) {
            let Some(n) = self.doc.node(id) else { continue };
            for (k, it) in n.interactions.iter().enumerate() {
                if let Trigger::AfterDelay { ms: d } = it.trigger
                    && u64::from(d) <= ms
                    && !self.waited.contains(&(id, k))
                {
                    due.push((u64::from(d), id, k, it.actions.clone()));
                }
            }
        }
        due.sort_by_key(|d| d.0);
        let mut ran = 0;
        for (_, id, k, actions) in due {
            // An earlier one may have moved on.
            if self.top() != top {
                break;
            }
            self.waited.push((id, k));
            self.run(id, &actions, &mut MAX_ACTIONS.clone());
            ran += 1;
        }
        ran
    }

    /// What doesn't hold of `expect`, if anything.
    fn check(&self, expect: &Value) -> Option<String> {
        let is = |id: NodeId, want: &Value| match want {
            Value::Number(n) => n.as_u64() == Some(id.0),
            Value::String(name) => self.doc.node(id).is_some_and(|n| n.name.eq_ignore_ascii_case(name)),
            _ => false,
        };
        let name = |id: NodeId| self.doc.node(id).map_or(String::new(), |n| format!("{} \"{}\"", id, n.name));
        if let Some(want) = expect.get("screen")
            && !is(self.screen, want)
        {
            return Some(format!("on screen {}, not {want}", name(self.screen)));
        }
        if let Some(want) = expect.get("overlay") {
            match (self.overlays.last(), want) {
                (None, Value::Null) => {}
                (Some(o), Value::Null) => return Some(format!("overlay {} is open, expected none", name(o.0))),
                (None, _) => return Some(format!("no overlay is open, expected {want}")),
                (Some(o), _) if !is(o.0, want) => return Some(format!("overlay {} is open, not {want}", name(o.0))),
                _ => {}
            }
        }
        if let Some(text) = expect.get("text").and_then(Value::as_str) {
            let q = text.to_lowercase();
            let roots = std::iter::once(self.screen).chain(self.overlays.iter().map(|o| o.0));
            let shown = roots
                .flat_map(|r| self.visible(r))
                .any(|l| matches!(self.doc.node(l).map(|n| &n.kind), Some(NodeKind::Text(t)) if t.characters.to_lowercase().contains(&q)));
            if !shown {
                return Some(format!("\"{text}\" isn't shown on {}", name(self.top())));
            }
        }
        if let Some(vars) = expect.get("variable").and_then(Value::as_object) {
            for (var, want) in vars {
                let got = Expr::parse(var, &self.doc.variables).ok().and_then(|e| e.eval(&self.doc.variables, &self.doc.modes_for(self.screen)));
                let Some(got) = got else { return Some(format!("no variable `{var}`")) };
                let want = want.as_str().map_or_else(|| want.to_string(), str::to_string);
                if got.display() != want {
                    return Some(format!("`{var}` is {}, not {want}", got.display()));
                }
            }
        }
        None
    }

    /// One step; what went wrong, if anything.
    fn step(&mut self, step: &Value) -> std::result::Result<(), String> {
        if let Some(what) = step.get("click") {
            let layer = self.find(what).ok_or_else(|| format!("nothing on {} matches {what}", self.label()))?;
            let click = |t: &Trigger| matches!(t, Trigger::OnClick | Trigger::MouseDown | Trigger::MouseUp | Trigger::OnPress);
            return self
                .fire(layer, &click)
                .map(|_| ())
                .ok_or_else(|| format!("{} has no click interaction, nor any layer around it", self.describe(layer)));
        }
        if let Some(key) = step.get("key").and_then(Value::as_str) {
            let want = key.replace(' ', "").to_lowercase();
            let layers = self.visible(self.top());
            let hit = layers.into_iter().find(|l| {
                self.doc.node(*l).is_some_and(|n| {
                    n.interactions.iter().any(|it| matches!(&it.trigger, Trigger::KeyPress { key } if key.replace(' ', "").to_lowercase() == want))
                })
            });
            let fits = |t: &Trigger| matches!(t, Trigger::KeyPress { key } if key.replace(' ', "").to_lowercase() == want);
            return hit.and_then(|l| self.fire(l, &fits)).map(|_| ()).ok_or_else(|| format!("no key {key} interaction on {}", self.label()));
        }
        if let Some(ms) = step.get("wait").and_then(Value::as_u64) {
            return if self.wait(ms) > 0 { Ok(()) } else { Err(format!("nothing on {} runs within {ms} ms", self.label())) };
        }
        if step.get("back").and_then(Value::as_bool) == Some(true) {
            let mut budget = 1;
            self.run(self.top(), &[Action::Back], &mut budget);
            return Ok(());
        }
        if step.get("outside").and_then(Value::as_bool) == Some(true) {
            return match self.overlays.last() {
                Some((_, true)) => {
                    self.overlays.pop();
                    Ok(())
                }
                Some((o, false)) => Err(format!("overlay {} doesn't close on a click outside", self.describe(*o))),
                None => Err("no overlay is open".into()),
            };
        }
        if let Some(expect) = step.get("expect") {
            return self.check(expect).map_or(Ok(()), Err);
        }
        Err("a step is one of click, key, wait, back, outside or expect".into())
    }

    fn describe(&self, id: NodeId) -> String {
        self.doc.node(id).map_or(id.to_string(), |n| format!("{} \"{}\"", id, n.name))
    }

    fn label(&self) -> String {
        self.describe(self.top())
    }
}

fn test(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "proto.test";
    let page = page_of(CMD, s, p)?;
    let steps = get(p, "steps").and_then(Value::as_array).filter(|a| !a.is_empty()).ok_or_else(|| bad(CMD, "`steps` must be a list of steps"))?;
    if steps.len() > MAX_STEPS {
        return Err(bad(CMD, format!("at most {MAX_STEPS} steps")));
    }
    let doc = s.doc()?;
    let screens = doc.top_frames(page);
    let start = match get(p, "start") {
        Some(Value::Number(n)) => screens.iter().copied().find(|f| n.as_u64() == Some(f.0)),
        Some(Value::String(name)) => screens.iter().copied().find(|f| doc.node(*f).is_some_and(|n| n.name.eq_ignore_ascii_case(name))),
        Some(_) => None,
        None => crate::cmd::file::export_html::prototype_start(doc, page).map(|(f, _)| f),
    }
    .ok_or_else(|| bad(CMD, "no start screen: give `start` (a top-level frame of the page, by id or name)"))?;
    let mut copy = doc.clone();
    proto_run::play_interactions(&mut copy);
    let mut player = Player {
        doc: copy,
        screen: start,
        overlays: Vec::new(),
        history: Vec::new(),
        sections: HashMap::new(),
        urls: Vec::new(),
        waited: Vec::new(),
    };
    proto_run::remember_sections(&player.doc, start, &mut player.sections);
    let mut out = Vec::new();
    let mut tally: BTreeMap<bool, usize> = BTreeMap::new();
    for (k, step) in steps.iter().enumerate() {
        let result = player.step(step);
        *tally.entry(result.is_ok()).or_default() += 1;
        let mut r = json!({
            "step": k,
            "ok": result.is_ok(),
            "screen": named(&player.doc, player.screen),
            "overlays": player.overlays.iter().map(|o| named(&player.doc, o.0)).collect::<Vec<_>>(),
        });
        if let Err(e) = result {
            r["error"] = json!(e);
        }
        out.push(r);
    }
    let failed = tally.get(&false).copied().unwrap_or(0);
    Ok(json!({"ok": failed == 0, "passed": tally.get(&true).copied().unwrap_or(0), "failed": failed, "steps": out, "urls": player.urls}))
}
