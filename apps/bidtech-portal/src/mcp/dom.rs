//! A web page as layers (`import_dom`): the agent runs [`SNAPSHOT_SCRIPT`] in a browser it
//! controls (Playwright, Chrome DevTools) and passes what it returns, or uploads it through a
//! `create_upload {kind: "snapshot"}` link when it is too big for an argument; the portal turns that
//! tree of boxes and computed styles into frames, text and pictures in one undo step. The server
//! has no browser of its own, so it never loads a page itself.
//!
//! The script is JavaScript the agent runs in its own browser, kept here as text: a departure
//! from AGENTS.md rule 11 like the Playwright tests (docs/bidtech/progres.md).

use std::collections::HashMap;
use std::time::Duration;

use figcraft_engine::doc::color::Color;
use serde_json::{Map, Value, json};

use super::{Worker, annotations, op_id_schema};

/// The most elements an import makes layers of.
const MAX_NODES: usize = 5000;
/// The most pictures an import fetches.
const MAX_IMAGES: usize = 50;
/// How long fetching an import's pictures may take in all.
const IMAGE_TIME: Duration = Duration::from_secs(90);
/// The largest snapshot taken, in bytes of JSON.
const MAX_SNAPSHOT: usize = crate::assets::MAX_DOM_UPLOAD;
/// The largest inline SVG kept.
const MAX_INLINE_SVG: usize = 256 * 1024;
/// How deep the tree may go.
const MAX_DEPTH: usize = 200;
/// The most left-out fixed elements an answer names.
const MAX_LISTED: usize = 20;
/// The largest side of a background drawn as a picture (repeating or tiled gradients).
const MAX_RASTER: f64 = 2048.0;
/// How much wider than in the browser a text box that wraps is made: the server's font may set a
/// little wider, and the text mustn't wrap earlier than on the page.
const TEXT_ROOM: f64 = 1.03;

/// The server's font families: lower case to the name as the server has it.
type Fonts = HashMap<String, String>;

pub(super) const TOOLS: &[&str] = &["import_dom", "dom_snapshot_script"];

/// Run in the page (as an expression: it returns the snapshot as JSON text). It walks the visible
/// elements of the body: each one's box on the page, the computed styles a design keeps (every
/// colour as `rgba()`, read back from a canvas, so `lab()`, `oklch()` and `color-mix()` arrive as
/// sRGB), its stacking (`position`, `z-index`), its text runs with their own boxes, pictures and
/// inline SVG, a readable name (its label, else what it is), and the flex or grid layout of the
/// elements that have one.
pub(super) const SNAPSHOT_SCRIPT: &str = r##"(() => {
  const MAX = 5000, MAX_SVG = 256 * 1024;
  let count = 0;
  const sx = window.scrollX, sy = window.scrollY;
  const px = (v) => { const n = parseFloat(v); return Number.isFinite(n) ? n : 0; };
  // `sh`: how far a rotated ancestor's translation moves what is measured with its turn undone.
  const box = (r, sh) => ({ x: r.left + sx + (sh ? sh.x : 0), y: r.top + sy + (sh ? sh.y : 0), w: r.width, h: r.height });
  const cv = document.createElement("canvas"); cv.width = 1; cv.height = 1;
  const g = cv.getContext("2d", { willReadFrequently: true });
  const seen = new Map();
  const rgba = (c) => {
    if (!c || c === "none" || c === "transparent" || /^rgba?\([^()]*\)$/.test(c)) return c;
    if (seen.has(c)) return seen.get(c);
    let out = c;
    if (g) {
      g.fillStyle = "#010203"; g.fillStyle = c;
      if (g.fillStyle !== "#010203" || c.toLowerCase() === "#010203") {
        g.clearRect(0, 0, 1, 1); g.fillRect(0, 0, 1, 1);
        const d = g.getImageData(0, 0, 1, 1).data;
        out = d[3] === 0 ? "rgba(0, 0, 0, 0)" : "rgba(" + d[0] + ", " + d[1] + ", " + d[2] + ", " + +(d[3] / 255).toFixed(3) + ")";
      }
    }
    seen.set(c, out);
    return out;
  };
  // An rgba() colour as #rrggbb and its alpha, for SVG attributes.
  const hex = (c) => {
    const m = /rgba?\(([^()]*)\)/.exec(rgba(c) || "");
    if (!m) return null;
    const p = m[1].split(/[ ,\/]+/).filter(Boolean).map(Number);
    const h = "#" + p.slice(0, 3).map((v) => Math.max(0, Math.min(255, Math.round(v))).toString(16).padStart(2, "0")).join("");
    return [h, p.length > 3 ? p[3] : 1];
  };
  const FN = /(?:rgba?|hsla?|hwb|lab|lch|oklab|oklch|color-mix|color)\((?:[^()]|\([^()]*\))*\)/g;
  const colours = (s) => (s && s !== "none") ? s.replace(FN, (m) => m.startsWith("rgb") ? m : rgba(m)) : s;
  const NAMES = { header: "Header", nav: "Navigation", footer: "Footer", main: "Main", section: "Section", article: "Article",
    aside: "Sidebar", form: "Form", button: "Button", a: "Link", ul: "List", ol: "List", li: "Item", img: "Image", picture: "Image",
    svg: "Icon", video: "Video", input: "Input", textarea: "Text field", select: "Select", label: "Label", table: "Table",
    p: "Paragraph", body: "Page", figure: "Figure", blockquote: "Quote", dialog: "Dialog" };
  const SAYS = ["button", "a", "h1", "h2", "h3", "h4", "h5", "h6", "label", "li"];
  const nameOf = (el, tag) => {
    const label = (el.getAttribute("aria-label") || el.getAttribute("alt") || el.getAttribute("title") || "").trim();
    if (label) return label.slice(0, 60);
    const role = el.getAttribute("role");
    const base = NAMES[tag] || (/^h[1-6]$/.test(tag) ? "Heading" : role ? role[0].toUpperCase() + role.slice(1) : "Frame");
    if (SAYS.includes(tag)) {
      const t = (el.textContent || "").replace(/\s+/g, " ").trim().slice(0, 30);
      if (t) return base + " “" + t + "”";
    }
    if (el.id && /^[A-Za-z][\w-]*$/.test(el.id)) return base + " #" + el.id;
    return base;
  };
  const font = (cs) => ({
    family: cs.fontFamily, size: px(cs.fontSize), weight: parseInt(cs.fontWeight, 10) || 400, style: cs.fontStyle,
    lineHeight: cs.lineHeight, letterSpacing: cs.letterSpacing, align: cs.textAlign, transform: cs.textTransform,
    decoration: cs.textDecorationLine, color: rgba(cs.webkitTextFillColor || cs.color), whiteSpace: cs.whiteSpace,
  });
  const SIDES = ["Top", "Right", "Bottom", "Left"];
  const look = (cs) => ({
    background: rgba(cs.backgroundColor), backgroundImage: colours(cs.backgroundImage),
    backgroundClip: (cs.backgroundClip === "text" || cs.webkitBackgroundClip === "text") ? "text" : cs.backgroundClip,
    opacity: px(cs.opacity),
    radius: [cs.borderTopLeftRadius, cs.borderTopRightRadius, cs.borderBottomRightRadius, cs.borderBottomLeftRadius].map(px),
    border: { widths: SIDES.map((s) => ["none", "hidden"].includes(cs["border" + s + "Style"]) ? 0 : px(cs["border" + s + "Width"])),
      colors: SIDES.map((s) => rgba(cs["border" + s + "Color"])), styles: SIDES.map((s) => cs["border" + s + "Style"]) },
    backgroundSize: cs.backgroundSize, backgroundRepeat: cs.backgroundRepeat, backgroundPosition: cs.backgroundPosition,
    shadow: colours(cs.boxShadow), overflow: cs.overflow, objectFit: cs.objectFit, position: cs.position, zIndex: cs.zIndex,
    layout: /flex|grid/.test(cs.display) ? { display: cs.display, direction: cs.flexDirection, wrap: cs.flexWrap,
      gap: [px(cs.rowGap), px(cs.columnGap)], padding: [cs.paddingTop, cs.paddingRight, cs.paddingBottom, cs.paddingLeft].map(px),
      columns: cs.gridTemplateColumns, rows: cs.gridTemplateRows } : undefined,
  });
  // An inline SVG as the page draws it: as large as its box, and each shape's paint resolved
  // (CSS classes and currentColor don't travel with the markup); <use> of a sprite inlined.
  const svgOf = (el, r) => {
    const copy = el.cloneNode(true);
    copy.setAttribute("width", String(r.width));
    copy.setAttribute("height", String(r.height));
    if (!copy.getAttribute("viewBox") && el.viewBox && el.viewBox.baseVal && el.viewBox.baseVal.width) {
      const v = el.viewBox.baseVal; copy.setAttribute("viewBox", [v.x, v.y, v.width, v.height].join(" "));
    }
    const from = [el, ...el.querySelectorAll("*")], to = [copy, ...copy.querySelectorAll("*")];
    from.forEach((s, i) => {
      const d = to[i];
      if (!d || !(s instanceof SVGElement)) return;
      const c = getComputedStyle(s);
      for (const [prop, attr] of [["fill", "fill"], ["stroke", "stroke"]]) {
        const v = c[prop];
        if (!v) continue;
        if (v === "none" || v.startsWith("url(")) { d.setAttribute(attr, v); continue; }
        const h = hex(v);
        if (h) { d.setAttribute(attr, h[0]); if (h[1] < 1) d.setAttribute(attr + "-opacity", String(h[1])); }
      }
      if (c.strokeWidth) d.setAttribute("stroke-width", String(px(c.strokeWidth)));
    });
    for (const u of [...copy.querySelectorAll("use")]) {
      const ref = (u.getAttribute("href") || u.getAttribute("xlink:href") || "").trim();
      const target = ref.startsWith("#") ? document.getElementById(ref.slice(1)) : null;
      if (!target) continue;
      const gEl = document.createElementNS("http://www.w3.org/2000/svg", "g");
      for (const k of target.childNodes) gEl.appendChild(k.cloneNode(true));
      u.replaceWith(gEl);
    }
    return copy.outerHTML;
  };
  // A picture's address: a lazy one not loaded yet keeps it in data-src or srcset.
  const imgOf = (el) => {
    let src = el.currentSrc || el.src || "";
    const unloaded = !el.complete || el.naturalWidth <= 2;
    if (unloaded || !src || src.startsWith("data:")) {
      const set = (el.getAttribute("data-srcset") || el.getAttribute("srcset") || "").split(",")[0].trim().split(/\s+/)[0];
      const alt = el.getAttribute("data-src") || el.getAttribute("data-lazy-src") || el.getAttribute("data-original") || set;
      if (alt) { try { src = new URL(alt, location.href).href; } catch (e) {} }
    }
    return { src, unloaded };
  };
  const textOf = (node, cs, clip, sh) => {
    const raw = node.textContent || "";
    const text = cs.whiteSpace.startsWith("pre") ? raw : raw.replace(/\s+/g, " ").trim();
    if (!text) return null;
    const range = document.createRange();
    range.selectNodeContents(node);
    const r = range.getBoundingClientRect();
    if (r.width === 0 || r.height === 0) return null;
    count++;
    const style = font(cs);
    if (clip) { style.gradient = clip.image; style.gradientBox = clip.box; }
    return { tag: "#text", text, box: box(r, sh), style };
  };
  const walk = (el, clip, sh) => {
    if (count >= MAX) return null;
    const cs = getComputedStyle(el);
    if (cs.display === "none" || cs.visibility === "hidden" || px(cs.opacity) === 0) return null;
    // A turned element is measured with its turn undone (so it and what is inside keep their own
    // size and place), and the turn is kept to put back.
    let turn = 0, undo = null;
    if (cs.transform && cs.transform !== "none" && typeof DOMMatrixReadOnly === "function") {
      const m = new DOMMatrixReadOnly(cs.transform);
      const a = Math.atan2(m.b, m.a) * 180 / Math.PI;
      if (Math.abs(a) > 0.5) {
        turn = a;
        undo = el.style.getPropertyValue("transform");
        el.style.setProperty("transform", "none");
        sh = { x: (sh ? sh.x : 0) + m.e, y: (sh ? sh.y : 0) + m.f };
      }
    }
    const done = (n) => { if (undo !== null) { if (undo) el.style.setProperty("transform", undo); else el.style.removeProperty("transform"); } return n; };
    const r = el.getBoundingClientRect();
    const tag = el.tagName.toLowerCase();
    count++;
    const style = look(cs);
    if (style.backgroundClip === "text" && style.backgroundImage && style.backgroundImage !== "none") clip = { image: style.backgroundImage, box: box(r, sh) };
    const node = { tag, name: nameOf(el, tag), box: box(r, sh), style, children: [] };
    if (turn) node.rotate = turn;
    if (tag === "img") { const i = imgOf(el); node.img = i.src; if (i.unloaded) node.lazy = true; return done(node); }
    if (tag === "svg") { const s = svgOf(el, r); if (s.length <= MAX_SVG) node.svg = s; return done(node); }
    if (tag === "iframe" || tag === "embed" || tag === "object" || tag === "video" || tag === "canvas") {
      let host = "";
      try { host = new URL(el.src || el.data || "", location.href).hostname; } catch (e) {}
      node.embed = { kind: tag, host };
      return done(node);
    }
    if (tag === "input" || tag === "textarea" || tag === "select") {
      const value = tag === "select" ? (el.selectedOptions[0] || {}).text : el.value || el.placeholder;
      if (value && el.type !== "password" && el.type !== "hidden") {
        const pl = px(cs.paddingLeft) + px(cs.borderLeftWidth), pt = px(cs.paddingTop) + px(cs.borderTopWidth);
        const b = box(r, sh);
        node.children.push({ tag: "#text", text: String(value), box: { x: b.x + pl, y: b.y + pt, w: Math.max(1, r.width - 2 * pl), h: Math.max(1, r.height - 2 * pt) },
          style: Object.assign(font(cs), el.value ? {} : { color: rgba(getComputedStyle(el, "::placeholder").color) }) });
      }
      return done(node);
    }
    for (const c of el.childNodes) {
      if (count >= MAX) break;
      if (c.nodeType === Node.TEXT_NODE) { const t = textOf(c, cs, clip, sh); if (t) node.children.push(t); }
      else if (c.nodeType === Node.ELEMENT_NODE && !["script", "style", "noscript", "template", "head"].includes(c.tagName.toLowerCase())) {
        const k = walk(c, clip, sh); if (k) node.children.push(k);
      }
    }
    if ((r.width === 0 || r.height === 0) && node.children.length === 0) { count--; return done(null); }
    return done(node);
  };
  const root = walk(document.body, null, null);
  return JSON.stringify({ version: 3, url: location.href, title: document.title, viewport: { width: innerWidth, height: innerHeight },
    page: { width: document.documentElement.scrollWidth, height: document.documentElement.scrollHeight }, truncated: count >= MAX, root });
})()"##;

