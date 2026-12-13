//! `design_brief`: the agent's notes of what the open file's design is for and looks like, kept on
//! the portal so later sessions and other agents carry on from them (bidtech://guide/design-brief).
//! It answers with what is missing and the next step for the brief's mode, and the first build of
//! a session is reminded of it once when its core is empty. It advises; it never blocks.

use figcraft_engine::doc::StyleKind;
use serde_json::{Value, json};

use super::Worker;
use crate::brief::{Brief, DesignSystem, FIELDS, MAX_EXTRA, Mode, Source, Via, layer};
use crate::roles::Role;

/// The tools that build: the first of them in a session is reminded of an empty brief.
const BUILDS: &[&str] = &["batch", "create_node", "place_svg", "place_icon", "place_asset", "place_image_url", "import_dom"];

/// The sentence that sends an agent to the brief before it designs.
pub(super) const FIRST: &str = "For a new design request, call design_brief first and follow bidtech://guide/design-brief: gather what the design needs (ask the person, or decide when they won't say), make the design system, then build.";

/// The tool, as `tools/list` offers it.
pub(super) fn tools() -> Vec<Value> {
    let fields: Vec<String> = FIELDS.iter().map(|f| format!("{} ({})", f.key, f.tier.id())).collect();
    vec![json!({
        "name": "design_brief",
        "title": "Design brief",
        "description": format!("The open file's design brief: what the design is for and looks like, kept on the portal for later sessions and other agents. Call it first for any new design request, then follow `next`. Each field remembers its source: user (the person said it), chosen (the person picked one of your options) or assumed (you decided), and `via`: elicitation or form (the person's own answer in a form) or agent (you saved it), or editor (the person edited the \"Design brief\" layer on the design system page, which the portal keeps in step with the brief). `readiness` lists what is missing by tier and whether the file has a design system (the page \"00 · Design System\" that `design.system` makes, or variables, or an older \"Design System\" frame). Modes: guided (default: ask first), autopilot (the person won't be asked: decide, mark it assumed), systematic (they gave a detailed spec: ask only for what is missing; minimal neutral defaults, marked assumed, for the rest). `next.step` goes ask → design-system → build → check → review → done. Pass back `version` from the last answer when you change it: a change from an older version is refused. Fields: {}. Guide: bidtech://guide/design-brief.\n\nExamples: `design_brief {{}}` reads it; `design_brief {{\"set\": {{\"purpose\": \"Kelola kos: kamar, penyewa, tagihan\", \"platform\": \"web\", \"pages\": [\"Beranda\", \"Kamar\", \"Tagihan\"]}}, \"source\": \"user\"}}`; `design_brief {{\"set\": {{\"palette\": {{\"value\": \"Teal tenang: #0F766E, #F0FDFA, aksen #F59E0B\", \"source\": \"chosen\"}}}}, \"asked\": true}}`; `design_brief {{\"mode\": \"autopilot\"}}` when the person says skip or \"terserah\".", fields.join(", ")),
        "inputSchema": {"type": "object", "properties": {
            "set": {"type": "object", "description": "fields to set: a value, {value, source?, note?}, or null to clear (lists: features, pages, references, rules, decisions; text by name: pageContents, components (by page), flows (by flow name: its steps); platform: web|mobile|responsive; designSystem: {status: none|exists|made, frame?}; system: the spec for design.system; built: frame ids by page; review: [{stage check|ux, severity, finding, case?, page?, frame?, status open|fixed|accepted}]; stages: [check, review]). Placeholders (-, tbd, terserah, none) are refused: decide and mark it assumed instead"},
            "source": {"type": "string", "enum": ["user", "chosen", "assumed"], "description": "where the values in `set` came from (default user)"},
            "mode": {"type": "string", "enum": ["guided", "autopilot", "systematic"]},
            "asked": {"type": "boolean", "description": "you asked the person a round of questions"},
            "more": {"type": "boolean", "description": "the person asked for more questions: one more round is allowed past the usual two"},
            "version": {"type": "integer", "description": "the brief's version you read (from the last answer): a change is refused when someone saved it since"},
        }, "additionalProperties": false},
        "annotations": super::annotations("Design brief", false, false),
    })]
}

