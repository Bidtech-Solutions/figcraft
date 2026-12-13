//! Video fills in the HTML prototype: a layer whose top fill is a video plays it in a video
//! element over the screen's picture, which is drawn without that fill (see `runtime/video.js`).

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;

use figcraft_color::{ImageScaleMode, PaintKind};
use figcraft_doc::proto::{Interaction, Transition, Trigger};
use figcraft_geom::Rect;

use super::{Assets, Document, Link, NodeId, NodeKind, Pinned, Programs, Result, action_link, attr_escape, has_vars, link_attrs, num};

/// What a page that holds no files of its own (one self-contained file) leaves out.
const OFFLINE: &str = "videos in a self-contained file (they show their first frame)";

/// The id of each video layer in the `frames`' screens, in the order they're met.
pub(super) fn video_ids(doc: &Document, frames: &[(NodeId, Rect)]) -> HashMap<NodeId, String> {
    frames.iter().flat_map(|(f, _)| video_layers(doc, *f)).enumerate().map(|(k, (node, _))| (node, format!("v{k}"))).collect()
}

/// The visible layers under `frame` whose top visible fill is a video, with that fill's index.
pub(super) fn video_layers(doc: &Document, frame: NodeId) -> Vec<(NodeId, usize)> {
    doc.subtree(frame)
        .into_iter()
        .filter(|id| std::iter::once(*id).chain(doc.ancestors(*id)).all(|a| doc.node(a).is_some_and(|n| n.visible)))
        .filter_map(|id| {
            let n = doc.node(id)?;
            let k = n.fills.iter().rposition(|p| p.visible)?;
            match &n.fills[k].kind {
                PaintKind::Image(img) if figcraft_render::images::is_video(&img.image, doc.images.get(&img.image)) => Some((id, k)),
                _ => None,
            }
        })
        .collect()
}

/// The video element showing fill `fill` of `node` (element `id`) in a screen showing `area`; None,
/// with the reason in `left_out`, when the page can't play it there (it shows its first frame).
fn video_html(
    doc: &Document,
    (node, fill): (NodeId, usize),
    id: &str,
    area: Rect,
    assets: &mut dyn Assets,
    left_out: &mut BTreeSet<String>,
) -> Result<Option<String>> {
    let n = doc.get(node)?;
    let Some(PaintKind::Image(img)) = n.fills.get(fill).map(|p| &p.kind) else { return Ok(None) };
    let mut skip = |why: &str| {
        left_out.insert(why.into());
        Ok(None)
    };
    if !assets.files() {
        return skip(OFFLINE);
    }
    let [a, b, c, d, ..] = doc.world_transform(node).as_coeffs();
    if b.abs() > 1e-6 || c.abs() > 1e-6 || a <= 0.0 || d <= 0.0 {
        return skip("turned or mirrored videos (they show their first frame)");
    }
    if !(matches!(n.kind, NodeKind::Rectangle) || n.kind.is_frame_like()) {
        return skip("videos in shapes other than rectangles and frames (they show their first frame)");
    }
    let fit = match img.scale_mode {
        ImageScaleMode::Fill => "cover",
        ImageScaleMode::Fit => "contain",
        _ => return skip("cropped or tiled videos (they show their first frame)"),
    };
    let Some(r) = doc.world_bounds(node) else { return Ok(None) };
    if r.x0 < area.x0 - 0.5 || r.y0 < area.y0 - 0.5 || r.x1 > area.x1 + 0.5 || r.y1 > area.y1 + 0.5 {
        return skip("videos reaching past their screen (they show their first frame)");
    }
    let Some(bytes) = doc.images.get(&img.image).and_then(|i| i.bytes()) else { return skip("videos whose file isn't there") };
    let mime = if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) { "video/webm" } else { "video/mp4" };
    let src = assets.put(bytes.to_vec(), mime)?;
    // The layer's opacity with that of the layers round it, and its fill's.
    let opacity: f64 = std::iter::once(node).chain(doc.ancestors(node)).filter_map(|x| doc.node(x)).map(|x| f64::from(x.opacity)).product::<f64>()
        * f64::from(n.fills[fill].opacity);
    let pct = |v: f64, of: f64| num(v / of * 100.0);
    let radii = n.corners.radii.map(|k| k.max(0.0));
    let radius = if radii.iter().all(|k| *k == 0.0) {
        String::new()
    } else {
        let (w, h) = (r.width().max(1e-9), r.height().max(1e-9));
        format!(
            ";border-radius:{}% {}% {}% {}%/{}% {}% {}% {}%",
            pct(radii[0] * a, w),
            pct(radii[1] * a, w),
            pct(radii[2] * a, w),
            pct(radii[3] * a, w),
            pct(radii[0] * d, h),
            pct(radii[1] * d, h),
            pct(radii[2] * d, h),
            pct(radii[3] * d, h),
        )
    };
    let label = if img.alt.is_empty() { &n.name } else { &img.alt };
    let v = &img.video;
    Ok(Some(format!(
        "<video id=\"{id}\" class=\"vd\" src=\"{}\" muted playsinline preload=\"auto\"{} data-auto=\"{}\" data-muted=\"{}\" aria-label=\"{}\" \
         style=\"left:{}%;top:{}%;width:{}%;height:{}%;object-fit:{fit}{radius}{}\"></video>",
        attr_escape(&src),
        if v.looping { " loop" } else { "" },
        u8::from(v.autoplay),
        u8::from(v.muted),
        attr_escape(label),
        pct(r.x0 - area.x0, area.width()),
        pct(r.y0 - area.y0, area.height()),
        pct(r.width(), area.width()),
        pct(r.height(), area.height()),
        if opacity < 1.0 { format!(";opacity:{}", num(opacity.max(0.0))) } else { String::new() },
    )))
}

