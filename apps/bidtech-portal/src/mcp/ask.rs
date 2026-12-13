//! `ask_user`: put a round of design questions to the person, with options and room for their
//! own answer, in the best way the client allows (bidtech://guide/design-brief, "Asking"):
//!
//! 1. The agent's own question form, when it has one: it doesn't call this tool at all.
//! 2. Elicitation: the client draws the form itself (`elicitation/create`, sent on the tool call's
//!    stream), and the answers come straight back.
//! 3. Our form as an MCP App (`ui://bidtech/ask-form`), for hosts that show apps: palettes as
//!    real swatches, fonts as samples; its answers come back through `brief_answers` (a tool only
//!    the form calls) and a message into the chat.
//! 4. Numbered text the agent pastes into the chat, answered by reply ("1A, 2C, 3: …").
//!
//! Answers to questions tied to a brief field are saved in the brief with their source.

use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use maud::{DOCTYPE, PreEscaped, html};
use serde_json::{Map, Value, json};

use super::Worker;
use crate::brief::{self, Brief, Mode, Source, Via};
use crate::i18n::Lang;

/// The form's address.
pub(super) const FORM: &str = "ui://bidtech/ask-form";
/// What an MCP App's page is served as.
const MIME: &str = "text/html;profile=mcp-app";
/// The MCP Apps extension, as clients name it in their capabilities.
const UI_EXTENSION: &str = "io.modelcontextprotocol/ui";
/// How long a form's questions wait for their answers.
const ASK_TTL: i64 = 30 * 60;
/// How long a tool call waits for an elicitation's answer (the call itself has 300 s).
const ELICIT_WAIT: Duration = Duration::from_secs(240);
const MAX_QUESTIONS: usize = 5;
const MAX_OPTIONS: usize = 4;
const MAX_QUESTION: usize = 500;
const MAX_LABEL: usize = 120;
const MAX_DESCRIPTION: usize = 300;
const MAX_ANSWER: usize = 2000;
/// The client's form: the person's choice to be asked another round after this one.
const MORE: &str = "__more";
/// The client's form: the person's choice to skip and let the agent decide.
const SKIP: &str = "__skip";

/// What the client said it can do when the session started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Caps {
    /// It draws forms the server asks for (elicitation, form mode).
    pub elicitation: bool,
    /// It shows MCP Apps (`ui://` pages).
    pub apps: bool,
}

impl Caps {
    /// From `initialize`'s `capabilities`.
    pub fn of(c: Option<&Value>) -> Caps {
        let elicitation = c.and_then(|c| c.get("elicitation")).and_then(Value::as_object).is_some_and(|e| e.is_empty() || e.contains_key("form"));
        let apps = c
            .and_then(|c| c.get("extensions"))
            .and_then(|e| e.get(UI_EXTENSION))
            .and_then(|u| u.get("mimeTypes"))
            .and_then(Value::as_array)
            .is_some_and(|m| m.iter().any(|t| t == MIME));
        Caps { elicitation, apps }
    }

    /// Whether questions go in our form: the client shows apps and has no form of its own.
    pub fn form(&self) -> bool {
        self.apps && !self.elicitation
    }
}

/// The tools, as `tools/list` offers them to this client.
pub(super) fn tools(caps: &Caps) -> Vec<Value> {
    let askable: Vec<&str> = crate::brief::FIELDS.iter().filter(|f| f.askable()).map(|f| f.key).collect();
    let option = json!({"type": "object", "properties": {
        "label": {"type": "string", "description": "short, e.g. \"Teal tenang\""},
        "description": {"type": "string", "description": "what it means, e.g. \"rapi, terpercaya\""},
        "preview": {"type": "object", "description": "{type: \"palette\", colors: [\"#0F766E\", …]} or {type: \"font\", family: \"Plus Jakarta Sans\", sample: \"Rp850.000\"}"},
    }, "required": ["label"]});
    let mut ask = json!({
        "name": "ask_user",
        "title": "Ask the person",
        "description": "Put a round of design questions to the person (at most 5, up to 4 options each, always with room for their own answer) in the best way this client allows: a form the client draws (the answers come back in this call), the portal's form in the chat (palettes as swatches, fonts as samples; the answers arrive later as a message from the person and in design_brief), or numbered text for you to paste into the chat. The answer's `via` says which: elicitation, form or text. Use it only when you have no question form of your own; ask in the person's language (`lang`). Give a question a brief `field` to save its answer there (source chosen, or user for their own words). Each way of asking offers the person \"skip, decide for me\" and \"ask me more\". Only their skip switches the brief to autopilot; a form they close or decline is not a skip: this call then gives you `text` to ask in the chat instead.\n\nWith the brief: an answer to a question with a `field` is saved into the brief by the portal as soon as it arrives (source chosen when they picked an option, user for their own words; via elicitation or form) and counts as a round asked: don't save it again with design_brief, read it to go on. An answer without a field comes back only to you. Declined or closed: nothing is saved and the mode stays; ask the same in the chat from `text` and save what they say with design_brief (source user). Skipped: the brief goes to autopilot (systematic stays systematic) and nothing more is asked. The round's `lang` becomes the brief's `language` when it has none, so the brief's layer is written in it. \"Ask me more\" allows one more round past the usual two.\n\nExample: `ask_user {\"lang\": \"id\", \"questions\": [{\"id\": \"palette\", \"field\": \"palette\", \"question\": \"Warna apa yang cocok untuk aplikasi kos Anda?\", \"options\": [{\"label\": \"Teal tenang\", \"description\": \"rapi, terpercaya\", \"preview\": {\"type\": \"palette\", \"colors\": [\"#0F766E\", \"#F0FDFA\", \"#F59E0B\"]}}, {\"label\": \"Biru profesional\", \"description\": \"formal, jelas\", \"preview\": {\"type\": \"palette\", \"colors\": [\"#1D4ED8\", \"#EFF6FF\", \"#F97316\"]}}]}, {\"id\": \"pages\", \"field\": \"pages\", \"kind\": \"multi\", \"question\": \"Halaman apa saja?\", \"options\": [{\"label\": \"Beranda\"}, {\"label\": \"Kamar\"}, {\"label\": \"Penyewa\"}, {\"label\": \"Tagihan\"}]}]}`.",
        "inputSchema": {"type": "object", "properties": {
            "lang": {"type": "string", "description": "the person's language: id, en, … (the form's own words are Indonesian or English)"},
            "questions": {"type": "array", "maxItems": MAX_QUESTIONS, "items": {"type": "object", "properties": {
                "id": {"type": "string", "description": "letters, digits, - or _, unique in this round"},
                "question": {"type": "string"},
                "kind": {"type": "string", "enum": ["single", "multi", "text"], "description": "pick one (default), pick several, or write"},
                "options": {"type": "array", "maxItems": MAX_OPTIONS, "items": option},
                "allowCustom": {"type": "boolean", "description": "room for their own answer (default true)"},
                "field": {"type": "string", "description": format!("a design_brief field the answer is saved into: {}", askable.join(", "))},
            }, "required": ["id", "question"]}},
        }, "required": ["questions"], "additionalProperties": false},
        "annotations": super::annotations("Ask the person", false, false),
    });
    let mut out = Vec::new();
    if caps.form() {
        ask["_meta"] = json!({"ui": {"resourceUri": FORM}});
        out.push(ask);
        out.push(json!({
            "name": "brief_answers",
            "title": "Save form answers",
            "description": "The portal's question form sends the person's answers with this; agents don't call it. Answers go into the brief fields their questions name (source chosen or user, via form) and count as a round; skipped puts the brief in autopilot; more allows another round. A form is answered once and expires.",
            "inputSchema": {"type": "object", "properties": {
                "ask": {"type": "string"},
                "answers": {"type": "object", "description": "by question id: {choices: [labels], other: text}"},
                "skipped": {"type": "boolean"},
                "more": {"type": "boolean", "description": "the person wants another round of questions after this one"},
            }, "required": ["ask"], "additionalProperties": false},
            "annotations": super::annotations("Save form answers", false, false),
            "_meta": {"ui": {"resourceUri": FORM, "visibility": ["app"]}},
        }));
    } else {
        out.push(ask);
    }
    out
}

