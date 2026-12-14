(() => {
  // Key/gamepad presses and releases, as the player plays them: on the screen shown (the top
  // overlay first), a press without a hold time fires as its key goes down, one with a hold time
  // once its key has been held that long (letting go sooner cancels it), and of the releases the
  // key was held long enough for, the one asking the longest hold fires as it comes back up.
  const AL = { ' ': 'SPACE', Spacebar: 'SPACE', Esc: 'ESCAPE', Left: 'ARROWLEFT', Right: 'ARROWRIGHT', Up: 'ARROWUP', Down: 'ARROWDOWN', Return: 'ENTER' };
  const PADS = ['A', 'B', 'X', 'Y', 'LB', 'RB', 'LT', 'RT', 'VIEW', 'MENU', 'LS', 'RS', 'UP', 'DOWN', 'LEFT', 'RIGHT', 'HOME'].map(b => 'GAMEPAD ' + b);
  const held = new Map();
  const hold = a => +(a.dataset.hold || 0);
  const keysIn = (s, name, m, up) => (s ? [...s.querySelectorAll('a[data-key]')] : []).filter(a => a.dataset.key === m + ':' + name && ('up' in a.dataset) === up);
  const owns = (name, m) => keysIn(shown(), name, m, false).length + keysIn(shown(), name, m, true).length > 0;
  const down = (name, m) => {
    const old = held.get(name);
    if (old) old.t.forEach(clearTimeout);
    const h = { m, since: performance.now(), fired: new Set(), t: [], owned: owns(name, m) };
    held.set(name, h);
    if (!h.owned) return false;
    const s = shown();
    const now = keysIn(s, name, m, false).find(a => !hold(a));
    if (now) fire(now);
    // Each hold time is timed from now and plays on whatever shows when it is due.
    for (const ms of new Set(keysIn(s, name, m, false).map(hold).filter(x => x > 0))) {
      h.t.push(setTimeout(() => {
        if (held.get(name) !== h) return;
        const a = keysIn(shown(), name, m, false).find(a => hold(a) === ms && !h.fired.has(a));
        if (a) {
          h.fired.add(a);
          fire(a);
        }
      }, ms));
    }
    return true;
  };
  const up = name => {
    const h = held.get(name);
    if (!h) return false;
    held.delete(name);
    h.t.forEach(clearTimeout);
    if (!h.owned) return false;
    const long = performance.now() - h.since + 1;
    let best = null;
    for (const a of keysIn(shown(), name, h.m, true)) if (hold(a) <= long && (!best || hold(a) > hold(best))) best = a;
    if (best) fire(best);
    return true;
  };
  const nameOf = e => {
    const c = e.code || '';
    if (/^Key[A-Z]$/.test(c)) return c.slice(3);
    if (/^Digit\d$/.test(c)) return c.slice(5);
    return (AL[e.key] || e.key || '').toUpperCase();
  };
  const modsOf = e => (e.ctrlKey ? 'c' : '') + (e.altKey ? 'a' : '') + (e.shiftKey ? 's' : '') + (e.metaKey ? 'm' : '');
  document.addEventListener('keydown', e => {
    const name = nameOf(e);
    if (e.repeat) {
      if (held.get(name)?.owned) e.preventDefault();
      return;
    }
    if (down(name, modsOf(e))) e.preventDefault();
  });
  document.addEventListener('keyup', e => {
    if (up(nameOf(e))) e.preventDefault();
  });
  // Keys let go of while the page is away play no release.
  addEventListener('blur', () => {
    for (const h of held.values()) h.t.forEach(clearTimeout);
    held.clear();
  });
  // Controller buttons, by their place in the standard layout, polled while a controller is on.
  let pads = null;
  const poll = () => {
    let any = false;
    for (const g of navigator.getGamepads ? navigator.getGamepads() : []) {
      if (!g) continue;
      any = true;
      const was = pads[g.index] || [];
      const now = g.buttons.map(b => b.pressed);
      now.forEach((p, i) => {
        if (i >= PADS.length) return;
        if (p && !was[i]) down(PADS[i], '');
        else if (!p && was[i]) up(PADS[i]);
      });
      pads[g.index] = now;
    }
    if (any) requestAnimationFrame(poll);
    else pads = null;
  };
  addEventListener('gamepadconnected', () => {
    if (!pads) {
      pads = {};
      requestAnimationFrame(poll);
    }
  });
})();
