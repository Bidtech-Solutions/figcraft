//! A web page as layers (`import_dom`): the agent runs [`SNAPSHOT_SCRIPT`] in a browser it
//! controls (Playwright, Chrome DevTools) and passes what it returns; the portal turns that tree of
//! boxes and computed styles into frames, text and pictures in one undo step. The server has no
//! browser of its own, so it never loads a page itself.
//!
//! The script is JavaScript the agent runs in its own browser, kept here as text: a departure
//! from AGENTS.md rule 11 like the Playwright tests (docs/bidtech/progres.md).

use std::collections::HashSet;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use super::{Worker, annotations, op_id_schema};

/// The most elements an import makes layers of.
const MAX_NODES: usize = 5000;
/// The most pictures an import fetches.
const MAX_IMAGES: usize = 50;
/// How long fetching an import's pictures may take in all.
const IMAGE_TIME: Duration = Duration::from_secs(90);
/// The largest snapshot taken, in bytes of JSON.
const MAX_SNAPSHOT: usize = 30 * 1024 * 1024;
/// The largest inline SVG kept.
const MAX_INLINE_SVG: usize = 256 * 1024;
/// How deep the tree may go.
const MAX_DEPTH: usize = 200;

pub(super) const TOOLS: &[&str] = &["import_dom", "dom_snapshot_script"];

/// Run in the page (as an expression: it returns the snapshot as JSON text). It walks the visible
/// elements of the body: each one's box on the page, the computed styles a design keeps, its
/// text runs with their own boxes, pictures and inline SVG.
pub(super) const SNAPSHOT_SCRIPT: &str = r##"(() => {
  const MAX = 5000, MAX_SVG = 256 * 1024;
  let count = 0;
  const sx = window.scrollX, sy = window.scrollY;
  const px = (v) => { const n = parseFloat(v); return Number.isFinite(n) ? n : 0; };
  const box = (r) => ({ x: r.left + sx, y: r.top + sy, w: r.width, h: r.height });
  const font = (cs) => ({
    family: cs.fontFamily, size: px(cs.fontSize), weight: parseInt(cs.fontWeight, 10) || 400, style: cs.fontStyle,
    lineHeight: cs.lineHeight, letterSpacing: cs.letterSpacing, align: cs.textAlign, transform: cs.textTransform,
    decoration: cs.textDecorationLine, color: cs.color, whiteSpace: cs.whiteSpace,
  });
  const look = (cs) => ({
    background: cs.backgroundColor, backgroundImage: cs.backgroundImage, opacity: px(cs.opacity),
    radius: [cs.borderTopLeftRadius, cs.borderTopRightRadius, cs.borderBottomRightRadius, cs.borderBottomLeftRadius].map(px),
    border: { width: Math.max(px(cs.borderTopWidth), px(cs.borderRightWidth), px(cs.borderBottomWidth), px(cs.borderLeftWidth)),
      color: cs.borderTopStyle !== "none" ? cs.borderTopColor : cs.borderBottomColor },
    shadow: cs.boxShadow, overflow: cs.overflow, objectFit: cs.objectFit,
  });
  const textOf = (node, cs) => {
    const raw = node.textContent || "";
    const text = cs.whiteSpace.startsWith("pre") ? raw : raw.replace(/\s+/g, " ").trim();
    if (!text) return null;
    const range = document.createRange();
    range.selectNodeContents(node);
    const r = range.getBoundingClientRect();
    if (r.width === 0 || r.height === 0) return null;
    count++;
    return { tag: "#text", text, box: box(r), style: font(cs) };
  };
  const walk = (el) => {
    if (count >= MAX) return null;
    const cs = getComputedStyle(el);
    if (cs.display === "none" || cs.visibility === "hidden" || px(cs.opacity) === 0) return null;
    const r = el.getBoundingClientRect();
    const tag = el.tagName.toLowerCase();
    count++;
    const node = { tag, name: tag + (el.id ? "#" + el.id : el.classList.length ? "." + el.classList[0] : ""), box: box(r), style: look(cs), children: [] };
    if (tag === "img") { node.img = el.currentSrc || el.src; return node; }
    if (tag === "svg") { const s = el.outerHTML; if (s.length <= MAX_SVG) node.svg = s; return node; }
    if (tag === "input" || tag === "textarea" || tag === "select") {
      const value = tag === "select" ? (el.selectedOptions[0] || {}).text : el.value || el.placeholder;
      if (value && el.type !== "password" && el.type !== "hidden") {
        const pl = px(cs.paddingLeft) + px(cs.borderLeftWidth), pt = px(cs.paddingTop) + px(cs.borderTopWidth);
        node.children.push({ tag: "#text", text: String(value), box: { x: r.left + sx + pl, y: r.top + sy + pt, w: Math.max(1, r.width - 2 * pl), h: Math.max(1, r.height - 2 * pt) },
          style: Object.assign(font(cs), el.value ? {} : { color: getComputedStyle(el, "::placeholder").color }) });
      }
      return node;
    }
    for (const c of el.childNodes) {
      if (count >= MAX) break;
      if (c.nodeType === Node.TEXT_NODE) { const t = textOf(c, cs); if (t) node.children.push(t); }
      else if (c.nodeType === Node.ELEMENT_NODE && !["script", "style", "noscript", "template", "head"].includes(c.tagName.toLowerCase())) {
        const k = walk(c); if (k) node.children.push(k);
      }
    }
    if ((r.width === 0 || r.height === 0) && node.children.length === 0) { count--; return null; }
    return node;
  };
  const root = walk(document.body);
  return JSON.stringify({ version: 1, url: location.href, title: document.title, viewport: { width: innerWidth, height: innerHeight },
    page: { width: document.documentElement.scrollWidth, height: document.documentElement.scrollHeight }, truncated: count >= MAX, root });
})()"##;

