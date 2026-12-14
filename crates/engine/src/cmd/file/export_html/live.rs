//! Text bound to variables the prototype changes, in the HTML prototype. As in the player, a text
//! layer whose characters are bound to a string or number variable shows the variable's value as
//! it changes: the page draws its picture without the text (its room kept) and shows the text as
//! HTML text in the layer's box, in its font, size, colour and alignment, which the page's script
//! fills with the value each time variables change (`runtime/vars.js`). Other properties bound to
//! variables the prototype changes keep their exported look, and `left_out` says so.

use std::collections::{BTreeSet, HashMap};

use figcraft_color::PaintKind;
use figcraft_doc::proto::Action;
use figcraft_doc::text::{LetterSpacing, LineHeight, TextAlignH, TextAlignV, TextAutoResize, TextCase};
use figcraft_doc::{VariableType, VariableValue};

use super::{Document, NodeId, NodeKind, Rect, attr_escape};

/// Why a property bound to a variable the prototype changes keeps its exported look.
pub(super) const BOUND_LEFT: &str = "fills and other properties bound to variables the prototype changes (they keep their exported look)";

/// A text layer that shows a variable: the variable and the CSS of its look, but for its font
/// size (`size`, in the file's units, scaled with its screen by the page's script).
pub(super) struct Text {
    pub var: String,
    pub size: f64,
    pub css: String,
}

/// Text the page's script fills from variables, by layer.
pub(super) type Live = HashMap<NodeId, Text>;

/// The variables the prototype `frames` can change: those its actions set, those of the
/// collections it switches modes of, and those that alias one of them.
fn changed(doc: &Document, frames: &[NodeId]) -> BTreeSet<String> {
    let (mut vars, mut colls) = (BTreeSet::new(), BTreeSet::new());
    let mut todo: Vec<&Action> = Vec::new();
    for f in frames {
        for id in doc.subtree(*f) {
            if let Some(n) = doc.node(id) {
                todo.extend(n.interactions.iter().flat_map(|it| it.actions.iter()));
            }
        }
    }
    while let Some(a) = todo.pop() {
        match a {
            Action::SetVariable { variable, .. } => {
                vars.insert(variable.clone());
            }
            Action::SetVariableMode { collection, .. } => {
                colls.insert(collection.clone());
            }
            Action::Conditional { blocks } => todo.extend(blocks.iter().flat_map(|b| b.actions.iter())),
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
fn text_css(doc: &Document, id: NodeId) -> Option<(f64, String)> {
    let n = doc.node(id)?;
    let NodeKind::Text(t) = &n.kind else { return None };
    let [a, b, c, d, ..] = doc.world_transform(id).as_coeffs();
    if t.path.is_some() || !t.runs.is_empty() || b.abs() > 1e-6 || c.abs() > 1e-6 || a <= 0.0 || d <= 0.0 {
        return None;
    }
    let colour = match n.fills.iter().filter(|p| p.visible).collect::<Vec<_>>().as_slice() {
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

/// The text of `frames` that shows variables the prototype changes. `doc` loses those layers'
/// colours (the pictures keep their room, without them), and `left_out` names what else is bound
/// to such variables and keeps its exported look.
pub(super) fn live_text(doc: &mut Document, frames: &[NodeId], left_out: &mut BTreeSet<String>) -> Live {
    let changed = changed(doc, frames);
    let mut out = Live::new();
    if changed.is_empty() {
        return out;
    }
    let ids: Vec<NodeId> = frames.iter().flat_map(|f| doc.subtree(*f)).collect();
    for id in ids {
        let Some(n) = doc.node(id) else { continue };
        if !n.bound.values().any(|v| changed.contains(v)) {
            continue;
        }
        let shows = n.bound.get("characters").filter(|v| changed.contains(*v)).cloned();
        let shows = shows.filter(|v| doc.variables.get_by_id(v).is_some_and(|v| matches!(v.kind, VariableType::String | VariableType::Number)));
        let text = shows.as_ref().and_then(|_| text_css(doc, id));
        let rest = n.bound.iter().any(|(f, v)| changed.contains(v) && !(f == "characters" && text.is_some()));
        if rest {
            left_out.insert(BOUND_LEFT.into());
        }
        let (Some(var), Some((size, css))) = (shows, text) else { continue };
        if let Ok(n) = doc.get_mut(id) {
            n.fills.clear();
        }
        out.insert(id, Text { var, size, css });
    }
    out
}

/// Layer `id`'s text that shows a variable (`t`), placed in `base`: the text it shows now, which
/// the page's script replaces with the variable's value.
pub(super) fn span(doc: &Document, id: NodeId, t: &Text, base: Rect) -> Option<String> {
    let n = doc.node(id)?;
    let NodeKind::Text(tx) = &n.kind else { return None };
    let r = doc.world_bounds(id)?;
    let pct = |v: f64, of: f64| v / of * 100.0;
    Some(format!(
        "<span data-v=\"{}\" data-f=\"{:.3}\" style=\"left:{:.3}%;top:{:.3}%;width:{:.3}%;height:{:.3}%;{}\">{}</span>",
        attr_escape(&t.var),
        t.size,
        pct(r.x0 - base.x0, base.width()),
        pct(r.y0 - base.y0, base.height()),
        pct(r.width(), base.width()),
        pct(r.height(), base.height()),
        attr_escape(&t.css),
        attr_escape(&tx.characters),
    ))
}
