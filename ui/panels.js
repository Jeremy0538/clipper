// The editor's panels (0.10): the tabs on the left, the settings of what is selected on the
// right, the box around it in the picture, and Help.
const TABS = [["clips", K("Clips")], ["text", K("Text")], ["photos", K("Photos")], ["sound", K("Sound")], ["trans", K("Transitions")], ["camera", K("Camera")], ["help", K("Help")]];
const TAB_ICON = { clips: "clips", text: "text", photos: "photo", sound: "sound", trans: "trans", camera: "camera", help: "help" };
const COLORS = ["#ffffff", "#000000", "#ffd43b", "#ff922b", "#ff4d4f", "#f06595", "#b16cea", "#4dabf7", "#38d9a9", "#94d82d"];
const PRESETS = [
  [K("Title"), { font: "Anton", size: .16, color: "#ffffff", line: "#000000", y: .5 }], [K("Subtitle"), { font: "Poppins", size: .06, color: "#ffffff", box: "#000000", y: .86 }],
  [K("Funny"), { font: "Bangers", size: .13, color: "#ffd43b", line: "#000000", y: .25 }], [K("Meme"), { font: "Luckiest Guy", size: .12, color: "#ffffff", line: "#000000", y: .85 }],
  [K("Tidy"), { font: "Archivo Black", size: .1, color: "#000000", box: "#ffffff", y: .5 }], [K("Marker"), { font: "Permanent Marker", size: .11, color: "#ff4d4f", y: .3 }],
  [K("Gaming"), { font: "Press Start 2P", size: .06, color: "#94d82d", line: "#000000", y: .2 }], [K("Tall"), { font: "Bebas Neue", size: .15, color: "#ffffff", y: .5 }],
];
TABS.splice(5, 0, ["effects", K("Effects")]); TAB_ICON.effects = "wand";   // look.js

// ---------- left ----------
$("st-tabs").append(...TABS.map(([k, name]) => { const b = mk("button", ""); b.type = "button"; b.dataset.tab = k; b.innerHTML = ico(TAB_ICON[k]) + "<span></span>"; b.onclick = () => { if (laShared() && (st.sel.size || st.cut)) select(null); stTab(k); }; b.lastChild.textContent = T(name); return b; }));
function stTab(k, same) {
  const old = TABS.findIndex((t) => t[0] === st.tab), now = TABS.findIndex((t) => t[0] === k), panel = $("st-panel");
  if (k !== st.tab && st.tab === "camera") camClose();
  st.tab = k;
  for (const b of $("st-tabs").children) { const on = b.dataset.tab === k; b.classList.toggle("on", on); b.setAttribute("aria-pressed", String(on)); b.lastChild.textContent = T(TABS.find((t) => t[0] === b.dataset.tab)[1]); b.title = b.lastChild.textContent; }
  panel.replaceChildren(...PANELS[k]());
  panel.scrollTop = 0;
  if (!same && old !== now) slideIn(panel, now > old ? 1 : -1);
  auFresh();
}
const hint = (t) => mk("p", "hint", t);
function panelMarks() {
  const used = new Set(st.doc.items.map((i) => clipKey(stMedia(i))));
  for (const e of $("st-panel").querySelectorAll(".st-clip")) e.classList.toggle("used", used.has(e.dataset.clip));
}
const PANELS = {
  clips() {
    const used = new Set(st.doc.items.map((i) => clipKey(stMedia(i))));
    return ownPanel((c) => {
      const key = clipKey(c), e = mk("div", "st-clip" + (used.has(key) ? " used" : "")), t = moThumb(c, false), add = mk("button", "st-add");
      e.dataset.clip = key; e.tabIndex = 0; e.setAttribute("role", "button");
      add.innerHTML = ico("plus"); add.setAttribute("aria-label", T("Put on the timeline")); add.tabIndex = -1;
      t.append(add, mk("span", "st-in", T("In the video")));
      e.append(t, mk("b", "", c.game), mk("small", "", `${c.who || c.folder} · ${DAY(new Date(c.made * 1000), { day: "numeric", month: "short" })}`));
      e.onpointerdown = (ev) => dragIn(ev, t, () => addClip(c), (f) => addClip(c, f));
      e.onkeydown = (ev) => { if (ev.key === "Enter") addClip(c); };
      return e;
    });
  },
  text() {
    const grid = mk("div", "st-grid");
    grid.append(...PRESETS.map(([name, p]) => {
      const b = mk("button", "st-preset"), s = mk("span", "", T(name));
      s.style.cssText = `font-family:"${p.font}";${p.font === "Press Start 2P" ? "font-size:11px;" : ""}color:${p.color};${p.box ? `background:${p.box};` : ""}${p.line ? `-webkit-text-stroke:4px ${p.line};paint-order:stroke fill;` : ""}`;
      b.append(s);
      const make = (f, lane) => { const l = addLayer({ text: T(name), align: "center", x: .5, len: 3 * FPS, fin: 10, fout: 10, line: "", box: "", ...p }, f, lane); setTimeout(() => { const a = $("st-inspect").querySelector("textarea"); if (only() === l) { a?.focus({ preventScroll: true }); a?.select(); } }, 30); };
      b.onpointerdown = (e) => dragIn(e, b, () => make(st.t), (f, m, lane) => make(f, lane));
      b.onkeydown = (e) => { if (e.key === "Enter") make(st.t); };
      return b;
    }));
    return [grid];
  },
  photos: () => [...filesPanel(false), ...(PANELS.effects ? [] : hidePanel())],
  sound: () => filesPanel(true),
  trans: () => { const l = moveSel(); layFor = l?.id || ""; return l ? [moveBlock(l)] : fxPanel(); },
  camera: () => camPanel(),
  effects: () => { lookFor = lookKind(); return lookPanel(); },
  help: () => helpPanel(),
};
function filesPanel(sound) {
  const add = mk("button", sound ? "primary wide" : "wide st-import", sound ? T("Add sound") : T("Add photos or videos")), grid = mk("div", sound ? "st-list" : "st-grid");
  add.onclick = () => importFiles(sound);
  for (const [k, m] of Object.entries(st.doc.media)) {
    if (!m.added || (m.kind === "audio") !== sound) continue;
    const e = mk("div", sound ? "st-sound" : "st-clip"), t = mk("div", "thumb");
    e.tabIndex = 0; e.setAttribute("role", "button");
    if (sound) e.innerHTML = ico("sound");
    else { if (m.kind === "image") { const i = mk("img"); i.src = convertFileSrc(m.path); i.alt = ""; i.draggable = false; t.append(i); } else { const v = mk("i", "st-still"), s = artOf(m, "strip"); if (s) v.style.cssText = `background-image:url("${convertFileSrc(s[0])}");background-size:${s[1] * 100}% 100%`; t.append(v); } e.append(t); }
    e.append(mk("b", "", m.name));
    e.onpointerdown = (ev) => dragIn(ev, sound ? e : t, () => mediaLayer(k, st.t), (f, main, lane) => (main && !sound ? addMain(k, f) : mediaLayer(k, f, sound ? undefined : lane)));
    e.onkeydown = (ev) => { if (ev.key === "Enter") mediaLayer(k, st.t); };
    grid.append(e);
  }
  grid.classList.toggle("few", grid.childElementCount < 5);   // room enough: bigger
  const v = [add, grid];
  return sound ? auPanel(v) : v;
}

