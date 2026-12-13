//! The file's design system and the page it lives on, `00 · Design System`: the choices behind
//! it (product, colour, type, shape, icons, voice) become variables, styles, review settings and
//! a guidelines text on that page, in one step: the `design.system` command (the in-app agent's
//! `design_system` tool and the Bidtech portal's agents use it).
//!
//! The foundations follow what public design-system guides cover (Material 3, IBM Carbon, Apple's
//! Human Interface Guidelines, Atlassian, Shopify Polaris, and the W3C Design Tokens format
//! 2025.10): colour roles with light and dark modes, a type scale, a 4 or 8 spacing step, radius,
//! elevation, an icon set and style, voice, and contrast targets. The idea of starting a file from
//! a design library with variables and themes comes from pen.dev's public documentation
//! (docs.pencil.dev: design systems, variables, AI agents). Ideas only; nothing here is copied.
//!
//! [`SystemSpec::steps`] builds the commands for the engine's `command.batch`, so making (or updating)
//! the system is one undo step and works the same from the panel, the CLI or MCP.

use std::collections::{BTreeMap, BTreeSet};

use figcraft_color::{Color, Oklch};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{EngineError, Result, Session, bad};

/// The collections and their modes the steps make.
pub const PRIMITIVES: &str = "Primitives";
pub const THEME: &str = "Theme";
pub const SIZES: &str = "Sizes";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Platform {
    Mobile,
    #[default]
    Web,
    Both,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Neutral {
    Cool,
    #[default]
    Neutral,
    Warm,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Modes {
    Light,
    Dark,
    #[default]
    Both,
}

impl Modes {
    pub fn names(self) -> &'static [&'static str] {
        match self {
            Modes::Light => &["Light"],
            Modes::Dark => &["Dark"],
            Modes::Both => &["Light", "Dark"],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TypeScale {
    /// 14 px body, sizes 1.2 apart.
    Compact,
    /// 16 px body, 1.25 apart.
    #[default]
    Default,
    /// 18 px body, 1.25 apart.
    Large,
}

impl TypeScale {
    fn base_ratio(self) -> (f64, f64) {
        match self {
            TypeScale::Compact => (14.0, 1.2),
            TypeScale::Default => (16.0, 1.25),
            TypeScale::Large => (18.0, 1.25),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Radius {
    Sharp,
    #[default]
    Soft,
    Round,
    Pill,
}

impl Radius {
    /// Small, medium, large.
    fn values(self) -> [f64; 3] {
        match self {
            Radius::Sharp => [2.0, 4.0, 6.0],
            Radius::Soft => [4.0, 8.0, 12.0],
            Radius::Round => [8.0, 16.0, 24.0],
            Radius::Pill => [12.0, 20.0, 28.0],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Elevation {
    Flat,
    #[default]
    Subtle,
    Raised,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IconStyle {
    #[default]
    Outline,
    Filled,
    Duotone,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Contrast {
    #[default]
    Aa,
    Aaa,
}

/// Open-source icon sets a brief can name: (name, licence, what it looks like). Nothing is
/// downloaded; the agent draws icons in the set's manner, or the person imports them.
pub const ICON_SETS: &[(&str, &str, &str)] = &[
    ("Lucide", "ISC", "Clean outline icons on a 24 grid, 2 px strokes, round caps; a wide everyday set."),
    ("Heroicons", "MIT", "Outline (1.5 px) and solid versions at 24, with smaller solid sizes; plain and friendly."),
    ("Tabler Icons", "MIT", "A very large outline set on a 24 grid with 2 px strokes; consistent and neutral."),
    ("Phosphor", "MIT", "One set in six weights from thin to fill plus duotone; soft, rounded shapes."),
    ("Feather", "MIT", "A small, light outline set on a 24 grid with 2 px strokes; minimal."),
    ("Material Symbols", "Apache-2.0", "Google's set with fill, weight and size variations; geometric and familiar on Android."),
];

/// What the file's design system should be. Every field has a default, so an older or partial
/// brief reads back.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SystemSpec {
    pub version: u32,
    // The product.
    pub product: String,
    pub description: String,
    pub audience: String,
    pub platform: Platform,
    /// The language the copy is written in.
    pub language: String,
    // Colour (hex).
    pub primary: String,
    pub secondary: String,
    pub accent: String,
    pub neutral: Neutral,
    pub success: String,
    pub warning: String,
    pub danger: String,
    pub info: String,
    pub modes: Modes,
    // Type.
    pub heading_font: String,
    pub body_font: String,
    pub mono_font: String,
    pub scale: TypeScale,
    // Shape.
    /// 4 or 8.
    pub spacing: u8,
    pub radius: Radius,
    pub elevation: Elevation,
    pub border: f64,
    // Icons.
    /// A name from [`ICON_SETS`], or anything the person typed.
    pub icon_set: String,
    pub icon_style: IconStyle,
    pub icon_stroke: f64,
    pub icon_size: u8,
    // Voice and rules.
    pub tone: String,
    pub imagery: String,
    pub contrast: Contrast,
    pub notes: String,
}

impl Default for SystemSpec {
    fn default() -> Self {
        Self {
            version: 1,
            product: String::new(),
            description: String::new(),
            audience: String::new(),
            platform: Platform::Web,
            language: String::new(),
            primary: "#2563EB".into(),
            secondary: String::new(),
            accent: String::new(),
            neutral: Neutral::Neutral,
            success: "#16A34A".into(),
            warning: "#D97706".into(),
            danger: "#DC2626".into(),
            info: "#0284C7".into(),
            modes: Modes::Both,
            heading_font: "Inter".into(),
            body_font: "Inter".into(),
            mono_font: "JetBrains Mono".into(),
            scale: TypeScale::Default,
            spacing: 4,
            radius: Radius::Soft,
            elevation: Elevation::Subtle,
            border: 1.0,
            icon_set: "Lucide".into(),
            icon_style: IconStyle::Outline,
            icon_stroke: 2.0,
            icon_size: 24,
            tone: String::new(),
            imagery: String::new(),
            contrast: Contrast::Aa,
            notes: String::new(),
        }
    }
}

/// The ramp steps every colour gets.
pub const STEPS: [u16; 10] = [50, 100, 200, 300, 400, 500, 600, 700, 800, 900];
/// OKLCH lightness per step, light to dark.
const RAMP_L: [f32; 10] = [0.97, 0.93, 0.87, 0.79, 0.70, 0.61, 0.52, 0.44, 0.36, 0.28];
/// Share of the colour's own chroma per step (pale and deep ends are calmer).
const RAMP_C: [f32; 10] = [0.15, 0.3, 0.5, 0.75, 0.92, 1.0, 0.95, 0.85, 0.72, 0.6];

/// Ten shades of `hex` from 50 (palest) to 900 (deepest), keeping its hue; `None` if it is not a
/// colour.
pub fn ramp(hex: &str) -> Option<Vec<String>> {
    let base = Oklch::from_color(Color::from_hex(hex)?);
    Some(ramp_of(base.c, base.h))
}

fn ramp_of(chroma: f32, hue: f32) -> Vec<String> {
    (0..STEPS.len()).map(|i| Oklch { l: RAMP_L[i], c: chroma * RAMP_C[i], h: hue }.to_color().to_css_hex()).collect()
}

/// A grey ramp, tinted cool (blue), warm (sand) or not at all.
fn neutral_ramp(tone: Neutral) -> Vec<String> {
    match tone {
        Neutral::Cool => ramp_of(0.02, 255.0),
        Neutral::Neutral => ramp_of(0.0, 0.0),
        Neutral::Warm => ramp_of(0.018, 70.0),
    }
}

/// `hex` made lighter, for the dark mode of a status colour.
fn lighter(hex: &str) -> String {
    match Color::from_hex(hex) {
        Some(c) => {
            let o = Oklch::from_color(c);
            Oklch { l: (o.l + 0.12).min(0.85), ..o }.to_color().to_css_hex()
        }
        None => hex.to_string(),
    }
}

/// What a file already has, so running the steps again updates rather than duplicates.
#[derive(Clone, Debug, Default)]
pub struct Existing {
    /// Collection name → its mode names.
    pub collections: BTreeMap<String, Vec<String>>,
    /// (collection name, variable name) → the variable's id, so an update names that one variable
    /// even when another collection has one of the same name.
    pub variables: BTreeMap<(String, String), String>,
    pub styles: BTreeSet<String>,
}

impl Existing {
    /// Read `variable.list` and `style.list` results.
    pub fn from_lists(variables: &Value, styles: &Value) -> Self {
        let mut e = Existing::default();
        let mut by_id = BTreeMap::new();
        for c in variables.get("collections").and_then(Value::as_array).into_iter().flatten() {
            let (Some(id), Some(name)) = (c.get("id").and_then(Value::as_str), c.get("name").and_then(Value::as_str)) else { continue };
            let modes = c
                .get("modes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|m| m.get("name").and_then(Value::as_str))
                .map(str::to_string);
            e.collections.insert(name.to_string(), modes.collect());
            by_id.insert(id.to_string(), name.to_string());
        }
        for v in variables.get("variables").and_then(Value::as_array).into_iter().flatten() {
            let (Some(c), Some(name)) = (v.get("collection").and_then(Value::as_str), v.get("name").and_then(Value::as_str)) else { continue };
            if let Some(cname) = by_id.get(c) {
                let id = v.get("id").and_then(Value::as_str).unwrap_or(name);
                e.variables.insert((cname.clone(), name.to_string()), id.to_string());
            }
        }
        for s in styles.as_array().into_iter().flatten() {
            if let Some(name) = s.get("name").and_then(Value::as_str) {
                e.styles.insert(name.to_string());
            }
        }
        e
    }
}

/// A variable's value per mode: a colour, a number, or an alias to another variable.
#[derive(Clone, Debug)]
enum Val {
    Lit(Value),
    Alias(String),
}

impl Val {
    fn json(&self) -> Value {
        match self {
            Val::Lit(v) => v.clone(),
            Val::Alias(name) => json!({"alias": name}),
        }
    }
}

impl SystemSpec {
    /// Read a brief kept as page data; a damaged one gives the defaults back.
    pub fn from_json(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    fn hex_or<'a>(value: &'a str, fallback: &'a str) -> &'a str {
        if Color::from_hex(value).is_some() { value } else { fallback }
    }

    /// The colour ramps of the Primitives collection: (group name, ten shades).
    fn ramps(&self) -> Vec<(&'static str, Vec<String>)> {
        let mut out = vec![("Primary", ramp(Self::hex_or(&self.primary, "#2563EB")).unwrap_or_default())];
        for (name, hex) in [("Secondary", &self.secondary), ("Accent", &self.accent)] {
            if let Some(r) = ramp(hex) {
                out.push((name, r));
            }
        }
        out.push(("Neutral", neutral_ramp(self.neutral)));
        out
    }

    /// The Theme roles: (name, Light value, Dark value).
    fn roles(&self) -> Vec<(String, Val, Val)> {
        let a = |s: &str| Val::Alias(s.to_string());
        let lit = |s: &str| Val::Lit(json!(s));
        // Text on the primary colour: white or near-black, whichever reads better on Primary/600.
        let primary = ramp(Self::hex_or(&self.primary, "#2563EB")).unwrap_or_default();
        let on_primary = primary
            .get(6)
            .and_then(|p| Color::from_hex(p))
            .map(|p| {
                let (white, ink) = (Color::new(1.0, 1.0, 1.0, 1.0), Color::from_hex("#111111").unwrap_or(Color::new(0.07, 0.07, 0.07, 1.0)));
                if p.contrast(white) >= p.contrast(ink) { "#FFFFFF" } else { "#111111" }
            })
            .unwrap_or("#FFFFFF");
        let mut roles = vec![
            ("Background".to_string(), lit("#FFFFFF"), a("Neutral/900")),
            ("Surface".into(), a("Neutral/50"), a("Neutral/800")),
            ("Surface raised".into(), lit("#FFFFFF"), a("Neutral/700")),
            ("Text".into(), a("Neutral/900"), a("Neutral/50")),
            ("Text muted".into(), a("Neutral/600"), a("Neutral/300")),
            ("Border".into(), a("Neutral/200"), a("Neutral/700")),
            ("Primary".into(), a("Primary/600"), a("Primary/400")),
            ("Primary hover".into(), a("Primary/700"), a("Primary/300")),
            ("On primary".into(), lit(on_primary), a("Neutral/900")),
            ("Focus".into(), a("Primary/500"), a("Primary/400")),
        ];
        for (name, hex) in [("Secondary", &self.secondary), ("Accent", &self.accent)] {
            if Color::from_hex(hex).is_some() {
                roles.push((name.into(), a(&format!("{name}/600")), a(&format!("{name}/400"))));
            }
        }
        for (name, hex, fallback) in [
            ("Success", &self.success, "#16A34A"),
            ("Warning", &self.warning, "#D97706"),
            ("Danger", &self.danger, "#DC2626"),
            ("Info", &self.info, "#0284C7"),
        ] {
            let hex = Self::hex_or(hex, fallback);
            roles.push((name.into(), lit(hex), Val::Lit(json!(lighter(hex)))));
        }
        roles
    }

    /// The Sizes collection: (name, value).
    fn sizes(&self) -> Vec<(String, f64)> {
        let base = if self.spacing == 8 { 8.0 } else { 4.0 };
        let mut out: Vec<(String, f64)> = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 16.0]
            .iter()
            .map(|m| {
                let v = base * m;
                (format!("Space/{v}"), v)
            })
            .collect();
        let [s, m, l] = self.radius.values();
        out.extend([("Radius/S".to_string(), s), ("Radius/M".into(), m), ("Radius/L".into(), l), ("Radius/Full".into(), 9999.0)]);
        out.extend([
            ("Border/Default".to_string(), self.border.clamp(0.5, 4.0)),
            ("Border/Focus".into(), 2.0),
            ("Icon/Size".into(), f64::from(self.icon_size.clamp(12, 48))),
            ("Icon/Stroke".into(), self.icon_stroke.clamp(0.5, 4.0)),
        ]);
        out
    }

    /// Text styles: (name, size, weight, line height, family).
    fn type_styles(&self) -> Vec<(&'static str, f64, u16, f64, String)> {
        let (b, r) = self.scale.base_ratio();
        // The small sizes stop at 12 px: the audit's type check wants text of 11 px and up.
        let size = |step: i32| (b * r.powi(step)).round().max(12.0);
        let font = |f: &str, fallback: &str| if f.trim().is_empty() { fallback.to_string() } else { f.trim().to_string() };
        let (head, body, mono) = (font(&self.heading_font, "Inter"), font(&self.body_font, "Inter"), font(&self.mono_font, "JetBrains Mono"));
        let tight = |s: f64| (s * 1.2 / 2.0).round() * 2.0;
        let loose = |s: f64| (s * 1.5 / 2.0).round() * 2.0;
        let list: [(&str, i32, u16, bool, &str); 10] = [
            ("Display", 5, 700, true, "h"),
            ("Heading 1", 4, 700, true, "h"),
            ("Heading 2", 3, 600, true, "h"),
            ("Heading 3", 2, 600, true, "h"),
            ("Body large", 1, 400, false, "b"),
            ("Body", 0, 400, false, "b"),
            ("Body small", -1, 400, false, "b"),
            ("Caption", -2, 400, false, "b"),
            ("Label", -1, 500, false, "b"),
            ("Code", -1, 400, false, "m"),
        ];
        list.iter()
            .map(|(name, step, weight, heading, fam)| {
                let s = size(*step);
                let family = match *fam {
                    "h" => head.clone(),
                    "m" => mono.clone(),
                    _ => body.clone(),
                };
                (*name, s, *weight, if *heading { tight(s) } else { loose(s) }, family)
            })
            .collect()
    }

    /// Shadow styles: (name, y offset, blur, spread, opacity).
    fn shadows(&self) -> [(&'static str, f64, f64, f64, f64); 3] {
        let k = match self.elevation {
            Elevation::Flat => 0.5,
            Elevation::Subtle => 1.0,
            Elevation::Raised => 1.6,
        };
        [("Shadow/S", 1.0, 2.0, 0.0, 0.06 * k), ("Shadow/M", 4.0, 10.0, -2.0, 0.08 * k), ("Shadow/L", 12.0, 28.0, -6.0, 0.11 * k)]
    }

    /// The file's design review settings (`design.configure`) from the brief: its spacing step as
    /// the grid, its corners as the radii, its colours as the brand, and the contrast target.
    pub fn review_settings(&self) -> Value {
        let preset = match self.contrast {
            Contrast::Aa => "recommended",
            Contrast::Aaa => "accessibility",
        };
        let brand: Vec<String> = [&self.primary, &self.secondary, &self.accent]
            .into_iter()
            .filter_map(|h| Color::from_hex(h).map(|c| c.to_css_hex()))
            .chain(ramp(Self::hex_or(&self.primary, "#2563EB")).unwrap_or_default().into_iter().skip(4).take(4))
            .collect();
        json!({
            "preset": preset,
            "grid": if self.spacing == 8 { 8 } else { 4 },
            "radii": self.radius.values(),
            "brand": brand,
        })
    }

    /// The commands that make (or bring up to date) the file's variables and styles, for
    /// `command.batch`: `[{command, params}]`.
    pub fn steps(&self, existing: &Existing) -> Vec<Value> {
        let mut out = Vec::new();
        // Primitives: one mode, the colour ramps.
        let mut prim: Vec<(String, Vec<Val>)> = Vec::new();
        for (group, shades) in self.ramps() {
            for (step, hex) in STEPS.iter().zip(shades) {
                prim.push((format!("{group}/{step}"), vec![Val::Lit(json!(hex))]));
            }
        }
        collection(&mut out, existing, PRIMITIVES, &["Default"], "color", prim);
        // Theme: the roles, per mode.
        let modes = self.modes.names();
        let theme = self
            .roles()
            .into_iter()
            .map(|(name, light, dark)| {
                let values = modes.iter().map(|m| if *m == "Dark" { dark.clone() } else { light.clone() }).collect();
                (name, values)
            })
            .collect();
        collection(&mut out, existing, THEME, modes, "color", theme);
        // Sizes.
        let sizes = self.sizes().into_iter().map(|(n, v)| (n, vec![Val::Lit(json!(v))])).collect();
        collection(&mut out, existing, SIZES, &["Default"], "number", sizes);
        // Text styles.
        for (name, size, weight, line, family) in self.type_styles() {
            let value = json!({"fontFamily": family, "fontSize": size, "fontWeight": weight, "lineHeight": line});
            out.push(if existing.styles.contains(name) {
                json!({"command": "style.update", "params": {"style": name, "value": value}})
            } else {
                json!({"command": "style.create", "params": {"type": "text", "name": name, "value": value}})
            });
        }
        // FigCraft's design review checks against the same choices.
        out.push(json!({"command": "design.configure", "params": self.review_settings()}));
        // Shadows.
        for (name, y, blur, spread, alpha) in self.shadows() {
            let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
            let value = json!([{"type": "dropShadow", "color": format!("#0F172A{a:02X}"), "offset": [0.0, y], "radius": blur, "spread": spread}]);
            out.push(if existing.styles.contains(name) {
                json!({"command": "style.update", "params": {"style": name, "value": value}})
            } else {
                json!({"command": "style.create", "params": {"type": "effect", "name": name, "value": value}})
            });
        }
        out
    }

    /// The design guidelines as written on the design system page.
    pub fn guidelines(&self) -> String {
        let mut lines = vec![GUIDELINES.to_string()];
        let opt = |label: &str, v: &str| if v.trim().is_empty() { None } else { Some(format!("{label}: {}", v.trim())) };
        lines.extend(opt("Product", &self.product));
        lines.extend(opt("What it does", &self.description));
        lines.extend(opt("For", &self.audience));
        lines.push(format!(
            "Platform: {}",
            match self.platform {
                Platform::Mobile => "mobile app (390 x 844 frames)",
                Platform::Web => "web (1440 wide desktop frames, plus 390 mobile when asked)",
                Platform::Both => "mobile app and web",
            }
        ));
        lines.extend(opt("Write the copy in", &self.language));
        lines.push(format!(
            "Colour: primary {}{}{}; status colours success {}, warning {}, danger {}, info {}; modes {}. Use the Theme variables (Background, Surface, Text, Text muted, Border, Primary, On primary…) for every colour once they exist.",
            self.primary,
            if self.secondary.trim().is_empty() { String::new() } else { format!(", secondary {}", self.secondary.trim()) },
            if self.accent.trim().is_empty() { String::new() } else { format!(", accent {}", self.accent.trim()) },
            self.success,
            self.warning,
            self.danger,
            self.info,
            self.modes.names().join(" and "),
        ));
        let (base, ratio) = self.scale.base_ratio();
        lines.push(format!(
            "Type: headings in {}, body in {}, code in {}; body {base} px, sizes {ratio} apart. Use the text styles (Display, Heading 1-3, Body large, Body, Body small, Caption, Label, Code).",
            self.heading_font, self.body_font, self.mono_font
        ));
        lines.push(format!(
            "Shape: spacing in steps of {} (Sizes/Space variables), corners {:?} (Radius variables), elevation {:?} (Shadow styles), borders {} px.",
            if self.spacing == 8 { 8 } else { 4 },
            self.radius,
            self.elevation,
            self.border
        ));
        let set = ICON_SETS.iter().find(|(n, _, _)| n.eq_ignore_ascii_case(self.icon_set.trim()));
        lines.push(format!(
            "Icons: {} ({:?}, {} px stroke, {} px){}. Draw each icon as vector paths in that set's manner on a {} grid, or use an icon the user imported; never emoji.",
            if self.icon_set.trim().is_empty() { "a line icon set" } else { self.icon_set.trim() },
            self.icon_style,
            self.icon_stroke,
            self.icon_size,
            set.map(|(_, _, d)| format!(": {}", d.trim_end_matches('.'))).unwrap_or_default(),
            self.icon_size
        ));
        lines.extend(opt("Voice", &self.tone));
        lines.extend(opt("Imagery", &self.imagery));
        lines.push(match self.contrast {
            Contrast::Aa => "Accessibility: WCAG AA (text 4.5:1, large text and controls 3:1), touch targets at least 44.".to_string(),
            Contrast::Aaa => "Accessibility: WCAG AAA (text 7:1, large text 4.5:1), touch targets at least 44.".to_string(),
        });
        lines.extend(opt("Also", &self.notes));
        lines.join("\n")
    }
}

/// Steps for one collection: create it (or add missing modes), then create or set each variable.
fn collection(out: &mut Vec<Value>, existing: &Existing, name: &str, modes: &[&str], kind: &str, vars: Vec<(String, Vec<Val>)>) {
    match existing.collections.get(name) {
        None => out.push(json!({"command": "variable.createCollection", "params": {"name": name, "modes": modes}})),
        Some(have) => {
            for m in modes {
                if !have.iter().any(|h| h == m) {
                    out.push(json!({"command": "variable.addMode", "params": {"collection": name, "name": m}}));
                }
            }
        }
    }
    for (var, values) in vars {
        if let Some(id) = existing.variables.get(&(name.to_string(), var.clone())) {
            for (m, v) in modes.iter().zip(&values) {
                out.push(json!({"command": "variable.set", "params": {"variable": id, "mode": m, "value": v.json()}}));
            }
        } else {
            let values: serde_json::Map<String, Value> = modes.iter().map(ToString::to_string).zip(values.iter().map(Val::json)).collect();
            out.push(json!({"command": "variable.create", "params": {"collection": name, "name": var, "type": kind, "values": values}}));
        }
    }
}

/// The page every file's design system lives on, first in the file.
pub const PAGE: &str = "00 · Design System";

/// The text layer on that page holding the choices tokens can't hold (icons, voice, rules).
pub const GUIDELINES: &str = "Design guidelines";

/// Whether a page name is the design system page (its number and words, however typed).
pub fn is_page(name: &str) -> bool {
    let spaced: String = name.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    spaced.split_whitespace().collect::<Vec<_>>().join(" ") == "00 design system"
}

/// The design system page's id, and its guidelines text layer (id, text), each if there.
type Found = (Option<u64>, Option<(u64, String)>);

fn find(s: &mut Session) -> Result<Found> {
    let pages = s.execute("page.list", &json!({}))?;
    let Some(page) = pages
        .as_array()
        .into_iter()
        .flatten()
        .find(|p| p.get("name").and_then(Value::as_str).is_some_and(is_page))
        .and_then(|p| p.get("id").and_then(Value::as_u64))
    else {
        return Ok((None, None));
    };
    let found = s.execute("node.find", &json!({"name": GUIDELINES, "root": page, "type": "text"}))?;
    let ids: Vec<u64> = found.get("ids").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_u64).collect();
    for id in ids {
        let node = s.execute("node.get", &json!({"id": id}))?;
        if let Some(text) = node.get("characters").or_else(|| node.get("text")).and_then(Value::as_str) {
            return Ok((Some(page), Some((id, text.to_string()))));
        }
    }
    Ok((Some(page), None))
}

/// `spec`'s fields over the defaults (enum values in any case).
fn spec_of(fields: &serde_json::Map<String, Value>) -> std::result::Result<SystemSpec, String> {
    let mut merged = serde_json::to_value(SystemSpec::default()).map_err(|e| e.to_string())?;
    if let Some(obj) = merged.as_object_mut() {
        for (k, v) in fields {
            let v = match v {
                Value::String(s)
                    if matches!(k.as_str(), "platform" | "neutral" | "modes" | "scale" | "radius" | "elevation" | "iconStyle" | "contrast") =>
                {
                    Value::String(s.to_lowercase())
                }
                other => other.clone(),
            };
            obj.insert(k.clone(), v);
        }
    }
    serde_json::from_value(merged).map_err(|e| format!("the spec has a field with a wrong value: {e}"))
}

/// `design.system {spec?}`: without `spec`, what the file has (the page, its guidelines, the
/// variable collections); with it, make or update the design system in one undo step: the page
/// (first in the file), the variables, text and shadow styles, the review settings and the
/// guidelines text.
pub(super) fn system_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "design.system";
    let (page, guidelines) = find(s)?;
    let vars = s.execute("variable.list", &json!({}))?;
    let styles = s.execute("style.list", &json!({}))?;
    let existing = Existing::from_lists(&vars, &styles);
    let collections: Vec<&String> = existing.collections.keys().collect();
    let Some(fields) = p.get("spec").and_then(Value::as_object) else {
        return Ok(json!({"page": page, "guidelines": guidelines.map(|(_, t)| t), "collections": collections, "made": 0}));
    };
    let spec = spec_of(fields).map_err(|e| bad(CMD, e))?;
    // The page (first in the file), the tokens, styles and review settings, and the guidelines
    // text, in one batch: one undo step, and nothing changed when any part fails.
    let text = spec.guidelines();
    let tokens = spec.steps(&existing);
    let made = tokens.iter().filter(|s| matches!(s["command"].as_str(), Some("variable.create" | "style.create"))).count();
    let mut steps = Vec::with_capacity(tokens.len() + 3);
    let page_ref = match page {
        Some(id) => json!(id),
        None => {
            steps.push(json!({"command": "page.add", "params": {"name": PAGE}, "as": "dsPage"}));
            json!({"$ref": "dsPage"})
        }
    };
    steps.push(json!({"command": "page.move", "params": {"id": page_ref, "index": 0}}));
    steps.extend(tokens);
    let text_ref = match guidelines {
        Some((id, _)) => {
            steps.push(json!({"command": "node.set", "params": {"ids": [id], "props": {"characters": text}}}));
            json!(id)
        }
        None => {
            steps.push(json!({"command": "node.create", "as": "guidelines", "params": {
                "type": "text", "parent": page_ref, "name": GUIDELINES, "x": -560, "y": 0, "characters": text, "select": false,
                "props": {"width": 480, "textAutoResize": "height"}}}));
            json!({"$ref": "guidelines"})
        }
    };
    // In the system's own body text, so its size is one the system has.
    steps.push(json!({"command": "style.apply", "params": {"ids": [text_ref], "style": "Body"}}));
    let shown = s.page()?;
    s.execute("command.batch", &json!({"label": "Design system", "commands": steps}))?;
    // A new page opens when it is added: go back to the page the work is on, so the screens
    // made next don't land on the design system's page.
    if s.page()? != shown {
        s.execute("page.select", &json!({"id": shown.0}))?;
    }
    let (page, _) = find(s)?;
    let page = page.ok_or_else(|| EngineError::Other("the design system page is missing after it was made".into()))?;
    Ok(json!({"page": page, "made": made, "modes": spec.modes.names(), "guidelines": text, "collections": [PRIMITIVES, THEME, SIZES]}))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// list_commands is how an agent learns the spec: a field added to SystemSpec has to be
    /// described there too.
    #[test]
    fn the_command_text_names_every_field_of_the_spec() {
        let doc = crate::find_command("design.system").expect("design.system is registered").params;
        let words: std::collections::BTreeSet<&str> = doc.split(|c: char| !c.is_alphanumeric()).collect();
        let spec = serde_json::to_value(SystemSpec::default()).expect("a spec serializes");
        let missing: Vec<&String> = spec.as_object().into_iter().flat_map(|o| o.keys()).filter(|k| !words.contains(k.as_str())).collect();
        assert!(missing.is_empty(), "design.system's params don't describe {missing:?}");
    }

    #[test]
    fn a_brief_reads_back_and_an_old_one_takes_the_defaults() {
        let b = SystemSpec { product: "Klinik".into(), icon_set: "Phosphor".into(), ..SystemSpec::default() };
        assert_eq!(SystemSpec::from_json(&b.to_json()), Some(b));
        let old = SystemSpec::from_json(r#"{"product": "X"}"#).expect("a partial brief");
        assert_eq!(old.product, "X");
        assert_eq!(old.spacing, SystemSpec::default().spacing);
    }

    #[test]
    fn a_ramp_goes_from_pale_to_deep_in_the_colours_hue() {
        let r = ramp("#2563EB").expect("a colour");
        assert_eq!(r.len(), STEPS.len());
        let lum: Vec<f32> = r.iter().filter_map(|h| Color::from_hex(h)).map(Color::luminance).collect();
        assert!(lum.windows(2).all(|w| w[0] > w[1]), "each step darker: {r:?}");
        assert!(ramp("not a colour").is_none());
    }

    #[test]
    fn running_again_updates_instead_of_making_copies() {
        let b = SystemSpec::default();
        let fresh = b.steps(&Existing::default());
        let creates = |steps: &[Value], cmd: &str| steps.iter().filter(|s| s["command"] == cmd).count();
        assert!(creates(&fresh, "variable.createCollection") == 3);
        assert!(creates(&fresh, "variable.create") > 40);
        assert!(creates(&fresh, "style.create") >= 13);

        let mut existing = Existing::default();
        for s in &fresh {
            let p = &s["params"];
            match s["command"].as_str() {
                Some("variable.createCollection") => {
                    let modes = p["modes"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
                    existing.collections.insert(p["name"].as_str().unwrap_or_default().to_string(), modes);
                }
                Some("variable.create") => {
                    let name: String = p["name"].as_str().unwrap_or_default().into();
                    existing.variables.insert((p["collection"].as_str().unwrap_or_default().into(), name.clone()), name);
                }
                Some("style.create") => {
                    existing.styles.insert(p["name"].as_str().unwrap_or_default().into());
                }
                _ => {}
            }
        }
        let again = b.steps(&existing);
        assert_eq!(creates(&again, "variable.createCollection") + creates(&again, "variable.create") + creates(&again, "style.create"), 0);
        assert!(creates(&again, "variable.set") > 0 && creates(&again, "style.update") > 0);
    }

    #[test]
    fn the_prompt_names_the_icon_set_and_its_style() {
        let b = SystemSpec { icon_set: "Phosphor".into(), icon_style: IconStyle::Duotone, ..SystemSpec::default() };
        let p = b.guidelines();
        assert!(p.contains("Phosphor") && p.contains("Duotone"));
        assert!(p.contains("never emoji"));
    }

    #[test]
    fn only_the_design_system_page_itself_counts() {
        assert!(is_page("00 · Design System") && is_page("00 - design system") && is_page("00_Design_System"));
        assert!(!is_page("00 · Design System exploration"));
        assert!(!is_page("Design System"));
    }

    #[test]
    fn an_update_names_the_variable_of_its_own_collection() {
        let vars = json!({
            "collections": [{"id": "c1", "name": "Other", "modes": [{"name": "Default"}]}, {"id": "c2", "name": SIZES, "modes": [{"name": "Default"}]}],
            "variables": [{"id": "v1", "collection": "c1", "name": "Radius/S"}, {"id": "v2", "collection": "c2", "name": "Radius/S"}],
        });
        let existing = Existing::from_lists(&vars, &json!([]));
        let steps = SystemSpec::default().steps(&existing);
        let set = steps.iter().find(|s| s["command"] == "variable.set" && s["params"]["variable"].as_str().is_some_and(|v| v.starts_with('v')));
        assert_eq!(set.map(|s| s["params"]["variable"].clone()), Some(json!("v2")));
    }
}
