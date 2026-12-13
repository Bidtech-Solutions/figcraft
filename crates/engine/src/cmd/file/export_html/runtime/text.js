// Selectable text (`.tx span`): each line of a text layer is a transparent span over its picture,
// placed and sized in the screen's units. Its font size follows the line's height (`data-k`:
// font size over line height), then it is stretched to the line's width, so a selection or a
// search covers the words drawn underneath.
(() => {
  const spans = [...document.querySelectorAll('.tx span')];
  if (!spans.length) return;
  const fit = () => {
    for (const s of spans) {
      if (!s.offsetParent) continue;
      s.style.transform = '';
      s.style.fontSize = s.clientHeight * (+s.dataset.k || 0.8) + 'px';
      const natural = s.scrollWidth;
      if (natural > 0) s.style.transform = `scaleX(${s.clientWidth / natural})`;
    }
  };
  addEventListener('resize', fit);
  addEventListener('hashchange', fit);
  fit();
})();
