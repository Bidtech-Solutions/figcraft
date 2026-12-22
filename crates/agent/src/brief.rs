//! The in-app agent's `design_system` tool: the file's design system and the page it lives on,
//! `00 · Design System`, made or read with the engine's `design.system` command (the choices and
//! how they become variables, styles, review settings and guidelines live in
//! [`figcraft_engine::design::system`]), so the panel, the CLI, MCP and the Bidtech portal's agents
//! all take the same path.

use serde_json::{Value, json};

pub use figcraft_engine::design::system::{
    Contrast, Elevation, Existing, GUIDELINES, ICON_SETS, IconStyle, Modes, Neutral, PAGE, PRIMITIVES, Platform, Radius, SIZES, STEPS,
    SystemSpec as Brief, THEME, TypeScale, is_page, ramp,
};

/// The tool the model reads and makes the design system page with.
pub const TOOL_NAME: &str = "design_system";

/// Where a file keeps that the person chose to go without the design system page: document data
/// (`document.setPluginData`) under this id and key, so it is saved with the file and every later
/// conversation sees it.
const DECLINED_PLUGIN: &str = "figcraft.agent";
const DECLINED_KEY: &str = "designSystem";
const DECLINED: &str = "declined";

/// The `design_system` tool, as the tool list has it.
pub fn tool_definition() -> Value {
    json!({
        "name": TOOL_NAME,
        "description": "The file's design system, which lives on the page '00 · Design System'. With no arguments: whether that page exists, its frames, its design guidelines, the variable collections, and whether the user chose to go without one in this file. With `skip`: true keeps in the file that the user declined a design system (later conversations then don't propose one); false asks again. With `spec`: make or update it in one undo step: the page (first in the file), the variables (colour ramps, Theme roles with Light/Dark, Sizes), text and shadow styles, the review settings design.audit uses, and a 'Design guidelines' text on the page with the choices tokens can't hold. Spec fields (all optional): product, description, audience, platform (mobile|web|both), language, primary, secondary, accent (hex), neutral (cool|neutral|warm), success, warning, danger, info (hex), modes (light|dark|both), headingFont, bodyFont, monoFont, scale (compact|default|large), spacing (4|8), radius (sharp|soft|round|pill), elevation (flat|subtle|raised), border, iconSet (e.g. Lucide, Heroicons, Tabler Icons, Phosphor, Feather, Material Symbols), iconStyle (outline|filled|duotone), iconStroke, iconSize, tone, imagery, contrast (aa|aaa), notes.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "spec": {"type": "object", "description": "Design system choices to make (others take defaults)"},
                "skip": {"type": "boolean", "description": "true: this file goes without a design system page, don't propose one again; false: propose one again"}
            }
        }
    })
}

/// Run a command on the file the operation started in (`document`, from `doc.list`), so a tab the
/// person switches to meanwhile is never written to; a file closed meanwhile fails the call.
fn exec(b: &mut dyn figcraft_mcp::Backend, document: Option<u64>, cmd: &str, params: Value) -> Result<Value, String> {
    let mut request = json!({"command": cmd, "params": params});
    if let Some(d) = document {
        request["document"] = json!(d);
    }
    b.call("engine.execute", request)
}

/// The id of the file in front, which the whole operation then works in.
fn front_document(b: &mut dyn figcraft_mcp::Backend) -> Option<u64> {
    let list = match exec(b, None, "doc.list", json!({})) {
        Ok(v) => v,
        Err(e) => {
            log::warn!("can't list the open files: {e}");
            return None;
        }
    };
    list.as_array()?.iter().find(|d| d.get("active").and_then(Value::as_bool) == Some(true))?.get("id")?.as_u64()
}

/// Answer a `design_system` call through the window (or file) the agent works in: the text for
/// the model, and whether it worked.
pub fn call(b: &mut dyn figcraft_mcp::Backend, args: &Value) -> (String, bool) {
    match run(b, args) {
        Ok(text) => (text, true),
        Err(e) => (format!("design_system failed: {e}"), false),
    }
}

