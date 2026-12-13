//! A design brief: what a design is for and looks like, as agents gather it before they build
//! (bidtech://guide/design-brief). Each field remembers where its value came from: the person
//! said it, chose it from options, or the agent assumed it. The brief also says what is missing
//! and what to do next for its mode: ask (guided), decide (autopilot) or ask only for what is
//! missing without inventing (systematic). Nothing here blocks building: it advises.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use crate::db::BriefRow;

pub mod layer;

/// Where the brief keeps, in its stored data, the layer it last wrote: `{id, hash}`.
const LAYER_KEY: &str = "_layer";

/// How the agent gathers what the brief lacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Ask first, with options when the person can't say (the default).
    Guided,
    /// The person doesn't want to be asked: decide, and mark it assumed.
    Autopilot,
    /// The person gave a detailed specification: ask only for what is missing, invent nothing.
    Systematic,
}

impl Mode {
    pub fn parse(s: &str) -> Option<Mode> {
        match s {
            "guided" => Some(Mode::Guided),
            "autopilot" => Some(Mode::Autopilot),
            "systematic" => Some(Mode::Systematic),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Mode::Guided => "guided",
            Mode::Autopilot => "autopilot",
            Mode::Systematic => "systematic",
        }
    }
}

/// Where a field's value came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The person said it.
    User,
    /// The person chose it from options.
    Chosen,
    /// The agent decided it.
    Assumed,
}

impl Source {
    pub fn parse(s: &str) -> Option<Source> {
        match s {
            "user" => Some(Source::User),
            "chosen" => Some(Source::Chosen),
            "assumed" => Some(Source::Assumed),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Source::User => "user",
            Source::Chosen => "chosen",
            Source::Assumed => "assumed",
        }
    }
}

/// How an answer reached the brief: the person's own form (elicitation or the portal's form),
/// so it is theirs for certain, or the agent's report of what was said in the chat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Via {
    /// The client drew the questions and returned the person's answers.
    Elicitation,
    /// The portal's form in the chat.
    Form,
    /// The agent saved it with `design_brief`.
    Agent,
    /// The person edited the "Design brief" layer in the editor.
    Editor,
}

impl Via {
    pub fn id(self) -> &'static str {
        match self {
            Via::Elicitation => "elicitation",
            Via::Form => "form",
            Via::Agent => "agent",
            Via::Editor => "editor",
        }
    }
}

/// How much a field matters before building.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    /// Without these the design has no direction: ask, or decide.
    Core,
    /// The look: offer options.
    Identity,
    /// The agent may draft these itself and show them.
    Detail,
    /// What happened after gathering, kept by the agent as it works: which frames each page is,
    /// what the checks and the review found, and what it decided on its own. Never asked.
    Lifecycle,
}

impl Tier {
    pub fn id(self) -> &'static str {
        match self {
            Tier::Core => "core",
            Tier::Identity => "identity",
            Tier::Detail => "detail",
            Tier::Lifecycle => "lifecycle",
        }
    }
}

/// What a field holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Text,
    Platform,
    List,
    /// Text by name (a page's contents by page).
    Map,
    DesignSystem,
    /// Any JSON object (the design system spec `design.system` takes).
    Object,
    /// Frame ids by page name.
    Built,
    /// Findings of the checks and the review.
    Review,
    /// A list of the lifecycle stages done: check, review.
    Stages,
}

/// A field of the brief.
pub struct Field {
    pub key: &'static str,
    pub tier: Tier,
    kind: Kind,
    /// What to find out, for the agent to ask in the person's words.
    pub intent: &'static str,
}

impl Field {
    /// Whether the field holds a list (an answer's choices become its items).
    pub fn takes_list(&self) -> bool {
        self.kind == Kind::List
    }

    /// The value `set` takes for the field, as the tool's description shows it.
    pub fn shape(&self) -> &'static str {
        match (self.kind, self.key) {
            (Kind::Text, _) => "text",
            (Kind::Platform, _) => "web|mobile|responsive",
            (Kind::List, _) => "[text]",
            (Kind::Map, "flows") => "{flow name: \"Screen → Screen → …\"}",
            (Kind::Map, _) => "{page name: text}",
            (Kind::DesignSystem, _) => "{status: none|exists|made, frame?: id}",
            (Kind::Object, _) => "{the spec design.system takes: primary, accent, neutral, headingFont, bodyFont, radius, spacing, modes, …}",
            (Kind::Built, _) => "{page name: [frame id]}",
            (Kind::Review, _) => {
                "[{stage: check|ux, severity: high|medium|low, finding: text, case?: text, page?: name, frame?: id, status?: open|fixed|accepted}]"
            }
            (Kind::Stages, _) => "[check|review]",
        }
    }

    /// Whether a question can fill the field (text, a list, or the platform).
    pub fn askable(&self) -> bool {
        self.tier != Tier::Lifecycle && matches!(self.kind, Kind::Text | Kind::List | Kind::Platform)
    }
}

