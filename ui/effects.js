// Transitions between two clips (0.10): the sums, how the preview shows them, and choosing one.
// src-tauri/src/effects.rs makes the export with the same sums: change the two together.
//   item.trans = { kind, len, dir?, color? }
//   dir: the way the picture moves. "slide" and "wipe" without it are from an older version and go
//   left at one speed, so an old project looks as it did.
const FX = {
  fade: { name: K("Fade over"), group: 0, len: 30 },
  black: { name: K("Via color"), group: 0, len: 40 },   // also "white" and "color"
  blur: { name: K("Haze"), group: 0, len: 40 },
  slide: { name: K("Push"), group: 1, len: 36, dirs: 4 },
  cover: { name: K("Slide"), group: 1, len: 36, dirs: 4 },
  wipe: { name: K("Wipe"), group: 1, len: 36, dirs: 4 },
  zoom: { name: K("Zoom"), group: 1, len: 30 },
  whip: { name: K("Swing"), group: 1, len: 30, dirs: 4 },
  spin: { name: K("Spin"), group: 1, len: 36, dirs: 2 },
  circle: { name: K("Circle"), group: 2, len: 40 },
  flash: { name: K("Flash"), group: 2, len: 20 },
  glitch: { name: K("Glitch"), group: 2, len: 24 },
};
const FX_GROUPS = [K("Calm"), K("Movement"), K("Eye-catching")];
const FX_DIPS = ["black", "white", "color"];
const FX_STEP = { left: [-1, 0], right: [1, 0], up: [0, -1], down: [0, 1] };
const fxKind = (k) => (FX_DIPS.includes(k) ? "black" : FX[k] ? k : "fade");
const fxColor = (t) => (t.kind === "color" ? t.color || "#000000" : t.kind === "white" ? "#ffffff" : "#000000");

if (typeof KEYS === "object") KEYS.studio[1][1].push([K("Your own transition"), "T"]);   // the list of keys

// A picture for each kind, for the round button on the timeline and the lists. "f" is filled.
const FX_ICO = {
  fade: '<circle cx="9" cy="12" r="5.7"/><circle cx="15" cy="12" r="5.7"/><path class="f" d="M12 7.15a5.7 5.7 0 0 1 0 9.7 5.7 5.7 0 0 1 0-9.7Z"/>',
  black: '<path class="f" d="M12 3.8c3.7 4.2 5.7 7.2 5.7 10.2a5.7 5.7 0 0 1-11.4 0c0-3 2-6 5.7-10.2Z"/>',
  blur: '<path d="M4 7c2.7-2.4 5.3-2.4 8 0s5.3 2.4 8 0M4 12c2.7-2.4 5.3-2.4 8 0s5.3 2.4 8 0M4 17c2.7-2.4 5.3-2.4 8 0s5.3 2.4 8 0"/>',
  slide: '<rect class="f" x="3.8" y="5.5" width="4" height="13" rx="1"/><path d="M20.5 12h-9M15.3 8.2 11.5 12l3.8 3.8"/>',
  cover: '<path d="M8 16.5H5A1.5 1.5 0 0 1 3.5 15V9A1.5 1.5 0 0 1 5 7.5h3"/><rect class="f" x="11" y="5" width="9.5" height="14" rx="1.5"/>',
  wipe: '<rect x="3.5" y="5.5" width="17" height="13" rx="1.5"/><path class="f" d="M12 5.5h7a1.5 1.5 0 0 1 1.5 1.5v10a1.5 1.5 0 0 1-1.5 1.5h-7Z"/>',
  zoom: '<circle cx="10.5" cy="10.5" r="6.5"/><path d="m15.3 15.3 4.9 4.9M10.5 7.8v5.4M7.8 10.5h5.4"/>',
  whip: '<path d="M20.5 12H4M9.3 6.7 4 12l5.3 5.3M20.5 7.5H14M20.5 16.5H14"/>',
  spin: '<path d="M19.5 12a7.5 7.5 0 1 1-2.2-5.3l1.2 1.2M19 3.8v4.4h-4.4"/>',
  circle: '<rect x="3.5" y="5.5" width="17" height="13" rx="1.5"/><circle class="f" cx="12" cy="12" r="3.2"/>',
  flash: '<path class="f" d="M13.3 3.8 5.8 13.5h5.4l-.5 6.7 7.5-9.7h-5.4Z"/>',
  glitch: '<path class="w" d="M5 6.5h9M10 12h9M5 17.5h9"/>',
};
const fxIco = (k) => `<svg class="ico fx-ico" viewBox="0 0 24 24" aria-hidden="true">${FX_ICO[fxKind(k)]}</svg>`;