// ---------- right ----------
const NEW_ROWS = ".st-row, .st-zoomed, .fx-looks", panelRow = (e) => e.className + (e.querySelector("span")?.firstChild?.textContent || "");
// Every group folds open and closed, and stays that way for the next clip. The first three are open.
const foldKept = () => { try { return JSON.parse(localStorage.getItem("st-folds")) || {}; } catch { return {}; } };
function foldPut(b, open, slide) {
  b.classList.toggle("shut", !open); b.firstChild.setAttribute("aria-expanded", String(open));
  if (slide && open && motionOk()) for (const e of [...b.children].slice(1)) e.animate([{ height: 0, opacity: 0, overflow: "clip" }, { height: e.offsetHeight + "px", opacity: 1, overflow: "clip" }], { duration: 200, easing: EASE });
}
function foldable(b, n) {
  const h = b.firstChild, name = h.textContent;
  b.classList.add("st-fold"); h.tabIndex = 0; h.setAttribute("role", "button");
  foldPut(b, !!b.querySelector(".st-zoomed.on") || (foldKept()[name] ?? n < 3));
  h.onclick = () => { const open = b.classList.contains("shut"); foldPut(b, open, true); localStorage.setItem("st-folds", JSON.stringify({ ...foldKept(), [name]: open })); };
  h.onkeydown = (e) => { if (e.key === "Enter" && e.target === h) { e.preventDefault(); h.click(); } };
}
let shown = "";
function inspect() {
  if (!st.doc) return;
  const i = only(), box = $("st-inspect"), key = st.cut ? "cut" + st.cut : i ? i.id : "n" + st.sel.size;
  // While a slider is held or a text is typed, its own controls stay.
  if (box.contains(document.activeElement) && box.contains(document.activeElement) && key === shown && /^(range|textarea)$/.test(document.activeElement.type)) return box.dispatchEvent(new Event("st-sync"));
  const had = key === shown && new Set([...box.querySelectorAll(NEW_ROWS)].map(panelRow)), top = key === shown ? box.scrollTop : 0;
  box.replaceChildren(...(st.cut ? cutPanel() : i ? itemPanel(i) : st.sel.size ? manyPanel() : [wholeVideo(), hint(T("Click a clip or a text on the timeline to change it.")), keysList()]));
  if (i) [...box.children].filter((b) => b.matches(".st-block") && b.firstChild?.tagName === "H3").forEach(foldable);
  // What a choice added unrolls.
  if (had && motionOk()) for (const e of box.querySelectorAll(NEW_ROWS)) if (!had.has(panelRow(e)) && e.offsetHeight) e.animate([{ height: 0, opacity: 0, overflow: "clip" }, { height: e.offsetHeight + "px", opacity: 1, overflow: "clip" }], { duration: 200, easing: EASE });
  box.scrollTop = top;
  document.body.classList.toggle("st-has-sel", !!(st.cut || st.sel.size));
  if (key !== shown) for (const [n, e] of [...box.children].entries()) if (motionOk()) e.animate([{ opacity: 0, transform: "translateX(12px)" }, { opacity: 1, transform: "none" }], { duration: 200, delay: Math.min(n, 6) * 18, easing: EASE, fill: "backwards" });
  if (key !== shown && st.tab === "trans" && layFor !== (moveSel()?.id || "")) stTab("trans", true);
  if (key !== shown && st.tab === "effects" && lookFor !== lookKind()) stTab("effects", true);
  shown = key;
}
let layFor = "", lookFor = "";   // what those tabs were made for
const lookKind = () => { const i = st.doc && lookOn()[0]; return i && !i.m ? "text" : ""; };
// `late`: the change is made on letting go, once (with what lies on the clip moving along).
function slider(label, { min, max, step = 1, get, set, fmt, key, tick, late }) {
  const row = mk("label", "st-row"), head = mk("span", "", label), out = mk("output"), r = mk("input");
  r.type = "range"; Object.assign(r, { min, max, step, value: get() });
  const show = () => { out.textContent = fmt(+r.value); };
  // With the arrow keys a step is smaller than the pull of the middle: only the mouse sticks there.
  let keys = false;
  r.onkeydown = () => { keys = true; }; r.onpointerdown = () => { keys = false; };
  r.oninput = () => { let v = +r.value; if (tick != null && !keys && Math.abs(v - tick) < (max - min) * .02) r.value = v = tick; show(); if (!late) stEdit(() => set(v), { key, anim: false }); };
  if (late) r.onchange = () => stEdit(() => set(+r.value), { ...late, key });
  onSync(r, () => { if (late || document.activeElement !== r) { r.value = get(); show(); } });
  show();
  head.append(out); row.append(head, r);
  return row;
}
const SPEEDS = [[.25, "¼×"], [.5, "½×"], [1, K("Normal")], [1.5, ""], [2, "2×"], [4, "4×"]];
// The clip keeps the same piece of the file, so its zooms and slow moments go along.
function speedSet(i, s) {
  const k = val(i, "speed") / s;
  for (const z of [...(i.zooms || []), ...(i.slow || [])]) { z.at = Math.round(z.at * k); z.len = Math.round(z.len * k); }
  i.speed = s; i.len = clamp(Math.round(i.len * k), 6, room(i));
}
function speedBlock(i, main) {
  const now = () => findItem(i.id) || i, times = (s) => `${s.toLocaleString(LOC())}×`, snap = (x) => Math.round(2 ** x * 20) / 20;   // the middle of the slider is the normal speed
  const c = chips("", SPEEDS.map(([s, t]) => [s, t ? T(t) : times(s)]), val(i, "speed"), (s) => stEdit(() => speedSet(now(), s), { ripple: main }));
  onSync(c, () => c.querySelectorAll("button").forEach((b, n) => { const on = SPEEDS[n][0] === val(now(), "speed"); b.classList.toggle("on", on); b.setAttribute("aria-pressed", String(on)); }));
  return block(T("Speed"), slider(T("How fast"), { min: -2, max: 2, step: .01, get: () => Math.log2(val(now(), "speed")), set: (x) => speedSet(now(), snap(x)), fmt: (x) => times(snap(x)), key: "speed" + i.id, tick: 0, late: { ripple: main } }), c);
}
// Until `e` is no longer in the panel; without that, old sliders keep listening for ever.
function onSync(e, f) {
  const box = $("st-inspect"), on = () => (e.isConnected ? f() : box.removeEventListener("st-sync", on));
  box.addEventListener("st-sync", on);
}
const pctText = (v) => Math.round(v) + "%";
function chips(label, opts, now, pick) {
  const row = mk("div", "st-row"), c = mk("div", "st-chips");
  if (label) row.append(mk("span", "", label));
  c.append(...opts.map(([v, text]) => { const b = mk("button", "small" + (v === now ? " on" : ""), text); b.setAttribute("aria-pressed", String(v === now)); b.onclick = () => pick(v); return b; }));
  row.append(c);
  return row;
}
const block = (title, ...kids) => { const b = mk("div", "st-block"); if (title) b.append(mk("h3", "", title)); b.append(...kids.filter(Boolean)); return b; };
const btn = (text, click, cls = "") => { const b = mk("button", cls, text); b.onclick = click; return b; };
const live = (i) => (v, k) => { i[k] = v; };
function volumeBlock(i) {
  const m = stMedia(i);
  if (!m?.tracks?.length || i.still) return null;
  const v = [slider(T("Volume"), { min: 0, max: 300, get: () => val(i, "vol") * 100, set: (x) => { i.vol = x / 100; }, fmt: pctText, key: "vol" + i.id, tick: 100 })];
  if (m.tracks.length > 1 && /^mix$/i.test(m.tracks[0])) {
    if (!i.tv) v.push(btn(T("Volume per sound"), () => { stEdit(() => { i.tv = Object.fromEntries(m.tracks.slice(1).map((_, k) => [k + 1, 1])); }); }, "small"));
    else {
      for (const k of Object.keys(i.tv)) v.push(slider(trackName(m.tracks[k]), { min: 0, max: 300, get: () => i.tv[k] * 100, set: (x) => { i.tv[k] = x / 100; }, fmt: pctText, key: "tv" + k + i.id, tick: 100 }));
      v.push(btn(T("Back to one volume"), () => stEdit(() => { delete i.tv; }), "small"));
    }
  }
  return block(T("Sound"), ...v, ...auExtra([i]));
}
const fadeBlock = (i) => block(T("Fade"), ...[["fin", T("In")], ["fout", T("Out")]].map(([k, name]) => slider(name, { min: 0, max: Math.min(180, i.len), step: 5, get: () => val(i, k), set: (x) => { i[k] = x; }, fmt: (x) => (x ? secsText(x) : T("Off")), key: k + i.id })));
let moreOpen = false;   // it stays open for the next clip, and when the panel is drawn again
function moreBlock(i) {
  const d = mk("details", "st-more"), s = mk("summary", "", T("More: size, place, crop")), crop = (n, name) => slider(name, { min: 0, max: 45, get: () => val(i, "crop")[n] * 100, set: (x) => { i.crop = [...val(i, "crop")]; i.crop[n] = x / 100; }, fmt: pctText, key: "crop" + n + i.id });
  d.append(s, slider(T("Size"), { min: 5, max: 400, get: () => val(i, "s") * 100, set: (x) => { i.s = x / 100; }, fmt: pctText, key: "s" + i.id, tick: 100 }), slider(T("Turn"), { min: -180, max: 180, get: () => val(i, "rot"), set: (x) => { i.rot = x; }, fmt: (x) => x + "°", key: "rot" + i.id, tick: 0 }),
    crop(0, T("Crop left")), crop(2, T("Crop right")), crop(1, T("Crop top")), crop(3, T("Crop bottom")),
    btn(T("Reset"), () => stEdit(() => { for (const k of ["x", "y", "s", "rot", "crop"]) delete i[k]; if (!inMain(i.id)) i.s = .4; }), "small"));
  d.open = moreOpen; d.ontoggle = () => { if (d.isConnected) moreOpen = d.open; };
  return d;
}
function zoomBlock(i) {
  const v = [];
  (i.zooms || []).forEach((z, k) => {
    const on = st.zoom === k, c = mk("div", "st-zoomed" + (on ? " on" : ""));
    if (!on) { c.append(btn(TF("Zoom at {time}", { time: stTime(z.at) }), () => { st.zoom = k; stSeek(starts()[st.doc.items.indexOf(i)] + z.at + Math.floor(z.len / 2)); tlMarks(); inspect(); }, "wide")); v.push(c); return; }
    c.append(hint(T("Click in the video what to look at. Drag to move it, scroll to go closer.")),
      chips(T("Effect"), Object.entries(ZOOM_WAYS).map(([w, name]) => [w, T(name)]), zoomWay(z), (w) => zoomTo(i.id, k, w)),
      slider(T("How close"), { min: 110, max: 500, step: 5, get: () => (z.way === "slow" ? z.to : z).s * 100, set: (x) => { const q = cur(i, k); (q.way === "slow" ? q.to : q).s = x / 100; }, fmt: (x) => (x / 100).toLocaleString(LOC(), { maximumFractionDigits: 1 }) + "×", key: "zs" + i.id + k }),
      slider(T("How long"), { min: 12, max: Math.max(12, i.len - z.at), get: () => z.len, set: (x) => { cur(i, k).len = x; }, fmt: secsText, key: "zl" + i.id + k }),
      slider(T("Zoom in and out time"), { min: 1, max: 60, get: () => z.ease, set: (x) => { cur(i, k).ease = x; }, fmt: (x) => (x < 4 ? T("At once") : secsText(x)), key: "ze" + i.id + k }),
      ...tmPanel("zoom", i, k),
      btn(T("Remove this zoom"), () => { st.zoom = null; stEdit(() => { i.zooms.splice(k, 1); if (!i.zooms.length) delete i.zooms; }); }, "danger wide"));
    v.push(c);
  });
  const add = btn(T("Zoom in here"), () => {
    const n = clamp(Math.round(st.t) - starts()[st.doc.items.indexOf(i)], 0, i.len - 1), zs = i.zooms || [];
    const room = Math.min(i.len, ...zs.filter((z) => z.at > n).map((z) => z.at)) - n;
    if (zs.some((z) => n >= z.at && n < z.at + z.len) || room < 12) return moSay(T("No room for a zoom here."));
    stEdit(() => { i.zooms = [...zs, { at: n, len: Math.min(150, room), s: 2, x: .5, y: .5, ease: 20 }].sort((a, b) => a.at - b.at); st.zoom = i.zooms.findIndex((z) => z.at === n); });
    stSeek(st.t + Math.min(30, room / 2));
  }, "wide");
  add.innerHTML = ico("zoom"); add.append(T("Zoom in here"));
  return block(T("Zoom"), ...v, add);
}
const cur = (i, k) => i.zooms[k];
// How a zoom goes. The first three are only its time; `bounce` goes a little too far and back (player.js and
// render.rs), and `way` is a zoom that moves (`to`) without going anywhere else.
const ZOOM_WAYS = { smooth: K("Smooth"), fast: K("Fast"), once: K("At once"), bounce: K("Bounce"), slow: K("Slowly closer"), back: K("Slowly back") };
const zoomWay = (z) => z.way || (z.bounce ? "bounce" : z.ease < 4 ? "once" : z.ease <= 10 ? "fast" : "smooth");
function zoomTo(id, k, w) {
  stEdit(() => {
    const z = findItem(id).zooms[k], s = z.way === "slow" ? z.to.s : z.s;
    if (z.way || w === "slow" || w === "back") delete z.to;
    delete z.way; delete z.bounce; z.s = s; z.ease = { fast: 8, once: 1, bounce: 18, back: 8 }[w] || 20;
    if (w === "bounce") z.bounce = true;
    if (w === "slow") { z.way = w; z.to = { x: z.x, y: z.y, s }; z.s = 1.1; }
    if (w === "back") { z.way = w; z.to = { x: z.x, y: z.y, s: 1.1 }; }
  });
  const i = findItem(id), z = i.zooms[k], at = tmStart(i) + z.at;
  inspect(); stSeek(Math.max(0, at - 20)); st.stopAt = at + z.len + 15; stPlay();
}
/** The part of a zoom you are setting now: how it is, or where it ends. */
const zoomPart = (z) => (z.way === "slow" || z.to && !z.way && tmEnd ? z.to : z);
function zoomEdit(id, k, f, opts) {
  stEdit(() => { const z = findItem(id).zooms[k], q = zoomPart(z); f(q); if (z.way) { z.x = z.to.x = q.x; z.y = z.to.y = q.y; } }, opts);
}
// Nothing selected: how long the video is and how many clips are in it.
function wholeVideo() {
  const head = mk("div", "st-title"), n = st.doc.items.length;
  head.append(mk("h2", "", T("Your whole video")), mk("small", "", [stTime(total()), TP(n, "{n} clip", "{n} clips")].join(" · ")));
  return head;
}
// For a photo or camera the place is what you change most: right under its name.
function placeFirst(v) {
  const k = v.findIndex((b) => b.querySelector?.(".st-nine"));
  if (k > 1) v.splice(1, 0, ...v.splice(k, 1));
  return v;
}
function itemPanel(i) {
  const m = stMedia(i), main = inMain(i.id);
  if (!m) return window.hideSettings?.(i) || textPanel(i);
  const head = mk("div", "st-title");
  head.append(mk("h2", "", tlLabel(i)), mk("small", "", [m.made ? fmtWhen(m.made) : "", secsText(i.len)].filter(Boolean).join(" · ")));
  if (m.gone) return [head, hint(T("This file is missing."))];
  const v = [head];
  v.push(...tmPanel("place", i));
  if (main) v.push(zoomBlock(i), ...tmPanel("zoomed", i));
  if (!main && m.kind === "video") v.push(placeBlock(i));
  v.push(volumeBlock(i));
  if (m.kind !== "image") v.push(speedBlock(i, main));
  v.push(...tmPanel("speed", i), main || m.kind === "audio" ? fadeBlock(i) : moveBlock(i));
  if (m.kind !== "audio") {
    // A frozen picture has no sound (volumeBlock gave null) and no speed.
    if (i.still) v.splice(v.indexOf(null), 2, stillBlock(i)); else v.push(stillBlock(i));
    const fill = rectOf({ ...i, s: 1 }, m), full = Math.max(st.doc.w / fill.w, st.doc.h / fill.h);
    if (main && full > 1.01) v.push(block(T("Picture"), chips("", [[1, T("Black bars")], [full, T("Fill the screen")]], Math.abs(val(i, "s") - full) < .01 ? full : val(i, "s") === 1 ? 1 : -1, (s) => stEdit(() => { i.s = s; i.x = i.y = .5; }))));
    if (!main) v.push(block(T("Place"), placeGrid(i), slider(T("Transparency"), { min: 0, max: 90, get: () => 100 - val(i, "op") * 100, set: (x) => { i.op = 1 - x / 100; }, fmt: pctText, key: "op" + i.id })));
    v.push(frameBlock(i), lookBlock(i));
    v.push(moreBlock(i));
    if (!m.clip || !main) v.push(btn(main ? T("Put above the clips") : T("Put between the clips"), () => swapTrack(i, main), "wide"));
  }
  return placeFirst(v.filter(Boolean));
}
// From a layer to a piece on the main track and back.
function swapTrack(i, main) {
  const at = main ? starts()[st.doc.items.indexOf(i)] : i.at, k = main ? 0 : cutNear(at);
  stEdit(() => {
    if (main) { st.doc.items = st.doc.items.filter((x) => x !== i); delete i.trans; delete i.zooms; Object.assign(i, { at, lane: 0, s: .4 }); trackPlace(i); st.doc.layers.push(i); }
    else { st.doc.layers = st.doc.layers.filter((x) => x !== i); for (const q of ["at", "lane", "s", "x", "y", "op", "sync", "lock", "fxIn", "fxOut", "fxLoop", "moveAt"]) delete i[q]; if (i.frame) frameSet(i, null); st.doc.items.splice(k, 0, i); }
    tlEls.get(i.id)?.remove(); tlEls.delete(i.id); dropRec(i.id);
  }, { ripple: true });
}
// Nine places, for who doesn't want to drag.
function placeGrid(i) {
  const g = mk("div", "st-nine");
  for (const y of [0, .5, 1]) for (const x of [0, .5, 1]) {
    const b = mk("button", "");
    b.title = T("Put it here"); b.setAttribute("aria-label", T("Put it here"));
    b.onclick = () => stEdit(() => {
      const r = i.m ? rectOf(i) : drawText(i), W = st.doc.w, H = st.doc.h, pad = H * .03 - (r.more || 0) / 2, w = r.w / 2 + pad, h = r.h / 2 + pad;
      i.x = x === .5 ? .5 : x ? 1 - w / W : w / W; i.y = y === .5 ? .5 : y ? 1 - h / H : h / H;
    });
    g.append(b);
  }
  return g;
}
function swatches(label, now, set, none) {
  const row = mk("div", "st-row"), c = mk("div", "st-colors");
  row.append(mk("span", "", label));
  if (none) { const b = mk("button", "none" + (!now ? " on" : "")); b.title = T("None"); b.setAttribute("aria-label", T("None")); b.onclick = () => set(""); c.append(b); }
  for (const k of COLORS) { const b = mk("button", now === k ? "on" : ""); b.style.background = k; b.title = k; b.setAttribute("aria-label", k); b.onclick = () => set(k); c.append(b); }
  row.append(c);
  return row;
}
// The fonts on this PC. The export uses the picture of the text, so any of them works.
let pcList = null;
function pcFonts(i) {
  const d = mk("details", "st-more"), list = mk("div", "st-fonts mine"), mine = !TEXT_FONTS.includes(i.font);
  d.append(mk("summary", "", T("Fonts of this PC")), list);
  const fill = async () => {
    if (list.childElementCount) return;
    pcList = pcList || invoke("project_fonts").catch(() => []);
    const names = (await pcList).filter((f) => !TEXT_FONTS.includes(f));
    if (list.childElementCount) return;
    list.append(...names.map((f) => { const b = mk("button", i.font === f ? "on" : "", f); b.style.fontFamily = `"${f}"`; b.setAttribute("aria-pressed", String(i.font === f)); b.onclick = () => stEdit(() => { i.font = f; }); return b; }));
    list.scrollTop = pcFonts.at || 0;
    const on = list.querySelector(".on");
    if (on && !pcFonts.at) on.scrollIntoView({ block: "nearest" });
  };
  list.addEventListener("scroll", () => { pcFonts.at = list.scrollTop; }, { passive: true });
  d.addEventListener("toggle", () => { pcFonts.open = d.open; if (d.open) fill(); });
  d.open = pcFonts.open ?? mine;
  return d;
}
function textPanel(i) {
  const a = mk("textarea"), fonts = mk("div", "st-fonts");
  a.value = i.text; a.rows = 3; a.setAttribute("aria-label", T("Text")); a.spellcheck = false;
  a.oninput = () => stEdit(() => { i.text = a.value; }, { key: "text" + i.id, anim: false });
  onSync(a, () => { if (document.activeElement !== a) a.value = i.text; });
  fonts.append(...TEXT_FONTS.map((f) => { const b = mk("button", i.font === f ? "on" : "", f); b.style.fontFamily = `"${f}"`; b.setAttribute("aria-pressed", String(i.font === f)); b.onclick = () => stEdit(() => { i.font = f; }); return b; }));
  const set = (k) => (v) => stEdit(() => { i[k] = v; });
  const own = pcFonts(i);
  return [mk("h2", "", T("Text")), a, shakePanel(i),
    block(T("Look"), slider(T("Size"), { min: 2, max: 40, step: .5, get: () => i.size * 100, set: (x) => { i.size = x / 100; }, fmt: (x) => String(Math.round(x * 2)), key: "size" + i.id }),
      swatches(T("Color"), i.color, set("color")), swatches(T("Edge"), i.line, set("line"), true), swatches(T("Background"), i.box, set("box"), true)),
    block(T("Font"), fonts, own), block(T("Place"), placeGrid(i), slider(T("Turn"), { min: -45, max: 45, get: () => val(i, "rot"), set: (x) => { i.rot = x; }, fmt: (x) => x + "°", key: "rot" + i.id, tick: 0 }),
      chips(T("Lines"), [["left", T("Left")], ["center", T("Middle")], ["right", T("Right")]], i.align, set("align"))), moveBlock(i), lookBlock(i)].filter(Boolean);
}
function manyPanel() {
  const v = [...st.sel].map(findItem).filter((i) => i && stMedia(i)?.tracks?.length);
  return [mk("h2", "", TP(st.sel.size, "{n} thing selected", "{n} things selected")),
    v.length ? block(T("Sound"), slider(T("Volume"), { min: 0, max: 300, get: () => val(v[0], "vol") * 100, set: (x) => { for (const i of v) i.vol = x / 100; }, fmt: pctText, key: "vols", tick: 100 }), ...auExtra(v)) : "",
    btn(T("Delete"), stDelete, "danger wide")].filter(Boolean);
}