/// Every field, in the order they are asked.
pub const FIELDS: &[Field] = &[
    Field {
        key: "purpose",
        tier: Tier::Core,
        kind: Kind::Text,
        intent: "what the app is for: the problem it solves and the main thing people do in it",
    },
    Field {
        key: "audience",
        tier: Tier::Core,
        kind: Kind::Text,
        intent: "who uses it: their role, how familiar they are with apps, where and on what they use it",
    },
    Field { key: "platform", tier: Tier::Core, kind: Kind::Platform, intent: "web, mobile, or responsive (both)" },
    Field {
        key: "features",
        tier: Tier::Core,
        kind: Kind::List,
        intent: "the key features: what people can do in it, the ones that make it worth using first",
    },
    Field { key: "pages", tier: Tier::Core, kind: Kind::List, intent: "the screens or pages to design" },
    Field { key: "appName", tier: Tier::Identity, kind: Kind::Text, intent: "the app's name" },
    Field {
        key: "logo",
        tier: Tier::Identity,
        kind: Kind::Text,
        intent: "whether there is a logo (an asset to place, a description, or none: a wordmark is made)",
    },
    Field {
        key: "palette",
        tier: Tier::Identity,
        kind: Kind::Text,
        intent: "the colours: a primary, an accent, neutrals and status colours, with hex codes and the feeling they give",
    },
    Field { key: "fonts", tier: Tier::Identity, kind: Kind::Text, intent: "the typefaces for headings and text" },
    Field {
        key: "style",
        tier: Tier::Identity,
        kind: Kind::Text,
        intent: "the design style: e.g. clean and calm, bold and colourful, dense and data-heavy, soft and friendly",
    },
    Field { key: "references", tier: Tier::Identity, kind: Kind::List, intent: "apps or sites to take after (or none)" },
    Field { key: "pageContents", tier: Tier::Detail, kind: Kind::Map, intent: "what each page shows, by page" },
    Field {
        key: "layouts",
        tier: Tier::Detail,
        kind: Kind::Text,
        intent: "the layout: e.g. a sidebar and a top bar, cards in a grid, a table with filters",
    },
    Field { key: "components", tier: Tier::Detail, kind: Kind::Map, intent: "the components each page uses, by page" },
    Field {
        key: "flows",
        tier: Tier::Detail,
        kind: Kind::Map,
        intent: "the main flows, by name: their steps from screen to screen (e.g. \"Bayar tagihan\": \"Beranda → Tagihan → Bayar → Berhasil\")",
    },
    Field {
        key: "rules",
        tier: Tier::Detail,
        kind: Kind::List,
        intent: "rules and don'ts: what the design must always or never do (brand, legal, content, taste)",
    },
    Field {
        key: "usability",
        tier: Tier::Detail,
        kind: Kind::Text,
        intent: "comfort of use: accessibility needs, density, language and reading level, devices and conditions people use it in",
    },
    Field {
        key: "language",
        tier: Tier::Detail,
        kind: Kind::Text,
        intent: "the person's language, for the design's copy and for the brief people read: id, en, …",
    },
    Field {
        key: "designSystem",
        tier: Tier::Detail,
        kind: Kind::DesignSystem,
        intent: "an existing design system to follow (none, exists, or made, and the frame that shows it)",
    },
    Field {
        key: "system",
        tier: Tier::Detail,
        kind: Kind::Object,
        intent: "the design system spec given to design.system (primary, accent, neutral, headingFont, bodyFont, radius, modes…), from the palette, fonts and style",
    },
    Field { key: "built", tier: Tier::Lifecycle, kind: Kind::Built, intent: "the frames that are each page, by page name" },
    Field {
        key: "review",
        tier: Tier::Lifecycle,
        kind: Kind::Review,
        intent: "what the checks and the review found: [{stage check|ux, severity high|medium|low, finding, case?, page?, frame?, status open|fixed|accepted}]",
    },
    Field { key: "stages", tier: Tier::Lifecycle, kind: Kind::Stages, intent: "the stages done after building: check, review" },
    Field {
        key: "decisions",
        tier: Tier::Lifecycle,
        kind: Kind::List,
        intent: "what you decided on your own while building, for the person to curate",
    },
];

/// Answers that say nothing: they don't fill a field.
const PLACEHOLDERS: &[&str] = &[
    "-",
    "--",
    "?",
    "...",
    "…",
    "tbd",
    "todo",
    "n/a",
    "na",
    "terserah",
    "bebas",
    "apa saja",
    "apa aja",
    "whatever",
    "anything",
    "any",
    "up to you",
    "you decide",
    "kamu saja",
    "kamu yang tentukan",
    "none",
    "tidak ada",
    "nggak ada",
    "gak ada",
    "kosong",
    "belum",
    "nanti",
];
/// Fields where "none" is an answer (no logo: a wordmark is made; no references; no special rules).
const NONE_OK: &[&str] = &["logo", "references", "rules"];
/// The most findings the review keeps.
pub const MAX_FINDINGS: usize = 100;
/// The largest design system spec kept.
const MAX_SYSTEM: usize = 4000;

/// The most text one field holds.
pub const MAX_TEXT: usize = 2000;
/// The most items a list (or a map) holds.
pub const MAX_ITEMS: usize = 30;
/// The longest note on a field.
pub const MAX_NOTE: usize = 500;
/// The largest a brief is stored.
pub const MAX_BYTES: usize = 64 * 1024;
/// Rounds of questions in guided mode before the rest is assumed, unless the person asks for more.
pub const MAX_ROUNDS: i64 = 2;
/// The most rounds a person can ask for past [`MAX_ROUNDS`].
pub const MAX_EXTRA: i64 = 3;
/// Questions in one round.
pub const ROUND_QUESTIONS: usize = 5;

