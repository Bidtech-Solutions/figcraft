//! Text bound to variables the prototype changes, in the HTML prototype. As in the player, a text
//! layer whose characters are bound to a string or number variable shows the variable's value as
//! it changes: the page draws its picture without the text (its room kept) and shows the text as
//! HTML text in the layer's box, in its font, size, colour and alignment, which the page's script
//! fills with the value each time variables change (`runtime/vars.js`); its colour follows a colour
//! variable the same way. A layer whose visibility, colours or opacity follow one such variable
//! ([`Layer`]) is drawn once for each value the variable can take, out of its screen's picture
//! (its room kept), and the page shows the picture of the value the variable holds. Other
//! properties bound to variables the prototype changes keep their exported look, and `left_out`
//! says so.

use std::collections::{BTreeSet, HashMap};

use figcraft_color::PaintKind;
use figcraft_doc::proto::Action;
use figcraft_doc::text::{LetterSpacing, LineHeight, TextAlignH, TextAlignV, TextAutoResize, TextCase};
use figcraft_doc::{VariableType, VariableValue};

use super::{Document, NodeId, NodeKind, Pics, Rect, Result, attr_escape, plain};

/// The looks of layers drawn once per value count from here (see `PicKey`).
const LOOK_TAG: u64 = 1 << 40;

/// Why a property bound to a variable the prototype changes keeps its exported look.
pub(super) const BOUND_LEFT: &str = "fills and other properties bound to variables the prototype changes (they keep their exported look)";

/// A text layer that shows a variable: the variable and the CSS of its look, but for its font
/// size (`size`, in the file's units, scaled with its screen by the page's script).
pub(super) struct Text {
    pub var: String,
    /// The colour variable its colour follows, if one the prototype changes.
    pub colour: Option<String>,
    pub size: f64,
    pub css: String,
}

/// A layer whose look follows variable `var`: each value it can take, the page showing the layer
/// drawn with it.
pub(super) struct Layer {
    pub var: String,
    pub values: Vec<VariableValue>,
}

/// Layers whose look follows a variable, by layer.
pub(super) type Layers = HashMap<NodeId, Layer>;

/// The most values a variable may take for its layers to be drawn once per value.
const MAX_VALUES: usize = 8;

/// Fields a layer drawn once per value may have bound: those that don't move other layers.
fn looks_only(field: &str) -> bool {
    matches!(field, "visible" | "opacity" | "fill" | "stroke" | "cornerRadius")
        || ["fills/", "strokes/", "effects/"].iter().any(|p| field.starts_with(p))
        || field.ends_with("Radius")
}

/// Whether `field` binds a layer's (first) fill colour.
fn fill_colour(field: &str) -> bool {
    field == "fill" || field == "fills/0/color"
}

/// Text the page's script fills from variables, by layer.
pub(super) type Live = HashMap<NodeId, Text>;

/// The variables the prototype `frames` can change: those its actions set, those of the
/// collections it switches modes of, and those that alias one of them.
/// Every action of the interactions of `frames`, those inside conditionals included.
fn actions(doc: &Document, frames: &[NodeId]) -> Vec<Action> {
    let mut todo: Vec<&Action> = Vec::new();
    for f in frames {
        for id in doc.subtree(*f) {
            if let Some(n) = doc.node(id) {
                todo.extend(n.interactions.iter().flat_map(|it| it.actions.iter()));
            }
        }
    }
    let mut out = Vec::new();
    while let Some(a) = todo.pop() {
        if let Action::Conditional { blocks } = a {
            todo.extend(blocks.iter().flat_map(|b| b.actions.iter()));
        } else {
            out.push(a.clone());
        }
    }
    out
}

