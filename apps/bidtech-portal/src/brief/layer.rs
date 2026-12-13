//! The brief as people see it in the editor: a Markdown document layer named "Design brief" on
//! the page `00 · Design System`, beside the design guidelines. The portal rewrites it when the
//! brief changes; a line a person edits there (`- **key**: value`) is read back as their answer
//! the next time an agent reads the brief. It is written in the brief's language: in Indonesian a
//! field's name, which the parser needs, keeps its English key with a label beside it
//! (`- **palette** (Warna): value`).

use serde_json::{Map, Value};

use super::{Brief, FIELDS, Kind, Tier};
use crate::i18n::Lang;

/// The layer's name.
pub const LAYER: &str = "Design brief";

/// The word that shows a source after a value, in English (the key of its translation).
fn badge_word(source: &str) -> Option<&'static str> {
    match source {
        "user" => Some("said"),
        "chosen" => Some("chosen"),
        "assumed" => Some("assumed"),
        _ => None,
    }
}

/// Where a source shows after a value.
fn badge(source: &str, l: Lang) -> String {
    badge_word(source).map(|w| format!(" _({})_", l.t(w))).unwrap_or_default()
}

/// A field's name for people, in English (the key of its translation).
fn label(key: &str) -> Option<&'static str> {
    Some(match key {
        "purpose" => "Purpose",
        "audience" => "Audience",
        "platform" => "Platform",
        "features" => "Key features",
        "pages" => "Pages",
        "appName" => "App name",
        "logo" => "Logo",
        "palette" => "Colours",
        "fonts" => "Fonts",
        "style" => "Style",
        "references" => "References",
        "pageContents" => "Page contents",
        "layouts" => "Layout",
        "components" => "Components",
        "flows" => "Flows",
        "rules" => "Rules and don'ts",
        "usability" => "Comfort of use",
        "language" => "Language",
        _ => return None,
    })
}

/// A field's name as the layer shows it: the key, and beside it its label when the layer isn't in
/// English.
fn name(key: &str, l: Lang) -> String {
    match label(key) {
        Some(lb) if l != Lang::En => format!("**{key}** ({})", l.t(lb)),
        _ => format!("**{key}**"),
    }
}

/// A field's value as one line of text (lists joined by "; ").
fn line_value(v: &Value) -> String {
    match v {
        Value::String(s) => s.replace('\n', " "),
        Value::Array(items) => items.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("; "),
        other => other.to_string(),
    }
}

/// Whether a person may edit field `key` in the layer (one line of text, a list or the platform).
fn editable(kind: Kind, tier: Tier) -> bool {
    tier != Tier::Lifecycle && matches!(kind, Kind::Text | Kind::List | Kind::Platform)
}

/// The layer's Markdown for `brief`.
pub fn render(brief: &Brief) -> String {
    let l = brief.lang();
    let mut out = String::from("# Design brief\n\n");
    // No version here: writing the layer saves the brief, so a version in it would change the
    // layer each time and every read would save the brief again.
    out.push_str(&format!(
        "{} {}: {}.\n",
        l.t("What this design is for and looks like, as the person said it, chose it, or left it to the agent. Edit the text after a colon and the next agent takes it as yours."),
        l.t("Mode"),
        brief.mode.id()
    ));
    for (tier, title) in [(Tier::Core, "Core"), (Tier::Identity, "Identity"), (Tier::Detail, "Detail")] {
        out.push_str(&format!("\n## {}\n\n", l.t(title)));
        for f in FIELDS.iter().filter(|f| f.tier == tier && editable(f.kind, f.tier)) {
            let shown = name(f.key, l);
            match brief.fields.get(f.key) {
                Some(v) => out.push_str(&format!("- {shown}: {}{}\n", line_value(&v["value"]), badge(v["source"].as_str().unwrap_or(""), l))),
                None => out.push_str(&format!("- {shown}: \n")),
            }
        }
        for f in FIELDS.iter().filter(|f| f.tier == tier && f.kind == Kind::Map) {
            let Some(map) = brief.fields.get(f.key).and_then(|v| v["value"].as_object()) else { continue };
            out.push_str(&format!("\n### {}\n\n", name(f.key, l)));
            for (name, text) in map {
                out.push_str(&format!("- {name}: {}\n", line_value(text)));
            }
        }
    }
    // The agent's own record (what it built, found and decided) shows in its own sections.
    let assumed: Vec<&str> = brief.assumed().into_iter().filter(|k| FIELDS.iter().any(|f| f.key == *k && f.tier != Tier::Lifecycle)).collect();
    if !assumed.is_empty() {
        out.push_str(&format!("\n## {}\n\n{}\n", l.t("Assumed by the agent"), assumed.join(", ")));
    }
    if let Some(items) = brief.fields.get("decisions").and_then(|v| v["value"].as_array()) {
        out.push_str(&format!("\n## {}\n\n", l.t("Decisions")));
        for d in items.iter().filter_map(Value::as_str) {
            out.push_str(&format!("- {d}\n"));
        }
    }
    let findings = brief.findings();
    if !findings.is_empty() {
        out.push_str(&format!("\n## {}\n\n", l.t("Check and review")));
        for f in &findings {
            let place = f["page"].as_str().map(|p| format!("{p}: ")).unwrap_or_default();
            out.push_str(&format!(
                "- [{} · {} · {}] {place}{}\n",
                f["severity"].as_str().unwrap_or(""),
                f["stage"].as_str().unwrap_or(""),
                f["status"].as_str().unwrap_or(""),
                f["finding"].as_str().unwrap_or("")
            ));
        }
    }
    out
}