/// The form, listed for clients that show apps.
pub(super) fn resources(caps: &Caps) -> Vec<Value> {
    if !caps.form() {
        return Vec::new();
    }
    vec![json!({"uri": FORM, "name": "ask-form", "title": "Design questions", "mimeType": MIME,
        "description": "The form ask_user shows: questions with options (colour swatches, font samples) and room for the person's own answers."})]
}

/// `resources/read` of the form.
pub(super) fn form_resource() -> Value {
    json!({"contents": [{"uri": FORM, "mimeType": MIME, "text": form_page(), "_meta": {"ui": {"prefersBorder": true}}}]})
}

// ---- questions --------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Single,
    Multi,
    Text,
}

impl Kind {
    fn id(self) -> &'static str {
        match self {
            Kind::Single => "single",
            Kind::Multi => "multi",
            Kind::Text => "text",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Choice {
    label: String,
    description: String,
    preview: Option<Value>,
}

#[derive(Clone, Debug, PartialEq)]
struct Question {
    id: String,
    question: String,
    kind: Kind,
    options: Vec<Choice>,
    custom: bool,
    field: Option<&'static str>,
}

/// A round of questions in a language.
#[derive(Clone, Debug, PartialEq)]
struct Round {
    lang: String,
    questions: Vec<Question>,
}

fn text(v: Option<&Value>, what: &str, max: usize, required: bool) -> Result<String, String> {
    let s = match v {
        None | Some(Value::Null) if !required => return Ok(String::new()),
        Some(Value::String(s)) => s.trim().to_string(),
        _ => return Err(format!("{what} is text")),
    };
    if required && s.is_empty() {
        return Err(format!("{what} is empty"));
    }
    if s.chars().count() > max {
        return Err(format!("{what}: at most {max} characters"));
    }
    Ok(s)
}

fn hex(c: &str) -> bool {
    c.len() >= 4 && c.len() <= 9 && c.starts_with('#') && c[1..].chars().all(|c| c.is_ascii_hexdigit()) && matches!(c.len(), 4 | 5 | 7 | 9)
}

fn preview(v: Option<&Value>) -> Result<Option<Value>, String> {
    let Some(p) = v.filter(|v| !v.is_null()) else { return Ok(None) };
    match p.get("type").and_then(Value::as_str) {
        Some("palette") => {
            let colors: Vec<&str> =
                p.get("colors").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
            if colors.is_empty() || colors.len() > 8 || !colors.iter().all(|c| hex(c)) {
                return Err("a palette preview has 1 to 8 colours as #RRGGBB".into());
            }
            Ok(Some(json!({"type": "palette", "colors": colors})))
        }
        Some("font") => {
            let family = text(p.get("family"), "a font preview's family", 80, true)?;
            if !family.chars().all(|c| c.is_alphanumeric() || " -_".contains(c)) {
                return Err("a font family is letters, digits, spaces, - and _".into());
            }
            let sample = text(p.get("sample"), "a font preview's sample", MAX_LABEL, false)?;
            Ok(Some(json!({"type": "font", "family": family, "sample": sample})))
        }
        _ => Err("a preview is {type: palette, colors} or {type: font, family, sample?}".into()),
    }
}

impl Round {
    /// The round `args` asks: checked, every limit kept.
    fn parse(args: &Value) -> Result<Round, String> {
        let lang = match args.get("lang") {
            None | Some(Value::Null) => "en".to_string(),
            Some(Value::String(l)) if !l.trim().is_empty() && l.len() <= 16 && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') => {
                l.trim().to_ascii_lowercase()
            }
            Some(_) => return Err("`lang` is a language code such as id or en".into()),
        };
        let list = args.get("questions").and_then(Value::as_array).ok_or("`questions` is a list")?;
        if list.is_empty() || list.len() > MAX_QUESTIONS {
            return Err(format!("ask 1 to {MAX_QUESTIONS} questions at once"));
        }
        let mut questions: Vec<Question> = Vec::new();
        for q in list {
            let id = text(q.get("id"), "a question's id", 40, true)?;
            // `__` joins an id to its option in the client's form, so an id can't hold it.
            if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') || id.contains("__") || questions.iter().any(|x| x.id == id) {
                return Err(format!("question id `{id}`: letters, digits, - or _ (not __), unique in the round"));
            }
            let question = text(q.get("question"), &format!("question `{id}`"), MAX_QUESTION, true)?;
            let kind = match q.get("kind").and_then(Value::as_str) {
                None | Some("single") => Kind::Single,
                Some("multi") => Kind::Multi,
                Some("text") => Kind::Text,
                Some(k) => return Err(format!("question `{id}`: kind is single, multi or text, not `{k}`")),
            };
            let raw = q.get("options").and_then(Value::as_array).cloned().unwrap_or_default();
            if raw.len() > MAX_OPTIONS {
                return Err(format!("question `{id}`: at most {MAX_OPTIONS} options"));
            }
            let mut options: Vec<Choice> = Vec::new();
            for o in &raw {
                let label = text(o.get("label"), &format!("an option of `{id}`"), MAX_LABEL, true)?;
                if options.iter().any(|x| x.label == label) {
                    return Err(format!("question `{id}`: two options are both `{label}`"));
                }
                let description = text(o.get("description"), "an option's description", MAX_DESCRIPTION, false)?;
                options.push(Choice { label, description, preview: preview(o.get("preview")).map_err(|e| format!("`{id}`: {e}"))? });
            }
            match kind {
                Kind::Text if !options.is_empty() => return Err(format!("question `{id}`: a text question has no options")),
                Kind::Single | Kind::Multi if options.len() < 2 => return Err(format!("question `{id}`: give 2 to {MAX_OPTIONS} options")),
                _ => {}
            }
            let field = match q.get("field").and_then(Value::as_str) {
                None => None,
                Some(f) => Some(
                    brief::field(f)
                        .filter(|f| f.askable())
                        .map(|f| f.key)
                        .ok_or_else(|| format!("question `{id}`: `{f}` isn't a brief field a question can fill"))?,
                ),
            };
            let custom = kind == Kind::Text || q.get("allowCustom").and_then(Value::as_bool) != Some(false);
            questions.push(Question { id, question, kind, options, custom, field });
        }
        Ok(Round { lang, questions })
    }