pub(super) fn tools() -> Vec<Value> {
    vec![
        json!({
            "name": "dom_snapshot_script",
            "title": "Get the page snapshot script",
            "description": "The JavaScript to run in a web page (in a browser you control: Playwright page.evaluate, Chrome DevTools) to take the snapshot import_dom turns into layers. It returns JSON text: pass it to import_dom as `snapshot`. The server can't load pages itself.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false},
            "annotations": annotations("Get the page snapshot script", true, true),
        }),
        json!({
            "name": "import_dom",
            "title": "Import a web page",
            "description": "Turn a web page snapshot (from dom_snapshot_script) into layers of the open file, in one undo step: a frame per element with a background, border, shadow or clipping, text with its font, size, weight, colour, line height and alignment, and pictures (fetched from their public https address; inline SVG as vectors). At most 5000 elements and 50 pictures. Returns the new frame's id.",
            "inputSchema": {"type": "object", "properties": {
                "snapshot": {"description": "what the script returned (JSON text, or the object)"},
                "parent": {"type": "integer", "description": "the frame to put it in (default the page)"},
                "x": {"type": "number"}, "y": {"type": "number"},
                "scale": {"type": "number", "description": "e.g. 0.5 for half size (default 1)"},
                "name": {"type": "string"},
                "images": {"type": "boolean", "description": "fetch pictures (default true); false leaves grey boxes"},
                "opId": op_id_schema(),
            }, "required": ["snapshot"], "additionalProperties": false},
            "annotations": {"title": "Import a web page", "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": true},
        }),
    ]
}

/// A colour from a computed style, None when it draws nothing.
fn colour(css: Option<&Value>) -> Option<String> {
    let s = css?.as_str()?.trim();
    if s.is_empty() || s == "transparent" || s == "none" {
        return None;
    }
    if let Some(inner) = s.strip_prefix("rgba(").or_else(|| s.strip_prefix("rgb(")).and_then(|r| r.strip_suffix(')')) {
        let parts: Vec<&str> = inner.split([',', '/', ' ']).map(str::trim).filter(|p| !p.is_empty()).collect();
        if parts.len() == 4 {
            let a = parts[3].strip_suffix('%').map_or_else(|| parts[3].parse::<f64>().ok(), |p| p.parse::<f64>().ok().map(|v| v / 100.0));
            if a.is_some_and(|a| a <= 0.0) {
                return None;
            }
        }
    }
    Some(s.to_string())
}

fn num(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).filter(|n| n.is_finite()).unwrap_or(0.0)
}

/// A CSS length in pixels ("24px"), None for "normal" and the like.
fn length(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().strip_suffix("px").and_then(|n| n.trim().parse().ok()),
        _ => None,
    }
}

