//! Device mockups as layers: `mockup.place` draws a presentation device (the body the presenter and
//! the HTML prototype export draw, from [`figcraft_doc::device_body`]) as a component on the design
//! system page, its screen a slot, and places an instance of it beside a screen frame with that
//! frame on its screen and the device's system bars ([`figcraft_doc::device_bars`]) over it.

use figcraft_doc::device_bars::{self, Align, Mark, Paint};
use figcraft_doc::device_body::{Part, body};
use figcraft_doc::proto::{Device, PrototypeSettings};
use figcraft_doc::{Document, NodeId, NodeKind};
use serde_json::{Value, json};

use super::CommandSpec;
use crate::components::{is_slot, slots_of};
use crate::params::{boolean, req_id, string};
use crate::{EngineError, Result, Session, bad, spec};

const CMD: &str = "mockup.place";
/// The room between the screen frame and the mockup placed beside it.
const GAP: f64 = 80.0;
/// The scale a screen frame that isn't a component is drawn on the device's screen at.
const PICTURE_SCALE: f64 = 2.0;

pub fn specs() -> Vec<CommandSpec> {
    vec![spec!(
        "mockup.place",
        "Place device mockup",
        "{device: iphone|android|ipad|macbook|desktop or a device's name (iPhone 17 Pro, Android Compact…), screen (a frame on the page), bars? (the system's status, home or browser bars over the screen; default true), color? (one of the device's colours, its first by default), landscape? (phones and tablets)} → {id (the mockup, an instance beside the screen), component, slot, device, content: instance|picture}.  The device is a component named 'Mockup / <device>' on the page '00 · Design System' (made when missing, reused after), its screen a slot. A screen that is a component goes on it as an instance, which follows later changes; another frame as a picture of it as it is now (place it again after changing it). One undo step",
        false,
        place
    )]
}

