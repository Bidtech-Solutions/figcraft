// Overlays (`OV`): a screen shown over the current one, as the player shows it. Each open overlay
// is a layer over the whole window (`.ovl`) holding a box at the base screen (the device's screen,
// else the screen as far as the window shows it) with the overlay's background and the overlay's
// own screen, moved there from where it waits and put back when it closes. Only the top overlay
// takes input; a click outside it closes it when it says so, and the click goes no further. Back
// closes the top overlay first; going to a screen closes them all.
// `OV[k]`: {s: its screen, p: position (c, tl, tc, tr, bl, bc, br, m), a: placed on the screen
// (s) or the layer that opened it (ti inside, to outside), o: manual offset from that layer,
// c: closes on a click outside, b: background, t: [x, y, fade, ms, easing] how it opens},
// or {s, sw: 1, t} to swap the top overlay for screen s.
(() => {
  const stack = [];
  const leaving = [];
  const base = () => {
    const sc = document.querySelector('.scr');
    if (sc) return sc.getBoundingClientRect();
    const s = under(), r = (s.querySelector('.v') || s).getBoundingClientRect();
    return { left: Math.max(r.left, 0), top: Math.max(r.top, 0), right: Math.min(r.right, innerWidth), bottom: Math.min(r.bottom, innerHeight) };
  };
  // Pixels per design unit: the base screen's.
  const scale = () => {
    const s = under();
    return s.getBoundingClientRect().width / (+s.dataset.w || 1);
  };
  const anchor = o => {
    const a = o.ae;
    if (!a || !a.isConnected) return null;
    const r = a.getBoundingClientRect();
    return r.width || r.height ? r : null;
  };
  const place = o => {
    const b = base(), k = scale(), sp = o.sp, el = o.el;
    o.box.style.cssText = `left:${b.left}px;top:${b.top}px;width:${b.right - b.left}px;height:${b.bottom - b.top}px`;
    el.style.width = (+el.dataset.w || 0) * k + 'px';
    const w = el.offsetWidth, h = el.offsetHeight, a = anchor(o);
    let p = sp.p || 'c', off = sp.o ? [sp.o[0] * k, sp.o[1] * k] : null;
    // On the layer that opened it: placed against that layer, as a manual offset.
    if (a && sp.a && sp.a !== 's' && p !== 'm') {
      const out = sp.a === 'to';
      off = [
        p.endsWith('l') ? 0 : p.endsWith('r') ? a.width - w : (a.width - w) / 2,
        p[0] === 't' ? (out ? -h : 0) : p[0] === 'b' ? (out ? a.height : a.height - h) : (a.height - h) / 2,
      ];
      p = 'm';
    }
    const cx = (b.left + b.right - w) / 2, cy = (b.top + b.bottom - h) / 2;
    let x = cx, y = cy;
    if (p[0] === 't') y = b.top;
    else if (p[0] === 'b') y = b.bottom - h;
    if (p === 'tl' || p === 'bl') x = b.left;
    else if (p === 'tr' || p === 'br') x = b.right - w;
    if (p === 'm' && a) {
      x = a.left + (off ? off[0] : 0);
      y = off ? a.top + off[1] : a.bottom;
    }
    el.style.left = x - b.left + 'px';
    el.style.top = y - b.top + 'px';
  };
  // Its opening motion, backwards when it closes; `done` once it ends.
  const play = (o, back, done) => {
    const m = o.m;
    if (!m || R.matches || !o.el.animate) return done && done();
    const [x, y, fade, ms, easing] = m;
    const opt = { duration: ms, easing, direction: back ? 'reverse' : 'normal', fill: 'both' };
    try {
      const a = o.el.animate([{ transform: `translate(${x * 100}%,${y * 100}%)`, opacity: fade ? 0 : 1 }, { transform: 'none', opacity: 1 }], opt);
      const d = o.bd.animate([{ opacity: 0 }, { opacity: 1 }], opt);
      a.onfinish = () => {
        if (done) return done();
        a.cancel();
        d.cancel();
      };
    } catch (e) {
      if (done) done();
    }
  };
  const remove = o => {
    o.tm.forEach(clearTimeout);
    o.el.querySelectorAll('video').forEach(v => v.pause());
    o.el.style.cssText = o.css;
    o.ph.replaceWith(o.el);
    o.root.remove();
    const i = leaving.indexOf(o);
    if (i >= 0) leaving.splice(i, 1);
  };
  const open = (sp, ae, m) => {
    const el = document.getElementById('s' + sp.s);
    if (!el || el === under() || stack.some(o => o.el === el)) return 0;
    leaving.filter(o => o.el === el).forEach(remove);
    const ph = document.createComment('');
    el.before(ph);
    const root = document.createElement('div'), box = document.createElement('div'), bd = document.createElement('div');
    root.className = 'ovl';
    root.style.zIndex = 5 + stack.length;
    bd.className = 'bd';
    if (sp.b) bd.style.background = sp.b;
    const o = { sp, el, ph, root, box, bd, ae, m, css: el.style.cssText, tm: [] };
    box.append(bd, el);
    root.append(box);
    document.body.append(root);
    stack.push(o);
    // A click outside it: closes it when it says so, and goes no further.
    root.addEventListener('click', e => {
      if (stack[stack.length - 1] !== o || el.contains(e.target)) return;
      e.preventDefault();
      e.stopPropagation();
      if (sp.c) close();
    });
    place(o);
    play(o, false);
    if (VID) VID.show(el);
    if (STA) STA.show(el);
    // Its After delays, timed from when it opens.
    el.querySelectorAll('a[data-after]').forEach(a => {
      const t = setTimeout(() => stack.includes(o) && fire(a), Math.min(+a.dataset.after, 2e9));
      o.tm.push(t);
    });
    // Its text is fitted to its lines now that it shows.
    dispatchEvent(new Event('resize'));
    return 1;
  };
  const close = instant => {
    const o = stack.pop();
    if (!o) return 0;
    o.tm.forEach(clearTimeout);
    if (instant) remove(o);
    else {
      o.root.style.pointerEvents = 'none';
      leaving.push(o);
      play(o, true, () => remove(o));
    }
    return 1;
  };
  const clear = () => {
    while (stack.length) close(1);
    while (leaving.length) remove(leaving[0]);
  };
  const swap = sp => {
    const top = stack[stack.length - 1];
    if (!top) return open({ s: sp.s, p: 'c', a: 's', c: 1 }, trg, sp.t);
    if (document.getElementById('s' + sp.s) === top.el) return 0;
    stack.pop();
    remove(top);
    return open({ ...top.sp, s: sp.s }, top.ae, sp.t);
  };
  OVL = {
    top: () => (stack.length ? stack[stack.length - 1].el : null),
    // What `go` does with `t` here; undefined: `go` goes on with it.
    go: t => {
      if (t === 'back') return stack.length ? close() : undefined;
      if (t === 'close') return close();
      if (t.startsWith('ov:')) {
        const sp = OV[+t.slice(3)];
        return !sp ? 0 : sp.sw ? swap(sp) : open(sp, trg, sp.t);
      }
      if (t[0] === '#') clear();
    },
    clear,
  };
  addEventListener('resize', () => stack.forEach(place));
})();