// ---------- the sums ----------
const fxEase = (p) => p * p * (3 - 2 * p);
const fxSwing = (p) => (p < .5 ? 4 * p ** 3 : 1 - 4 * (1 - p) ** 3);
// The same "random" number here and in ffmpeg.
const fxRnd = (k, n) => Math.abs(Math.sin(k * 12.9898 + n * 78.233) * 43758.5453) % 1;
const FX_BANDS = [.05, .08, .03, .06];
/** What a transition looks like at p (0..1). Places are parts of the picture, blur of its height.
 *  a, b: where the two clips are. o: how much of the new one. cut: what is cut off of it
 *  (top, right, bottom, left). hole: the circle, part of the half diagonal. Of both together:
 *  s, r (degrees), blur [x, y], white, split (red and blue apart) and bands [y, height, x]. */
function fxAt(t, p, shape, n = 0) {
  const [dx, dy] = FX_STEP[t.dir] || FX_STEP.left, e = t.dir ? fxEase(p) : p, q = 1 - Math.abs(2 * p - 1), v = { a: [0, 0], b: [0, 0], o: 1 };
  if (t.kind === "fade") v.o = p;
  if (FX_DIPS.includes(t.kind)) { v.white = q; v.tint = fxColor(t); }   // the player has its veil for this
  if (t.kind === "blur") { v.o = clamp((p - .2) / .6, 0, 1); v.blur = [.03 * 4 * p * (1 - p), .03 * 4 * p * (1 - p)]; }
  if (t.kind === "slide") { v.a = [dx * e, dy * e]; v.b = [dx * (e - 1), dy * (e - 1)]; }
  if (t.kind === "cover") { const c = fxEase(p); v.a = [dx * c * .3, dy * c * .3]; v.b = [dx * (c - 1), dy * (c - 1)]; }
  if (t.kind === "wipe") v.cut = [dy < 0 ? 1 - e : 0, dx > 0 ? 1 - e : 0, dy > 0 ? 1 - e : 0, dx < 0 ? 1 - e : 0];
  if (t.kind === "whip") {
    const c = fxSwing(p), speed = 4 * Math.min(p, 1 - p) ** 2;
    v.a = [dx * c, dy * c]; v.b = [dx * (c - 1), dy * (c - 1)];
    v.blur = dx ? [.07 * speed, 0] : [0, .05 * speed];
  }
  if (t.kind === "circle") v.hole = fxEase(p);
  if (t.kind === "zoom") { v.s = 1 + 1.6 * q ** 3; v.blur = [.008 * q ** 3, .008 * q ** 3]; }
  if (t.kind === "spin") {
    const g = 50 * q ** 3 * Math.PI / 180;
    v.r = g * 180 / Math.PI * (dx > 0 ? 1 : -1) * (p < .5 ? 1 : -1);
    v.s = Math.cos(g) + Math.max(shape, 1 / shape) * Math.sin(g);   // no empty corners
    v.blur = [.006 * q ** 3, .006 * q ** 3];
  }
  if (t.kind === "flash") v.white = p < .5 ? clamp((p - .3) / .2, 0, 1) : clamp(1 - (p - .5) / .35, 0, 1);
  if (t.kind === "glitch") {
    const k = Math.floor(n / 3);
    v.split = .008 * q * (k % 2 ? -1 : 1);
    v.bands = FX_BANDS.map((h, j) => [fxRnd(j + 1, k) * .9, h, (fxRnd(j + 11, k) - .5) * .2 * q]);
  }
  return v;
}

