// Fixed and sticky layers (`.p[data-pin]`): each is drawn on its own over the screen and moved
// as what it sits in scrolls, the screen's scroll box (`.v`) or, in the fill layout, the window.
// Fixed stays where it is in the view; sticky scrolls until it reaches the view's edge, then stays.
(() => {
  const pins = [...document.querySelectorAll('.p[data-pin]')];
  if (!pins.length) return;
  const place = () => {
    for (const p of pins) {
      const v = p.closest('.v');
      let x, y;
      if (v) {
        x = v.scrollLeft;
        y = v.scrollTop;
      } else {
        const r = p.closest('.s').getBoundingClientRect();
        x = Math.max(0, -r.left);
        y = Math.max(0, -r.top);
      }
      if (p.dataset.pin === 'sticky') {
        x = Math.max(0, x - p.offsetLeft);
        y = Math.max(0, y - p.offsetTop);
      }
      p.style.transform = x || y ? `translate(${x}px,${y}px)` : '';
    }
  };
  addEventListener('scroll', place, { capture: true, passive: true });
  addEventListener('resize', place);
  addEventListener('hashchange', place);
  place();
})();
