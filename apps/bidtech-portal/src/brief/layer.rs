//! The brief as people see it in the editor: a Markdown document layer named "Design brief" on
//! the page `00 · Design System`, beside the design guidelines. The portal rewrites it when the
//! brief changes; a line a person edits there (`- **key**: value`) is read back as their answer
//! the next time an agent reads the brief.

use serde_json::{Map, Value};

use super::{Brief, FIELDS, Kind, Tier};

/// The layer's name.
pub const LAYER: &str = "Design brief";

/// Where a source shows after a value.
fn badge(source: &str) -> &'static str {
    match source {
        "user" => " _(said)_",
        "chosen" => " _(chosen)_",
        "assumed" => " _(assumed)_",
        _ => "",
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
    let mut out = String::from("# Design brief\n\n");
    out.push_str(&format!(
        "What this design is for and looks like, as the person said it, chose it, or left it to the agent. Edit the text after a colon and the next agent takes it as yours. Mode: {} · version {}.\n",
        brief.mode.id(),
        brief.version
    ));
    for (tier, title) in [(Tier::Core, "Core"), (Tier::Identity, "Identity"), (Tier::Detail, "Detail")] {
        out.push_str(&format!("\n## {title}\n\n"));
        for f in FIELDS.iter().filter(|f| f.tier == tier && editable(f.kind, f.tier)) {
            match brief.fields.get(f.key) {
                Some(v) => out.push_str(&format!("- **{}**: {}{}\n", f.key, line_value(&v["value"]), badge(v["source"].as_str().unwrap_or("")))),
                None => out.push_str(&format!("- **{}**: \n", f.key)),
            }
        }
        for f in FIELDS.iter().filter(|f| f.tier == tier && f.kind == Kind::Map) {
            let Some(map) = brief.fields.get(f.key).and_then(|v| v["value"].as_object()) else { continue };
            out.push_str(&format!("\n### {}\n\n", f.key));
            for (name, text) in map {
                out.push_str(&format!("- {name}: {}\n", line_value(text)));
            }
        }
    }
    let assumed = brief.assumed();
    if !assumed.is_empty() {
        out.push_str(&format!("\n## Assumed by the agent\n\n{}\n", assumed.join(", ")));
    }
    if let Some(items) = brief.fields.get("decisions").and_then(|v| v["value"].as_array()) {
        out.push_str("\n## Decisions\n\n");
        for d in items.iter().filter_map(Value::as_str) {
            out.push_str(&format!("- {d}\n"));
        }
    }
    let findings = brief.findings();
    if !findings.is_empty() {
        out.push_str("\n## Check and review\n\n");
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

/// The editable lines of `markdown` whose value differs from `brief`'s: by key, the new value as
/// text (a list's items split on ";"). An emptied line is left alone.
pub fn changes(brief: &Brief, markdown: &str) -> Map<String, Value> {
    let mut out = Map::new();
    for line in markdown.lines() {
        let Some(rest) = line.trim().strip_prefix("- **") else { continue };
        let Some((key, value)) = rest.split_once("**:") else { continue };
        let Some(f) = FIELDS.iter().find(|f| f.key == key.trim() && editable(f.kind, f.tier)) else { continue };
        let mut value = value.trim();
        for b in ["_(said)_", "_(chosen)_", "_(assumed)_"] {
            value = value.strip_suffix(b).unwrap_or(value).trim();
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
}