pub(super) fn tools() -> Vec<Value> {
    vec![
        json!({
            "name": "dom_snapshot_script",
            "title": "Get the page snapshot script",
            "description": "The JavaScript to run in a web page (in a browser you control: Playwright page.evaluate, Chrome DevTools) to take the snapshot import_dom turns into layers. It returns JSON text: pass it to import_dom as `snapshot`, or upload it (create_upload {kind: \"snapshot\"}) when it is large. Set the browser's width first: a 390 px wide page makes a mobile frame, 1440 px a desktop one. The server can't load pages itself.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false},
            "annotations": annotations("Get the page snapshot script", true, true),
        }),
        json!({
            "name": "import_dom",
            "title": "Import a web page",
            "description": "Turn a web page snapshot (from dom_snapshot_script) into layers of the open file, in one undo step: a frame per element with a background (colours and linear or radial gradients), border (each side its own width), shadow or clipping, stacked as the page stacks them (z-index), with the page's structure: a flex element becomes auto layout and a grid element a grid (columns, gaps, padding, each item's cell) wherever that puts every layer where the page has it, the rest keep their positions; text with its font, size, weight, colour or gradient, line height and alignment, and pictures (fetched from their public https address; inline SVG as vectors). Layers are named by what they are (Header, Button “Sign up”). At most 5000 elements, 50 pictures and a 30 MB snapshot (an upload may be gzip: `gzip -c snapshot.json`, then `curl -T snapshot.json.gz <url>`). Import the same page at another width for another frame (mobile, desktop). Returns the new frame's id, and what was left out.",
            "inputSchema": {"type": "object", "properties": {
                "snapshot": {"description": "what the script returned (JSON text, or the object)"},
                "upload": {"type": "string", "description": "instead of `snapshot`: the id an upload through a create_upload {kind: \"snapshot\"} link answered with"},
                "parent": {"type": "integer", "description": "the frame to put it in (default the page)"},
                "x": {"type": "number"}, "y": {"type": "number"},
                "scale": {"type": "number", "description": "e.g. 0.5 for half size (default 1)"},
                "name": {"type": "string"},
                "images": {"type": "boolean", "description": "fetch pictures (default true); false leaves grey boxes"},
                "range": {"type": "object", "properties": {"y0": {"type": "number"}, "y1": {"type": "number"}}, "description": "only this band of the page, in page pixels from its top (e.g. {y0: 0, y1: 900} for the first screen); the frame is that tall"},
                "skipOffscreen": {"type": "boolean", "description": "leave out elements wholly outside the page's width, such as closed side menus (default true)"},
                "fixed": {"type": "string", "enum": ["auto", "keep", "skip"], "description": "elements fixed to the window (position: fixed): auto (default) keeps bars at least half the window wide and leaves out small floating ones such as chat buttons, naming them; keep or skip all"},
                "opId": op_id_schema(),
            }, "additionalProperties": false},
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

/// A colour the engine reads: CSS it parses as it is; `lab()` and `oklab()` (which older
/// snapshots, taken without the canvas step, may hold) through their polar forms. None: unknown
/// (`color-mix()` and the like).
fn engine_colour(s: &str) -> Option<String> {
    if let Some(c) = Color::parse_css(s) {
        return Some(c.to_css_hex());
    }
    let t = s.trim().to_ascii_lowercase();
    let (inner, ok, l_scale, ab_scale) = match (t.strip_prefix("oklab("), t.strip_prefix("lab(")) {
        (Some(i), _) => (i, true, 1.0, 0.4),
        (None, Some(i)) => (i, false, 100.0, 125.0),
        (None, None) => return None,
    };
    let inner = inner.strip_suffix(')')?;
    let (channels, alpha) = match inner.split_once('/') {
        Some((c, a)) => (c, Some(a.trim())),
        None => (inner, None),
    };
    let part = |p: &str, of: f64| -> Option<f64> {
        if p == "none" {
            return Some(0.0);
        }
        match p.strip_suffix('%') {
            Some(v) => v.parse::<f64>().ok().map(|v| v / 100.0 * of),
            None => p.parse().ok(),
        }
    };
    let v: Vec<&str> = channels.split_whitespace().collect();
    if v.len() != 3 {
        return None;
    }
    let (l, a, b) = (part(v[0], l_scale)?, part(v[1], ab_scale)?, part(v[2], ab_scale)?);
    let (c, h) = (a.hypot(b), b.atan2(a).to_degrees().rem_euclid(360.0));
    let alpha = alpha.map(|a| format!(" / {a}")).unwrap_or_default();
    let polar = if ok { format!("oklch({l} {c} {h}{alpha})") } else { format!("lch({l} {c} {h}{alpha})") };
    Color::parse_css(&polar).map(|c| c.to_css_hex())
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

/// The colour a stop or shadow starts or ends with (a function such as `rgba(…)`, a hex or a
/// name), and the rest of it.
fn split_colour(s: &str) -> (Option<&str>, String) {
    let s = s.trim();
    // A function anywhere in it (Chrome puts a shadow's colour first, others last).
    if let Some(open) = s.find('(') {
        let start = s[..open].rfind(char::is_whitespace).map_or(0, |i| i + 1);
        let mut depth = 0;
        for (i, c) in s[open..].char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        let end = open + i + 1;
                        return (Some(&s[start..end]), format!("{} {}", &s[..start], &s[end..]));
                    }
                }
                _ => {}
            }
        }
        return (None, s.to_string());
    }
    let words: Vec<&str> = s.split_whitespace().collect();
    match words.iter().position(|w| Color::parse_css(w).is_some()) {
        Some(i) => (Some(words[i]), words.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, w)| *w).collect::<Vec<_>>().join(" ")),
        None => (None, s.to_string()),
    }
}

/// A box on the page: x, y, width, height.
type Rect = (f64, f64, f64, f64);

fn rect_of(b: Option<&Map<String, Value>>) -> Option<Rect> {
    let b = b?;
    Some((num(b.get("x")), num(b.get("y")), num(b.get("w")), num(b.get("h"))))
}

/// A CSS gradient painted over `area` (page pixels): its stops (CSS colour text) and its handles
/// in page pixels.
#[derive(Debug, Clone, PartialEq)]
struct Gradient {
    kind: &'static str,
    /// A repeating gradient: the stops repeat along the line (drawn as a picture).
    repeating: bool,
    stops: Vec<(f64, String)>,
    from: (f64, f64),
    to: (f64, f64),
    width: (f64, f64),
}

impl Gradient {
    /// As a paint for a layer whose box is `on`: handles as fractions of it.
    fn paint(&self, on: Rect) -> Value {
        let (x, y, w, h) = on;
        let f = |p: (f64, f64)| json!([(p.0 - x) / w.max(1e-6), (p.1 - y) / h.max(1e-6)]);
        json!({
            "type": self.kind,
            "stops": self.stops.iter().map(|(p, c)| json!({"position": p, "color": c})).collect::<Vec<_>>(),
            "from": f(self.from), "to": f(self.to), "width": f(self.width),
        })
    }
}

/// A computed `background-size` (`40px 40px`, `50% auto`, `auto`, `cover`) as a tile of a box
/// `w` × `h`.
fn tile_size(css: &str, w: f64, h: f64) -> (f64, f64) {
    let parts: Vec<&str> = css.split_whitespace().collect();
    let one = |v: Option<&&str>, of: f64| -> Option<f64> {
        let v = v?;
        v.strip_suffix("px")
            .and_then(|n| n.parse::<f64>().ok())
            .or_else(|| v.strip_suffix('%').and_then(|n| n.parse::<f64>().ok()).map(|p| p / 100.0 * of))
            .filter(|n| *n >= 1.0)
    };
    match parts.as_slice() {
        ["cover" | "contain"] | [] => (w, h),
        _ => (one(parts.first(), w).unwrap_or(w), one(parts.get(1), h).unwrap_or(h)),
    }
}

/// `#RRGGBB[AA]` as RGBA from 0 to 1.
fn rgba_of_hex(c: &str) -> [f32; 4] {
    let byte = |i: usize| c.get(i..i + 2).and_then(|b| u8::from_str_radix(b, 16).ok()).map_or(0.0, |b| f32::from(b) / 255.0);
    [byte(1), byte(3), byte(5), if c.len() >= 9 { byte(7) } else { 1.0 }]
}