fn changed(doc: &Document, frames: &[NodeId]) -> BTreeSet<String> {
    let (mut vars, mut colls) = (BTreeSet::new(), BTreeSet::new());
    for a in actions(doc, frames) {
        match a {
            Action::SetVariable { variable, .. } => {
                vars.insert(variable);
            }
            Action::SetVariableMode { collection, .. } => {
                colls.insert(collection);
            }
            _ => {}
        }
    }
    let all = &doc.variables.variables;
    vars.extend(all.iter().filter(|v| colls.contains(&v.collection)).map(|v| v.id.clone()));
    // An alias of a changed variable changes with it (a chain is followed as far as it goes).
    loop {
        let more: Vec<String> = all
            .iter()
            .filter(|v| !vars.contains(&v.id) && v.values.values().any(|x| matches!(x, VariableValue::Alias(a) if vars.contains(a))))
            .map(|v| v.id.clone())
            .collect();
        if more.is_empty() {
            return vars;
        }
        vars.extend(more);
    }
}

/// The CSS of text layer `id`'s look (its font size apart), if HTML text can show it: one style,
/// a solid colour, upright and not on a path.
fn text_css(doc: &Document, id: NodeId, colour_var: bool) -> Option<(f64, String)> {
    let n = doc.node(id)?;
    let NodeKind::Text(t) = &n.kind else { return None };
    let [a, b, c, d, ..] = doc.world_transform(id).as_coeffs();
    if t.path.is_some() || !t.runs.is_empty() || b.abs() > 1e-6 || c.abs() > 1e-6 || a <= 0.0 || d <= 0.0 {
        return None;
    }
    let colour = match n.fills.iter().filter(|p| p.visible).collect::<Vec<_>>().as_slice() {
        [] if colour_var => return None,
        [] => None,
        [p] => match &p.kind {
            PaintKind::Solid { color } => Some(color.with_alpha(color.a * p.opacity).to_css()),
            _ => return None,
        },
        _ => return None,
    };
    let s = &t.style;
    let size = s.font_size.max(0.1);
    let family = s.font_family.replace('\\', "\\\\").replace('"', "\\\"").replace(['\n', '\r'], " ");
    let mut css = format!("font-family:\"{family}\",sans-serif;font-weight:{}", s.weight());
    if s.italic() {
        css.push_str(";font-style:italic");
    }
    match s.line_height {
        LineHeight::Pixels(v) => css.push_str(&format!(";line-height:{:.4}", v / size)),
        LineHeight::Percent(p) => css.push_str(&format!(";line-height:{:.4}", p / 100.0)),
        LineHeight::Auto => {}
    }
    match s.letter_spacing {
        LetterSpacing::Pixels(v) if v != 0.0 => css.push_str(&format!(";letter-spacing:{:.4}em", v / size)),
        LetterSpacing::Percent(p) if p != 0.0 => css.push_str(&format!(";letter-spacing:{:.4}em", p / 100.0)),
        _ => {}
    }
    css.push_str(match t.align_h {
        TextAlignH::Left => "",
        TextAlignH::Center => ";text-align:center",
        TextAlignH::Right => ";text-align:right",
        TextAlignH::Justified => ";text-align:justify",
    });
    css.push_str(match t.align_v {
        TextAlignV::Top => "",
        TextAlignV::Middle => ";justify-content:center",
        TextAlignV::Bottom => ";justify-content:flex-end",
    });
    css.push_str(match s.case {
        TextCase::Upper => ";text-transform:uppercase",
        TextCase::Lower => ";text-transform:lowercase",
        TextCase::Title => ";text-transform:capitalize",
        TextCase::SmallCaps => ";font-variant:small-caps",
        TextCase::Original => "",
    });
    // An auto-width layer grows with its text; one with a width wraps in it.
    if t.auto_resize != TextAutoResize::WidthAndHeight {
        css.push_str(";white-space:pre-wrap;overflow-wrap:break-word");
    }
    if let Some(c) = colour {
        css.push_str(&format!(";color:{c}"));
    }
    if n.opacity < 0.999 {
        css.push_str(&format!(";opacity:{:.3}", n.opacity));
    }
    Some((size, css))
}