// ---------- showing it ----------
const FX_NS = "http://www.w3.org/2000/svg";
let fxDefs = null, fxCount = 0;
const fxNode = (tag, set, ...kids) => { const e = document.createElementNS(FX_NS, tag); for (const k in set) e.setAttribute(k, set[k]); e.append(...kids); return e; };
function fxFilter(id) {
  if (!fxDefs) { fxDefs = fxNode("svg", { width: 0, height: 0, "aria-hidden": "true", class: "fx-defs" }); document.body.append(fxDefs); }
  const f = fxNode("filter", { id, filterUnits: "userSpaceOnUse", primitiveUnits: "userSpaceOnUse", "color-interpolation-filters": "sRGB" });
  fxDefs.append(f);
  return f;
}
const FX_ONE = { r: "1 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 0 1 0", g: "0 0 0 0 0  0 1 0 0 0  0 0 0 0 0  0 0 0 1 0", b: "0 0 0 0 0  0 0 0 0 0  0 0 1 0 0  0 0 0 1 0" };
/** Puts state `v` on a stage: { box, a, b, w, h }, in px. The player and the tiles both use it. */
function fxPaint(s, v) {
  const { w, h } = s, px = (x) => x + "px";
  const put = (e, at, more) => { if (!e) return; const c = e.style; c.translate = at[0] || at[1] ? `${at[0] * 100}% ${at[1] * 100}%` : ""; c.opacity = more?.o ?? 1; c.clipPath = more?.cut ? `inset(${more.cut.map((x) => x * 100 + "%").join(" ")})` : ""; const m = more?.hole; const r = m == null ? 0 : m * (Math.hypot(w, h) / 2 + h * .01); c.maskImage = m == null ? "" : `radial-gradient(circle at center, #000 ${px(Math.max(0, r - h * .005))}, transparent ${px(r + h * .005)})`; };
  put(s.a, v?.a || [0, 0]); put(s.b, v?.b || [0, 0], v);
  const c = s.box.style;
  c.scale = v?.s && v.s !== 1 ? v.s : ""; c.rotate = v?.r ? v.r + "deg" : "";
  let f = "";
  if (v?.blur && v.blur[0] + v.blur[1] > 1e-4) {
    s.blur ||= fxFilter("fx-b" + ++fxCount);
    // At the edge of the picture there is less to mix, not something black.
    if (!s.blur.firstChild) s.blur.append(fxNode("feGaussianBlur", {}), fxNode("feComponentTransfer", {}, fxNode("feFuncA", { type: "linear", slope: 1000 })));
    const key = [w, h, ...v.blur].join();
    if (s.blurKey !== key) { s.blurKey = key; for (const [k, x] of [["x", -w], ["y", -h], ["width", 3 * w], ["height", 3 * h]]) s.blur.setAttribute(k, x); s.blur.firstChild.setAttribute("stdDeviation", `${v.blur[0] * (v.blur[1] ? h : w)} ${v.blur[1] * h}`); }
    f = `url(#${s.blur.id})`;
  }
  if (v?.bands) {
    if (!s.glitch) {
      s.glitch = fxFilter("fx-g" + ++fxCount);
      s.glitch.append(...FX_BANDS.map((_, k) => fxNode("feOffset", { in: "SourceGraphic", result: "b" + k })), fxNode("feMerge", { result: "m" }, fxNode("feMergeNode", { in: "SourceGraphic" }), ...FX_BANDS.map((_, k) => fxNode("feMergeNode", { in: "b" + k }))),
        ...["r", "g", "b"].flatMap((k) => [fxNode("feOffset", { in: "m", result: k + "0" }), fxNode("feColorMatrix", { in: k + "0", values: FX_ONE[k], result: k })]),
        fxNode("feBlend", { in: "r", in2: "g", mode: "screen", result: "rg" }), fxNode("feBlend", { in: "rg", in2: "b", mode: "screen" }));
    }
    const o = s.glitch.querySelectorAll("feOffset");
    for (const [k, x] of [["x", 0], ["y", 0], ["width", w], ["height", h]]) s.glitch.setAttribute(k, x);
    v.bands.forEach(([y, hh, x], k) => { for (const [n, z] of [["x", 0], ["y", y * h], ["width", w], ["height", hh * h], ["dx", x * w], ["dy", 0]]) o[k].setAttribute(n, z); });
    o[4].setAttribute("dx", v.split * w); o[6].setAttribute("dx", -v.split * w);
    f = `url(#${s.glitch.id})`;
  }
  c.filter = f;
  if (v?.white && !s.white) { s.white = mk("i", "fx-white"); s.box.append(s.white); }
  if (s.white) { s.white.style.opacity = v?.white || 0; s.white.style.background = v?.tint || ""; }
}
// The clips have a box of their own under the texts and photos: some transitions move or blur
// both clips together. In it every clip has a frame, so a zoomed clip stays inside its own half.
let fxStage = null;
function fxBox() {
  if (!fxStage) { const box = mk("div"); box.id = "fx-main"; $("st-view").prepend(box); fxStage = { box }; }
  const one = mk("div", "fx-one"); fxStage.box.append(one);
  return one;
}
// From stDraw, once every clip of this moment has its place.
function fxDraw(now, t) {
  if (!fxStage) return;
  const s = starts(), mains = now.filter((e) => e.main && e.r), W = st.doc.w, H = st.doc.h, st0 = fxStage;
  let v = null, a = null, b = null;
  for (let k = 1; k < s.length - 1 && s[k] - 90 <= t; k++) {
    const x = transOf(k), n = x ? t - s[k] + x.len / 2 : -1;
    if (n < 0 || n >= x.len || FX_DIPS.includes(x.kind)) continue;
    v = fxAt(x, n / x.len, W / H, n);
    a = mains.find((e) => e.i === st.doc.items[k - 1])?.r.wrap.parentNode; b = mains.find((e) => e.i === st.doc.items[k])?.r.wrap.parentNode;
  }
  for (const o of [...st0.box.querySelectorAll(".fx-one")]) if (!o.firstChild) o.remove();
  for (const e of mains) { const o = e.r.wrap.parentNode; o.style.zIndex = e.r.wrap.style.zIndex; if (o !== a && o !== b) fxPaint({ box: st0.box, a: o, w: 1, h: 1 }, null); }
  st0.a = a; st0.b = b; st0.w = W * scale; st0.h = H * scale;
  fxPaint(st0, v);
}

