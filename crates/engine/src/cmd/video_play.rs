//! Playing a video fill on the editing canvas: play, pause and seek (scrub) a layer's video while
//! designing, with where it is and how long it runs for a timestamp. The playback is the tab's
//! (not saved, no undo step, not shared with others in a live session); the canvas shows the frame
//! it has reached over the layer. A presented prototype plays by the fill's own options and video
//! actions instead (`proto.videoPlayback`, the presenter). No sound is played.

use std::collections::BTreeMap;

use figcraft_color::{PaintKind, Playhead};
use figcraft_doc::proto::MAX_VIDEO_SECS;
use figcraft_doc::{Document, NodeId};
use serde_json::{Value, json};

use super::CommandSpec;
use super::proto_video::video_fills;
use crate::doc_state::DocState;
use crate::params::{req_num, req_targets};
use crate::{Result, Session, bad, spec};

/// Seconds since the Unix epoch: the clock canvas playback runs on (the browser's too).
pub fn now() -> f64 {
    web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// A layer's video as the canvas plays it: at `at` seconds when the clock read `since`, moving on
/// from there while `playing`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Playback {
    pub at: f64,
    pub playing: bool,
    pub since: f64,
}

/// What a layer's video shows at a moment: seconds in, its length, the seconds a frame shows,
/// and whether it is playing (a video that doesn't loop stops at its end).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VideoView {
    pub secs: f64,
    pub total: f64,
    pub frame: f64,
    pub playing: bool,
    pub looping: bool,
}

/// The tab's canvas playback, by layer.
pub type Playbacks = BTreeMap<NodeId, Playback>;

/// Layer `id`'s first video fill: its length, the seconds a frame shows and whether it loops.
fn timing(doc: &Document, id: NodeId) -> Option<(f64, f64, bool)> {
    let k = *video_fills(doc, id).first()?;
    let PaintKind::Image(img) = &doc.node(id)?.fills.get(k)?.kind else { return None };
    let (total, frame) = figcraft_render::images::video_timing(&img.image, doc.images.get(&img.image))?;
    Some((total, frame, img.video.looping))
}

/// The image hash of layer `id`'s first video fill.
fn video_hash(doc: &Document, id: NodeId) -> Option<String> {
    let k = *video_fills(doc, id).first()?;
    match &doc.node(id)?.fills.get(k)?.kind {
        PaintKind::Image(img) => Some(img.image.clone()),
        _ => None,
    }
}

/// Where layer `id`'s video is at clock `now` on tab `ds` (at its start, paused, before anything
/// played it). `None` when the layer has no video fill that plays here.
pub fn view(ds: &DocState, id: NodeId, now: f64) -> Option<VideoView> {
    let (total, frame, looping) = timing(&ds.doc, id)?;
    let p = ds.videos.get(&id).copied().unwrap_or(Playback { at: 0.0, playing: false, since: now });
    let raw = if p.playing { p.at + (now - p.since).max(0.0) } else { p.at };
    let raw = if raw.is_finite() { raw.max(0.0) } else { 0.0 };
    Some(if looping {
        VideoView { secs: raw.rem_euclid(total), total, frame, playing: p.playing, looping }
    } else {
        VideoView { secs: raw.min(total), total, frame, playing: p.playing && raw < total, looping }
    })
}

/// The layers of tab `ds` the canvas plays or holds at a moment other than their first frame.
pub fn moved(ds: &DocState) -> Vec<NodeId> {
    ds.videos.keys().copied().filter(|id| ds.doc.node(*id).is_some()).collect()
}

