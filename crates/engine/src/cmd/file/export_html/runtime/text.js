// Selectable text (`.tx span`): each line of a text layer is a transparent span over its picture,
// placed and sized in the screen's units. Its font size follows the line's height (`data-k`:
// font size over line height), then it is stretched to the line's width, so a selection or a
// search covers the words drawn underneath. Text that shows a variable (`.vx span`) is drawn as
// it is: its font size (`data-f`, in the file's units) scales with its screen.
(() => {
  const spans = [...document.querySelectorAll('.tx span')];
  const shows = [...document.querySelectorAll('.vx span')];
  if (!spans.length && !shows.length) return;
  const fit = () => {
    for (const s of spans) {
      if (!s.offsetParent) continue;
      s.style.transform = '';
      s.style.fontSize = s.clientHeight * (+s.dataset.k || 0.8) + 'px';
      const natural = s.scrollWidth;
      if (natural > 0) s.style.transform = `scaleX(${s.clientWidth / natural})`;
    }
    for (const s of shows) {
      const sc = s.closest('.s');
      if (s.offsetParent && sc) s.style.fontSize = (sc.clientWidth * +s.dataset.f) / (+sc.dataset.w || sc.clientWidth) + 'px';
    }
  };
  addEventListener('resize', fit);
  addEventListener('hashchange', fit);
  // An overlay or a variant that shows text: sized once the click that shows it is done.
  addEventListener('click', () => setTimeout(fit, 0), true);
  fit();
})();
