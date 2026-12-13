// Fixed and sticky layers (`.p[data-pin]`): each is drawn on its own over the screen, and the
// browser keeps it in place as what it sits in scrolls (`position: sticky`), the screen's scroll
// box (`.v`) or, in the fill layout, the window. So it moves with the scroll itself, never a frame
// behind it as a layer a script moves on each scroll would.
// Sticky sticks at the view's edge once it gets there; fixed sticks where it is when nothing has
// scrolled, its distance from the view's edge, which this script works out (again when the window
// or the screen shown changes: never while scrolling, so the scroll is the browser's alone).
(() => {
  const pins = [...document.querySelectorAll('.p[data-pin]')];
  if (!pins.length) return;
  const place = () => {
    for (const p of pins) {
      if (p.dataset.pin === 'sticky') {
        p.style.top = p.style.left = '0px';
        continue;
      }
      // The box it sticks in doesn't move with it: its place, less the view's, plus how far the
      // view has scrolled, is where the layer is when nothing has scrolled.
      const r = p.parentElement.getBoundingClientRect();
      if (!r.width && !r.height) continue;
      const v = p.closest('.v');
      let x, y;
      if (v) {
        const o = v.getBoundingClientRect();
        x = r.left - o.left - v.clientLeft + v.scrollLeft;
        y = r.top - o.top - v.clientTop + v.scrollTop;
      } else {
        x = r.left + scrollX;
        y = r.top + scrollY;
      }
      p.style.left = `${Math.round(x)}px`;
      p.style.top = `${Math.round(y)}px`;
    }
  };
  addEventListener('resize', place);
  addEventListener('hashchange', place);
  addEventListener('load', place);
  // A screen shown another way (an overlay, a while-hovering screen) is placed as it first shows.
  if (typeof ResizeObserver === 'function') {
    const o = new ResizeObserver(place);
    for (const s of document.querySelectorAll('.s')) o.observe(s);
  }
  place();
})();
