// Interactive components (`.ci`): each variant an instance can change to is a picture of its own
// (`data-h`: the instance, `data-k`: the variant, `data-i`: the one it starts with), with its links
// and text. One shows at a time. Change to arrives as `go('st:<instance>:<variant>:<ms>[:s]')`,
// fading the variant in over `ms` (`s`: smart animate, its layers that change moving as sprites,
// see `smart.js`), and returns the change back (while hovering and while pressing undo it
// as they end). Variants start over when their screen shows or their overlay opens, as in the
// player, and a variant's After delay links (`a[data-sa]`) count from when it shows.
(() => {
  const all = [...document.querySelectorAll('.ci')];
  if (!all.length) return;
  const shows = e => !e.hidden && (e.offsetParent !== null || !!e.closest('.ovl'));
  const cur = {};
  const arm = e => {
    const k = (e.gen = (e.gen || 0) + 1);
    for (const a of e.querySelectorAll('a[data-sa]')) {
      const due = performance.now() + +a.dataset.sa;
      const w = () => {
        if (e.gen !== k || !shows(e)) return;
        const r = due - performance.now();
        if (r > 0) setTimeout(w, Math.min(r, 2e9));
        else fire(a);
      };
      setTimeout(w, Math.min(+a.dataset.sa, 2e9));
    }
  };
  const refit = () => { try { dispatchEvent(new Event('resize')); } catch (x) {} };
  const show = (h, k, ms, smart) => {
    const boxes = all.filter(e => e.dataset.h === h);
    const next = boxes.find(e => e.dataset.k === k);
    const prev = cur[h] || boxes.find(e => !e.hidden);
    if (!next) return null;
    const was = prev ? prev.dataset.k : k;
    if (next === prev) return was;
    cur[h] = next;
    next.hidden = false;
    const done = () => {
      for (const e of boxes) if (e !== cur[h] && !e.hidden) { e.hidden = true; e.gen = (e.gen || 0) + 1; }
      next.style.zIndex = '';
    };
    if (ms > 0 && prev && next.animate && !R.matches) {
      next.style.zIndex = 1;
      const sv = smart && SM && typeof SV !== 'undefined' ? SV : {};
      const e = sv[`${h}:${was}>${k}`] || sv[`${h}:${k}>${was}`];
      if (e) SM.flip(e, !!sv[`${h}:${was}>${k}`], prev.querySelector('img'), next.querySelector('img'));
      next.animate([{ opacity: 0 }, { opacity: 1 }], { duration: ms, easing: 'ease' }).onfinish = done;
    } else done();
    arm(next);
    refit();
    return was;
  };
  const reset = root => {
    for (const e of root.querySelectorAll('.ci')) {
      e.hidden = !('i' in e.dataset);
      e.style.zIndex = '';
      if (e.hidden) e.gen = (e.gen || 0) + 1;
      else { cur[e.dataset.h] = e; arm(e); }
    }
    refit();
  };
  STA = {
    show: reset,
    go: t => {
      const [, h, k, ms, s] = t.split(':');
      const was = show(h, k, +ms || 0, s === 's');
      return was == null ? 0 : `st:${h}:${was}:${+ms || 0}${s ? ':' + s : ''}`;
    },
  };
  addEventListener('hashchange', () => reset(document));
  addEventListener('pageshow', e => { if (e.persisted) reset(document); });
  reset(document);
})();
