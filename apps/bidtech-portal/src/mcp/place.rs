//! Placing SVG, pictures and icons, one or many in a call (`items`): each is a few steps of one
//! `command.batch`, so a call is one undo step and one trip for the agent, however many it places.
//! Pictures by address are fetched at the same time ([`crate::fetch::each`]); the design changes
//! themselves stay in order, in the one batch.

use std::time::Duration;

use base64::Engine as _;
use serde_json::{Value, json};

use super::{MAX_SVG, Worker, num_arg};

/// The most SVGs or icons one call places.
const MAX_ITEMS: usize = 200;
/// The most pictures by address one call fetches.
const MAX_URLS: usize = 50;
/// How long the fetches of one call may take in all.
const FETCH_TIME: Duration = Duration::from_secs(60);

/// What one item becomes: its steps, and which of them answers with the new layer's id (and where
/// in its answer).
struct Steps {
    steps: Vec<Value>,
    id_step: usize,
    id_at: &'static str,
    warning: Option<String>,
}

/// The items of a call (`items`), or its own arguments as the one item; and whether it gave a list.
fn items_of(args: &Value, max: usize) -> Result<(Vec<Value>, bool), String> {
    match args.get("items") {
        None | Some(Value::Null) => Ok((vec![args.clone()], false)),
        Some(Value::Array(a)) if a.is_empty() => Err("`items` is empty".into()),
        Some(Value::Array(a)) if a.len() > max => Err(format!("at most {max} items in one call: split them over several")),
        Some(Value::Array(a)) => Ok((a.clone(), true)),
        Some(_) => Err("`items` must be a list".into()),
    }
}

/// Where attribute `name` of the tag `tag` is: the attribute's start and end (with its value), and
/// its value.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<(usize, usize, &'a str)> {
    let mut from = 0;
    while let Some(found) = tag[from..].find(name) {
        let at = from + found;
        from = at + name.len();
        if !tag[..at].ends_with(char::is_whitespace) {
            continue;
        }
        let rest = tag[from..].trim_start();
        let Some(rest) = rest.strip_prefix('=') else { continue };
        let rest = rest.trim_start();
        let Some(quote) = rest.chars().next().filter(|q| *q == '"' || *q == '\'') else { continue };
        let value_start = tag.len() - rest.len() + 1;
        let value_end = value_start + tag[value_start..].find(quote)?;
        return Some((at, value_end + 1, &tag[value_start..value_end]));
    }
    None
}

/// `svg` drawn `width` wide, in proportion: its root element's `width` and `height` set from its
/// `viewBox` (or its own size). None when it has neither, so its proportions are unknown.
fn sized_svg(svg: &str, width: f64) -> Option<String> {
    let open = svg.find("<svg")?;
    let mut quote = None;
    let close = open
        + svg[open..]
            .char_indices()
            .find(|(_, c)| match (quote, *c) {
                (None, '"' | '\'') => {
                    quote = Some(*c);
                    false
                }
                (Some(q), c) if c == q => {
                    quote = None;
                    false
                }
                (None, '>') => true,
                _ => false,
            })?
            .0;
    let tag = &svg[open..close];
    let number = |v: &str| v.trim().trim_end_matches("px").parse::<f64>().ok().filter(|n| n.is_finite() && *n > 0.0);
    let ratio = match attribute(tag, "viewBox") {
        Some((_, _, vb)) => {
            let v: Vec<f64> = vb.split([' ', ',']).filter(|p| !p.is_empty()).filter_map(|p| p.parse().ok()).collect();
            (v.len() == 4 && v[2] > 0.0 && v[3] > 0.0).then(|| v[3] / v[2])?
        }
        None => number(attribute(tag, "height")?.2)? / number(attribute(tag, "width")?.2)?,
    };
    // The tag without its own width and height, then the new ones.
    let mut bare = tag.to_string();
    for name in ["width", "height"] {
        if let Some((a, b, _)) = attribute(&bare, name) {
            bare.replace_range(a..b, "");
        }
    }
    let sized = bare.replacen("<svg", &format!("<svg width=\"{width}\" height=\"{}\"", width * ratio), 1);
    Some(format!("{}{sized}{}", &svg[..open], &svg[close..]))
}