/// The values variable `var` can take as the prototype `acts`: its value in each mode of its
/// collection and those its actions set. None when they can't be told (a value set by an
/// expression that isn't true or false, an alias) or there are too many.
fn values(doc: &Document, var: &str, acts: &[Action]) -> Option<Vec<VariableValue>> {
    let v = doc.variables.get_by_id(var)?;
    let c = doc.variables.collection_by_id(&v.collection)?;
    let mut out: Vec<VariableValue> = Vec::new();
    let mut add = |x: VariableValue| {
        if !out.contains(&x) {
            out.push(x);
        }
    };
    for m in &c.modes {
        match v.values.get(&m.id) {
            Some(VariableValue::Alias(_) | VariableValue::ColorAlpha { .. } | VariableValue::ColorMix { .. }) => return None,
            Some(x) => add(x.clone()),
            None => {}
        }
    }
    for a in acts {
        let Action::SetVariable { variable, value, expr } = a else { continue };
        if variable != var {
            continue;
        }
        match (expr, v.kind) {
            (Some(_), VariableType::Boolean) => {
                add(VariableValue::Boolean(true));
                add(VariableValue::Boolean(false));
            }
            (Some(_), _) => return None,
            (None, kind) => add(crate::proto_run::literal(kind, value)?),
        }
    }
    (!out.is_empty() && out.len() <= MAX_VALUES).then_some(out)
}

/// The text and the layers of `frames` that show variables the prototype changes. `doc` loses the
/// text's colours (the pictures keep their room, without them), and `left_out` names what else is
/// bound to such variables and keeps its exported look.
pub(super) fn live_text(doc: &mut Document, frames: &[NodeId], left_out: &mut BTreeSet<String>) -> (Live, Layers) {
    let changed = changed(doc, frames);
    let (mut out, mut layers) = (Live::new(), Layers::new());
    if changed.is_empty() {
        return (out, layers);
    }
    let acts = actions(doc, frames);
    // Parents before their children, so a layer inside one drawn per value is known as such.
    let ids: Vec<NodeId> = frames.iter().flat_map(|f| doc.subtree(*f)).collect();
    for id in ids {
        let Some(n) = doc.node(id) else { continue };
        if !n.bound.values().any(|v| changed.contains(v)) {
            continue;
        }
        let shows = n.bound.get("characters").filter(|v| changed.contains(*v)).cloned();
        let shows = shows.filter(|v| doc.variables.get_by_id(v).is_some_and(|v| matches!(v.kind, VariableType::String | VariableType::Number)));
        let colour = n
            .bound
            .iter()
            .find(|(f, v)| fill_colour(f) && changed.contains(*v))
            .map(|(_, v)| v.clone())
            .filter(|v| doc.variables.get_by_id(v).is_some_and(|v| v.kind == VariableType::Color));
        let text = shows.as_ref().and_then(|_| text_css(doc, id, colour.is_some()));
        if let (Some(var), Some((size, css))) = (shows, text) {
            let rest = n.bound.iter().any(|(f, v)| changed.contains(v) && f != "characters" && !(fill_colour(f) && colour.as_ref() == Some(v)));
            if rest {
                left_out.insert(BOUND_LEFT.into());
            }
            if let Ok(n) = doc.get_mut(id) {
                n.fills.clear();
            }
            out.insert(id, Text { var, colour, size, css });
            continue;
        }
        // Else drawn once per value of the one variable its look follows: not a screen, not inside
        // another such layer, its visibility moving no other layer, its value known.
        let fields: Vec<(&String, &String)> = n.bound.iter().filter(|(_, v)| changed.contains(*v)).collect();
        let vars: BTreeSet<&String> = fields.iter().map(|(_, v)| *v).collect();
        let moves = n.bound.get("visible").is_some_and(|v| changed.contains(v))
            && !n.child_layout.absolute
            && n.parent.and_then(|p| doc.node(p)).is_some_and(|p| p.layout.is_some());
        let inside = frames.contains(&id) || doc.ancestors(id).iter().any(|a| layers.contains_key(a));
        let one = match vars.into_iter().collect::<Vec<_>>().as_slice() {
            [v] if !moves && !inside && fields.iter().all(|(f, _)| looks_only(f)) => Some((*v).clone()),
            _ => None,
        };
        match one.and_then(|v| Some((values(doc, &v, &acts)?, v))) {
            Some((values, var)) => {
                layers.insert(id, Layer { var, values });
            }
            None => {
                left_out.insert(BOUND_LEFT.into());
            }
        }
    }
    (out, layers)
}

