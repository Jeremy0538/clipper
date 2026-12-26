// A transition on the timeline is a block over both clips (0.10): as wide as it takes, and you
// drag a side to make it longer or shorter.
const cutMost = (k) => Math.floor(Math.min(180, st.doc.items[k - 1].len, st.doc.items[k].len) / 2) * 2;
let cutHeld = null;   // the transition whose side is held
/** From tlDraw: b is the button on cut k, d its transition. */
function cutSpan(b, k, d) {
  // Never narrower than its picture, so it stays one block when you zoom out.
  const wide = d ? Math.max(24, d.len * st.pps) : 0, half = wide / 2, items = st.doc.items;
  for (const [i, side] of [[items[k - 1], "--under"], [items[k], "--over"]]) {
    const e = tlEls.get(i.id);
    if (!e) continue;
    e.style.setProperty(side, half + "px");
    e.classList.toggle(side === "--over" ? "tl-from" : "tl-to", !!d);
    e.classList.toggle("tl-full", i.len * st.pps - parseFloat(e.style.getPropertyValue("--over") || 0) - parseFloat(e.style.getPropertyValue("--under") || 0) < 64);
  }
  if (!d) return;
  const span = mk("i", "tl-span" + (cutHeld === b.dataset.cut ? " held" : "")), w = wide, i = st.doc.items[k];
  span.style.width = w + "px";
  for (const side of [-1, 1]) {
    // The middle stays free to click and to move the cut, also when the block is narrow.
    const g = mk("i", "tl-side " + (side < 0 ? "l" : "r")), gw = clamp((w - 26) / 2, 10, 20);
    g.style.width = gw + "px";
    g.style.left = w / 2 + side * Math.max(w / 2 + 1 - gw / 2, 13 + gw / 2 - 5) - gw / 2 + "px";
    g.title = T("Drag to make the transition longer or shorter");
    g.onclick = (e) => e.stopPropagation();
    g.onpointerdown = (e) => cutDrag(e, i, side);
    span.append(g);
  }
  span.append(mk("b", "", secsText(d.len)));
  b.prepend(span);
}
function cutDrag(e, i, side) {
  if (e.button !== 0) return;
  e.stopPropagation(); e.preventDefault(); stPause();
  const k = st.doc.items.indexOf(i), x0 = e.clientX, from = transOf(k).len, at = starts()[k], head = st.t, key = "span" + i.id + Date.now();
  st.sel.clear(); st.cut = i.id; st.zoom = null; cutHeld = i.id;
  document.body.classList.add("tl-siding");
  stSeek(starts()[k]); tlDraw(false); stButtons(); inspect();
  const move = (v) => {
    // Both sides move, so the middle stays on the cut.
    const want = at + side * from / 2 + (v.clientX - x0) / st.pps;
    snapHead = head;
    const s = snapTo(want, null, { cut: i.id, skip: [at, at + side * from / 2] }), len = clamp(Math.round(side * ((s ?? want) - at)) * 2, 6, Math.max(6, cutMost(k)));
    snapLine(s != null && Math.abs(at + side * len / 2 - s) < 1 ? s : null);
    if (len !== i.trans.len) stEdit(() => { i.trans.len = len; }, { key, anim: false });
  };
  const up = () => {
    removeEventListener("pointermove", move); removeEventListener("pointerup", up); removeEventListener("pointercancel", up);
    cutHeld = snapHead = null; snapLine(null); document.body.classList.remove("tl-siding"); tlDraw(false); inspect();
  };
  addEventListener("pointermove", move); addEventListener("pointerup", up); addEventListener("pointercancel", up);
}