/// SVG item `k` (`svg`, `name`, `parent`, `x`, `y`, `width`) as steps.
fn svg_steps(item: &Value, k: usize) -> Result<Steps, String> {
    let svg = item.get("svg").and_then(Value::as_str).ok_or("`svg` must be the SVG markup (text)")?;
    if svg.len() > MAX_SVG {
        return Err(format!("an SVG is larger than {} MB", MAX_SVG / (1024 * 1024)));
    }
    if !svg.contains("<svg") {
        return Err("`svg` isn't SVG markup (no <svg> element)".into());
    }
    let mut warning = None;
    let svg = match item.get("width").and_then(Value::as_f64).filter(|w| *w > 0.0) {
        Some(w) => sized_svg(svg, w).unwrap_or_else(|| {
            warning = Some("`width` left out: the SVG has no viewBox or size to keep in proportion".to_string());
            svg.to_string()
        }),
        None => svg.to_string(),
    };
    let name = item.get("name").and_then(Value::as_str).unwrap_or("SVG");
    let (spot, made) = (format!("spot{k}"), format!("svg{k}"));
    let mut frame = json!({"type": "frame", "name": name, "x": num_arg(item, "x"), "y": num_arg(item, "y"), "width": 1, "height": 1});
    if let Some(p) = item.get("parent").filter(|p| !p.is_null()) {
        frame["parent"] = p.clone();
    }
    Ok(Steps {
        steps: vec![
            json!({"command": "node.create", "as": spot, "params": frame}),
            json!({"command": "edit.pasteReplace", "as": made, "params": {"ids": [{"$ref": spot}], "svg": svg}}),
            json!({"command": "node.set", "params": {"ids": [{"$ref": made, "field": "ids/0"}], "name": name}}),
        ],
        id_step: 1,
        id_at: "/ids/0",
        warning,
    })
}

/// Icon item `k` (`name`, `library`, `variant`, `size`, `color`, `parent`, `x`, `y`) as steps:
/// the engine's `icons.insert`, then into its frame.
fn icon_steps(item: &Value, k: usize) -> Result<Steps, String> {
    let name = item.get("name").and_then(Value::as_str).ok_or("`name` must be an icon's name (icons.search finds them)")?;
    let library = item.get("library").and_then(Value::as_str).unwrap_or("phosphor");
    crate::icons::ready(Some(library))?;
    let icon = format!("icon{k}");
    let mut insert = json!({"library": library, "name": name, "size": item.get("size").and_then(Value::as_f64).unwrap_or(24.0)});
    for key in ["variant", "color"] {
        if let Some(v) = item.get(key).filter(|v| !v.is_null()) {
            insert[key] = v.clone();
        }
    }
    let mut steps = vec![json!({"command": "icons.insert", "as": icon, "params": insert})];
    let parent = item.get("parent").filter(|p| !p.is_null());
    if let Some(p) = parent {
        steps.push(json!({"command": "node.reparent", "params": {"ids": [{"$ref": icon}], "parent": p}}));
    }
    // Where in its frame (the frame's top left without x and y); on the page, where asked.
    if parent.is_some() || item.get("x").is_some() || item.get("y").is_some() {
        steps.push(json!({"command": "node.set", "params": {"ids": [{"$ref": icon}], "props": {"x": num_arg(item, "x"), "y": num_arg(item, "y")}}}));
    }
    Ok(Steps { steps, id_step: 0, id_at: "/id", warning: None })
}

/// A picture item `k` as steps: on its own layer, or as the picture of `target` (in place of the
/// pictures it has unless `append`).
fn picture_steps(item: &Value, bytes: &[u8], name: &str, kept: Option<Value>) -> Steps {
    let mut p = json!({"data": base64::engine::general_purpose::STANDARD.encode(bytes), "name": name});
    for key in ["parent", "x", "y", "width", "height", "mode", "target"] {
        if let Some(v) = item.get(key).filter(|v| !v.is_null()) {
            p[key] = v.clone();
        }
    }
    match (kept, item.get("target").and_then(Value::as_u64)) {
        (Some(kept), Some(t)) => Steps {
            steps: vec![
                json!({"command": "node.set", "params": {"ids": [t], "props": {"fills": kept}}}),
                json!({"command": "image.place", "params": p}),
            ],
            id_step: 1,
            id_at: "/id",
            warning: None,
        },
        _ => Steps { steps: vec![json!({"command": "image.place", "params": p})], id_step: 0, id_at: "/id", warning: None },
    }
}