pub fn field(key: &str) -> Option<&'static Field> {
    FIELDS.iter().find(|f| f.key == key)
}

/// What a file has of a design system, read from the document.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DesignSystem {
    pub variables: usize,
    pub text_styles: usize,
    pub paint_styles: usize,
    /// The page `00 · Design System`.
    pub page: Option<u64>,
    /// Whether that page has its "Design guidelines" text.
    pub guidelines: bool,
    /// Components and component sets on that page.
    pub components: usize,
    /// An older top-level frame named like "Design System".
    pub frame: Option<u64>,
    /// The top-level frames on the other pages: (id, name).
    pub screens: Vec<(u64, String)>,
}

/// Whether a frame named `frame` is the page `page`: "Beranda — Desktop" is "Beranda".
fn named_like(frame: &str, page: &str) -> bool {
    let words =
        |s: &str| -> Vec<String> { s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect() };
    let (f, p) = (words(frame), words(page));
    !p.is_empty() && f.windows(p.len()).any(|w| w == p.as_slice())
}

impl DesignSystem {
    /// Whether the file has one to build with: the page, variables or an older frame.
    pub fn present(&self) -> bool {
        self.page.is_some() || self.variables > 0 || self.frame.is_some()
    }

    fn to_json(&self) -> Value {
        json!({"present": self.present(), "page": self.page, "guidelines": self.guidelines, "components": self.components,
            "variables": self.variables, "textStyles": self.text_styles, "paintStyles": self.paint_styles, "frame": self.frame})
    }
}

/// A file's brief.
#[derive(Clone, Debug, PartialEq)]
pub struct Brief {
    pub mode: Mode,
    pub rounds: i64,
    /// Rounds the person asked for past [`MAX_ROUNDS`] ("ask me more").
    pub extra: i64,
    /// By key: `{value, source, note?}`.
    pub fields: BTreeMap<String, Value>,
    /// Counts the times it was saved: a change made from an older version is refused, so two
    /// agents don't overwrite each other.
    pub version: i64,
    /// The "Design brief" layer last written: `{id, hash}` of its Markdown.
    pub layer: Option<Value>,
}

impl Default for Brief {
    fn default() -> Self {
        Brief { mode: Mode::Guided, rounds: 0, extra: 0, fields: BTreeMap::new(), version: 0, layer: None }
    }
}

impl Brief {
    /// The brief stored as `row` (an empty one when there is none, or it can't be read).
    pub fn from_row(row: Option<&BriefRow>) -> Brief {
        let Some(row) = row else { return Brief::default() };
        let mut fields = serde_json::from_str::<BTreeMap<String, Value>>(&row.data).unwrap_or_default();
        let layer = fields.remove(LAYER_KEY);
        Brief {
            mode: Mode::parse(&row.mode).unwrap_or(Mode::Guided),
            rounds: row.rounds.max(0),
            extra: row.extra.clamp(0, MAX_EXTRA),
            fields,
            version: row.version,
            layer,
        }
    }

    /// The person asked for another round of questions: allowed past [`MAX_ROUNDS`], up to
    /// [`MAX_EXTRA`] times. False when they already had all of those.
    pub fn ask_more(&mut self) -> bool {
        if self.extra >= MAX_EXTRA {
            return false;
        }
        self.extra += 1;
        true
    }

    /// Whether guided questions are used up (the rest is then assumed).
    pub fn rounds_done(&self) -> bool {
        self.rounds >= MAX_ROUNDS + self.extra
    }

    /// The fields as stored.
    pub fn data(&self) -> String {
        let mut all = self.fields.clone();
        if let Some(l) = &self.layer {
            all.insert(LAYER_KEY.into(), l.clone());
        }
        serde_json::to_string(&all).unwrap_or_else(|_| "{}".into())
    }

    /// Set the fields `changes` names, from `source` unless a change says its own, each marked as
    /// reaching the brief `via`. A change is a value, `{value, source?, note?}`, or null (clears
    /// the field). All are checked before any is set: one that fails changes nothing. Returns the
    /// keys set or cleared.
    pub fn set(&mut self, changes: &Map<String, Value>, source: Source, via: Via) -> Result<Vec<String>, String> {
        let mut next = self.fields.clone();
        let mut done = Vec::new();
        for (key, change) in changes {
            let f = field(key).ok_or_else(|| {
                format!("`{key}` isn't a brief field; the fields are {}", FIELDS.iter().map(|f| f.key).collect::<Vec<_>>().join(", "))
            })?;
            let (value, source, note) = match change {
                Value::Object(o) if o.contains_key("value") => {
                    let s = match o.get("source").and_then(Value::as_str) {
                        None => source,
                        Some(s) => Source::parse(s).ok_or_else(|| format!("`{key}`: source is user, chosen or assumed, not `{s}`"))?,
                    };
                    let note = match o.get("note") {
                        None | Some(Value::Null) => None,
                        Some(Value::String(n)) if n.chars().count() <= MAX_NOTE => Some(n.trim().to_string()).filter(|n| !n.is_empty()),
                        Some(_) => return Err(format!("`{key}`: a note is text of at most {MAX_NOTE} characters")),
                    };
                    (o.get("value").cloned().unwrap_or(Value::Null), s, note)
                }
                v => (v.clone(), source, None),
            };
            match clean(f, value).map_err(|e| format!("`{key}`: {e}"))? {
                None => {
                    next.remove(key);
                }
                Some(v) => {
                    let mut entry = json!({"value": v, "source": source.id(), "via": via.id()});
                    if let Some(n) = note {
                        entry["note"] = json!(n);
                    }
                    next.insert(key.clone(), entry);
                }
            }
            done.push(key.clone());
        }
        let size = serde_json::to_string(&next).map(|s| s.len()).unwrap_or(usize::MAX);
        if size > MAX_BYTES {
            return Err(format!("the brief would be {size} bytes, over {MAX_BYTES}: keep fields short"));
        }
        self.fields = next;
        Ok(done)
    }