/// Gradient layers (the first on top), each over its tile and repeated across or not, drawn into
/// a PNG `w` × `h` pixels (`scale` pixels to a CSS pixel; at most [`MAX_RASTER`] a side, the
/// layer stretches it back).
fn raster(layers: &[(Gradient, (f64, f64), bool)], w: f64, h: f64, scale: f64) -> Option<Vec<u8>> {
    let shrink = (MAX_RASTER / w.max(h)).min(1.0);
    let (pw, ph) = ((w * shrink).round().max(1.0) as u32, (h * shrink).round().max(1.0) as u32);
    let per_css = scale * shrink;
    let stops: Vec<Vec<(f64, [f32; 4])>> = layers.iter().map(|(g, _, _)| g.stops.iter().map(|(p, c)| (*p, rgba_of_hex(c))).collect()).collect();
    let sample = |s: &[(f64, [f32; 4])], t: f64| -> [f32; 4] {
        let (first, last) = (s.first().map_or(0.0, |x| x.0), s.last().map_or(1.0, |x| x.0));
        if s.is_empty() {
            return [0.0; 4];
        }
        if t <= first {
            return s[0].1;
        }
        if t >= last {
            return s[s.len() - 1].1;
        }
        let k = s.windows(2).position(|p| t >= p[0].0 && t <= p[1].0).unwrap_or(0);
        let (a, b) = (s[k], s[k + 1]);
        let f = if b.0 > a.0 { ((t - a.0) / (b.0 - a.0)) as f32 } else { 1.0 };
        [0, 1, 2, 3].map(|i| a.1[i] + (b.1[i] - a.1[i]) * f)
    };
    let mut img = image::RgbaImage::new(pw, ph);
    for (px, py, out) in img.enumerate_pixels_mut() {
        let (x, y) = ((f64::from(px) + 0.5) / per_css, (f64::from(py) + 0.5) / per_css);
        let mut acc = [0.0f32; 4];
        for ((g, tile, repeat), s) in layers.iter().zip(&stops).rev() {
            if !repeat && (x >= tile.0 || y >= tile.1) {
                continue;
            }
            let (lx, ly) = (x.rem_euclid(tile.0.max(1.0)), y.rem_euclid(tile.1.max(1.0)));
            let mut t = if g.kind == "linearGradient" {
                let (dx, dy) = (g.to.0 - g.from.0, g.to.1 - g.from.1);
                let len2 = dx * dx + dy * dy;
                if len2 > 0.0 { ((lx - g.from.0) * dx + (ly - g.from.1) * dy) / len2 } else { 0.0 }
            } else {
                let rx = (g.width.0 - g.from.0).hypot(g.width.1 - g.from.1).max(1e-6);
                let ry = (g.to.0 - g.from.0).hypot(g.to.1 - g.from.1).max(1e-6);
                ((lx - g.from.0) / rx).hypot((ly - g.from.1) / ry)
            };
            if g.repeating
                && let (Some(a), Some(b)) = (s.first(), s.last())
                && b.0 - a.0 > 1e-6
            {
                t = a.0 + (t - a.0).rem_euclid(b.0 - a.0);
            }
            let c = sample(s, t);
            // Over what is under it.
            let a = c[3] + acc[3] * (1.0 - c[3]);
            if a > 0.0 {
                for i in 0..3 {
                    acc[i] = (c[i] * c[3] + acc[i] * acc[3] * (1.0 - c[3])) / a;
                }
            }
            acc[3] = a;
        }
        *out = image::Rgba(acc.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8));
    }
    let mut bytes = std::io::Cursor::new(Vec::new());
    img.write_to(&mut bytes, image::ImageFormat::Png).ok()?;
    Some(bytes.into_inner())
}

/// Where a position keyword or percentage puts a point along a side `len` long.
fn place_along(word: &str, len: f64) -> Option<f64> {
    match word {
        "left" | "top" => Some(0.0),
        "center" => Some(len / 2.0),
        "right" | "bottom" => Some(len),
        w => w
            .strip_suffix('%')
            .and_then(|p| p.parse::<f64>().ok())
            .map(|p| p / 100.0 * len)
            .or_else(|| w.strip_suffix("px").and_then(|p| p.parse().ok())),
    }
}

/// An angle (`45deg`, `0.25turn`, `1rad`, `100grad`) in degrees.
fn angle(s: &str) -> Option<f64> {
    let s = s.trim();
    let n = |suffix: &str| s.strip_suffix(suffix).and_then(|v| v.trim().parse::<f64>().ok());
    n("deg").or_else(|| n("grad").map(|g| g * 0.9)).or_else(|| n("rad").map(f64::to_degrees)).or_else(|| n("turn").map(|t| t * 360.0))
}

/// One computed `linear-gradient(…)` or `radial-gradient(…)` (or a repeating one) over `area`,
/// its colours read by `colour_of`. None: another kind (conic) or one it can't read.
fn gradient(css: &str, area: Rect, colour_of: &mut dyn FnMut(&str) -> Option<String>) -> Option<Gradient> {
    let css = css.trim();
    let (repeating, css) = match css.strip_prefix("repeating-") {
        Some(rest) => (true, rest),
        None => (false, css),
    };
    let (kind, inner) = match (css.strip_prefix("linear-gradient("), css.strip_prefix("radial-gradient(")) {
        (Some(i), _) => ("linearGradient", i),
        (None, Some(i)) => ("radialGradient", i),
        (None, None) => return None,
    };
    let args = top_level(inner.strip_suffix(')')?);
    let (x, y, w, h) = area;
    let (w, h) = (w.max(1.0), h.max(1.0));
    let first = args.first()?.to_ascii_lowercase();
    let starts_with_colour = split_colour(&first).0.is_some_and(|c| colour_of(c).is_some() || c == "transparent");
    let stops_from = usize::from(!starts_with_colour);
    // The gradient line, in pixels from the area's top left, and its length.
    let (from, to, width, len) = if kind == "linearGradient" {
        let (dx, dy) = if starts_with_colour {
            (0.0, 1.0)
        } else if let Some(sides) = first.strip_prefix("to ") {
            let words: Vec<&str> = sides.split_whitespace().collect();
            let sx = if words.contains(&"left") {
                -1.0
            } else if words.contains(&"right") {
                1.0
            } else {
                0.0
            };
            let sy = if words.contains(&"top") {
                -1.0
            } else if words.contains(&"bottom") {
                1.0
            } else {
                0.0
            };
            // A corner: square to the diagonal through the other two corners (CSS's "magic corners").
            let (dx, dy) = if sx != 0.0 && sy != 0.0 { (sx * h, sy * w) } else { (sx, sy) };
            let n = dx.hypot(dy).max(1e-9);
            (dx / n, dy / n)
        } else {
            let a = angle(&first)?.to_radians();
            (a.sin(), -a.cos())
        };
        let len = (w * dx).abs() + (h * dy).abs();
        let (cx, cy) = (w / 2.0, h / 2.0);
        let from = (cx - dx * len / 2.0, cy - dy * len / 2.0);
        let to = (cx + dx * len / 2.0, cy + dy * len / 2.0);
        // The width handle square to the line, so the bands stay square to it on a wide box.
        (from, to, (from.0 - (to.1 - from.1), from.1 + (to.0 - from.0)), len)
    } else {
        let (mut cx, mut cy) = (w / 2.0, h / 2.0);
        if !starts_with_colour && let Some((_, at)) = first.split_once("at ") {
            let words: Vec<&str> = at.split_whitespace().collect();
            let (mut px, mut py) = (None, None);
            for word in &words {
                match *word {
                    "left" | "right" => px = place_along(word, w),
                    "top" | "bottom" => py = place_along(word, h),
                    _ if px.is_none() => px = place_along(word, w),
                    _ => py = place_along(word, h),
                }
            }
            cx = px.unwrap_or(cx);
            cy = py.unwrap_or(cy);
        }
        let (far_x, far_y) = (cx.max(w - cx), cy.max(h - cy));
        let (rx, ry) = if first.contains("circle") {
            let r = far_x.hypot(far_y);
            (r, r)
        } else {
            (far_x * std::f64::consts::SQRT_2, far_y * std::f64::consts::SQRT_2)
        };
        ((cx, cy), (cx, cy + ry), (cx + rx, cy), ry)
    };
    // The stops: a colour and up to two positions; positions left out are spread evenly.
    let mut stops: Vec<(Option<f64>, String)> = Vec::new();
    for arg in args.iter().skip(stops_from) {
        let (c, rest) = split_colour(arg);
        let Some(c) = c else { continue };
        let c = if c.eq_ignore_ascii_case("transparent") { "#00000000".to_string() } else { colour_of(c)? };
        let positions: Vec<f64> = rest
            .split_whitespace()
            .filter_map(|p| match p.strip_suffix('%') {
                Some(v) => v.parse::<f64>().ok().map(|v| v / 100.0),
                None => p.strip_suffix("px").and_then(|v| v.parse::<f64>().ok()).map(|v| v / len.max(1e-6)),
            })
            .collect();
        match positions.as_slice() {
            [] => stops.push((None, c)),
            [p] => stops.push((Some(*p), c)),
            [p, q, ..] => {
                stops.push((Some(*p), c.clone()));
                stops.push((Some(*q), c));
            }
        }
    }
    if stops.len() < 2 {
        return None;
    }
    let n = stops.len();
    if stops[0].0.is_none() {
        stops[0].0 = Some(0.0);
    }
    if stops[n - 1].0.is_none() {
        stops[n - 1].0 = Some(1.0);
    }
    let mut out: Vec<(f64, String)> = Vec::with_capacity(n);
    let mut i = 0;
    while i < n {
        if let Some(p) = stops[i].0 {
            let p = out.last().map_or(p, |(prev, _)| p.max(*prev));
            out.push((p, stops[i].1.clone()));
            i += 1;
            continue;
        }
        // A run of stops without positions, between two that have them.
        let before = out.last().map_or(0.0, |(p, _)| *p);
        let end = (i..n).find(|&j| stops[j].0.is_some()).unwrap_or(n - 1);
        let after = stops[end].0.unwrap_or(1.0).max(before);
        let gaps = (end - i + 1) as f64;
        for (k, s) in stops.iter().enumerate().take(end).skip(i) {
            out.push((before + (after - before) * (k - i + 1) as f64 / gaps, s.1.clone()));
        }
        i = end;
    }
    // The engine takes stops within the line (a repeating gradient's go on past it).
    if !repeating {
        for s in &mut out {
            s.0 = s.0.clamp(0.0, 1.0);
        }
    }
    let page = |p: (f64, f64)| (x + p.0, y + p.1);
    Some(Gradient { kind, repeating, stops: clear_stops(out), from: page(from), to: page(to), width: page(width) })
}

/// Stops that are fully transparent take the colour of the stops beside them (alpha kept at 0),
/// as browsers blend: "white to transparent" fades white instead of greying through black. One
/// between two colours becomes two stops, one of each.
fn clear_stops(stops: Vec<(f64, String)>) -> Vec<(f64, String)> {
    let clear = |c: &str| c.len() == 9 && c.ends_with("00");
    let rgb = |c: &str| c.get(..7).unwrap_or(c).to_string();
    let mut out = Vec::with_capacity(stops.len() + 2);
    for (i, (p, c)) in stops.iter().enumerate() {
        if !clear(c) {
            out.push((*p, c.clone()));
            continue;
        }
        let before = stops[..i].iter().rev().find(|s| !clear(&s.1)).map(|s| rgb(&s.1));
        let after = stops[i + 1..].iter().find(|s| !clear(&s.1)).map(|s| rgb(&s.1));
        match (before, after) {
            (Some(a), Some(b)) if a != b => {
                out.push((*p, format!("{a}00")));
                out.push((*p, format!("{b}00")));
            }
            (Some(a), _) | (None, Some(a)) => out.push((*p, format!("{a}00"))),
            (None, None) => out.push((*p, c.clone())),
        }
    }
    out
}

/// Where an element stacks among its siblings: CSS paints negative z-index first, then what isn't
/// positioned, then positioned elements without a z-index, then positive z-index; DOM order within.
fn stack_key(el: &Value) -> (i32, i64) {
    let st = el.get("style");
    let positioned = st.and_then(|s| s.get("position")).and_then(Value::as_str).is_some_and(|p| p != "static");
    let z = st.and_then(|s| s.get("zIndex")).and_then(|z| z.as_i64().or_else(|| z.as_str().and_then(|s| s.parse().ok())));
    match (positioned, z) {
        (true, Some(z)) if z < 0 => (0, z),
        (true, Some(z)) if z > 0 => (3, z),
        (true, _) => (2, 0),
        _ => (1, 0),
    }
}