/// A copy of `doc` whose layer `id` shows its video fills `secs` in (held there): what the canvas
/// draws over the layer. The copy shares the rest of the document.
pub fn shown_at(doc: &Document, id: NodeId, secs: f64) -> Document {
    let mut d = doc.clone();
    if let Ok(n) = d.get_mut(id) {
        for p in &mut n.fills {
            if let PaintKind::Image(img) = &mut p.kind {
                img.video.playhead = Some(Playhead { offset: secs, playing: false });
            }
        }
    }
    d
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "video.play",
            "Play video",
            "{ids?}  plays the video fill of each layer (default: the selection) on the canvas from where it is (a video that ran to its end, not looping, starts over); the tab's playback, not saved → {videos: [{id, secs, duration, playing}], sound: false}",
            false,
            |s, p| set(s, p, "video.play", |_, _| Some(true))
        ),
        spec!(
            "video.pause",
            "Pause video",
            "{ids?}  pauses the canvas playback of each layer's video fill where it is → {videos: [{id, secs, duration, playing}], sound: false}",
            false,
            |s, p| set(s, p, "video.pause", |_, _| Some(false))
        ),
        spec!(
            "video.toggle",
            "Play or pause video",
            "{ids?}  plays each layer's video fill on the canvas when it is paused, pauses it when it plays → {videos: [{id, secs, duration, playing}], sound: false}",
            false,
            |s, p| set(s, p, "video.toggle", |v, _| Some(!v.playing))
        ),
        spec!(
            "video.seek",
            "Go to a time in the video",
            "{ids?, secs (seconds from the start, 0 up to the video's length; past it goes to its end)}  moves each layer's video fill on the canvas to that time, playing on if it played (scrubbing) → {videos: [{id, secs, duration, playing}], sound: false}",
            false,
            seek
        ),
        spec!(
            "video.state",
            "Video playback state",
            "{ids?}  reads where each layer's video fill is on the canvas: seconds in, its length and whether it plays, and (where the browser decodes it apart from the page) how many new pictures it has shown so far → {videos: [{id, secs, duration, playing, loop, framesShown}], sound: false}",
            false,
            state
        ),
    ]
}

/// The layers named (default: the selection), each with a video fill that plays here.
fn videos(s: &Session, p: &Value, cmd: &str) -> Result<Vec<NodeId>> {
    let ids = req_targets(cmd, s, p)?;
    let doc = s.doc()?;
    for &id in &ids {
        if video_fills(doc, id).is_empty() {
            return Err(bad(cmd, format!("layer {id} has no video fill")));
        }
        if timing(doc, id).is_none() {
            return Err(bad(cmd, format!("layer {id}'s video can't be played here")));
        }
    }
    Ok(ids)
}

fn answer(ds: &DocState, ids: &[NodeId], now: f64) -> Value {
    let videos: Vec<Value> = ids
        .iter()
        .filter_map(|&id| {
            let v = view(ds, id, now)?;
            // Pictures the live decoder has shown so far (none: decoded on this thread).
            let shown = video_hash(&ds.doc, id).and_then(|h| figcraft_render::images::live_frames_shown(&h));
            Some(json!({"id": id, "secs": v.secs, "duration": v.total, "playing": v.playing, "loop": v.looping, "framesShown": shown}))
        })
        .collect();
    json!({"videos": videos, "sound": false})
}

/// Play or pause each layer named: `to` says whether it plays from its view (`None`: as it is).
fn set(s: &mut Session, p: &Value, cmd: &str, to: impl Fn(&VideoView, NodeId) -> Option<bool>) -> Result<Value> {
    let ids = videos(s, p, cmd)?;
    let now = now();
    let ds = s.ds_mut()?;
    for &id in &ids {
        let Some(v) = view(ds, id, now) else { continue };
        let playing = to(&v, id).unwrap_or(v.playing);
        // Played again, a video that ran to its end (not looping) starts over.
        let at = if playing && !v.looping && v.secs >= v.total { 0.0 } else { v.secs };
        ds.videos.insert(id, Playback { at, playing, since: now });
    }
    ds.revision += 1;
    Ok(answer(ds, &ids, now))
}