// ---------- choosing one ----------
const fxStore = { get: (k) => { try { return JSON.parse(localStorage.getItem(k)); } catch { return null; } }, set: (k, v) => localStorage.setItem(k, JSON.stringify(v)) };
/** The last kinds you used, newest first: [{ kind, len, dir, color }]. */
const fxLast = () => (fxStore.get("fxLast") || []).filter((x) => FX[fxKind(x?.kind)]);
const fxSame = (a, b) => fxKind(a.kind) === fxKind(b.kind);
const fxFixed = () => fxStore.get("fxFixed") || fxLast()[0] || { kind: "fade", len: FX.fade.len };
const transName = (k) => T(FX[fxKind(k)].name);
function fxRemember(t) { fxStore.set("fxLast", [{ ...t }, ...fxLast().filter((x) => !fxSame(x, t))].slice(0, 3)); }
/** A new transition of this kind: with the direction and color you gave it last time. */
function fxNew(kind, old) {
  const f = FX[kind], was = fxLast().find((x) => fxKind(x.kind) === kind), t = { kind: was?.kind || kind, len: f.len };
  if (f.dirs) t.dir = was?.dir || "left";
  if (was?.color) t.color = was.color;
  // A length you chose yourself stays.
  if (old && old.len !== FX[fxKind(old.kind)].len) t.len = old.len;
  return t;
}
const fxCut = () => (st.cut ? transPlace(st.cut) : clamp(cutNear(st.t), 1, st.doc.items.length - 1));
/** kind: from the table, a whole transition, or "" for none. k: before which clip. */
function setTrans(kind, everywhere, k = fxCut()) {
  if (st.doc.items.length < 2) return moSay(T("A transition goes between two clips. Put a second clip on the timeline first."));
  const i = st.doc.items[k], t = !kind ? null : kind.kind ? { ...kind } : i.trans && fxKind(i.trans.kind) === kind ? i.trans : fxNew(kind, i.trans);
  stEdit(() => { for (const x of everywhere ? st.doc.items.slice(1) : [i]) if (t) x.trans = { ...t }; else delete x.trans; });
  if (t) fxRemember(t);
  st.sel.clear(); st.cut = i.id;
  tlMarks(); stButtons(); inspect(); fxMarks();
  if (t && !everywhere) fxShow(k);
}
// Plays it once, with a little before and after it.
function fxShow(k) {
  const len = transOf(k)?.len || 0;
  stSeek(starts()[k] - len / 2 - 20); st.stopAt = starts()[k] + len / 2 + 20; stPlay();
}
const fxChange = (i, f) => { stEdit(() => { i.trans = { ...i.trans }; f(i.trans); }); fxRemember(i.trans); inspect(); fxShow(transPlace(i.id)); };
/** The key T: your own transition on the nearest cut, and once more takes it away. */
function fxPress() {
  const v = st.doc.items, k = v.length > 1 ? fxCut() : 0, f = fxFixed();
  setTrans(v[k]?.trans && fxSame(v[k].trans, f) ? "" : f, false, k);
}
// Your last ones in turn over all cuts, so never the same one twice in a row.
function fxTurns() {
  const v = fxLast();
  stEdit(() => st.doc.items.slice(1).forEach((x, n) => { x.trans = { ...v[n % v.length] }; }));
  inspect(); moSay(T("Your last transitions now take turns. Ctrl+Z goes back."));
}