/// Split a CSS list at its top-level commas (not those inside `rgba(…)`).
fn top_level(s: &str) -> Vec<&str> {
    let (mut out, mut depth, mut start) = (Vec::new(), 0i32, 0);
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                out.push(s[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(s[start..].trim());
    out
}

/// A computed `box-shadow` as effects.
fn shadows(css: Option<&Value>) -> Vec<Value> {
    let Some(s) = css.and_then(Value::as_str).filter(|s| *s != "none") else { return Vec::new() };
    top_level(s)
        .into_iter()
        .filter_map(|one| {
            let inset = one.contains("inset");
            let (colour_part, rest) = match one.find(')') {
                Some(end) if one.starts_with("rgb") => (&one[..=end], &one[end + 1..]),
                _ => ("rgba(0, 0, 0, 0.25)", one),
            };
            let n: Vec<f64> = rest
                .split_whitespace()
                .filter_map(|t| t.strip_suffix("px").and_then(|v| v.parse().ok()).or(if t == "0" { Some(0.0) } else { None }))
                .collect();
            if n.len() < 2 {
                return None;
            }
            colour(Some(&json!(colour_part)))?;
            Some(json!({
                "type": if inset { "innerShadow" } else { "dropShadow" },
                "color": colour_part,
                "offset": [n[0], n[1]],
                "radius": n.get(2).copied().unwrap_or(0.0),
                "spread": n.get(3).copied().unwrap_or(0.0),
            }))
        })
        .collect()
}

const GENERIC: &[&str] = &[
    "serif",
    "sans-serif",
    "monospace",
    "cursive",
    "fantasy",
    "system-ui",
    "ui-sans-serif",
    "ui-serif",
    "ui-monospace",
    "-apple-system",
    "blinkmacsystemfont",
];

/// The family to set text in: the first of the CSS list the server has, else the first that isn't
/// generic (another font stands in), else None (the default).
fn family(css: &str, have: &HashSet<String>) -> Option<String> {
    let names: Vec<String> = top_level(css).into_iter().map(|f| f.trim_matches(['"', '\'']).trim().to_string()).filter(|f| !f.is_empty()).collect();
    names.iter().find(|f| have.contains(&f.to_lowercase())).or_else(|| names.iter().find(|f| !GENERIC.contains(&f.to_lowercase().as_str()))).cloned()
}

fn style_name(weight: i64, italic: bool) -> String {
    let w = match weight {
        ..=150 => "Thin",
        151..=250 => "ExtraLight",
        251..=350 => "Light",
        351..=450 => "Regular",
        451..=550 => "Medium",
        551..=650 => "SemiBold",
        651..=750 => "Bold",
        751..=850 => "ExtraBold",
        _ => "Black",
    };
    match (w, italic) {
        ("Regular", true) => "Italic".into(),
        (w, true) => format!("{w} Italic"),
        (w, false) => w.into(),
    }
}

/// A picture to fetch and put on a layer the batch made.
struct Picture {
    target: String,
    src: String,
    fit: &'static str,
}

/// What a snapshot becomes: the batch's steps, and the pictures to put on its layers after.
struct Plan<'a> {
    steps: Vec<Value>,
    pictures: Vec<Picture>,
    svgs: usize,
    scale: f64,
    fonts: &'a HashSet<String>,
    skipped: usize,
}

impl Plan<'_> {
    fn add(&mut self, command: &str, as_: &str, params: Value) -> bool {
        if self.steps.len() >= MAX_NODES {
            self.skipped += 1;
            return false;
        }
        self.steps.push(json!({"command": command, "as": as_, "params": params}));
        true
    }

    /// Position `b` (page coordinates) inside a parent whose top left is `origin`.
    fn place(&self, p: &mut Value, b: &Map<String, Value>, origin: (f64, f64)) {
        p["x"] = json!((num(b.get("x")) - origin.0) * self.scale);
        p["y"] = json!((num(b.get("y")) - origin.1) * self.scale);
        p["width"] = json!((num(b.get("w")) * self.scale).max(1.0));
        p["height"] = json!((num(b.get("h")) * self.scale).max(1.0));
    }

    fn text(&mut self, el: &Value, parent: &str, origin: (f64, f64)) {
        let Some(b) = el.get("box").and_then(Value::as_object) else { return };
        let text = el.get("text").and_then(Value::as_str).unwrap_or("");
        if text.is_empty() {
            return;
        }
        let st = el.get("style").cloned().unwrap_or(json!({}));
        let size = num(st.get("size")).max(1.0) * self.scale;
        let mut props = json!({"fontSize": size});
        if let Some(f) = st.get("family").and_then(Value::as_str).and_then(|f| family(f, self.fonts)) {
            props["fontFamily"] = json!(f);
        }
        let weight = st.get("weight").and_then(Value::as_i64).unwrap_or(400);
        let italic = st.get("style").and_then(Value::as_str).is_some_and(|s| s == "italic" || s == "oblique");
        props["fontStyle"] = json!(style_name(weight, italic));
        props["fontWeight"] = json!(weight);
        if let Some(lh) = length(st.get("lineHeight")) {
            props["lineHeight"] = json!(lh * self.scale);
        }
        if let Some(ls) = length(st.get("letterSpacing")) {
            props["letterSpacing"] = json!(ls * self.scale);
        }
        let align = match st.get("align").and_then(Value::as_str).unwrap_or("left") {
            "center" => "center",
            "right" | "end" => "right",
            "justify" => "justified",
            _ => "left",
        };
        props["textAlign"] = json!(align);
        match st.get("transform").and_then(Value::as_str) {
            Some("uppercase") => props["textCase"] = json!("upper"),
            Some("lowercase") => props["textCase"] = json!("lower"),
            Some("capitalize") => props["textCase"] = json!("title"),
            _ => {}
        }
        if st.get("decoration").and_then(Value::as_str).is_some_and(|d| d.contains("underline")) {
            props["textDecoration"] = json!("underline");
        }
        props["fills"] = match colour(st.get("color")) {
            Some(c) => json!([c]),
            None => json!([]),
        };
        // One line in the page: let it set on one line here too (a font a little wider than the
        // browser's mustn't wrap it); more: wrap at the page's width.
        let one_line = num(b.get("h")) * self.scale <= size * 1.9;
        props["textAutoResize"] = json!(if one_line { "widthAndHeight" } else { "height" });
        let mut p =
            json!({"type": "text", "text": text, "name": text.chars().take(40).collect::<String>(), "parent": {"$ref": parent}, "props": props});
        self.place(&mut p, b, origin);
        if let Some(o) = p.as_object_mut() {
            o.remove("height");
            if one_line {
                o.remove("width");
            }
        }
        let id = format!("n{}", self.steps.len());
        self.add("node.create", &id, p);
    }

    /// Element `el` and what is inside it, under `parent` (its top left on the page is `origin`).
    fn element(&mut self, el: &Value, parent: &str, origin: (f64, f64), depth: usize) {
        if depth > MAX_DEPTH {
            self.skipped += 1;
            return;
        }
        if el.get("tag").and_then(Value::as_str) == Some("#text") {
            self.text(el, parent, origin);
            return;
        }
        let Some(b) = el.get("box").and_then(Value::as_object) else { return };
        let st = el.get("style").cloned().unwrap_or(json!({}));
        let name = el.get("name").and_then(Value::as_str).unwrap_or("Element").chars().take(60).collect::<String>();
        let kids = el.get("children").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        let fill = colour(st.get("background"));
        let border = num(st.pointer("/border/width"));
        let border_colour = colour(st.pointer("/border/color")).filter(|_| border > 0.0);
        let effects = shadows(st.get("shadow"));
        let clips = st.get("overflow").and_then(Value::as_str).is_some_and(|o| o.contains("hidden") || o.contains("clip"));
        let bg_image = st.get("backgroundImage").and_then(Value::as_str).and_then(|s| s.strip_prefix("url(")).and_then(|s| s.strip_suffix(')'));
        let picture = el.get("img").and_then(Value::as_str).or(bg_image.map(|s| s.trim_matches(['"', '\''])));
        let svg = el.get("svg").and_then(Value::as_str).filter(|s| s.len() <= MAX_INLINE_SVG);
        let opacity = st.get("opacity").and_then(Value::as_f64).filter(|o| *o < 1.0);
        let shows =
            fill.is_some() || border_colour.is_some() || !effects.is_empty() || (clips && !kids.is_empty()) || picture.is_some() || opacity.is_some();
        if !shows && svg.is_none() && kids.len() < 2 {
            // Nothing of its own to draw: what is inside goes straight into the parent.
            for k in kids {
                self.element(k, parent, origin, depth + 1);
            }
            return;
        }
        let id = format!("n{}", self.steps.len());
        let mut props = json!({"fills": fill.map_or(json!([]), |f| json!([f])), "clip": clips});
        let radius: Vec<f64> =
            st.get("radius").and_then(Value::as_array).map(|r| r.iter().map(|v| num(Some(v)) * self.scale).collect()).unwrap_or_default();
        if radius.iter().any(|r| *r > 0.0) {
            props["cornerRadius"] = if radius.windows(2).all(|w| w[0] == w[1]) { json!(radius[0]) } else { json!(radius) };
        }
        if let Some(c) = border_colour {
            props["strokes"] = json!([c]);
            props["strokeWeight"] = json!(border * self.scale);
            props["strokeAlign"] = json!("inside");
        }
        if !effects.is_empty() {
            props["effects"] = json!(effects);
        }
        if let Some(o) = opacity {
            props["opacity"] = json!(o);
        }
        let mut p = json!({"type": "frame", "name": name, "parent": {"$ref": parent}, "props": props});
        self.place(&mut p, b, origin);
        if !self.add("node.create", &id, p) {
            return;
        }
        if let Some(svg) = svg {
            let as_ = format!("{id}svg");
            if self.add("edit.pasteReplace", &as_, json!({"ids": [{"$ref": &id}], "svg": svg})) {
                self.svgs += 1;
            }
            return;
        }
        if let Some(src) = picture {
            let fit = match st.get("objectFit").and_then(Value::as_str) {
                Some("contain") => "fit",
                Some("fill") => "fill",
                _ => "crop",
            };
            self.pictures.push(Picture { target: id.clone(), src: src.to_string(), fit });
        }
        let here = (num(b.get("x")), num(b.get("y")));
        for k in kids {
            self.element(k, &id, here, depth + 1);
        }
    }
}

