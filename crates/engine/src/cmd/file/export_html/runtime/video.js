// Videos (`video.vd`): a layer's video fill plays in a video element over the screen's picture.
// Each starts over when its screen (or the overlay it is in) shows, playing by itself or not as
// its fill says, and the others pause. Video actions arrive as `go('vid:<element>:<op>:<secs>')`;
// After video ends and Video time are hidden links (`a[data-vid]`, `data-at`: `end` or seconds)
// followed when their video gets there while it shows, each time round when it loops.
(() => {
  const vids = [...document.querySelectorAll('video.vd')];
  if (!vids.length) return;
  const shows = v => v.offsetParent !== null || !!v.closest('.ovl');
  const play = v => {
    const p = v.play();
    // A browser that won't play sound on its own plays it muted.
    if (p && p.catch) p.catch(() => { if (!v.muted) { v.muted = true; v.play().catch(() => {}); } });
  };
  const start = root => {
    for (const v of root.querySelectorAll('video.vd')) {
      v.muted = v.dataset.muted === '1';
      try { v.currentTime = 0; } catch (e) {}
      v.last = 0;
      if (v.dataset.auto === '1') play(v);
      else v.pause();
    }
  };
  const settle = () => {
    for (const v of vids) if (!shows(v)) v.pause();
    start(under());
  };
  // Triggers.
  for (const a of document.querySelectorAll('a[data-vid]')) {
    const v = document.getElementById(a.dataset.vid);
    if (!v) continue;
    const at = a.dataset.at;
    const due = () => shows(v) && fire(a);
    if (at === 'end') {
      v.addEventListener('ended', due);
      // A looping video never ends: it comes round instead.
      v.addEventListener('timeupdate', () => { if (v.loop && v.currentTime + 0.25 < (v.lastEnd ?? 0)) due(); v.lastEnd = v.currentTime; });
    } else {
      const s = +at;
      v.addEventListener('timeupdate', () => {
        const was = v.lastAt ?? 0, now = v.currentTime;
        if ((was < s && now >= s) || (v.loop && now < was && (was < s || now >= s))) due();
        v.lastAt = now;
      });
    }
  }
  VID = {
    show: start,
    go: t => {
      const [, id, op, n] = t.split(':');
      const v = document.getElementById(id);
      if (!v) return 0;
      const d = isFinite(v.duration) ? v.duration : 0, k = +n || 0;
      const seek = x => { try { v.currentTime = Math.max(0, d ? Math.min(d, x) : x); } catch (e) {} };
      switch (op) {
        case 'playPause': if (v.paused) { if (v.ended) seek(0); play(v); } else v.pause(); break;
        case 'play': if (v.ended) seek(0); play(v); break;
        case 'pause': v.pause(); break;
        case 'mute': v.muted = true; break;
        case 'unmute': v.muted = false; break;
        case 'muteUnmute': v.muted = !v.muted; break;
        case 'skipForward': seek(v.currentTime + k); break;
        case 'skipBackward': seek(v.currentTime - k); break;
        case 'skipTo': seek(k); break;
        default: return 0;
      }
      return 1;
    },
  };
  addEventListener('hashchange', settle);
  addEventListener('pageshow', settle);
  settle();
})();