// ---------- the tiles ----------
/** A still of an item as a background: its last (end) or first moment. Fine without one too. */
function fxStill(e, i, end) {
  const m = i && stMedia(i);
  if (!m || m.gone) return;
  const put = (url, size, x) => { e.style.background = `url("${url}") ${x} 50% / ${size} no-repeat`; };
  if (m.kind === "image") return put(encodeURI(convertFileSrc(m.path)), "cover", "50%");
  const v = artOf(m, "strip");
  if (!v) return e.tries > 20 ? null : void (e.tries = (e.tries || 0) + 1, setTimeout(() => e.isConnected && fxStill(e, i, end), 250));
  const [file, n, every] = v, k = clamp(Math.floor((val(i, "in") + (end ? i.len - 6 : 6) / FPS * val(i, "speed")) / every), 0, n - 1);
  put(convertFileSrc(file), n * 100 + "% 100%", n > 1 ? k / (n - 1) * 100 + "%" : "0%");
}
/** A small stage that shows transition t between the clips around cut k. */
function fxTile(t, k) {
  const pic = mk("i", "fx-pic"), box = mk("u"), a = mk("u", "a"), b = mk("u", "b"), s = { box, a, b };
  box.append(a, b); pic.append(box);
  pic.insertAdjacentHTML("beforeend", fxIco(t.kind));   // the picture; it moves while the mouse is on it
  if (k) { fxStill(a, st.doc.items[k - 1], true); fxStill(b, st.doc.items[k], false); }
  const paint = (p) => {
    s.w ||= pic.clientWidth; s.h ||= pic.clientHeight;
    if (!s.w) return;
    fxPaint(s, fxAt(t, p, s.w / s.h, Math.floor(p * t.len)));
    // The kinds that cut halfway have one clip in view at a time.
    const hard = !OVERLAPS.includes(t.kind); a.style.visibility = hard && p >= .5 ? "hidden" : ""; b.style.visibility = hard && p < .5 ? "hidden" : "";
  };
  let raf = 0, t0 = 0;
  const rest = FX_DIPS.includes(t.kind) ? .32 : t.kind === "zoom" || t.kind === "spin" ? .38 : t.kind === "flash" ? .42 : .45, len = Math.max(500, t.len / FPS * 1000);
  const step = (now) => {
    if (!pic.isConnected) return pic.stop();
    t0 ||= now;
    const n = (now - t0) % (len + 900);
    paint(clamp((n - 350) / len, 0, .999)); raf = requestAnimationFrame(step);
  };
  pic.play = () => { if (!raf && motionOk()) { t0 = 0; pic.classList.add("go"); raf = requestAnimationFrame(step); } };
  pic.stop = () => { cancelAnimationFrame(raf); raf = 0; pic.classList.remove("go"); paint(rest); };
  requestAnimationFrame(() => paint(rest));
  return pic;
}
function fxPanel() {
  const n = st.doc.items.length, k = n > 1 ? fxCut() : 0, box = mk("div", "fx-list"), last = fxLast();
  const tile = (t, name) => {
    const b = mk("button", "fx-tile"), pic = t ? fxTile(t, k) : mk("i", "fx-pic");
    if (!t) pic.innerHTML = `<svg class="ico fx-ico" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="7.5"/><path d="M6.7 6.7l10.6 10.6"/></svg>`;
    b.append(pic, mk("span", "", name)); b.title = name; b.dataset.fx = t ? fxKind(t.kind) : "";
    const kind = t ? fxKind(t.kind) : "";
    if (t) { b.onpointerenter = b.onfocus = () => pic.play(); b.onpointerleave = b.onblur = () => pic.stop(); }
    b.onpointerdown = (e) => dragIn(e, b, () => setTrans(kind), (f) => n > 1 && setTrans(kind, false, clamp(cutNear(f), 1, n - 1)));
    b.onkeydown = (e) => { if (e.key === "Enter") setTrans(kind); };
    return b;
  };
  const group = (name, v) => { const g = mk("div", "fx-grid"); g.append(...v); box.append(mk("h3", "", name), g); };
  if (last.length) group(T("Used last"), last.map((t) => tile(t, transName(t.kind))));
  FX_GROUPS.forEach((name, g) => group(T(name), [...(g ? [] : [tile(null, T("None"))]), ...Object.keys(FX).filter((x) => FX[x].group === g).map((x) => tile(fxNew(x), T(FX[x].name)))]));
  const all = mk("button", "wide", T("Fade between all clips")); all.onclick = () => setTrans("fade", true);
  setTimeout(fxMarks);
  return [hint(T("Click one: it goes between the two clips nearest to the line. Or drag it between two clips.")), box, all];
}
// Which tile is on the cut you chose.
function fxMarks() {
  const i = st.doc && st.cut && st.doc.items[transPlace(st.cut)], on = i?.trans ? fxKind(i.trans.kind) : "";
  for (const b of document.querySelectorAll(".fx-tile")) { const y = !!i && b.dataset.fx === on; b.classList.toggle("on", y); b.setAttribute("aria-pressed", String(y)); }
}
const FX_ARROWS = { left: "M19 12H5m6-6-6 6 6 6", right: "M5 12h14m-6-6 6 6-6 6", up: "M12 19V5m-6 6 6-6 6 6", down: "M12 5v14m-6-6 6 6 6-6" };
const FX_DIR_NAMES = { left: K("To the left"), right: K("To the right"), up: K("Up"), down: K("Down") };
function cutPanel() {
  const k = transPlace(st.cut), i = st.doc.items[k], a = st.doc.items[k - 1], most = Math.min(180, a.len, i.len), t = i.trans;
  const pick = block("", chips("", [["", T("None")], ...Object.keys(FX).map((x) => [x, T(FX[x].name)])], t ? fxKind(t.kind) : "", (x) => setTrans(x)));
  pick.querySelectorAll("button").forEach((b, n) => { if (n) b.insertAdjacentHTML("afterbegin", fxIco(Object.keys(FX)[n - 1])); });
  pick.classList.add("fx-narrow");   // where the tiles have no room next to it
  setTimeout(fxMarks);
  const v = [mk("h2", "", t ? transName(t.kind) : T("Transition")), hint(TF("Between {a} and {b}.", { a: tlLabel(a), b: tlLabel(i) })), pick];
  if (!t) return [...v, mk("p", "hint fx-wide", T("Pick one on the left, or press T for your own."))];
  const f = FX[fxKind(t.kind)], opts = [];
  if (f.dirs) {
    const row = mk("div", "st-row"), c = mk("div", "fx-dirs"), now = t.dir || (t.kind === "whip" || f.dirs === 2 ? "left" : "");
    c.append(...Object.keys(FX_STEP).slice(0, f.dirs).map((d) => { const b = mk("button", now === d ? "on" : ""); b.innerHTML = `<svg class="ico" viewBox="0 0 24 24" aria-hidden="true"><path d="${FX_ARROWS[d]}"/></svg>`; b.title = T(FX_DIR_NAMES[d]); b.setAttribute("aria-label", b.title); b.setAttribute("aria-pressed", String(now === d)); b.onclick = () => fxChange(i, (x) => { x.dir = d; }); return b; }));
    row.append(mk("span", "", T("Direction")), c); opts.push(row);
  }
  if (FX_DIPS.includes(t.kind)) opts.push(swatches(T("Color"), fxColor(t), (c) => fxChange(i, (x) => { delete x.color; x.kind = c === "#000000" ? "black" : c === "#ffffff" ? "white" : "color"; if (x.kind === "color") x.color = c; })));
  opts.push(slider(T("How long"), { min: 6, max: Math.max(6, most), step: 2, get: () => Math.min(most, i.trans.len), set: (x) => { i.trans.len = x; }, fmt: secsText, key: "tr" + i.id }));
  const mine = fxStore.get("fxFixed"), isMine = mine && JSON.stringify(mine) === JSON.stringify(t);
  const more = [btn(T("Use this one everywhere"), () => { stEdit(() => { for (const x of st.doc.items.slice(1)) x.trans = { ...t }; }); moSay(T("Now between all clips. Ctrl+Z goes back.")); }, "wide")];
  if (fxLast().length > 1 && st.doc.items.length > 2) more.push(btn(T("Take turns with my last ones"), fxTurns, "wide"));
  more.push(btn(isMine ? T("This one is under the T key") : T("Put it under the T key"), () => { fxStore.set("fxFixed", { ...i.trans }); inspect(); moSay(T("Press T for it from now on.")); }, "wide"));
  more[more.length - 1].disabled = !!isMine;
  more.push(btn(T("Take it away"), () => setTrans(""), "wide"));
  return [...v, block("", ...opts), block("", ...more)];
}