fn seek(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "video.seek";
    let secs = req_num(cmd, p, "secs")?;
    if !(0.0..=MAX_VIDEO_SECS).contains(&secs) {
        return Err(bad(cmd, format!("secs: seconds from 0 to {MAX_VIDEO_SECS}")));
    }
    let ids = videos(s, p, cmd)?;
    let now = now();
    let ds = s.ds_mut()?;
    for &id in &ids {
        let Some(v) = view(ds, id, now) else { continue };
        ds.videos.insert(id, Playback { at: secs.min(v.total), playing: v.playing, since: now });
    }
    ds.revision += 1;
    Ok(answer(ds, &ids, now))
}

fn state(s: &mut Session, p: &Value) -> Result<Value> {
    let ids = videos(s, p, "video.state")?;
    Ok(answer(s.ds()?, &ids, now()))
}

#[cfg(test)]
mod tests {
    use figcraft_color::{ImageScaleMode, Paint};
    use figcraft_doc::NodeId;
    use serde_json::{Value, json};

    use crate::Session;
    use crate::params::id_of;

    fn ex(s: &mut Session, cmd: &str, p: Value) -> Value {
        s.execute(cmd, &p).unwrap_or_else(|e| panic!("{cmd} {p}: {e}"))
    }

    /// A layer filled with a three-frame video.
    fn with_video() -> (Session, NodeId) {
        let mut s = Session::new();
        let id = id_of(&ex(&mut s, "shape.rectangle", json!({"x": 0, "y": 0, "width": 32, "height": 32}))["id"]).unwrap();
        let doc = s.doc_mut().unwrap();
        let clip = figcraft_format::add_image(doc, figcraft_format::video::test_clip(&[30, 220, 120]).unwrap()).unwrap().0;
        doc.get_mut(id).unwrap().fills = vec![Paint::image(clip, ImageScaleMode::Fill)];
        (s, id)
    }

    fn first(v: &Value) -> &Value {
        &v["videos"][0]
    }

    #[test]
    fn play_pause_and_seek_move_the_canvas_playback() {
        let (mut s, id) = with_video();
        let before = ex(&mut s, "video.state", json!({"id": id}));
        assert_eq!(first(&before)["playing"], json!(false), "a video starts paused on the canvas");
        let total = first(&before)["duration"].as_f64().unwrap();
        assert!(total > 0.0);
        assert_eq!(first(&ex(&mut s, "video.play", json!({"id": id})))["playing"], json!(true));
        assert_eq!(first(&ex(&mut s, "video.toggle", json!({"id": id})))["playing"], json!(false));
        let mid = total / 2.0;
        let at = ex(&mut s, "video.seek", json!({"id": id, "secs": mid}));
        assert!((first(&at)["secs"].as_f64().unwrap() - mid).abs() < 1e-6, "seek lands where it says: {at}");
        assert_eq!(first(&at)["playing"], json!(false), "seeking keeps it paused");
        let past = ex(&mut s, "video.seek", json!({"id": id, "secs": total * 10.0}));
        assert!(first(&past)["secs"].as_f64().unwrap() <= total, "a seek past the end stays inside the video: {past}");
        let undo = s.undo_depth().0;
        ex(&mut s, "video.play", json!({"id": id}));
        assert_eq!(s.undo_depth().0, undo, "playback is no undo step");
    }

    #[test]
    fn a_layer_without_a_video_is_refused() {
        let mut s = Session::new();
        let id = id_of(&ex(&mut s, "shape.rectangle", json!({"x": 0, "y": 0, "width": 8, "height": 8}))["id"]).unwrap();
        for cmd in ["video.play", "video.pause", "video.state"] {
            let err = s.execute(cmd, &json!({"id": id})).unwrap_err().to_string();
            assert!(err.contains("no video fill"), "{cmd}: {err}");
        }
        assert!(s.execute("video.seek", &json!({"id": id, "secs": -1})).is_err());
    }
}