    fn lang(&self) -> Lang {
        if self.lang.starts_with("id") || self.lang.starts_with("in") { Lang::Id } else { Lang::En }
    }

    /// As kept with a form's token, and as the form shows it.
    fn to_json(&self) -> Value {
        let qs: Vec<Value> = self
            .questions
            .iter()
            .map(|q| {
                let opts: Vec<Value> =
                    q.options.iter().map(|o| json!({"label": o.label, "description": o.description, "preview": o.preview})).collect();
                json!({"id": q.id, "question": q.question, "kind": q.kind.id(), "options": opts, "allowCustom": q.custom, "field": q.field})
            })
            .collect();
        json!({"lang": self.lang, "questions": qs})
    }

    /// Numbered text to paste into the chat.
    fn as_text(&self) -> String {
        let l = self.lang();
        let mut out = format!("{}\n", l.t("A few questions so the design fits you"));
        for (i, q) in self.questions.iter().enumerate() {
            let many = if q.kind == Kind::Multi { format!(" ({})", l.t("Pick one or more")) } else { String::new() };
            out.push_str(&format!("\n{}. {}{many}\n", i + 1, q.question));
            for (j, o) in q.options.iter().enumerate() {
                let letter = char::from(b'A' + j as u8);
                out.push_str(&format!("   {letter}. {}", o.label));
                if !o.description.is_empty() {
                    out.push_str(&format!(": {}", o.description));
                }
                match o.preview.as_ref().and_then(|p| p.get("type")).and_then(Value::as_str) {
                    Some("palette") => {
                        let colors: Vec<&str> = o
                            .preview
                            .as_ref()
                            .and_then(|p| p["colors"].as_array())
                            .map(|a| a.iter().filter_map(Value::as_str).collect())
                            .unwrap_or_default();
                        out.push_str(&format!(" ({})", colors.join(", ")));
                    }
                    Some("font") => out.push_str(&format!(" ({})", o.preview.as_ref().and_then(|p| p["family"].as_str()).unwrap_or(""))),
                    _ => {}
                }
                out.push('\n');
            }
            if q.custom && q.kind != Kind::Text {
                out.push_str(&format!("   {}\n", l.t("Or write your own answer")));
            }
        }
        out.push_str(&format!("\n{}", l.t("Reply with the number and letter of each answer, e.g. \"1A, 2C, 3: your own answer\".")));
        out.push_str(&format!("\n{}", l.t("Add \"more\" if you'd like more questions after these, or reply \"skip\" to let the designer decide.")));
        out
    }