/// Whether an element forms its own stacking context (a positioned one with a z-index).
fn own_context(el: &Value) -> bool {
    let st = el.get("style");
    let positioned = st.and_then(|s| s.get("position")).and_then(Value::as_str).is_some_and(|p| p != "static");
    let z = st.and_then(|s| s.get("zIndex")).is_some_and(|z| z.is_i64() || z.as_str().is_some_and(|s| s.parse::<i64>().is_ok()));
    positioned && z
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
fn family(css: &str, have: &Fonts) -> Option<String> {
    let names: Vec<String> = top_level(css).into_iter().map(|f| f.trim_matches(['"', '\'']).trim().to_string()).filter(|f| !f.is_empty()).collect();
    for n in &names {
        if let Some(f) = have.get(&n.to_lowercase()).or_else(|| have.get(&humanize(n).to_lowercase())) {
            return Some(f.clone());
        }
    }
    names
        .iter()
        .filter(|n| !GENERIC.contains(&n.to_lowercase().as_str()) && !n.to_lowercase().ends_with("fallback"))
        .map(|n| humanize(n))
        .find(|n| !n.is_empty())
}

/// A family name as a person writes it, from the names sites give fonts in their CSS:
/// `plusJakartaSans`, `__Plus_Jakarta_Sans_a1b2c3` and `plus-jakarta-sans` are all
/// `Plus Jakarta Sans`; metric fallbacks (`… Fallback`) are the font they stand in for.
fn humanize(name: &str) -> String {
    let mut n = name.trim().trim_start_matches('_').to_string();
    if let Some((head, tail)) = n.rsplit_once('_')
        && tail.len() >= 5
        && tail.chars().all(|c| c.is_ascii_hexdigit())
    {
        n = head.to_string();
    }
    let mut spaced = String::new();
    let mut prev: Option<char> = None;
    for c in n.chars() {
        let c = if c == '_' || c == '-' { ' ' } else { c };
        if c.is_uppercase() && prev.is_some_and(|p| p.is_lowercase() || p.is_ascii_digit()) {
            spaced.push(' ');
        }
        spaced.push(c);
        prev = Some(c);
    }
    let words: Vec<String> = spaced
        .split_whitespace()
        .map(|w| {
            let mut cs = w.chars();
            cs.next().map(|f| f.to_uppercase().collect::<String>() + cs.as_str()).unwrap_or_default()
        })
        .collect();
    let mut out = words.join(" ");
    if out.to_lowercase().ends_with(" fallback") {
        out.truncate(out.len() - " fallback".len());
    }
    out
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

/// A picture to fetch and put on a layer the batch made, and the fills that go over it (CSS
/// background layers listed before it).
struct Picture {
    target: String,
    src: String,
    fit: &'static str,
    above: Vec<Value>,
}

/// What elements fixed to the window become.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fixed {
    Auto,
    Keep,
    Skip,
}

/// What an element becomes.
enum Role {
    /// Left out.
    Skip,
    /// Nothing of its own: what is inside it goes into its parent.
    Through,
    /// A layer.
    Layer,
}

/// What a snapshot becomes: the batch's steps, and the pictures to put on its layers after.
struct Plan<'a> {
    steps: Vec<Value>,
    pictures: Vec<Picture>,
    svgs: usize,
    scale: f64,
    fonts: &'a Fonts,
    skipped: usize,
    /// The part of the page imported (page pixels): what lies wholly outside is left out.
    region: Rect,
    fixed: Fixed,
    viewport_width: f64,
    /// Fixed elements left out, by name.
    fixed_left_out: Vec<String>,
    /// Colours and gradients the engine can't read, left out.
    bad_colours: usize,
    bad_gradients: usize,
    /// Frames given the auto layout or grid of their flex or grid element.
    layouts: usize,
}

impl Plan<'_> {
    fn new(fonts: &Fonts, scale: f64, region: Rect) -> Plan<'_> {
        Plan {
            steps: Vec::new(),
            pictures: Vec::new(),
            svgs: 0,
            scale,
            fonts,
            skipped: 0,
            region,
            fixed: Fixed::Auto,
            viewport_width: 0.0,
            fixed_left_out: Vec::new(),
            bad_colours: 0,
            bad_gradients: 0,
            layouts: 0,
        }
    }

    fn add(&mut self, command: &str, as_: &str, params: Value) -> bool {
        if self.steps.len() >= MAX_NODES {
            self.skipped += 1;
            return false;
        }
        self.steps.push(json!({"command": command, "as": as_, "params": params}));
        true
    }

    /// A colour of the snapshot as the engine reads it; None when it draws nothing, or it can't be
    /// read (counted).
    fn paint(&mut self, css: Option<&Value>) -> Option<String> {
        let s = colour(css)?;
        let out = engine_colour(&s);
        if out.is_none() {
            self.bad_colours += 1;
        }
        out
    }

    fn gradient(&mut self, css: &str, area: Rect) -> Option<Gradient> {
        let g = gradient(css, area, &mut engine_colour);
        if g.is_none() {
            self.bad_gradients += 1;
        }
        g
    }

    /// An element's backgrounds: its fills (colour and gradients, bottom first), the picture to
    /// put on it (an `<img>`, the topmost `url(…)`, or a pattern drawn as a picture) and the fills
    /// that go over that picture.
    fn backgrounds(&mut self, el: &Value, st: &Value, area: Rect) -> (Vec<Value>, Option<String>, Vec<Value>) {
        // background-clip: text paints the backgrounds in the text only (see `text`).
        let clip_text = st.get("backgroundClip").and_then(Value::as_str) == Some("text");
        let mut fills: Vec<Value> = Vec::new();
        if !clip_text && let Some(c) = self.paint(st.get("background")) {
            fills.push(json!(c));
        }
        // Background layers, the first on top: gradients become fills, the topmost url(…) the
        // picture; those above the picture go over it.
        let mut picture: Option<String> = el.get("img").and_then(Value::as_str).map(str::to_string);
        let mut above: Vec<Value> = Vec::new();
        // Repeating gradients and gradients tiled by background-size (grid and dot patterns): drawn
        // as a picture of the whole box, as the engine's gradients neither repeat nor tile.
        let image_css = st.get("backgroundImage").and_then(Value::as_str).filter(|s| *s != "none" && !clip_text);
        let pattern = image_css.filter(|i| !i.contains("url(")).and_then(|i| self.pattern(i, st, area));
        if let Some(png) = pattern {
            picture = Some(png);
        } else if let Some(image) = image_css {
            let layers = top_level(image);
            let url_at = layers.iter().position(|l| l.starts_with("url("));
            for (i, layer) in layers.iter().enumerate().rev() {
                if let Some(src) = layer.strip_prefix("url(").and_then(|s| s.strip_suffix(')')) {
                    if Some(i) == url_at && picture.is_none() {
                        picture = Some(src.trim().trim_matches(['"', '\'']).to_string());
                    }
                    continue;
                }
                let Some(g) = self.gradient(layer, area) else { continue };
                match url_at {
                    Some(u) if i < u && picture.is_some() => above.push(g.paint(area)),
                    _ => fills.push(g.paint(area)),
                }
            }
        }
        (fills, picture, above)
    }

    /// An element's border as the frame's stroke: inside, each side its own width when they
    /// differ, dashed or dotted as the page draws it.
    fn outline(&mut self, st: &Value, props: &mut Value) {
        if let Some((widths, c)) = border_of(st)
            && let Some(c) = self.paint(Some(&json!(c)))
        {
            let widest = widths.iter().copied().fold(0.0, f64::max);
            if widest > 0.0 {
                props["strokes"] = json!([c]);
                props["strokeWeight"] = json!(widest * self.scale);
                props["strokeAlign"] = json!("inside");
                if widths.iter().any(|w| *w != widest) {
                    props["strokeSides"] = json!(widths.iter().map(|w| w * self.scale).collect::<Vec<_>>());
                }
                // Dashed and dotted borders (the widest side's).
                let widest_side = widths.iter().position(|w| *w == widest).unwrap_or(0);
                let w = widest * self.scale;
                match st.pointer(&format!("/border/styles/{widest_side}")).and_then(Value::as_str) {
                    Some("dashed") => props["dashes"] = json!([w * 3.0, w * 2.0]),
                    Some("dotted") => props["dashes"] = json!([w, w]),
                    _ => {}
                }
            }
        }
    }

    /// The background `image` (gradients only) of an element as a picture (a `data:` address)
    /// when it repeats or tiles (repeating gradients, a background-size smaller than the box);
    /// None when the engine's gradient fills draw it.
    fn pattern(&mut self, image: &str, st: &Value, area: Rect) -> Option<String> {
        let layers = top_level(image);
        let sizes: Vec<&str> = st.get("backgroundSize").and_then(Value::as_str).map(top_level).unwrap_or_default();
        let repeats: Vec<&str> = st.get("backgroundRepeat").and_then(Value::as_str).map(top_level).unwrap_or_default();
        let (w, h) = (area.2.max(1.0), area.3.max(1.0));
        let mut tiled = false;
        let mut drawn = Vec::new();
        for (i, layer) in layers.iter().enumerate() {
            let size = sizes.get(i).or(sizes.last()).copied().unwrap_or("auto");
            let tile = tile_size(size, w, h);
            let repeat = !repeats.get(i).or(repeats.last()).is_some_and(|r| r.contains("no-repeat"));
            let g = gradient(layer, (0.0, 0.0, tile.0, tile.1), &mut engine_colour)?;
            tiled |= g.repeating || (repeat && (tile.0 < w - 1.0 || tile.1 < h - 1.0));
            drawn.push((g, tile, repeat));
        }
        if !tiled {
            return None;
        }
        let png = raster(&drawn, w * self.scale, h * self.scale, self.scale)?;
        use base64::Engine as _;
        Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png)))
    }

    /// A computed `box-shadow` as effects.
    fn shadows(&mut self, css: Option<&Value>) -> Vec<Value> {
        let Some(s) = css.and_then(Value::as_str).filter(|s| *s != "none") else { return Vec::new() };
        let mut out = Vec::new();
        for one in top_level(s) {
            let inset = one.contains("inset");
            let (c, rest) = split_colour(one);
            let n: Vec<f64> = rest
                .split_whitespace()
                .filter_map(|t| t.strip_suffix("px").and_then(|v| v.parse().ok()).or(if t == "0" { Some(0.0) } else { None }))
                .collect();
            if n.len() < 2 {
                continue;
            }
            let Some(c) = self.paint(Some(&json!(c.unwrap_or("rgba(0, 0, 0, 0.25)")))) else { continue };
            out.push(json!({
                "type": if inset { "innerShadow" } else { "dropShadow" },
                "color": c,
                "offset": [n[0] * self.scale, n[1] * self.scale],
                "radius": n.get(2).copied().unwrap_or(0.0) * self.scale,
                "spread": n.get(3).copied().unwrap_or(0.0) * self.scale,
            }));
        }
        out
    }

    /// Whether box `b` reaches into the part of the page imported.
    fn inside(&self, b: Rect) -> bool {
        let (rx, ry, rw, rh) = self.region;
        b.0 < rx + rw && b.0 + b.2.max(0.0) > rx && b.1 < ry + rh && b.1 + b.3.max(0.0) > ry
    }

    fn role(&mut self, el: &Value) -> Role {
        let Some(b) = rect_of(el.get("box").and_then(Value::as_object)) else { return Role::Skip };
        let text = el.get("tag").and_then(Value::as_str) == Some("#text");
        let kids = el.get("children").and_then(Value::as_array).map_or(0, Vec::len);
        if !text && el.pointer("/style/position").and_then(Value::as_str) == Some("fixed") {
            let keep = match self.fixed {
                Fixed::Keep => true,
                Fixed::Skip => false,
                Fixed::Auto => b.2 >= self.viewport_width * 0.5,
            };
            if !keep {
                if self.fixed_left_out.len() < MAX_LISTED {
                    self.fixed_left_out.push(el.get("name").and_then(Value::as_str).unwrap_or("Element").chars().take(60).collect());
                }
                return Role::Skip;
            }
        }
        if !self.inside(b) {
            return if kids == 0 || text { Role::Skip } else { Role::Through };
        }
        if text {
            return Role::Layer;
        }
        if !self.shows(el) && kids < 2 { Role::Through } else { Role::Layer }
    }

    /// Whether an element draws anything of its own.
    fn shows(&self, el: &Value) -> bool {
        let st = el.get("style").cloned().unwrap_or(json!({}));
        let clip_text = st.get("backgroundClip").and_then(Value::as_str) == Some("text");
        let fill = !clip_text && colour(st.get("background")).is_some();
        let bg = !clip_text && st.get("backgroundImage").and_then(Value::as_str).is_some_and(|s| s != "none" && !s.is_empty());
        let border = border_of(&st).is_some_and(|(w, c)| w.iter().any(|w| *w > 0.0) && colour(Some(&json!(c))).is_some());
        let shadow = st.get("shadow").and_then(Value::as_str).is_some_and(|s| s != "none" && !s.is_empty());
        let kids = el.get("children").and_then(Value::as_array).is_some_and(|k| !k.is_empty());
        let clips = st.get("overflow").and_then(Value::as_str).is_some_and(|o| o.contains("hidden") || o.contains("clip"));
        let opacity = st.get("opacity").and_then(Value::as_f64).is_some_and(|o| o < 1.0);
        fill || bg
            || border
            || shadow
            || (clips && kids)
            || el.get("img").is_some()
            || el.get("svg").is_some()
            || el.get("embed").is_some()
            || el.get("rotate").is_some()
            || opacity
    }

    /// The layers `kids` become under one parent, in the order they stack: elements that draw
    /// nothing of their own hand theirs up, keeping their place in the stack.
    /// `inherited`: the place in the stack of the element they were handed up from, and whether
    /// it holds all of them (a stacking context) or only those not positioned.
    /// `keep`: these are the items of a flex or grid layout, each a layer of its own even when it
    /// draws nothing (the layout places it, and what is inside it).
    fn collect<'v>(
        &mut self,
        kids: &'v [Value],
        inherited: Option<((i32, i64), bool)>,
        depth: usize,
        keep: bool,
        out: &mut Vec<((i32, i64), &'v Value)>,
    ) {
        if depth > MAX_DEPTH {
            self.skipped += 1;
            return;
        }
        for k in kids {
            let own = stack_key(k);
            let key = match inherited {
                Some((up, true)) => up,
                Some((up, false)) if own == (1, 0) => up,
                _ => own,
            };
            match self.role(k) {
                Role::Skip => {}
                Role::Layer => out.push((key, k)),
                Role::Through if keep => out.push((key, k)),
                Role::Through => {
                    let grand = k.get("children").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
                    // A stacking context keeps all of its own together; a positioned element its
                    // unpositioned ones.
                    let pass = match inherited {
                        Some((_, true)) => inherited,
                        _ if own_context(k) => Some((key, true)),
                        _ if own != (1, 0) => Some((key, false)),
                        _ => inherited,
                    };
                    self.collect(grand, pass, depth + 1, false, out);
                }
            }
        }
    }

    /// The layers of `kids` under `parent` (whose top left on the page is `origin`).
    fn children(&mut self, kids: &[Value], parent: &str, origin: (f64, f64), depth: usize) {
        let mut layers = Vec::new();
        self.collect(kids, None, depth, false, &mut layers);
        layers.sort_by_key(|(key, _)| *key);
        for (_, el) in layers {
            self.emit(el, parent, origin, depth, None);
        }
    }

    /// One layer: text or an element, with `extra` props (its place in its parent's layout).
    fn emit(&mut self, el: &Value, parent: &str, origin: (f64, f64), depth: usize, extra: Option<&Value>) {
        if el.get("tag").and_then(Value::as_str) == Some("#text") {
            self.text(el, parent, origin, extra);
        } else {
            self.element(el, parent, origin, depth + 1, extra);
        }
    }

    /// Position `b` (page coordinates) inside a parent whose top left is `origin`.
    fn place(&self, p: &mut Value, b: &Map<String, Value>, origin: (f64, f64)) {
        p["x"] = json!((num(b.get("x")) - origin.0) * self.scale);
        p["y"] = json!((num(b.get("y")) - origin.1) * self.scale);
        p["width"] = json!((num(b.get("w")) * self.scale).max(1.0));
        p["height"] = json!((num(b.get("h")) * self.scale).max(1.0));
    }

    fn text(&mut self, el: &Value, parent: &str, origin: (f64, f64), extra: Option<&Value>) {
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
        // Text clipped to its element's gradient (background-clip: text with a transparent fill):
        // the gradient is its fill, laid over the element as the page lays it.
        let own = rect_of(Some(b)).unwrap_or_default();
        let gradient_fill = match (colour(st.get("color")), st.get("gradient").and_then(Value::as_str)) {
            (None, Some(image)) => {
                let area = rect_of(st.get("gradientBox").and_then(Value::as_object)).unwrap_or(own);
                top_level(image).into_iter().find_map(|layer| self.gradient(layer, area)).map(|g| g.paint(own))
            }
            _ => None,
        };
        props["fills"] = match gradient_fill {
            Some(g) => json!([g]),
            None => self.paint(st.get("color")).map_or(json!([]), |c| json!([c])),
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
            } else if let Some(w) = o.get("width").and_then(Value::as_f64) {
                o.insert("width".into(), json!(w * TEXT_ROOM + 1.0));
            }
        }
        merge(&mut p, extra);
        let id = format!("n{}", self.steps.len());
        self.add("node.create", &id, p);
    }

    /// Element `el` as a layer under `parent` (its top left on the page is `origin`), and what is
    /// inside it.
    fn element(&mut self, el: &Value, parent: &str, origin: (f64, f64), depth: usize, extra: Option<&Value>) {
        if depth > MAX_DEPTH {
            self.skipped += 1;
            return;
        }
        let Some(b) = el.get("box").and_then(Value::as_object) else { return };
        let area = rect_of(Some(b)).unwrap_or_default();
        let st = el.get("style").cloned().unwrap_or(json!({}));
        let name = el.get("name").and_then(Value::as_str).unwrap_or("Frame").chars().take(60).collect::<String>();
        let kids = el.get("children").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        let (fills, picture, above) = self.backgrounds(el, &st, area);
        let effects = self.shadows(st.get("shadow"));
        let clips = st.get("overflow").and_then(Value::as_str).is_some_and(|o| o.contains("hidden") || o.contains("clip"));
        let svg = el.get("svg").and_then(Value::as_str).filter(|s| s.len() <= MAX_INLINE_SVG);
        let opacity = st.get("opacity").and_then(Value::as_f64).filter(|o| *o < 1.0);
        let id = format!("n{}", self.steps.len());
        let mut props = json!({"fills": fills, "clip": clips});
        let radius: Vec<f64> =
            st.get("radius").and_then(Value::as_array).map(|r| r.iter().map(|v| num(Some(v)) * self.scale).collect()).unwrap_or_default();
        if radius.iter().any(|r| *r > 0.0) {
            props["cornerRadius"] = if radius.windows(2).all(|w| w[0] == w[1]) { json!(radius[0]) } else { json!(radius) };
        }
        self.outline(&st, &mut props);
        // A turned element: its own size, turned about its centre as the page turns it (the
        // engine turns counter-clockwise, CSS clockwise).
        if let Some(turn) = el.get("rotate").and_then(Value::as_f64).filter(|t| t.abs() > 0.01) {
            props["rotation"] = json!(-turn);
        }
        // Something the import can't bring (a map, a video): a labelled placeholder.
        let embed = el.get("embed").map(|e| {
            let kind = e.get("kind").and_then(Value::as_str).unwrap_or("embed").to_string();
            let host = e.get("host").and_then(Value::as_str).unwrap_or("").to_string();
            (kind, host)
        });
        if embed.is_some() && props["fills"].as_array().is_none_or(Vec::is_empty) {
            props["fills"] = json!(["#E5E7EB"]);
        }
        if !effects.is_empty() {
            props["effects"] = json!(effects);
        }
        if let Some(o) = opacity {
            props["opacity"] = json!(o);
        }
        // What is inside, and the flex or grid layout that places it as the page does (none when
        // auto layout wouldn't put every layer where the page has it: they keep their positions).
        let flowing =
            svg.is_none() && st.pointer("/layout/display").and_then(Value::as_str).is_some_and(|d| d.contains("flex") || d.contains("grid"));
        let mut layers = Vec::new();
        if svg.is_none() {
            self.collect(kids, None, depth, flowing, &mut layers);
        }
        let flow = if flowing {
            let items: Vec<&Value> = layers.iter().map(|(_, l)| *l).collect();
            flow_of(&st, area, &items, self.scale)
        } else {
            None
        };
        if let (Some(f), Some(o)) = (&flow, props.as_object_mut()) {
            for (k, v) in f.props.as_object().into_iter().flatten() {
                o.insert(k.clone(), v.clone());
            }
            self.layouts += 1;
        }
        let name = match &embed {
            Some((kind, host)) if !host.is_empty() => format!("Embedded {kind}: {host}"),
            Some((kind, _)) => format!("Embedded {kind}"),
            None => name,
        };
        let mut p = json!({"type": "frame", "name": name, "parent": {"$ref": parent}, "props": props});
        self.place(&mut p, b, origin);
        merge(&mut p, extra);
        if !self.add("node.create", &id, p) {
            return;
        }
        if let Some((kind, host)) = &embed {
            let label =
                if host.is_empty() { format!("Embedded {kind} (not imported)") } else { format!("Embedded {kind} from {host} (not imported)") };
            let text = json!({"type": "text", "text": label, "name": "Placeholder", "parent": {"$ref": &id}, "x": 16, "y": 16,
                "props": {"fontSize": 14.0 * self.scale, "fills": ["#6B7280"], "textAutoResize": "widthAndHeight"}});
            self.add("node.create", &format!("{id}label"), text);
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
            self.pictures.push(Picture { target: id.clone(), src, fit, above });
        }
        let here = (area.0, area.1);
        match flow {
            Some(f) => {
                for i in f.order {
                    if let Some((_, el)) = layers.get(i) {
                        self.emit(el, &id, here, depth, f.each.get(i));
                    }
                }
            }
            None => {
                layers.sort_by_key(|(key, _)| *key);
                for (_, el) in layers {
                    self.emit(el, &id, here, depth, None);
                }
            }
        }
    }
}

