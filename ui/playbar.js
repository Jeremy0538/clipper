// The play keys under a loose video (a friend's clip, the finished export, the test clip): the
// same size and pictures as in the editors, instead of the browser's own small ones.
const PB = {
  prev: '<path d="M18.3 6.3v11.4L9.7 12z"/><path class="bar" d="M5.9 6.3v11.4"/>',
  next: '<path d="M5.7 6.3v11.4l8.6-5.7z"/><path class="bar" d="M18.1 6.3v11.4"/>',
  play: '<path class="on" d="M8.2 6.8v10.4M15.8 6.8v10.4"/><path class="off" d="M7.9 5.6v12.8L18.5 12z"/>',
  sound: '<path d="M4 9.5h3.5L12 5.5v13l-4.5-4H4z"/><path class="on" d="M15.5 9a4 4 0 0 1 0 6M18.2 6.5a7.5 7.5 0 0 1 0 11"/><path class="off" d="M16 9.5l5 5M21 9.5l-5 5"/>',
  full: '<path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5"/>',
};
const pbSvg = (k) => `<svg class="ico" viewBox="0 0 24 24" aria-hidden="true">${PB[k]}</svg>`;
/** Puts the bar under `v`. `prev` and `next` are buttons that are there already; `start` and `end` go to the sides. */
function playBar(v, { prev, next, start, end } = {}) {
  const box = mk("div", "pv"), bar = mk("div", "pb"), seek = mk("input", "pb-seek"), vol = mk("input", "pb-vol"), time = mk("span", "pb-time");
  const key = (k, cls) => { const b = mk("button", cls); b.type = "button"; b.innerHTML = pbSvg(k); return b; };
  const play = key("play", "primary pb-k"), sound = key("sound", "icon-btn pb-sound"), full = key("full", "icon-btn"), keys = mk("div", "pb-keys"), left = mk("div", "pb-l"), right = mk("div", "pb-r");
  Object.assign(seek, { type: "range", min: 0, max: 1, step: "any", value: 0 });
  Object.assign(vol, { type: "range", min: 0, max: 100, step: 1 });
  for (const [b, k] of [[prev, "prev"], [next, "next"]]) if (b) { b.classList.add("pb-k"); b.innerHTML = pbSvg(k); }
  v.replaceWith(box);
  v.removeAttribute("controls"); v.tabIndex = -1;
  keys.append(...[prev, play, next].filter(Boolean));
  left.append(...[start, time].filter(Boolean)); right.append(...[sound, vol, full, end].filter(Boolean));
  bar.append(seek, left, keys, right); box.append(v, bar);
  const names = () => {
    play.title = v.paused ? T("Play (Space)") : T("Pause (Space)"); play.setAttribute("aria-label", play.title);
    full.title = T("Full screen"); sound.title = T("Volume"); seek.setAttribute("aria-label", T("Place in the video"));
    for (const [e, t] of [[full, full.title], [sound, sound.title], [vol, sound.title]]) e.setAttribute("aria-label", t);
  };
  const fill = (r) => r.style.setProperty("--fill", (r.max > 0 ? r.value / r.max * 100 : 0) + "%");
  let held = false, raf = 0;
  const show = () => {
    const d = Number.isFinite(v.duration) ? v.duration : 0;
    seek.max = d || 1; seek.disabled = !d;
    if (!held) seek.value = v.currentTime;
    fill(seek);
    const t = `${fmtClock(held ? +seek.value : v.currentTime)} / ${fmtClock(d)}`;
    if (time.textContent !== t) time.textContent = t;
  };
  const run = () => { show(); raf = v.paused ? 0 : requestAnimationFrame(run); };
  const state = () => { play.classList.toggle("on", !v.paused); names(); if (!raf) run(); };
  const loud = () => { vol.value = v.muted ? 0 : v.volume * 100; sound.classList.toggle("on", +vol.value > 0); fill(vol); };
  const toggle = () => { if (v.paused) v.play().catch(() => {}); else v.pause(); };
  const go = (t) => { v.currentTime = Math.max(0, Math.min(t, +seek.max)); show(); };
  for (const e of ["play", "pause", "ended", "emptied"]) v.addEventListener(e, state);
  for (const e of ["loadedmetadata", "durationchange", "seeked"]) v.addEventListener(e, show);
  v.addEventListener("volumechange", loud);
  seek.oninput = () => { held = true; if (!v.seeking) v.currentTime = +seek.value; show(); };
  seek.onchange = () => { held = false; v.currentTime = +seek.value; show(); };
  vol.oninput = () => { v.muted = false; v.volume = vol.value / 100; };
  sound.onclick = () => { if (!v.muted && v.volume) v.muted = true; else { v.muted = false; v.volume = v.volume || 1; } };
  play.onclick = v.onclick = toggle;
  const whole = () => (document.fullscreenElement ? document.exitFullscreen() : box.requestFullscreen()).catch(() => {});
  full.onclick = v.ondblclick = whole;
  box.addEventListener("keydown", (e) => {
    if (e.ctrlKey || e.altKey || e.metaKey) return;
    const step = e.shiftKey ? 5 : 1;
    if (e.key === " ") toggle();
    else if ((e.key === "ArrowLeft" || e.key === "ArrowRight") && e.target !== vol) go(v.currentTime + (e.key === "ArrowLeft" ? -step : step));
    else return;
    e.preventDefault(); e.stopPropagation();
  });
  // The button that was used keeps the focus, but Space always plays.
  box.addEventListener("keyup", (e) => { if (e.key === " ") e.preventDefault(); });
  v.pbFocus = () => play.focus({ preventScroll: true });
  loud(); state(); show();
}
addEventListener("DOMContentLoaded", () => {
  playBar($("mo-video"), { prev: $("mo-prev"), next: $("mo-p-next"), start: $("mo-p-name"), end: $("mo-close") });
  document.querySelector(".mo-p-bar")?.remove();
  playBar($("st-ex-v")); playBar($("su-test-video"));
});
