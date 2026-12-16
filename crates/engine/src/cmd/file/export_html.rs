//! A prototype as one self-contained HTML file (#2886): every visible top-level frame of a page as
//! an embedded image, its click interactions as links. It opens from a local or network folder in
//! any browser, offline. Screens switch through the URL fragment (`:target`), so the browser's
//! own back and forward buttons and the "Back" action walk the screens shown. A navigate link's
//! transition plays as CSS transitions on the two screens' images; going back plays it reversed.
//! A screen bigger than its device's screen, or with content past its edges on an axis its
//! overflow scrolls, scrolls inside a box the size of what the player shows of it.
//! Mouse enter and mouse leave follow their link when the pointer enters or leaves the hotspot;
//! while hovering shows its screen over the current one until the pointer leaves the hotspot's
//! place, without a history entry. On drag follows its link once a press on its layer moves past a
//! few pixels (the way its transition goes, if it has one); while pressing shows its screen until
//! the press ends, as while hovering does, mouse, touch or pen alike. A trigger whose actions set
//! variables, set a variable mode or branch on a condition runs them in the page's script, its
//! links included.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;

use figcraft_doc::proto::{
    Action, Device, Direction, Easing, Expr, Interaction, MAX_ACTION_DEPTH, MAX_EXPR_DEPTH, Overflow, OverlayAnchor, OverlayPosition, ScrollPosition,
    Transition, Trigger,
};
use figcraft_doc::{VariableType, VariableValue};
use figcraft_geom::Rect;

use super::*;
use crate::dev::codegen::html::attr_escape;

mod boxes;
mod live;
mod shell;
mod smart;
mod states;
mod video;

/// Where an exported prototype's pictures go.
pub trait Assets {
    /// Keep `bytes`, a file of type `mime`, and give the address the page loads it from.
    fn put(&mut self, bytes: Vec<u8>, mime: &str) -> Result<String>;

    /// Whether the page loads files of its own (else it is one file, and videos stay pictures).
    fn files(&self) -> bool {
        true
    }
}

/// The prototype as one self-contained file: each picture in the page as a data URL.
pub struct Inline;

impl Assets for Inline {
    fn put(&mut self, bytes: Vec<u8>, mime: &str) -> Result<String> {
        Ok(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
    }

    fn files(&self) -> bool {
        false
    }
}

/// The prototype as a folder: each file the page loads written beside it, numbered.
struct Folder {
    folder: String,
    count: usize,
}

impl Assets for Folder {
    fn put(&mut self, bytes: Vec<u8>, mime: &str) -> Result<String> {
        let ext = match mime {
            "image/jpeg" => "jpg",
            "video/mp4" => "mp4",
            "video/webm" => "webm",
            _ => "png",
        };
        let name = format!("f{}.{ext}", self.count);
        write(&format!("{}/{name}", self.folder), &bytes)?;
        self.count += 1;
        Ok(name)
    }
}

/// A kept picture: its layer, its scale's bits, and which of the layer's looks it shows (0: the
/// document's; an interactive component's variants count from 1).
type PicKey = (NodeId, u64, u64);

/// The pictures of an earlier export, kept so the next export of the page draws again only the
/// screens that changed (a screen that draws the same, by [`figcraft_render::same_picture`], keeps
/// its picture's address). It keeps, per screen and scale, the document the picture was drawn from:
/// documents share what they didn't change, so that costs little.
#[derive(Clone, Default)]
pub struct ScreenCache {
    screens: HashMap<PicKey, (Document, String)>,
    /// Screens drawn again by the last export.
    pub drawn: usize,
}

impl ScreenCache {
    /// The address of frame `id`'s picture at `scale`: the one kept when it draws the same, else
    /// drawn and put in `assets`. Kept for the next export in `kept`.
    fn picture(
        &mut self,
        kept: &mut HashMap<PicKey, (Document, String)>,
        doc: &Document,
        (id, scale, tag): (NodeId, f64, u64),
        assets: &mut dyn Assets,
    ) -> Result<String> {
        let key = (id, scale.to_bits(), tag);
        let src = match self.screens.remove(&key) {
            Some((old, src)) if figcraft_render::same_picture(&old, doc, id) => src,
            _ => {
                // Screens look as on the canvas: fills hidden from exports still show.
                let setting = ExportSetting { format: ExportFormat::Png, include_bounding_box: true, ..Default::default() };
                let (png, _) = encode_file(doc, &[id], &setting, scale)?;
                self.drawn += 1;
                assets.put(png, "image/png")?
            }
        };
        kept.insert(key, (doc.clone(), src.clone()));
        Ok(src)
    }
}

/// A prototype page made by [`prototype_page`].
#[derive(Clone, Debug)]
pub struct ProtoPage {
    pub html: String,
    /// Its screens.
    pub frames: usize,
    /// What it can't play, as the export's warnings say it.
    pub left_out: Vec<String>,
}

/// How a prototype page sits in the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    /// The whole screen in the window; a screen taller than its frame scrolls in a box.
    #[default]
    Fit,
    /// The screen as wide as the window, all of its content, and the window scrolls: a web page.
    Fill,
    /// On the page's device, its body drawn round the screen: a screen taller than the device
    /// scrolls inside it (as [`Fit`](Layout::Fit) without a device).
    Device,
}

/// Page `page` of `doc` as a prototype page whose pictures go to `assets`, drawing again only what
/// `cache` doesn't hold (see the module's top).
pub fn prototype_page(doc: &Document, page: NodeId, assets: &mut dyn Assets, cache: &mut ScreenCache) -> Result<ProtoPage> {
    prototype_page_as(doc, page, Layout::Fit, assets, cache)
}

/// [`prototype_page`] in `layout`.
pub fn prototype_page_as(doc: &Document, page: NodeId, layout: Layout, assets: &mut dyn Assets, cache: &mut ScreenCache) -> Result<ProtoPage> {
    let (html, frames, left_out) = prototype_html(doc, page, layout, assets, cache)?;
    Ok(ProtoPage { html, frames, left_out })
}

/// The script that keeps fixed and sticky layers in place as their screen scrolls.
const PIN_SCRIPT: &str = include_str!("export_html/runtime/pin.js");
/// The script that plays smart animate's sprites.
const SMART_SCRIPT: &str = include_str!("export_html/runtime/smart.js");
/// The script that shows interactive components' variants.
const STATE_SCRIPT: &str = include_str!("export_html/runtime/state.js");
/// The script that follows key/gamepad presses and releases.
const KEY_SCRIPT: &str = include_str!("export_html/runtime/keys.js");
/// The script that sizes the selectable text over each screen.
const TEXT_SCRIPT: &str = include_str!("export_html/runtime/text.js");
/// The most text lines one screen gets as selectable text.
const MAX_TEXT_LINES: usize = 4000;

/// A screen's fixed or sticky child: its id, its box, and whether it is sticky.
type Pinned = (NodeId, Rect, bool);

/// The visible fixed and sticky children of `frame` that show in `area`.
fn pinned_of(doc: &Document, frame: NodeId, area: Rect) -> Vec<Pinned> {
    doc.node(frame)
        .map(|n| n.children.as_slice())
        .unwrap_or_default()
        .iter()
        .filter_map(|c| doc.node(*c))
        .filter(|c| c.visible && c.scroll_position != ScrollPosition::Scrolls)
        .filter_map(|c| Some((c.id, doc.world_bounds(c.id)?, c.scroll_position == ScrollPosition::Sticky)))
        .filter(|(_, r, _)| {
            let seen = r.intersect(area);
            seen.width() > 0.0 && seen.height() > 0.0
        })
        .collect()
}

/// Where one export's pictures come from and go.
struct Pics<'a> {
    cache: &'a mut ScreenCache,
    kept: &'a mut HashMap<PicKey, (Document, String)>,
    assets: &'a mut dyn Assets,
}

impl Pics<'_> {
    fn of(&mut self, doc: &Document, id: NodeId, scale: f64) -> Result<String> {
        self.tagged(doc, id, scale, 0)
    }

    /// `id`'s picture showing look `tag` (see [`PicKey`]).
    fn tagged(&mut self, doc: &Document, id: NodeId, scale: f64, tag: u64) -> Result<String> {
        self.cache.picture(self.kept, doc, (id, scale, tag), self.assets)
    }

    /// `frame`'s picture as `shot` says: without its pinned layers (drawn on their own) and the
    /// fills that play as videos, its blank layers and `more` keeping their room in the layout but
    /// drawn on their own; look `tag` (see [`PicKey`]).
    fn shot(&mut self, doc: &Document, frame: NodeId, shot: &smart::Shot, more: &[NodeId], tag: u64) -> Result<String> {
        if shot.pinned.is_empty() && shot.hide.is_empty() && shot.blank.is_empty() && more.is_empty() {
            return self.tagged(doc, frame, shot.scale, tag);
        }
        let mut under = doc.clone();
        for id in shot.blank.iter().chain(more) {
            under.get_mut(*id)?.opacity = 0.0;
        }
        for c in &shot.pinned {
            under.get_mut(*c)?.visible = false;
        }
        for (id, k) in &shot.hide {
            if let Some(p) = under.get_mut(*id)?.fills.get_mut(*k) {
                p.visible = false;
            }
        }
        self.tagged(&under, frame, shot.scale, tag)
    }
}

/// Where a screen's layers go: its frame and area, its pinned layers, the frames that scroll in
/// it and its interactive components.
struct Placed<'a> {
    frame: NodeId,
    area: Rect,
    pinned: &'a [Pinned],
    boxes: &'a [boxes::ScrollBox],
    holders: &'a [states::Holder],
}

/// A screen's hotspot links: on the screen, under its boxes that scroll (the layers round them),
/// and in each pinned layer and each box that scrolls.
struct ScreenLinks {
    screen: String,
    under: String,
    pinned: Vec<String>,
    boxed: Vec<String>,
}

/// The hotspot links of a screen, each placed where its layer is drawn: in a pinned layer, in a
/// box that scrolls (cut to its content) or on the screen (cut to its picture).
fn screen_links(doc: &Document, placed: &Placed, cx: &mut states::Linking) -> Result<ScreenLinks> {
    let mut out = ScreenLinks {
        screen: String::new(),
        under: String::new(),
        pinned: vec![String::new(); placed.pinned.len()],
        boxed: vec![String::new(); placed.boxes.len()],
    };
    // A frame that scrolls clips its content to what it shows: its layers' links come from the
    // frame grown to all of its content, so the ones scrolled out of view are there too.
    let mut spots: Vec<(NodeId, Rect, Option<usize>)> = crate::proto_run::hotspots(doc, placed.frame)
        .into_iter()
        .filter(|(node, _)| !placed.boxes.iter().any(|b| doc.is_ancestor(b.id, *node)))
        .map(|(node, r)| (node, r, None))
        .collect();
    for (k, b) in placed.boxes.iter().enumerate() {
        let grown = boxes::grown(doc, b)?;
        spots.extend(crate::proto_run::hotspots(&grown, b.id).into_iter().filter(|(node, _)| *node != b.id).map(|(node, r)| (node, r, Some(k))));
    }
    for (node, r, boxed) in spots {
        if states::in_holder(doc, placed.holders, node) {
            continue;
        }
        let pin = placed.pinned.iter().position(|(c, ..)| node == *c || doc.is_ancestor(*c, node));
        let (into, base) = match (pin, boxed) {
            (Some(k), _) => (&mut out.pinned[k], placed.pinned[k].1),
            (None, Some(k)) => (&mut out.boxed[k], placed.boxes[k].content),
            (None, None) if placed.boxes.iter().any(|b| b.id == node || doc.is_ancestor(node, b.id)) => (&mut out.under, placed.area),
            (None, None) => (&mut out.screen, placed.area),
        };
        // Layers past what's drawn (a frame that doesn't clip its content) have nothing there:
        // their links stay inside it, so they don't stretch what scrolls.
        let r = r.intersect(if boxed.is_some() && pin.is_none() { base } else { placed.area });
        if !(r.width() > 0.0 && r.height() > 0.0) {
            continue;
        }
        let (links, drag_way, waits) = links_of(doc, node, cx.index, cx.programs, cx.motions, cx.left_out);
        if links.is_empty() {
            continue;
        }
        let attrs = hotspot_attrs(&links, drag_way, cx.programs.groups, cx.motions) + &waits;
        let pct = |v: f64, of: f64| v / of * 100.0;
        let _ = write!(
            into,
            "<a{attrs} aria-label=\"{}\" style=\"left:{:.3}%;top:{:.3}%;width:{:.3}%;height:{:.3}%\"></a>",
            attr_escape(&doc.get(node)?.name),
            pct(r.x0 - base.x0, base.width()),
            pct(r.y0 - base.y0, base.height()),
            pct(r.width(), base.width()),
            pct(r.height(), base.height())
        );
    }
    Ok(out)
}

