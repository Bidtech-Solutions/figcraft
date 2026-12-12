//! Video fills decoded by the browser (WebCodecs) in a Web Worker, so playing a video never holds
//! up the page: a [`FrameSource`] for `figcraft_format::video::LivePlayer`. The worker
//! (`video_worker.js`, a Bidtech fork exception to rule #11: packaging/bidtech/README.md) starts
//! from a Blob URL of the script embedded here, so the site needs no other file, and never loads
//! FigCraft's own wasm.
//!
//! The source the renderer holds is only a number (the renderer's players are shared between
//! threads on the desktop): the worker and the pictures it sent back live in this thread's
//! [`SOURCES`], which the worker's messages fill and the source drains.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};

use figcraft_format::video_backend::{CodecInfo, DecodedFrame, FrameSource, note_frame_arrived, set_live_backend};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

const WORKER_JS: &str = include_str!("video_worker.js");
/// The most pictures kept waiting for the player (each a whole frame: 8 MB at 1080p).
const MAX_WAITING: usize = 16;
/// Samples sent and not answered for this long are taken as lost (the decoder dropped them), so
/// the player sends on.
const STALE_MS: f64 = 1000.0;

struct Entry {
    worker: web_sys::Worker,
    frames: VecDeque<DecodedFrame>,
    in_flight: usize,
    /// When a picture last came back, or a sample was last sent to an idle decoder.
    heard: f64,
    generation: u32,
    failed: bool,
    _on_message: Closure<dyn FnMut(web_sys::MessageEvent)>,
}

thread_local! {
    static SOURCES: RefCell<HashMap<u64, Entry>> = RefCell::new(HashMap::new());
    static NEXT_ID: Cell<u64> = const { Cell::new(1) };
    static WORKER_URL: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Register the WebCodecs backend when the browser has WebCodecs and workers; else videos decode
/// on the page's thread, as before.
pub fn install() {
    let global = js_sys::global();
    let has = |name: &str| js_sys::Reflect::has(&global, &JsValue::from_str(name)).unwrap_or(false);
    if has("VideoDecoder") && has("Worker") && has("EncodedVideoChunk") {
        set_live_backend(make);
    }
}

fn worker_url() -> Option<String> {
    WORKER_URL.with(|u| {
        if let Some(url) = u.borrow().as_ref() {
            return Some(url.clone());
        }
        let parts = js_sys::Array::of1(&JsValue::from_str(WORKER_JS));
        let opts = web_sys::BlobPropertyBag::new();
        opts.set_type("text/javascript");
        let blob = web_sys::Blob::new_with_str_sequence_and_options(&parts, &opts).ok()?;
        let url = web_sys::Url::create_object_url_with_blob(&blob).ok()?;
        *u.borrow_mut() = Some(url.clone());
        Some(url)
    })
}

fn now() -> f64 {
    js_sys::Date::now()
}

fn set(obj: &js_sys::Object, key: &str, value: &JsValue) {
    let _ = js_sys::Reflect::set(obj, &JsValue::from_str(key), value);
}

fn get(obj: &JsValue, key: &str) -> JsValue {
    js_sys::Reflect::get(obj, &JsValue::from_str(key)).unwrap_or(JsValue::UNDEFINED)
}

/// A worker for one track; `None` when it can't start.
fn make(info: &CodecInfo) -> Option<Box<dyn FrameSource>> {
    let worker = web_sys::Worker::new(&worker_url()?).ok()?;
    let id = NEXT_ID.with(|n| {
        let id = n.get();
        n.set(id + 1);
        id
    });
    let on_message = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |e: web_sys::MessageEvent| heard(id, &e.data()));
    worker.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
    let msg = js_sys::Object::new();
    set(&msg, "type", &JsValue::from_str("config"));
    set(&msg, "codec", &JsValue::from_str(&info.codec));
    set(&msg, "turns", &JsValue::from(info.turns));
    if let Some(d) = &info.description {
        set(&msg, "description", &js_sys::Uint8Array::from(d.as_slice()));
    }
    worker.post_message(&msg).ok()?;
    let entry = Entry { worker, frames: VecDeque::new(), in_flight: 0, heard: now(), generation: 0, failed: false, _on_message: on_message };
    SOURCES.with(|s| s.borrow_mut().insert(id, entry));
    Some(Box::new(WebSource { id }))
}