    /// The elicitation form: a flat object, as the client draws it.
    fn schema(&self) -> Value {
        let l = self.lang();
        let mut props = Map::new();
        for q in &self.questions {
            let listed: Vec<String> = q
                .options
                .iter()
                .map(|o| if o.description.is_empty() { o.label.clone() } else { format!("{}: {}", o.label, o.description) })
                .collect();
            match q.kind {
                Kind::Single => {
                    let labels: Vec<&str> = q.options.iter().map(|o| o.label.as_str()).collect();
                    props.insert(q.id.clone(), json!({"type": "string", "title": q.question, "description": listed.join("; "), "enum": labels}));
                }
                Kind::Multi => {
                    for (j, o) in q.options.iter().enumerate() {
                        props.insert(
                            format!("{}__{j}", q.id),
                            json!({"type": "boolean", "title": format!("{}: {}", q.question, o.label), "description": o.description, "default": false}),
                        );
                    }
                }
                Kind::Text => {
                    props.insert(q.id.clone(), json!({"type": "string", "title": q.question, "maxLength": MAX_ANSWER}));
                }
            }
            if q.custom && q.kind != Kind::Text {
                props.insert(
                    format!("{}__other", q.id),
                    json!({"type": "string", "title": format!("{} ({})", l.t("Other answer"), q.question), "maxLength": MAX_ANSWER}),
                );
            }
        }
        props.insert(MORE.into(), json!({"type": "boolean", "title": l.t("Ask me more questions after these"), "default": false}));
        props.insert(SKIP.into(), json!({"type": "boolean", "title": l.t("Skip, decide for me"), "default": false}));
        json!({"type": "object", "properties": props})
    }

    /// An elicitation's content as answers by question id.
    fn answers_from(&self, content: &Map<String, Value>) -> Map<String, Value> {
        let mut out = Map::new();
        for q in &self.questions {
            let mut choices: Vec<Value> = Vec::new();
            match q.kind {
                Kind::Single => {
                    if let Some(c) = content.get(&q.id).and_then(Value::as_str) {
                        choices.push(json!(c));
                    }
                }
                Kind::Multi => {
                    for (j, o) in q.options.iter().enumerate() {
                        if content.get(&format!("{}__{j}", q.id)).and_then(Value::as_bool) == Some(true) {
                            choices.push(json!(o.label));
                        }
                    }
                }
                Kind::Text => {}
            }
            let other = if q.kind == Kind::Text { content.get(&q.id) } else { content.get(&format!("{}__other", q.id)) };
            let mut a = json!({"choices": choices});
            if let Some(o) = other.and_then(Value::as_str).filter(|o| !o.trim().is_empty()) {
                a["other"] = json!(o);
            }
            out.insert(q.id.clone(), a);
        }
        out
    }

    /// Check `answers` (by question id: `{choices: [labels], other: text}`) against the round:
    /// what to save in the brief, by field, and each answer as said.
    fn apply(&self, answers: &Map<String, Value>) -> Result<(Map<String, Value>, Vec<Value>), String> {
        if let Some(k) = answers.keys().find(|k| !self.questions.iter().any(|q| &q.id == *k)) {
            return Err(format!("`{k}` isn't one of the questions"));
        }
        let mut changes = Map::new();
        let mut said = Vec::new();
        for q in &self.questions {
            let a = answers.get(&q.id);
            let picked: Vec<&str> = match a.and_then(|a| a.get("choices")) {
                None | Some(Value::Null) => Vec::new(),
                Some(Value::Array(c)) => c.iter().map(|c| c.as_str().ok_or("choices are option labels")).collect::<Result<_, _>>()?,
                Some(_) => return Err(format!("`{}`: choices is a list of option labels", q.id)),
            };
            let chosen: Vec<&Choice> = picked
                .iter()
                .map(|p| q.options.iter().find(|o| o.label == *p).ok_or_else(|| format!("`{}`: `{p}` isn't one of its options", q.id)))
                .collect::<Result<_, _>>()?;
            if q.kind == Kind::Single && chosen.len() > 1 {
                return Err(format!("`{}`: pick one", q.id));
            }
            let other = match a.and_then(|a| a.get("other")) {
                None | Some(Value::Null) => None,
                Some(Value::String(s)) if s.chars().count() <= MAX_ANSWER => Some(s.trim().to_string()).filter(|s| !s.is_empty()),
                Some(_) => return Err(format!("`{}`: their own answer is text of at most {MAX_ANSWER} characters", q.id)),
            };
            if other.is_some() && !q.custom {
                return Err(format!("`{}` takes no answer of their own", q.id));
            }
            said.push(json!({"id": q.id, "question": q.question, "choices": picked, "other": other}));
            let Some(key) = q.field else { continue };
            let Some(f) = brief::field(key) else { continue };
            if chosen.is_empty() && other.is_none() {
                continue;
            }
            let mut parts: Vec<String> = chosen.iter().map(|c| describe(c)).collect();
            if let Some(o) = &other {
                parts.push(o.clone());
            }
            let value = if f.takes_list() {
                json!(parts)
            } else if key == "platform" {
                let all = parts.join(" ").to_lowercase();
                let p = if all.contains("respons") || (all.contains("web") && (all.contains("mobile") || all.contains("hp"))) {
                    "responsive"
                } else if all.contains("mobile") || all.contains("ponsel") || all.contains("hp") || all.contains("android") || all.contains("ios") {
                    "mobile"
                } else {
                    "web"
                };
                json!(p)
            } else {
                json!(parts.join("; "))
            };
            let source = if chosen.is_empty() { Source::User } else { Source::Chosen };
            let mut entry = json!({"value": value, "source": source.id()});
            if !chosen.is_empty()
                && let Some(o) = &other
            {
                entry["note"] = json!(format!("their own words too: {}", o.chars().take(400).collect::<String>()));
            }
            changes.insert(key.to_string(), entry);
        }
        Ok((changes, said))
    }
}

/// An option as the brief keeps it: its label, what it means, and its colours or font.
fn describe(c: &Choice) -> String {
    let mut s = c.label.clone();
    if !c.description.is_empty() {
        s.push_str(&format!(": {}", c.description));
    }
    match c.preview.as_ref().and_then(|p| p.get("type")).and_then(Value::as_str) {
        Some("palette") => {
            let colors: Vec<&str> =
                c.preview.as_ref().and_then(|p| p["colors"].as_array()).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
            s.push_str(&format!(" ({})", colors.join(", ")));
        }
        Some("font") => s.push_str(&format!(" ({})", c.preview.as_ref().and_then(|p| p["family"].as_str()).unwrap_or(""))),
        _ => {}
    }
    s
}