/// Layer `id`'s text that shows a variable (`t`), placed in `base`: the text it shows now, which
/// the page's script replaces with the variable's value.
pub(super) fn span(doc: &Document, id: NodeId, t: &Text, base: Rect) -> Option<String> {
    let n = doc.node(id)?;
    let NodeKind::Text(tx) = &n.kind else { return None };
    let r = doc.world_bounds(id)?;
    let pct = |v: f64, of: f64| v / of * 100.0;
    Some(format!(
        "<span data-v=\"{}\"{} data-f=\"{:.3}\" style=\"left:{:.3}%;top:{:.3}%;width:{:.3}%;height:{:.3}%;{}\">{}</span>",
        attr_escape(&t.var),
        t.colour.as_ref().map_or(String::new(), |c| format!(" data-c=\"{}\"", attr_escape(c))),
        t.size,
        pct(r.x0 - base.x0, base.width()),
        pct(r.y0 - base.y0, base.height()),
        pct(r.width(), base.width()),
        pct(r.height(), base.height()),
        attr_escape(&t.css),
        attr_escape(&tx.characters),
    ))
}

/// Layer `id`, drawn once for each value of its variable (`layer`), as pictures placed in `area`
/// (percentages of it): the one of the value the variable holds now shows, and the page's script
/// shows another as the variable changes. A value that hides the layer has no picture.
pub(super) fn layer_html(pics: &mut Pics, doc: &Document, id: NodeId, layer: &Layer, area: Rect, scale: f64) -> Result<String> {
    let mut out = String::new();
    let now = doc.variables.resolve(&layer.var, &doc.modes_for(id));
    let only: BTreeSet<NodeId> = doc.subtree(id).into_iter().collect();
    let pct = |v: f64, of: f64| v / of * 100.0;
    for (k, value) in layer.values.iter().enumerate() {
        let mut d = doc.clone();
        if let Some(v) = d.variables.variables.iter_mut().find(|v| v.id == layer.var) {
            for x in v.values.values_mut() {
                *x = value.clone();
            }
        }
        crate::cmd::styles::apply_bindings_to(&mut d, Some(&only));
        let Some(n) = d.node(id) else { continue };
        if !n.visible || n.opacity <= 0.001 {
            continue;
        }
        let Some(r) = d.world_bounds(id) else { continue };
        let src = pics.tagged(&d, id, scale, LOOK_TAG + k as u64)?;
        let _ = std::fmt::Write::write_fmt(
            &mut out,
            format_args!(
                "<img class=\"vl{}\" alt=\"\" data-x=\"{}\" data-k=\"{}\" src=\"{}\" style=\"left:{:.3}%;top:{:.3}%;width:{:.3}%;height:{:.3}%\">",
                if now.as_ref() == Some(value) { " on" } else { "" },
                attr_escape(&layer.var),
                attr_escape(&plain(value).to_string()),
                attr_escape(&src),
                pct(r.x0 - area.x0, area.width()),
                pct(r.y0 - area.y0, area.height()),
                pct(r.width(), area.width()),
                pct(r.height(), area.height()),
            ),
        );
    }
    Ok(out)
}

/// The layers of screen `frame` drawn once per value (of `layers`), but those in a layer drawn on
/// its own already (`apart`: pinned layers, boxes that scroll, interactive components), which keep
/// their exported look, as `left_out` says.
pub(super) fn screen_layers(doc: &Document, frame: NodeId, layers: &Layers, apart: &[NodeId], left_out: &mut BTreeSet<String>) -> Vec<NodeId> {
    let mut out = Vec::new();
    for id in doc.subtree(frame).into_iter().filter(|id| layers.contains_key(id)) {
        if apart.iter().any(|a| *a == id || doc.ancestors(id).contains(a)) {
            left_out.insert(BOUND_LEFT.into());
        } else {
            out.push(id);
        }
    }
    out
}
