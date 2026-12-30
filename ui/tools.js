// More tools for the timeline of the editor (0.12). First the shared part: the menu under the
// right mouse button, the keys and the places where a tool hooks in. Then one section per tool;
// a tool only adds to TM, so each of them can be left out.
const TM = {
  keep: [],     // names of doc fields that Undo and the older versions also bring back
  menu: [],     // (c) => rows for the right-click menu; c: { i, main, cut, t }
  keys: {},     // "ctrl+alt+shift+x" => (e) => …; `false` lets the key go on
  esc: [],      // what Escape closes first: () => true when it did
  down: [],     // (e) => true when it takes this press on the timeline
  over: [],     // what lies over the timeline, drawn again on every change
  draw: [], tick: [], tidy: [], pics: [], ask: [], done: [],
  snaps: [],    // () => more places to stick to
  out: [],      // [order, (data) => …] on the copy of the document that is exported
  panel: {},    // "zoomed" | "zoom" | "speed" => [(i, k) => blocks for the settings on the right]
  list: [],     // rows for the list of keys: [text, key, key…] as in keys.js
  loose: () => false,
  speed: null,
};
const tmRun = (k) => { for (const f of TM[k]) f(); };
const tmKeep = () => TM.keep.map((k) => st.doc[k] ?? null);
const tmKept = (v) => TM.keep.forEach((k, n) => { if (v?.[n]) st.doc[k] = v[n]; else delete st.doc[k]; });
const tmSnaps = (not) => TM.snaps.flatMap((f) => f(not));
const tmPanel = (where, ...a) => (TM.panel[where] || []).flatMap((f) => f(...a) || []).filter(Boolean);
const tmSpeed = (i, local) => (i.slow && TM.speed ? TM.speed(i, local) : val(i, "speed"));
const tmExport = (data) => { for (const [, f] of [...TM.out].sort((a, b) => a[0] - b[0])) f(data); return data; };
const tmMusic = (l) => isSound(l) && l.len > 15 * FPS && !stMedia(l)?.of;   // stays where it is; `of`: the sound of a clip, that goes along
const tmStart = (i) => (inMain(i.id) ? starts()[st.doc.items.indexOf(i)] : i.at);
const tmWhen = (f) => document.addEventListener("DOMContentLoaded", f);
// ---------- the menu ----------
// The picture in front of a row, by its `g`.
const TM_PIC = {
  1: '<path d="M12 3v18M8.5 7.5H4v9h4.5M15.5 7.5H20v9h-4.5"/>',
  2: '<path d="M10 4v16M14 7.5h6v9h-6M7 9l-3 3 3 3"/>',
  3: '<path d="M14 4v16M10 7.5H4v9h6M17 9l3 3-3 3"/>',
  5: '<circle cx="9.2" cy="12" r="5.7"/><circle cx="14.8" cy="12" r="5.7"/>',
  20: '<rect x="8.5" y="8.5" width="11.5" height="11.5" rx="2"/><path d="M15.5 5.5V4H4v11.5h1.5"/>',
  21: '<path d="M9 5H6v15.5h12V5h-3"/><path d="M9 3.5h6v3.5H9z"/>',
  22: '<path d="M4 7h7v10H4zM16.5 8.5v7M13 12h7"/>',
  23: '<path d="M5 4h12v5H5zM17 6.5h3V12h-8v3M10.5 15h3v6h-3z"/>',
  30: '<path d="M10 5H6v14h4M12 12h8"/>',
  31: '<path d="M14 5h4v14h-4M12 12H4"/>',
  32: '<path d="M5 7h14M9.5 7V4.5h5V7M7 7l1 13h8l1-13"/>',
  33: '<path d="M6 21V4M6 4.5h11l-2.5 4 2.5 4H6"/>',
  40: '<circle cx="12" cy="13.5" r="7"/><path d="M12 9.5v4l3 2M9.5 3h5"/>',
  41: '<path d="M8 8l-4 4 4 4M16 8l4 4-4 4M4 12h16"/>',
  42: '<path d="M4 9.5h14l-4-4M20 14.5H6l4 4"/>',
  43: '<path d="M2.5 12C5 7.8 8.3 5.8 12 5.8s7 2 9.5 6.2c-2.5 4.2-5.8 6.2-9.5 6.2S5 16.2 2.5 12zM4.5 4.5l15 15"/>',
  50: '<path d="M11 6l-6 6 6 6M5 12h14"/>',
  51: '<path d="M13 6l6 6-6 6M19 12H5"/>',
  60: '<path d="M9 8v8l6-4zM4 5v14M20 5v14"/>',
  61: '<path d="M6 5v14M18 6l-7 6 7 6"/>',
  62: '<path d="M18 5v14M6 6l7 6-7 6"/>',
  63: '<path d="M9 20V5h9l-2 3.5 2 3.5H9M5.5 9L3 12l2.5 3"/>',
  64: '<path d="M4 20V5h9l-2 3.5L13 12H4M18.5 9l2.5 3-2.5 3"/>',
  65: '<path d="M4 9V5h4M20 9V5h-4M4 15v4h4M20 15v4h-4"/>',
  70: '<path d="M10 7h10M10 12h10M10 17h10M4.5 7h1M4.5 12h1M4.5 17h1"/>',
  71: '<circle cx="11" cy="11" r="6.5"/><path d="M16 16l4.5 4.5M8.5 11l2 2 3.5-3.5"/>',
  90: '<path d="M5 7h14M9.5 7V4.5h5V7M7 7l1 13h8l1-13"/>',
};
// `rows`: { label, key, sub, on, danger, off, click }, or null for a line.
function tmMenu(x, y, rows, title) {
  closeShare();
  const menu = mk("div", "share-menu mo-menu tm-menu");
  menu.setAttribute("role", "menu"); menu.setAttribute("aria-label", title || T("What you can do here")); menu.tabIndex = -1;
  if (title) menu.append(mk("div", "share-head", title));
  let line = false;
  for (const o of rows) {
    if (!o) { line = !!menu.querySelector("button"); continue; }
    if (line) { menu.append(mk("hr")); line = false; }
    const b = mk("button", "share-opt" + (o.danger ? " danger-opt" : "") + (o.on ? " on" : "")), s = mk("span");
    if (TM_PIC[o.g]) b.innerHTML = `<svg class="ico" viewBox="0 0 24 24" aria-hidden="true">${TM_PIC[o.g]}</svg>`;
    b.setAttribute("role", "menuitem"); b.disabled = !!o.off;
    s.append(mk("b", "", o.label)); if (o.sub) s.append(mk("small", "", o.sub));
    b.append(s);
    if (o.key) b.append(mk("kbd", "", o.key));
    b.onclick = (e) => { e.stopPropagation(); closeShare(); o.click(); };
    b.onpointermove = () => { if (!b.disabled && document.activeElement !== b) b.focus({ preventScroll: true }); };
    menu.append(b);
  }
  document.body.append(menu);
  tmPlace(menu, x, y);
  menu.focus({ preventScroll: true });
  return menu;
}
// Beside the mouse, but always whole in the window.
function tmPlace(e, x, y) {
  const w = e.offsetWidth, h = e.offsetHeight;
  e.style.left = Math.max(4, x + w > innerWidth - 4 ? Math.min(x, innerWidth - 4) - w : x) + "px";
  e.style.top = clamp(y + h > innerHeight - 4 && y - h >= 4 ? y - h : y, 4, Math.max(4, innerHeight - h - 4)) + "px";
}
// A small window of our own at a spot; Escape or a click beside it closes it.
function tmBox(x, y, cls, ...kids) {
  closeShare();
  const b = mk("div", "share-menu mo-menu tm-box " + cls);
  b.append(...kids.filter(Boolean));
  document.body.append(b);
  tmPlace(b, x, y);
  return b;
}
const tmOpen = () => document.querySelector(".tm-menu:not(.closing), .tm-box:not(.closing)");
function tmMenuFor(c, x, y) {
  tmMenu(x, y, TM.menu.flatMap((f) => f(c) || []).sort((a, b) => a.g - b.g).flatMap((o, n, all) => (n && Math.floor(all[n - 1].g / 10) !== Math.floor(o.g / 10) ? [null, o] : [o])), st.sel.size > 1 && c.i ? TP(st.sel.size, "{n} chosen", "{n} chosen") : "");
}
// `g`: the tens are the group, a line between two groups.
TM.menu.push((c) => {
  if (c.cut) return [{ g: 5, label: T("Choose a transition"), click: () => { st.sel.clear(); st.cut = c.cut; st.zoom = null; tlMarks(); stButtons(); inspect(); stTab("trans"); } }, ...(findItem(c.cut).trans ? [{ g: 90, label: T("Remove the transition"), key: "Del", danger: true, click: () => { st.cut = c.cut; stDelete(); } }] : [])];
  const many = st.sel.size > 1, paste = { g: 21, label: T("Paste here"), key: "Ctrl+V", off: !board.length, click: stPaste };
  if (!c.i) return [paste, { g: 22, label: T("Select all clips"), key: "Ctrl+A", off: !st.doc.items.length, click: () => { st.doc.items.forEach((i) => st.sel.add(i.id)); st.cut = null; tlMarks(); stButtons(); inspect(); } }];
  const v = [{ g: 20, label: T("Copy"), key: "Ctrl+C", click: () => stCopy(false) }, paste, { g: 22, label: T("Put a copy behind it"), click: () => $("st-copy").click() }, { g: 90, label: T("Delete"), key: "Del", danger: true, click: stDelete }];
  if (!many) v.push({ g: 1, label: T("Split here"), key: "S", off: !splitAt().length, click: stSplit });
  if (c.main && !many) v.push({ g: 2, label: T("Cut off everything before this"), key: "Q", click: () => stTrimTo(true) }, { g: 3, label: T("Cut off everything after this"), key: "W", click: () => stTrimTo(false) });
  if (c.main && st.doc.items.length > 1) v.push({ g: 50, label: T("One place to the left"), key: "Ctrl+Shift+←", off: !tmShift(-1, true), click: () => tmShift(-1) }, { g: 51, label: T("One place to the right"), key: "Ctrl+Shift+→", off: !tmShift(1, true), click: () => tmShift(1) });
  return v;
});
// The selected clips change places with their neighbour, as one block.
function tmShift(by, ask) {
  const v = st.doc.items, mine = v.filter((i) => st.sel.has(i.id)), rest = v.filter((i) => !st.sel.has(i.id));
  if (!mine.length || !rest.length) return false;
  const k = v.slice(0, v.indexOf(by < 0 ? mine[0] : mine[mine.length - 1])).filter((i) => !st.sel.has(i.id)).length + by;
  if (k < 0 || k > rest.length) return false;
  if (ask) return true;
  const i = mine[0], off = st.t - tmStart(i);
  stEdit(() => { st.doc.items = [...rest.slice(0, k), ...mine, ...rest.slice(k)]; }, { ripple: true });
  stSeek(tmStart(i) + clamp(off, 0, i.len - 1)); tlShow(st.t);
  return true;
}
$("st-tl").addEventListener("contextmenu", (e) => {
  if (!st.doc) return;
  e.preventDefault();
  if (tlDrag) return;
  stPause();
  // From the keyboard: at the line, on what is selected.
  const byKey = e.button !== 2, cut = !byKey && e.target.closest(".tl-cut"), el = !byKey && e.target.closest(".tl-c");
  const t = byKey ? st.t : tlFrame(e.clientX), i = byKey ? only() : el && findItem(el.dataset.id);
  if (i && !st.sel.has(i.id)) select(i.id); else if (!i && !byKey) select(null);
  if (!byKey && !cut) stSeek(t);
  const r = tlBox.getBoundingClientRect();
  tmMenuFor({ i, main: !!i && inMain(i.id), cut: cut ? cut.dataset.cut : null, t: Math.round(t) }, byKey ? r.left + tlX(st.t) - tlBox.scrollLeft : e.clientX, byKey ? r.top + 40 : e.clientY);
});

