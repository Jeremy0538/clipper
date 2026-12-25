// The play keys of both editors. The inner arrows: a click is one frame (studio.js, editor.js),
// holding one goes through the video fast. The outer ones go to the cut before or after the line.
function holdKey(b, go) {
  let wait = 0, run = 0, held = false;
  const stop = () => { clearTimeout(wait); clearInterval(run); b.classList.remove("held"); };
  b.addEventListener("pointerdown", (e) => {
    if (e.button) return;
    stop(); held = false; b.setPointerCapture(e.pointerId);
    wait = setTimeout(() => { held = true; b.classList.add("held"); run = setInterval(go, 50); }, 300);
  });
  for (const k of ["pointerup", "pointercancel", "lostpointercapture"]) b.addEventListener(k, stop);
  addEventListener("blur", stop);
  b.addEventListener("contextmenu", (e) => { if (held) e.preventDefault(); });
  // Letting go is not a click for one more frame.
  b.addEventListener("click", (e) => { if (held) { held = false; e.stopImmediatePropagation(); } }, true);
}
addEventListener("DOMContentLoaded", () => {
  const FAST = .2;   // seconds of video, 20 times a second
  const studio = (t) => { stSeek(t); tlShow(st.t); };
  for (const [id, d] of [["st-prev-f", -1], ["st-next-f", 1]]) holdKey($(id), () => { if (st.doc) { stPause(); studio(st.t + d * FAST * FPS); } });
  for (const [id, d] of [["ed-frame-back", -1], ["ed-frame-fwd", 1]]) holdKey($(id), () => { if (ed.info) { edv.pause(); seekTo(snap(edNow() + d * FAST)); } });
  // While it plays, "previous" just after a cut means the one before that.
  const near = (v, now, d, slack) => (d < 0 ? v.findLast((x) => x < now - slack) ?? v[0] : v.find((x) => x > now) ?? v.at(-1));
  for (const [id, d] of [["st-prev-c", -1], ["st-next-c", 1]]) $(id).onclick = () => { if (st.doc?.items.length) { st.stopAt = null; studio(near(starts(), st.t, d, st.playing ? FPS / 2 : 0)); } };
  for (const [id, d] of [["ed-prev-c", -1], ["ed-next-c", 1]]) $(id).onclick = () => {
    if (!ed.info) return;
    const v = [ed.start, ...ed.segs.map((s) => s.a).filter((t) => t > ed.start && t < ed.end), ed.end], half = .5 / fps();
    const t = near(v, edNow() + (d > 0 ? half : -half), d, edv.paused ? 0 : .5);
    seekTo(t === ed.end ? Math.max(ed.start, ed.end - .05) : t);
  };
});