// ---------- in the picture ----------
// A box around what is selected: drag to move it, the corner to make it bigger. With a zoom
// open, a click says what to look at.
const picked = () => { const i = only(); return i && !isSound(i) && !(stMedia(i)?.gone) ? i : null; };
function boxOf(i) {
  const main = inMain(i.id), at0 = main ? starts()[st.doc.items.indexOf(i)] : i.at, t = Math.floor(st.t);
  if (t < at0 || t >= at0 + i.len) return null;
  if (main && val(i, "s") === 1 && !val(i, "rot") && val(i, "x") === .5 && val(i, "y") === .5 && !val(i, "crop").some(Boolean)) return null;
  if (i.m) return rectOf(i);
  const d = drawText(i), m = d.more || 0;   // without the room for its shadow
  return { x: d.x + m / 2, y: d.y + m / 2, w: d.w - m, h: d.h - m };
}
function pickBox() {
  const b = $("st-pick"), i = picked(), z = i && st.zoom != null && i.zooms?.[st.zoom], q = i && !z && !st.playing && boxOf(i);
  b.classList.toggle("on", !!q);
  $("st-frame").classList.toggle("aim", !!z);
  if (!q) return;
  b.style.cssText = `left:${q.x * scale}px;top:${q.y * scale}px;width:${q.w * scale}px;height:${q.h * scale}px;rotate:${i.m ? val(i, "rot") : 0}deg`;
  // The grip stays in the picture, also when the clip is bigger than the video.
  const turned = i.m && val(i, "rot"), out = (end, of) => (turned ? -9 : Math.max(-9, (end - of) * scale + 5));
  $("st-size").style.right = out(q.x + q.w, st.doc.w) + "px"; $("st-size").style.bottom = out(q.y + q.h, st.doc.h) + "px";
}
$("st-frame").addEventListener("pointerdown", (e) => {
  if (e.button !== 0 || !st.doc) return;
  const r = $("st-frame").getBoundingClientRect(), px = (e.clientX - r.left) / r.width, py = (e.clientY - r.top) / r.height, i = picked(), z = i && st.zoom != null && i.zooms?.[st.zoom];
  stPause();
  if (z) {
    e.preventDefault();
    const id = i.id, k = st.zoom, now = zoomAt(i, Math.floor(st.t) - tmStart(i)) || { s: 1, x: .5, y: .5 }, q = { ...zoomPart(z) }, key = "zd" + Date.now();
    let moved = false;
    // The picture goes along with the mouse.
    const move = (v) => {
      const dx = v.clientX - e.clientX, dy = v.clientY - e.clientY;
      if (!moved) { if (Math.hypot(dx, dy) < 4) return; moved = true; tmZoomShow(findItem(id), z); }
      zoomEdit(id, k, (o) => { o.x = clamp(q.x - dx / r.width / (q.s - 1), 0, 1); o.y = clamp(q.y - dy / r.height / (q.s - 1), 0, 1); }, { key, anim: false });
      lastAt = Date.now();
    };
    const up = (v) => {
      removeEventListener("pointermove", move); removeEventListener("pointerup", up); removeEventListener("pointercancel", up);
      if (moved || v.type !== "pointerup") return;
      // A click: what is under the mouse goes to the middle.
      const to = (p, f) => { const src = f * (1 - 1 / now.s) + p / now.s; return clamp((src - .5 / q.s) / (1 - 1 / q.s), 0, 1); };
      zoomEdit(id, k, (o) => { o.x = to(px, now.x); o.y = to(py, now.y); });
      const n = findItem(id); tmZoomShow(n, n.zooms[k]);
    };
    addEventListener("pointermove", move); addEventListener("pointerup", up); addEventListener("pointercancel", up);
    return;
  }
  const corner = e.target.id === "st-size", mine = i && boxOf(i), inside = (q) => q && px * st.doc.w >= q.x && px * st.doc.w <= q.x + q.w && py * st.doc.h >= q.y && py * st.doc.h <= q.y + q.h;
  let it = corner || inside(mine) ? i : null;
  if (!it) {
    it = (st.now || []).filter((x) => !x.main && !isSound(x.i)).reverse().map((x) => x.i).find((l) => inside(boxOf(l)));
    if (!it) { const m = itemAt(Math.floor(st.t)); return select(m && !st.sel.has(m.i.id) ? m.i.id : null); }
    select(it.id);
  }
  const q = boxOf(it), b0 = { x: val(it, "x"), y: val(it, "y"), s: it.m ? val(it, "s") : it.size }, cx = b0.x * r.width, cy = b0.y * r.height, d0 = Math.hypot(e.clientX - r.left - cx, e.clientY - r.top - cy) || 1, key = "drag" + Date.now();
  if (!q) return;
  const move = (v) => {
    if (Math.abs(v.clientX - e.clientX) + Math.abs(v.clientY - e.clientY) < 3) return;
    stEdit(() => {
      if (corner) { const s = b0.s * Math.hypot(v.clientX - r.left - cx, v.clientY - r.top - cy) / d0; if (it.m) it.s = clamp(s, .05, 8); else it.size = clamp(s, .02, .6); return; }
      const near = (p, on) => { const hit = Math.abs(p - .5) < .012; $(on).classList.toggle("on", hit); return hit ? .5 : p; };
      it.x = near(clamp(b0.x + (v.clientX - e.clientX) / r.width, -.2, 1.2), "st-mid-x"); it.y = near(clamp(b0.y + (v.clientY - e.clientY) / r.height, -.2, 1.2), "st-mid-y");
    }, { key, anim: false });
    lastAt = Date.now();
  };
  const up = () => { removeEventListener("pointermove", move); removeEventListener("pointerup", up); removeEventListener("pointercancel", up); $("st-mid-x").classList.remove("on"); $("st-mid-y").classList.remove("on"); };
  addEventListener("pointermove", move); addEventListener("pointerup", up); addEventListener("pointercancel", up);
  e.preventDefault();
});
$("st-frame").addEventListener("wheel", (e) => {
  const i = st.doc && picked(), k = st.zoom, z = i && k != null && i.zooms?.[k];
  if (!z || !e.deltaY) return;
  e.preventDefault(); stPause();
  zoomEdit(i.id, k, (o) => { o.s = clamp(o.s * (e.deltaY < 0 ? 1.06 : 1 / 1.06), 1.1, 5); }, { key: "zw" + i.id + k, anim: false });
  const n = findItem(i.id); tmZoomShow(n, n.zooms[k]);
}, { passive: false });
$("st-frame").addEventListener("dblclick", () => { if (only() && !only().m) $("st-inspect").querySelector("textarea")?.focus(); });
