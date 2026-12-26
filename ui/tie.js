// What belongs to a clip stays with it (0.10): a camera, and the sound that was loosened from a clip,
// can't be dragged out of place by accident.
//   layer.sync = { m, d }   the media of the clip it belongs to, and how many seconds its own file is
//                           ahead of the clip's file at the same moment: enough to find its place again
//                           after any split, trim, move or change of speed.
//   layer.lock              true or false once someone chose; without it, what has a clip is locked.
/** Remember that layer `l` belongs to clip `i`, as it lies now. */
function tieTo(l, i) { l.sync = { m: i.m, d: +(srcTime(l, 0) - srcTime(i, l.at - tmStart(i))).toFixed(4) }; }
/** The clip it belongs to and where it should start. A clip can be there more than once: the closest. */
function tieOf(l) {
  if (!l.sync) return null;
  const s = starts(); let best = null, far = Infinity;
  st.doc.items.forEach((i, k) => {
    if (i.m !== l.sync.m || i.still) return;
    const src = srcTime(l, 0) - l.sync.d, at = Math.round(s[k] + (i.slow ? tmLocal(i, src) : (src - val(i, "in")) / val(i, "speed") * FPS));
    const d = Math.abs(at - l.at) + (l.at < s[k] + i.len && l.at + l.len > s[k] ? 0 : .5);
    if (d < far) { far = d; best = { i, at, start: s[k] }; }
  });
  return best;
}
const tieLocked = (l) => l.lock ?? !!tieOf(l);
/** The clip that a locked layer goes along with, or null. */
const tieOwner = (l) => (l.sync && l.lock !== false ? tieOf(l) : null);
/** Whether it is cut and sped up along with its clip, instead of only moved. */
const tieCuts = (l, k = 1) => isCam(l) || l.lock !== false && !!l.sync && (!!stMedia(l)?.of || k === 1);
/** In a project from before this: what belongs to which clip. */
function tieAll(doc) {
  for (const l of doc.layers) {
    const m = doc.media[l.m];
    if (l.sync || !m) continue;
    if (m.of) { l.sync = { m: m.of, d: 0 }; continue; }
    if (!m.camera_of && !m.cam) continue;
    const key = m.camera_of && Object.keys(doc.media).find((k) => doc.media[k].clip === m.camera_of);
    const off = key && mo.data ? moClips().find((c) => c.id === m.camera_of)?.camera?.offset : null;
    if (Number.isFinite(off)) { l.sync = { m: key, d: -off }; continue; }
    // Not known any more: then the place where it lies is the right one.
    const s = starts(), k = doc.items.findIndex((i, n) => (!key || i.m === key) && l.at < s[n] + i.len && l.at + l.len > s[n]);
    if (k >= 0) tieTo(l, doc.items[k]);
  }
}
/** Dragging something that is locked. */
function tieSay(l) {
  moSay(tieOwner(l) ? T("This is locked to its clip, so they stay in step. Click the lock on it to move it.") : T("This is locked. Click the lock on it to move it."));
  const b = tlEls.get(l.id)?.querySelector(".tl-lock");
  if (b && motionOk()) b.animate([{ scale: 1 }, { scale: 1.6 }, { scale: 1 }], { duration: 320, easing: EASE });
}
function tieSet(v, on) {
  stEdit(() => { for (const l of v) { if (on === !!tieOf(l)) delete l.lock; else l.lock = on; } }, { anim: false });
  moSay(on ? T("Locked. It can't be dragged by accident now.") : T("Unlocked. You can drag it now."));
}
/** Back to the moment of the clip where it belongs, and locked again. */
function tieBack(l) {
  const o = tieOf(l);
  if (!o) return;
  // Only the part that falls on the clip; a loose sound may begin earlier or go on longer.
  const cam = !stMedia(l).of, front = Math.max(0, cam ? o.start - o.at : -o.at), left = cam ? o.start + o.i.len - o.at - front : Infinity;
  if (l.len - front < 6 || left < 6) return moSay(T("The part of the clip where it belongs is cut away."));
  stEdit(() => {
    const n = findItem(l.id);
    n.at = o.at + trimItem(n, front, 0);
    if (n.len > left) trimItem(n, 0, n.len - left);
    delete n.lock;
  });
  tlShow(l.at);
  moSay(T("Back in its place, and locked to the clip."));
}
const tieOff = (l) => { const o = tieOf(l); return o ? l.at - o.at : 0; };   // frames from its place

// ---------- what you see of it ----------
tmWhen(() => au.marks.push((e, i) => {
  if (inMain(i.id)) return;
  const name = e.querySelector(".tl-name"), show = !!i.sync && !!tieOf(i) || i.lock, on = show && tieLocked(i), off = show && Math.abs(tieOff(i)) > 1;
  let b = name.querySelector(".tl-lock");
  if (!show) return b?.remove();
  if (!b) { b = mk("b", "tl-lock"); name.prepend(b); b.key = ""; }
  const key = `${on}${off}`;
  if (b.key === key) return;
  b.key = key; b.innerHTML = TIE_PIC[on ? "on" : "off"]; b.classList.toggle("open", !on); b.classList.toggle("moved", off);
  b.title = [on ? T("Locked. Click to be able to drag it.") : T("Not locked. Click to lock it."), off ? T("It is not in its own place.") : ""].filter(Boolean).join("\n");
}));
const tieSvg = (d) => `<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="5" y="11" width="14" height="9.5" rx="2"/><path d="${d}"/></svg>`;
const TIE_PIC = { on: tieSvg("M8 11V8a4 4 0 0 1 8 0v3"), off: tieSvg("M8 11V7a4 4 0 0 1 7.6-1.7") };
TM.down.unshift((e) => {
  const b = e.button === 0 && e.target.closest(".tl-lock");
  if (!b) return false;
  const l = findItem(b.closest(".tl-c").dataset.id);
  stPause();
  if (!st.sel.has(l.id)) select(l.id);
  tieSet([l], !tieLocked(l));
  return true;
});
(TM.panel.place ||= []).push((i) => {
  if (inMain(i.id) || !i.sync || !tieOf(i)) return null;
  const on = tieLocked(i), off = tieOff(i), v = [hint(on ? T("It goes along with the clip and can't be dragged away.") : T("You can drag it. It does not stay in step with the clip."))];
  if (Math.abs(off) > 1) v.push(hint(off > 0 ? TF("Now {time} later than its own place.", { time: secsText(off) }) : TF("Now {time} earlier than its own place.", { time: secsText(-off) })), btn(T("Back to its place"), () => tieBack(findItem(i.id)), "wide primary"));
  v.push(btn(on ? T("Unlock") : T("Lock it here"), () => tieSet([findItem(i.id)], !on), "wide"));
  return block(on ? T("Locked to the clip") : T("Not locked"), ...v);
});
TM.menu.push((c) => {
  if (!c.i || c.main || st.sel.size > 1) return [];
  const on = tieLocked(c.i);
  return [{ g: 44, label: on ? T("Unlock") : T("Lock"), click: () => tieSet([findItem(c.i.id)], !on) }, ...(Math.abs(tieOff(c.i)) > 1 ? [{ g: 44, label: T("Back to its place"), click: () => tieBack(findItem(c.i.id)) }] : [])];
});
