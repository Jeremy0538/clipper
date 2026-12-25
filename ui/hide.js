// A box that hides a name or the chat (0.11): a layer without a file, over everything under it.
//   { hide: "soft" | "blocks" | "black", x, y, w, h, amount, path?: [{ t, x, y }], text (its name) }
//   x, y: the middle; w, h: parts of the video; path: where it is t frames after its start.
// src-tauri/src/render.rs `hidden` makes the export with the same sums: change the two together.
const HIDES = [["soft", K("Blurry")], ["blocks", K("Blocks")], ["black", K("Black")]];
/** Its place at frame `local`: straight lines between the points. */
function hideAt(l, local) {
  const p = l.path;
  if (!p?.length) return { x: l.x, y: l.y };
  const k = p.findIndex((q) => q.t > local);
  if (k === 0) return p[0];
  if (k < 0) return p[p.length - 1];
  const a = p[k - 1], b = p[k], f = (local - a.t) / (b.t - a.t);
  return { x: a.x + (b.x - a.x) * f, y: a.y + (b.y - a.y) * f };
}
/** In px of the video, on even places, as the export needs them. */
function hideRect(l, local) {
  const W = st.doc.w, H = st.doc.h, even = (v) => Math.round(v / 2) * 2, w = clamp(even(l.w * W), 8, W), h = clamp(even(l.h * H), 8, H), p = hideAt(l, local);
  return { x: clamp(even(p.x * W - w / 2), 0, W - w), y: clamp(even(p.y * H - h / 2), 0, H - h), w, h };
}
const hideBlock = (l) => Math.max(4, Math.round(l.amount * 1.6 * st.doc.h / 2) * 2);   // px of one block
/** What drawText gives for a text. The picture is only for a Clipper that can't blur yet: a black
 *  box over every place it comes, so what must be hidden never shows. */
function hideDraw(l) {
  let r = hideDraw.kept.get(l.id);
  if (!r) {
    const e = mk("div", "fx-hide"), glass = mk("i"); e.append(glass);
    e.toDataURL = () => { const c = document.createElement("canvas"); const v = (r.of.path || [r.of]).map((q) => hideRect(r.of, q.t || 0)); r.x = Math.min(...v.map((q) => q.x)); r.y = Math.min(...v.map((q) => q.y)); c.width = r.w = Math.max(...v.map((q) => q.x + q.w)) - r.x; c.height = r.h = Math.max(...v.map((q) => q.y + q.h)) - r.y; c.getContext("2d").fillRect(0, 0, r.w, r.h); return c.toDataURL("image/png"); };
    hideDraw.kept.set(l.id, r = { canvas: e, glass });
  }
  r.of = l;
  const q = hideRect(l, Math.floor(st.t) - l.at), key = [l.hide, l.amount, q.x, q.y, q.w, q.h, scale].join();
  if (r.look !== key) {
    r.look = key;
    const s = r.glass.style, sig = l.amount * st.doc.h * scale;
    r.canvas.classList.toggle("black", l.hide === "black");
    if (l.hide === "soft") s.backdropFilter = `blur(${sig}px)`;
    if (l.hide === "black") s.backdropFilter = "";
    if (l.hide === "blocks") s.backdropFilter = `url(#${hideBlocks(r, hideBlock(l) * scale, q)})`;
  }
  return Object.assign(r, q);
}
hideDraw.kept = new Map();
// Blocks: soften, take the middle of every block and make it as big as the block.
let hideSvg = null, hideCount = 0;
function hideNode(tag, set, ...kids) { const e = document.createElementNS("http://www.w3.org/2000/svg", tag); for (const k in set) e.setAttribute(k, set[k]); e.append(...kids); return e; }
function hideBlocks(r, b, q) {
  if (!hideSvg) { hideSvg = hideNode("svg", { width: 0, height: 0, "aria-hidden": "true", class: "fx-hide-svg" }); document.body.append(hideSvg); }
  r.svg?.remove();
  const id = "fx-h" + ++hideCount, c = Math.floor(b / 2);
  r.svg = hideNode("filter", { id, filterUnits: "userSpaceOnUse", primitiveUnits: "userSpaceOnUse", x: 0, y: 0, width: q.w * scale, height: q.h * scale, "color-interpolation-filters": "sRGB" },
    hideNode("feGaussianBlur", { in: "SourceGraphic", stdDeviation: b / 2, result: "s" }),
    hideNode("feFlood", { x: c, y: c, width: 1, height: 1 }), hideNode("feOffset", { x: 0, y: 0, width: b, height: b }), hideNode("feTile", { result: "dots" }),
    hideNode("feComposite", { in: "s", in2: "dots", operator: "in" }), hideNode("feMorphology", { operator: "dilate", radius: b / 2, result: "m" }),
    // A last row that is not whole has no middle: there it stays soft, never clear.
    hideNode("feMerge", {}, hideNode("feMergeNode", { in: "s" }), hideNode("feMergeNode", { in: "m" })));
  hideSvg.append(r.svg);
  return id;
}