/// A line's field key and value: `- **key**: value`, or `- **key** (label): value` with the label
/// in any language, which is ignored.
fn field_line(line: &str) -> Option<(&str, &str)> {
    let (key, after) = line.trim().strip_prefix("- **")?.split_once("**")?;
    let after = after.trim_start();
    let after = match after.strip_prefix('(') {
        Some(labelled) => labelled.split_once(')')?.1.trim_start(),
        None => after,
    };
    Some((key.trim(), after.strip_prefix(':')?))
}

/// The editable lines of `markdown` whose value differs from `brief`'s: by key, the new value as
/// text (a list's items split on ";"). An emptied line is left alone; a source badge, in either
/// language, isn't part of the value.
pub fn changes(brief: &Brief, markdown: &str) -> Map<String, Value> {
    let mut out = Map::new();
    let badges: Vec<String> = ["user", "chosen", "assumed"]
        .iter()
        .filter_map(|s| badge_word(s))
        .flat_map(|w| [Lang::En, Lang::Id].map(|l| format!("_({})_", l.t(w))))
        .collect();
    for line in markdown.lines() {
        let Some((key, value)) = field_line(line) else { continue };
        let Some(f) = FIELDS.iter().find(|f| f.key == key && editable(f.kind, f.tier)) else { continue };
        let mut value = value.trim();
        for b in &badges {
            value = value.strip_suffix(b.as_str()).unwrap_or(value).trim();
        }
        if value.is_empty() {
            continue;
        }
        let now = brief.fields.get(f.key).map(|v| line_value(&v["value"]));
        if now.as_deref() == Some(value) {
            continue;
        }
        let v = if f.kind == Kind::List {
            Value::Array(value.split(';').map(str::trim).filter(|s| !s.is_empty()).map(|s| Value::String(s.into())).collect())
        } else {
            Value::String(value.into())
        };
        out.insert(f.key.into(), v);
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::brief::{Source, Via};

    #[test]
    fn a_line_a_person_edits_comes_back_and_the_rest_reads_as_unchanged() {
        let mut b = Brief::default();
        b.set(
            json!({"purpose": "Kelola kos", "pages": ["Beranda", "Kamar"], "palette": {"value": "Teal", "source": "assumed"}}).as_object().unwrap(),
            Source::User,
            Via::Agent,
        )
        .unwrap();
        let md = render(&b);
        assert!(changes(&b, &md).is_empty(), "rendered as it is: nothing to adopt");
        let edited = md
            .replace("- **palette**: Teal _(assumed)_", "- **palette**: Biru laut #1D4ED8")
            .replace("- **pages**: Beranda; Kamar", "- **pages**: Beranda; Kamar; Tagihan");
        let got = changes(&b, &edited);
        assert_eq!(got.get("palette"), Some(&json!("Biru laut #1D4ED8")));
        assert_eq!(got.get("pages"), Some(&json!(["Beranda", "Kamar", "Tagihan"])));
        assert_eq!(got.len(), 2);
        let filled = md.replace("- **audience**: ", "- **audience**: Pemilik kos");
        assert_eq!(changes(&b, &filled).get("audience"), Some(&json!("Pemilik kos")));
    }

    #[test]
    fn an_indonesian_brief_reads_in_indonesian_and_its_labels_and_badges_are_not_part_of_a_value() {
        let mut b = Brief::default();
        let set = json!({"purpose": "Kelola kos", "palette": {"value": "Teal", "source": "assumed"}});
        b.set(set.as_object().unwrap(), Source::User, Via::Agent).unwrap();
        let english = render(&b);
        b.set(json!({"language": "id"}).as_object().unwrap(), Source::User, Via::Agent).unwrap();
        let md = render(&b);
        assert_ne!(md.lines().nth(2), english.lines().nth(2), "the text around the fields is translated");
        let line = format!("- **palette** ({}): Teal _({})_", Lang::Id.t("Colours"), Lang::Id.t("assumed"));
        assert!(md.contains(&line), "{md}");
        assert!(changes(&b, &md).is_empty(), "rendered as it is: nothing to adopt");
        let edited = md.replace(&line, &format!("- **palette** ({}): Biru laut", Lang::Id.t("Colours")));
        assert_eq!(changes(&b, &edited).get("palette"), Some(&json!("Biru laut")));
        // A line without its label, or with the English one and badge, reads the same.
        assert_eq!(changes(&b, "- **palette**: Biru laut").get("palette"), Some(&json!("Biru laut")));
        assert!(changes(&b, "- **palette** (Colours): Teal _(assumed)_").is_empty());
    }
}