    /// The keys of `tier` with no value yet.
    pub fn missing(&self, tier: Tier) -> Vec<&'static str> {
        FIELDS.iter().filter(|f| f.tier == tier && !self.fields.contains_key(f.key)).map(|f| f.key).collect()
    }

    /// Whether there is enough to design well: the core, and (unless systematic) the identity.
    pub fn ready(&self) -> bool {
        self.missing(Tier::Core).is_empty() && (self.mode == Mode::Systematic || self.missing(Tier::Identity).is_empty())
    }

    /// The brief's pages no frame is saved for or named like.
    fn unbuilt(&self, ds: &DesignSystem) -> Vec<String> {
        let built = self.fields.get("built").map(|b| &b["value"]);
        let pages: Vec<String> = self
            .fields
            .get("pages")
            .and_then(|p| p["value"].as_array())
            .into_iter()
            .flatten()
            .filter_map(|p| p.as_str().map(str::to_string))
            .collect();
        pages.into_iter().filter(|p| built.and_then(|b| b.get(p)).is_none() && !ds.screens.iter().any(|(_, name)| named_like(name, p))).collect()
    }

    /// The frames of the built pages: saved, or named like a page.
    fn built_frames(&self, ds: &DesignSystem) -> Vec<u64> {
        let mut out: Vec<u64> = self
            .fields
            .get("built")
            .and_then(|b| b["value"].as_object())
            .into_iter()
            .flatten()
            .flat_map(|(_, ids)| ids.as_array().into_iter().flatten().filter_map(Value::as_u64))
            .collect();
        let pages: Vec<&str> = self.fields.get("pages").and_then(|p| p["value"].as_array()).into_iter().flatten().filter_map(Value::as_str).collect();
        out.extend(ds.screens.iter().filter(|(_, name)| pages.iter().any(|p| named_like(name, p))).map(|(id, _)| *id));
        out.sort_unstable();
        out.dedup();
        out
    }

    fn findings(&self) -> Vec<Value> {
        self.fields.get("review").and_then(|r| r["value"].as_array()).cloned().unwrap_or_default()
    }

    fn stage_done(&self, stage: &str) -> bool {
        self.fields.get("stages").and_then(|s| s["value"].as_array()).is_some_and(|s| s.iter().any(|x| x == stage))
    }

    /// The language the brief is written in for people: its `language` field, else the design
    /// system spec's, else English.
    pub fn lang(&self) -> crate::i18n::Lang {
        let said = self.fields.get("language").and_then(|v| v["value"].as_str());
        let spec = self.fields.get("system").and_then(|v| v["value"]["language"].as_str());
        match said.or(spec).map(|l| l.trim().to_lowercase()) {
            Some(l) if l == "id" || l == "in" || l.starts_with("id-") || l.starts_with("id_") || l.contains("indonesia") => crate::i18n::Lang::Id,
            _ => crate::i18n::Lang::En,
        }
    }

    /// The fields that were assumed rather than said or chosen.
    pub fn assumed(&self) -> Vec<&str> {
        self.fields.iter().filter(|(_, v)| v["source"] == "assumed").map(|(k, _)| k.as_str()).collect()
    }

    /// The brief by tier, with what is missing and the next step.
    pub fn report(&self, ds: &DesignSystem) -> Value {
        let mut tiers = Map::new();
        for tier in [Tier::Core, Tier::Identity, Tier::Detail, Tier::Lifecycle] {
            let mut t = Map::new();
            for f in FIELDS.iter().filter(|f| f.tier == tier) {
                if let Some(v) = self.fields.get(f.key) {
                    t.insert(f.key.into(), v.clone());
                }
            }
            tiers.insert(tier.id().into(), Value::Object(t));
        }
        json!({
            "mode": self.mode.id(),
            "version": self.version,
            "rounds": self.rounds,
            "roundsAllowed": MAX_ROUNDS + self.extra,
            "brief": tiers,
            "readiness": {
                "ready": self.ready(),
                "missing": {"core": self.missing(Tier::Core), "identity": self.missing(Tier::Identity), "detail": self.missing(Tier::Detail)},
                "assumed": self.assumed(),
                "designSystem": ds.to_json(),
            },
            "next": self.next(ds),
        })
    }

    /// What the agent does next, for this brief's mode.
    pub fn next(&self, ds: &DesignSystem) -> Value {
        let core = self.missing(Tier::Core);
        let identity = self.missing(Tier::Identity);
        let ask = |keys: &[&'static str]| -> Vec<Value> {
            keys.iter()
                .take(ROUND_QUESTIONS)
                .filter_map(|k| field(k))
                .map(|f| json!({"field": f.key, "tier": f.tier.id(), "intent": f.intent}))
                .collect()
        };
        if !self.ready() {
            let open: Vec<&'static str> = core.iter().chain(identity.iter()).copied().collect();
            return match self.mode {
                Mode::Guided if self.rounds_done() => json!({
                    "step": "assume",
                    "say": "The rounds of questions are used up: decide the rest yourself at the highest standard, save it with source \"assumed\", and start. List what you assumed in your summary. Only if the person asks for more questions, call design_brief {more: true} and ask another round.",
                    "fields": open,
                }),
                Mode::Guided => {
                    let first: Vec<&'static str> = if core.is_empty() { identity.clone() } else { core.clone() };
                    json!({
                        "step": "ask",
                        "say": "Ask the person these, in their language: at most 5 at once, each with 3-4 concrete, clearly different options and room for their own answer. Use your own question form if you have one, else ask_user. Save the answers with design_brief {set, source} and {asked: true}. Switch to autopilot only when the person says so (skip, you decide); a form they closed is not that: ask in the chat instead. If they want more questions than the rounds allow, call design_brief {more: true}.",
                        "ask": ask(&first),
                    })
                }
                Mode::Autopilot => json!({
                    "step": "decide",
                    "say": "Decide these yourself at the highest standard (realistic for the person's context), save them with source \"assumed\", and list them in your summary for the person to curate.",
                    "fields": open,
                }),
                Mode::Systematic => json!({
                    "step": "ask-missing",
                    "say": "Ask only for these; invent no features, pages or content. What they leave open gets minimal neutral defaults, saved with source assumed: say which in your summary.",
                    "ask": ask(&core),
                }),
            };
        }
        if ds.page.is_none() || ds.components == 0 {
            let say = if ds.page.is_none() && ds.frame.is_some() {
                "The file has an older \"Design System\" frame. Make the system page from it: run_command design.system {spec} with the colours, fonts and shape it uses (bidtech://guide/design-brief, \"Design system\"), then design.components; move anything the frame has beyond that onto the page \"00 · Design System\", and bind the screens to the variables."
            } else if ds.page.is_none() {
                "Make the design system first, from the brief: run_command design.system {spec: {product, primary, accent, neutral, headingFont, bodyFont, radius, modes, ...}} (one step: the page \"00 · Design System\", colour, size and text variables, styles and guidelines; it keeps what the file already has), then run_command design.components for the base button, input and card. Guide: bidtech://guide/design-brief, \"Design system\"."
            } else {
                "The design system page has no components yet: run_command design.components (button, input and card bound to the Theme and Sizes variables), then build."
            };
            return json!({"step": "design-system", "say": say});
        }
        let unbuilt = self.unbuilt(ds);
        if !unbuilt.is_empty() {
            let say = match self.mode {
                Mode::Systematic => {
                    "Build exactly the screens and contents the spec lists, with the design system's variables, text styles and components; add nothing it doesn't ask for (offer extra states or screens in your summary instead). Where the spec leaves something open, use minimal neutral defaults and save them with source assumed. Save each page's frames with design_brief {set: {built: {page: [frame ids]}}}; a frame named like the page counts by itself."
                }
                _ => {
                    "Build these pages with the design system's variables, text styles and components, realistic content and every state (empty, error, loading). Save each page's frames (design_brief {set: {built: {page: [frame ids]}}}; a frame named like the page counts by itself), the contents, layouts and components you chose (pageContents, layouts, components, source assumed), and what you decided on your own (decisions)."
                }
            };
            return json!({"step": "build", "say": say, "pages": unbuilt});
        }
        let open = |stage: &str| -> Vec<Value> {
            self.findings().into_iter().filter(|f| f["stage"] == stage && f["status"] == "open" && f["severity"] == "high").collect()
        };
        let frames = self.built_frames(ds);
        if !self.stage_done("check") || !open("check").is_empty() {
            return json!({
                "step": "check",
                "say": "Check the built screens: run_command design.audit {ids: frames, minSeverity: \"medium\"} and run_command proto.check {} (links, dead ends, overlays without close, states that never switch). Fix what design.fix can (design.fix {ids: frames}), fix the rest yourself, look at each screen with a screenshot, and save what you found with design_brief {set: {review: [{stage: \"check\", severity, finding, page?, frame?, status}]}} (the whole list each time). When nothing high is open, set stages [\"check\"].",
                "frames": frames,
                "open": open("check"),
            });
        }
        if !self.stage_done("review") || !open("ux").is_empty() {
            return json!({
                "step": "review",
                "say": "Review the experience as the person's users: go through each flow step by step (flows; else the pages in order) and each page's cases: empty, error, loading, long text, first use, no permission, slow network. Hold them against the brief's purpose, audience, rules and don'ts and usability. Critique like a senior designer, fix what falls short, and save the findings in review with stage \"ux\" and their status. When nothing high is open, set stages [\"check\", \"review\"].",
                "flows": self.fields.get("flows").map(|v| v["value"].clone()),
                "open": open("ux"),
            });
        }
        json!({
            "step": "done",
            "say": "Done: summarise for the person what they said, what they chose, what you assumed (readiness.assumed and decisions), and what the check and the review found and fixed, so they can curate it.",
        })
    }
}