fn run(b: &mut dyn figcraft_mcp::Backend, args: &Value) -> Result<String, String> {
    let doc = front_document(b);
    if let Some(skip) = args.get("skip") {
        let skip = skip.as_bool().ok_or("`skip` is true or false")?;
        exec(b, doc, "document.setPluginData", json!({"plugin": DECLINED_PLUGIN, "key": DECLINED_KEY, "value": skip.then_some(DECLINED)}))?;
        return Ok(if skip {
            format!("Kept in the file: it goes without a '{PAGE}' page, so later conversations won't propose one.")
        } else {
            format!("Kept in the file: a design request without a '{PAGE}' page proposes one again.")
        });
    }
    let spec = args.get("spec").or_else(|| args.get("brief")).filter(|v| v.is_object());
    let params = spec.map_or_else(|| json!({}), |s| json!({"spec": s}));
    let r = exec(b, doc, "design.system", params)?;
    let collections = r.get("collections").cloned().unwrap_or(json!([]));
    let guidelines = r.get("guidelines").and_then(Value::as_str);
    if spec.is_none() {
        let listed = if collections.as_array().is_none_or(Vec::is_empty) { "none".to_string() } else { collections.to_string() };
        return Ok(match r.get("page").and_then(Value::as_u64) {
            None if exec(b, doc, "document.pluginData", json!({"plugin": DECLINED_PLUGIN, "key": DECLINED_KEY}))?["value"] == DECLINED => format!(
                "This file has no '{PAGE}' page, and the user chose to go without one: don't propose a design system. Design with the file's own variables, styles and components; make one with `spec` only when the user asks for it. Variable collections: {listed}."
            ),
            None => format!("This file has no '{PAGE}' page yet. Variable collections: {listed}."),
            Some(id) => format!(
                "'{PAGE}' is page {id}; read its frames with design_context. Variable collections: {listed}.\n{}",
                guidelines.unwrap_or("It has no 'Design guidelines' text yet.")
            ),
        });
    }
    let page = r.get("page").and_then(Value::as_u64).ok_or("the design system page is missing after it was made")?;
    let modes: Vec<&str> = r.get("modes").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    Ok(format!(
        "'{PAGE}' is page {page} (first in the file), with {} new variables and styles: {PRIMITIVES} (colour ramps 50-900), {THEME} (roles, modes {}), {SIZES} (Space/…, Radius/S|M|L|Full, Border/…, Icon/…); text styles Display, Heading 1-3, Body large, Body, Body small, Caption, Label, Code; shadow styles Shadow/S, M, L; design.audit settings from the spec; and a 'Design guidelines' text. Lay out the foundations and base components on that page next (the 'Design system setup' skill).\n{}",
        r.get("made").and_then(Value::as_u64).unwrap_or(0),
        modes.join(", "),
        guidelines.unwrap_or_default()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The engine as the agent's tools see it, without a window.
    struct Engine(figcraft_engine::Session);

    impl figcraft_mcp::Backend for Engine {
        fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
            match method {
                "engine.execute" => {
                    let cmd = params["command"].as_str().unwrap_or_default().to_string();
                    self.0.execute(&cmd, &params["params"]).map_err(|e| e.to_string())
                }
                other => Err(format!("not here: {other}")),
            }
        }

        fn has_ui(&self) -> bool {
            false
        }

        fn describe(&self) -> String {
            "test".into()
        }
    }

    #[test]
    fn the_agent_makes_the_design_system_page_with_one_call_and_reads_it_back() {
        let mut engine = Engine(figcraft_engine::Session::new());
        let (text, ok) = call(&mut engine, &json!({}));
        assert!(ok && text.contains("no '00 · Design System' page"), "{text}");

        let spec = json!({"spec": {"product": "Klinik", "primary": "#0F766E", "radius": "Round", "iconSet": "Phosphor", "spacing": 8}});
        let (text, ok) = call(&mut engine, &spec);
        assert!(ok, "{text}");
        let pages = engine.0.execute("page.list", &json!({})).expect("pages");
        assert_eq!(pages[0]["name"], PAGE, "first in the file: {pages}");

        // A later conversation finds the page and the guidelines on it.
        let (text, ok) = call(&mut engine, &json!({}));
        assert!(ok && text.contains("Phosphor") && text.contains("Klinik"), "{text}");
        let vars = engine.0.execute("variable.list", &json!({})).expect("variables");
        assert!(vars["collections"].as_array().into_iter().flatten().any(|c| c["name"] == THEME));
        let audit = engine.0.execute("design.audit", &json!({"scope": "page"})).expect("an audit");
        assert_eq!(audit["grid"], json!(8.0), "the spacing step is the review grid");

        // One call is one undo step.
        let undo_to = engine.0.undo_depth().0;
        let (_, ok) = call(&mut engine, &json!({"spec": {"iconSet": "Feather"}}));
        assert!(ok);
        assert_eq!(engine.0.undo_depth().0, undo_to + 1, "one undo step");

        // Again: the same page and guidelines, updated, not copied.
        let (_, ok) = call(&mut engine, &json!({"spec": {"iconSet": "Lucide"}}));
        assert!(ok);
        let pages = engine.0.execute("page.list", &json!({})).expect("pages");
        assert_eq!(pages.as_array().into_iter().flatten().filter(|p| p["name"] == PAGE).count(), 1);
        let (text, _) = call(&mut engine, &json!({}));
        assert!(text.contains("Lucide"));
        let found = engine.0.execute("node.find", &json!({"name": GUIDELINES, "root": pages[0]["id"]})).expect("find");
        assert_eq!(found["total"], json!(1));
    }

    #[test]
    fn a_declined_design_system_stays_declined_in_the_file_until_asked_again() {
        let mut engine = Engine(figcraft_engine::Session::new());
        let proposes = |engine: &mut Engine| !call(engine, &json!({})).0.contains("don't propose");
        assert!(proposes(&mut engine), "a file without the page gets a proposal");

        let undo_to = engine.0.undo_depth().0;
        let (text, ok) = call(&mut engine, &json!({"skip": true}));
        assert!(ok, "{text}");
        assert_eq!(engine.0.undo_depth().0, undo_to + 1, "the choice is an edit of the file, undone like one");
        // Every later check reads it from the file itself, whichever conversation asks.
        assert!(!proposes(&mut engine));
        assert!(!proposes(&mut engine));
        let pages = engine.0.execute("page.list", &json!({})).expect("pages");
        assert!(!pages.as_array().into_iter().flatten().any(|p| p["name"] == PAGE), "declining makes no page: {pages}");

        assert!(!call(&mut engine, &json!({"skip": "yes"})).1, "only true or false");
        let (_, ok) = call(&mut engine, &json!({"skip": false}));
        assert!(ok && proposes(&mut engine), "asking again brings the proposal back");

        // Declined, then asked for after all: the page is made and read as usual.
        call(&mut engine, &json!({"skip": true}));
        let (_, ok) = call(&mut engine, &json!({"spec": {"product": "Klinik"}}));
        assert!(ok);
        let (text, _) = call(&mut engine, &json!({}));
        assert!(text.contains("Klinik") && !text.contains("don't propose"), "{text}");
    }
}