/// The video elements of screen `frame` showing `area` (`ids`: each video layer's element), and
/// the layers and fills they play (its picture is drawn without them). Videos in `pinned` layers
/// stay pictures.
pub(super) fn screen_videos(
    doc: &Document,
    frame: NodeId,
    pinned: &[Pinned],
    area: Rect,
    ids: &HashMap<NodeId, String>,
    assets: &mut dyn Assets,
    left_out: &mut BTreeSet<String>,
) -> Result<(String, Vec<(NodeId, usize)>)> {
    let (in_pins, vids): (Vec<_>, Vec<_>) =
        video_layers(doc, frame).into_iter().partition(|(v, _)| pinned.iter().any(|(c, ..)| v == c || doc.ancestors(*v).contains(c)));
    if !in_pins.is_empty() {
        left_out.insert("videos in fixed or sticky layers (they show their first frame)".into());
    }
    let (mut tags, mut playing) = (String::new(), Vec::new());
    for v in vids {
        let Some(id) = ids.get(&v.0) else { continue };
        if let Some(tag) = video_html(doc, v, id, area, assets, left_out)? {
            tags.push_str(&tag);
            playing.push(v);
        }
    }
    Ok((tags, playing))
}

/// The hidden links of the video triggers under `frame`, which the page's script follows when
/// their video gets there.
pub(super) fn trigger_links(
    doc: &Document,
    frame: NodeId,
    index: &HashMap<NodeId, usize>,
    programs: &mut Programs,
    motions: &mut Vec<(String, String)>,
    left_out: &mut BTreeSet<String>,
) -> String {
    let mut out = String::new();
    for (el, at, link) in video_links(doc, frame, index, programs, motions, left_out) {
        let _ = write!(out, "<a hidden data-vid=\"{el}\" data-at=\"{at}\" {}></a>", link_attrs(&link, programs.groups, motions));
    }
    out
}

/// The video triggers on the layers under `frame` that play a video (`videos`: their element):
/// each one's element, when it fires (`end`, or the seconds in) and its link.
fn video_links(
    doc: &Document,
    frame: NodeId,
    index: &HashMap<NodeId, usize>,
    programs: &mut Programs,
    motions: &mut Vec<(String, String)>,
    left_out: &mut BTreeSet<String>,
) -> Vec<(String, String, Link)> {
    let mut out = Vec::new();
    for node in doc.subtree(frame) {
        let Some(el) = programs.media.videos.get(&node).cloned() else { continue };
        let Some(n) = doc.node(node) else { continue };
        programs.media.from = Some(node);
        for it in &n.interactions {
            let at = match it.trigger {
                Trigger::AfterVideoEnds => "end".to_string(),
                Trigger::VideoTime { secs } if secs.is_finite() && secs >= 0.0 => num(secs),
                _ => continue,
            };
            let it = &Interaction { transition: Transition::Instant, ..it.clone() };
            if has_vars(&it.actions) {
                let (k, _) = programs.add(doc, node, it, None, index, motions, left_out);
                out.push((el.clone(), at, Link::Run(k)));
                continue;
            }
            if let Some(link) = it.actions.iter().find_map(|a| action_link(doc, it, a, index, &mut programs.media, left_out)) {
                out.push((el.clone(), at, link));
            }
        }
    }
    out
}