const SKIPPED: &str = "The person skipped the questions, so the brief is now in autopilot: decide the rest yourself at the highest standard (bidtech://guide/design-brief), save it with source assumed, and list it in your summary.";
/// The client's form was closed without answers: what the agent does instead.
const CLOSED: &str = "The person closed the form without answering. That is not a skip: paste `text` into the chat as it is and wait for their reply (they can answer, ask for more, or say skip). Switch to autopilot only if they say so.";

impl Worker {
    pub(super) fn ask_user(&mut self, args: &Value) -> Result<Value, String> {
        let (file, role) = self.brief_access()?;
        if !role.can_edit() {
            return Err("Only the file's editors and owners design it, so only they are asked".into());
        }
        let round = Round::parse(args)?;
        let mut failed = None;
        let mut closed = None;
        if self.caps.elicitation && self.outgoing.is_some() {
            let params = json!({"message": round.lang().t("A few questions so the design fits you"), "requestedSchema": round.schema()});
            match self.elicit(params) {
                Ok(r) => {
                    let action = r.get("action").and_then(Value::as_str).unwrap_or("cancel");
                    if action == "accept" {
                        let content = r.get("content").and_then(Value::as_object).cloned().unwrap_or_default();
                        let answers = round.answers_from(&content);
                        let more = content.get(MORE).and_then(Value::as_bool) == Some(true);
                        let (saved, said, next) = self.keep_answers(&file, &round, &answers, Via::Elicitation, more)?;
                        if content.get(SKIP).and_then(Value::as_bool) == Some(true) {
                            self.skip_questions(&file)?;
                            return Ok(
                                json!({"via": "elicitation", "action": "accept", "answers": said, "saved": saved, "mode": "autopilot", "next": SKIPPED}),
                            );
                        }
                        return Ok(json!({"via": "elicitation", "action": "accept", "answers": said, "saved": saved, "more": more, "next": next}));
                    }
                    // Declined or closed: not a skip. Asked again in the chat, the next way below.
                    closed = Some(action.to_string());
                }
                Err(e) => failed = Some(e),
            }
        }
        let mut out = if self.caps.form() {
            let token = self.app.db.create_brief_ask(&file, self.user, &round.to_json().to_string(), ASK_TTL).map_err(|e| e.to_string())?;
            let mut v = round.to_json();
            v["via"] = json!("form");
            v["ask"] = json!(token);
            v["say"] = json!(
                "The person sees these questions as a form in the chat. Wait for them: their answers come as a message from them and are saved in the brief (design_brief shows them). If they say they see no form, paste `text` instead."
            );
            v["text"] = json!(round.as_text());
            v
        } else {
            json!({"via": "text", "text": round.as_text(),
                "say": "Paste `text` into the chat as it is and wait for the person's reply. Then save their answers with design_brief {set, source: \"chosen\" (an option) or \"user\" (their own words)} and {asked: true}. If they say skip or that you decide, switch to autopilot; if they want more questions, call design_brief {more: true}."})
        };
        if let Some(e) = failed {
            out["elicitationFailed"] = json!(e);
        }
        if let Some(action) = closed {
            out["elicitation"] = json!({"action": action});
            out["say"] = json!(CLOSED);
        }
        Ok(out)
    }

    pub(super) fn brief_answers(&mut self, args: &Value) -> Result<Value, String> {
        let token = args.get("ask").and_then(Value::as_str).ok_or("`ask` is the form's token")?;
        let db = self.app.db.clone();
        let ask = db.brief_ask(token).map_err(|e| e.to_string())?.ok_or("These questions aren't known here: ask again")?;
        // The form's call may come in a session that has another file open, or none.
        let file = ask.file.clone();
        let role = db.file_role(self.user, &file).map_err(|e| e.to_string())?;
        if ask.user != self.user || !role.is_some_and(|r| r.can_edit()) {
            return Err("These questions were asked of someone else, or about another file".into());
        }
        if ask.used {
            return Err("These questions were answered already".into());
        }
        if ask.expires < crate::secret::now() {
            return Err("These questions expired: ask again".into());
        }
        let stored: Value = serde_json::from_str(&ask.questions).map_err(|e| e.to_string())?;
        let round = Round::parse(&stored)?;
        if args.get("skipped").and_then(Value::as_bool) == Some(true) {
            if !db.use_brief_ask(token).map_err(|e| e.to_string())? {
                return Err("These questions were answered already".into());
            }
            self.skip_questions(&file)?;
            return Ok(json!({"skipped": true, "mode": "autopilot", "next": SKIPPED}));
        }
        let answers = args.get("answers").and_then(Value::as_object).cloned().unwrap_or_default();
        let more = args.get("more").and_then(Value::as_bool) == Some(true);
        // Checked before the token is spent, so a mistake can be sent again.
        round.apply(&answers)?;
        if !db.use_brief_ask(token).map_err(|e| e.to_string())? {
            return Err("These questions were answered already".into());
        }
        let (saved, said, next) = self.keep_answers(&file, &round, &answers, Via::Form, more)?;
        Ok(json!({"answers": said, "saved": saved, "more": more, "next": next}))
    }