/// `v` as field `f` keeps it; None clears the field.
fn clean(f: &Field, v: Value) -> Result<Option<Value>, String> {
    let text = |s: &str| -> Result<Option<String>, String> {
        let s = s.trim();
        if s.chars().count() > MAX_TEXT {
            return Err(format!("at most {MAX_TEXT} characters"));
        }
        if is_placeholder(s) {
            if NONE_OK.contains(&f.key) && is_none(s) {
                return Ok(Some("none".into()));
            }
            return Err(format!(
                "`{s}` doesn't answer it. If the person left it to you, decide it yourself and save it with source assumed; if they said nothing yet, leave it out"
            ));
        }
        Ok(Some(s.to_string()).filter(|s| !s.is_empty()))
    };
    match (f.kind, v) {
        (_, Value::Null) => Ok(None),
        (Kind::Text, Value::String(s)) => Ok(text(&s)?.map(Value::String)),
        (Kind::Text, _) => Err("give text".into()),
        (Kind::Platform, Value::String(s)) => match s.trim() {
            p @ ("web" | "mobile" | "responsive") => Ok(Some(json!(p))),
            p => Err(format!("web, mobile or responsive, not `{p}`")),
        },
        (Kind::Platform, _) => Err("web, mobile or responsive".into()),
        (Kind::List, Value::String(s)) => Ok(text(&s)?.map(|s| json!([s]))),
        (Kind::List, Value::Array(items)) => {
            if items.len() > MAX_ITEMS {
                return Err(format!("at most {MAX_ITEMS} items"));
            }
            let mut out = Vec::new();
            for i in items {
                let Value::String(s) = i else { return Err("a list of text".into()) };
                if let Some(s) = text(&s)? {
                    out.push(Value::String(s));
                }
            }
            Ok(Some(Value::Array(out)).filter(|a| a.as_array().is_some_and(|a| !a.is_empty())))
        }
        (Kind::List, _) => Err("a list of text".into()),
        (Kind::Map, Value::Object(o)) => {
            if o.len() > MAX_ITEMS {
                return Err(format!("at most {MAX_ITEMS} entries"));
            }
            let mut out = Map::new();
            for (k, v) in o {
                let k = k.trim();
                if k.is_empty() || k.chars().count() > 200 {
                    return Err("each entry is named by a page name of at most 200 characters".into());
                }
                let Value::String(s) = v else { return Err("each page's contents is text".into()) };
                if let Some(s) = text(&s)? {
                    out.insert(k.to_string(), Value::String(s));
                }
            }
            Ok(Some(Value::Object(out)).filter(|o| o.as_object().is_some_and(|o| !o.is_empty())))
        }
        (Kind::Map, _) => Err("an object of text by page name".into()),
        (Kind::DesignSystem, Value::Object(o)) => {
            let status = match o.get("status").and_then(Value::as_str) {
                Some(s @ ("none" | "exists" | "made")) => s,
                _ => return Err("{status: none|exists|made, frame?: <id>}".into()),
            };
            let frame = match o.get("frame") {
                None | Some(Value::Null) => None,
                Some(v) => Some(v.as_u64().ok_or("frame is a layer id")?),
            };
            Ok(Some(json!({"status": status, "frame": frame})))
        }
        (Kind::DesignSystem, _) => Err("{status: none|exists|made, frame?: <id>}".into()),
        (Kind::Object, Value::Object(o)) => {
            let size = serde_json::to_string(&o).map(|s| s.len()).unwrap_or(usize::MAX);
            if size > MAX_SYSTEM {
                return Err(format!("at most {MAX_SYSTEM} bytes"));
            }
            Ok(Some(Value::Object(o)).filter(|o| o.as_object().is_some_and(|o| !o.is_empty())))
        }
        (Kind::Object, _) => Err("an object (the spec design.system takes)".into()),
        (Kind::Built, Value::Object(o)) => {
            if o.len() > MAX_ITEMS {
                return Err(format!("at most {MAX_ITEMS} pages"));
            }
            let mut out = Map::new();
            for (k, v) in o {
                let ids: Vec<u64> = match v {
                    Value::Number(n) => n.as_u64().into_iter().collect(),
                    Value::Array(a) if a.len() <= MAX_ITEMS => a.iter().map(Value::as_u64).collect::<Option<_>>().ok_or("frame ids are numbers")?,
                    _ => return Err("each page's frames: a frame id or a list of them".into()),
                };
                let k = k.trim();
                if !k.is_empty() && !ids.is_empty() {
                    out.insert(k.to_string(), json!(ids));
                }
            }
            Ok(Some(Value::Object(out)).filter(|o| o.as_object().is_some_and(|o| !o.is_empty())))
        }
        (Kind::Built, _) => Err("frame ids by page name: {\"Beranda\": [12, 40]}".into()),
        (Kind::Review, Value::Array(items)) => {
            if items.len() > MAX_FINDINGS {
                return Err(format!("at most {MAX_FINDINGS} findings: drop the fixed low ones"));
            }
            items
                .into_iter()
                .map(finding)
                .collect::<Result<Vec<_>, _>>()
                .map(|v| Some(Value::Array(v)).filter(|a| a.as_array().is_some_and(|a| !a.is_empty())))
        }
        (Kind::Review, _) => Err("a list of findings".into()),
        (Kind::Stages, Value::Array(items)) => {
            let mut out = Vec::new();
            for i in items {
                match i.as_str() {
                    Some(s @ ("check" | "review")) if !out.contains(&json!(s)) => out.push(json!(s)),
                    Some("check" | "review") => {}
                    _ => return Err("a list of: check, review".into()),
                }
            }
            Ok(Some(Value::Array(out)).filter(|a| a.as_array().is_some_and(|a| !a.is_empty())))
        }
        (Kind::Stages, _) => Err("a list of: check, review".into()),
    }
}