/// The pinned layers of a screen showing `area`, each a picture with its text and its `links`
/// (placed in it), and whether any has text.
fn pinned_html(
    pics: &mut Pics,
    doc: &Document,
    pinned: &[Pinned],
    links: Vec<String>,
    area: Rect,
    scale: f64,
    budget: &mut Words,
) -> Result<(String, bool)> {
    let mut out = String::new();
    let mut texts = false;
    let pct = |v: f64, of: f64| v / of * 100.0;
    for ((c, r, sticky), links) in pinned.iter().zip(links) {
        let src = pics.of(doc, *c, scale)?;
        let words = text_spans(doc, *c, &[], *r, budget);
        texts |= !words.is_empty();
        // The browser keeps the layer in place as it scrolls (`position: sticky`), so it never
        // trails the scroll as a script moving it would. It sticks inside a box from its place
        // reaching a whole screen further right and down (clipped by the screen), so it has room
        // to stay put however far the screen scrolls.
        let (w, h) = (pct(r.width(), area.width()), pct(r.height(), area.height()));
        let _ = write!(
            out,
            "<div class=\"pw\" style=\"left:{:.3}%;top:{:.3}%;width:{:.3}%;height:{:.3}%\"><div class=\"p\" data-pin=\"{}\" style=\"width:{:.3}%;height:{:.3}%\"><img alt=\"\" src=\"{}\">{words}{links}</div></div>",
            pct(r.x0 - area.x0, area.width()),
            pct(r.y0 - area.y0, area.height()),
            w + 100.0,
            h + 100.0,
            if *sticky { "sticky" } else { "fixed" },
            w / (w + 100.0) * 100.0,
            h / (h + 100.0) * 100.0,
            attr_escape(&src)
        );
    }
    Ok((out, texts))
}

/// The lines of the visible text layers under `root` (but not under `skip`), as transparent spans
/// placed in `base` (percentages of it), for people to select, copy and search. Text that is turned
/// or on a path stays a picture only.
/// What a page's text may still hold: the lines of selectable text left, and the text layers that
/// show variables the prototype changes.
struct Words<'a> {
    left: usize,
    live: &'a live::Live,
}

fn text_spans(doc: &Document, root: NodeId, skip: &[NodeId], base: Rect, budget: &mut Words) -> String {
    let mut out = String::new();
    let mut shows = String::new();
    let mut stack: Vec<NodeId> = doc.node(root).map(|n| n.children.iter().rev().copied().collect()).unwrap_or_default();
    let pct = |v: f64, of: f64| v / of * 100.0;
    while let Some(id) = stack.pop() {
        let Some(n) = doc.node(id) else { continue };
        if !n.visible || n.opacity <= 0.001 || skip.contains(&id) {
            continue;
        }
        stack.extend(n.children.iter().rev().copied());
        let NodeKind::Text(t) = &n.kind else { continue };
        if let Some(v) = budget.live.get(&id) {
            shows.extend(live::span(doc, id, v, base));
            continue;
        }
        let Some((layout, dy)) = figcraft_text::layout_node(n) else { continue };
        let [a, b, c, d, e, f] = doc.world_transform(id).as_coeffs();
        if t.path.is_some() || b.abs() > 1e-6 || c.abs() > 1e-6 || a <= 0.0 || d <= 0.0 {
            continue;
        }
        let chars: Vec<char> = t.characters.chars().collect();
        for line in &layout.lines {
            if budget.left == 0 {
                break;
            }
            let text: String = chars.get(line.char_start..line.char_end.min(chars.len())).unwrap_or_default().iter().collect();
            let text = text.trim_end_matches(['\n', '\r', '\u{2028}', '\u{2029}']);
            if text.trim().is_empty() || line.height <= 0.0 || line.width <= 0.0 {
                continue;
            }
            let r = Rect::new(a * line.x + e, d * (line.top + dy) + f, a * (line.x + line.width) + e, d * (line.top + dy + line.height) + f);
            let seen = r.intersect(base);
            if seen.width() <= 0.0 || seen.height() <= 0.0 {
                continue;
            }
            budget.left -= 1;
            let _ = write!(
                out,
                "<span data-k=\"{:.3}\" style=\"left:{:.3}%;top:{:.3}%;width:{:.3}%;height:{:.3}%\">{}</span>",
                (t.style.font_size / line.height).clamp(0.3, 1.5),
                pct(r.x0 - base.x0, base.width()),
                pct(r.y0 - base.y0, base.height()),
                pct(r.width(), base.width()),
                pct(r.height(), base.height()),
                attr_escape(text)
            );
        }
    }
    // Text that shows variables stays through screen changes, as the pictures do.
    let shows = if shows.is_empty() { shows } else { format!("<div class=\"vx\">{shows}</div>") };
    if out.is_empty() { shows } else { format!("<div class=\"tx\">{out}</div>{shows}") }
}

/// Longest image side: big desktop frames export below 2x rather than as huge files.
const MAX_SIDE: f64 = 8192.0;

/// Screen links mark the history entry they make, so Back never leaves the prototype for the page
/// it was opened from (that entry, and a `#s…` URL followed from elsewhere, carry no mark). The mark
/// counts the entries and names the link's transition class (`data-t`) and its reverse (`data-r`):
/// a screen change to a later entry plays the transition of the entry reached, to an earlier one
/// the reverse of the entry left. While one plays, the body has the transition's class (`t3`), the
/// screen left is `out` and the screen shown `in`; `from` puts them where it starts for one style
/// pass. What moves is each screen's `.m`: its image, or the box a scrolling screen scrolls in
/// (keeping its scroll position). As in the player, both screens move inside the box of the
/// screen shown: it clips its own image, and the screen left is clipped to that box through `--clip` (a dissolve shows both whole).
/// Both screens' hotspots are hidden while it plays (no click or focus on a link that isn't
/// where it is drawn), and come back when it ends or another change cuts it short. Viewers who ask
/// for reduced motion get instant changes.
///
/// Each time a screen shows, its After delay links start their timers (`arm`), counted from then.
/// Following a link cancels them at once (`stop`), and a timer only acts while its own screen
/// still shows and no screen change came in between (`g`), so a timer due in the same moment
/// can't follow a link of the screen that just went away. Long delays wait in steps the browser's
/// timer can hold. A delayed link is followed as a click on it, and changes screens instantly: a
/// screen link carries no transition, and the screen change a delayed Back makes (`q`) skips the
/// reverse of the entry it leaves. A new tab the browser blocks without a click shows the link
/// instead, for the viewer to click. A history entry the script didn't arm itself (`on` holds the one it did, none after a
/// cancel) arms its screen when it shows, also when it shows the same screen as the last, as the
/// start screen's entries with and without a fragment do. Leaving the page (a link in the same
/// tab) cancels the timers; when the browser brings the page back from its cache, the screen's
/// delays count again from then.
///
/// Hotspots' `data-enter` and `data-leave` links (`#s…`, `back` or a web link, `-blank` for a new
/// tab, `-t` and `-r` for a screen link's transition classes) and `data-hover` screens follow the
/// pointer by position, as in the player: every hotspot of the screen shown under the pointer
/// (`inside`, top-most first) enters and leaves, and the top-most one that hovers shows its screen
/// (class `hov`) while the pointer stays where it was. They take no clicks (see the style), so a
/// click reaches the top-most clicking hotspot below them. A screen change forgets what the pointer
/// was over without leaving it; only a hotspot hidden under its own hover screen leaves, once the
/// pointer leaves its place or the window. Touch can't hover, and the pointer acts on nothing while
/// a transition plays. `go` says whether it did anything: a Back with nowhere to go doesn't stop
/// the pointer's other triggers, as in the player. A link to the screen under a hover screen just
/// ends the hover, and Back on a hover screen (clicked or not) returns to the screen it was shown
/// over, as the player does; a screen change from a hover screen plays from it. On a scrolling
/// screen a hotspot counts only where it is in view, and scrolling under a still pointer enters
/// and leaves hotspots as moving it would. A hover screen is no screen change: the delays of the
/// screen under it keep counting, and one that runs out ends the hover first.
///
/// Screens list the sections around them (`data-g`), and `last` keeps the screen shown last in each
/// section: a link to a section (its `data-g`, `data-enter-g` and so on) opens that screen, else
/// the section's first (the link's own screen). A hover screen counts as shown, as in the player.
const NAV_SCRIPT: &str = include_str!("export_html/runtime/nav.js");

/// Variables and conditionals (`run`), as the player runs them: a hotspot's `data-run` (a click),
/// `data-down-run` and `data-up-run` (its mouse down and mouse up), `data-enter-run`,
/// `data-leave-run` and `data-hover-run`, and a delay's `data-run`, name a program of `P`, whose
/// `a` lists its actions in order: `set` a variable to a value `v` or expression `e`, `mode` (a
/// collection and the mode it switches to), `if` (blocks of a condition, or null for else, and their
/// actions) and `go` (a link as `go` takes it, with its `t`, `r`, `g` and `nt`). Of its links, the
/// first that does something acts. `V` holds the variables the programs read and set: collection
/// `c`, type `k` and the value per mode `v` (`{a}` an alias, null a colour); setting one sets it in
/// every mode. `C` holds collections: default mode `d` and modes `n` (id, name). `M` holds the modes
/// set variable mode chose; a program's layer reads a collection in the mode chosen inside its
/// top-level frame (`f`), else in `M`, else in the mode its frame or page chose (`b`). Expressions
/// (`v` a literal, `r` a variable, `mo` a collection's mode name, `im` a variable in a mode, `o` and
/// `a` an operator and its arguments) evaluate as `proto.evaluate` does: undefined is no value.
const VAR_SCRIPT: &str = include_str!("export_html/runtime/vars.js");

/// What set variable and set variable mode can't change in the page.
const COLOURS: &str = "colours mixed or made see-through in variables and expressions (they give no value in the page)";
const SHOWN_OVERLAYS: &str = "overlays opened or closed while hovering or pressing";
const SHOWN_VIDEOS: &str = "video actions while hovering or pressing";
/// Overlays: opened, swapped and closed by the page's script (`OV`, see the file).
const OVERLAY_SCRIPT: &str = include_str!("export_html/runtime/overlay.js");
/// Videos: started, stopped and acted on by the page's script (see the file).
const VIDEO_SCRIPT: &str = include_str!("export_html/runtime/video.js");
const HOVER_LINKS: &str = "back and open link while hovering (it shows a frame)";
const POINTER_TABS: &str = "new tabs from mouse enter or leave (where browsers block them as pop-ups, the link opens in the prototype's tab)";
const PRESS_LINKS: &str = "back and open link while pressing (it shows a frame)";
const DRAG_TABS: &str = "new tabs from a drag (where browsers block them as pop-ups, the link opens in the prototype's tab)";

/// The trigger a hotspot's link answers to in the exported page.
#[derive(Clone, Copy, PartialEq)]
enum On {
    Click,
    Enter,
    Leave,
    Hover,
    Drag,
    Press,
}

impl On {
    fn of(t: &Trigger) -> Option<On> {
        match t {
            Trigger::OnClick | Trigger::MouseDown | Trigger::MouseUp => Some(On::Click),
            Trigger::MouseEnter => Some(On::Enter),
            Trigger::MouseLeave => Some(On::Leave),
            Trigger::OnHover => Some(On::Hover),
            Trigger::OnDrag => Some(On::Drag),
            Trigger::OnPress => Some(On::Press),
            _ => None,
        }
    }

