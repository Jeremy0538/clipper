// Linux: Settings opens, closes and changes section without missed frames. WebKitGTK stands still
// for about 50 ms whenever a CSS animation there starts or ends, so the same movements are drawn
// here frame by frame, and the closed window stays laid out, unseen. Follows the classes that
// main.js sets ("hidden", "closing"); the timing is that of style.css.
(() => {
  if (!window.CLIPPER_MEDIA) return;   // only Linux has it
  document.documentElement.classList.add("glide");
  const view = document.getElementById("view-settings"), box = view.querySelector(".settings");
  const still = matchMedia("(prefers-reduced-motion: reduce)");
  const runs = new Map();   // what moves -> its number, so that a newer movement stops the older
  function glide(key, ms, draw, clear) {
    const n = (runs.get(key) || 0) + 1, t0 = performance.now();
    runs.set(key, n);
    if (still.matches) return clear();
    const step = () => {
      if (runs.get(key) !== n) return;
      const p = Math.min(1, (performance.now() - t0) / ms);
      if (p >= 1) return clear();
      draw(p);
      requestAnimationFrame(step);
    };
    step();
  }
  const out = (p) => 1 - (1 - p) ** 3;
  const clear = () => { view.style.opacity = box.style.transform = ""; };
  let was = "hidden";
  function follow() {
    const c = view.classList, now = c.contains("hidden") ? "hidden" : c.contains("closing") ? "closing" : "open";
    if (now === was) return;
    const from = was === "closing" ? +view.style.opacity || 0 : 0;   // opened again while it fades
    was = now;
    view.inert = now === "hidden";   // no keys or clicks in the unseen window
    if (now === "open") glide(view, 220, (p) => {
      const q = from + (1 - from) * out(p);
      view.style.opacity = q; box.style.transform = `translateY(${10 * (1 - q)}px) scale(${.96 + .04 * q})`;
    }, clear);
    // Stays gone at the end, until "hidden" takes over.
    else if (now === "closing") glide(view, 160, (p) => {
      view.style.opacity = 1 - p * p; box.style.transform = `translateY(${6 * p * p}px) scale(${1 - .03 * p * p})`;
    }, () => { view.style.opacity = 0; });
    else { runs.set(view, (runs.get(view) || 0) + 1); clear(); }
  }
  view.inert = view.classList.contains("hidden");
  if (!view.inert) was = "open";
  new MutationObserver(follow).observe(view, { attributeFilter: ["class"] });

  // Another section eases in, but not together with the window.
  for (const s of view.querySelectorAll(".sec")) {
    let hid = s.classList.contains("hidden");
    new MutationObserver(() => {
      const h = s.classList.contains("hidden");
      if (h === hid) return;
      hid = h;
      const end = () => { s.style.opacity = s.style.transform = ""; };
      if (h || was !== "open") { runs.set(s, (runs.get(s) || 0) + 1); return end(); }
      glide(s, 180, (p) => { const q = out(p); s.style.opacity = q; s.style.transform = `translateY(${6 * (1 - q)}px)`; }, end);
    }).observe(s, { attributeFilter: ["class"] });
  }

  // The tap of the buttons that open it.
  for (const b of document.querySelectorAll(".tab")) {
    b.addEventListener("click", () => glide(b, 160, (p) => {
      b.style.scale = p < .4 ? 1 - .1 * p : .96 + (p - .4) / 15;
    }, () => { b.style.scale = ""; b.classList.remove("tap"); }));
  }
})();