/// A review finding as kept: `{stage, severity, finding, case?, page?, frame?, status}`.
fn finding(v: Value) -> Result<Value, String> {
    let Value::Object(o) = v else { return Err("each finding is an object".into()) };
    let pick = |key: &str, allowed: &[&str], default: Option<&str>| -> Result<String, String> {
        match o.get(key).and_then(Value::as_str).or(default) {
            Some(s) if allowed.contains(&s) => Ok(s.to_string()),
            _ => Err(format!("a finding's {key} is one of {}", allowed.join(", "))),
        }
    };
    let short = |key: &str, max: usize| -> Result<Option<String>, String> {
        match o.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) if s.chars().count() <= max => Ok(Some(s.trim().to_string()).filter(|s| !s.is_empty())),
            Some(_) => Err(format!("a finding's {key} is text of at most {max} characters")),
        }
    };
    let text = short("finding", MAX_NOTE)?.ok_or("a finding says what was found (`finding`)")?;
    let mut out = json!({
        "stage": pick("stage", &["check", "ux"], None)?,
        "severity": pick("severity", &["high", "medium", "low"], Some("medium"))?,
        "finding": text,
        "status": pick("status", &["open", "fixed", "accepted"], Some("open"))?,
    });
    for key in ["case", "page"] {
        if let Some(s) = short(key, 200)? {
            out[key] = json!(s);
        }
    }
    if let Some(f) = o.get("frame").filter(|v| !v.is_null()) {
        out["frame"] = json!(f.as_u64().ok_or("a finding's frame is a layer id")?);
    }
    Ok(out)
}

