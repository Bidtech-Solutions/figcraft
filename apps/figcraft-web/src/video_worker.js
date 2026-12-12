// FigCraft (Bidtech build): decodes a video fill's samples with WebCodecs, off the page's thread.
// A Bidtech fork exception to rule #11 (packaging/bidtech/README.md). The page (web_video.rs)
// sends the track's configuration, then compressed samples in decode order; each picture comes
// back as straight RGBA in a transferred buffer, tagged with the generation it was sent in, so the
// page drops pictures from before a seek.
//
// Messages in:  {type: "config", codec, description?, turns?}
//               {type: "chunk", gen, pts, key, data: ArrayBuffer}
//               {type: "flush", gen}   {type: "reset", gen}
// Messages out: {type: "frame", gen, pts, w, h, buf: ArrayBuffer}   {type: "error", reason}

let decoder = null;
let config = null;
let gen = 0;
// Samples sent before the decoder is configured (the support check is asynchronous).
let waiting = [];
let canvas = null;
let failed = false;
// Quarter turns clockwise each picture takes to show upright (a phone's portrait video: 1).
let turns = 0;

function fail(reason) {
  if (failed) return;
  failed = true;
  postMessage({ type: "error", reason: String(reason) });
}

// A picture's RGBA turned `turns` quarter turns clockwise, with its new size.
function upright({ w, h, buf }) {
  if (turns % 4 === 0) return { w, h, buf };
  const src = new Uint32Array(buf);
  const out = new Uint32Array(src.length);
  const t = turns % 4;
  const ow = t === 2 ? w : h;
  for (let y = 0; y < h; y++) {
    const row = y * w;
    for (let x = 0; x < w; x++) {
      const nx = t === 1 ? h - 1 - y : t === 2 ? w - 1 - x : y;
      const ny = t === 1 ? x : t === 2 ? h - 1 - y : w - 1 - x;
      out[ny * ow + nx] = src[row + x];
    }
  }
  return t === 2 ? { w, h, buf: out.buffer } : { w: h, h: w, buf: out.buffer };
}

// One picture as RGBA: VideoFrame.copyTo converts it where the browser can, else it is drawn on
// an OffscreenCanvas and read back.
async function rgba(frame) {
  const w = frame.visibleRect ? frame.visibleRect.width : frame.displayWidth;
  const h = frame.visibleRect ? frame.visibleRect.height : frame.displayHeight;
  try {
    const opts = { format: "RGBA", colorSpace: "srgb" };
    if (frame.allocationSize(opts) !== w * h * 4) throw new Error("no RGBA copy");
    const buf = new ArrayBuffer(w * h * 4);
    await frame.copyTo(buf, opts);
    return { w, h, buf };
  } catch (_) {
    if (!canvas || canvas.width !== w || canvas.height !== h) canvas = new OffscreenCanvas(w, h);
    const ctx = canvas.getContext("2d", { willReadFrequently: true });
    ctx.drawImage(frame, 0, 0, w, h);
    return { w, h, buf: ctx.getImageData(0, 0, w, h).data.buffer };
  }
}

function output(frame) {
  const sentIn = gen;
  const pts = frame.timestamp;
  rgba(frame)
    .then(upright)
    .then(({ w, h, buf }) => {
      frame.close();
      if (sentIn === gen) postMessage({ type: "frame", gen: sentIn, pts, w, h, buf }, [buf]);
    })
    .catch((e) => {
      frame.close();
      fail(e);
    });
}

function send(m) {
  if (failed) return;
  if (!decoder) {
    waiting.push(m);
    return;
  }
  if (m.gen !== gen) return;
  try {
    decoder.decode(new EncodedVideoChunk({ type: m.key ? "key" : "delta", timestamp: m.pts, data: m.data }));
  } catch (e) {
    fail(e);
  }
}

onmessage = async (e) => {
  const m = e.data;
  if (m.type === "config") {
    config = { codec: m.codec, optimizeForLatency: true };
    turns = m.turns | 0;
    if (m.description) config.description = m.description;
    try {
      const s = await VideoDecoder.isConfigSupported(config);
      if (!s.supported) return fail("this browser can't decode " + m.codec);
      decoder = new VideoDecoder({ output, error: fail });
      decoder.configure(config);
    } catch (err) {
      return fail(err);
    }
    const queued = waiting;
    waiting = [];
    for (const q of queued) send(q);
  } else if (m.type === "chunk") {
    send(m);
  } else if (m.type === "flush") {
    if (decoder && m.gen === gen) decoder.flush().catch(() => {});
  } else if (m.type === "reset") {
    gen = m.gen;
    waiting = [];
    if (decoder) {
      try {
        decoder.reset();
        decoder.configure(config);
      } catch (err) {
        fail(err);
      }
    }
  }
};