/// What the document has of a design system: the page `00 · Design System` (what `design.system`
/// makes), its guidelines and components, and an older top-level "Design System" frame.
fn design_system(doc: &figcraft_engine::doc::Document) -> DesignSystem {
    use figcraft_engine::design::system::{GUIDELINES, is_page};
    use figcraft_engine::doc::NodeKind;
    let page = doc.pages.iter().copied().find(|p| doc.node(*p).is_some_and(|n| is_page(&n.name)));
    let under = page.map(|p| doc.subtree(p)).unwrap_or_default();
    let guidelines = under.iter().any(|id| doc.node(*id).is_some_and(|n| n.name == GUIDELINES && matches!(n.kind, NodeKind::Text { .. })));
    let components = under
        .iter()
        .filter(|id| doc.node(**id).is_some_and(|n| matches!(n.kind, NodeKind::ComponentSet { .. } | NodeKind::Component { .. })))
        .filter(|id| {
            !doc.node(**id).and_then(|n| n.parent).and_then(|p| doc.node(p)).is_some_and(|p| matches!(p.kind, NodeKind::ComponentSet { .. }))
        })
        .count();
    let frame = doc.pages.iter().flat_map(|p| doc.top_frames(*p)).find(|f| {
        doc.node(*f).is_some_and(|n| {
            let name = n.name.to_lowercase();
            name.contains("design system") || name.contains("sistem desain") || name.contains("design-system")
        })
    });
    DesignSystem {
        variables: doc.variables.variables.len(),
        text_styles: doc.styles.iter().filter(|s| matches!(s.kind, StyleKind::Text { .. })).count(),
        paint_styles: doc.styles.iter().filter(|s| matches!(s.kind, StyleKind::Paint { .. })).count(),
        page: page.map(|p| p.0),
        guidelines,
        components,
        frame: frame.map(|f| f.0),
        screens: doc
            .pages
            .iter()
            .filter(|p| Some(**p) != page)
            .flat_map(|p| doc.top_frames(*p))
            .filter_map(|f| doc.node(f).map(|n| (f.0, n.name.clone())))
            .collect(),
    }
}

/// The brief's layer: its id and Markdown.
type Layer = (u64, String);