    /// Save `answers` to `round` in the brief (one round of questions asked), as they came `via`,
    /// and another round allowed when the person asked for `more`: the fields saved, the answers
    /// as said, and the brief's next step.
    fn keep_answers(
        &mut self,
        file: &str,
        round: &Round,
        answers: &Map<String, Value>,
        via: Via,
        more: bool,
    ) -> Result<(Vec<String>, Vec<Value>, Value), String> {
        let (changes, said) = round.apply(answers)?;
        let mut brief: Brief = self.load_brief(file)?;
        let mut saved = brief.set(&changes, Source::Chosen, via)?;
        // The language the person was asked in is the brief's, until someone says otherwise.
        if !brief.fields.contains_key("language") {
            let lang = Map::from_iter([("language".to_string(), json!(round.lang))]);
            saved.extend(brief.set(&lang, Source::Assumed, via)?);
        }
        brief.rounds += 1;
        if more {
            brief.ask_more();
        }
        self.save_brief(file, &mut brief, &format!("answers: {}", saved.join(", ")))?;
        // The next step needs the file's design system, read from it when it is the open one.
        let next = if self.file.as_deref() == Some(file) {
            brief.next(&self.design_system()?)
        } else {
            json!({"step": "read", "do": "open the file and call design_brief for the next step"})
        };
        Ok((saved, said, next))
    }

    /// The person won't answer: the brief goes to autopilot.
    fn skip_questions(&mut self, file: &str) -> Result<(), String> {
        let mut brief = self.load_brief(file)?;
        if brief.mode != Mode::Systematic {
            brief.mode = Mode::Autopilot;
        }
        self.save_brief(file, &mut brief, "questions skipped: autopilot")
    }

    /// Send the client `elicitation/create` with `params` on the call's stream and wait for its
    /// answer (the `result`), keeping the open file live meanwhile.
    fn elicit(&mut self, params: Value) -> Result<Value, String> {
        let out = self.outgoing.clone().ok_or("this call isn't answered as a stream")?;
        self.asked_client += 1;
        let rid = format!("bidtech-ask-{}", self.asked_client);
        let key = super::request_key(&json!(rid));
        let replies = self.app.mcp.expect(&self.sid, &key);
        if out.send(json!({"jsonrpc": "2.0", "id": rid, "method": "elicitation/create", "params": params})).is_err() {
            self.app.mcp.forget(&self.sid, &key);
            return Err("the call's stream closed".into());
        }
        let start = Instant::now();
        loop {
            match replies.recv_timeout(Duration::from_millis(200)) {
                Ok(msg) => {
                    if let Some(e) = msg.get("error") {
                        return Err(format!("the client couldn't show the form: {}", e.get("message").and_then(Value::as_str).unwrap_or("error")));
                    }
                    return Ok(msg.get("result").cloned().unwrap_or(Value::Null));
                }
                Err(RecvTimeoutError::Timeout) if start.elapsed() < ELICIT_WAIT => self.poll(),
                Err(RecvTimeoutError::Timeout) => {
                    self.app.mcp.forget(&self.sid, &key);
                    return Err("no answer came within 4 minutes".into());
                }
                Err(RecvTimeoutError::Disconnected) => return Err("the session ended".into()),
            }
        }
    }
}

// ---- the form ---------------------------------------------------------------------------------

/// The form's words in each language it speaks, for its script.
fn words() -> String {
    let of = |l: Lang| {
        json!({
            "title": l.t("A few questions so the design fits you"),
            "send": l.t("Send answers"),
            "skip": l.t("Skip, decide for me"),
            "more": l.t("Ask me more questions after these"),
            "moreMessage": l.t("Please ask me more questions after these."),
            "sent": l.t("Answers sent. The agent carries on."),
            "skipped": l.t("Skipped: the agent decides the rest."),
            "other": l.t("Other answer"),
            "many": l.t("Pick one or more"),
            "failed": l.t("Couldn't send: {}"),
            "mine": l.t("My answers:"),
            "skipMessage": l.t("I'd rather not answer these: decide them yourself."),
            "none": l.t("(no answer)"),
        })
    };
    // Inside a <script> element: no "</" may end it early.
    json!({"en": of(Lang::En), "id": of(Lang::Id)}).to_string().replace("</", "<\\/")
}

/// The form's page: built here, served as an MCP App. Nothing comes from elsewhere.
fn form_page() -> String {
    html! {
        (DOCTYPE)
        html lang="id" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                title { (Lang::Id.t("A few questions so the design fits you")) }
                style { (PreEscaped(FORM_CSS)) }
            }
            body {
                main {
                    h1 #title { (Lang::Id.t("Waiting for the questions…")) }
                    form #form {
                        div #questions {}
                        p .option {
                            input #more type="checkbox";
                            label for="more" #moreLabel { (Lang::Id.t("Ask me more questions after these")) }
                        }
                        div .actions {
                            button #send type="submit" disabled { (Lang::Id.t("Send answers")) }
                            button #skip .secondary type="button" disabled { (Lang::Id.t("Skip, decide for me")) }
                        }
                        p #status role="status" aria-live="polite" {}
                    }
                }
                script #words type="application/json" { (PreEscaped(words())) }
                script { (PreEscaped(FORM_SCRIPT)) }
            }
        }
    }
    .into_string()
}

const FORM_CSS: &str = "\
*{box-sizing:border-box}body{margin:0;font:15px/1.45 system-ui,-apple-system,'Segoe UI',sans-serif;color:#0F172A;background:#FFFFFF}\
main{padding:16px;max-width:720px}h1{font-size:18px;margin:0 0 12px}\
fieldset{border:1px solid #CBD5E1;border-radius:10px;margin:0 0 12px;padding:12px}legend{font-weight:600;padding:0 4px}\
.option{display:flex;gap:10px;align-items:flex-start;padding:6px 0}.option input{margin-top:4px;width:18px;height:18px}\
.option label{display:flex;flex-direction:column;gap:4px;cursor:pointer}.label{font-weight:600}.desc{color:#475569}\
.swatches{display:flex;flex-wrap:wrap;gap:6px;align-items:center}.swatch{width:28px;height:28px;border-radius:6px;border:1px solid #64748B;display:inline-block}\
.hex{font:12px ui-monospace,monospace;color:#475569;margin-right:6px}.font{font-size:20px}\
.other{display:block;margin-top:8px;color:#334155}input[type=text]{width:100%;padding:8px 10px;border:1px solid #64748B;border-radius:8px;font:inherit}\
.actions{display:flex;gap:8px;flex-wrap:wrap}button{font:inherit;font-weight:600;padding:9px 16px;border-radius:8px;border:1px solid #0F766E;background:#0F766E;color:#FFFFFF;cursor:pointer}\
button.secondary{background:#FFFFFF;color:#0F766E}button:disabled{opacity:.55;cursor:default}\
:focus-visible{outline:3px solid #1D4ED8;outline-offset:2px}#status{color:#334155;min-height:1.4em}";