/// Put `extra` props on a `node.create`'s props.
fn merge(p: &mut Value, extra: Option<&Value>) {
    let Some(extra) = extra.and_then(Value::as_object) else { return };
    if let Some(props) = p.get_mut("props").and_then(Value::as_object_mut) {
        for (k, v) in extra {
            props.insert(k.clone(), v.clone());
        }
    }
}

/// How far apart (page pixels) two edges may be and still count as lined up.
const LINE_UP: f64 = 1.5;

/// The auto layout a flex or grid element gives the layers inside it.
#[derive(Debug)]
struct Flow {
    /// The frame's layout props.
    props: Value,
    /// The layers in the order the layout takes them (indices into the list it was made from):
    /// the flow in the order the page shows it, then those placed on their own.
    order: Vec<usize>,
    /// The props each layer takes in it (its cell, filling across, or placed on its own).
    each: Vec<Value>,
}

/// Placed on its own, outside its parent's flow.
fn on_its_own(el: &Value) -> bool {
    matches!(el.pointer("/style/position").and_then(Value::as_str), Some("absolute" | "fixed"))
}

/// A computed `grid-template-columns` / `-rows` ("240px 240px [end] 240px") in pixels; None when
/// it isn't resolved to pixels.
fn tracks(css: Option<&Value>) -> Option<Vec<f64>> {
    let s = css?.as_str()?;
    let mut out = Vec::new();
    let mut in_name = false;
    for t in s.split_whitespace() {
        if t.starts_with('[') || in_name {
            in_name = !t.ends_with(']');
            continue;
        }
        out.push(t.strip_suffix("px")?.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0)?);
    }
    (!out.is_empty()).then_some(out)
}

/// Whether the numbers are all the same, give or take [`LINE_UP`].
fn alike(v: &[f64]) -> bool {
    v.iter().all(|a| (a - v[0]).abs() <= LINE_UP)
}