impl Worker {
    /// Run the items' steps as one batch (one undo step): each new layer's id and bounds.
    fn run_items(&mut self, items: Vec<Steps>, label: &str) -> Result<Vec<Value>, String> {
        let mut steps = Vec::new();
        let mut at = Vec::new();
        for s in items {
            at.push((steps.len() + s.id_step, s.id_at));
            steps.extend(s.steps);
        }
        let done = self.exec("command.batch", &json!({"commands": steps, "label": label}))?;
        at.into_iter()
            .map(|(i, ptr)| {
                let id = done.get(i).and_then(|r| r.pointer(ptr)).and_then(Value::as_u64).ok_or("a step made no layer")?;
                let (x, y, w, h) = self.bounds(id).unwrap_or_default();
                Ok(json!({"id": id, "x": x, "y": y, "width": w, "height": h}))
            })
            .collect()
    }

    /// The answer to a placing call: the one layer, or `placed` for a list; and any warnings.
    fn placed(mut placed: Vec<Value>, many: bool, warnings: Vec<Value>) -> Value {
        let mut out = if many { json!({"placed": placed}) } else { placed.pop().unwrap_or(Value::Null) };
        if !warnings.is_empty() {
            out["warnings"] = json!(warnings);
        }
        out
    }

    /// `place_svg`: SVG markup as editable vector layers.
    pub(super) fn place_svg(&mut self, args: &Value) -> Result<Value, String> {
        let (items, many) = items_of(args, MAX_ITEMS)?;
        let mut all = Vec::with_capacity(items.len());
        let mut warnings = Vec::new();
        for (k, item) in items.iter().enumerate() {
            let s = svg_steps(item, k).map_err(|e| if many { format!("item {k}: {e}") } else { e })?;
            if let Some(w) = &s.warning {
                warnings.push(json!({"item": k, "warning": w}));
            }
            all.push(s);
        }
        let placed = self.run_items(all, if many { "Place SVGs" } else { "Place SVG" })?;
        Ok(Self::placed(placed, many, warnings))
    }

    /// `place_icon`: icons of the server's libraries as vector layers.
    pub(super) fn place_icon(&mut self, args: &Value) -> Result<Value, String> {
        let (items, many) = items_of(args, MAX_ITEMS)?;
        let mut all = Vec::with_capacity(items.len());
        for (k, item) in items.iter().enumerate() {
            all.push(icon_steps(item, k).map_err(|e| if many { format!("item {k}: {e}") } else { e })?);
        }
        let placed = self.run_items(all, if many { "Place icons" } else { "Place icon" })?;
        Ok(Self::placed(placed, many, Vec::new()))
    }

    /// A picture's steps: SVG as vector layers, anything else as a layer filled with it (or the
    /// picture of `target`).
    fn picture_or_svg(&self, item: &Value, mime: &str, bytes: Vec<u8>, name: &str, k: usize) -> Result<Steps, String> {
        let name = item.get("name").and_then(Value::as_str).unwrap_or(name).to_string();
        if mime == "image/svg+xml" {
            let svg = String::from_utf8(bytes).map_err(|_| "the SVG isn't text")?;
            let mut a = item.clone();
            a["svg"] = json!(svg);
            a["name"] = json!(name);
            // On a layer: inside it when it is a frame, else in its place; as wide as it is.
            if let Some(t) = item.get("target").and_then(Value::as_u64) {
                let (inside, parent, x, y, width) = {
                    let h = self.headless.borrow();
                    let doc = h.session.doc().map_err(|e| e.to_string())?;
                    let n = doc.node(figcraft_engine::doc::NodeId(t)).ok_or("`target` isn't a layer of this file")?;
                    let c = n.transform.as_coeffs();
                    (n.kind.is_frame_like(), n.parent.map(|p| p.0), c[4], c[5], n.width)
                };
                if inside {
                    a["parent"] = json!(t);
                    a["x"] = json!(0);
                    a["y"] = json!(0);
                } else {
                    a["parent"] = parent.map_or(Value::Null, |p| json!(p));
                    a["x"] = json!(x);
                    a["y"] = json!(y);
                }
                if a.get("width").is_none_or(Value::is_null) {
                    a["width"] = json!(width);
                }
            }
            return svg_steps(&a, k);
        }
        // On an existing layer the picture takes the place of its pictures, unless `append` asks
        // to add it over them.
        let append = item.get("append").and_then(Value::as_bool) == Some(true);
        let kept = match item.get("target").and_then(Value::as_u64).filter(|_| !append) {
            Some(t) => Some(self.fills_without_pictures(t)?),
            None => None,
        };
        Ok(picture_steps(item, &bytes, &name, kept))
    }