// ---------- keys ----------
const tmKeyName = (e) => (e.ctrlKey || e.metaKey ? "ctrl+" : "") + (e.altKey ? "alt+" : "") + (e.shiftKey ? "shift+" : "") + (e.key === " " ? "space" : e.key.toLowerCase());
addEventListener("keydown", (e) => {
  if (typeof stOpen !== "function" || !stOpen() || $("view-studio").classList.contains("hidden") || settingsOpen() || !$("st-ex").classList.contains("hidden")) return;
  const open = tmOpen(), stop = () => { e.preventDefault(); e.stopImmediatePropagation(); };
  if (open && e.key === "Escape") { stop(); return closeShare(); }
  if (open?.classList.contains("tm-box")) { if (!/^F\d/.test(e.key)) e.stopImmediatePropagation(); return; }
  if (open) {
    const v = [...open.querySelectorAll("button:not(:disabled)")], n = v.indexOf(document.activeElement);
    if (e.key === "Enter" || e.key === " ") { stop(); return v[n]?.click(); }
    stop();
    const to = { ArrowDown: n + 1, ArrowUp: n < 0 ? v.length - 1 : n - 1, Home: 0, End: v.length - 1, Tab: n + (e.shiftKey ? -1 : 1) }[e.key];
    if (to != null) v[(to + v.length) % v.length]?.focus();
    return;
  }
  if (e.target.closest?.("input:not([type=range]), textarea, [contenteditable]")) return;
  if (e.key === "Escape" && TM.esc.some((f) => f())) return stop();
  if (e.shiftKey && e.key === "F10") { stop(); return st.doc && $("st-tl").dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 0 })); }
  const f = TM.keys[tmKeyName(e)];
  if (f && f(e) !== false) stop();
}, true);
Object.assign(TM.keys, { "ctrl+shift+arrowleft": () => { tmShift(-1); }, "ctrl+shift+arrowright": () => { tmShift(1); } });

// ---------- the mouse ----------
// A tool gets the press before the timeline does.
$("st-tl").addEventListener("pointerdown", (e) => {
  if (!st.doc) return;
  if (TM.down.some((f) => f(e))) { e.preventDefault(); e.stopImmediatePropagation(); } else if (e.target.closest("#tm-top button, #tm-over button")) e.stopImmediatePropagation();
}, true);
// Dragging that changes the document: `fn(dx, e)` starts from how it was at the press, every time.
// All of it is one step of Undo. `click`: let go without moving.
function tmDrag(e, { fn, opts, end, click }) {
  const was = shot(), key = "tm" + Date.now(), x0 = e.clientX, s0 = tlBox.scrollLeft;
  let moved = false;
  stPause(); document.activeElement?.blur?.(); snapHead = st.t;
  const move = (v) => {
    if (v.pointerId !== e.pointerId) return;
    if (!moved && Math.abs(v.clientX - x0) < 4) return;
    moved = true; document.body.classList.add("tm-dragging");
    const old = JSON.parse(was);
    [st.doc.items, st.doc.layers] = old; tmKept(old[2]);
    lastAt = Date.now();
    stEdit(() => fn(Math.round((v.clientX - x0 + tlBox.scrollLeft - s0) / st.pps), v), { ...opts, key, anim: false });
  };
  const up = (v) => {
    if (v.pointerId !== e.pointerId) return;
    for (const [n, f] of [["pointermove", move], ["pointerup", up], ["pointercancel", up]]) removeEventListener(n, f, true);
    document.body.classList.remove("tm-dragging"); snapLine(null); snapHead = null; lastKey = "";
    // Nothing changed after all: no empty step in Undo.
    if (moved && st.undo[st.undo.length - 1] === shot()) { st.undo.pop(); stButtons(); }
    if (!moved) return click?.(v);
    const eat = (c) => { c.stopPropagation(); c.preventDefault(); };   // the click that comes after it
    addEventListener("click", eat, true); setTimeout(() => removeEventListener("click", eat, true), 0);
    end?.();
  };
  for (const [n, f] of [["pointermove", move], ["pointerup", up], ["pointercancel", up]]) addEventListener(n, f, true);
  return true;
}
// What lies over the ruler stays at the top while the timeline scrolls down.
const tmTop = mk("div"), tmOver = mk("div");
tmTop.id = "tm-top"; tmOver.id = "tm-over";
$("st-tl-in").append(tmOver, tmTop);
$("st-tl").addEventListener("scroll", () => { tmTop.style.transform = `translateY(${$("st-tl").scrollTop}px)`; }, { passive: true });
// A button in the bar above the timeline.
function tmButton(id, icon, text, title, click) {
  const b = mk("button"), draw = () => { b.innerHTML = `<svg class="ico" viewBox="0 0 24 24" aria-hidden="true">${icon}</svg><span></span>`; b.lastChild.textContent = T(text); b.title = T(title); b.setAttribute("aria-label", T(text)); };
  b.id = id; b.type = "button"; b.onclick = click; draw(); I18N.onLang(draw);
  $("tm-tools").append(b);
  return b;
}
// The list of keys on the right: keys.js draws it from KEYS; without that file our own rows go under the old list.
tmWhen(() => {
  if (typeof KEYS === "object") return KEYS.studio?.push([K("More"), TM.list]);
  const was = keysList;
  window.keysList = () => {
    const d = was();
    for (const [text, ...keys] of TM.list) { const a = mk("dt"); a.append(...keys.map((k) => (k === "|" ? " / " : mk("kbd", "", k)))); d.append(a, mk("dd", "", T(text))); }
    return d;
  };
});