    /// The name of the `data-` attribute holding the link (clicks use `href`).
    fn attr(self) -> &'static str {
        match self {
            On::Click => "href",
            On::Enter => "enter",
            On::Leave => "leave",
            On::Hover => "hover",
            On::Drag => "drag",
            On::Press => "press",
        }
    }

    fn name(self) -> &'static str {
        match self {
            On::Click => "a click",
            On::Enter => "a mouse enter",
            On::Leave => "a mouse leave",
            On::Hover => "a while hovering",
            On::Drag => "an on drag",
            On::Press => "a while pressing",
        }
    }

    /// While hovering and while pressing show a screen over the current one for as long as they
    /// last: navigate only, at once.
    fn shows(self) -> bool {
        matches!(self, On::Hover | On::Press)
    }

    /// What the page leaves out of a trigger that shows a screen: back and open link.
    fn shown_left_out(self) -> &'static str {
        if self == On::Press { PRESS_LINKS } else { HOVER_LINKS }
    }
}

/// How a navigate link changes screens: its transition, duration (ms) and easing.
type Motion = (Transition, u32, Easing);

/// What one hotspot does in the exported page. A link to a screen keeps how it plays and the
/// section it goes to, if any (which may open another of that section's screens).
enum Link {
    Screen(usize, Motion, Option<NodeId>),
    Back,
    Url {
        url: String,
        new_tab: bool,
    },
    /// Program `P[k]` of the page's script: actions that set variables or branch (see `VAR_SCRIPT`).
    Run(usize),
    /// A click whose mouse down, mouse up or click sets variables or branches: the programs each
    /// runs, on the press, the release and the click.
    Press {
        down: Option<usize>,
        up: Option<usize>,
        click: Option<usize>,
    },
    /// Open or swap overlay `OV[k]` of the page's script (see `runtime/overlay.js`).
    Overlay(usize),
    /// What the page's script's `go` does with this target (a video action: `vid:…`).
    Go(String),
    /// Close the top overlay.
    Close,
}

/// What the page leaves out of a new tab trigger `on` opens: the script opens it without a click,
/// which browsers may block as a pop-up. None for a click (and the triggers that open no links).
fn pointer_tabs(on: On) -> Option<&'static str> {
    match on {
        On::Enter | On::Leave => Some(POINTER_TABS),
        On::Drag => Some(DRAG_TABS),
        On::Click | On::Hover | On::Press => None,
    }
}

/// The programs of the page's script, and the variables and collections they read and set.
struct Programs<'a> {
    groups: &'a HashMap<NodeId, usize>,
    list: Vec<Value>,
    vars: BTreeSet<String>,
    colls: BTreeSet<String>,
    media: Media,
}

/// What links reach besides screens: the overlays the page opens or swaps in (`OV`), the layers
/// that play a video, with their element's id, and the variants of interactive components.
#[derive(Default)]
struct Media {
    overlays: Vec<Value>,
    videos: HashMap<NodeId, String>,
    /// The variants the page's script shows, by instance and variant (see `states.rs`).
    states: HashMap<(NodeId, NodeId), String>,
    /// The layer whose interactions links are being made for.
    from: Option<NodeId>,
    /// The smart animate links between screens.
    smart: Vec<smart::Edge>,
    /// The interactive component and variant whose links are being made, if any.
    in_state: Option<(String, usize)>,
    /// The smart animate changes between variants: component, from, to, and timing.
    variant_smart: Vec<(String, usize, usize, u32, Easing)>,
    /// Their sprites, keyed `<component>:<from>><to>` (the script's `SV`).
    sv: serde_json::Map<String, Value>,
    /// The frames that scroll inside screens: each one's element id and content (see `boxes.rs`).
    boxes: HashMap<NodeId, (String, Rect)>,
}

/// Whether actions set variables or branch (only the page's script can run them).
fn has_vars(actions: &[Action]) -> bool {
    actions.iter().any(|a| matches!(a, Action::SetVariable { .. } | Action::SetVariableMode { .. } | Action::Conditional { .. }))
}

impl Programs<'_> {
    /// Add the program running the actions of interaction `it` on layer `node`, for trigger `on`
    /// (None: after a delay), and return its number and the most links one run of it meets.
    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        doc: &Document,
        node: NodeId,
        it: &Interaction,
        on: Option<On>,
        index: &HashMap<NodeId, usize>,
        motions: &mut Vec<(String, String)>,
        left_out: &mut BTreeSet<String>,
    ) -> (usize, usize) {
        self.media.from = Some(node);
        let ops = self.ops(doc, it, &it.actions, on, index, motions, left_out, 0);
        let links = links_in(&ops);
        let (fixed, base) = mode_sources(doc, node);
        self.list.push(json!({"a": ops, "f": fixed, "b": base}));
        (self.list.len() - 1, links)
    }

    /// The program steps of `actions` (of interaction `it`), `depth` conditionals deep.
    #[allow(clippy::too_many_arguments)]
    fn ops(
        &mut self,
        doc: &Document,
        it: &Interaction,
        actions: &[Action],
        on: Option<On>,
        index: &HashMap<NodeId, usize>,
        motions: &mut Vec<(String, String)>,
        left_out: &mut BTreeSet<String>,
        depth: usize,
    ) -> Vec<Value> {
        let mut out = Vec::new();
        for a in actions {
            match a {
                Action::SetVariable { variable, value, expr } => {
                    let Some(v) = doc.variables.get_by_id(variable) else { continue };
                    let (id, kind) = (v.id.clone(), v.kind);
                    let step = match expr {
                        Some(e) => json!({"set": id, "e": self.expr(doc, e, left_out, 0)}),
                        None => match crate::proto_run::literal(kind, value) {
                            Some(l) => json!({"set": id, "v": plain(&l)}),
                            None => continue,
                        },
                    };
                    self.vars.insert(id);
                    out.push(step);
                }
                Action::SetVariableMode { collection, mode } => {
                    let Some(c) = doc.variables.collection_by_id(collection).filter(|c| c.mode_by_id(mode).is_some()) else { continue };
                    self.colls.insert(c.id.clone());
                    out.push(json!({"mode": [c.id, mode]}));
                }
                Action::Conditional { blocks } => {
                    if depth >= MAX_ACTION_DEPTH {
                        continue;
                    }
                    let mut list = Vec::new();
                    for b in blocks {
                        let cond = b.condition.as_ref().map(|c| self.expr(doc, c, left_out, 0));
                        list.push(json!([cond, self.ops(doc, it, &b.actions, on, index, motions, left_out, depth + 1)]));
                    }
                    out.push(json!({"if": list}));
                }
                Action::Back | Action::OpenUrl { .. } if on.is_some_and(On::shows) => {
                    left_out.insert(on.map_or(HOVER_LINKS, On::shown_left_out).into());
                }
                Action::OpenOverlay { .. } | Action::SwapOverlay { .. } | Action::CloseOverlay if on.is_some_and(On::shows) => {
                    left_out.insert(SHOWN_OVERLAYS.into());
                }
                Action::Video { .. } if on.is_some_and(On::shows) => {
                    left_out.insert(SHOWN_VIDEOS.into());
                }
                Action::ChangeTo { .. } if on.is_some_and(On::shows) => {
                    left_out.insert("change to while hovering or pressing in a trigger that sets variables".into());
                }
                // While hovering and while pressing show their frame, with its transition (and
                // the reverse as they end).
                Action::Navigate { .. } if on.is_some_and(On::shows) => {
                    if let Some(link) = action_link(doc, it, a, index, &mut self.media, left_out) {
                        out.push(self.link_op(&link, motions));
                    }
                }
                _ => {
                    if let Some(tabs) = on.and_then(pointer_tabs)
                        && matches!(a, Action::OpenUrl { url, new_tab: true } if is_web_link(url))
                    {
                        left_out.insert(tabs.into());
                    }
                    if let Some(link) = action_link(doc, it, a, index, &mut self.media, left_out) {
                        out.push(self.link_op(&link, motions));
                    }
                }
            }
        }
        out
    }

    /// A link as a `go` step, with what the script's `go` takes besides it.
    fn link_op(&self, link: &Link, motions: &mut Vec<(String, String)>) -> Value {
        match link {
            Link::Screen(j, (tr, ms, easing), section) => {
                let mut op = json!({"go": format!("#s{j}")});
                for (attr, tr) in [("t", *tr), ("r", tr.reversed())] {
                    if tr != Transition::Instant {
                        op[attr] = json!(motion_class(motions, tr, *ms, *easing).to_string());
                    }
                }
                if let Some(g) = section.and_then(|g| self.groups.get(&g)) {
                    op["g"] = json!(g.to_string());
                }
                op
            }
            Link::Back => json!({"go": "back"}),
            Link::Url { url, new_tab } => {
                let mut op = json!({"go": url});
                if *new_tab {
                    op["nt"] = json!(1);
                }
                op
            }
            Link::Overlay(k) => json!({"go": format!("ov:{k}")}),
            Link::Go(t) => json!({"go": t}),
            Link::Close => json!({"go": "close"}),
            Link::Run(_) | Link::Press { .. } => Value::Null,
        }
    }

    /// An expression as the script evaluates it, noting the variables and collections it reads.
    fn expr(&mut self, doc: &Document, e: &Expr, left_out: &mut BTreeSet<String>, depth: usize) -> Value {
        if depth > MAX_EXPR_DEPTH {
            return json!({"v": null});
        }
        match e {
            Expr::Value(VariableValue::Alias(id)) => {
                self.read(doc, id, left_out);
                json!({"r": id})
            }
            Expr::Value(v @ (VariableValue::Number(_) | VariableValue::String(_) | VariableValue::Boolean(_) | VariableValue::Color(_))) => {
                json!({"v": plain(v)})
            }
            Expr::Value(_) => {
                left_out.insert(COLOURS.into());
                json!({"v": null})
            }
            Expr::Mode { collection } => {
                self.colls.insert(collection.clone());
                json!({"mo": collection})
            }
            Expr::InMode { variable, mode } => {
                self.read(doc, variable, left_out);
                json!({"im": [variable, mode]})
            }
            Expr::Op { op, args } => {
                let args: Vec<Value> = args.iter().map(|a| self.expr(doc, a, left_out, depth + 1)).collect();
                json!({"o": op, "a": args})
            }
        }
    }

    /// Note that an expression reads variable `id`.
    fn read(&mut self, doc: &Document, id: &str, left_out: &mut BTreeSet<String>) {
        if doc
            .variables
            .get_by_id(id)
            .is_some_and(|v| v.values.values().any(|x| matches!(x, VariableValue::ColorAlpha { .. } | VariableValue::ColorMix { .. })))
        {
            left_out.insert(COLOURS.into());
        }
        self.vars.insert(id.to_string());
    }

    /// The script's data and what runs it: `P`, and `V` and `C` with every variable the programs
    /// reach through aliases. Empty without programs.
    fn script(&self, doc: &Document) -> String {
        if self.list.is_empty() {
            return String::new();
        }
        let vars = &doc.variables;
        let (mut todo, mut colls) = (self.vars.iter().cloned().collect::<Vec<_>>(), self.colls.clone());
        let mut out = serde_json::Map::new();
        while let Some(id) = todo.pop() {
            let Some(v) = vars.get_by_id(&id).filter(|_| !out.contains_key(&id)) else { continue };
            colls.insert(v.collection.clone());
            let values: Vec<Value> = v
                .values
                .iter()
                .map(|(m, x)| {
                    if let VariableValue::Alias(a) = x {
                        todo.push(a.clone());
                    }
                    json!([m, plain(x)])
                })
                .collect();
            let kind = match v.kind {
                VariableType::Number => "number",
                VariableType::String => "string",
                VariableType::Boolean => "boolean",
                VariableType::Color => "color",
                VariableType::Easing => "easing",
            };
            out.insert(id, json!({"c": v.collection, "k": kind, "v": values}));
        }
        let collections: serde_json::Map<String, Value> = colls
            .iter()
            .filter_map(|c| vars.collection_by_id(c))
            .map(|c| (c.id.clone(), json!({"d": c.default_mode(), "n": c.modes.iter().map(|m| json!([m.id, m.name])).collect::<Vec<_>>()})))
            .collect();
        format!(
            "const P={},V={},C={};{VAR_SCRIPT}",
            script_json(&Value::Array(self.list.clone())),
            script_json(&Value::Object(out)),
            script_json(&Value::Object(collections))
        )
    }
}