/// The device `asked` names: a short name, or a device's own name in any case.
fn device(asked: &str) -> Result<Device> {
    let name = match asked.trim().to_lowercase().as_str() {
        "iphone" => "iPhone 17",
        "android" => "Android Compact",
        "ipad" => "iPad mini",
        "macbook" | "laptop" => "MacBook Air",
        "desktop" => "Desktop",
        _ => asked.trim(),
    };
    PrototypeSettings::DEVICES.iter().find(|d| d.name.eq_ignore_ascii_case(name)).copied().ok_or_else(|| {
        let names: Vec<&str> = PrototypeSettings::DEVICES.iter().map(|d| d.name).collect();
        bad(CMD, format!("`device`: iphone, android, ipad, macbook, desktop or one of {}", names.join(", ")))
    })
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// A mark's paint as a colour with its opacity (`#RRGGBBAA`).
fn paint(p: Paint, ink: [u8; 3]) -> String {
    match p {
        Paint::Rgb(c) => hex(c),
        Paint::Ink(a) => format!("{}{:02X}", hex(ink), (f64::from(a).clamp(0.0, 1.0) * 255.0).round() as u8),
    }
}

/// The colour of `frame`'s screen: its first solid fill, white without one (what the bars' ink
/// reads on).
fn screen_colour(doc: &Document, frame: NodeId) -> [u8; 3] {
    use figcraft_color::PaintKind;
    doc.node(frame)
        .and_then(|n| {
            n.fills.iter().rev().filter(|p| p.visible && p.opacity > 0.5).find_map(|p| match &p.kind {
                PaintKind::Solid { color } if color.a > 0.5 => {
                    let [r, g, b, _] = color.to_rgba8();
                    Some([r, g, b])
                }
                _ => None,
            })
        })
        .unwrap_or([0xFF; 3])
}

fn id_in(v: &Value) -> Result<NodeId> {
    crate::params::id_of(&v["id"]).ok_or_else(|| EngineError::Other(format!("{CMD}: a step made no layer")))
}

/// A body part as a rectangle under `parent`, the screen's top-left at `(ox, oy)`.
fn part(s: &mut Session, parent: NodeId, name: &str, p: &Part, (ox, oy): (f64, f64)) -> Result<()> {
    let mut props = json!({"fill": hex(p.fill), "cornerRadius": p.radius});
    if let Some((w, c)) = p.stroke {
        props["stroke"] = json!(hex(c));
        props["strokeWeight"] = json!(w);
        props["strokeAlign"] = json!("inside");
    }
    s.execute(
        "node.create",
        &json!({"type": "rectangle", "name": name, "parent": parent.0, "x": p.x0 + ox, "y": p.y0 + oy,
            "width": p.width(), "height": p.height(), "props": props, "select": false}),
    )?;
    Ok(())
}

/// The device's component on the design system page: made unless one of that name is there.
fn component(s: &mut Session, d: &Device, size: (f64, f64), landscape: bool, colour: [u8; 3], name: &str) -> Result<NodeId> {
    let doc = s.doc()?;
    let page = doc.pages.iter().copied().find(|p| doc.node(*p).is_some_and(|n| crate::design::system::is_page(&n.name)));
    if let Some(page) = page
        && let Some(c) =
            doc.subtree(page).into_iter().find(|n| doc.node(*n).is_some_and(|x| x.name == name && matches!(x.kind, NodeKind::Component { .. })))
    {
        return Ok(c);
    }
    let page = match page {
        Some(p) => p,
        None => {
            let shown = s.page()?;
            let made = s.execute("page.add", &json!({"name": crate::design::system::PAGE}))?;
            let p = id_in(&made).or_else(|_| crate::params::id_of(&made["page"]).ok_or_else(|| EngineError::Other(format!("{CMD}: no page"))))?;
            s.execute("page.select", &json!({"id": shown.0}))?;
            p
        }
    };
    let doc = s.doc()?;
    // Below what the page has, so nothing there is covered.
    let below = doc
        .node(page)
        .map(|n| n.children.clone())
        .unwrap_or_default()
        .iter()
        .filter_map(|c| doc.world_bounds(*c))
        .map(|b| b.y1)
        .fold(None, |m: Option<f64>, y| Some(m.map_or(y, |m| m.max(y))));
    let b = body(d.name, size, landscape, colour);
    let (ox, top, bottom) = b.outset;
    let (sw, sh) = size;
    let made = s.execute(
        "node.create",
        &json!({"type": "component", "name": name, "parent": page.0, "x": 0, "y": below.map_or(0.0, |y| y + 200.0),
            "width": sw + 2.0 * ox, "height": sh + top + bottom, "props": {"fill": "none"}, "select": false}),
    )?;
    let main = id_in(&made)?;
    for p in &b.under {
        part(s, main, "Body", p, (ox, top))?;
    }
    let screen = s.execute(
        "node.create",
        &json!({"type": "frame", "name": "Screen", "parent": main.0, "x": ox, "y": top, "width": sw, "height": sh,
            "props": {"fill": "#FFFFFF", "clip": true, "cornerRadius": b.screen_radius}, "select": false}),
    )?;
    let screen = id_in(&screen)?;
    s.execute("component.makeSlot", &json!({"id": screen.0, "name": "Screen"}))?;
    for p in &b.over {
        part(s, main, "Camera", p, (ox, top))?;
    }
    Ok(main)
}

/// The system bars over the screen, in a frame filling slot `slot`.
fn bars(s: &mut Session, slot: NodeId, d: &Device, size: (f64, f64), landscape: bool, title: &str, address: &str, ink: [u8; 3]) -> Result<()> {
    let marks = device_bars::bars(d.name, size, landscape, title, address).marks;
    if marks.is_empty() {
        return Ok(());
    }
    let made = s.execute(
        "node.create",
        &json!({"type": "frame", "name": "System bars", "parent": slot.0, "x": 0, "y": 0, "width": size.0, "height": size.1,
            "props": {"fill": "none"}, "select": false}),
    )?;
    let group = id_in(&made)?;
    for m in &marks {
        match m {
            Mark::Rect(r) => {
                let mut props = json!({"fill": r.fill.map_or(json!("none"), |f| json!(paint(f, ink))), "cornerRadius": r.radius});
                if let Some((w, c)) = r.stroke {
                    props["stroke"] = json!(paint(c, ink));
                    props["strokeWeight"] = json!(w);
                    props["strokeAlign"] = json!("inside");
                }
                s.execute(
                    "node.create",
                    &json!({"type": "rectangle", "parent": group.0, "x": r.x0, "y": r.y0, "width": (r.x1 - r.x0).max(0.5),
                        "height": (r.y1 - r.y0).max(0.5), "props": props, "select": false}),
                )?;
            }
            Mark::Wedge { paint: p, .. } => {
                let points: Vec<[f64; 2]> = m.points().into_iter().map(|(x, y)| [x, y]).collect();
                s.execute(
                    "node.create",
                    &json!({"type": "vector", "parent": group.0, "points": points, "closed": true, "props": {"fill": paint(*p, ink), "stroke": "none"}, "select": false}),
                )?;
            }
            Mark::Outline { rings, paint: p } => {
                let path: String = rings
                    .iter()
                    .filter(|r| r.len() > 2)
                    .map(|r| {
                        let pts: Vec<String> = r.iter().map(|(x, y)| format!("{x:.2} {y:.2}")).collect();
                        format!("M{}Z", pts.join(" L"))
                    })
                    .collect();
                if !path.is_empty() {
                    s.execute(
                        "node.create",
                        &json!({"type": "vector", "parent": group.0, "path": path, "props": {"fill": paint(*p, ink), "stroke": "none"}, "select": false}),
                    )?;
                }
            }
            Mark::Text { x, y, size: font, bold, text, paint: p, align } => {
                let made = s.execute(
                    "node.create",
                    &json!({"type": "text", "parent": group.0, "text": text, "x": x, "y": y,
                        "props": {"fontSize": font, "fontWeight": if *bold { 600 } else { 400 }, "fill": paint(*p, ink)}, "select": false}),
                )?;
                let t = id_in(&made)?;
                let doc = s.doc()?;
                let (w, h) = doc.node(t).map_or((0.0, 0.0), |n| (n.width, n.height));
                let left = match align {
                    Align::Start => *x,
                    Align::Middle => x - w / 2.0,
                    Align::End => x - w,
                };
                s.execute("node.set", &json!({"ids": [t.0], "props": {"x": left, "y": y - h / 2.0}}))?;
            }
        }
    }
    Ok(())
}

fn place(s: &mut Session, p: &Value) -> Result<Value> {
    let d = device(&string(p, "device").ok_or_else(|| bad(CMD, "`device`: iphone, android, ipad, macbook or desktop"))?)?;
    let screen = req_id(CMD, p, "screen")?;
    let doc = s.doc()?;
    let n = doc.get(screen)?;
    if !matches!(n.kind, NodeKind::Frame | NodeKind::Component { .. } | NodeKind::Instance { .. }) {
        return Err(bad(CMD, "`screen` must be a frame, a component or an instance"));
    }
    let landscape = boolean(p, "landscape").unwrap_or(false);
    if landscape && !d.rotates {
        return Err(bad(CMD, format!("{} doesn't turn to landscape", d.name)));
    }
    let colour = match string(p, "color") {
        Some(c) => d.colors.iter().find(|x| x.name.eq_ignore_ascii_case(&c)).copied().ok_or_else(|| {
            let names: Vec<&str> = d.colors.iter().map(|x| x.name).collect();
            bad(CMD, format!("`color`: one of {}", names.join(", ")))
        })?,
        None => *d.colors.first().ok_or_else(|| bad(CMD, format!("{} has no body", d.name)))?,
    };
    let size = if landscape { (d.height, d.width) } else { (d.width, d.height) };
    let mut name = format!("Mockup / {}", d.name);
    if landscape {
        name.push_str(" / Landscape");
    }
    if d.colors.first().is_some_and(|c| c.name != colour.name) {
        name.push_str(&format!(" / {}", colour.name));
    }
    let title = n.name.clone();
    let frame_size = (n.width, n.height);
    let is_component = matches!(n.kind, NodeKind::Component { .. });
    let bounds = doc.world_bounds(screen).ok_or_else(|| bad(CMD, "`screen` isn't on a page"))?;
    let colour_of_screen = screen_colour(doc, screen);
    let ink = device_bars::ink(colour_of_screen);
    let address = device_bars::address(&doc.name);
    let picture = if is_component {
        None
    } else {
        let pix = figcraft_render::render_node(doc, screen, PICTURE_SCALE).ok_or_else(|| bad(CMD, "the screen draws nothing"))?;
        Some(figcraft_render::encode_png(&pix).map_err(EngineError::Other)?)
    };
    let show_bars = boolean(p, "bars").unwrap_or(true);
    // A browser's bars take the top and bottom of the screen: the page shows in the rest.
    let (top, bottom) = if show_bars {
        let b = device_bars::bars(d.name, size, landscape, &title, &address);
        (b.top, b.bottom)
    } else {
        (0.0, 0.0)
    };
    let view = (size.0, (size.1 - top - bottom).max(1.0));
    let outset = body(d.name, size, landscape, colour.rgb).outset;
    s.grouped("Place device mockup", |s| {
        let main = component(s, &d, size, landscape, colour.rgb, &name)?;
        let placed = s.execute("instance.create", &json!({"component": main.0, "x": bounds.x1 + GAP, "y": bounds.y0 - outset.1}))?;
        let inst = id_in(&placed)?;
        let doc = s.doc()?;
        let slot = slots_of(doc, inst)
            .into_iter()
            .map(|(l, _)| l)
            .find(|l| is_slot(doc, *l))
            .ok_or_else(|| EngineError::Other(format!("{CMD}: the mockup has no screen")))?;
        // The bands the bars keep show the screen's own colour, as the presenter shows them.
        s.execute("node.set", &json!({"ids": [slot.0], "props": {"fill": hex(colour_of_screen)}}))?;
        let content = match picture {
            None => {
                let r = s.execute("instance.slotInsert", &json!({"id": slot.0, "component": screen.0, "replace": true}))?;
                let i = id_in(&r)?;
                s.execute("node.set", &json!({"ids": [i.0], "props": {"x": 0, "y": top, "width": view.0, "height": view.1}}))?;
                "instance"
            }
            Some(png) => {
                let r = s.execute(
                    "node.create",
                    // As wide as the page shows, from its top: the frame's proportions kept, what
                    // lies below the fold cut off by the screen.
                    &json!({"type": "rectangle", "name": title, "parent": slot.0, "x": 0, "y": top, "width": view.0,
                        "height": view.0 * frame_size.1 / frame_size.0.max(1.0), "select": false}),
                )?;
                let rect = id_in(&r)?;
                let doc = s.doc_mut()?;
                let (hash, _, _) = figcraft_format::add_image(doc, png).map_err(|e| EngineError::Other(e.to_string()))?;
                doc.get_mut(rect)?.fills = vec![figcraft_color::Paint::image(hash, figcraft_color::ImageScaleMode::Fill)];
                "picture"
            }
        };
        if show_bars {
            bars(s, slot, &d, size, landscape, &title, &address, ink)?;
        }
        s.set_selection(vec![inst]);
        Ok(json!({"id": inst.0, "component": main.0, "slot": slot.0, "device": d.name, "content": content}))
    })
}