/// A message from worker `id`: a picture, or that it can't decode the track.
fn heard(id: u64, data: &JsValue) {
    let kind = get(data, "type").as_string().unwrap_or_default();
    SOURCES.with(|s| {
        let mut s = s.borrow_mut();
        let Some(e) = s.get_mut(&id) else { return };
        match kind.as_str() {
            "frame" => {
                if get(data, "gen").as_f64() != Some(f64::from(e.generation)) {
                    return;
                }
                let (Some(pts), Some(w), Some(h)) = (get(data, "pts").as_f64(), get(data, "w").as_f64(), get(data, "h").as_f64()) else { return };
                let Ok(buf) = get(data, "buf").dyn_into::<js_sys::ArrayBuffer>() else { return };
                e.in_flight = e.in_flight.saturating_sub(1);
                e.heard = now();
                e.frames.push_back(DecodedFrame { pts: pts as i64, width: w as u32, height: h as u32, rgba: js_sys::Uint8Array::new(&buf).to_vec() });
                while e.frames.len() > MAX_WAITING {
                    e.frames.pop_front();
                }
                note_frame_arrived();
            }
            "error" => {
                if !e.failed {
                    log::warn!(
                        "video: the browser's decoder can't play this video ({}); decoding it on the page instead",
                        get(data, "reason").as_string().unwrap_or_default()
                    );
                }
                e.failed = true;
            }
            _ => {}
        }
    });
}

/// The renderer's handle on worker `id`.
struct WebSource {
    id: u64,
}

impl WebSource {
    fn with<R>(&self, f: impl FnOnce(&mut Entry) -> R) -> Option<R> {
        SOURCES.with(|s| s.borrow_mut().get_mut(&self.id).map(f))
    }

    fn post(&self, e: &Entry, msg: &js_sys::Object, transfer: Option<&JsValue>) {
        let sent = match transfer {
            Some(t) => e.worker.post_message_with_transfer(msg, &js_sys::Array::of1(t)),
            None => e.worker.post_message(msg),
        };
        if let Err(err) = sent {
            log::warn!("video: couldn't reach the decoder: {err:?}");
        }
    }
}

impl FrameSource for WebSource {
    fn decode(&mut self, sample: Vec<u8>, pts: i64, key: bool) {
        self.with(|e| {
            let data = js_sys::Uint8Array::from(sample.as_slice()).buffer();
            let msg = js_sys::Object::new();
            set(&msg, "type", &JsValue::from_str("chunk"));
            set(&msg, "gen", &JsValue::from(e.generation));
            set(&msg, "pts", &JsValue::from(pts as f64));
            set(&msg, "key", &JsValue::from(key));
            set(&msg, "data", &data);
            if e.in_flight == 0 {
                e.heard = now();
            }
            e.in_flight += 1;
            self.post(e, &msg, Some(&data));
        });
    }

    fn flush(&mut self) {
        self.with(|e| {
            let msg = js_sys::Object::new();
            set(&msg, "type", &JsValue::from_str("flush"));
            set(&msg, "gen", &JsValue::from(e.generation));
            self.post(e, &msg, None);
        });
    }

    fn reset(&mut self) {
        self.with(|e| {
            e.generation = e.generation.wrapping_add(1);
            e.in_flight = 0;
            e.heard = now();
            e.frames.clear();
            let msg = js_sys::Object::new();
            set(&msg, "type", &JsValue::from_str("reset"));
            set(&msg, "gen", &JsValue::from(e.generation));
            self.post(e, &msg, None);
        });
    }

    fn poll(&mut self) -> Vec<DecodedFrame> {
        self.with(|e| e.frames.drain(..).collect()).unwrap_or_default()
    }

    fn in_flight(&self) -> usize {
        self.with(|e| {
            // Samples the decoder never answered (it drops some, at the end of a track or after an
            // error) don't hold the player up for good.
            if e.in_flight > 0 && now() - e.heard > STALE_MS {
                e.in_flight = 0;
            }
            e.in_flight
        })
        .unwrap_or(0)
    }

    fn failed(&self) -> bool {
        self.with(|e| e.failed).unwrap_or(true)
    }
}

impl Drop for WebSource {
    fn drop(&mut self) {
        if let Some(e) = SOURCES.with(|s| s.borrow_mut().remove(&self.id)) {
            e.worker.terminate();
        }
    }
}