/// A value the script holds: numbers, text and booleans as they are, a colour as its hex, an alias
/// as `{a}`, a colour mixed or made see-through as null.
fn plain(v: &VariableValue) -> Value {
    match v {
        VariableValue::Color(c) => json!(c.to_css_hex()),
        VariableValue::Number(n) if n.is_finite() => json!(n),
        VariableValue::String(s) => json!(s),
        VariableValue::Boolean(b) => json!(b),
        VariableValue::Alias(a) => json!({"a": a}),
        _ => Value::Null,
    }
}

/// JSON that is safe inside a `<script>`: no `</script>` or `<!--` in its text.
fn script_json(v: &Value) -> String {
    v.to_string().replace('<', "\\u003c").replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029")
}

/// The most links one run of program steps `ops` meets: each link, and the most of any block of a
/// conditional.
fn links_in(ops: &[Value]) -> usize {
    ops.iter()
        .map(|o| match (o.get("go"), o.get("if").and_then(Value::as_array)) {
            (Some(_), _) => 1,
            (_, Some(blocks)) => blocks.iter().map(|b| b.get(1).and_then(Value::as_array).map_or(0, |a| links_in(a))).max().unwrap_or(0),
            _ => 0,
        })
        .sum()
}

/// The modes `node` reads variables in, as the player has them, `(fixed, base)`: those chosen
/// inside its top-level frame or by an instance's main component, which set variable mode doesn't
/// change, and those its top-level frame or its page chose, which it does.
fn mode_sources(doc: &Document, node: NodeId) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
    let page = doc.page_of(node);
    let mut chain = doc.ancestors(node);
    chain.reverse();
    chain.push(node);
    let mut out: BTreeMap<String, (String, bool)> = BTreeMap::new();
    for a in chain {
        let Some(n) = doc.node(a) else { continue };
        if let NodeKind::Instance { component, .. } = &n.kind
            && let Some(main) = doc.node(*component)
        {
            out.extend(main.var_modes.iter().map(|(k, v)| (k.clone(), (v.clone(), false))));
        }
        let base = page.is_some() && (Some(a) == page || n.parent == page);
        out.extend(n.var_modes.iter().map(|(k, v)| (k.clone(), (v.clone(), base))));
    }
    let (base, fixed): (BTreeMap<_, _>, BTreeMap<_, _>) = out.into_iter().partition(|(_, (_, b))| *b);
    let strip = |m: BTreeMap<String, (String, bool)>| m.into_iter().map(|(k, (v, _))| (k, v)).collect();
    (strip(fixed), strip(base))
}

/// The layers on `page` that the screens' interactions open as overlays but that aren't top-level
/// frames there (a dialog kept inside a screen): each becomes a screen of its own, drawn alone as
/// the player shows it, shown even when hidden on the canvas.
fn nested_overlays(doc: &mut Document, page: NodeId, frames: &[(NodeId, Rect)]) -> Vec<(NodeId, Rect)> {
    let mut seen: BTreeSet<NodeId> = frames.iter().map(|(f, _)| *f).collect();
    let mut out = Vec::new();
    let mut next = 0;
    let mut roots: Vec<NodeId> = frames.iter().map(|(f, _)| *f).collect();
    // An overlay's own layers may open further overlays.
    while next < roots.len() {
        let root = roots[next];
        next += 1;
        let mut dests = Vec::new();
        for node in doc.subtree(root) {
            let Some(n) = doc.node(node) else { continue };
            for it in &n.interactions {
                for a in figcraft_doc::proto::walk(&it.actions) {
                    if let Action::OpenOverlay { dest, .. } | Action::SwapOverlay { dest } = a {
                        dests.push(*dest);
                    }
                }
            }
        }
        for dest in dests {
            let on_page = doc.ancestors(dest).contains(&page);
            if !on_page || !seen.insert(dest) {
                continue;
            }
            if let Ok(n) = doc.get_mut(dest) {
                n.visible = true;
            }
            if let Some(b) = doc.world_bounds(dest).filter(|b| b.width() > 0.0 && b.height() > 0.0) {
                out.push((dest, b));
                roots.push(dest);
            }
        }
    }
    out
}

/// The screen a prototype page of `page` starts on: the start of its first flow whose start is a
/// screen, else its first visible top-level frame with a size; and whether a flow chose it. None
/// when the page has no screens.
pub fn prototype_start(doc: &Document, page: NodeId) -> Option<(NodeId, bool)> {
    let frames: Vec<NodeId> = doc
        .top_frames(page)
        .into_iter()
        .filter(|f| std::iter::once(*f).chain(doc.ancestors(*f)).all(|a| doc.node(a).is_some_and(|n| n.visible)))
        .filter(|f| doc.world_bounds(*f).is_some_and(|b| b.width() > 0.0 && b.height() > 0.0))
        .collect();
    let NodeKind::Page { flows, .. } = &doc.node(page)?.kind else { return None };
    let flow = flows.iter().find_map(|f| doc.top_level_frame(f.start).filter(|t| frames.contains(t)));
    flow.map(|f| (f, true)).or_else(|| frames.first().map(|f| (*f, false)))
}

