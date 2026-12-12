//! Live video decoding backends: a decoder that works apart from the caller (the browser's
//! WebCodecs in a Web Worker, in the Bidtech build), behind [`FrameSource`], so playing a video on
//! the canvas or in the presenter never waits for a frame ([`crate::video::LivePlayer`]). The app
//! registers one at startup ([`set_live_backend`]); without one, videos play through the
//! synchronous decoder in this crate ([`crate::video::Player`]). Exports, thumbnails and the still
//! frame always use that one, as they need the exact frame at once.
//!
//! A Bidtech fork exception (packaging/bidtech/README.md): the backend and player layer live in
//! this repository, on top of craft-libs.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

/// What a backend needs to decode a track: the codec as WebCodecs names it (`avc1.64002a`,
/// `vp09.00.10.08`, `av01.0.08M.08`), its configuration record (the `avcC` for H.264) and the
/// picture size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodecInfo {
    pub codec: String,
    pub description: Option<Vec<u8>>,
    pub width: u32,
    pub height: u32,
    /// Quarter turns clockwise each picture takes to show upright (a phone's portrait video: 1);
    /// a backend hands its pictures over turned.
    pub turns: u8,
}

/// A decoded picture: its presentation time (the track's ticks, as the sample was sent) and its
/// pixels as straight 8-bit RGBA.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedFrame {
    pub pts: i64,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// A decoder that takes compressed samples in decode order and hands their pictures back later.
/// Nothing here blocks: [`FrameSource::poll`] gives what has arrived.
pub trait FrameSource: Send {
    /// Send one sample (`key`: decoding can start at it).
    fn decode(&mut self, sample: Vec<u8>, pts: i64, key: bool);
    /// The track ended: give back the pictures the decoder still holds.
    fn flush(&mut self);
    /// Drop everything sent and not yet given back; the next sample sent is a key frame.
    fn reset(&mut self);
    /// The pictures that have arrived since the last call, in any order.
    fn poll(&mut self) -> Vec<DecodedFrame>;
    /// Samples sent whose pictures haven't come back yet.
    fn in_flight(&self) -> usize;
    /// The backend can't decode this track (unsupported, or it broke): play it another way.
    fn failed(&self) -> bool;
}

/// Makes a [`FrameSource`] for a track, or `None` when the backend can't take it.
pub type Backend = fn(&CodecInfo) -> Option<Box<dyn FrameSource>>;

static BACKEND: OnceLock<Backend> = OnceLock::new();
static ARRIVED: AtomicU64 = AtomicU64::new(0);

/// Register the app's live backend (once; a second call is ignored and answers false).
pub fn set_live_backend(f: Backend) -> bool {
    BACKEND.set(f).is_ok()
}

/// The live backend registered, if any.
pub fn live_backend() -> Option<Backend> {
    BACKEND.get().copied()
}

/// A backend says a picture arrived (the UI repaints for it).
pub fn note_frame_arrived() {
    ARRIVED.fetch_add(1, Ordering::Relaxed);
}

/// How many pictures backends have handed in so far: a change means something new to show.
pub fn frames_arrived() -> u64 {
    ARRIVED.load(Ordering::Relaxed)
}

/// The codec string WebCodecs takes for an H.264 track with configuration record `avcc`
/// (`avc1.PPCCLL`: profile, constraint flags and level in hex).
pub fn avc_codec_string(avcc: &[u8]) -> Option<String> {
    let [_, profile, compat, level, ..] = avcc else { return None };
    Some(format!("avc1.{profile:02x}{compat:02x}{level:02x}"))
}

/// The codec string WebCodecs takes for an HEVC track with configuration record `hvcc`
/// (ISO/IEC 14496-15 annex E: `hvc1.` profile space and profile, compatibility flags with their
/// bits reversed, tier and level, then the constraint bytes up to the last that isn't zero).
pub fn hevc_codec_string(hvcc: &[u8]) -> Option<String> {
    let head = hvcc.get(..13)?;
    let space = ["", "A", "B", "C"][usize::from(head[1] >> 6)];
    let tier = if head[1] & 0x20 != 0 { 'H' } else { 'L' };
    let profile = head[1] & 0x1f;
    let compat = u32::from_be_bytes([head[2], head[3], head[4], head[5]]).reverse_bits();
    let constraints = &head[6..12];
    let kept = constraints.iter().rposition(|b| *b != 0).map_or(0, |i| i + 1);
    let mut s = format!("hvc1.{space}{profile}.{compat:X}.{tier}{}", head[12]);
    for b in &constraints[..kept] {
        s.push_str(&format!(".{b:X}"));
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::{avc_codec_string, hevc_codec_string};

    #[test]
    fn an_avcc_record_names_its_profile_and_level() {
        // High profile (100), no constraints, level 4.2: what OBS writes for 1080p60.
        assert_eq!(avc_codec_string(&[1, 100, 0, 42, 0xff]).as_deref(), Some("avc1.64002a"));
        assert_eq!(avc_codec_string(&[1, 66]), None, "a record cut short names nothing");
    }

    #[test]
    fn an_hvcc_record_names_its_profile_tier_and_level() {
        // Main profile, main tier, level 3.1, progressive source: annex E's own example.
        let main = [1, 0x01, 0x60, 0, 0, 0, 0xb0, 0, 0, 0, 0, 0, 93, 0xf0];
        assert_eq!(hevc_codec_string(&main).as_deref(), Some("hvc1.1.6.L93.B0"));
        // Main 10, high tier, level 5.1.
        let high = [1, 0x22, 0x20, 0, 0, 0, 0xb0, 0, 0, 0, 0, 0, 153];
        assert_eq!(hevc_codec_string(&high).as_deref(), Some("hvc1.2.4.H153.B0"));
        assert_eq!(hevc_codec_string(&main[..8]), None, "a record cut short names nothing");
    }
}
