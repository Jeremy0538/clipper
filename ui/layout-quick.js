// The quick editor: saving beside the picture or in a row under it, whichever leaves the
// biggest picture (16:9). Both grow with the window, so nothing jumps.
function edFitLayout() {
  const v = $("view-editor"), W = v.clientWidth - 32, H = v.clientHeight;
  if (W <= 0) return;
  const high = (q) => v.querySelector(q).offsetHeight, free = H - high(".ed-head") - high(".ed-transport") - high("#ed-timeline") - high("#ed-scroll") - 38 - 66;
  // Beside needs 480 px for the row under the picture; under 590 px the tools take two rows.
  const room = W - clamp(v.clientWidth * .26, 236, 300), beside = room < 480 ? 0 : Math.min(room, (free - (room < 590 ? 44 : 0)) * 16 / 9), under = Math.min(W, (free - 51) * 16 / 9);
  v.classList.toggle("ed-under", under > beside + .5);
}
addEventListener("DOMContentLoaded", () => new ResizeObserver(edFitLayout).observe($("view-editor")));
