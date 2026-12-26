// The volume on the clip itself: a line over the wave to drag, with points for a part that is
// louder or softer.   item.vp  [[second in the file, volume], …] on top of the item's own volume.
// Seconds of the file, so splitting, trimming and speed need no sums. The line's height is the
// square root of the volume (as loud as it sounds to you); the export has the same straight lines.
const AU_TOP = Math.sqrt(3);   // the top of a clip = 300 %, as the slider
const auSec = (i, frame) => +srcTime(i, frame).toFixed(3);
document.addEventListener("DOMContentLoaded", () => {
  au.curves.push((i) => i.vp?.map(([s, v]) => [auTime(i, s), Math.sqrt(v)]));
  au.marks.push(auLine);
  au.extras.push({ at: 1, make(v) {
    const i = v[0];
    if (v.length > 1) return null;
    if (i.vp?.length) return [mk("p", "hint", T("Drag the line on the clip. Double-click it for a point, double-click a point to remove it.")), btn(T("Remove all points"), () => stEdit(() => { delete i.vp; }), "small")];
    return btn(T("Make a part softer or louder"), () => auDip(i), "small");
  } });
});
// Two seconds from the playhead go down; from there it is dragging.
function auDip(i) {
  const at = inMain(i.id) ? starts()[st.doc.items.indexOf(i)] : i.at, n = clamp(Math.round(st.t) - at, 0, Math.max(0, i.len - 60)), end = Math.min(i.len, n + 120), edge = Math.min(9, (end - n) / 4);
  const low = [[auSec(i, n + edge), .3], [auSec(i, end - edge), .3]];
  // At the start or the end of the clip there is nothing to come down from or go up to.
  stEdit(() => { i.vp = [...(n < 6 ? [] : [[auSec(i, n), 1]]), ...low, ...(end > i.len - 6 ? [] : [[auSec(i, end), 1]])]; });
  tlShow(at + n);
}
const auHigh = (i, v) => 100 * (1 - Math.min(1, Math.sqrt(val(i, "vol") * v) / AU_TOP));
function auLine(e, i) {
  const has = stMedia(i)?.tracks?.length;
  let box = e.querySelector(".au-line");
  if (!has) return box?.remove();
  if (!box) {
    box = mk("div", "au-line");
    box.innerHTML = '<svg preserveAspectRatio="none" aria-hidden="true"><polyline class="see"/><polyline class="hit"/></svg><output></output>';
    e.querySelector(".tl-wave").after(box);
    const hit = box.querySelector(".hit");
    hit.innerHTML = "<title></title>";
    hit.addEventListener("pointerdown", (ev) => auDragLine(ev, hit, box, e.dataset.id));
    hit.addEventListener("dblclick", (ev) => { ev.stopPropagation(); auAdd(findItem(e.dataset.id), ev, box); });
  }
  const key = JSON.stringify([i.vp, val(i, "vol"), i.len, val(i, "in"), val(i, "speed"), I18N.lang()]);
  if (box.key === key) return;
  box.key = key;
  box.querySelector("title").textContent = T("Drag: louder or softer. Double-click: a point.");
  const c = i.vp?.map(([s, v]) => [auTime(i, s) * FPS, v]) || [[0, 1]], pts = [[Math.min(0, c[0][0]), c[0][1]], ...c, [Math.max(i.len, c[c.length - 1][0]), c[c.length - 1][1]]];
  box.querySelector("svg").setAttribute("viewBox", `0 0 ${i.len} 100`);
  for (const p of box.querySelectorAll("polyline")) p.setAttribute("points", pts.map(([x, v]) => `${x.toFixed(1)},${clamp(auHigh(i, v), 1, 99).toFixed(1)}`).join(" "));
  // The same buttons stay, or the one that is held or has the keyboard would be gone.
  const was = [...box.querySelectorAll(".au-pt")], n = i.vp?.length || 0;
  was.slice(n).forEach((b) => b.remove());
  for (let k = 0; k < n; k++) {
    const b = was[k] || mk("button", "au-pt"), [f, v] = c[k];
    if (!was[k]) {
      b.type = "button";
      b.addEventListener("pointerdown", (ev) => auDragPoint(ev, b, box, e.dataset.id, k));
      b.addEventListener("dblclick", (ev) => { ev.stopPropagation(); auDrop(findItem(e.dataset.id), k); });
      box.append(b);
    }
    b.hidden = f < 0 || f > i.len;
    b.style.left = `${100 * f / i.len}%`; b.style.top = `${auHigh(i, v)}%`;
    b.title = TF("{n}. Drag it, or use the arrow keys. Double-click or Delete removes it.", { n: pctText(val(i, "vol") * v * 100) });
    b.setAttribute("aria-label", TF("Volume point: {n}", { n: pctText(val(i, "vol") * v * 100) }));
  }
}
// How much further up the mouse is, as volume: near 100 % it sticks.
function auMoved(from, dy, box) {
  const q = clamp(Math.sqrt(from) - dy / box.clientHeight * AU_TOP, 0, AU_TOP), v = q * q;
  return Math.abs(q - 1) * box.clientHeight / AU_TOP < 2.5 ? 1 : +v.toFixed(3);
}
function auTell(box, v, x) { const o = box.querySelector("output"); o.textContent = pctText(v * 100); o.style.left = clamp(x, 24, Math.max(24, box.clientWidth - 24)) + "px"; }
function auDragLine(e, hit, box, id) {
  const base = JSON.parse(JSON.stringify(findItem(id))), r = box.getBoundingClientRect(), s = auSec(base, (e.clientX - r.left) / st.pps), n = base.vp?.findIndex((p) => p[0] > s) ?? -1;
  // Between two points only that part moves; else the whole clip.
  const part = base.vp && n > 0 ? [n - 1, n] : null;
  auTell(box, val(base, "vol") * (part ? Math.max(...part.map((k) => base.vp[k][1])) : 1), e.clientX - r.left);
  auHold(e, hit, id, (v) => {
    const i = findItem(id), dy = v.clientY - e.clientY, own = Math.max(.01, val(base, "vol"));
    if (part) { i.vp = i.vp.map((p) => [...p]); for (const k of part) i.vp[k][1] = +(auMoved(own * base.vp[k][1], dy, box) / own).toFixed(3); } else i.vol = auMoved(val(base, "vol"), dy, box);
    auTell(box, part ? own * Math.max(...part.map((k) => i.vp[k][1])) : i.vol, v.clientX - r.left);
  });
}
function auDragPoint(e, b, box, id, k) {
  const base = JSON.parse(JSON.stringify(findItem(id))), r = box.getBoundingClientRect(), own = Math.max(.01, val(base, "vol"));
  b.focus({ preventScroll: true });
  auTell(box, own * base.vp[k][1], e.clientX - r.left);
  auHold(e, b, id, (v) => {
    const i = findItem(id), by = (v.clientX - e.clientX) / st.pps / FPS * val(i, "speed"), at = auSec(i, 0), end = auSec(i, i.len);
    i.vp = i.vp.map((p) => [...p]);
    i.vp[k] = [+clamp(base.vp[k][0] + by, base.vp[k - 1]?.[0] + .02 || at, base.vp[k + 1]?.[0] - .02 || end).toFixed(3), +(auMoved(own * base.vp[k][1], v.clientY - e.clientY, box) / own).toFixed(3)];
    auTell(box, own * i.vp[k][1], v.clientX - r.left);
  });
}
function auAdd(i, e, box) {
  const s = auSec(i, (e.clientX - box.getBoundingClientRect().left) / st.pps), c = i.vp?.map(([a, v]) => [a, Math.sqrt(v)]);
  const v = c ? auOn(c, s) ** 2 : 1;
  if (i.vp?.some((p) => Math.abs(p[0] - s) < .02)) return;
  stEdit(() => { i.vp = [...i.vp || [], [s, +v.toFixed(3)]].sort((a, b) => a[0] - b[0]); }, { anim: false });
}
function auDrop(i, k) { stEdit(() => { i.vp = i.vp.filter((_, n) => n !== k); if (!i.vp.length) delete i.vp; }, { anim: false }); }
// Before the editor's own keys (studio.js): on a point the arrows and Delete are for the point.
addEventListener("keydown", (e) => {
  const b = e.target.closest?.(".au-pt");
  if (!b || e.ctrlKey || e.altKey || !/^(Arrow|Delete$|Backspace$)/.test(e.key)) return;
  e.preventDefault(); e.stopImmediatePropagation();
  const id = b.closest(".tl-c").dataset.id, i = findItem(id), k = [...b.parentNode.querySelectorAll(".au-pt")].indexOf(b), side = { ArrowLeft: -.05, ArrowRight: .05 }[e.key] || 0, up = { ArrowUp: .05, ArrowDown: -.05 }[e.key] || 0;
  if (!side && !up) { auDrop(i, k); return (tlEls.get(id).querySelectorAll(".au-pt")[Math.max(0, k - 1)] || document.activeElement).focus?.(); }
  const own = Math.max(.01, val(i, "vol")), [s, v] = i.vp[k];
  stEdit(() => { i.vp = i.vp.map((p) => [...p]); i.vp[k] = [+clamp(s + side, i.vp[k - 1]?.[0] + .02 || auSec(i, 0), i.vp[k + 1]?.[0] - .02 || auSec(i, i.len)).toFixed(3), +clamp(v + up / own, 0, 3 / own).toFixed(3)]; }, { key: "vp" + id + k, anim: false });
}, true);