// ---------- making and changing one ----------
function hideAdd(hide = "soft") {
  const m = itemAt(Math.floor(st.t)), t = Math.floor(st.t), len = m ? m.at + m.i.len - t : 180;
  stPause();
  addLayer({ hide, text: T("Hidden spot"), x: .5, y: .5, w: .2, h: .12, amount: .05, len: Math.max(30, len) }, t, 0);
  if (Math.floor(st.t) !== t) stSeek(t);
}
function hidePanel() {
  const b = btn("", () => hideAdd(), "wide");
  b.innerHTML = '<svg class="ico" viewBox="0 0 24 24" aria-hidden="true"><path d="M4 4l16 16M9.5 5.5A9.5 9.5 0 0 1 12 5c5 0 8.5 4.5 9.5 7a13 13 0 0 1-2.5 3.5M6 7.5A13 13 0 0 0 2.5 12c1 2.5 4.5 7 9.5 7a9 9 0 0 0 4-1"/></svg>';
  b.append(T("Hide a spot"));
  return [block(T("Hide"), hint(T("Puts a box over a name or the chat, from the line on.")), b)];
}
function hideSettings(i) {
  if (!i.hide) return null;
  const set = (k, by) => (x) => { i[k] = x / by; }, follow = !!i.path;
  const kind = chips("", HIDES.map(([k, n]) => [k, T(n)]), i.hide, (k) => stEdit(() => { i.hide = k; }));
  const v = [mk("h2", "", T("Hidden spot")), hint(T("Drag the box in the video. The corner makes it bigger.")),
    block(T("How"), kind, i.hide !== "black" && slider(T("How strong"), { min: 1, max: 8, step: .5, get: () => i.amount * 100, set: set("amount", 100), fmt: (x) => String(x), key: "ha" + i.id })),
    block(T("Size"), slider(T("Width"), { min: 2, max: 100, get: () => i.w * 100, set: set("w", 100), fmt: pctText, key: "hw" + i.id }), slider(T("Height"), { min: 2, max: 100, get: () => i.h * 100, set: set("h", 100), fmt: pctText, key: "hh" + i.id }))];
  const move = block(T("Moves along"), hint(follow ? TF("Put the line a bit further and drag the box to the right place. Places now: {n}.", { n: i.path.length }) : T("For something that moves: you point out where it is a few times, and the box goes along.")));
  if (!follow) move.append(btn(T("Let it move along"), () => { stEdit(() => { i.path = [{ t: Math.floor(st.t) - i.at, x: i.x, y: i.y }]; }); inspect(); }, "wide"));
  else {
    const row = mk("div", "fx-hide-go"), t = Math.floor(st.t) - i.at, go = (to) => () => { stPause(); stSeek(st.t + to); inspect(); };
    row.append(btn("−½ s", go(-30)), btn("+½ s", go(30)));
    move.append(row);
    if (i.path.length > 1 && i.path.some((q) => q.t === t)) move.append(btn(T("Forget this place"), () => { stEdit(() => { i.path = i.path.filter((q) => q.t !== t); }); inspect(); }, "wide"));
    move.append(btn(T("Stay in one place"), () => { stEdit(() => { const { x, y } = hideAt(i, t); Object.assign(i, { x, y }); delete i.path; }); inspect(); }, "wide"));
  }
  return [...v, move];   // no fading: what is hidden stays hidden
}
// Dragging it in the video. Before the editor's own dragging, which is for texts and pictures.
$("st-frame").addEventListener("pointerdown", (e) => {
  if (e.button !== 0 || !st.doc || !$("st-frame").contains(e.target)) return;
  const r = $("st-frame").getBoundingClientRect(), t = Math.floor(st.t), px = (e.clientX - r.left) / r.width * st.doc.w, py = (e.clientY - r.top) / r.height * st.doc.h;
  const on = (l) => l?.hide && t >= l.at && t < l.at + l.len, over = (l) => { const q = hideRect(l, t - l.at); return px >= q.x && px <= q.x + q.w && py >= q.y && py <= q.y + q.h; };
  const mine = only(), corner = e.target.id === "st-size" && on(mine);
  // Another thing that is selected and lies under the mouse goes first.
  if (mine && !mine.hide && !inMain(mine.id)) { const q = boxOf(mine); if (q && px >= q.x && px <= q.x + q.w && py >= q.y && py <= q.y + q.h) return; }
  const l = corner || (on(mine) && over(mine)) ? mine : st.doc.layers.filter((x) => on(x) && over(x)).sort((a, b) => b.lane - a.lane)[0];
  if (!l || st.zoom != null) return;
  e.preventDefault(); e.stopImmediatePropagation(); stPause();
  if (l !== mine) select(l.id);
  const from = { ...hideAt(l, t - l.at), w: l.w, h: l.h }, key = "hide" + Date.now();
  const move = (v) => {
    const dx = (v.clientX - e.clientX) / r.width, dy = (v.clientY - e.clientY) / r.height;
    if (Math.abs(v.clientX - e.clientX) + Math.abs(v.clientY - e.clientY) < 3) return;
    stEdit(() => {
      // The corner: width and height each on their own, the middle stays.
      if (corner) { l.w = clamp(from.w + 2 * dx, .02, 1); l.h = clamp(from.h + 2 * dy, .02, 1); return; }
      const at = { x: clamp(from.x + dx, 0, 1), y: clamp(from.y + dy, 0, 1) };
      if (!l.path) return Object.assign(l, at);
      const n = t - l.at; l.path = [...l.path.filter((q) => q.t !== n), { t: n, ...at }].sort((a, b) => a.t - b.t);
    }, { key, anim: false });
    lastAt = Date.now();
  };
  const up = () => { removeEventListener("pointermove", move); removeEventListener("pointerup", up); removeEventListener("pointercancel", up); inspect(); };
  addEventListener("pointermove", move); addEventListener("pointerup", up); addEventListener("pointercancel", up);
}, true);