impl Worker {
    pub(super) fn dom_tool(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        match name {
            "dom_snapshot_script" => Ok(json!({
                "script": SNAPSHOT_SCRIPT,
                "how": "Run it as an expression in the page, after it has loaded and at the width you want (e.g. Playwright: const snapshot = await page.evaluate(script)). Pass the JSON text it returns to import_dom as `snapshot`.",
            })),
            "import_dom" => self.import_dom(args),
            other => Err(format!("unknown tool `{other}`")),
        }
    }

    fn import_dom(&mut self, args: &Value) -> Result<Value, String> {
        let snap: Value = match args.get("snapshot") {
            Some(Value::String(s)) => {
                if s.len() > MAX_SNAPSHOT {
                    return Err(format!("the snapshot is larger than {} MB", MAX_SNAPSHOT / (1024 * 1024)));
                }
                serde_json::from_str(s).map_err(|e| format!("`snapshot` isn't the script's JSON: {e}"))?
            }
            Some(v @ Value::Object(_)) => v.clone(),
            _ => return Err("`snapshot` must be what dom_snapshot_script's script returned".into()),
        };
        if snap.get("url").and_then(Value::as_str).is_some() && snap.get("root").is_none() {
            return Err("the snapshot has no page in it: run the script after the page has loaded".into());
        }
        let root = snap.get("root").filter(|r| r.is_object()).ok_or("the snapshot has no `root`: take it with dom_snapshot_script's script (a page address alone can't be imported: the server has no browser)")?;
        let scale = args.get("scale").and_then(Value::as_f64).filter(|s| *s > 0.0 && *s <= 10.0).unwrap_or(1.0);
        let fonts: HashSet<String> = self
            .exec("text.fonts", &json!({}))
            .ok()
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|f| f.as_str().or_else(|| f.get("family").and_then(Value::as_str)).map(str::to_lowercase))
            .collect();
        let mut plan = Plan { steps: Vec::new(), pictures: Vec::new(), svgs: 0, scale, fonts: &fonts, skipped: 0 };
        // The root frame, at the place asked, holds the page.
        let rb = root.get("box").and_then(Value::as_object).cloned().unwrap_or_default();
        let title = args
            .get("name")
            .and_then(Value::as_str)
            .or(snap.get("title").and_then(Value::as_str))
            .filter(|t| !t.trim().is_empty())
            .unwrap_or("Imported page");
        let mut top = json!({
            "type": "frame", "name": title.chars().take(80).collect::<String>(),
            "x": num(args.get("x")), "y": num(args.get("y")),
            "width": (num(rb.get("w")).max(num(snap.pointer("/page/width"))) * scale).max(1.0),
            "height": (num(rb.get("h")).max(num(snap.pointer("/page/height"))) * scale).max(1.0),
            "props": {"fills": ["#FFFFFF"], "clip": true},
        });
        if let Some(p) = args.get("parent").filter(|p| !p.is_null()) {
            top["parent"] = p.clone();
        }
        plan.steps.push(json!({"command": "node.create", "as": "page", "params": top}));
        let origin = (0.0, 0.0);
        let body = {
            let mut b = root.clone();
            // The body's own box is placed in the page frame like any element.
            b["name"] = json!("body");
            b
        };
        plan.element(&body, "page", origin, 1);
        let (mut steps, pictures, svgs, skipped) = (plan.steps, plan.pictures, plan.svgs, plan.skipped);
        let layers = steps.len();
        // Pictures first (each one a fetch, at most MAX_IMAGES in IMAGE_TIME), so they go into the
        // same batch: the import is one undo step.
        let (mut placed, mut failed) = (0, Vec::new());
        let short = |src: &str| src.chars().take(200).collect::<String>();
        let fetch = args.get("images").and_then(Value::as_bool) != Some(false);
        let start = Instant::now();
        for (i, pic) in pictures.iter().enumerate() {
            if !fetch {
                failed.push(json!({"src": short(&pic.src), "why": "images: false"}));
                continue;
            }
            if i >= MAX_IMAGES || start.elapsed() > IMAGE_TIME {
                failed.push(json!({"src": short(&pic.src), "why": "too many pictures, or they took too long"}));
                continue;
            }
            match picture_bytes(&pic.src).and_then(|b| picture_data(&b)) {
                Ok(data) => {
                    steps.push(json!({"command": "image.place", "params": {"data": data, "target": {"$ref": pic.target}, "mode": pic.fit}}));
                    placed += 1;
                }
                Err(e) => failed.push(json!({"src": short(&pic.src), "why": e})),
            }
        }
        let done = self.exec("command.batch", &json!({"commands": steps, "label": "Import page"}))?;
        let id = done.pointer("/0/id").and_then(Value::as_u64).ok_or("the import made no layers")?;
        let (x, y, w, h) = self.bounds(id).unwrap_or_default();
        let mut out = json!({
            "id": id, "x": x, "y": y, "width": w, "height": h,
            "layers": layers, "svg": svgs, "pictures": {"placed": placed, "failed": failed},
        });
        if skipped > 0 || snap.get("truncated").and_then(Value::as_bool) == Some(true) {
            out["truncated"] = json!(format!("the page has more than {MAX_NODES} elements: the rest were left out"));
        }
        Ok(out)
    }
}