// ---------- 19a: playing with J, K and L ----------
// J, K, L: back, stop, forward; again is faster. Up and down go to the cut before and after.
let tmBack = 0;
function tmRate(r) { st.rate = r; $("st-time").dataset.rate = r === 1 || !r ? "" : (r < 0 ? "−" : "") + Math.abs(r) + "×"; }
function tmForward() {
  tmBack = 0;
  if (st.playing) tmRate(Math.min(8, (st.rate || 1) * 2)); else { st.stopAt = null; stPlay(); tmRate(1); }
}
function tmBackward() {
  if (tmBack) { tmBack = Math.min(8, tmBack * 2); return tmRate(-tmBack); }
  stPause(); tmBack = 1; tmRate(-1);
  let last = performance.now(), t = st.t;
  const step = (now) => {
    // Something else moved the line or started playing: that wins.
    if (!tmBack || !st.doc || st.playing || Math.abs(st.t - t) > .01 || t <= 0) { tmBack = 0; if (!st.playing) { tmRate(1); if (st.doc) stSeek(st.t); } return; }
    t = Math.max(0, t - Math.min(100, now - last) / 1000 * FPS * tmBack); last = now;
    st.t = t; stDraw(); tlShow(t);
    requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
}
const tmStop = () => { tmBack = 0; stPause(); tmRate(1); };
const tmGo = (list, by) => { const t = Math.round(st.t), v = list.filter((x) => (by < 0 ? x < t : x > t)); if (!v.length) return; tmStop(); stSeek(by < 0 ? Math.max(...v) : Math.min(...v)); tlShow(st.t); };
const tmCut = (by) => (/^range$/.test(document.activeElement?.type) ? false : tmGo(starts(), by));
let tmRound = null;
function tmAround() {
  if (!total()) return;
  tmStop();
  const back = st.t, end = Math.min(total(), back + 60);
  stSeek(back - 60); st.stopAt = end; stPlay(); tmRound = { back, end };
}
TM.tick.push(() => {
  if (!st.playing && !tmBack && st.rate !== 1) tmRate(1);
  if (st.playing || !tmRound) return;
  const r = tmRound; tmRound = null;
  if (st.stopAt === r.end) st.stopAt = null;
  if (st.t >= r.end - 3) setTimeout(() => { if (st.doc && !st.playing) stSeek(r.back); }, 0);
});
const tmFrame = (by) => { tmStop(); stSeek(st.t + by); tlShow(st.t); };
Object.assign(TM.keys, {
  l: (e) => { if (!e.repeat) tmForward(); }, k: tmStop, j: (e) => { if (!e.repeat) tmBackward(); },
  space: () => (tmBack ? tmStop() : false), arrowup: () => tmCut(-1), arrowdown: () => tmCut(1), "/": tmAround, f: () => $("st-full").click(),
  ",": () => tmFrame(-1), ".": () => tmFrame(1),
});
TM.menu.push((c) => (c.i || c.cut ? [] : [{ g: 60, label: T("Play around the playhead"), key: "/", off: !total(), click: tmAround }, { g: 61, label: T("To the cut before"), key: "↑", click: () => tmCut(-1) }, { g: 62, label: T("To the next cut"), key: "↓", click: () => tmCut(1) }]));
TM.list.push([K("Back, stop, forward; again is faster"), "J", "|", "K", "|", "L"], [K("Cut before / after the playhead"), "↑", "|", "↓"]);

// ---------- 19b: a piece of the timeline ----------
// A piece of the timeline: I is where it starts, O where it ends. Throw it away, or export only that.
const tmHas = () => st.range && st.range.b - st.range.a >= 6;
function tmRange(a, b) {
  a = clamp(Math.round(a), 0, total()); b = clamp(Math.round(b), 0, total());
  if (!st.range) select(null);
  st.range = { a: Math.min(a, b), b: Math.max(a, b) };
  tmRangeDraw();
}
const tmIn = () => tmRange(st.t, st.range && st.range.b > st.t ? st.range.b : total());
const tmOutHere = () => tmRange(st.range && st.range.a < st.t ? st.range.a : 0, st.t);
const tmRangeOff = () => { const had = !!st.range; st.range = null; tmRangeDraw(); return had; };
const tmBand = mk("div", "tm-band"), tmShade = mk("div", "tm-shade");
{
  const go = mk("button", "tm-cutout"), x = mk("button", "tm-x");
  x.innerHTML = '<svg class="ico" viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18"/></svg>';
  go.innerHTML = '<svg class="ico" viewBox="0 0 24 24" aria-hidden="true"><path d="M5 7h14M9.5 7V4.5h5V7M7 7l1 13h8l1-13"/></svg><span></span>';
  go.onclick = () => tmCutOut(); x.onclick = tmRangeOff;
  tmBand.append(mk("i", "tm-l"), mk("i", "tm-r")); tmShade.append(mk("span")); tmShade.lastChild.append(go, x);
  tmTop.append(tmBand); tmOver.append(tmShade);
}
function tmRangeDraw() {
  const r = st.range, on = !!st.doc && !!r;
  tmBand.classList.toggle("on", on); tmShade.classList.toggle("on", on);
  if (!on) return;
  r.b = Math.min(r.b, total()); r.a = Math.min(r.a, r.b);
  const w = (r.b - r.a) * st.pps, [go, x] = tmShade.querySelectorAll("button");
  for (const e of [tmBand, tmShade]) { e.style.left = tlX(r.a) + "px"; e.style.width = w + "px"; }
  tmShade.style.setProperty("--mid", tlTop("main") + TL.main / 2 - 24 + "px");
  // Long music plays on, so the red stops above it.
  const hit = st.doc.layers.filter((l) => isSound(l) && l.at < r.b && l.at + l.len > r.a), low = Math.max(0, ...hit.filter((l) => !tmMusic(l)).map((l) => tlTop(l))), top = Math.min(...hit.filter(tmMusic).map((l) => tlTop(l)));
  tmShade.style.bottom = "auto"; tmShade.style.height = top < Infinity && top > low ? top - 26 + "px" : "calc(100% - 24px)";
  go.lastChild.textContent = TF("Cut out {time}", { time: secsText(r.b - r.a) }); go.title = T("Throw this piece away and close the gap (Delete)"); go.disabled = !tmHas();
  x.title = T("Forget this piece (Esc)"); x.setAttribute("aria-label", x.title);
  tmShade.classList.toggle("tight", w < 170);
}
// Everything between the two ends goes, also of texts and photos; long music stays where it is.
function tmCutOut() {
  if (!tmHas()) return;
  const { a, b } = st.range, key = "cutout" + Date.now(), side = (l) => !tmMusic(l);
  stPause();
  stEdit(() => { for (const t of [a, b]) {
    const m = itemAt(t);
    if (m && t - m.at >= 6 && m.at + m.i.len - t >= 6) cutItem(m.i, t - m.at);
    for (const l of [...st.doc.layers]) if (side(l) && t - l.at >= 6 && l.at + l.len - t >= 6) cutItem(l, t - l.at);
  } }, { key, anim: false });
  const s = starts(), mid = (at, len) => at + len / 2 > a && at + len / 2 < b;
  const gone = new Set([...st.doc.items.filter((i, k) => mid(s[k], i.len)), ...st.doc.layers.filter((l) => side(l) && mid(l.at, l.len))].map((i) => i.id));
  st.range = null;
  stEdit(() => { st.doc.items = st.doc.items.filter((i) => !gone.has(i.id)); st.doc.layers = st.doc.layers.filter((l) => !gone.has(l.id)); st.sel.clear(); st.t = a; }, { ripple: true, key });
  lastKey = ""; tlShow(st.t);
}
TM.draw.push(tmRangeDraw);
TM.esc.push(tmRangeOff);
TM.snaps.push(() => (st.range ? [st.range.a, st.range.b] : []));
TM.keys.i = tmIn; TM.keys.o = tmOutHere;
TM.keys.delete = TM.keys.backspace = () => (tmHas() && !st.sel.size && !st.cut ? tmCutOut() : false);
TM.down.push((e) => {
  if (e.button !== 0) return false;
  const end = e.target.classList.contains("tm-l") ? "a" : e.target.classList.contains("tm-r") ? "b" : null, top = e.clientY - tlBox.getBoundingClientRect().top < TL.ruler;
  if (!end && !(top && e.shiftKey)) return false;
  stPause();
  const at = (v) => { const f = clamp(tlFrame(v.clientX), 0, total()), k = st.range; st.range = null; const s = snapTo(f); st.range = k; snapLine(s); return s ?? f; };
  const still = end ? st.range[end === "a" ? "b" : "a"] : at(e);
  const move = (v) => { const f = at(v); tmRange(still, f); stSeek(f >= still ? f - 1 : f); };
  const up = () => { removeEventListener("pointermove", move, true); removeEventListener("pointerup", up, true); removeEventListener("pointercancel", up, true); snapLine(null); if (!tmHas()) tmRangeOff(); };
  addEventListener("pointermove", move, true); addEventListener("pointerup", up, true); addEventListener("pointercancel", up, true);
  return true;
});
TM.menu.push((c) => (c.cut ? [] : [...(c.i ? [] : [{ g: 30, label: T("Start of a piece"), key: "I", off: !total(), click: tmIn }, { g: 31, label: T("End of the piece"), key: "O", off: !total(), click: tmOutHere }]), ...(tmHas() ? [{ g: 32, label: T("Throw the chosen piece away"), key: c.i ? "" : "Del", danger: true, click: tmCutOut }] : [])]));
TM.list.push([K("Start / end of a piece"), "I", "|", "O"]);
// Only that piece as a video.
let tmOnly = false;
TM.ask.push(() => {
  const old = $("tm-only"); old?.remove(); tmOnly = false;
  if (!tmHas()) return;
  const { a, b } = st.range, l = mk("label", "st-choice"), c = mk("input"), s = mk("span");
  l.id = "tm-only"; c.type = "checkbox";
  s.append(mk("b", "", T("Only the chosen piece")), mk("small", "", TF("From {a} to {b}.", { a: stTime(a), b: stTime(b) })));
  c.onchange = () => { tmOnly = c.checked; $("ex-len").textContent = stTime(tmOnly ? b - a : total()); };
  l.append(c, s); $("tm-ask").prepend(l);
});
TM.out.push([90, (d) => {
  if (!tmOnly || !tmHas()) return;
  const { a, b } = st.range, isPic = (i) => !i.m || i.still || d.media[i.m].kind === "image";
  // Off the front and the end of one thing; a zoom that has begun already goes on from there.
  const cut = (i, front, back) => {
    if (front > 0) {
      if (!isPic(i)) i.in = val(i, "in") + front / FPS * val(i, "speed");
      else for (const q of i.fx?.shakes || []) q.t -= front / FPS * val(i, "speed");
      for (const z of i.zooms || []) z.at -= front;
      for (const q of i.path || []) q.t -= front;
      if (i.env) i.env = i.env.map(([t, v]) => [t - front / FPS, v]);
      if (i.fxLoop) i.moveAt = (i.moveAt || 0) + front;
      i.fin = 0;
    }
    if (back > 0) i.fout = 0;
    i.len -= Math.max(0, front) + Math.max(0, back);
    return i.len > 0;
  };
  let at = 0, first = true;
  d.items = d.items.filter((i) => { const s = at; at += i.len; if (at <= a || s >= b) return false; const ok = cut(i, a - s, at - b); if (first) delete i.trans; first = false; return ok; });
  d.layers = d.layers.filter((l) => { const s = l.at, e = s + l.len; if (e <= a || s >= b) return false; l.at = Math.max(0, s - a); return cut(l, a - s, e - b); });
  if (d.marks) d.marks = d.marks.filter((m) => m.at >= a && m.at < b).map((m) => ({ ...m, at: m.at - a, ...(m.end ? { end: Math.min(m.end, b) - a } : {}) }));
}]);

// ---------- 19d: the magnet ----------
// The magnet: edges stick to each other. Off for good with the button, off for a moment with Ctrl.
let tmMagnet = localStorage.getItem("clipper-magnet") !== "off", tmCtrl = false;
addEventListener("pointermove", (e) => { tmCtrl = e.ctrlKey; }, true);
TM.loose = () => !tmMagnet || (tmCtrl && !!(tlDrag || document.querySelector(".tm-dragging, .tl-siding, .st-ghost")));
{
  const b = tmButton("tm-snap", '<path d="M5 4v8a7 7 0 0 0 14 0V4h-4.5v8a2.5 2.5 0 0 1-5 0V4H5Z"/><path d="M5 8h4.5M14.5 8H19"/>', K("Magnet"), K("Snap to edges (N). Hold Ctrl to drag freely."), () => {
    tmMagnet = !tmMagnet; localStorage.setItem("clipper-magnet", tmMagnet ? "on" : "off"); show();
    moSay(tmMagnet ? T("Magnet on") : T("Magnet off"));
  });
  const show = () => { b.classList.toggle("on", tmMagnet); b.setAttribute("aria-pressed", String(tmMagnet)); };
  show();
  TM.keys.n = (e) => { if (!e.repeat) b.click(); };
}
TM.list.push([K("Magnet on / off"), "N"]);

// ---------- 19e: the brush, another clip ----------
// The brush: gives what you changed on one clip to other clips. While it is on, the bar above the
// timeline shows what goes along, and a click on a clip gives it that. Esc stops.
const tmSame = (i) => !!i.m && !isSound(i);
const TM_SVG = (p) => `<svg class="ico" viewBox="0 0 24 24" aria-hidden="true">${p}</svg>`;
// [name of the setting, text, fields, fits on, at first on, changed on this clip, picture]
const TM_GIVE = [
  ["vol", K("Volume"), ["vol", "tv"], (i) => !i.still && !!stMedia(i)?.tracks?.length, true, (i) => !i.still && ((i.vol ?? 1) !== 1 || !!i.tv), '<path d="M4 9.5v5h3.500L12 18.500v-13L7.500 9.500zM15.500 9a4 4 0 0 1 0 6M18 6.500a8 8 0 0 1 0 11"/>'],
  ["pic", K("Size and place"), ["s", "x", "y", "rot", "crop", "op"], tmSame, true, (i) => tmSame(i) && ["s", "x", "y", "rot", "crop", "op"].some((f) => i[f] !== undefined), '<path d="M4 9V4h5M20 15v5h-5M4 4l6 6M20 20l-6-6"/>'],
  ["fx", K("Clip effects"), ["fx"], tmSame, true, (i) => !!i.fx, '<path d="M5 19L15 9M13 7l4 4M18 3v4M16 5h4M7 5v3M5.500 6.500h3"/>'],
  ["fade", K("Fading"), ["fin", "fout"], () => true, true, (i) => !!(i.fin || i.fout), '<path d="M3 18L9 6h6l6 12z"/>'],
  ["look", K("Look"), ["font", "size", "color", "line", "box", "align"], (i) => !i.m, true, (i) => !i.m, '<path d="M5 6V4.500h14V6M12 4.500v15M9 19.500h6"/>'],
  ["place", K("Place"), ["x", "y", "rot"], (i) => !i.m, false, (i) => !i.m, '<path d="M12 3v18M3 12h18M9 6l3-3 3 3M9 18l3 3 3-3M6 9l-3 3 3 3M18 9l3 3-3 3"/>'],
  ["zoom", K("Zooms"), ["zooms"], (i) => inMain(i.id), false, (i, main) => main && !!i.zooms?.length, '<circle cx="11" cy="11" r="6"/><path d="M15.500 15.500L20 20M11 8.500v5M8.500 11h5"/>'],
  ["speed", K("Speed"), ["speed"], (i) => !!i.m && !i.still && stMedia(i).kind !== "image", false, (i) => !i.still && (i.speed ?? 1) !== 1, '<circle cx="12" cy="13" r="7.500"/><path d="M12 13l3.500-3.500M9.500 2.500h5"/>'],
  ["trans", K("Transition"), ["trans"], (i) => inMain(i.id), false, (i, main) => main && !!i.trans, '<path d="M4 6l8 6-8 6zM20 6l-8 6 8 6z"/>'],
];
let tmBrush = null;   // { id, video, from, main, parts }: the clip it comes from, as it was then
const tmGives = () => JSON.parse(localStorage.getItem("clipper-brush") || "{}");
const tmParts = () => { const on = tmGives(); return tmBrush.parts.filter(([k, , , , std]) => on[k] ?? std); };
function tmPasteTo(list, parts) {
  const from = tmBrush.from, seen = new Set();
  stEdit(() => {
    for (const i of list) for (const [k, , fields, may] of parts) {
      if (!may(i) || (k === "trans" && !st.doc.items.indexOf(i))) continue;
      seen.add(i.id);
      // The volume per sound only when this clip has those sounds.
      if (k === "vol" && from.tv && !(stMedia(i).tracks.length > Math.max(...Object.keys(from.tv)))) { i.vol = from.vol ?? 1; continue; }
      if (k === "speed") { const len = i.len * val(i, "speed") / val(from, "speed"); i.speed = val(from, "speed"); i.len = clamp(Math.round(len), 6, room(i)); continue; }
      // Not the shakes: their moments belong to that one clip.
      if (k === "fx") { const own = i.fx?.shakes, { shakes, ...rest } = JSON.parse(JSON.stringify(from.fx || {})); if (Object.keys(rest).length) i.fx = rest; else delete i.fx; if (own) lookSet(i, "shakes", own); continue; }
      for (const q of fields) if (from[q] === undefined) delete i[q]; else i[q] = JSON.parse(JSON.stringify(from[q]));
    }
  }, { ripple: true });
  if (!seen.size) return moSay(T("Nothing here can take these settings."));
  for (const id of seen) tlEls.get(id)?.animate([{ filter: "brightness(1.7)" }, { filter: "none" }], { duration: 380, easing: "ease-out" });
  moSay(TP(seen.size, "The settings are on {n} thing.", "The settings are on {n} things."));
}
const tmBar = mk("div");
tmBar.id = "tm-brush";
function tmBrushOff() {
  if (!tmBrush) return false;
  tmBrush = null; tmBar.remove(); document.body.classList.remove("tm-brushing"); tmBrushDraw();
  return true;
}
function tmBrushOn(i = only()) {
  if (tmBrushOff()) return;
  if (!i) return moSay(T("Select a clip first."));
  const main = inMain(i.id), parts = TM_GIVE.filter((p) => p[5](i, main));
  if (!parts.length) return moSay(T("This clip has no changes to copy."));
  tmRangeOff?.(); stPause();
  tmBrush = { id: i.id, video: st.id, from: JSON.parse(JSON.stringify(i)), main, parts };
  const on = tmGives(), all = mk("button", "", main ? T("On all clips") : T("On all like this")), done = mk("button", "primary", T("Done")), box = mk("div", "tm-gives");
  box.append(...parts.map(([k, name, , , std, , pic]) => {
    const b = mk("button"), show = () => { const y = tmGives()[k] ?? std; b.classList.toggle("on", y); b.setAttribute("aria-pressed", String(y)); all.disabled = !tmParts().length; };
    b.innerHTML = TM_SVG(pic); b.append(mk("span", "", T(name))); b.dataset.part = k; b.title = T(name); b.setAttribute("aria-label", T(name));
    b.onclick = () => { const v = tmGives(); v[k] = !(v[k] ?? std); localStorage.setItem("clipper-brush", JSON.stringify(v)); show(); };
    b.classList.toggle("on", on[k] ?? std); b.setAttribute("aria-pressed", String(on[k] ?? std));
    return b;
  }));
  all.disabled = !tmParts().length;
  all.onclick = () => { const f = tmBrush, like = f.main ? st.doc.items : st.doc.layers.filter((l) => !l.m === !f.from.m && (!l.m || isSound(l) === isSound(f.from))); tmPasteTo(like.filter((l) => l.id !== f.id), tmParts()); };
  done.onclick = tmBrushOff;
  const lead = mk("b", "tm-lead"); lead.innerHTML = TM_SVG(TM_PIC[23]); lead.append(mk("span", "", T("Click a clip")));
  tmBar.replaceChildren(lead, box, all, done);
  $("tm-tools").parentElement.append(tmBar);
  document.body.classList.add("tm-brushing"); tmBrushDraw();
}
function tmBrushDraw() {
  if (tmBrush && tmBrush.video !== st.id) return tmBrushOff();
  for (const [id, e] of tlEls) e.classList.toggle("tm-from", tmBrush?.id === id);
}
TM.draw.push(tmBrushDraw);
TM.esc.push(tmBrushOff);
TM.down.push((e) => {
  const c = tmBrush && e.button === 0 && e.target.closest(".tl-c");
  if (!c) return false;
  if (c.dataset.id === tmBrush.id) return true;
  const parts = tmParts();
  if (parts.length) tmPasteTo([findItem(c.dataset.id)], parts); else moSay(T("Choose what to copy above the timeline."));
  return true;
});
tmButton("tm-give", TM_PIC[23], K("Copy style"), K("Copy the look of this clip to others (Alt+V)"), () => tmBrushOn());
TM.keys["alt+v"] = () => tmBrushOn();
// Another clip in the same place: length, volume, zooms and texts stay.
async function tmReplace(i, c) {
  const m = await mediaOf(c);
  if (!m) return;
  i = findItem(i.id);
  if (!i) return;
  const len = i.len, own = c.own && st.doc.media[m].own_cam, cam = own || await probeCam(c);
  if (own) c = { ...c, camera_path: own.path, camera: own };
  if (!st.doc || findItem(i.id) !== i) return;
  stEdit(() => {
    // The camera and the loosened sound of the old clip go with it.
    const old = st.doc.layers.filter((l) => tieOwner(l)?.i === i && (isCam(l) || stMedia(l).of));
    st.doc.layers = st.doc.layers.filter((l) => !old.includes(l));
    if (old.some((l) => stMedia(l).of)) delete i.vol;
    // Volume points and shakes are kept as times in the file: they stay where they are on the clip.
    const t0 = val(i, "in");
    if (i.vp) i.vp = i.vp.map(([t, v]) => [t - t0, v]);
    if (i.fx?.shakes) lookSet(i, "shakes", i.fx.shakes.map((q) => ({ ...q, t: q.t - t0 })));
    if (i.tv && !(st.doc.media[m].tracks.length > Math.max(...Object.keys(i.tv)))) delete i.tv;
    delete i.slow; i.m = m; i.in = 0; i.len = Math.min(len, room(i));
    putCamera(c, i, cam);
  }, { ripple: true });
  moSay(i.len < len ? T("Replaced. The new clip is shorter.") : T("Replaced"));
}
function tmReplaceBox(i, x, y) {
  const all = [...friendClips(), ...(stMedia(i).own || !st.doc.month ? ownClips().slice(0, 60) : [])].filter((c) => clipKey(c) !== clipKey(stMedia(i))), list = mk("div", "tm-clips");
  if (!all.length) return moSay(st.doc.month ? T("There is no other clip in this month.") : T("There is no other clip."));
  const used = new Set(st.doc.items.map((q) => clipKey(stMedia(q))));
  list.append(...all.map((c) => { const b = mk("button", "tm-clip"), s = mk("span"); s.append(mk("b", "", `${c.game} · ${c.who || c.folder}`), mk("small", "", used.has(clipKey(c)) ? T("Already in the video") : fmtWhen(c.made))); b.append(moThumb(c, false), s); b.onclick = () => { closeShare(); tmReplace(i, c); }; return b; }));
  const box = tmBox(x, y, "tm-other", mk("h3", "", T("Replace it with")), list);
  tmPlace(box, x, y); list.firstChild.focus({ preventScroll: true });
}
TM.menu.push((c) => {
  if (!c.i) return [];
  const spot = () => { const r = tlEls.get(c.i.id)?.getBoundingClientRect(), b = tlBox.getBoundingClientRect(); return [clamp(r ? r.left + 20 : 0, b.left + 8, b.right - 280), b.top - 60]; };
  return [{ g: 23, label: T("Give settings to other clips"), key: "Alt+V", click: () => { tmBrushOff(); tmBrushOn(c.i); } },
    ...(c.main && st.sel.size < 2 && stMedia(c.i)?.kind === "video" ? [{ g: 42, label: T("Replace with another clip…"), click: () => tmReplaceBox(c.i, ...spot()) }] : [])];
});

// ---------- 19f: markers ----------
// Chapters: a flag with a name, in the ruler. They go along with the clip under them. A chapter goes on
// until the next one, or until its own `end`.
TM.keep.push("marks");
const tmMarks = () => st.doc?.marks || [];
// stEdit: a marker goes along with the clip it is on.
function tmHold(hold, s) {
  const was = (i) => ({ m: i.m, in: val(i, "in"), speed: val(i, "speed"), len: i.len });
  for (const l of tmMarks()) { const k = st.doc.items.findIndex((i, n) => l.at >= s[n] && l.at < s[n + 1]); if (k >= 0) hold.push({ l, id: st.doc.items[k].id, off: l.at - s[k], was: was(st.doc.items[k]) });
    // The end goes along with the clip that it is in. Without that clip the chapter goes on until the next one.
    const e = l.end ? st.doc.items.findIndex((i, n) => l.end > s[n] && l.end <= s[n + 1]) : -1;
    if (e >= 0) hold.push({ l: { set at(v) { l.end = v; }, lost() { delete l.end; } }, id: st.doc.items[e].id, off: l.end - s[e], was: was(st.doc.items[e]) }); }
}
const tmFlags = mk("div");
tmTop.append(tmFlags);
function tmMark(t = Math.round(st.t), open) {
  const had = tmMarks().find((m) => Math.abs(m.at - t) <= 3);
  if (had) return tmMarkBox(had);
  // With a chosen piece (I and O), and the line in it, the chapter is that piece.
  const r = typeof tmHas === "function" && tmHas() && t >= st.range.a && t <= st.range.b ? st.range : null, m = { id: stUid(), at: Math.round(r ? r.a : t), text: "", ...(r ? { end: Math.round(r.b) } : {}) };
  stEdit(() => { st.doc.marks = [...tmMarks(), m].sort((a, b) => a.at - b.at); });
  if (open) tmMarkBox(m); else moSay(T("Chapter put down. Press M again to give it a name."));
}
const tmMarkOf = (id) => tmMarks().find((m) => m.id === id);
// Where a chapter ends: its own end, else the next one or the end of the video.
const tmMarkEnd = (m) => Math.min(m.end || 1e9, tmMarks().find((x) => x.at > m.at)?.at ?? 1e9, total());
const tmMarkAt = (t) => tmMarks().findLast((m) => m.at < t);
// "Up to here", for the chapter the line is in (also after its end: then it gets longer).
function tmMarkStop(t = Math.round(st.t)) {
  const m = tmMarkAt(t);
  if (!m || t - m.at < 6) return moSay(T("Start a chapter first (M)."));
  stEdit(() => { tmMarkOf(m.id).end = t; });
  moSay(TF("This chapter goes from {a} to {b}.", { a: stTime(m.at), b: stTime(t) }));
}
function tmMarkBox(m) {
  const id = m.id, e = tmFlags.querySelector(`[data-mark="${id}"]`), r = e?.getBoundingClientRect() || tlBox.getBoundingClientRect(), inp = mk("input");
  inp.type = "text"; inp.maxLength = 80; inp.value = m.text; inp.placeholder = T("For example: the shark"); inp.setAttribute("aria-label", T("Name of the chapter")); inp.spellcheck = false;
  inp.oninput = () => stEdit(() => { tmMarkOf(id).text = inp.value; }, { key: "mark" + id, anim: false });
  inp.onkeydown = (ev) => { if (ev.key === "Enter") closeShare(); };
  const foot = mk("div", "tm-foot"), when = mk("p", "tm-when"), next = btn(T("Until the next one"), () => { stEdit(() => { delete tmMarkOf(id).end; }); show(); });
  const show = () => { const x = tmMarkOf(id); when.replaceChildren(mk("span", "", TF("From {a} to {b}", { a: stTime(x.at), b: stTime(tmMarkEnd(x)) })), ...(x.end ? [next] : [])); };
  show();
  foot.append(btn(T("Remove chapter"), () => { closeShare(); stEdit(() => { st.doc.marks = tmMarks().filter((x) => x.id !== id); }); }, "danger"), btn(T("Done"), closeShare));
  const box = tmBox(0, 0, "tm-mark-box", inp, when, mk("p", "", T("Drag the end of the bar to change it.")), mk("p", "", T("YouTube needs at least 3 chapters of 10 seconds.")), foot);
  tmPlace(box, r.left, r.top - box.offsetHeight - 6);
  inp.focus({ preventScroll: true });
}
function tmMarksDraw() {
  tmFlags.replaceChildren(...tmMarks().flatMap((m) => {
    const to = tmMarkEnd(m), bar = mk("div", "tm-chap" + (m.end ? " own" : "")), end = mk("i", "tm-chap-e");
    bar.style.left = tlX(m.at) + "px"; bar.style.width = Math.max(0, (to - m.at) * st.pps) + "px";
    end.dataset.end = m.id; end.title = T("Drag: where the chapter ends"); bar.append(end);
    const b = mk("button", "tm-flag" + (m.text ? " text" : ""));
    b.dataset.mark = m.id; b.style.left = tlX(m.at) + "px";
    b.append(mk("span", "", m.text)); b.title = m.text || T("Chapter"); b.setAttribute("aria-label", `${b.title} ${stTime(m.at)}`);
    b.onclick = (e) => { if (e.detail) return; stSeek(m.at); tmMarkBox(m); };   // the keyboard; the mouse goes through `down`
    return [bar, b];
  }));
  // A long text stops where the chapter ends.
  for (const b of tmFlags.querySelectorAll(".tm-flag")) b.style.maxWidth = Math.max(12, Math.min(180, parseFloat(b.previousSibling.style.width) - 10)) + "px";
}
TM.draw.push(tmMarksDraw);
TM.tidy.push(() => {
  if (!st.doc.marks) return;
  for (const m of st.doc.marks) m.at = clamp(Math.round(m.at), 0, Math.max(0, total() - 1));
  st.doc.marks.sort((a, b) => a.at - b.at);
  // An end that is past the next chapter, or before its own start, is no end.
  for (const m of st.doc.marks) if ("end" in m) { m.end = Math.round(m.end); if (!(m.end - m.at >= 6) || m.end >= (st.doc.marks.find((x) => x.at > m.at)?.at ?? total())) delete m.end; }
  if (!st.doc.marks.length) delete st.doc.marks;
});
TM.snaps.push((not) => tmMarks().flatMap((m) => [...(m.id !== not ? [m.at] : []), ...(m.end && not !== "end" + m.id && m.id !== not ? [m.end] : [])]));
TM.down.push((e) => {
  const id = e.target.dataset?.end, m = id && tmMarkOf(id);
  if (!m || e.button !== 0) return false;
  const at0 = tmMarkEnd(m), top = Math.min(total(), tmMarks().find((x) => x.at > m.at)?.at ?? 1e9);
  closeShare();
  return tmDrag(e, { fn: (dx) => { const s = snapTo(at0 + dx, "end" + id), x = tmMarkOf(id); snapLine(s); x.end = clamp(Math.round(s ?? at0 + dx), x.at + 6, top); st.t = Math.min(x.end, total() - 1); }, click: () => stSeek(at0 - 1) });
});
TM.down.push((e) => {
  const b = e.target.closest(".tm-flag");
  if (!b || e.button !== 0) return false;
  const id = b.dataset.mark, at0 = tmMarkOf(id).at, end0 = tmMarkOf(id).end;
  closeShare();
  return tmDrag(e, {
    fn: (dx) => { const s = snapTo(at0 + dx, id); snapLine(s); const m = tmMarkOf(id); m.at = clamp(Math.round(s ?? at0 + dx), 0, total() - 1); if (end0) m.end = end0 + m.at - at0; st.t = m.at; },
    click: () => { stSeek(at0); setTimeout(() => tmMarkOf(id) && tmMarkBox(tmMarkOf(id)), 0); },
  });
});
{
  const b = tmButton("tm-mark", '<path d="M6 21V4M6 4.5h11l-2.5 4 2.5 4H6"/>', K("Chapter"), K("Start a chapter at the playhead (M)"), (e) => { e.stopPropagation(); if (total()) tmMark(undefined, true); });
  TM.tick.push(() => { b.disabled = !total(); });
}
const tmMarkGo = (by) => { const t = Math.round(st.t), v = tmMarks().map((m) => m.at).filter((x) => (by < 0 ? x < t : x > t)); if (v.length) { stPause(); stSeek(by < 0 ? Math.max(...v) : Math.min(...v)); tlShow(st.t); } };
Object.assign(TM.keys, { m: (e) => { if (!e.repeat && total()) tmMark(); }, "shift+m": (e) => { if (!e.repeat && total()) tmMarkStop(); }, "shift+arrowup": () => tmMarkGo(-1), "shift+arrowdown": () => tmMarkGo(1) });
TM.menu.push((c) => (c.cut ? [] : [{ g: 33, label: T("Chapter starts here"), key: "M", off: !total(), click: () => tmMark(c.t, true) },
  ...(tmMarkAt(c.t) ? [{ g: 34, label: T("Chapter ends here"), key: "Shift+M", click: () => tmMarkStop(Math.round(c.t)) }] : []),
  ...(!c.i && tmMarks().length ? [{ g: 63, label: T("To the chapter before"), key: "Shift+↑", click: () => tmMarkGo(-1) }, { g: 64, label: T("To the next chapter"), key: "Shift+↓", click: () => tmMarkGo(1) }] : [])]));
TM.list.push([K("Start a chapter"), "M"], [K("End the chapter"), "Shift+M"]);
// Chapters for under the video on YouTube: the flags with a name, else the clips. The first is at
// 0:00, there are three or more, and each lasts ten seconds at least (support.google.com/youtube/answer/9884579).
function tmChapters(d) {
  const len = Math.max(0, d.items.reduce((a, i) => a + i.len, 0)), v = [], hour = len >= 3600 * FPS;
  let from = (d.marks || []).filter((m) => m.text.trim()).flatMap((m, n, all) => { const next = all[n + 1]?.at ?? len, end = m.end || next; return [{ at: m.at, text: m.text.trim() }, ...(next - end >= 10 * FPS ? [{ at: end, text: T("In between") }] : [])]; }), at = 0;   // YouTube only knows where one starts
  if (!from.length) from = d.items.map((i) => { const m = d.media[i.m], x = { at, text: [m?.name, m?.who].filter(Boolean).join(" · ") }; at += i.len; return x; });
  if (from[0]?.at >= 10 * FPS) from.unshift({ at: 0, text: T("Start") });
  for (const x of from) {
    const sec = v.length ? Math.floor(x.at / FPS) : 0;
    if (v.length && (sec - v[v.length - 1].sec < 10 || x.text === v[v.length - 1].text)) continue;
    v.push({ sec, text: x.text });
  }
  while (v.length && len / FPS - v[v.length - 1].sec < 10) v.pop();
  const two = (n) => String(n).padStart(2, "0");
  return v.length < 3 ? "" : v.map((x) => `${hour ? `${Math.floor(x.sec / 3600)}:${two(Math.floor(x.sec / 60) % 60)}` : Math.floor(x.sec / 60)}:${two(x.sec % 60)} ${x.text}`).join("\n");
}
async function tmCopyChapters(d) {
  const text = tmChapters(d);
  if (!text) return moSay(T("YouTube needs at least 3 chapters of 10 seconds."));
  try { await navigator.clipboard.writeText(text); moSay(T("Chapters copied")); } catch (err) { say(err); }
}
let tmMade = null;
TM.out.push([95, (d) => { tmMade = JSON.parse(JSON.stringify({ items: d.items, media: d.media, marks: d.marks })); }]);
TM.done.push(() => { const text = tmMade && tmChapters(tmMade); $("tm-chapters")?.remove(); if (!text) return; const b = btn(T("Copy the chapters"), () => tmCopyChapters(tmMade)); b.id = "tm-chapters"; b.title = text; $("tm-done").append(b); });
TM.menu.push((c) => (c.i || c.cut ? [] : [{ g: 70, label: T("Copy chapters for YouTube"), off: !total(), click: () => tmCopyChapters(st.doc) }]));

// ---------- 19g: moving a cut, another moment ----------
// Moving a cut: the clip before gets longer, the one after shorter, the video stays as long as it was.
function tmRoll(id, by) {
  const k = st.doc.items.findIndex((i) => i.id === id), a = st.doc.items[k - 1], b = st.doc.items[k];
  if (!a || !b) return 0;
  const pic = !b.m || stMedia(b).kind === "image", sp = val(b, "speed");
  by = clamp(by, Math.max(6 - a.len, pic ? -1e9 : -Math.floor(val(b, "in") / sp * FPS)), Math.min(b.len - 6, room(a) - a.len));
  if (!by) return 0;
  // Their cameras end and begin at the same cut.
  const at = starts()[k], cams = st.doc.layers.filter((l) => !isSound(l) && tieOwner(l)), left = cams.filter((l) => tieOwner(l).i === a && Math.abs(l.at + l.len - at) <= 1), right = cams.filter((l) => tieOwner(l).i === b && Math.abs(l.at - at) <= 1);
  trimItem(a, 0, -by); trimItem(b, by, 0);
  for (const l of left) trimItem(l, 0, -by);
  for (const l of right) l.at += trimItem(l, by, 0);
  return by;
}
// While a cut moves: the last picture before it and the first one after it, side by side above the timeline.
function tmPair(at) {
  const box = mk("div", "tm-pair"), two = [T("Last picture"), T("First picture")].map((name) => { const f = mk("figure"); f.append(mk("figcaption", "", name)); box.append(f); return f; });
  const see = (f, i, t) => {
    const m = stMedia(i);
    if (!m) return;
    if (!f.v) { f.v = mk(m.kind === "image" ? "img" : "video"); f.v.muted = true; f.v.src = (m.kind === "image" ? convertFileSrc : videoSrc)(m.path); f.prepend(f.v); f.v.onloadedmetadata = f.v.onseeked = () => { if (Math.abs(f.v.currentTime - f.t) > .008) f.v.currentTime = f.t; }; }
    f.t = Math.min(t, (m.dur || 1e9) - .01);
    if (m.kind !== "image" && f.v.readyState && !f.v.seeking) f.v.onseeked();
  };
  return { box, show(a, b) {
    see(two[0], a, srcTime(a, a.len - 1)); see(two[1], b, srcTime(b, 0));
    if (!box.isConnected) document.body.append(box);
    const r = tlBox.getBoundingClientRect(), w = box.offsetWidth;
    box.style.left = clamp(r.left + tlX(at()) - tlBox.scrollLeft - w / 2, 8, innerWidth - w - 8) + "px"; box.style.top = r.top - box.offsetHeight - 6 + "px";
  }, off() { box.remove(); for (const f of two) f.v?.removeAttribute("src"); } };
}
// Another moment of the same file, in the same place and as long as it was.
function tmSlide(id, by) {
  const i = findItem(id), m = stMedia(i);
  if (!m || m.kind === "image") return 0;
  const most = Math.max(0, m.dur - (srcTime(i, i.len) - val(i, "in"))), was = val(i, "in");
  const mine = inMain(id) ? st.doc.layers.filter((l) => tieOwner(l)?.i === i) : [];
  i.in = clamp(was - by / FPS * val(i, "speed"), 0, most);
  // The camera and the loose sound show the other moment too.
  for (const l of mine) {
    const to = val(l, "in") + i.in - was, short = Math.ceil(Math.max(0, -to) / val(l, "speed") * FPS);
    l.in = Math.max(0, to);
    if (short) { l.at += short; l.len -= short; }
    l.len = Math.max(6, Math.min(l.len, room(l)));
  }
  return i.in - was;
}
const tmFull = (i) => { const m = stMedia(i); return !m || m.kind === "image" || m.dur - (srcTime(i, i.len) - val(i, "in")) < .02; };
let tmSlip = null;   // the clip that a plain drag slides, chosen in the menu
const tmSlipOff = () => { const had = !!tmSlip; tmSlip = null; tmSlipDraw(); return had; };
function tmSlipDraw() { for (const [id, e] of tlEls) e.classList.toggle("tm-slip", id === tmSlip); }
function tmNoRoom() { moSay(T("The whole clip is already in use. Make it shorter first.")); }
TM.down.push((e) => {
  if (e.button !== 0) return false;
  const cut = e.target.closest(".tl-cut"), el = e.target.closest(".tl-c");
  if (e.target.closest(".tl-side")) return false;   // the side of a transition makes it longer (cutspan.js)
  if (cut) {
    const id = cut.dataset.cut, k = st.doc.items.findIndex((i) => i.id === id), at = starts()[k], pair = tmPair(() => starts()[k]);
    return tmDrag(e, {
      fn: (dx) => { const s = snapTo(at + dx, null, { skip: [at, at - (transOf(k)?.len || 0) / 2, at + (transOf(k)?.len || 0) / 2] }), by = tmRoll(id, Math.round((s ?? at + dx) - at)); snapLine(at + by); st.t = at + by; pair.show(st.doc.items[k - 1], st.doc.items[k]); },
      end: pair.off,
      click: () => cut.click(),
    });
  }
  if (!el) { tmSlipOff(); return false; }
  const i = findItem(el.dataset.id), mine = tmSlip === i.id;
  if (!mine) tmSlipOff();
  if (!(e.altKey || mine) || e.ctrlKey || e.shiftKey || e.target.closest(".h-l, .h-r, .tl-zoom, .tm-slow") || !i.m || stMedia(i).kind === "image") return false;
  if (!st.sel.has(i.id) || st.sel.size > 1) select(i.id);
  if (!inMain(i.id) && tieLocked(i)) { tieSay(i); return true; }
  if (tmFull(i)) { tmNoRoom(); return true; }
  const s = tmStart(i), tip = mk("b", "tm-tip"), stay = st.t >= s && st.t < s + i.len ? st.t : s;
  return tmDrag(e, {
    fn: (dx) => { const by = tmSlide(i.id, dx); tip.textContent = `${by < 0 ? "−" : "+"}${secsText(Math.abs(by) * FPS)}`; if (!tip.isConnected) tmOver.append(tip); tip.style.left = tlX(s + i.len / 2) + "px"; tip.style.top = tlTop(findItem(i.id)) - 4 + "px"; st.t = stay; },
    end: () => { tip.remove(); tmSlipDraw(); },
  });
});
TM.esc.push(tmSlipOff);
TM.draw.push(() => { if (tmSlip && !findItem(tmSlip)) tmSlip = null; tmSlipDraw(); for (const b of document.querySelectorAll(".tl-cut")) b.title += "\n" + T("Drag it to move the cut"); });
// One frame at a time: a text or sound moves, a clip shows a moment earlier or later.
function tmNudge(by) {
  const v = [...st.sel].map(findItem).filter(Boolean);
  if (!v.length) return false;
  const main = v.filter((i) => inMain(i.id)), rest = v.filter((i) => !inMain(i.id) && !tieLocked(i));
  if (!rest.length && !main.length) return tieSay(v[0]);
  if (!rest.length && main.every(tmFull)) return tmNoRoom();
  if (rest.length) by = Math.max(by, -Math.min(...rest.map((l) => l.at)));
  stEdit(() => { for (const l of rest) l.at += by; if (!rest.length) for (const i of main) tmSlide(i.id, -by); }, { key: "nudge" + v[0].id, anim: false });
}
Object.assign(TM.keys, { "alt+arrowleft": () => tmNudge(-1), "alt+arrowright": () => tmNudge(1), "alt+shift+arrowleft": () => tmNudge(-10), "alt+shift+arrowright": () => tmNudge(10) });
TM.menu.push((c) => (c.i && st.sel.size < 2 && c.i.m && ["video", "audio"].includes(stMedia(c.i)?.kind) ? [{ g: 41, label: T("Choose another moment"), key: T("Alt+drag"), click: () => {
  if (!c.main && tieLocked(c.i)) return tieSay(c.i);
  if (tmFull(c.i)) return tmNoRoom();
  tmSlip = c.i.id; tmSlipDraw(); moSay(T("Drag the clip left or right. Click beside it when you're done."));
} }] : []));

// ---------- 19h: slow moments ----------
// A slow (or fast) moment inside a clip: `i.slow` = [{ at, len, s }] in frames of the clip, like zooms.
// It goes there and back in three small steps on each side, so the export can make it out of pieces
// with one speed each. A block may stick out of the clip after a cut; the picture stays the same.
const tmEase = (len) => Math.max(1, Math.min(5, Math.floor(len / 9)));
// Steps inside a block: [from, to, speed].
function tmSteps(z) {
  const e = tmEase(z.len), v = [], f = (j) => 1 + (z.s - 1) * j / 4;
  for (let j = 1; j < 4; j++) v.push([(j - 1) * e, j * e, f(j)]);
  v.push([3 * e, z.len - 3 * e, z.s]);
  for (let j = 3; j > 0; j--) v.push([z.len - j * e, z.len - (j - 1) * e, f(j)]);
  return v;
}
const tmGrow = (z, u) => tmSteps(z).reduce((a, [p, q, f]) => a + clamp(u - p, 0, q - p) * (f - 1), 0);
const tmSrc = (i, local) => val(i, "in") + (local + i.slow.reduce((a, z) => a + tmGrow(z, local - z.at) - tmGrow(z, -z.at), 0)) / FPS * val(i, "speed");
// The other way round: at which frame of the clip is this moment of the file?
function tmLocal(i, src) {
  let a = -1e6, b = 1e6;
  for (let n = 0; n < 50; n++) { const m = (a + b) / 2; if (tmSrc(i, m) < src) a = m; else b = m; }
  return b;
}
TM.speed = (i, local) => { for (const z of i.slow) for (const [p, q, f] of tmSteps(z)) if (local - z.at >= p && local - z.at < q) return f * val(i, "speed"); return val(i, "speed"); };
function tmCutSlow(i, b, n) { b.slow = b.slow.map((z) => ({ ...z, at: z.at - n })); }
// Before trimItem adds `a` at the normal speed to `in`: what the slow moment makes different goes in first.
function tmTrimSlow(i, a) { i.in = srcTime(i, a) - a / FPS * val(i, "speed"); for (const z of i.slow) z.at -= a; }
// A change of the slow moments: the clip keeps its last picture, and zooms, texts and markers stay at theirs.
function tmReslow(id, fn, key = "slow" + Date.now()) {
  const i = findItem(id), main = inMain(id), s = tmStart(i), where = (n) => (i.slow ? tmSrc(i, n) : srcTime(i, n)), end = where(i.len);
  const zs = (i.zooms || []).map((z) => [z, where(z.at), where(z.at + z.len)]);
  // The friend's camera that belongs to this clip slows down with it.
  const cams = main ? st.doc.layers.filter((l) => (stMedia(l)?.camera_of && (stMedia(i).own ? stMedia(i).own_cam?.path === stMedia(l).path : stMedia(l).camera_of === stMedia(i).clip) || stMedia(l)?.of && tieOwner(l)?.i === i) && val(l, "speed") === val(i, "speed") && l.at < s + i.len && l.at + l.len > s).map((l) => [l, where(l.at - s), where(l.at + l.len - s)]) : [];
  const on = main ? [...st.doc.layers.filter((l) => !cams.some((c) => c[0] === l) && !tmMusic(l)), ...(st.doc.marks || []).flatMap((m) => [m, ...(m.end ? [{ get at() { return m.end; }, set at(v) { m.end = v; } }] : [])])].filter((l) => l.at >= s && l.at < s + i.len).map((l) => [l, where(l.at - s)]) : [];
  stEdit(() => {
    const had = (i.slow || []).map((z) => ({ z, ...z }));
    fn(i);
    // The other slow moments behind it stay at theirs too: they move up as much as the clip got longer there.
    const same = (h) => i.slow.includes(h.z) && h.at === h.z.at && h.len === h.z.len && h.s === h.z.s, more = (v, at) => v.reduce((a, z) => a - (z.at < at ? tmGrow(z, z.len) : 0), 0);
    const kept = had.filter(same), old = had.filter((h) => !kept.includes(h)), now = (i.slow || []).filter((z) => !kept.some((h) => h.z === z));
    const move = () => { for (const h of kept) h.z.at = Math.round(h.at + more(now, h.at) - more(old, h.at)); };
    move();
    // A fast one takes more of the clip than it is long: it stops where the next one begins.
    for (const z of now) for (const h of kept) if (h.at > z.at) while (z.len > 18 && z.at + z.len > h.z.at) { z.len--; move(); }
    if (!i.slow?.length) delete i.slow;
    const back = (x) => (i.slow ? tmLocal(i, x) : (x - val(i, "in")) / val(i, "speed") * FPS);
    i.len = Math.max(6, Math.round(back(end)));
    for (const [z, a, b] of zs) { z.at = Math.round(back(a)); z.len = Math.max(12, Math.round(back(b)) - z.at); }
    for (const x of on) x[1] = back(x[1]);
    for (const x of cams) { x[1] = Math.round(back(x[1])); x[2] = Math.round(back(x[2])); }
  }, { ripple: true, key, anim: false });
  if (on.length + cams.length) stEdit(() => {
    for (const [l, n] of on) l.at = Math.round(s + n);
    for (const [l, a, b] of cams) { l.at = s + a; l.len = b - a; if (i.slow) l.slow = i.slow.map((z) => ({ ...z, at: z.at - a })); else delete l.slow; const most = Math.floor(l.slow ? tmLocal(l, stMedia(l).dur) : (stMedia(l).dur - val(l, "in")) / val(l, "speed") * FPS); l.len = Math.max(6, Math.min(l.len, most)); }
  }, { key, anim: false });
}
TM.tidy.push(() => {
  for (const [k, i] of st.doc.items.entries()) if (i.slow) {
    // Not under a fade or a transition: there the picture belongs to two clips. Its camera goes along.
    const was = JSON.stringify(i.slow), cams = st.doc.layers.filter((l) => l.slow && tieOwner(l)?.i === i), at = tmStart(i), len = i.len;
    const lead = Math.max(val(i, "fin"), k ? i.trans?.len || 0 : 0), tail = Math.max(val(i, "fout"), st.doc.items[k + 1]?.trans?.len || 0);
    i.slow = i.slow.filter((z) => z.at < i.len && z.at + z.len > 0 && !(lead && z.at < lead && z.at + z.len < lead + 18) && !(tail && z.at > i.len - tail - 18));
    for (const z of i.slow) { if (lead && z.at < lead) { z.len -= lead - z.at; z.at = lead; } if (tail && z.at + z.len > i.len - tail) z.len = i.len - tail - z.at; }
    i.slow = i.slow.filter((z) => z.len >= 18);   // nothing left of it between two transitions
    const same = JSON.stringify(i.slow) === was;
    if (!i.slow.length) delete i.slow;
    if (!same) for (const l of cams) if (!staySlow(l, i, at, l.at - at, 1, Math.abs(l.at - at + l.len - len) <= 1)) st.doc.layers = st.doc.layers.filter((x) => x !== l);
  }
  for (const l of st.doc.layers) if (l.slow) { l.slow = l.slow.filter((z) => z.at < l.len && z.at + z.len > 0); if (!l.slow.length) delete l.slow; }
});
const tmSlowRoom = (i, z) => { const o = i.slow.filter((x) => x !== z); return [Math.max(0, ...o.filter((x) => x.at < z.at).map((x) => x.at + x.len)), Math.min(i.len, ...o.filter((x) => x.at > z.at).map((x) => x.at))]; };
function tmSlowAdd(id) {
  const i = findItem(id), k = st.doc.items.indexOf(i), tail = Math.max(val(i, "fout"), st.doc.items[k + 1]?.trans?.len || 0), lead = Math.max(val(i, "fin"), k > 0 ? i.trans?.len || 0 : 0);
  const n = Math.max(lead, Math.round(st.t) - tmStart(i)), end = Math.min(i.len - tail, ...(i.slow || []).filter((z) => z.at > n).map((z) => z.at)), long = Math.min(FPS, end - n);
  if (long < 18 || (i.slow || []).some((z) => n >= z.at && n < z.at + z.len)) return moSay(T("There is no room here."));
  // One second of the clip at half speed.
  tmReslow(id, (c) => { const z = { at: n, len: 36, s: .5 }; tmFill(z, long); c.slow = [...(c.slow || []), z].sort((a, b) => a.at - b.at); st.slow = z.at; });
  select(id); st.slow = n; inspect(); tmSlowDraw();
  stSeek(tmStart(findItem(id)) + n);
}
// As long as it takes to show `long` frames of the clip at this speed.
function tmFill(z, long) { z.len = 18; while (z.len + tmGrow(z, z.len) < long && z.len < 36000) z.len++; }
const tmSlowOf = (i) => (i?.slow && inMain(i.id) ? i.slow.find((z) => z.at === st.slow) : undefined);
function tmSlowDraw() {
  for (const [id, e] of tlEls) {
    const i = findItem(id), box = e.querySelector(".tm-slows");
    if (!i?.slow || !inMain(id)) { box?.remove(); continue; }
    const b = box || mk("div", "tm-slows");
    b.replaceChildren(...i.slow.map((z) => { const d = mk("div", "tm-slow" + (st.sel.has(id) && st.slow === z.at ? " on" : "")); d.dataset.slow = z.at; d.style.left = z.at * st.pps + "px"; d.style.width = Math.max(10, z.len * st.pps) + "px"; d.title = T("Drag to move. Drag the end to change the length."); d.classList.toggle("tight", z.len * st.pps < 58); const s = mk("span", "", tmTimes(z.s)); s.insertAdjacentHTML("afterbegin", `<svg class="ico" viewBox="0 0 24 24" aria-hidden="true">${TM_PIC[40]}</svg>`); d.append(s, mk("i")); return d; }));
    if (!box) e.append(b);
  }
}
const tmTimes = (s) => ({ .25: "¼×", .5: "½×" })[s] || s.toLocaleString(LOC()) + "×";
TM.draw.push(tmSlowDraw);
// The sound wave of a clip with such a moment: in pieces, stretched like the sound is.
TM.pics.push(() => {
  if (typeof auWave === "function") return;   // sound.js draws the wave itself, with srcTime
  for (const [id, e] of tlEls) {
    const i = findItem(id), m = i && stMedia(i), wave = e.querySelector(".tl-wave"), f = i?.slow && wave && m && !m.gone && art.get("wave" + m.path)?.v, key = f && JSON.stringify([i.in, i.len, i.speed, i.slow, st.pps, f]);
    if (!f) { if (wave?.key) { wave.replaceChildren(); wave.key = ""; } continue; }
    wave.style.backgroundImage = "none";
    if (wave.key === key) continue;
    wave.key = key;
    wave.replaceChildren(...tmPieces(i).map(([a, b, sp]) => { const w = mk("i"), per = FPS / sp * st.pps; w.style.cssText = `left:${a * st.pps}px;width:${(b - a) * st.pps + .5}px;background:url("${convertFileSrc(f)}") ${-srcTime(i, a) * per}px 0 / ${m.dur * per}px 100% no-repeat`; return w; }));
  }
});
TM.down.push((e) => {
  const b = e.target.closest(".tm-slow");
  if (!b || e.button !== 0) return false;
  const id = b.closest(".tl-c").dataset.id, i = findItem(id), at = +b.dataset.slow, end = e.target.tagName === "I", key = "slow" + Date.now(), z0 = { ...i.slow.find((z) => z.at === at) }, [lo, hi] = tmSlowRoom(i, i.slow.find((z) => z.at === at));
  if (!st.sel.has(id) || st.sel.size > 1) select(id);
  st.slow = at; st.zoom = null; tmSlowDraw(); inspect();
  // Its own way of dragging: moving it changes how long the clip is, so every move starts from the first state.
  const was = shot(), x0 = e.clientX; let moved = false;
  stPause();
  const move = (v) => {
    if (!moved && Math.abs(v.clientX - x0) < 4) return;
    moved = true; document.body.classList.add("tm-dragging");
    const by = Math.round((v.clientX - x0) / st.pps), old = JSON.parse(was);
    [st.doc.items, st.doc.layers] = old; tmKept(old[2]); lastAt = Date.now();
    tmReslow(id, (c) => { const z = c.slow.find((x) => x.at === at); if (end) z.len = clamp(z0.len + by, 18, Math.max(18, hi - z0.at)); else { z.at = clamp(z0.at + by, lo, Math.max(lo, hi - z0.len)); st.slow = z.at; } }, key);
    const n = findItem(id), z = tmSlowOf(n);
    if (z) stSeek(tmStart(n) + (end ? z.at + z.len - 1 : z.at));
  };
  const up = () => { removeEventListener("pointermove", move, true); removeEventListener("pointerup", up, true); removeEventListener("pointercancel", up, true); document.body.classList.remove("tm-dragging"); lastKey = ""; if (!moved) stSeek(tmStart(findItem(id)) + at); inspect(); };
  addEventListener("pointermove", move, true); addEventListener("pointerup", up, true); addEventListener("pointercancel", up, true);
  return true;
});
(TM.panel.speed ||= []).push((i) => {
  if (stMedia(i).kind === "image" || i.still || !inMain(i.id)) return null;
  const z = tmSlowOf(i), id = i.id;
  if (!z) return block("", btn(T("Slow moment here"), () => tmSlowAdd(id), "wide"));
  const long = z.len + tmGrow(z, z.len);
  return block(T("This moment"), chips("", [[.25, "¼×"], [.5, "½×"], [2, "2×"], [4, "4×"]], z.s, (s) => tmReslow(id, (c) => { const x = tmSlowOf(c); x.s = s; tmFill(x, long); })),
    btn(T("Back to the normal speed"), () => tmReslow(id, (c) => { c.slow = c.slow.filter((x) => x.at !== st.slow); }), "small"));
});
TM.keys.delete = TM.keys.backspace = ((was) => (e) => { const i = only(), z = i && tmSlowOf(i); if (z && !(typeof tmHas === "function" && tmHas())) { tmReslow(i.id, (c) => { c.slow = c.slow.filter((x) => x.at !== st.slow); }); st.slow = null; return; } return was ? was(e) : false; })(TM.keys.delete);
TM.esc.push(() => { const had = tmSlowOf(only()); st.slow = null; if (had) { tmSlowDraw(); inspect(); } return !!had; });
TM.menu.push((c) => (c.main && st.sel.size < 2 && stMedia(c.i)?.kind === "video" && !c.i.still ? [{ g: 40, label: T("Slow moment here"), click: () => tmSlowAdd(c.i.id) }] : []));
// Pieces with one speed each: [from, to, speed].
function tmPieces(i) {
  const at = new Set([0, i.len]);
  for (const z of i.slow) for (const [p, q] of tmSteps(z)) for (const x of [z.at + p, z.at + q]) if (x > 0 && x < i.len) at.add(x);
  const v = [...at].sort((a, b) => a - b);
  return v.slice(1).map((b, k) => [v[k], b, tmSpeed(i, v[k])]);
}
// The export: such a clip becomes a row of clips with one speed each, and its sound lies under them in
// three parts per moment, so there is no seam in it.
TM.out.push([20, (d) => {
  const items = [], layers = []; let at = 0;
  const over = (k) => { const a = d.items[k - 1], b = d.items[k], t = a && b?.trans; return t ? { len: Math.floor(Math.min(t.len, a.len, b.len) / 2) * 2, mix: OVERLAPS.includes(t.kind) } : { len: 0 }; };
  // `s`: where it is on the timeline; `a`, `b`: the transitions at its two ends.
  const split = (i, s, a, b, put) => {
    const parts = tmPieces(i), m = d.media[i.m];
    parts.forEach(([from, to, sp], n) => {
      const p = { ...i, id: `${i.id}-${n}`, in: tmSrc(i, from), len: to - from, speed: sp, vol: 0, fin: n ? 0 : val(i, "fin"), fout: n < parts.length - 1 ? 0 : val(i, "fout") };
      delete p.slow; delete p.tv; delete p.env; if (i.fxLoop) p.moveAt = (i.moveAt || 0) + from; if (n) delete p.trans;
      if (i.fx?.shakes) p.fx = { ...i.fx, shakes: i.fx.shakes.map((q) => ({ ...q, t: p.in + (shakeAtOf(i, q) - from) / FPS * sp })) };
      if (i.zooms) p.zooms = i.zooms.filter((z) => z.at < to && z.at + z.len > from).map((z) => ({ ...z, at: z.at - from }));
      put(p, s + from);
    });
    if (!m?.tracks?.length) return;
    d.media[i.m + "-snd"] = { ...m, kind: "audio" };
    const cuts = [0, ...i.slow.flatMap((z) => [z.at, z.at + z.len]), i.len].filter((x, n, v) => x >= 0 && x <= i.len && v.indexOf(x) === n).sort((x, y) => x - y);
    cuts.slice(1).forEach((to, n) => {
      const from = cuts[n], first = !n, last = n === cuts.length - 2, before = first && a.mix ? Math.min(a.len / 2, Math.floor(val(i, "in") / val(i, "speed") * FPS)) : 0, after = last && b.mix ? b.len / 2 : 0;
      const l = { id: `${i.id}-s${n}`, m: i.m + "-snd", at: s + from - before, lane: 0, in: tmSrc(i, from - before), len: to - from + before + after, vol: val(i, "vol"),
        fin: first ? Math.max(val(i, "fin"), a.mix ? before + a.len / 2 : a.len / 2) : 0, fout: last ? Math.max(val(i, "fout"), b.mix ? b.len : b.len / 2) : 0 };
      l.speed = (tmSrc(i, to) - tmSrc(i, from)) * FPS / (to - from);
      if (i.tv) l.tv = i.tv;
      if (i.env) l.env = i.env.map(([t, v]) => [t - (from - before) / FPS, v]);
      layers.push(l);
    });
  };
  d.items.forEach((i, k) => { if (i.slow) split(i, at, over(k), over(k + 1), (p) => items.push(p)); else items.push(i); at += i.len; });
  for (const l of d.layers) if (l.slow) split(l, l.at, { len: 0 }, { len: 0 }, (p, n) => layers.push({ ...p, at: n })); else layers.push(l);
  d.layers = layers;
  d.items = items;
}]);

// ---------- 19i: a zoom that moves ----------
// A zoom that moves: `to` = { x, y, s } is where it ends. player.js and render.rs do the sums.
let tmEnd = false;
const tmZoomShow = (i, z) => stSeek(tmStart(i) + (z.to && tmEnd ? z.at + z.len - Math.max(2, Math.min(z.ease, z.len / 2)) : z.at + Math.min(z.ease, Math.floor(z.len / 2))));
(TM.panel.zoom ||= []).push((i, k) => {
  const z = i.zooms[k], id = i.id, now = () => findItem(id).zooms[k];
  const v = [chips(T("While zoomed in"), [[0, T("Stand still")], [1, T("Move along")]], z.to ? 1 : 0, (on) => {
    tmEnd = !!on;
    stEdit(() => { const q = now(); if (on) q.to = q.to || { x: q.x, y: q.y, s: q.s }; else delete q.to; });
    if (on) moSay(T("Click in the video where the zoom ends."));
    tmZoomShow(findItem(id), now());
  })];
  if (z.to) v.push(chips(T("Set"), [[0, T("Start of the zoom")], [1, T("End of the zoom")]], tmEnd ? 1 : 0, (end) => { tmEnd = !!end; inspect(); tmZoomShow(findItem(id), now()); }),
    tmEnd ? slider(T("How close at the end"), { min: 110, max: 500, step: 5, get: () => now().to.s * 100, set: (x) => { now().to.s = x / 100; }, fmt: (x) => (x / 100).toLocaleString(LOC(), { maximumFractionDigits: 1 }) + "×", key: "zt" + id + k }) : null);
  return v;
});
// A click in the video, while the end is what you set: what is under the mouse goes to the middle there.
$("st-frame").addEventListener("pointerdown", (e) => {
  const i = st.doc && only(), k = st.zoom, z = i && k != null && i.zooms?.[k];
  if (e.button !== 0 || !z?.to) return;
  if (!tmEnd) { setTimeout(() => { const n = findItem(i.id); if (n?.zooms?.[k]) tmZoomShow(n, n.zooms[k]); }, 0); return; }
  e.stopImmediatePropagation(); e.preventDefault(); stPause();
  const r = $("st-frame").getBoundingClientRect(), now = zoomAt(i, Math.floor(st.t) - tmStart(i)) || { s: 1, x: .5, y: .5 };
  const to = (p, f) => { const src = f * (1 - 1 / now.s) + p / now.s; return clamp((src - .5 / z.to.s) / (1 - 1 / z.to.s), 0, 1); };
  const x = to((e.clientX - r.left) / r.width, now.x), y = to((e.clientY - r.top) / r.height, now.y);
  stEdit(() => { Object.assign(findItem(i.id).zooms[k].to, { x, y }); });
  tmZoomShow(findItem(i.id), findItem(i.id).zooms[k]);
}, true);
TM.draw.push(() => { for (const [id, e] of tlEls) { const i = findItem(id); for (const b of e.querySelectorAll(".tl-zoom")) b.classList.toggle("tm-moves", !!i?.zooms?.[b.dataset.zoom]?.to); } });

// ---------- 19j: the whole video in a strip ----------
// The whole video in one thin strip under the timeline, with a window around what you see above it.
const tmMap = mk("div"), tmMapPic = mk("canvas"), tmMapWin = mk("i");
tmMap.id = "tm-map"; tmMap.append(tmMapPic, tmMapWin); tmMap.setAttribute("aria-hidden", "true");
$("st-tl").after(tmMap);
$("st-tl").classList.add("tm-mapped");
// The strip shows as much as the timeline can scroll to, so the window is always the right size.
const tmMapEnd = () => Math.max(total(), (tlBox.scrollLeft + tlBox.clientWidth - TL.pad) / st.pps, 1);
function tmMapDraw() {
  if (!st.doc) return;
  // Everything fits already: then the strip has nothing to add.
  const fits = total() * st.pps <= tlBox.clientWidth - 2 * TL.pad + 1;
  if (tmMap.classList.toggle("fits", fits) !== tmMapDraw.was) { tmMapDraw.was = fits; if (window.laFit) laFit(); }
  const w = tmMap.clientWidth, h = tmMap.clientHeight, d = devicePixelRatio || 1;
  if (!w) return;
  tmMapPic.width = w * d; tmMapPic.height = h * d;
  const g = tmMapPic.getContext("2d"), css = getComputedStyle(document.body), col = (n) => css.getPropertyValue(n), k = w / tmMapEnd(), s = starts();
  g.scale(d, d);
  const bar = (at, len, y, hh, c, a = 1) => { g.globalAlpha = a; g.fillStyle = c; g.fillRect(at * k, y, Math.max(1, len * k - .75), hh); };
  st.doc.items.forEach((i, n) => bar(s[n], i.len, 8, h - 12, st.sel.has(i.id) ? col("--accent") : stMedia(i)?.gone ? col("--danger") : col("--fg"), st.sel.has(i.id) ? 1 : stMedia(i)?.gone ? .9 : n % 2 ? .3 : .42));
  for (const l of st.doc.layers) { const snd = isSound(l); bar(l.at, l.len, snd ? h - 3 : 4, 2, st.sel.has(l.id) ? col("--accent") : col("--fg"), st.sel.has(l.id) ? 1 : .55); }
  for (const m of st.doc.marks || []) { g.globalAlpha = 1; g.fillStyle = col("--accent"); g.fillRect(m.at * k - 1, 0, 3, 4); }
  tmMapSee();
}
function tmMapSee() {
  if (!st.doc) return;
  const k = tmMap.clientWidth / tmMapEnd(), a = Math.max(0, (tlBox.scrollLeft - TL.pad) / st.pps), b = Math.min(tmMapEnd(), (tlBox.scrollLeft + tlBox.clientWidth - TL.pad) / st.pps);
  tmMapWin.style.left = a * k + "px"; tmMapWin.style.width = Math.max(8, (b - a) * k) + "px";
  tmMap.style.setProperty("--at", st.t * k + "px");
}
let tmMapFrame = 0;
const tmMapSoon = () => { cancelAnimationFrame(tmMapFrame); tmMapFrame = requestAnimationFrame(tmMapDraw); };
TM.draw.push(tmMapSoon);
let tmMapSel = "";
TM.tick.push(() => { const s = [...st.sel].join(); if (s !== tmMapSel) { tmMapSel = s; tmMapSoon(); } else tmMapSee(); });
$("st-tl").addEventListener("scroll", tmMapSee, { passive: true });
new ResizeObserver(tmMapSoon).observe(tmMap);
tmMap.addEventListener("pointerdown", (e) => {
  if (e.button !== 0 || !st.doc) return;
  const r = tmMap.getBoundingClientRect(), k = r.width / tmMapEnd(), x0 = tlBox.scrollLeft, on = e.target === tmMapWin;
  // Beside the window: it jumps there first.
  if (!on) tlBox.scrollLeft = tlX((e.clientX - r.left) / k) - tlBox.clientWidth / 2;
  const from = on ? x0 : tlBox.scrollLeft;
  tmMap.setPointerCapture(e.pointerId); tmMap.classList.add("on");
  tmMap.onpointermove = (v) => { tlBox.scrollLeft = from + (v.clientX - e.clientX) / k * st.pps; };
  tmMap.onpointerup = tmMap.onpointercancel = () => { tmMap.onpointermove = tmMap.onpointerup = null; tmMap.classList.remove("on"); };
  e.preventDefault();
});
tmMap.addEventListener("wheel", (e) => { e.preventDefault(); tlBox.scrollLeft += e.deltaY || e.deltaX; }, { passive: false });
// The middle button takes hold of the timeline itself.
TM.down.push((e) => {
  if (e.button !== 1) return false;
  const x = tlBox.scrollLeft, y = tlBox.scrollTop;
  document.body.classList.add("tm-dragging");
  const move = (v) => { tlBox.scrollLeft = x - v.clientX + e.clientX; tlBox.scrollTop = y - v.clientY + e.clientY; }, up = () => { removeEventListener("pointermove", move, true); removeEventListener("pointerup", up, true); removeEventListener("pointercancel", up, true); document.body.classList.remove("tm-dragging"); };
  addEventListener("pointermove", move, true); addEventListener("pointerup", up, true); addEventListener("pointercancel", up, true);
  return true;
});
$("st-tl").addEventListener("mousedown", (e) => { if (e.button === 1) e.preventDefault(); });   // no scroll cross
// 0: everything in view, and once more: back to how close you were.
let tmWas = 0;
function tmFitToggle() {
  if (Math.abs(st.pps - fitPps()) > 1e-6 || !tmWas) { tmWas = st.pps; return tlFit(); }
  const f = tmWas / st.pps; tmWas = 0; tlZoom(f);
}
TM.keys["0"] = tmFitToggle;
TM.menu.push((c) => (c.i || c.cut ? [] : [{ g: 65, label: T("Everything in view"), key: "0", click: tmFitToggle }]));
TM.list.push([K("Everything in view / back"), "0"]);

// ---------- 19k: off without deleting ----------
// Off without deleting. A text, photo or sound stays in its place (`off`); a clip steps aside
// (`doc.aside`), the video closes up, and a small button on that spot brings it back.
TM.keep.push("aside");
const tmAside = () => st.doc?.aside || [];
let tmLast = null;
function tmOff(ids = [...st.sel]) {
  const v = ids.map(findItem).filter(Boolean);
  if (!v.length) return tmLast && tmAside().some((a) => a.i.id === tmLast) ? tmOn(tmLast) : false;
  const main = v.filter((i) => inMain(i.id)), rest = v.filter((i) => !inMain(i.id)), all = rest.length && rest.every((l) => l.off);
  if (main.length === st.doc.items.length) return moSay(T("The last clip can't be switched off."));
  const s = starts(), t = main.length ? s[st.doc.items.indexOf(main[0])] : st.t;
  stEdit(() => {
    for (const l of rest) if (all) delete l.off; else l.off = 1;
    for (const i of main) {
      const k = st.doc.items.indexOf(i), at = starts()[k];
      const on = st.doc.layers.filter((l) => !tmMusic(l) && !rest.includes(l) && l.at >= at && l.at + l.len <= at + i.len);
      st.doc.layers = st.doc.layers.filter((l) => !on.includes(l));
      // What only starts on it stays; back on, it goes to where it was.
      const stay = st.doc.layers.filter((l) => l.at >= at && l.at < at + i.len && !tmMusic(l)).map((l) => [l.id, l.at, at]);
      // `next`: the clip it stood before. When that one steps aside too, this one points past it.
      st.doc.aside = [...tmAside().map((a) => (a.next === i.id ? { ...a, next: st.doc.items[k + 1]?.id || null } : a)), { i, next: st.doc.items[k + 1]?.id || null, on: on.map((l) => ({ ...l, at: l.at - at })), stay }];
      st.doc.items.splice(k, 1);
      tmLast = i.id;
    }
    st.sel.clear(); for (const l of rest) st.sel.add(l.id);
    st.t = t;
  }, { ripple: !!main.length });
  if (main.length) moSay(TP(main.length, "Clip off. Press D to bring it back.", "{n} clips are off."));
}
function tmOn(id) {
  const a = tmAside().find((x) => x.i.id === id);
  if (!a) return false;
  if (!st.doc.media[a.i.m]) return moSay(T("The file of this clip isn't in this project any more."));
  const old = (a.stay || []).filter(([q, was, from]) => findItem(q)?.at === was && from === starts()[Math.max(0, st.doc.items.findIndex((i) => i.id === a.next))]);
  stEdit(() => {
    const n = st.doc.items.findIndex((i) => i.id === a.next), k = n < 0 ? st.doc.items.length : n;
    // What stood before the same clip and comes after this one, now stands behind it.
    st.doc.items.splice(k, 0, a.i);
    const at = starts()[k];
    st.doc.aside = tmAside().filter((x) => x !== a).map((x, q, all) => (x.next === a.next && all.indexOf(x) < tmAside().indexOf(a) ? { ...x, next: a.i.id } : x));
    tmPut = a.on.map((l) => ({ ...l, at: at + l.at }));
  }, { ripple: true, key: "on" + id });
  stEdit(() => { st.doc.layers.push(...tmPut); for (const [q, was] of old) if (findItem(q)) findItem(q).at = was; st.sel.clear(); st.sel.add(id); }, { key: "on" + id });
  lastKey = ""; stSeek(tmStart(findItem(id))); tlShow(st.t);
}
let tmPut = [];
const tmOffs = mk("div");
tmOffs.id = "tm-offs"; $("st-tl-in").append(tmOffs);
tmOffs.onpointerdown = (e) => { if (!e.button) e.stopPropagation(); };   // else the timeline takes the click
const TM_EYE = '<svg class="ico" viewBox="0 0 24 24" aria-hidden="true"><path d="M2.5 12C5 7.8 8.3 5.8 12 5.8s7 2 9.5 6.2c-2.5 4.2-5.8 6.2-9.5 6.2S5 16.2 2.5 12Z"/><circle cx="12" cy="12" r="2.8" fill="currentColor"/><path d="M4.5 3.5l15 17"/></svg>';
function tmAsideDraw() {
  const s = starts(), by = new Map();
  for (const a of tmAside()) { const n = st.doc.items.findIndex((i) => i.id === a.next), k = n < 0 ? st.doc.items.length : n; by.set(k, [...(by.get(k) || []), a]); }
  tmOffs.replaceChildren(...[...by].map(([k, v]) => {
    const b = mk("button", "tm-off"), name = TP(v.length, "{n} off", "{n} off", {});
    b.innerHTML = `<b>${TM_EYE}${v.length > 1 ? v.length : ""}</b>`;
    const t = st.doc.items[k]?.trans; if (t) b.style.translate = Math.max(24, t.len * st.pps) / 2 + 2 + "px 0";   // next to the block of a transition
    b.style.left = tlX(s[k]) + "px"; b.style.top = tlTop("main") + "px"; b.title = [name, ...v.map((a) => tlLabel(a.i))].join("\n"); b.setAttribute("aria-label", b.title.replace("\n", ": "));
    b.onclick = (e) => { e.stopPropagation(); const r = b.getBoundingClientRect(); const m = tmMenu(r.left, r.top, v.flatMap((a) => [{ label: TF("Switch on: {name}", { name: tlLabel(a.i) }), sub: secsText(a.i.len), click: () => tmOn(a.i.id) }]).concat(null, { label: TP(v.length, "Throw it away for good", "Throw them away for good"), danger: true, click: () => stEdit(() => { st.doc.aside = tmAside().filter((x) => !v.includes(x)); }) })); tmPlace(m, r.left, r.top - m.offsetHeight - 4); };
    return b;
  }));
  for (const [id, e] of tlEls) e.classList.toggle("tm-isoff", !!findItem(id)?.off);
}
TM.draw.push(tmAsideDraw);
TM.tidy.push(() => {
  if (!st.doc.aside) return;
  // Back on the timeline through Undo or an older version: then it isn't aside any more.
  const ids = new Set(st.doc.items.map((i) => i.id));
  st.doc.aside = st.doc.aside.filter((a) => !ids.has(a.i.id));
  if (!st.doc.aside.length) delete st.doc.aside;
});
TM.keys.d = (e) => { if (!e.repeat) return tmOff(); };
TM.out.push([10, (d) => { d.layers = d.layers.filter((l) => !l.off); delete d.aside; }]);
TM.menu.push((c) => (c.i ? [{ g: 43, label: c.i.off ? T("Switch on") : T("Switch off, but keep it"), key: "D", click: () => tmOff() }] : []));
TM.list.push([K("Switch off / on"), "D"]);

// ---------- 19l: checking the video ----------
// Before exporting: what may be wrong? A click goes to the spot. A tool can add its own check to TM_CHECKS:
// (add) => add(frame, id, text, true when it is surely wrong).
const TM_CHECKS = [(add) => {
  const s = starts(), items = st.doc.items, end = mainLen(), spans = [];
  items.forEach((i, k) => {
    const m = stMedia(i), name = tlLabel(i);
    if (m?.gone) return add(s[k], i.id, TF("The file of {name} is gone. It will be missing from the video.", { name }), true);
    if (i.len < 30) add(s[k], i.id, TF("{name} is on screen for only {time}. Forgotten piece?", { name, time: secsText(i.len) }));
    if (i.len > 90 * FPS) add(s[k], i.id, TF("{name} lasts {time}. Can it be shorter?", { name, time: stTime(i.len) }));
    if (m?.kind === "video") {
      if (m.tracks?.length && val(i, "vol") < .05) add(s[k], i.id, TF("{name} has no sound: the volume is at 0.", { name }));
      const a = val(i, "in"), b = srcTime(i, i.len), twin = spans.find((x) => x.m === i.m && Math.min(x.b, b) - Math.max(x.a, a) > 1);
      if (twin) add(s[k], i.id, TF("The same piece of {name} is in the video twice.", { name }));
      spans.push({ m: i.m, a, b });
    }
  });
  const pics = st.doc.layers.filter((l) => !l.off && !isSound(l)), late = [...st.doc.layers].filter((l) => !l.off && l.at + l.len > end + 6).sort((a, b) => b.at + b.len - a.at - a.len)[0];
  if (late && items.length) add(end, late.id, TF("The last {time} are black: {name} goes on after the last clip.", { time: secsText(late.at + late.len - end), name: tlLabel(late) }), true);
  for (const l of pics) {
    if (stMedia(l)?.gone) { add(l.at, l.id, TF("The file of {name} is gone. It will be missing from the video.", { name: tlLabel(l) }), true); continue; }
    if (l.m) continue;
    const words = (l.text || "").trim().split(/\s+/).filter(Boolean).length, r = drawText(l);
    if (!words) add(l.at, l.id, T("There is an empty text here."));
    else if (l.len < 30 + words * 15) add(l.at, l.id, TF("The text “{name}” is gone before you have read it.", { name: tlLabel(l) }));
    if (words && (r.x < -4 || r.y < -4 || r.x + r.w > st.doc.w + 4 || r.y + r.h > st.doc.h + 4)) add(l.at, l.id, TF("The text “{name}” sticks out of the picture.", { name: tlLabel(l) }), true);
  }
  const off = (st.doc.aside || []).length;
  if (off) add(null, null, TP(off, "{n} clip is off and won't be in the video.", "{n} clips are off and won't be in the video."));
}];
function tmChecks() {
  const v = [];
  for (const f of TM_CHECKS) f((t, id, text, bad) => v.push({ t, id, text, bad: !!bad }));
  return v.sort((a, b) => b.bad - a.bad || (a.t ?? 1e12) - (b.t ?? 1e12));
}
const tmJump = (c) => { if (c.t == null) return; select(c.id && findItem(c.id) ? c.id : null); stSeek(Math.min(c.t + 5, total() - 1)); tlShow(st.t); };
TM.ask.push(() => {
  $("tm-check")?.remove();
  const v = tmChecks(), box = mk("div", "", ""), list = mk("div", "tm-list");
  box.id = "tm-check";
  if (!v.length) { box.append(mk("p", "tm-good", T("Checked: nothing strange found."))); return $("tm-ask").append(box); }
  list.append(...v.map((c) => { const b = mk("button", "tm-found" + (c.bad ? " bad" : "")); b.append(mk("b", "", c.t == null ? "" : stTime(c.t)), mk("span", "", c.text)); b.disabled = c.t == null; b.title = c.t == null ? "" : T("Go there"); b.onclick = () => { exHide(); tmJump(c); }; return b; }));
  box.append(mk("p", "tm-warn", TP(v.length, "{n} thing to look at. Click it to go there.", "{n} things to look at. Click one to go there.")), list);
  $("tm-ask").append(box);
});
TM.menu.push((c) => (c.i || c.cut ? [] : [{ g: 71, label: T("Check the video"), off: !total(), click: () => {
  const v = tmChecks(), r = tlBox.getBoundingClientRect();
  if (!v.length) return moSay(T("Checked: nothing strange found."));
  tmMenu(r.left + 20, r.top - 40, v.map((x) => ({ label: x.text, sub: x.t == null ? "" : stTime(x.t), off: x.t == null, click: () => tmJump(x) })), T("Look at these")).classList.add("tm-wide");
} }]));