/// The auto layout (flex) or grid (grid) that puts each of `items` (the layers inside an element
/// whose style is `st` and box `area`) where the page has it, read from where they are, not only
/// from the CSS: margins and other things auto layout has no word for show up as uneven gaps.
/// None when it wouldn't put them there (they keep their positions), or for a wrapping flex.
fn flow_of(st: &Value, area: Rect, items: &[&Value], scale: f64) -> Option<Flow> {
    let l = st.get("layout")?;
    let display = l.get("display").and_then(Value::as_str)?;
    let mut boxes = Vec::with_capacity(items.len());
    for el in items {
        boxes.push(rect_of(el.get("box").and_then(Value::as_object))?);
    }
    let own: Vec<usize> = (0..items.len()).filter(|&i| on_its_own(items[i])).collect();
    let flow: Vec<usize> = (0..items.len()).filter(|&i| !on_its_own(items[i])).collect();
    let mut each = vec![json!({}); items.len()];
    for &i in &own {
        each[i] = json!({"absolute": true});
    }
    let (x, y, w, h) = area;
    let sc = |v: f64| v * scale;
    if display.contains("grid") {
        let (cols, rows) = (tracks(l.get("columns"))?, tracks(l.get("rows"))?);
        let gap = |i: usize| num(l.get("gap").and_then(|g| g.get(i)));
        let (row_gap, col_gap) = (gap(0), gap(1));
        let pad = |i: usize| num(l.get("padding").and_then(|p| p.get(i)));
        let border = border_of(st).map(|(b, _)| b).unwrap_or_else(|| vec![0.0; 4]);
        let (left, top) = (x + pad(3) + border[3], y + pad(0) + border[0]);
        // Each track's start and end on the page.
        let lines = |start: f64, sizes: &[f64], gap: f64| -> Vec<(f64, f64)> {
            let mut at = start;
            sizes
                .iter()
                .map(|s| {
                    let t = (at, at + s);
                    at += s + gap;
                    t
                })
                .collect()
        };
        let (cl, rl) = (lines(left, &cols, col_gap), lines(top, &rows, row_gap));
        // The cell an item is in, how many tracks it spans and where it sits in them.
        let cell = |lo: f64, hi: f64, ts: &[(f64, f64)]| -> Option<(usize, usize, &'static str)> {
            let first = ts.iter().rposition(|t| t.0 <= lo + LINE_UP)?;
            let last = ts.iter().position(|t| t.1 >= hi - LINE_UP).filter(|l| *l >= first)?;
            let (s, e) = (ts[first].0, ts[last].1);
            let align = if (lo - s).abs() <= LINE_UP {
                "min"
            } else if (e - hi).abs() <= LINE_UP {
                "max"
            } else if ((lo - s) - (e - hi)).abs() <= LINE_UP {
                "center"
            } else {
                return None;
            };
            Some((first, last - first + 1, align))
        };
        for &i in &flow {
            let b = boxes[i];
            let (c, cs, ch) = cell(b.0, b.0 + b.2, &cl)?;
            let (r, rs, rv) = cell(b.1, b.1 + b.3, &rl)?;
            each[i] = json!({"gridColumn": c, "gridRow": r, "gridColumnSpan": cs, "gridRowSpan": rs, "gridAlignH": ch, "gridAlignV": rv});
        }
        // Even columns share the width (1fr, as most grids on the web); the rest keep theirs.
        // The right and bottom padding are what is left, so the tracks come out the same size.
        let used_w = cols.iter().sum::<f64>() + col_gap * (cols.len() - 1) as f64;
        let used_h = rows.iter().sum::<f64>() + row_gap * (rows.len() - 1) as f64;
        let (right, bottom) = (x + w - left - used_w, y + h - top - used_h);
        let even = alike(&cols) && right >= -LINE_UP;
        let column_tracks: Vec<Value> = cols.iter().map(|c| if even { json!("1fr") } else { json!(sc(*c)) }).collect();
        // A row as tall as its tallest item hugs it; others keep their height.
        let row_tracks: Vec<Value> = rl
            .iter()
            .map(|(a, b)| {
                let fits = flow.iter().any(|&i| (boxes[i].1 - a).abs() <= LINE_UP && (boxes[i].1 + boxes[i].3 - b).abs() <= LINE_UP);
                if fits { json!("auto") } else { json!(sc(b - a)) }
            })
            .collect();
        let props = json!({
            "layout": "grid", "gridColumns": cols.len(), "gridRows": rows.len(),
            "columnTracks": column_tracks, "rowTracks": row_tracks,
            "columnGap": sc(col_gap), "rowGap": sc(row_gap),
            "padding": [sc(top - y), sc(right.max(0.0)), sc(bottom.max(0.0)), sc(left - x)],
            "sizingH": "fixed", "sizingV": "fixed",
        });
        let order = flow.iter().chain(&own).copied().collect();
        return Some(Flow { props, order, each });
    }
    if !display.contains("flex") || l.get("wrap").and_then(Value::as_str).is_some_and(|w| w.starts_with("wrap")) {
        return None;
    }
    let vertical = l.get("direction").and_then(Value::as_str).is_some_and(|d| d.starts_with("column"));
    // Along the flow (main) and across it, for a box and for the frame.
    let main = |r: Rect| if vertical { (r.1, r.1 + r.3) } else { (r.0, r.0 + r.2) };
    let across = |r: Rect| if vertical { (r.0, r.0 + r.2) } else { (r.1, r.1 + r.3) };
    let (m0, m1) = main(area);
    let (c0, c1) = across(area);
    // In the order the page shows them (row-reverse and `order` included).
    let mut f = flow.clone();
    f.sort_by(|a, b| main(boxes[*a]).0.total_cmp(&main(boxes[*b]).0));
    let gaps: Vec<f64> = f.windows(2).map(|p| main(boxes[p[1]]).0 - main(boxes[p[0]]).1).collect();
    let gap = if gaps.is_empty() { 0.0 } else { gaps.iter().sum::<f64>() / gaps.len() as f64 };
    if !gaps.is_empty() && (!alike(&gaps) || gap < -LINE_UP) {
        return None;
    }
    let (pad_start, pad_end) = match (f.first(), f.last()) {
        (Some(a), Some(b)) => (main(boxes[*a]).0 - m0, m1 - main(boxes[*b]).1),
        _ => (0.0, 0.0),
    };
    if pad_start < -LINE_UP || pad_end < -LINE_UP {
        return None;
    }
    // Across: all at the start, all at the end, or all centred.
    let starts: Vec<f64> = f.iter().map(|&i| across(boxes[i]).0 - c0).collect();
    let ends: Vec<f64> = f.iter().map(|&i| c1 - across(boxes[i]).1).collect();
    let least = |v: &[f64]| v.iter().copied().fold(f64::INFINITY, f64::min).max(0.0);
    let (align, cs, ce) = if f.is_empty() {
        ("min", 0.0, 0.0)
    } else if alike(&starts) {
        ("min", starts[0].max(0.0), least(&ends))
    } else if alike(&ends) {
        ("max", least(&starts), ends[0].max(0.0))
    } else {
        let off: Vec<f64> = starts.iter().zip(&ends).map(|(a, e)| a - e).collect();
        if !alike(&off) {
            return None;
        }
        let p = least(&starts).min(least(&ends));
        ("center", p, p)
    };
    // A frame as wide across as the room it has fills it (stretch), so it keeps up when the
    // frame is resized.
    let room = (c1 - c0) - cs - ce;
    let fill_key = if vertical { "sizingH" } else { "sizingV" };
    for &i in &f {
        let (a, b) = across(boxes[i]);
        if items[i].get("tag").and_then(Value::as_str) != Some("#text") && room > 0.0 && ((b - a) - room).abs() <= LINE_UP {
            each[i] = json!({ fill_key: "fill" });
        }
    }
    let (ps, pe, cs, ce) = (sc(pad_start.max(0.0)), sc(pad_end.max(0.0)), sc(cs), sc(ce));
    let padding = if vertical { [ps, ce, pe, cs] } else { [cs, pe, ce, ps] };
    let props = json!({
        "layout": if vertical { "vertical" } else { "horizontal" },
        "gap": sc(gap.max(0.0)), "padding": padding, "mainAlign": "min", "crossAlign": align,
        "sizingH": "fixed", "sizingV": "fixed",
    });
    let order = f.iter().chain(&own).copied().collect();
    Some(Flow { props, order, each })
}

/// An element's border: the width of each side (top, right, bottom, left) and the colour of the
/// widest. Snapshots of the first script version give one width.
fn border_of(st: &Value) -> Option<(Vec<f64>, String)> {
    let b = st.get("border")?;
    if let Some(widths) = b.get("widths").and_then(Value::as_array) {
        let widths: Vec<f64> = widths.iter().map(|w| num(Some(w)).max(0.0)).collect();
        if widths.len() != 4 {
            return None;
        }
        let widest = widths.iter().enumerate().fold(0, |best, (i, w)| if *w > widths[best] { i } else { best });
        let c = b.get("colors").and_then(|c| c.get(widest)).and_then(Value::as_str)?;
        return Some((widths, c.to_string()));
    }
    let w = num(b.get("width"));
    Some((vec![w; 4], b.get("color").and_then(Value::as_str)?.to_string()))
}

impl Worker {
    pub(super) fn dom_tool(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        match name {
            "dom_snapshot_script" => Ok(json!({
                "script": SNAPSHOT_SCRIPT,
                "how": "Set the browser to the width you want (390 for a phone, 1440 for a desktop), load the page, scroll it through once if it loads pictures lazily, then run the script as an expression (e.g. Playwright: const snapshot = await page.evaluate(script)). Pass the JSON text it returns to import_dom as `snapshot`; when it is larger than a few MB, upload it instead: create_upload {kind: \"snapshot\"}, `curl -T snapshot.json <url>`, then import_dom {upload: id}.",
            })),
            "import_dom" => self.import_dom(args),
            other => Err(format!("unknown tool `{other}`")),
        }
    }

    /// The snapshot `import_dom` was given, inline or by upload (plain or gzip).
    fn dom_snapshot(&self, args: &Value) -> Result<Value, String> {
        let text = match (args.get("snapshot"), args.get("upload").and_then(Value::as_str)) {
            (Some(Value::Object(_)), None) => return Ok(args["snapshot"].clone()),
            (Some(Value::String(s)), None) => s.clone(),
            (None, Some(id)) => {
                let bytes = crate::assets::dom_upload(&self.app.db, self.app.blobs.as_ref(), self.user, id)?.ok_or(
                    "no such snapshot upload of yours (they are kept a day): upload it again through a create_upload {kind: \"snapshot\"} link",
                )?;
                String::from_utf8(gunzip(bytes)?).map_err(|_| "the uploaded snapshot isn't text")?
            }
            (Some(_), Some(_)) => return Err("give `snapshot` or `upload`, not both".into()),
            _ => return Err("`snapshot` must be what dom_snapshot_script's script returned (or `upload`: an uploaded snapshot's id)".into()),
        };
        if text.len() > MAX_SNAPSHOT {
            return Err(format!("the snapshot is larger than {} MB", MAX_SNAPSHOT / (1024 * 1024)));
        }
        serde_json::from_str(&text).map_err(|e| format!("`snapshot` isn't the script's JSON: {e}"))
    }