/// A picture's bytes from a public https address or a `data:` address.
fn picture_bytes(src: &str) -> Result<Vec<u8>, String> {
    if let Some(rest) = src.strip_prefix("data:") {
        use base64::Engine as _;
        let (meta, data) = rest.split_once(',').ok_or("a data: address without data")?;
        if !meta.ends_with(";base64") {
            return Err("only base64 data: addresses".into());
        }
        return base64::engine::general_purpose::STANDARD.decode(data.trim()).map_err(|e| format!("bad base64: {e}"));
    }
    crate::fetch::picture(src)
}

/// A picture checked and scaled down as an upload is, as base64 for `image.place`.
fn picture_data(bytes: &[u8]) -> Result<String, String> {
    let pic = crate::assets::ingest(bytes).map_err(str::to_string)?;
    if pic.mime == "image/svg+xml" {
        return Err("SVG pictures by address aren't placed: inline SVG is".into());
    }
    use base64::Engine as _;
    Ok(base64::engine::general_purpose::STANDARD.encode(&pic.bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_that_draw_nothing_are_left_out() {
        assert_eq!(colour(Some(&json!("rgba(0, 0, 0, 0)"))), None);
        assert_eq!(colour(Some(&json!("transparent"))), None);
        assert_eq!(colour(Some(&json!("rgb(30 64 175 / 0%)"))), None);
        assert!(colour(Some(&json!("rgb(30, 64, 175)"))).is_some());
        assert!(colour(Some(&json!("rgba(30, 64, 175, 0.5)"))).is_some());
    }

    #[test]
    fn a_box_shadow_list_becomes_shadow_effects() {
        let s = shadows(Some(&json!("rgba(0, 0, 0, 0.1) 0px 4px 6px -1px, rgba(0, 0, 0, 0.06) 0px 2px 4px 0px inset")));
        assert_eq!(s.len(), 2);
        assert_eq!(s[0]["type"], "dropShadow");
        assert_eq!(s[1]["type"], "innerShadow");
        assert_eq!(s[0]["offset"], json!([0.0, 4.0]));
        assert!(shadows(Some(&json!("none"))).is_empty());
    }

    #[test]
    fn text_takes_the_first_family_the_server_has() {
        let have: HashSet<String> = ["inter".to_string()].into();
        assert_eq!(family("\"Brand Sans\", Inter, sans-serif", &have).as_deref(), Some("Inter"));
        assert_eq!(family("\"Brand Sans\", sans-serif", &have).as_deref(), Some("Brand Sans"));
        assert_eq!(family("system-ui, sans-serif", &have), None);
    }
}