fn is_placeholder(s: &str) -> bool {
    let t = s.trim().trim_end_matches(['.', '!']).to_lowercase();
    !t.is_empty() && (t.chars().count() == 1 || PLACEHOLDERS.contains(&t.as_str()))
}

fn is_none(s: &str) -> bool {
    matches!(s.trim().to_lowercase().as_str(), "none" | "-" | "tidak ada" | "nggak ada" | "gak ada" | "no" | "tidak")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(b: &mut Brief, v: Value, s: Source) -> Result<Vec<String>, String> {
        b.set(v.as_object().unwrap(), s, Via::Agent)
    }

    #[test]
    fn a_bad_change_leaves_the_whole_brief_as_it_was() {
        let mut b = Brief::default();
        set(&mut b, json!({"purpose": "Kelola kos"}), Source::User).unwrap();
        let before = b.clone();
        assert!(set(&mut b, json!({"audience": "Pemilik kos", "platform": "tv"}), Source::User).is_err());
        assert!(set(&mut b, json!({"colour": "teal"}), Source::User).is_err(), "an unknown field");
        assert!(set(&mut b, json!({"appName": "x".repeat(MAX_TEXT + 1)}), Source::User).is_err());
        assert!(set(&mut b, json!({"pages": vec!["Halaman"; MAX_ITEMS + 1]}), Source::User).is_err());
        assert_eq!(b, before);
    }

    #[test]
    fn readiness_follows_the_core_and_then_the_identity() {
        let mut b = Brief::default();
        let ds = DesignSystem::default();
        assert_eq!(b.next(&ds)["step"], "ask");
        let core_before = b.missing(Tier::Core).len();
        set(
            &mut b,
            json!({"purpose": "Kelola kos", "audience": "Pemilik kos", "platform": "web", "features": ["Tagihan otomatis"], "pages": ["Beranda", "Kamar"]}),
            Source::User,
        )
        .unwrap();
        assert!(b.missing(Tier::Core).len() < core_before && b.missing(Tier::Core).is_empty());
        assert!(!b.ready(), "guided also needs the identity");
        assert!(b.next(&ds)["ask"].as_array().unwrap().iter().all(|q| q["tier"] == "identity"));
        b.mode = Mode::Systematic;
        assert!(b.ready(), "systematic builds from the core it was given");
        b.mode = Mode::Guided;
        let identity: Map<String, Value> =
            FIELDS.iter().filter(|f| f.tier == Tier::Identity).map(|f| (f.key.to_string(), json!(format!("{} KosKu", f.key)))).collect();
        b.set(&identity, Source::Assumed, Via::Agent).unwrap();
        assert!(b.ready());
        assert_eq!(b.next(&ds)["step"], "design-system");
        let legacy = DesignSystem { variables: 3, frame: Some(9), ..DesignSystem::default() };
        assert_eq!(b.next(&legacy)["step"], "design-system", "an older frame is moved onto the system page");
        assert_ne!(b.next(&legacy)["say"], b.next(&ds)["say"]);
        let bare = DesignSystem { page: Some(2), ..DesignSystem::default() };
        assert_eq!(b.next(&bare)["step"], "design-system", "the page still needs its components");
        let with_ds = DesignSystem { page: Some(2), components: 3, variables: 3, ..DesignSystem::default() };
        assert_eq!(b.next(&with_ds)["step"], "build");
        b.mode = Mode::Systematic;
        assert_ne!(
            b.next(&with_ds)["say"],
            Brief { mode: Mode::Guided, ..b.clone() }.next(&with_ds)["say"],
            "a spec is built as given, without extra states"
        );
        b.mode = Mode::Guided;
        assert!(b.assumed().contains(&"palette") && !b.assumed().contains(&"purpose"));
    }

    #[test]
    fn after_two_rounds_a_guided_agent_assumes_the_rest_unless_more_were_asked_for() {
        let mut b = Brief { rounds: MAX_ROUNDS, ..Brief::default() };
        assert_eq!(b.next(&DesignSystem::default())["step"], "assume");
        assert!(b.ask_more());
        assert_eq!(b.next(&DesignSystem::default())["step"], "ask", "the person asked for another round");
        b.rounds += 1;
        assert_eq!(b.next(&DesignSystem::default())["step"], "assume");
        while b.ask_more() {}
        assert!(b.extra <= MAX_EXTRA, "more rounds are bounded");
        b.mode = Mode::Systematic;
        assert_eq!(b.next(&DesignSystem::default())["step"], "ask-missing", "systematic never assumes");
    }

    #[test]
    fn a_placeholder_answers_nothing_but_none_is_an_answer_where_it_means_something() {
        let mut b = Brief::default();
        for empty in ["terserah", "-", "TBD", "none", "x", "apa saja."] {
            assert!(set(&mut b, json!({"purpose": empty}), Source::User).is_err(), "{empty}");
        }
        assert!(set(&mut b, json!({"pages": ["Beranda", "?"]}), Source::User).is_err());
        set(&mut b, json!({"logo": "tidak ada", "references": ["none"]}), Source::User).unwrap();
        assert_eq!(b.fields["logo"]["value"], "none");
        assert!(b.missing(Tier::Core).contains(&"purpose"), "still open");
    }

    #[test]
    fn after_building_the_brief_leads_through_the_check_and_the_review_to_done() {
        let mut b = Brief::default();
        let identity: Map<String, Value> = FIELDS
            .iter()
            .filter(|f| matches!(f.tier, Tier::Core | Tier::Identity) && f.key != "platform")
            .map(|f| (f.key.to_string(), json!(format!("{} KosKu", f.key))))
            .collect();
        b.set(&identity, Source::User, Via::Agent).unwrap();
        set(&mut b, json!({"platform": "web", "pages": ["Beranda", "Kamar"]}), Source::User).unwrap();
        let mut ds = DesignSystem { page: Some(2), components: 3, ..DesignSystem::default() };
        assert_eq!(b.next(&ds)["pages"], json!(["Beranda", "Kamar"]));
        ds.screens = vec![(40, "Beranda — Desktop".into()), (41, "Kamarku".into())];
        assert_eq!(b.next(&ds)["pages"], json!(["Kamar"]), "a frame named like the page counts; a longer word doesn't");
        set(&mut b, json!({"built": {"Kamar": [41]}}), Source::Assumed).unwrap();
        let check = b.next(&ds);
        assert_eq!(check["step"], "check");
        assert_eq!(check["frames"], json!([40, 41]));
        set(
            &mut b,
            json!({"stages": ["check"], "review": [{"stage": "check", "severity": "high", "finding": "Teks harga menimpa judul", "frame": 40}]}),
            Source::Assumed,
        )
        .unwrap();
        assert_eq!(b.next(&ds)["step"], "check", "a high finding is still open");
        set(
            &mut b,
            json!({"review": [{"stage": "check", "severity": "high", "finding": "Teks harga menimpa judul", "status": "fixed"}]}),
            Source::Assumed,
        )
        .unwrap();
        assert_eq!(b.next(&ds)["step"], "review");
        set(&mut b, json!({"stages": ["check", "review"]}), Source::Assumed).unwrap();
        assert_eq!(b.next(&ds)["step"], "done");
        assert!(set(&mut b, json!({"review": [{"stage": "later", "finding": "x"}]}), Source::Assumed).is_err());
        assert!(set(&mut b, json!({"stages": ["ship"]}), Source::Assumed).is_err());
    }

    #[test]
    fn a_change_says_its_own_source_and_null_clears() {
        let mut b = Brief::default();
        set(&mut b, json!({"palette": {"value": "Teal #0F766E", "source": "chosen", "note": "calm"}}), Source::User).unwrap();
        assert_eq!(b.fields["palette"]["source"], "chosen");
        set(&mut b, json!({"palette": null}), Source::User).unwrap();
        assert!(!b.fields.contains_key("palette"));
    }
}