/// The form's script: only the bridge to the host (MCP Apps, JSON-RPC over postMessage) and
/// drawing the questions with DOM methods (no markup from the questions is parsed).
const FORM_SCRIPT: &str = r#"(() => {
  const W = JSON.parse(document.getElementById('words').textContent);
  let t = W.id, seq = 0, ask = null, qs = [];
  const wait = new Map();
  const $ = (id) => document.getElementById(id);
  const post = (m) => window.parent.postMessage(Object.assign({ jsonrpc: '2.0' }, m), '*');
  const request = (method, params) => new Promise((ok, no) => { const id = ++seq; wait.set(id, { ok, no }); post({ id, method, params }); });
  const notify = (method, params) => post({ method, params });
  const resize = () => notify('ui/notifications/size-changed', { width: document.documentElement.scrollWidth, height: document.documentElement.scrollHeight });
  const status = (s) => { $('status').textContent = s; resize(); };
  const el = (tag, props, ...kids) => { const e = document.createElement(tag); Object.assign(e, props || {}); kids.forEach((k) => k != null && e.append(k)); return e; };
  const busy = (b) => { $('send').disabled = b; $('skip').disabled = b; $('more').disabled = b; };
  window.addEventListener('message', (ev) => {
    if (ev.source !== window.parent) return;
    const m = ev.data || {};
    if (m.id != null && !m.method && wait.has(m.id)) { const w = wait.get(m.id); wait.delete(m.id); if (m.error) w.no(m.error); else w.ok(m.result); return; }
    if (m.method === 'ui/notifications/tool-result') show(m.params || {});
  });
  function show(r) {
    let d = r.structuredContent;
    if (!d) { try { d = JSON.parse(((r.content || [])[0] || {}).text || '{}'); } catch (e) { d = {}; } }
    if (!d.ask || !Array.isArray(d.questions)) return;
    ask = d.ask; qs = d.questions; t = String(d.lang || '').startsWith('id') ? W.id : W.en;
    document.documentElement.lang = t === W.id ? 'id' : 'en';
    $('title').textContent = t.title; $('send').textContent = t.send; $('skip').textContent = t.skip; $('moreLabel').textContent = t.more;
    const box = $('questions'); box.replaceChildren();
    qs.forEach((q, i) => {
      const legend = el('legend', { id: 'q' + i + 'l', textContent: (i + 1) + '. ' + q.question + (q.kind === 'multi' ? ' (' + t.many + ')' : '') });
      const fs = el('fieldset', {}, legend);
      (q.options || []).forEach((o, j) => {
        const id = 'q' + i + 'o' + j;
        const input = el('input', { type: q.kind === 'multi' ? 'checkbox' : 'radio', name: 'q' + i, id, value: o.label });
        const label = el('label', { htmlFor: id }, el('span', { className: 'label', textContent: o.label }));
        if (o.description) label.append(el('span', { className: 'desc', textContent: o.description }));
        const p = o.preview || {};
        if (p.type === 'palette') {
          const sw = el('span', { className: 'swatches' });
          (p.colors || []).forEach((c) => { if (/^#[0-9a-fA-F]{3,8}$/.test(c)) { const s = el('span', { className: 'swatch' }); s.style.background = c; sw.append(s, el('span', { className: 'hex', textContent: c })); } });
          label.append(sw);
        }
        if (p.type === 'font') { const s = el('span', { className: 'font', textContent: p.sample || p.family }); s.style.fontFamily = '"' + String(p.family).replace(/["\\]/g, '') + '", system-ui, sans-serif'; label.append(el('span', { className: 'desc', textContent: p.family }), s); }
        fs.append(el('div', { className: 'option' }, input, label));
      });
      if (q.kind === 'text' || q.allowCustom !== false) {
        const id = 'q' + i + 'other';
        const input = el('input', { type: 'text', id, maxLength: 2000 });
        if (q.kind === 'text') input.setAttribute('aria-labelledby', 'q' + i + 'l');
        else fs.append(el('label', { htmlFor: id, className: 'other', textContent: t.other }));
        fs.append(input);
      }
      box.append(fs);
    });
    busy(false); status('');
    const first = box.querySelector('input'); if (first) first.focus();
  }
  function collect() {
    const answers = {}, lines = [];
    qs.forEach((q, i) => {
      const choices = [...document.querySelectorAll('input[name="q' + i + '"]:checked')].map((x) => x.value);
      const o = $('q' + i + 'other'); const other = o && o.value.trim() ? o.value.trim() : null;
      answers[q.id] = { choices, other };
      const said = choices.concat(other ? [other] : []);
      lines.push((i + 1) + '. ' + q.question + ': ' + (said.length ? said.join('; ') : t.none));
    });
    return { answers, lines };
  }
  async function submit(skipped) {
    if (!ask) return;
    busy(true);
    try {
      const c = collect();
      const more = !skipped && $('more').checked;
      const r = await request('tools/call', { name: 'brief_answers', arguments: skipped ? { ask, skipped: true } : { ask, answers: c.answers, more } });
      if (r && r.isError) throw new Error(((r.content || [])[0] || {}).text || 'error');
      const said = t.mine + '\n' + c.lines.join('\n') + (more ? '\n' + t.moreMessage : '');
      await request('ui/message', { role: 'user', content: { type: 'text', text: skipped ? t.skipMessage : said } });
      status(skipped ? t.skipped : t.sent);
    } catch (e) { status(t.failed.replace('{}', (e && (e.message || JSON.stringify(e))) || '')); busy(false); }
  }
  $('form').addEventListener('submit', (e) => { e.preventDefault(); submit(false); });
  $('skip').addEventListener('click', () => submit(true));
  if (window.ResizeObserver) new ResizeObserver(resize).observe(document.body);
  request('ui/initialize', { protocolVersion: '2026-01-26', appInfo: { name: 'Bidtech design questions', version: '1' }, appCapabilities: {} })
    .then(() => notify('ui/notifications/initialized', {})).catch(() => {});
})();"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn round() -> Round {
        Round::parse(&json!({"lang": "id", "questions": [
            {"id": "palette", "field": "palette", "question": "Warna?", "options": [
                {"label": "Teal", "description": "tenang", "preview": {"type": "palette", "colors": ["#0F766E", "#F0FDFA"]}},
                {"label": "Biru", "preview": {"type": "palette", "colors": ["#1D4ED8"]}}]},
            {"id": "pages", "field": "pages", "kind": "multi", "question": "Halaman?", "options": [{"label": "Beranda"}, {"label": "Kamar"}]},
            {"id": "name", "field": "appName", "kind": "text", "question": "Nama aplikasi?"},
        ]}))
        .unwrap()
    }

    #[test]
    fn a_round_out_of_bounds_is_refused() {
        let q = |o: Value| json!({"questions": [o]});
        assert!(Round::parse(&q(json!({"id": "a", "question": "?", "options": [{"label": "x"}]}))).is_err(), "one option");
        assert!(Round::parse(&q(json!({"id": "a b", "question": "?", "kind": "text"}))).is_err(), "an id with a space");
        assert!(Round::parse(&q(json!({"id": "a", "question": "?", "kind": "text", "field": "designSystem"}))).is_err());
        assert!(
            Round::parse(&q(
                json!({"id": "a", "question": "?", "options": [{"label": "x", "preview": {"type": "palette", "colors": ["red"]}}, {"label": "y"}]})
            ))
            .is_err()
        );
        let five: Vec<Value> = (0..=MAX_QUESTIONS).map(|i| json!({"id": format!("q{i}"), "question": "?", "kind": "text"})).collect();
        assert!(Round::parse(&json!({"questions": five})).is_err());
    }

    #[test]
    fn answers_go_into_the_brief_with_where_they_came_from() {
        let r = round();
        let answers =
            json!({"palette": {"choices": ["Teal"]}, "pages": {"choices": ["Beranda", "Kamar"], "other": "Laporan"}, "name": {"other": "KosKu"}});
        let (changes, said) = r.apply(answers.as_object().unwrap()).unwrap();
        assert_eq!(said.len(), 3);
        assert_eq!(changes["palette"]["source"], "chosen");
        assert!(changes["palette"]["value"].as_str().unwrap().contains("#0F766E"), "the colours come along");
        assert_eq!(changes["pages"]["value"].as_array().map(Vec::len), Some(3), "a list field takes each choice and their own");
        assert_eq!(changes["appName"]["source"], "user");
        let mut b = Brief::default();
        b.set(&changes, Source::Chosen, Via::Form).unwrap();
        assert_eq!(b.fields["appName"]["via"], "form", "where the answer came from is kept");
        assert!(b.fields.contains_key("appName"));
        assert!(r.apply(json!({"palette": {"choices": ["Teal", "Biru"]}}).as_object().unwrap()).is_err(), "a single choice");
        assert!(r.apply(json!({"palette": {"choices": ["Ungu"]}}).as_object().unwrap()).is_err(), "not an option");
        assert!(r.apply(json!({"nope": {}}).as_object().unwrap()).is_err());
    }

    #[test]
    fn the_text_and_the_client_s_form_carry_every_option_and_room_for_their_own() {
        let r = round();
        let text = r.as_text();
        assert!(text.contains("A. Teal") && text.contains("#0F766E") && text.contains("B. Kamar") && text.contains("3. Nama aplikasi?"));
        let schema = r.schema();
        let props = schema["properties"].as_object().unwrap();
        assert!(props.contains_key("palette") && props.contains_key("palette__other") && props.contains_key("pages__1"));
        assert!(props.contains_key(MORE) && props.contains_key(SKIP), "the person can ask for more or skip");
        assert!(
            Round::parse(&json!({"questions": [{"id": "a__more", "question": "?", "kind": "text"}]})).is_err(),
            "an id can't take the form's names"
        );
        let back = r.answers_from(json!({"palette": "Biru", "pages__0": true, "name": "KosKu"}).as_object().unwrap());
        let (changes, _) = r.apply(&back).unwrap();
        assert!(changes["pages"]["value"].as_array().is_some_and(|p| p.len() == 1));
        assert_eq!(changes["appName"]["value"], "KosKu");
    }

    #[test]
    fn the_form_names_no_other_site_and_its_words_can_t_close_its_script() {
        let page = form_page();
        assert!(!page.contains("src=\"http") && !page.contains("href=\"http") && !page.contains("@import"));
        assert!(!words().contains("</"));
    }

    #[test]
    fn a_client_says_what_it_can_show() {
        assert_eq!(Caps::of(None), Caps::default());
        assert!(Caps::of(Some(&json!({"elicitation": {}}))).elicitation);
        assert!(!Caps::of(Some(&json!({"elicitation": {"url": {}}}))).elicitation, "a link only isn't a form");
        let apps = Caps::of(Some(&json!({"extensions": {"io.modelcontextprotocol/ui": {"mimeTypes": ["text/html;profile=mcp-app"]}}})));
        assert!(apps.apps && apps.form());
    }
}