    fn import_dom(&mut self, args: &Value) -> Result<Value, String> {
        let snap = self.dom_snapshot(args)?;
        if snap.get("url").and_then(Value::as_str).is_some() && snap.get("root").is_none() {
            return Err("the snapshot has no page in it: run the script after the page has loaded".into());
        }
        let root = snap.get("root").filter(|r| r.is_object()).ok_or("the snapshot has no `root`: take it with dom_snapshot_script's script (a page address alone can't be imported: the server has no browser)")?;
        let scale = args.get("scale").and_then(Value::as_f64).filter(|s| *s > 0.0 && *s <= 10.0).unwrap_or(1.0);
        let fixed = match args.get("fixed").and_then(Value::as_str) {
            None | Some("auto") => Fixed::Auto,
            Some("keep") => Fixed::Keep,
            Some("skip") => Fixed::Skip,
            Some(other) => return Err(format!("`fixed` is auto, keep or skip, not `{other}`")),
        };
        let fonts: Fonts = self
            .exec("text.fonts", &json!({}))
            .ok()
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|f| f.as_str().or_else(|| f.get("family").and_then(Value::as_str)).map(|n| (n.to_lowercase(), n.to_string())))
            .collect();
        // The part of the page imported: the whole page for a snapshot of the body; the root's own
        // box for one of an element (a script changed to start at a section); a band of it with
        // `range`. Its top left is the new frame's.
        let rb = rect_of(root.get("box").and_then(Value::as_object)).unwrap_or_default();
        let whole_page = matches!(root.get("tag").and_then(Value::as_str), Some("body" | "html") | None);
        let (page_w, page_h) = (num(snap.pointer("/page/width")), num(snap.pointer("/page/height")));
        let (mut x0, mut y0, mut x1, mut y1) =
            if whole_page { (0.0, 0.0, rb.2.max(page_w), (rb.1 + rb.3).max(page_h)) } else { (rb.0, rb.1, rb.0 + rb.2, rb.1 + rb.3) };
        if let Some(range) = args.get("range").filter(|r| !r.is_null()) {
            let top = range.get("y0").and_then(Value::as_f64).unwrap_or(y0).max(y0);
            let bottom = range.get("y1").and_then(Value::as_f64).unwrap_or(y1).min(y1);
            if bottom.is_nan() || top.is_nan() || bottom <= top {
                return Err(format!("`range` must have y0 below y1, within the page (0 to {y1})"));
            }
            (y0, y1) = (top, bottom);
        }
        let frame = (x0, y0, (x1 - x0).max(1.0), (y1 - y0).max(1.0));
        if args.get("skipOffscreen").and_then(Value::as_bool) == Some(false) {
            (x0, x1) = (f64::MIN / 4.0, f64::MAX / 4.0);
        }
        let mut plan = Plan::new(&fonts, scale, (x0, y0, x1 - x0, y1 - y0));
        plan.fixed = fixed;
        plan.viewport_width = num(snap.pointer("/viewport/width")).max(1.0);
        // The root frame, at the place asked, holds the page; its name says the width it was taken
        // at, so a phone and a desktop import of one page tell apart.
        let title = args.get("name").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| {
            let t = snap.get("title").and_then(Value::as_str).filter(|t| !t.trim().is_empty()).unwrap_or("Imported page");
            let vw = num(snap.pointer("/viewport/width"));
            if vw > 0.0 { format!("{t} · {vw:.0}px") } else { t.to_string() }
        });
        let mut top = json!({
            "type": "frame", "name": title.chars().take(80).collect::<String>(),
            "x": num(args.get("x")), "y": num(args.get("y")),
            "width": (frame.2 * scale).max(1.0),
            "height": (frame.3 * scale).max(1.0),
            "props": {"fills": ["#FFFFFF"], "clip": true},
        });
        if let Some(p) = args.get("parent").filter(|p| !p.is_null()) {
            top["parent"] = p.clone();
        }
        plan.steps.push(json!({"command": "node.create", "as": "page", "params": top}));
        let body = {
            let mut b = root.clone();
            if whole_page {
                b["name"] = json!("Page");
            }
            b
        };
        plan.children(std::slice::from_ref(&body), "page", (frame.0, frame.1), 1);
        let layers = plan.steps.len();
        let (fixed_left_out, bad_colours, bad_gradients, skipped, svgs, auto_layouts) =
            (std::mem::take(&mut plan.fixed_left_out), plan.bad_colours, plan.bad_gradients, plan.skipped, plan.svgs, plan.layouts);
        let (mut steps, pictures) = (plan.steps, plan.pictures);
        // Pictures first, so they go into the same batch (the import is one undo step): at most
        // MAX_IMAGES, fetched at the same time, within IMAGE_TIME.
        let (mut placed, mut failed) = (0, Vec::new());
        let short = |src: &str| src.chars().take(200).collect::<String>();
        let fetch = args.get("images").and_then(Value::as_bool) != Some(false);
        let wanted = if fetch { pictures.len().min(MAX_IMAGES) } else { 0 };
        let mut fetched = crate::fetch::each(wanted, crate::fetch::AT_ONCE, IMAGE_TIME, "too many pictures, or they took too long", |i| {
            picture_bytes(&pictures[i].src).and_then(|b| picture_data(&b))
        })
        .into_iter();
        for pic in &pictures {
            let got = match fetched.next() {
                Some(got) => got,
                None if !fetch => Err("images: false".to_string()),
                None => Err("too many pictures, or they took too long".to_string()),
            };
            match got {
                Ok(data) => {
                    steps.push(json!({"command": "image.place", "params": {"data": data, "target": {"$ref": pic.target}, "mode": pic.fit}}));
                    placed += 1;
                }
                Err(e) => failed.push(json!({"src": short(&pic.src), "why": e})),
            }
            for paint in &pic.above {
                steps.push(json!({"command": "fill.add", "params": {"ids": [{"$ref": pic.target}], "paint": paint}}));
            }
        }
        let done = self.exec("command.batch", &json!({"commands": steps, "label": "Import page"}))?;
        let id = done.pointer("/0/id").and_then(Value::as_u64).ok_or("the import made no layers")?;
        let (x, y, w, h) = self.bounds(id).unwrap_or_default();
        let mut out = json!({
            "id": id, "x": x, "y": y, "width": w, "height": h,
            "layers": layers, "svg": svgs, "pictures": {"placed": placed, "failed": failed},
            "autoLayouts": auto_layouts,
        });
        if skipped > 0 || snap.get("truncated").and_then(Value::as_bool) == Some(true) {
            out["truncated"] = json!(format!("the page has more than {MAX_NODES} elements: the rest were left out"));
        }
        if !fixed_left_out.is_empty() {
            out["fixedLeftOut"] = json!({
                "layers": fixed_left_out,
                "why": "small elements fixed to the window (chat buttons, cookie notes) were left out; import again with fixed: \"keep\" to have them",
            });
        }
        if bad_colours > 0 || bad_gradients > 0 {
            out["leftOut"] = json!({"colours": bad_colours, "gradients": bad_gradients,
                "why": "colours or backgrounds the engine can't read (conic or repeating gradients, colours of a script older than this one's)"});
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

/// An upload as given, or unpacked when it is gzip (`gzip -c snapshot.json`), up to the snapshot limit.
fn gunzip(bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    use std::io::Read;
    if !bytes.starts_with(&[0x1f, 0x8b]) {
        return Ok(bytes);
    }
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(bytes.as_slice())
        .take(MAX_SNAPSHOT as u64 + 1)
        .read_to_end(&mut out)
        .map_err(|e| format!("the uploaded snapshot isn't valid gzip: {e}"))?;
    Ok(out)
}

/// A picture checked and scaled down as an upload is, as base64 for `image.place`.
fn picture_data(bytes: &[u8]) -> Result<String, String> {
    let pic = crate::assets::ingest(bytes).map_err(str::to_string)?;
    if pic.mime == "image/svg+xml" {
        return Err("SVG pictures by address aren't placed: inline SVG is".into());
    }
    if pic.width <= 2 && pic.height <= 2 {
        return Err("a placeholder (a picture of a pixel or two): the page loads its pictures as they scroll into view; scroll the page to the bottom and back before taking the snapshot".into());
    }
    use base64::Engine as _;
    Ok(base64::engine::general_purpose::STANDARD.encode(&pic.bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(fonts: &Fonts) -> Plan<'_> {
        Plan::new(fonts, 1.0, (0.0, 0.0, 1000.0, 1000.0))
    }

    #[test]
    fn gzip_uploads_unpack_and_plain_ones_pass_through() {
        use std::io::Write;
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(b"{\"a\":1}").unwrap();
        assert_eq!(gunzip(gz.finish().unwrap()).unwrap(), b"{\"a\":1}");
        assert_eq!(gunzip(b"{}".to_vec()).unwrap(), b"{}");
        assert!(gunzip(vec![0x1f, 0x8b, 0, 0]).is_err());
    }

    fn read(c: &str) -> Option<String> {
        engine_colour(c)
    }

    #[test]
    fn colours_that_draw_nothing_are_left_out() {
        assert_eq!(colour(Some(&json!("rgba(0, 0, 0, 0)"))), None);
        assert_eq!(colour(Some(&json!("transparent"))), None);
        assert_eq!(colour(Some(&json!("rgb(30 64 175 / 0%)"))), None);
        assert!(colour(Some(&json!("rgb(30, 64, 175)"))).is_some());
        assert!(colour(Some(&json!("rgba(30, 64, 175, 0.5)"))).is_some());
    }

    #[test]
    fn lab_and_oklab_colours_read_as_the_same_colour_in_their_polar_forms() {
        // White and a blue, each written both ways.
        assert_eq!(engine_colour("oklab(1 0 0)"), engine_colour("#ffffff"));
        assert_eq!(engine_colour("lab(100 0 0)"), engine_colour("#ffffff"));
        assert_eq!(engine_colour("oklab(0.5 0.1 -0.1)"), engine_colour("oklch(0.5 0.14142 315)"));
        assert_eq!(engine_colour("lab(40% 20 -60 / 0.5)"), engine_colour("lch(40 63.2456 288.435 / 0.5)"));
        assert_eq!(engine_colour("color-mix(in oklab, red, blue)"), None);
    }

    #[test]
    fn a_box_shadow_list_becomes_shadow_effects() {
        let fonts = Fonts::new();
        let mut p = plan(&fonts);
        let s = p.shadows(Some(&json!("rgba(0, 0, 0, 0.1) 0px 4px 6px -1px, rgba(0, 0, 0, 0.06) 0px 2px 4px 0px inset")));
        assert_eq!(s.len(), 2);
        assert_eq!(s[0]["type"], "dropShadow");
        assert_eq!(s[1]["type"], "innerShadow");
        assert_eq!(s[0]["offset"], json!([0.0, 4.0]));
        assert!(p.shadows(Some(&json!("none"))).is_empty());
        // The colour may come last.
        assert_eq!(p.shadows(Some(&json!("0px 1px 2px rgba(0, 0, 0, 0.5)"))).len(), 1);
    }

    #[test]
    fn a_linear_gradient_runs_the_way_css_draws_it() {
        let area = (100.0, 50.0, 200.0, 100.0);
        // The default runs top to bottom, through the middle.
        let down = gradient("linear-gradient(rgb(255, 0, 0), rgb(0, 0, 255))", area, &mut read).unwrap();
        assert!(down.to.1 > down.from.1 && (down.to.0 - down.from.0).abs() < 1e-9);
        assert_eq!(down.stops.len(), 2);
        // 90deg and "to right" run left to right across the box.
        let right = gradient("linear-gradient(90deg, rgb(255, 0, 0) 0%, rgb(0, 0, 255) 100%)", area, &mut read).unwrap();
        let to_right = gradient("linear-gradient(to right, rgb(255, 0, 0), rgb(0, 0, 255))", area, &mut read).unwrap();
        assert_eq!((&right.stops, right.from, right.to), (&to_right.stops, to_right.from, to_right.to));
        assert!(right.from.0 <= area.0 + 1e-9 && right.to.0 >= area.0 + area.2 - 1e-9);
        // A corner: the line goes toward it, square to the other diagonal.
        let corner = gradient("linear-gradient(to top right, red, blue)", area, &mut read).unwrap();
        let (dx, dy) = (corner.to.0 - corner.from.0, corner.to.1 - corner.from.1);
        assert!(dx > 0.0 && dy < 0.0);
        assert!((dx * area.2 + dy * area.3).abs() < 1e-6, "square to the top-left/bottom-right diagonal");
        // Stops without positions spread between those with them.
        let mid = gradient("linear-gradient(red, lime, blue 50%, white)", area, &mut read).unwrap();
        let pos: Vec<f64> = mid.stops.iter().map(|s| s.0).collect();
        assert!(pos.windows(2).all(|w| w[0] < w[1]), "{pos:?}");
        assert!(pos[1] > 0.0 && pos[1] < 0.5);
    }

    #[test]
    fn a_gradient_it_cant_read_is_left_out_whole() {
        let area = (0.0, 0.0, 10.0, 10.0);
        assert!(gradient("conic-gradient(red, blue)", area, &mut read).is_none());
        assert!(gradient("linear-gradient(red, color-mix(in oklab, red, blue))", area, &mut read).is_none());
        let fonts = Fonts::new();
        let mut p = plan(&fonts);
        let el = json!({"tag": "div", "name": "Hero", "box": {"x": 0, "y": 0, "w": 10, "h": 10},
            "style": {"backgroundImage": "conic-gradient(red, blue), linear-gradient(red, blue)"}, "children": []});
        p.element(&el, "page", (0.0, 0.0), 1, None);
        assert_eq!(p.steps[0]["params"]["props"]["fills"].as_array().map(Vec::len), Some(1));
        assert_eq!(p.bad_gradients, 1);
    }

    #[test]
    fn layers_stack_by_z_index_then_page_order() {
        let fonts = Fonts::new();
        let mut p = plan(&fonts);
        let el = |name: &str, pos: &str, z: &str| {
            json!({"tag": "div", "name": name, "box": {"x": 0, "y": 0, "w": 10, "h": 10},
                "style": {"background": "rgb(1, 2, 3)", "position": pos, "zIndex": z}, "children": []})
        };
        let kids = vec![el("nav", "fixed", "50"), el("hero", "relative", "auto"), el("text", "static", "auto"), el("under", "absolute", "-1")];
        p.viewport_width = 10.0;
        p.children(&kids, "page", (0.0, 0.0), 1);
        let order: Vec<&str> = p.steps.iter().filter_map(|s| s["params"]["name"].as_str()).collect();
        assert_eq!(order, ["under", "text", "hero", "nav"]);
    }

    #[test]
    fn small_fixed_elements_are_left_out_and_named() {
        let fonts = Fonts::new();
        let mut p = plan(&fonts);
        p.viewport_width = 400.0;
        let fixed = |name: &str, w: f64| {
            json!({"tag": "a", "name": name, "box": {"x": 0, "y": 0, "w": w, "h": 50},
                "style": {"background": "rgb(1, 2, 3)", "position": "fixed", "zIndex": "10"}, "children": []})
        };
        p.children(&[fixed("Link “WhatsApp”", 56.0), fixed("Navigation", 400.0)], "page", (0.0, 0.0), 1);
        assert_eq!(p.steps.len(), 1);
        assert_eq!(p.fixed_left_out, ["Link “WhatsApp”"]);
    }

    #[test]
    fn a_border_on_one_side_stays_on_that_side() {
        let fonts = Fonts::new();
        let mut p = plan(&fonts);
        let el = json!({"tag": "div", "name": "Row", "box": {"x": 0, "y": 0, "w": 100, "h": 40},
            "style": {"border": {"widths": [1, 0, 0, 0], "colors": ["rgb(200, 200, 200)", "rgb(0, 0, 0)", "rgb(0, 0, 0)", "rgb(0, 0, 0)"]}}, "children": []});
        p.element(&el, "page", (0.0, 0.0), 1, None);
        let props = &p.steps[0]["params"]["props"];
        assert_eq!(props["strokeSides"], json!([1.0, 0.0, 0.0, 0.0]));
        assert_eq!(props["strokes"], json!(["#C8C8C8"]));
    }

    #[test]
    fn text_clipped_to_a_gradient_takes_it_as_its_fill_and_its_box_paints_none() {
        let fonts = Fonts::new();
        let mut p = plan(&fonts);
        let gradient = "linear-gradient(to right, rgb(37, 99, 235), rgb(147, 51, 234))";
        let el = json!({"tag": "span", "name": "Heading", "box": {"x": 0, "y": 0, "w": 200, "h": 40},
        "style": {"backgroundImage": gradient, "backgroundClip": "text", "background": "rgba(0, 0, 0, 0)"},
        "children": [
            {"tag": "#text", "text": "Hi", "box": {"x": 0, "y": 0, "w": 200, "h": 40},
             "style": {"size": 32, "color": "rgba(0, 0, 0, 0)", "gradient": gradient, "gradientBox": {"x": 0, "y": 0, "w": 200, "h": 40}}},
            {"tag": "#text", "text": "there", "box": {"x": 0, "y": 0, "w": 200, "h": 40}, "style": {"size": 32, "color": "rgba(0, 0, 0, 0)"}}
        ]});
        p.element(&el, "page", (0.0, 0.0), 1, None);
        assert_eq!(p.steps[0]["params"]["props"]["fills"], json!([]));
        let text = &p.steps[1]["params"]["props"]["fills"];
        assert_eq!(text[0]["type"], "linearGradient", "{text}");
        assert_eq!(text[0]["from"], json!([0.0, 0.5]));
    }

    #[test]
    fn a_snapshot_of_one_element_starts_at_its_top_left() {
        let fonts = Fonts::new();
        let mut p = Plan::new(&fonts, 1.0, (0.0, 2000.0, 800.0, 600.0));
        let section = json!({"tag": "section", "name": "Section", "box": {"x": 0, "y": 2000, "w": 800, "h": 600},
        "style": {"background": "rgb(1, 2, 3)"}, "children": [
            {"tag": "div", "name": "Card", "box": {"x": 40, "y": 2040, "w": 100, "h": 100}, "style": {"background": "rgb(9, 9, 9)"}, "children": []},
            {"tag": "div", "name": "Far", "box": {"x": 40, "y": 100, "w": 100, "h": 100}, "style": {"background": "rgb(9, 9, 9)"}, "children": []}
        ]});
        p.children(std::slice::from_ref(&section), "page", (0.0, 2000.0), 1);
        let names: Vec<&str> = p.steps.iter().filter_map(|s| s["params"]["name"].as_str()).collect();
        assert_eq!(names, ["Section", "Card"], "what lies outside the part imported is left out");
        assert_eq!(p.steps[0]["params"]["y"], json!(0.0));
        assert_eq!(p.steps[1]["params"]["y"], json!(40.0));
    }

    fn item(x: f64, y: f64, w: f64, h: f64) -> Value {
        json!({"tag": "div", "name": "Item", "box": {"x": x, "y": y, "w": w, "h": h}, "style": {}, "children": []})
    }

    fn flex(direction: &str) -> Value {
        json!({"layout": {"display": "flex", "direction": direction, "wrap": "nowrap", "gap": [0, 0], "padding": [0, 0, 0, 0]}})
    }

    #[test]
    fn a_flex_row_with_even_gaps_becomes_auto_layout_that_puts_each_item_where_it_was() {
        // Three buttons 100 wide, 16 apart, 24 in from the left, centred in a 60 tall bar.
        let items = [item(24.0, 15.0, 100.0, 30.0), item(140.0, 10.0, 100.0, 40.0), item(256.0, 20.0, 100.0, 20.0)];
        let refs: Vec<&Value> = items.iter().collect();
        let f = flow_of(&flex("row"), (0.0, 0.0, 600.0, 60.0), &refs, 1.0).expect("auto layout");
        assert_eq!(f.props["layout"], "horizontal");
        assert_eq!(f.props["gap"], json!(16.0));
        assert_eq!(f.props["crossAlign"], "center");
        assert_eq!(f.props["padding"][3], json!(24.0), "the left padding: {}", f.props);
        assert_eq!(f.order, [0, 1, 2]);
    }

    #[test]
    fn a_flex_column_takes_items_in_the_order_the_page_shows_them_and_wide_ones_fill() {
        // Shown bottom to top (column-reverse), each as wide as the column.
        let items = [item(0.0, 120.0, 300.0, 50.0), item(0.0, 60.0, 300.0, 50.0), item(0.0, 0.0, 300.0, 50.0)];
        let refs: Vec<&Value> = items.iter().collect();
        let f = flow_of(&flex("column-reverse"), (0.0, 0.0, 300.0, 170.0), &refs, 1.0).expect("auto layout");
        assert_eq!(f.props["layout"], "vertical");
        assert_eq!(f.order, [2, 1, 0]);
        assert_eq!(f.each[0]["sizingH"], "fill");
    }

    #[test]
    fn uneven_gaps_keep_their_positions_rather_than_move() {
        // Margins: 10 then 30 apart. Auto layout has one gap, so the items stay where they are.
        let items = [item(0.0, 0.0, 50.0, 20.0), item(60.0, 0.0, 50.0, 20.0), item(140.0, 0.0, 50.0, 20.0)];
        let refs: Vec<&Value> = items.iter().collect();
        assert!(flow_of(&flex("row"), (0.0, 0.0, 400.0, 20.0), &refs, 1.0).is_none());
        let mut wrapping = flex("row");
        wrapping["layout"]["wrap"] = json!("wrap");
        let even = [item(0.0, 0.0, 50.0, 20.0), item(60.0, 0.0, 50.0, 20.0)];
        let refs: Vec<&Value> = even.iter().collect();
        assert!(flow_of(&wrapping, (0.0, 0.0, 400.0, 20.0), &refs, 1.0).is_none(), "a wrapping flex isn't read");
    }

    #[test]
    fn a_css_grid_becomes_a_grid_with_each_item_in_its_cell() {
        // Three 200 wide columns 24 apart, 32 padding; the first card spans two columns, and a
        // badge is placed on its own.
        let st = json!({"layout": {"display": "grid", "gap": [24, 24], "padding": [32, 32, 32, 32],
            "columns": "200px 200px [last] 200px", "rows": "120px 120px"}});
        let mut badge = item(600.0, 0.0, 20.0, 20.0);
        badge["style"]["position"] = json!("absolute");
        let items = [item(32.0, 32.0, 424.0, 120.0), item(480.0, 32.0, 200.0, 120.0), item(32.0, 176.0, 200.0, 100.0), badge];
        let refs: Vec<&Value> = items.iter().collect();
        let f = flow_of(&st, (0.0, 0.0, 712.0, 328.0), &refs, 1.0).expect("a grid");
        assert_eq!(f.props["layout"], "grid");
        assert_eq!(f.props["gridColumns"], json!(3));
        assert_eq!(f.props["columnTracks"], json!(["1fr", "1fr", "1fr"]));
        assert_eq!(f.props["padding"], json!([32.0, 32.0, 32.0, 32.0]));
        assert_eq!((f.each[0]["gridColumn"].clone(), f.each[0]["gridColumnSpan"].clone()), (json!(0), json!(2)));
        assert_eq!((f.each[2]["gridColumn"].clone(), f.each[2]["gridRow"].clone()), (json!(0), json!(1)));
        assert_eq!(f.each[2]["gridAlignV"], "min", "shorter than its row: at the top");
        assert_eq!(f.props["rowTracks"], json!(["auto", 120.0]));
        assert_eq!(f.each[3]["absolute"], json!(true));
        // An item between the lines: the grid can't place it, so nothing is laid out.
        let off = [item(100.0, 32.0, 50.0, 50.0)];
        let refs: Vec<&Value> = off.iter().collect();
        assert!(flow_of(&st, (0.0, 0.0, 712.0, 328.0), &refs, 1.0).is_none());
    }

    #[test]
    fn css_font_names_read_as_the_family_they_stand_for() {
        assert_eq!(humanize("plusJakartaSans"), "Plus Jakarta Sans");
        assert_eq!(humanize("__Plus_Jakarta_Sans_0f1e2d"), "Plus Jakarta Sans");
        assert_eq!(humanize("__Plus_Jakarta_Sans_Fallback_0f1e2d"), "Plus Jakarta Sans");
        assert_eq!(humanize("plus-jakarta-sans"), "Plus Jakarta Sans");
        assert_eq!(humanize("IBM Plex Sans"), "IBM Plex Sans");
        let have: Fonts = [("plus jakarta sans".to_string(), "Plus Jakarta Sans".to_string())].into();
        assert_eq!(family("plusJakartaSans, \"plusJakartaSans Fallback\"", &have).as_deref(), Some("Plus Jakarta Sans"));
    }

    #[test]
    fn a_transparent_stop_takes_its_neighbours_colour() {
        let stops = clear_stops(vec![(0.0, "#FFFFFF".into()), (1.0, "#00000000".into())]);
        assert_eq!(stops, vec![(0.0, "#FFFFFF".to_string()), (1.0, "#FFFFFF00".to_string())], "white fading out, not grey");
        let between = clear_stops(vec![(0.0, "#FF0000".into()), (0.5, "#00000000".into()), (1.0, "#0000FF".into())]);
        assert_eq!(between.len(), 4, "{between:?}");
    }

    #[test]
    fn a_tiled_pattern_repeats_across_its_box() {
        let g = gradient("linear-gradient(to right, rgb(0, 0, 0) 1px, rgba(0, 0, 0, 0) 1px)", (0.0, 0.0, 10.0, 10.0), &mut engine_colour).unwrap();
        let png = raster(&[(g, (10.0, 10.0), true)], 40.0, 10.0, 1.0).expect("drawn");
        let img = image::load_from_memory(&png).unwrap().to_rgba8();
        // A line at the start of every tile, clear between.
        for x in [0, 10, 20, 30] {
            assert!(img.get_pixel(x, 5)[3] > 200, "a line at {x}");
        }
        assert!(img.get_pixel(5, 5)[3] < 20, "clear between");
        let r = gradient(
            "repeating-linear-gradient(90deg, rgb(0, 0, 0) 0px, rgb(0, 0, 0) 2px, rgba(0, 0, 0, 0) 2px, rgba(0, 0, 0, 0) 10px)",
            (0.0, 0.0, 100.0, 10.0),
            &mut engine_colour,
        )
        .unwrap();
        assert!(r.repeating);
    }

    #[test]
    fn text_takes_the_first_family_the_server_has() {
        let have: Fonts = [("inter".to_string(), "Inter".to_string())].into();
        assert_eq!(family("\"Brand Sans\", Inter, sans-serif", &have).as_deref(), Some("Inter"));
        assert_eq!(family("\"Brand Sans\", sans-serif", &have).as_deref(), Some("Brand Sans"));
        assert_eq!(family("system-ui, sans-serif", &have), None);
    }
}
