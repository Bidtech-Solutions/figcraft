// Smart animate between screens (`SA`): the layers both screens hold that move, resize, turn,
// fade or change colour are pictures of their own (sprites) that travel from their place on the
// screen left to their place on the screen shown, the one crossfading into the other, while the
// rest of the two screens dissolves (each screen's picture drawn without those layers). `SA` is
// keyed `<from>><to>><transition class>`: `a`, `b` are the two screens' pictures without the
// sprites, `ms` and `e` the timing, and `s` the sprites, each `[from picture, [x, y, w, h], to
// picture, [x, y, w, h]]` in percent of its screen's picture. Going back plays one backwards.
(() => {
  const keys = Object.keys(SA);
  if (!keys.length) return;
  const pic = s => s.querySelector('img');
  const loaded = new Set();
  const preload = s => {
    if (!s) return;
    for (const k of keys) {
      if (!k.startsWith(s.id + '>') && !k.includes('>' + s.id + '>')) continue;
      if (loaded.has(k)) continue;
      loaded.add(k);
      const e = SA[k];
      for (const src of [e.a, e.b, ...e.s.flatMap(x => [x[0], x[2]])]) new Image().src = src;
    }
  };
  const place = (r, box) => ({
    left: r.left + (box[0] * r.width) / 100 + 'px',
    top: r.top + (box[1] * r.height) / 100 + 'px',
    width: (box[2] * r.width) / 100 + 'px',
    height: (box[3] * r.height) / 100 + 'px',
  });
  let undo = null;
  SM = {
    play(f, t, k) {
      if (undo) undo();
      const fwd = SA[`${f.id}>${t.id}>t${k}`], back = !fwd && SA[`${t.id}>${f.id}>t${k}`];
      const e = fwd || back;
      if (!e) return;
      const [pf, pt] = [pic(f), pic(t)];
      if (!pf || !pt) return;
      const [rf, rt] = [pf.getBoundingClientRect(), pt.getBoundingClientRect()];
      const was = [pf.src, pt.src];
      pf.src = fwd ? e.a : e.b;
      pt.src = fwd ? e.b : e.a;
      const layer = document.createElement('div');
      layer.className = 'sm';
      const opt = { duration: e.ms, easing: e.e, fill: 'both' };
      for (const [a, ab, b, bb] of e.s) {
        const [from, fromBox, to, toBox] = fwd ? [a, ab, b, bb] : [b, bb, a, ab];
        const start = place(rf, fromBox), end = place(rt, toBox);
        for (const [src, o] of [[from, [1, 0]], [to, [0, 1]]]) {
          const img = document.createElement('img');
          img.alt = '';
          img.src = src;
          Object.assign(img.style, start);
          layer.append(img);
          img.animate([{ ...start, opacity: o[0] }, { ...end, opacity: o[1] }], opt);
        }
      }
      document.body.append(layer);
      const w = setTimeout(() => undo && undo(), e.ms + 50);
      undo = () => {
        clearTimeout(w);
        undo = null;
        layer.remove();
        [pf.src, pt.src] = was;
      };
    },
    preload,
  };
  addEventListener('hashchange', () => preload(shown()));
  preload(shown());
})();