/// The HTML for every visible top-level frame of `page`, starting at its first flow (else its first
/// frame), and what the export left out. Errors when the page has no visible frames.
fn prototype_html(
    doc: &Document,
    page: NodeId,
    layout: Layout,
    assets: &mut dyn Assets,
    cache: &mut ScreenCache,
) -> Result<(String, usize, Vec<String>)> {
    let cmd = "file.exportPrototypeHtml";
    let mut doc = doc.in_srgb().into_owned();
    // Instances play their main component's interactions, as in the player.
    crate::proto_run::play_interactions(&mut doc);
    // Zero-size frames have no image, so they are not screens: nothing may start on or link to them.
    let frames: Vec<(NodeId, Rect)> = doc
        .top_frames(page)
        .into_iter()
        .filter(|f| std::iter::once(*f).chain(doc.ancestors(*f)).all(|a| doc.node(a).is_some_and(|n| n.visible)))
        .filter_map(|f| doc.world_bounds(f).filter(|b| b.width() > 0.0 && b.height() > 0.0).map(|b| (f, b)))
        .collect();
    if frames.is_empty() {
        return Err(EngineError::Disabled(cmd.into(), "the page has no visible frames with a size".into()));
    }
    let tops = frames.len();
    let mut frames = frames;
    frames.extend(nested_overlays(&mut doc, page, &frames));
    let index: HashMap<NodeId, usize> = frames.iter().enumerate().map(|(i, (f, _))| (*f, i)).collect();
    let (background, flows, device, settings) = match &doc.get(page)?.kind {
        NodeKind::Page { prototype, flows, .. } => (prototype.background, flows.clone(), prototype.device(), prototype.clone()),
        _ => return Err(bad(cmd, "`page` is not a page")),
    };
    // The device view needs a device; without one the page fits the window.
    let layout = if layout == Layout::Device && device.is_none() { Layout::Fit } else { layout };
    // A responsive prototype's screens take the device's screen size, as in the player.
    if layout == Layout::Device
        && settings.responsive
        && let Some(d) = &device
    {
        for (f, _) in frames.iter().take(tops) {
            crate::cmd::proto::respond(&mut doc, *f, (d.width, d.height));
        }
    }
    let frames: Vec<(NodeId, Rect)> = frames.into_iter().map(|(f, b)| (f, doc.world_bounds(f).unwrap_or(b))).collect();
    let mut left_out = BTreeSet::new();
    // Text that shows variables the prototype changes is HTML text, out of the pictures.
    let (live, var_layers) = live::live_text(&mut doc, &frames.iter().map(|(f, _)| *f).collect::<Vec<_>>(), &mut left_out);
    let start = flows.iter().find_map(|f| doc.top_level_frame(f.start).and_then(|t| index.get(&t).copied())).unwrap_or(0);
    // The sections around each screen, numbered in the order they're met; the page's script keeps
    // the screen shown last in each of them.
    let mut groups: HashMap<NodeId, usize> = HashMap::new();
    let screen_groups: Vec<Vec<usize>> = frames
        .iter()
        .map(|(f, _)| {
            doc.ancestors(*f)
                .into_iter()
                .filter(|a| doc.node(*a).is_some_and(|n| matches!(n.kind, NodeKind::Section { .. })))
                .map(|a| {
                    let next = groups.len();
                    *groups.entry(a).or_insert(next)
                })
                .collect()
        })
        .collect();
    let mut any_pinned = false;
    let mut any_text = false;
    let mut budget = Words { left: MAX_TEXT_LINES, live: &live };
    let mut screens = Vec::with_capacity(frames.len());
    // Each transition the links play: the key that tells it apart, and its CSS rules.
    let mut motions: Vec<(String, String)> = Vec::new();
    let media = Media { videos: video::video_ids(&doc, &frames), ..Media::default() };
    let mut programs = Programs {
        groups: &groups,
        list: Vec::new(),
        vars: live
            .values()
            .flat_map(|t| std::iter::once(t.var.clone()).chain(t.colour.clone()))
            .chain(var_layers.values().map(|l| l.var.clone()))
            .collect(),
        colls: BTreeSet::new(),
        media,
    };
    let mut any_video = false;
    let mut any_states = false;
    let mut any_keys = false;
    // How each screen was drawn, for the smart animate sprites.
    let mut shots: Vec<smart::Shot> = Vec::with_capacity(frames.len());
    let mut holder_count = 0;
    let mut box_count = 0;
    let mut kept: HashMap<PicKey, (Document, String)> = HashMap::new();
    cache.drawn = 0;
    for (i, &(frame, mut area)) in frames.iter().enumerate() {
        // A scrolling screen shows `view` of its content: the frame grows to the content, so its
        // image and hotspots cover all of it, and the box it scrolls in has the size of `view`.
        let scroll = scroll_area(&doc, frame, device.as_ref());
        if let Some((_, (cw, ch))) = scroll {
            let n = doc.get_mut(frame)?;
            (n.width, n.height) = (cw, ch);
            area = doc.world_bounds(frame).unwrap_or(area);
        }
        // In the fill layout the window scrolls the whole content: no box of its own.
        let scroll = scroll.filter(|_| layout != Layout::Fill);
        // Fixed and sticky layers are drawn on their own, over a picture of the rest, and moved by
        // the page's script as the screen scrolls.
        let pinned = pinned_of(&doc, frame, area);
        // The links on each pinned layer, placed in it so they move with it.
        let scale = (MAX_SIDE / area.width().max(area.height())).min(2.0);
        // Video fills play in elements over the picture, which is drawn without them.
        let (video_tags, playing) = video::screen_videos(&doc, frame, &pinned, area, &programs.media.videos, &mut *assets, &mut left_out)?;
        any_video |= !playing.is_empty();
        // Instances that change variant: each variant a picture of its own, over a blank in the
        // screen's picture.
        let holders = states::holders(&doc, frame, &pinned, &programs.media.videos, &mut holder_count, &mut left_out);
        programs.media.states.extend(states::tokens(&holders));
        let regions: Vec<NodeId> = holders.iter().map(|h| h.region).collect();
        // Frames that scroll inside the screen: each a box of its own, its content out of the
        // screen's picture (smart animate's pictures keep it).
        let boxes = boxes::scroll_boxes(&doc, frame, &pinned, &regions, &programs.media.videos, &mut box_count, &mut left_out);
        programs.media.boxes.extend(boxes.iter().map(|b| (b.id, (b.name.clone(), b.content))));
        let mut box_kids: Vec<NodeId> = boxes.iter().flat_map(|b| doc.node(b.id).map(|n| n.children.clone()).unwrap_or_default()).collect();
        // Layers whose look follows a variable: drawn on their own, once per value, unless they are
        // in a layer that is drawn on its own already (they then keep their exported look).
        let apart: Vec<NodeId> = pinned.iter().map(|(c, ..)| *c).chain(regions.iter().copied()).chain(boxes.iter().map(|b| b.id)).collect();
        let looks = live::screen_layers(&doc, frame, &var_layers, &apart, &mut left_out);
        box_kids.extend(&looks);
        let mut pics = Pics { cache: &mut *cache, kept: &mut kept, assets: &mut *assets };
        let shot = smart::Shot { area, scale, pinned: pinned.iter().map(|(c, ..)| *c).collect(), hide: playing, blank: regions.clone() };
        let src = pics.shot(&doc, frame, &shot, &box_kids, 0)?;
        shots.push(shot);
        let name = attr_escape(&doc.get(frame)?.name);
        let (w, h) = (area.width(), area.height());
        let (vw, vh) = scroll.map_or((w, h), |(view, _)| view);
        // The start screen's picture comes first, before those of the screens it leads to.
        let first = if i == start { " fetchpriority=\"high\"" } else { "" };
        let img = format!("<img alt=\"{name}\" src=\"{}\"{first}", attr_escape(&src));
        let in_groups = match screen_groups[i].as_slice() {
            [] => String::new(),
            g => format!(" data-g=\"{}\"", g.iter().map(usize::to_string).collect::<Vec<_>>().join(" ")),
        };
        let ink = if layout == Layout::Device { shell::ink_attr(&doc, frame, background) } else { String::new() };
        let mut s = format!(
            "<section id=\"s{i}\" class=\"s{}\"{in_groups}{ink} aria-label=\"{name}\" data-w=\"{}\" style=\"{};aspect-ratio:{vw:.2}/{vh:.2}\">",
            if i == start { " start" } else { "" },
            num(vw),
            match layout {
                Layout::Fit => format!("width:min({vw:.2}px,100vw,calc(100vh*{vw:.2}/{vh:.2}))"),
                Layout::Fill => "width:100%".into(),
                // A share of the device's screen, centred on it.
                Layout::Device => {
                    let sw = device.as_ref().map_or(vw, |d| d.width);
                    format!("width:{}%", num(vw / sw * 100.0))
                }
            },
        );
        any_pinned |= !pinned.is_empty();
        if scroll.is_some() {
            // The content scales with the screen; links sit in it, so they scroll with the image.
            // The box keeps the browser's scrollbars and takes keyboard focus, so arrow keys and
            // page keys scroll it too. A scrollbar takes room from the box: the content is sized
            // along an axis that scrolls only when the other one doesn't, so it shrinks a little to
            // fit the room left on the axis that can't scroll rather than hide its edge there
            // (a frame that scrolls only sideways takes the box's height, not its width).
            let axis = |content: f64, view: f64| if content > view { "auto" } else { "hidden" };
            let size = if h > vh { format!("width:{}%", num(w / vw * 100.0)) } else { "height:100%".into() };
            let _ = write!(
                s,
                "<div class=\"v m\" tabindex=\"0\" role=\"region\" aria-label=\"{name}\" style=\"overflow:{} {}\"><div class=\"c\" style=\"{size};aspect-ratio:{w:.2}/{h:.2}\">{img}>",
                axis(w, vw),
                axis(h, vh),
            );
        } else {
            let _ = write!(s, "{img} class=\"m\">");
        }
        s.push_str(&video_tags);
        for id in &looks {
            s.push_str(&live::layer_html(&mut pics, &doc, *id, &var_layers[id], area, scale)?);
        }
        // Its text, selectable: over the picture and its videos and under the links, so a click
        // still follows them.
        let pinned_ids: Vec<NodeId> = apart.iter().chain(&looks).copied().collect();
        let words = text_spans(&doc, frame, &pinned_ids, area, &mut budget);
        any_text |= !words.is_empty();
        s.push_str(&words);
        let placed = Placed { frame, area, pinned: &pinned, boxes: &boxes, holders: &holders };
        let mut cx = states::Linking { index: &index, programs: &mut programs, motions: &mut motions, left_out: &mut left_out };
        let links = screen_links(&doc, &placed, &mut cx)?;
        // The links of layers round a box that scrolls go under it, so the layers in it take the
        // pointer first, as in the player.
        s.push_str(&links.under);
        for (b, l) in boxes.iter().zip(&links.boxed) {
            let (html, texts) = boxes::box_html(&mut pics, &doc, b, l, area, scale, &mut budget)?;
            any_text |= texts;
            s.push_str(&html);
        }
        s.push_str(&links.screen);
        let pin_links = links.pinned;
        // Over the screen's links: a component's links come before those of layers around it.
        let cx = states::Linking { index: &index, programs: &mut programs, motions: &mut motions, left_out: &mut left_out };
        let (variants, texts) = states::states_html(&mut pics, &holders, area, scale, &mut budget, cx)?;
        any_text |= texts;
        any_states |= !holders.is_empty();
        s.push_str(&variants);
        let (layers, texts) = pinned_html(&mut pics, &doc, &pinned, pin_links, area, scale, &mut budget)?;
        any_text |= texts;
        s.push_str(&layers);
        if scroll.is_some() {
            s.push_str("</div></div>");
        }
        // After delay: a hidden link the script follows once the screen has shown for its delay. A
        // web link carries its address, shown when the browser blocks the tab the delay opens (on
        // the screen, outside what scrolls).
        for (ms, link) in delayed_links(&doc, frame, &regions, &index, &mut programs, &mut motions, &mut left_out) {
            let text = match &link {
                Link::Url { url, .. } => attr_escape(url),
                _ => String::new(),
            };
            let _ = write!(s, "<a hidden data-after=\"{ms}\" {}>{text}</a>", link_attrs(&link, &groups, &mut motions));
        }
        // Key/gamepad triggers: hidden links the script follows when their key goes down or up.
        let keys = key_html(&doc, frame, &regions, &index, &groups, &mut programs, &mut motions, &mut left_out);
        any_keys |= !keys.is_empty();
        s.push_str(&keys);
        // Video triggers: hidden links the script follows when their video gets there.
        s.push_str(&video::trigger_links(&doc, frame, &index, &mut programs, &mut motions, &mut left_out));
        s.push_str("</section>");
        screens.push((i, s));
    }
    // Smart animate: the layers that change, as sprites.
    let mut pics = Pics { cache: &mut *cache, kept: &mut kept, assets: &mut *assets };
    let screens_drawn = smart::Screens { frames: &frames, shots: &shots, videos: programs.media.videos.keys().copied().collect() };
    let smart_js = smart::smart_script(&mut pics, &doc, &screens_drawn, &programs.media.smart, &mut motions, &mut left_out)?;
    // Screens no longer on the page are let go.
    cache.screens = kept;
    // The start screen goes last: it shows until a screen before it is the URL's target.
    screens.sort_by_key(|(i, _)| *i == start);
    // Only the start screen's pictures load with the page: the others load as their screen shows,
    // or before, as the page's script fetches those of the screens the one shown links to.
    let body: String = screens.into_iter().map(|(i, s)| if i == start { s } else { s.replace("<img ", "<img loading=\"lazy\" ") }).collect();
    let body = match (layout, &device) {
        (Layout::Device, Some(d)) => {
            let title = doc.get(page)?.name.clone();
            let address = figcraft_doc::device_bars::address(&doc.name);
            shell::device_shell(d, &settings, background, &body, &title, &address)
        }
        _ => body,
    };
    let motion_css: String = motions.into_iter().map(|(_, css)| css).collect();
    let mut script = page_script(&doc, &programs, [any_video, any_pinned, any_text, any_states, any_keys], smart_js.as_deref());
    if layout == Layout::Device {
        script.push_str(&shell::shell_script(settings.system_bars));
    }
    let shell_css = shell::SHELL_CSS;
    let html = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{}</title><style>\
         html,body{{margin:0;height:100%}}body{{display:flex;align-items:center;justify-content:center;overflow:hidden;background:{}}}\
         .s{{display:none;position:relative;flex:none}}.s:target,.start{{display:block}}.s:target~.start{{display:none}}\
         .s img{{display:block;width:100%;height:100%;-webkit-touch-callout:none;-webkit-user-select:none;user-select:none}}body.h .s{{display:none!important}}body.h .s.hov{{display:block!important}}.s a{{position:absolute}}.s a[href]{{cursor:pointer}}.s a:not([href]){{pointer-events:none}}\
         .v{{width:100%;height:100%}}.c{{position:relative}}.s a:focus-visible{{outline:2px solid #0d99ff;outline-offset:2px}}.v:focus-visible{{outline:2px solid #0d99ff;outline-offset:-2px}}\
         .s a.late{{left:50%;bottom:12px;transform:translateX(-50%);max-width:90%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;\
         padding:8px 12px;border-radius:6px;background:#fff;color:#000;box-shadow:0 1px 4px #0006;font:13px system-ui,sans-serif}}\
         .s.out{{display:block!important;position:absolute;pointer-events:none;clip-path:var(--clip,none)}}.s.in{{overflow:hidden;overflow:clip;z-index:1}}\
         .s.in a,.s.out a{{visibility:hidden;pointer-events:none}}.pw{{position:absolute;z-index:1;pointer-events:none}}.p{{position:sticky;pointer-events:auto}}.c{{overflow:hidden;overflow:clip}}.sb{{position:absolute;scrollbar-width:none;overscroll-behavior:contain}}.sb::-webkit-scrollbar{{display:none}}.sb:focus-visible{{outline:2px solid #0d99ff;outline-offset:-2px}}.sc{{position:relative}}.tx span{{position:absolute;color:transparent;white-space:pre;line-height:1;transform-origin:0 0;font-family:sans-serif;cursor:text}}.tx span::selection{{background:#0d99ff55}}.s.in .tx,.s.out .tx{{display:none}}.vx span{{position:absolute;display:flex;flex-direction:column;white-space:pre;pointer-events:none}}.s img.vl{{position:absolute;display:none;pointer-events:none}}.s img.vl.on{{display:block}}\
         body.fill{{display:block;overflow-x:hidden;overflow-y:auto}}body.fill .s{{overflow:hidden;overflow:clip}}\
         {shell_css}{motion_css}\
         .ovl{{position:fixed;inset:0;z-index:5}}.ovl>div{{position:absolute;overflow:hidden}}.ovl .bd{{position:absolute;inset:0}}.ovl .s{{display:block!important;position:absolute;margin:0}}.s video{{position:absolute;display:block;pointer-events:none}}.ci{{position:absolute}}.sm{{position:fixed;inset:0;z-index:4;pointer-events:none}}.sm img{{position:absolute;display:block}}</style></head><body{}>{body}<script>{script}</script></body></html>",
        attr_escape(&doc.name),
        background.to_css_hex(),
        match layout {
            Layout::Fill => " class=\"fill\"",
            Layout::Device if settings.system_bars => " class=\"bars\"",
            _ => "",
        },
    );
    Ok((html, frames.len(), left_out.into_iter().collect()))
}

/// The page's script: the programs and overlays it plays, the navigation, and the modules for
/// what the page holds (`[videos, pinned layers, text, interactive components]`, and its smart
/// animate sprites).
fn page_script(doc: &Document, programs: &Programs, [videos, pinned, text, states, keys]: [bool; 5], smart: Option<&str>) -> String {
    let mut script = programs.script(doc);
    let sv = &programs.media.sv;
    let sprites = smart.is_some() || !sv.is_empty();
    match smart {
        Some(sa) => script.push_str(sa),
        None if sprites => script.push_str("const SA={};"),
        None => {}
    }
    if !sv.is_empty() {
        let _ = write!(script, "const SV={};", Value::Object(sv.clone()));
    }
    let overlays = !programs.media.overlays.is_empty();
    if overlays {
        let _ = write!(script, "const OV={};", Value::Array(programs.media.overlays.clone()));
    }
    script.push_str(NAV_SCRIPT);
    for (on, module) in [
        (overlays, OVERLAY_SCRIPT),
        (videos, VIDEO_SCRIPT),
        (pinned, PIN_SCRIPT),
        (text, TEXT_SCRIPT),
        (states, STATE_SCRIPT),
        (sprites, SMART_SCRIPT),
        (keys, KEY_SCRIPT),
    ] {
        if on {
            script.push_str(module);
        }
    }
    script
}

/// The attributes of a hotspot's link element for its `links` (one per trigger), its drag way
/// and their transitions and sections.
fn hotspot_attrs(links: &[(On, Link)], drag_way: Option<Direction>, groups: &HashMap<NodeId, usize>, motions: &mut Vec<(String, String)>) -> String {
    let mut attrs = drag_way_attr(drag_way);
    for (on, link) in links {
        let name = on.attr();
        let _ = match (on, link) {
            // A click is a link, with its transition classes.
            (On::Click, link) => write!(attrs, " {}", link_attrs(link, groups, motions)),
            (_, Link::Screen(j, ..)) => write!(attrs, " data-{name}=\"#s{j}\""),
            (_, Link::Back) => write!(attrs, " data-{name}=\"back\""),
            (_, Link::Run(k)) => write!(attrs, " data-{name}-run=\"{k}\""),
            // Only a click has a press.
            (_, Link::Press { .. }) => Ok(()),
            (_, Link::Overlay(k)) => write!(attrs, " data-{name}=\"ov:{k}\""),
            (_, Link::Close) => write!(attrs, " data-{name}=\"close\""),
            (_, Link::Go(t)) => write!(attrs, " data-{name}=\"{}\"", attr_escape(t)),
            (_, Link::Url { url, new_tab }) => {
                write!(attrs, " data-{name}=\"{}\"{}", attr_escape(url), if *new_tab { format!(" data-{name}-blank") } else { String::new() })
            }
        };
        // A pointer link's transition and its reverse: `data-enter-t` and so on (while hovering
        // and while pressing play the reverse as they end).
        if let Link::Screen(_, (tr, ms, easing), section) = *link
            && *on != On::Click
        {
            for (attr, tr) in [("t", tr), ("r", tr.reversed())] {
                if tr != Transition::Instant {
                    let _ = write!(attrs, " data-{name}-{attr}=\"{}\"", motion_class(motions, tr, ms, easing));
                }
            }
            // The section it goes to, as a click's `data-g`.
            if let Some(g) = section.and_then(|g| groups.get(&g)) {
                let _ = write!(attrs, " data-{name}-g=\"{g}\"");
            }
        }
    }
    attrs
}

/// The way an on drag must go to start its directional transition, `data-drag-d` (mostly left,
/// right, up or down; see the script), or nothing when any way does.
fn drag_way_attr(way: Option<Direction>) -> String {
    let Some(d) = way else { return String::new() };
    let way = match d {
        Direction::Left => "l",
        Direction::Right => "r",
        Direction::Top => "t",
        Direction::Bottom => "b",
    };
    format!(" data-drag-d=\"{way}\"")
}

/// The `href` (and `target`) attributes of a link, and a screen link's transition classes forward
/// (`data-t`) and back (`data-r`), and the number of the section a link to a section goes to
/// (`data-g`, see the script).
fn link_attrs(link: &Link, groups: &HashMap<NodeId, usize>, motions: &mut Vec<(String, String)>) -> String {
    let mut attrs = match link {
        Link::Screen(j, ..) => format!("href=\"#s{j}\""),
        // Only entries the page's own links made (see the script) go back to another screen.
        Link::Back => "href=\"javascript:if(history.state)history.back()\"".into(),
        Link::Url { url, new_tab: true } => format!("href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\"", attr_escape(url)),
        Link::Url { url, new_tab: false } => format!("href=\"{}\"", attr_escape(url)),
        // A button the script runs; the link only makes it take clicks and focus.
        Link::Run(k) => format!("href=\"#\" role=\"button\" data-run=\"{k}\""),
        Link::Overlay(k) => format!("href=\"#\" role=\"button\" data-go=\"ov:{k}\""),
        Link::Close => "href=\"#\" role=\"button\" data-go=\"close\"".into(),
        Link::Go(t) => format!("href=\"#\" role=\"button\" data-go=\"{}\"", attr_escape(t)),
        Link::Press { down, up, click } => {
            let mut a = String::from("href=\"#\" role=\"button\"");
            for (name, k) in [("down-run", down), ("up-run", up), ("run", click)] {
                if let Some(k) = k {
                    let _ = write!(a, " data-{name}=\"{k}\"");
                }
            }
            a
        }
    };
    if let Link::Screen(_, (tr, ms, easing), section) = *link {
        for (attr, tr) in [("t", tr), ("r", tr.reversed())] {
            if tr != Transition::Instant {
                let _ = write!(attrs, " data-{attr}=\"{}\"", motion_class(motions, tr, ms, easing));
            }
        }
        if let Some(g) = section.and_then(|g| groups.get(&g)) {
            let _ = write!(attrs, " data-g=\"{g}\"");
        }
    }
    attrs
}

/// The outline of `p` as an SVG path (each corner its own radius).
fn rounded_path(p: &figcraft_doc::device_body::Part) -> String {
    let [a, b, c, e] = p.radius.map(|r| r.min(p.width() / 2.0).min(p.height() / 2.0).max(0.0));
    let (x0, y0, x1, y1) = (p.x0, p.y0, p.x1, p.y1);
    let arc = |r: f64, x: f64, y: f64| format!("A{} {} 0 0 1 {} {}", num(r), num(r), num(x), num(y));
    format!(
        "M{} {}H{}{}V{}{}H{}{}V{}{}Z",
        num(x0 + a),
        num(y0),
        num(x1 - b),
        arc(b, x1, y0 + b),
        num(y1 - c),
        arc(c, x1 - c, y1),
        num(x0 + e),
        arc(e, x0, y1 - e),
        num(y0 + a),
        arc(a, x0 + a, y0),
    )
}

/// The part of top-level `frame` a screen shows and the content it scrolls through, `(view,
/// content)` in page units, as the player has it: with a `device`, a frame bigger than its screen
/// scrolls through its whole size whatever its overflow; content past the frame's own edges
/// scrolls on the axes its overflow allows. Fixed layers take no room. None when nothing scrolls.
fn scroll_area(doc: &Document, frame: NodeId, device: Option<&Device>) -> Option<((f64, f64), (f64, f64))> {
    let n = doc.node(frame)?;
    if n.overflow == Overflow::None && device.is_none() {
        return None;
    }
    let (mut x1, mut y1) = (0.0f64, 0.0f64);
    for c in n.children.iter().filter_map(|c| doc.node(*c)) {
        if c.visible && c.scroll_position != ScrollPosition::Fixed {
            let b = figcraft_geom::transform_rect_bbox(c.transform, c.local_rect());
            (x1, y1) = (x1.max(b.x1), y1.max(b.y1));
        }
    }
    if let Some(l) = &n.layout {
        x1 += l.padding[1];
        y1 += l.padding[2];
    }
    let fin = |v: f64| if v.is_finite() { v } else { 0.0 };
    let x1 = if matches!(n.overflow, Overflow::Horizontal | Overflow::Both) { fin(x1) } else { 0.0 };
    let y1 = if matches!(n.overflow, Overflow::Vertical | Overflow::Both) { fin(y1) } else { 0.0 };
    let content = (x1.max(n.width), y1.max(n.height));
    let view = device.map_or((n.width, n.height), |d| (n.width.min(d.width), n.height.min(d.height)));
    (view.0 > 0.0 && view.1 > 0.0 && (content.0 > view.0 || content.1 > view.1)).then_some((view, content))
}

/// The links a hotspot makes, at most one per trigger: for each of click (or mouse down / up),
/// mouse enter, mouse leave, while hovering, on drag and while pressing, its first interaction's
/// first navigate, back or open link action (while hovering and while pressing: navigate only). A
/// trigger whose actions set variables or branch runs its interactions' actions as a program
/// instead. With an on drag link comes the direction its interaction's transition moves, if it
/// has one: only a drag that way starts it, as in the player.
/// What the page can't play goes into `left_out`; After delay is `delayed_links`'.
fn links_of(
    doc: &Document,
    node: NodeId,
    index: &HashMap<NodeId, usize>,
    programs: &mut Programs,
    motions: &mut Vec<(String, String)>,
    left_out: &mut BTreeSet<String>,
) -> (Vec<(On, Link)>, Option<Direction>, String) {
    let mut links: Vec<(On, Link)> = Vec::new();
    let mut drag_way = None;
    let mut waits = String::new();
    let Some(n) = doc.node(node) else { return (links, drag_way, waits) };
    programs.media.from = Some(node);
    // The interactions the player runs for each trigger: the first of its kind (a click's mouse
    // down, mouse up and click each), when any of them sets variables or branches.
    let firsts = |on: On| -> Vec<&Interaction> {
        let kinds: &[fn(&Trigger) -> bool] = match on {
            On::Click => &[|t| *t == Trigger::MouseDown, |t| *t == Trigger::MouseUp, |t| *t == Trigger::OnClick],
            _ => &[|_| true],
        };
        kinds.iter().filter_map(|k| n.interactions.iter().find(|it| On::of(&it.trigger) == Some(on) && k(&it.trigger))).collect()
    };
    // A mouse down or up that waits runs as a program, timed by the page's script.
    let run: Vec<On> = [On::Click, On::Enter, On::Leave, On::Hover, On::Drag, On::Press]
        .into_iter()
        .filter(|on| firsts(*on).iter().any(|it| runs(it) || (*on == On::Click && it.trigger != Trigger::OnClick && it.delay_secs() > 0.0)))
        .collect();
    // How long a mouse enter, leave, down or up waits before its actions run.
    for it in [On::Click, On::Enter, On::Leave].into_iter().flat_map(&firsts) {
        let ms = (it.delay_secs() * 1000.0).round().clamp(0.0, f64::from(u32::MAX)) as u32;
        let name = match it.trigger {
            Trigger::MouseEnter => "enter",
            Trigger::MouseLeave => "leave",
            Trigger::MouseDown => "down",
            Trigger::MouseUp => "up",
            _ => continue,
        };
        if ms > 0 {
            let _ = write!(waits, " data-{name}-w=\"{ms}\"");
        }
    }
    for it in &n.interactions {
        if matches!(it.trigger, Trigger::AfterDelay { .. } | Trigger::KeyPress { .. } | Trigger::KeyRelease { .. }) {
            continue;
        }
        // A video's triggers are `video::video_links`'.
        if matches!(it.trigger, Trigger::AfterVideoEnds | Trigger::VideoTime { .. }) && programs.media.videos.contains_key(&node) {
            continue;
        }
        let Some(on) = On::of(&it.trigger) else {
            left_out.insert(format!("\u{201c}{}\u{201d} interactions", trigger_kind(&it.trigger)));
            continue;
        };
        if !it.bound.is_empty() {
            left_out.insert("timing from variables (each animation keeps the timing of the file's current modes)".into());
        }
        if run.contains(&on) {
            if !links.iter().any(|(o, _)| *o == on) {
                // A click's mouse down runs on the press, its mouse up on the release, and the
                // click (only when mouse up did nothing) on the click, as in the player.
                let (mut ks, mut count) = ([None; 3], 0);
                for it in firsts(on) {
                    let (k, n) = programs.add(doc, node, it, Some(on), index, motions, left_out);
                    count += n;
                    let slot = match it.trigger {
                        Trigger::MouseDown => 0,
                        Trigger::MouseUp => 1,
                        _ => 2,
                    };
                    ks[slot] = Some(k);
                }
                // While hovering and while pressing show the screen of their first navigate.
                if count > 1 && on.shows() {
                    left_out.insert(format!("{}'s links after its first", on.name()));
                }
                let link = match ks {
                    [None, None, Some(k)] => Link::Run(k),
                    [down, up, click] => Link::Press { down, up, click },
                };
                if on == On::Drag {
                    drag_way = firsts(on).first().and_then(|it| it.transition.direction());
                }
                links.push((on, link));
            }
            continue;
        }
        // The player runs a layer's first interaction with a trigger, not the ones after it.
        if links.iter().any(|(o, _)| *o == on) {
            continue;
        }
        for a in &it.actions {
            let Some(found) = hotspot_link(doc, it, a, on, index, &mut programs.media, left_out) else { continue };
            if links.iter().any(|(o, _)| *o == on) {
                left_out.insert(format!("{}'s links after its first", on.name()));
            } else {
                if on == On::Drag {
                    drag_way = it.transition.direction();
                }
                links.push((on, found));
            }
        }
    }
    (links, drag_way, waits)
}

/// The link action `a` of interaction `it` makes on a hotspot for trigger `on`, if the page plays it.
fn hotspot_link(
    doc: &Document,
    it: &Interaction,
    a: &Action,
    on: On,
    index: &HashMap<NodeId, usize>,
    media: &mut Media,
    left_out: &mut BTreeSet<String>,
) -> Option<Link> {
    match a {
        Action::Back | Action::OpenUrl { .. } if on.shows() => {
            left_out.insert(on.shown_left_out().into());
            None
        }
        Action::OpenOverlay { .. } | Action::SwapOverlay { .. } | Action::CloseOverlay if on.shows() => {
            left_out.insert(SHOWN_OVERLAYS.into());
            None
        }
        Action::Video { .. } if on.shows() => {
            left_out.insert(SHOWN_VIDEOS.into());
            None
        }
        Action::Navigate { .. } if on.shows() => action_link(doc, it, a, index, media, left_out),
        Action::OpenUrl { url, new_tab: true } if is_web_link(url) && pointer_tabs(on).is_some() => {
            left_out.extend(pointer_tabs(on).map(String::from));
            action_link(doc, it, a, index, media, left_out)
        }
        _ => action_link(doc, it, a, index, media, left_out),
    }
}

/// The After delay interactions in `frame`, on it or any layer in it (the player times them all
/// from when the screen shows): each one's delay in milliseconds and its first navigate, back or
/// open link action, or the program of its actions when they set variables or branch.
fn delayed_links(
    doc: &Document,
    frame: NodeId,
    skip: &[NodeId],
    index: &HashMap<NodeId, usize>,
    programs: &mut Programs,
    motions: &mut Vec<(String, String)>,
    left_out: &mut BTreeSet<String>,
) -> Vec<(u32, Link)> {
    let mut out = Vec::new();
    for node in doc.subtree(frame) {
        if skip.iter().any(|s| *s == node || doc.is_ancestor(*s, node)) {
            continue;
        }
        let Some(n) = doc.node(node) else { continue };
        programs.media.from = Some(node);
        for it in &n.interactions {
            let Trigger::AfterDelay { ms } = it.trigger else { continue };
            out.extend(interaction_link(doc, node, it, index, programs, motions, left_out).map(|l| (ms, l)));
        }
    }
    out
}

/// The link interaction `it` of layer `node` follows by itself (not where the pointer is): a
/// program when it sets variables, branches or has more than one action (the program runs them
/// all, in order, as the player does), else its link.
fn interaction_link(
    doc: &Document,
    node: NodeId,
    it: &Interaction,
    index: &HashMap<NodeId, usize>,
    programs: &mut Programs,
    motions: &mut Vec<(String, String)>,
    left_out: &mut BTreeSet<String>,
) -> Option<Link> {
    if runs(it) {
        return Some(Link::Run(programs.add(doc, node, it, None, index, motions, left_out).0));
    }
    it.actions.iter().find_map(|a| action_link(doc, it, a, index, &mut programs.media, left_out))
}

/// Whether interaction `it` plays as a program of the page's script: it sets variables, branches
/// or has more than one action.
fn runs(it: &Interaction) -> bool {
    has_vars(&it.actions) || it.actions.len() > 1
}

/// A key trigger's key as the page's script names keys: its modifiers (`c`trl, `a`lt, `s`hift,
/// `m`eta: the Windows or Command key), a colon, then the key in capitals (`ARROWLEFT`, `K`,
/// `SPACE`, `GAMEPAD A`).
fn key_name(combo: &str) -> String {
    let (m, k) = figcraft_doc::proto::KeyMods::split(combo);
    let key = figcraft_doc::proto::key_alias(k).unwrap_or(k).to_uppercase();
    let mods: String = [(m.ctrl, 'c'), (m.alt, 'a'), (m.shift, 's'), (m.cmd, 'm')].iter().filter(|(on, _)| *on).map(|(_, c)| *c).collect();
    format!("{mods}:{key}")
}

/// [`key_links`] as hidden links the page's script follows.
#[allow(clippy::too_many_arguments)]
fn key_html(
    doc: &Document,
    frame: NodeId,
    skip: &[NodeId],
    index: &HashMap<NodeId, usize>,
    groups: &HashMap<NodeId, usize>,
    programs: &mut Programs,
    motions: &mut Vec<(String, String)>,
    left_out: &mut BTreeSet<String>,
) -> String {
    let mut out = String::new();
    for (key, release, hold, link) in key_links(doc, frame, skip, index, programs, motions, left_out) {
        let _ = write!(
            out,
            "<a hidden data-key=\"{}\"{}{} {}></a>",
            attr_escape(&key),
            if release { " data-up" } else { "" },
            if hold > 0 { format!(" data-hold=\"{hold}\"") } else { String::new() },
            link_attrs(&link, groups, motions)
        );
    }
    out
}

/// The key/gamepad presses and releases of `frame`'s layers (but those in `skip`, interactive
/// components, whose variants the page shows on their own): each its key, whether it is a
/// release, its hold time and the link it follows.
#[allow(clippy::too_many_arguments)]
fn key_links(
    doc: &Document,
    frame: NodeId,
    skip: &[NodeId],
    index: &HashMap<NodeId, usize>,
    programs: &mut Programs,
    motions: &mut Vec<(String, String)>,
    left_out: &mut BTreeSet<String>,
) -> Vec<(String, bool, u32, Link)> {
    let mut out = Vec::new();
    for node in doc.subtree(frame) {
        let Some(n) = doc.node(node) else { continue };
        let keys = n.interactions.iter().any(|it| matches!(it.trigger, Trigger::KeyPress { .. } | Trigger::KeyRelease { .. }));
        if !keys {
            continue;
        }
        if skip.iter().any(|s| *s == node || doc.is_ancestor(*s, node)) {
            left_out.insert("key/gamepad triggers inside interactive components".into());
            continue;
        }
        programs.media.from = Some(node);
        for it in &n.interactions {
            let (key, release) = match &it.trigger {
                Trigger::KeyPress { key } => (key, false),
                Trigger::KeyRelease { key } => (key, true),
                _ => continue,
            };
            let hold = (it.hold_secs() * 1000.0).round().clamp(0.0, f64::from(u32::MAX)) as u32;
            let link = interaction_link(doc, node, it, index, programs, motions, left_out);
            out.extend(link.map(|l| (key_name(key), release, hold, l)));
        }
    }
    out
}

/// The link one action of interaction `it` makes, a screen link with the interaction's transition;
/// what the page can't play goes into `left_out`.
fn action_link(
    doc: &Document,
    it: &Interaction,
    a: &Action,
    index: &HashMap<NodeId, usize>,
    media: &mut Media,
    left_out: &mut BTreeSet<String>,
) -> Option<Link> {
    let screen_of = |dest: NodeId, left_out: &mut BTreeSet<String>| {
        let found = index.get(&dest).copied();
        // A link to a deleted layer does nothing, as in the player: nothing is left out.
        if found.is_none() && doc.node(dest).is_some() {
            left_out.insert("overlays that aren't top-level frames on the page".into());
        }
        found
    };
    match a {
        Action::OpenOverlay { dest, position, close_on_outside, background, offset, anchor } => {
            let j = screen_of(*dest, left_out)?;
            let spec = json!({
                "s": j,
                "p": overlay_position(*position),
                "a": match anchor {
                    OverlayAnchor::Screen => "s",
                    OverlayAnchor::TriggerInside => "ti",
                    OverlayAnchor::TriggerOutside => "to",
                },
                "o": offset,
                "c": u8::from(*close_on_outside),
                "b": background.map(|c| c.to_css_hex()),
                "t": overlay_motion(it),
            });
            Some(Link::Overlay(overlay_index(&mut media.overlays, spec)))
        }
        Action::SwapOverlay { dest } => {
            let j = screen_of(*dest, left_out)?;
            Some(Link::Overlay(overlay_index(&mut media.overlays, json!({"s": j, "sw": 1, "t": overlay_motion(it)}))))
        }
        Action::Video { dest, op, secs } => match media.videos.get(dest) {
            Some(el) => {
                let op = serde_json::to_value(op).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
                Some(Link::Go(format!("vid:{el}:{op}:{}", num(if secs.is_finite() { *secs } else { 0.0 }))))
            }
            None => {
                left_out.insert("video playback on layers without a video".into());
                None
            }
        },
        Action::CloseOverlay => Some(Link::Close),
        Action::ScrollTo { dest, offset } => scroll_link(doc, it, (*dest, *offset), index, &media.boxes).or_else(|| {
            left_out.insert("scroll to a layer in frames that scroll inside each other".into());
            None
        }),
        Action::ChangeTo { dest } => {
            let found = media.from.and_then(|from| crate::proto_run::change_to_target(doc, from, *dest)).and_then(|h| media.states.get(&(h, *dest)));
            let Some(token) = found else {
                left_out.insert(action_kind(a).into());
                return None;
            };
            let ms = match it.transition {
                Transition::Instant => 0,
                Transition::Dissolve => it.duration_ms,
                // Inside the component, from the variant its links belong to: sprites (see
                // `smart::variant_sprites`).
                Transition::SmartAnimate => {
                    let (holder, to) = token.trim_start_matches("st:").split_once(':').unwrap_or_default();
                    let to = to.parse().unwrap_or(0);
                    match media.in_state.clone() {
                        Some((h, from)) if h == holder => {
                            let edge = (h, from, to, it.duration_ms, it.easing);
                            if !media.variant_smart.contains(&edge) {
                                media.variant_smart.push(edge);
                            }
                            return Some(Link::Go(format!("{token}:{}:s", it.duration_ms)));
                        }
                        _ => {
                            left_out.insert("smart animate (plays as dissolve)".into());
                        }
                    }
                    it.duration_ms
                }
                _ => {
                    left_out.insert("change to transitions other than dissolve (play as dissolve)".into());
                    it.duration_ms
                }
            };
            Some(Link::Go(format!("{token}:{ms}")))
        }
        Action::Navigate { dest, .. } => {
            let section = doc.node(*dest).is_some_and(|n| matches!(n.kind, NodeKind::Section { .. })).then_some(*dest);
            match crate::proto_run::navigate_target(doc, *dest, &HashMap::new()).and_then(|f| index.get(&f)) {
                Some(j) => {
                    let from = media.from.and_then(|f| doc.top_level_frame(f)).and_then(|f| index.get(&f)).copied();
                    let tr = match (it.transition, from) {
                        (Transition::SmartAnimate, Some(from)) => {
                            let edge = smart::Edge { from, to: *j, ms: it.duration_ms, easing: it.easing };
                            if !media.smart.contains(&edge) {
                                media.smart.push(edge);
                            }
                            Transition::SmartAnimate
                        }
                        (Transition::SmartAnimate, None) => {
                            left_out.insert("smart animate (plays as dissolve)".into());
                            Transition::Dissolve
                        }
                        (tr, _) => tr,
                    };
                    Some(Link::Screen(*j, (tr, it.duration_ms, it.easing), section))
                }
                None => {
                    left_out.insert("links to frames on other pages or hidden frames".into());
                    None
                }
            }
        }
        Action::Back => Some(Link::Back),
        Action::OpenUrl { url, new_tab } if is_web_link(url) => Some(Link::Url { url: url.clone(), new_tab: *new_tab }),
        Action::OpenUrl { .. } => {
            left_out.insert("links that aren't http, https or mailto".into());
            None
        }
        other => {
            left_out.insert(action_kind(other).into());
            None
        }
    }
}

/// Scroll to `dest` (leaving `offset` before it) as the page's script plays it: where it is in its
/// screen's content, as fractions of the content's size, and how long the scroll takes
/// (`sc:<x>:<y>:<ms>`); in a frame that scrolls inside the screen, that frame's box also scrolls to
/// it, and the screen to the frame, as the player scrolls each frame round it
/// (`sc:<x>:<y>:<ms>:<box>:<x in it>:<y in it>`). The screen scrolls its box, or in the fill
/// layout the window. None when the layer isn't in a screen, or sits in a frame that scrolls that
/// the page doesn't draw as a box (see `boxes.rs`).
fn scroll_link(
    doc: &Document,
    it: &Interaction,
    (dest, offset): (NodeId, [f64; 2]),
    index: &HashMap<NodeId, usize>,
    boxes: &HashMap<NodeId, (String, Rect)>,
) -> Option<Link> {
    let frame = doc.top_level_frame(dest).filter(|f| index.contains_key(f))?;
    // The frames round it, inside the screen, that scroll.
    let scrolls: Vec<NodeId> = doc
        .ancestors(dest)
        .into_iter()
        .take_while(|a| *a != frame)
        .filter(|a| boxes.contains_key(a) || (doc.node(*a).is_some_and(|n| n.overflow != Overflow::None) && scroll_area(doc, *a, None).is_some()))
        .collect();
    let inner = match scrolls.as_slice() {
        [] => None,
        [b] => Some((*b, boxes.get(b)?)),
        _ => return None,
    };
    // The screen's frame has grown to its content (see `scroll_area`).
    let area = doc.world_bounds(frame)?;
    let off = offset.map(|v| if v.is_finite() { v } else { 0.0 });
    let frac = |v: f64, of: f64| if of > 0.0 { (v / of).clamp(0.0, 1.0) } else { 0.0 };
    let ms = match it.transition {
        Transition::Instant => 0,
        _ => it.duration_ms,
    };
    let b = doc.world_bounds(dest)?;
    Some(Link::Go(match inner {
        None => format!("sc:{:.5}:{:.5}:{ms}", frac(b.x0 - off[0] - area.x0, area.width()), frac(b.y0 - off[1] - area.y0, area.height())),
        Some((_, (name, content))) => format!(
            "sc:{:.5}:{:.5}:{ms}:{name}:{:.5}:{:.5}",
            frac(content.x0 - area.x0, area.width()),
            frac(content.y0 - area.y0, area.height()),
            frac(b.x0 - off[0] - content.x0, content.width()),
            frac(b.y0 - off[1] - content.y0, content.height())
        ),
    }))
}

/// The number of overlay `spec` in `overlays`, adding it the first time.
fn overlay_index(overlays: &mut Vec<Value>, spec: Value) -> usize {
    overlays.iter().position(|o| *o == spec).unwrap_or_else(|| {
        overlays.push(spec);
        overlays.len() - 1
    })
}

/// An overlay position as the page's script names it.
fn overlay_position(p: OverlayPosition) -> &'static str {
    match p {
        OverlayPosition::Center => "c",
        OverlayPosition::TopLeft => "tl",
        OverlayPosition::TopCenter => "tc",
        OverlayPosition::TopRight => "tr",
        OverlayPosition::BottomLeft => "bl",
        OverlayPosition::BottomCenter => "bc",
        OverlayPosition::BottomRight => "br",
        OverlayPosition::Manual => "m",
    }
}

/// How an overlay opens with interaction `it`'s transition, as the player moves it: `[x, y, fade,
/// ms, easing]`, where it starts as a fraction of its own size and whether it fades in; None
/// when it shows at once.
fn overlay_motion(it: &Interaction) -> Option<Value> {
    let way = |d: Direction| match d {
        Direction::Left => (-1.0, 0.0),
        Direction::Right => (1.0, 0.0),
        Direction::Top => (0.0, -1.0),
        Direction::Bottom => (0.0, 1.0),
    };
    let ((x, y), fade): ((f64, f64), bool) = match it.transition {
        Transition::Instant => return None,
        Transition::Dissolve | Transition::SmartAnimate => ((0.0, 0.0), true),
        Transition::MoveIn { direction } | Transition::Push { direction } | Transition::SlideIn { direction } => {
            let (x, y) = way(direction);
            ((-x, -y), false)
        }
        Transition::SlideOut { direction } => {
            let (x, y) = way(direction);
            ((-0.3 * x, -0.3 * y), false)
        }
        Transition::MoveOut { .. } => ((0.0, 0.0), false),
    };
    (it.duration_ms > 0).then(|| json!([x, y, u8::from(fade), it.duration_ms, easing_css(it.easing)]))
}

/// The index of the CSS class (`t{index}`) that plays `tr`, adding its rules the first time.
fn motion_class(motions: &mut Vec<(String, String)>, tr: Transition, ms: u32, easing: Easing) -> usize {
    let key = format!("{tr:?} {ms} {easing:?}");
    if let Some(k) = motions.iter().position(|(m, _)| *m == key) {
        return k;
    }
    let k = motions.len();
    motions.push((key, motion_css(k, tr, ms, easing)));
    k
}

/// The rules of transition class `t{k}`, placing the two screens as the player does: offsets are
/// fractions of each screen's own size; the screen shown fades in or moves from where it starts to
/// its place while the screen left moves away from its place.
fn motion_css(k: usize, tr: Transition, ms: u32, easing: Easing) -> String {
    let way = |d: Direction| match d {
        Direction::Left => (-1.0, 0.0),
        Direction::Right => (1.0, 0.0),
        Direction::Top => (0.0, -1.0),
        Direction::Bottom => (0.0, 1.0),
    };
    let times = |(x, y): (f64, f64), f: f64| (x * f, y * f);
    // Where the screen shown starts (and whether it fades in), where the screen left ends, and
    // whether the screen left is drawn on top.
    let ((to, fade), from, from_on_top) = match tr {
        Transition::Instant => return String::new(),
        Transition::Dissolve | Transition::SmartAnimate => (((0.0, 0.0), true), (0.0, 0.0), false),
        Transition::MoveIn { direction } => ((times(way(direction), -1.0), false), (0.0, 0.0), false),
        Transition::MoveOut { direction } => (((0.0, 0.0), false), way(direction), true),
        Transition::Push { direction } => ((times(way(direction), -1.0), false), way(direction), false),
        Transition::SlideIn { direction } => ((times(way(direction), -1.0), false), times(way(direction), 0.3), false),
        Transition::SlideOut { direction } => ((times(way(direction), -0.3), false), way(direction), true),
    };
    let translate = |(x, y): (f64, f64)| format!("translate({}%,{}%)", num(x * 100.0), num(y * 100.0));
    let t = format!(".t{k}");
    let secs = num(easing.seconds(ms));
    let curve = easing_css(easing);
    let mut css = format!("{t}:not(.from) .in .m,{t}:not(.from) .out .m{{");
    if curve.starts_with("linear(") {
        // Browsers without `linear()` drop the declaration after this one and keep this.
        let _ = write!(css, "transition:transform {secs}s ease-out,opacity {secs}s ease-out;");
    }
    let _ = write!(css, "transition:transform {secs}s {curve},opacity {secs}s {curve}}}");
    let _ = write!(css, "{t}.from .in .m{{transform:{}{}}}", translate(to), if fade { ";opacity:0" } else { "" });
    if from != (0.0, 0.0) {
        let _ = write!(css, "{t} .out .m{{transform:{}}}{t}.from .out .m{{transform:none}}", translate(from));
    }
    if from_on_top {
        let _ = write!(css, "{t} .out{{z-index:2}}");
    }
    if fade {
        // A dissolve moves nothing: the screen left shows whole under the one fading in.
        let _ = write!(css, "{t} .s.out{{clip-path:none}}");
    }
    css
}

/// An easing as a CSS timing function: the curves as `cubic-bezier`, the springs sampled into
/// `linear()` over the time they take to settle.
fn easing_css(easing: Easing) -> String {
    let bezier = |x1: f64, y1: f64, x2: f64, y2: f64| {
        let fin = |v: f64, d: f64| if v.is_finite() { v } else { d };
        format!(
            "cubic-bezier({},{},{},{})",
            num(fin(x1, 0.42).clamp(0.0, 1.0)),
            num(fin(y1, 0.0).clamp(-10.0, 10.0)),
            num(fin(x2, 0.58).clamp(0.0, 1.0)),
            num(fin(y2, 1.0).clamp(-10.0, 10.0))
        )
    };
    match easing {
        Easing::Linear => "linear".into(),
        Easing::EaseIn => bezier(0.32, 0.0, 0.67, 0.0),
        Easing::EaseOut => bezier(0.33, 1.0, 0.68, 1.0),
        Easing::EaseInOut => bezier(0.65, 0.0, 0.35, 1.0),
        Easing::EaseInBack => bezier(0.36, 0.0, 0.66, -0.56),
        Easing::EaseOutBack => bezier(0.34, 1.56, 0.64, 1.0),
        Easing::EaseInOutBack => bezier(0.68, -0.6, 0.32, 1.6),
        Easing::CustomBezier { x1, y1, x2, y2 } => bezier(x1, y1, x2, y2),
        Easing::Gentle | Easing::Quick | Easing::Bouncy | Easing::Slow | Easing::CustomSpring { .. } => {
            const STEPS: u32 = 40;
            let points: Vec<String> = (0..=STEPS).map(|i| num(easing.eval(f64::from(i) / f64::from(STEPS)))).collect();
            format!("linear({})", points.join(","))
        }
    }
}

/// A CSS number: at most three decimals, without trailing zeros or a negative zero.
fn num(v: f64) -> String {
    let s = format!("{:.3}", if v.is_finite() { v } else { 0.0 });
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// Only links a browser opens as a page or mail: never `javascript:` or `file:` from a document.
fn is_web_link(url: &str) -> bool {
    let u = url.trim().to_ascii_lowercase();
    ["http://", "https://", "mailto:"].iter().any(|p| u.starts_with(p))
}

fn trigger_kind(t: &Trigger) -> &'static str {
    match t {
        Trigger::OnHover => "While hovering",
        Trigger::OnPress => "While pressing",
        Trigger::OnDrag => "On drag",
        Trigger::MouseEnter => "Mouse enter",
        Trigger::MouseLeave => "Mouse leave",
        Trigger::AfterDelay { .. } => "After delay",
        Trigger::KeyPress { .. } => "Key/Gamepad",
        Trigger::KeyRelease { .. } => "Key/Gamepad release",
        Trigger::AfterVideoEnds | Trigger::VideoTime { .. } => "Video",
        Trigger::OnClick | Trigger::MouseDown | Trigger::MouseUp => "On click",
    }
}

fn action_kind(a: &Action) -> &'static str {
    match a {
        Action::ScrollTo { .. } => "scroll to",
        Action::OpenOverlay { .. } | Action::SwapOverlay { .. } | Action::CloseOverlay => "overlays",
        Action::ChangeTo { .. } => "change to (interactive components)",
        Action::SetVariable { .. } | Action::SetVariableMode { .. } | Action::Conditional { .. } => "variables and conditionals",
        Action::Navigate { .. } | Action::Back | Action::OpenUrl { .. } => "links",
        Action::Video { .. } => "video playback",
    }
}

/// `file.exportPrototypeHtml`: the page's prototype as one HTML file.
pub(super) fn export_prototype_html(s: &mut Session, p: &Value) -> Result<Value> {
    let doc = s.doc()?;
    let page = match id(p, "page") {
        Some(pg) if doc.node(pg).is_some_and(Node::is_page) => pg,
        Some(_) => return Err(bad("file.exportPrototypeHtml", "`page` is not a page")),
        None => s.page()?,
    };
    let layout = match string(p, "layout").as_deref() {
        None | Some("fit") => Layout::Fit,
        Some("fill") => Layout::Fill,
        Some("device") => Layout::Device,
        Some(_) => return Err(bad("file.exportPrototypeHtml", "`layout` is fit, fill or device")),
    };
    // A folder: the page as index.html with its pictures and videos beside it.
    if let Some(folder) = string(p, "folder") {
        let folder = folder.trim_end_matches(['/', '\\']).to_string();
        #[cfg(not(target_arch = "wasm32"))]
        crate::file_access::create_dir_all(&folder)?;
        let mut files = Folder { folder: folder.clone(), count: 0 };
        let (html, frames, left_out) = prototype_html(doc, page, layout, &mut files, &mut ScreenCache::default())?;
        let path = format!("{folder}/index.html");
        write(&path, html.as_bytes())?;
        let warnings: Vec<String> = left_out.iter().map(|w| format!("left out: {w}")).collect();
        return Ok(json!({"path": path, "files": files.count + 1, "frames": frames, "warnings": warnings}));
    }
    let (html, frames, left_out) = prototype_html(doc, page, layout, &mut Inline, &mut ScreenCache::default())?;
    let warnings: Vec<String> = left_out.iter().map(|w| format!("left out: {w}")).collect();
    match string(p, "path") {
        Some(path) => {
            write(&path, html.as_bytes())?;
            Ok(json!({"path": path, "bytes": html.len(), "frames": frames, "warnings": warnings}))
        }
        None => {
            Ok(json!({"format": "html", "frames": frames, "warnings": warnings, "data": base64::engine::general_purpose::STANDARD.encode(&html)}))
        }
    }
}