fn hash(text: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn db_err(e: impl std::fmt::Display) -> String {
    format!("the portal couldn't do that: {e}")
}

impl Worker {
    /// The person's access to the open file, and the file.
    pub(super) fn brief_access(&self) -> Result<(String, Role), String> {
        let file = self.file.clone().ok_or("Open a file first")?;
        let role = self.app.db.file_role(self.user, &file).map_err(db_err)?.ok_or("You can't open this file any more")?;
        Ok((file, role))
    }

    /// The open file's brief.
    pub(super) fn load_brief(&self, file: &str) -> Result<Brief, String> {
        Ok(Brief::from_row(self.app.db.brief(file).map_err(db_err)?.as_ref()))
    }

    /// Keep `brief` as the open file's, and say who changed what in the audit log.
    /// Refused when someone saved it since it was read (`brief.version`).
    pub(super) fn save_brief(&self, file: &str, brief: &mut Brief, what: &str) -> Result<(), String> {
        let kept =
            self.app.db.put_brief(file, brief.mode.id(), (brief.rounds, brief.extra), &brief.data(), self.user, brief.version).map_err(db_err)?;
        if !kept {
            return Err("Someone changed the design brief while you did: read it again with design_brief {} and redo your change on top".into());
        }
        brief.version += 1;
        self.app.db.audit(Some(self.user), "design brief changed", file, what).map_err(db_err)
    }

    /// The "Design brief" layer on the design system page: (page, layer id and Markdown if there).
    fn brief_layer(&self, brief: &Brief) -> Result<Option<(u64, Option<Layer>)>, String> {
        use figcraft_engine::design::system::is_page;
        let h = self.headless.borrow();
        let doc = h.session.doc().map_err(|e| e.to_string())?;
        let Some(page) = doc.pages.iter().copied().find(|p| doc.node(*p).is_some_and(|n| is_page(&n.name))) else { return Ok(None) };
        let known = brief.layer.as_ref().and_then(|l| l["id"].as_u64());
        let under = doc.subtree(page);
        let found = known
            .filter(|id| under.iter().any(|n| n.0 == *id))
            .or_else(|| under.iter().find(|n| doc.node(**n).is_some_and(|n| n.name == layer::LAYER && n.markdown.is_some())).map(|n| n.0))
            .and_then(|id| Some((id, doc.node(figcraft_engine::doc::NodeId(id))?.markdown.as_ref()?.to_string())));
        Ok(Some((page.0, found)))
    }

    /// Fields a person changed in the brief's layer since the portal last wrote it, set as theirs.
    fn adopt_layer(&mut self, brief: &mut Brief) -> Result<Vec<String>, String> {
        let Some((_, Some((_, markdown)))) = self.brief_layer(brief)? else { return Ok(Vec::new()) };
        let written = brief.layer.as_ref().and_then(|l| l["hash"].as_str().map(str::to_string));
        if written.is_none() || written.as_deref() == Some(hash(&markdown).as_str()) {
            return Ok(Vec::new());
        }
        let changes = layer::changes(brief, &markdown);
        if changes.is_empty() {
            return Ok(Vec::new());
        }
        brief.set(&changes, Source::User, Via::Editor)
    }

    /// Write the brief into its layer when the layer says something else (made on the design
    /// system page once there is one). True when the layer changed.
    fn write_layer(&mut self, brief: &mut Brief) -> Result<bool, String> {
        let Some((page, found)) = self.brief_layer(brief)? else { return Ok(false) };
        let text = layer::render(brief);
        let id = match found {
            Some((id, md)) if md == text => id,
            Some((id, _)) => {
                self.exec("node.set", &json!({"ids": [id], "props": {"markdown": text}}))?;
                id
            }
            None => {
                let made = self.exec(
                    "node.create",
                    &json!({"type": "document", "name": layer::LAYER, "parent": page, "x": -1100, "y": 0, "width": 480, "markdown": text, "select": false}),
                )?;
                made["id"].as_u64().ok_or("the brief layer wasn't made")?
            }
        };
        let meta = json!({"id": id, "hash": hash(&text)});
        let changed = brief.layer.as_ref() != Some(&meta);
        brief.layer = Some(meta);
        Ok(changed)
    }

    /// The open file's design system, read from the document.
    pub(super) fn design_system(&self) -> Result<DesignSystem, String> {
        let h = self.headless.borrow();
        let doc = h.session.doc().map_err(|e| e.to_string())?;
        Ok(design_system(doc))
    }

    pub(super) fn design_brief(&mut self, args: &Value) -> Result<Value, String> {
        let (file, role) = self.brief_access()?;
        let mut brief = self.load_brief(&file)?;
        let changes = args.get("set").filter(|v| !v.is_null());
        let mode = args.get("mode").and_then(Value::as_str);
        let asked = args.get("asked").and_then(Value::as_bool) == Some(true);
        let more = args.get("more").and_then(Value::as_bool) == Some(true);
        if let Some(v) = args.get("version").filter(|v| !v.is_null()) {
            let v = v.as_i64().ok_or("`version` is the number design_brief returned")?;
            if v != brief.version {
                let mut out = brief.report(&self.design_system()?);
                out["refused"] = json!(format!(
                    "The brief is at version {} now, not {v}: someone changed it since you read it. Here it is as it is: redo your change on top, with this version.",
                    brief.version
                ));
                return Ok(out);
            }
        }
        let mut changed: Vec<String> = Vec::new();
        let mut notes: Vec<String> = Vec::new();
        // What the person wrote in the brief's layer in the editor comes first, as theirs.
        let mut layer_changed = false;
        if role.can_edit() {
            match self.adopt_layer(&mut brief) {
                Ok(keys) if !keys.is_empty() => {
                    notes.push(format!("The person edited the design brief in the editor: {} (kept as theirs).", keys.join(", ")));
                    changed.extend(keys);
                    layer_changed = true;
                }
                Ok(_) => {}
                Err(e) => notes.push(format!("The person's edit of the brief layer couldn't be read: {e}. Ask them about it.")),
            }
        }
        if changes.is_some() || mode.is_some() || asked || more {
            if !role.can_edit() {
                return Err("Only the file's editors and owners change its design brief; you may read it".into());
            }
            if let Some(m) = mode {
                brief.mode = Mode::parse(m).ok_or_else(|| format!("`mode` is guided, autopilot or systematic, not `{m}`"))?;
                changed.push("mode".into());
            }
            if let Some(c) = changes {
                let c = c.as_object().ok_or("`set` is an object of fields")?;
                let source = match args.get("source").and_then(Value::as_str) {
                    None => Source::User,
                    Some(s) => Source::parse(s).ok_or_else(|| format!("`source` is user, chosen or assumed, not `{s}`"))?,
                };
                changed.extend(brief.set(c, source, Via::Agent)?);
            }
            if more {
                if brief.ask_more() {
                    changed.push("roundsAllowed".into());
                } else {
                    notes.push(format!("The person already had {MAX_EXTRA} more rounds: decide the rest yourself and mark it assumed."));
                }
            }
            if asked {
                brief.rounds += 1;
                changed.push("rounds".into());
            }
        }
        if role.can_edit() {
            layer_changed |= self.write_layer(&mut brief)?;
        }
        if !changed.is_empty() || layer_changed {
            self.save_brief(&file, &mut brief, &changed.join(", "))?;
        }
        let mut out = brief.report(&self.design_system()?);
        if let Some(l) = &brief.layer {
            out["layer"] = l["id"].clone();
        }
        if !changed.is_empty() {
            out["changed"] = json!(changed);
        }
        if !notes.is_empty() {
            out["notes"] = json!(notes);
        }
        Ok(out)
    }

    /// The reminder for the first build of this session in the open file, when its brief's core
    /// is empty and it isn't systematic: once per file and session.
    pub(super) fn brief_hint(&mut self, tool: &str) -> Option<String> {
        if !BUILDS.contains(&tool) {
            return None;
        }
        let file = self.file.clone()?;
        if !self.brief_hinted.insert(file.clone()) {
            return None;
        }
        let brief = self.load_brief(&file).ok()?;
        let empty = brief.missing(crate::brief::Tier::Core).len() == FIELDS.iter().filter(|f| f.tier == crate::brief::Tier::Core).count();
        (empty && brief.mode != Mode::Systematic).then(|| {
            "This file has no design brief yet. If this is a new design, call design_brief and follow bidtech://guide/design-brief before building further (ask the person what it is for and who uses it, or decide when they won't say; make the design system first). Ignore this if you are only changing an existing design.".to_string()
        })
    }
}