    /// `place_asset`: a picture kept on the portal.
    pub(super) fn place_asset(&mut self, args: &Value) -> Result<Value, String> {
        let id = args.get("asset").and_then(Value::as_str).ok_or("`asset` must be an asset id from list_assets")?;
        let (asset, _) = crate::assets::find(&self.app.db, self.user, id)?.ok_or("no such asset, or you don't have access")?;
        let bytes = crate::assets::bytes(self.app.blobs.as_ref(), &asset)?;
        let steps = self.picture_or_svg(args, &asset.mime, bytes, &asset.name, 0)?;
        let warnings = steps.warning.iter().map(|w| json!({"item": 0, "warning": w})).collect();
        let placed = self.run_items(vec![steps], "Place picture")?;
        Ok(Self::placed(placed, false, warnings))
    }

    /// `place_image_url`: pictures from public addresses, fetched at the same time, checked as an
    /// upload is, placed in one batch (and kept as assets with `save`).
    pub(super) fn place_image_url(&mut self, args: &Value) -> Result<Value, String> {
        let (items, many) = items_of(args, MAX_URLS)?;
        let urls: Vec<String> = items
            .iter()
            .enumerate()
            .map(|(k, i)| {
                i.get("url").and_then(Value::as_str).map(str::to_string).ok_or_else(|| {
                    if many { format!("item {k}: `url` must be an https:// address") } else { "`url` must be an https:// address".into() }
                })
            })
            .collect::<Result<_, _>>()?;
        let fetched = crate::fetch::each(urls.len(), crate::fetch::AT_ONCE, FETCH_TIME, "too many pictures, or they took too long", |i| {
            crate::fetch::picture(&urls[i])
        });
        let mut all = Vec::new();
        let (mut assets, mut failed, mut warnings) = (Vec::new(), Vec::new(), Vec::new());
        for (k, (item, got)) in items.iter().zip(fetched).enumerate() {
            let one = (|| -> Result<(Steps, Value), String> {
                let pic = crate::assets::ingest(&got?).map_err(str::to_string)?;
                let name = urls[k].split(['?', '#']).next().map(crate::assets::name_from).unwrap_or_else(|| "Image".into());
                let mut asset = Value::Null;
                if item.get("save").and_then(Value::as_bool) == Some(true) {
                    let folder = self.asset_folder(&json!({}))?;
                    let a =
                        crate::assets::add(&self.app.db, self.app.blobs.as_ref(), self.user, folder, &name, &pic.bytes)?.map_err(str::to_string)?;
                    asset = json!(a.id);
                }
                Ok((self.picture_or_svg(item, pic.mime, pic.bytes, &name, k)?, asset))
            })();
            match one {
                Ok((s, asset)) => {
                    if let Some(w) = &s.warning {
                        warnings.push(json!({"item": k, "warning": w}));
                    }
                    all.push(s);
                    assets.push(asset);
                }
                Err(e) if !many => return Err(e),
                Err(e) => failed.push(json!({"item": k, "url": urls[k].chars().take(200).collect::<String>(), "why": e})),
            }
        }
        if all.is_empty() {
            return Ok(json!({"placed": [], "failed": failed}));
        }
        let mut placed = self.run_items(all, if many { "Place pictures" } else { "Place picture" })?;
        for (p, a) in placed.iter_mut().zip(assets) {
            p["asset"] = a;
        }
        let mut out = Self::placed(placed, many, warnings);
        if many {
            out["failed"] = json!(failed);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_svg_is_sized_in_proportion_to_its_view_box() {
        let svg = r#"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" width="10" viewBox="0 0 24 12" height='5'><path d="M0 0h24v12H0z"/></svg>"#;
        let sized = sized_svg(svg, 48.0).expect("sized");
        assert!(sized.contains(r#"width="48""#) && sized.contains(r#"height="24""#), "{sized}");
        assert!(!sized.contains("height='5'") && !sized.contains(r#"width="10""#), "the old size goes: {sized}");
        assert!(sized.starts_with("<?xml") && sized.ends_with("</svg>"), "the rest stays: {sized}");
        // Its own size when it has no viewBox; nothing when it has neither.
        assert!(sized_svg(r#"<svg width="20px" height="10px"></svg>"#, 40.0).is_some_and(|s| s.contains(r#"height="20""#)));
        assert_eq!(sized_svg("<svg><g/></svg>", 40.0), None);
    }

    #[test]
    fn a_call_places_one_thing_or_a_list() {
        assert!(!items_of(&json!({"svg": "<svg/>"}), 5).unwrap().1);
        assert_eq!(items_of(&json!({"items": [{}, {}]}), 5).unwrap().0.len(), 2);
        assert!(items_of(&json!({"items": []}), 5).is_err());
        assert!(items_of(&json!({"items": [{}, {}, {}]}), 2).is_err());
    }
}
