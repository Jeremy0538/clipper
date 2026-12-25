// The editor's panels (0.10): the tabs on the left, the settings of what is selected on the
// right, the box around it in the picture, and Help.
const TABS = [["clips", K("Clips")], ["text", K("Text")], ["photos", K("Photos")], ["sound", K("Sound")], ["trans", K("Transitions")], ["camera", K("Camera")], ["help", K("Help")]];
const TAB_ICON = { clips: "clips", text: "text", photos: "photo", sound: "sound", trans: "trans", camera: "camera", help: "help" };
const TRANS = [["fade", K("Fade over")], ["black", K("Through black")], ["white", K("White flash")], ["slide", K("Slide")], ["wipe", K("Wipe")]];
const transName = (k) => T((TRANS.find((x) => x[0] === k) || TRANS[0])[1]);
const COLORS = ["#ffffff", "#000000", "#ffd43b", "#ff922b", "#ff4d4f", "#f06595", "#b16cea", "#4dabf7", "#38d9a9", "#94d82d"];
const PRESETS = [
  [K("Title"), { font: "Anton", size: .16, color: "#ffffff", line: "#000000", y: .5 }], [K("Subtitle"), { font: "Poppins", size: .06, color: "#ffffff", box: "#000000", y: .86 }],
  [K("Funny"), { font: "Bangers", size: .13, color: "#ffd43b", line: "#000000", y: .25 }], [K("Meme"), { font: "Luckiest Guy", size: .12, color: "#ffffff", line: "#000000", y: .85 }],
  [K("Tidy"), { font: "Archivo Black", size: .1, color: "#000000", box: "#ffffff", y: .5 }], [K("Marker"), { font: "Permanent Marker", size: .11, color: "#ff4d4f", y: .3 }],
  [K("Gaming"), { font: "Press Start 2P", size: .06, color: "#94d82d", line: "#000000", y: .2 }], [K("Tall"), { font: "Bebas Neue", size: .15, color: "#ffffff", y: .5 }],
];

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
}
const hint = (t) => mk("p", "hint", t);
function panelMarks() {
  const used = new Set(st.doc.items.map((i) => stMedia(i)?.clip));
  for (const e of $("st-panel").querySelectorAll(".st-clip")) e.classList.toggle("used", used.has(e.dataset.clip));
}
const PANELS = {
  clips() {
    const all = (mo.data ? moClips() : []).filter((c) => !st.doc.month || monthOf(c) === st.doc.month).sort((a, b) => a.made - b.made);
    if (!all.length) return [hint(T("No clips yet. They come in by themselves."))];
    const grid = mk("div", "st-grid"), used = new Set(st.doc.items.map((i) => stMedia(i)?.clip));
    grid.append(...all.map((c) => {
      const e = mk("div", "st-clip" + (used.has(c.id) ? " used" : "")), t = moThumb(c, false), add = mk("button", "st-add");
      e.dataset.clip = c.id; e.tabIndex = 0; e.setAttribute("role", "button");
      add.innerHTML = ico("plus"); add.setAttribute("aria-label", T("Put on the timeline")); add.tabIndex = -1;
      t.append(add, mk("span", "st-in", T("In the video")));
      e.append(t, mk("b", "", c.game), mk("small", "", `${c.who} · ${new Date(c.made * 1000).toLocaleDateString(LOC(), { day: "numeric", month: "short" })}`));
      e.onpointerdown = (ev) => dragIn(ev, t, () => addClip(c), (f) => addClip(c, f));
      e.onkeydown = (ev) => { if (ev.key === "Enter") addClip(c); };
      return e;
    }));
    return [grid];
  },
  text() {
    const grid = mk("div", "st-grid");
    grid.append(...PRESETS.map(([name, p]) => {
      const b = mk("button", "st-preset"), s = mk("span", "", T(name));
      s.style.cssText = `font-family:"${p.font}";${p.font === "Press Start 2P" ? "font-size:11px;" : ""}color:${p.color};${p.box ? `background:${p.box};` : ""}${p.line ? `-webkit-text-stroke:4px ${p.line};paint-order:stroke fill;` : ""}`;
      b.append(s);
      const make = (f, lane) => { const l = addLayer({ text: T(name), align: "center", x: .5, len: 3 * FPS, fin: 10, fout: 10, line: "", box: "", ...p }, f, lane); setTimeout(() => { const a = $("st-inspect").querySelector("textarea"); if (only() === l) { a?.focus({ preventScroll: true }); a?.select(); } }, 30); };
      b.onpointerdown = (e) => dragIn(e, b, () => make(st.t, 0), (f, m, lane) => make(f, lane));
      b.onkeydown = (e) => { if (e.key === "Enter") make(st.t, 0); };
      return b;
    }));
    return [hint(T("Click a style. The text appears at the line, and you type on the right.")), grid];
  },
  photos: () => filesPanel(false),
  sound: () => filesPanel(true),
  trans() {
    const grid = mk("div", "st-grid");
    const one = (k, name) => { const b = mk("button", "st-tr"), pic = mk("i", "tr-pic " + (k || "none")); pic.append(mk("u"), mk("u")); b.append(pic, mk("span", "", name)); b.onclick = () => setTrans(k); return b; };
    grid.append(one("", T("None")), ...TRANS.map(([k, n]) => one(k, T(n))));
    const all = mk("button", "wide", T("Fade between all clips")); all.onclick = () => setTrans("fade", true);
    return [hint(T("Goes between the two clips nearest to the line. Or click a + between two clips first.")), grid, all];
  },
  camera: () => camPanel(),
  help: () => helpPanel(),
};
function filesPanel(sound) {
  const add = mk("button", "primary wide", sound ? T("Add sound") : T("Add photos or videos")), grid = mk("div", sound ? "st-list" : "st-grid");
  add.onclick = () => importFiles(sound);
  for (const [k, m] of Object.entries(st.doc.media)) {
    if (!m.added || (m.kind === "audio") !== sound) continue;
    const e = mk("div", sound ? "st-sound" : "st-clip"), t = mk("div", "thumb");
    e.tabIndex = 0; e.setAttribute("role", "button");
    if (sound) e.innerHTML = ico("sound");
    else { if (m.kind === "image") { const i = mk("img"); i.src = convertFileSrc(m.path); i.alt = ""; i.draggable = false; t.append(i); } else { const v = mk("i", "st-still"), s = artOf(m, "strip"); if (s) v.style.cssText = `background-image:url("${convertFileSrc(s[0])}");background-size:${s[1] * 100}% 100%`; t.append(v); } e.append(t); }
    e.append(mk("b", "", m.name));
    e.onpointerdown = (ev) => dragIn(ev, sound ? e : t, () => mediaLayer(k, st.t, 0), (f, main, lane) => (main && !sound ? addMain(k, f) : mediaLayer(k, f, sound ? 0 : lane)));
    e.onkeydown = (ev) => { if (ev.key === "Enter") mediaLayer(k, st.t, 0); };
    grid.append(e);
  }
  return [add, hint(sound ? T("Music or a sound. It goes under your clips, at the line.") : T("They lie over your clips. Drop one between two clips to make it a piece of its own.")), grid];
}

// ---------- right ----------
let shown = "";
function inspect() {
  if (!st.doc) return;
  const i = only(), box = $("st-inspect"), key = st.cut ? "cut" + st.cut : i ? i.id : "n" + st.sel.size;
  // While a slider is held or a text is typed, its own controls stay.
  if (box.contains(document.activeElement) && box.contains(document.activeElement) && key === shown && /^(range|textarea)$/.test(document.activeElement.type)) return box.dispatchEvent(new Event("st-sync"));
  const open = key === shown && box.querySelector("details")?.open, top = key === shown ? box.scrollTop : 0;
  box.replaceChildren(...(st.cut ? cutPanel() : i ? itemPanel(i) : st.sel.size ? manyPanel() : [wholeVideo(), hint(T("Click a clip or a text on the timeline to change it.")), keysList()]));
  if (open && box.querySelector("details")) box.querySelector("details").open = true;
  box.scrollTop = top;
  document.body.classList.toggle("st-has-sel", !!(st.cut || st.sel.size));
  if (key !== shown) for (const [n, e] of [...box.children].entries()) if (motionOk()) e.animate([{ opacity: 0, transform: "translateX(12px)" }, { opacity: 1, transform: "none" }], { duration: 200, delay: Math.min(n, 6) * 18, easing: EASE, fill: "backwards" });
  shown = key;
}
function keysList() {
  const d = mk("dl", "ed-keys");
  for (const [k, t] of [["Space", T("Play / pause")], ["S", T("Split at the line")], ["Q / W", T("Cut off what is before / after the line")], ["Del", T("Delete")], ["Ctrl+Z", T("Undo")], ["Ctrl+C / V", T("Copy / paste")], ["← / →", T("One frame")], ["+ / −", T("Zoom the timeline")]]) {
    const a = mk("dt"); a.append(...k.split(" / ").flatMap((x, n) => (n ? [" / ", mk("kbd", "", x)] : [mk("kbd", "", x)]))); d.append(a, mk("dd", "", t));
  }
  return d;
}
function slider(label, { min, max, step = 1, get, set, fmt, key, tick }) {
  const row = mk("label", "st-row"), head = mk("span", "", label), out = mk("output"), r = mk("input");
  r.type = "range"; Object.assign(r, { min, max, step, value: get() });
  const show = () => { out.textContent = fmt(+r.value); };
  // With the arrow keys a step is smaller than the pull of the middle: only the mouse sticks there.
  let keys = false;
  r.onkeydown = () => { keys = true; }; r.onpointerdown = () => { keys = false; };
  r.oninput = () => { let v = +r.value; if (tick != null && !keys && Math.abs(v - tick) < (max - min) * .02) r.value = v = tick; show(); stEdit(() => set(v), { key, anim: false }); };
  onSync(r, () => { if (document.activeElement !== r) { r.value = get(); show(); } });
  show();
  head.append(out); row.append(head, r);
  return row;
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
  if (!m?.tracks?.length) return null;
  const v = [slider(T("Volume"), { min: 0, max: 300, get: () => val(i, "vol") * 100, set: (x) => { i.vol = x / 100; }, fmt: pctText, key: "vol" + i.id, tick: 100 })];
  if (m.tracks.length > 1 && /^mix$/i.test(m.tracks[0])) {
    if (!i.tv) v.push(btn(T("Volume per sound"), () => { stEdit(() => { i.tv = Object.fromEntries(m.tracks.slice(1).map((_, k) => [k + 1, 1])); }); }, "small"));
    else {
      for (const k of Object.keys(i.tv)) v.push(slider(trackName(m.tracks[k]), { min: 0, max: 300, get: () => i.tv[k] * 100, set: (x) => { i.tv[k] = x / 100; }, fmt: pctText, key: "tv" + k + i.id, tick: 100 }));
      v.push(btn(T("Back to one volume"), () => stEdit(() => { delete i.tv; }), "small"));
    }
  }
  return block(T("Sound"), ...v);
}
const fadeBlock = (i) => block(T("Fade"), ...[["fin", T("In")], ["fout", T("Out")]].map(([k, name]) => slider(name, { min: 0, max: Math.min(180, i.len), step: 5, get: () => val(i, k), set: (x) => { i[k] = x; }, fmt: (x) => (x ? secsText(x) : T("Off")), key: k + i.id })));
function moreBlock(i) {
  const d = mk("details", "st-more"), s = mk("summary", "", T("More: size, place, crop")), crop = (n, name) => slider(name, { min: 0, max: 45, get: () => val(i, "crop")[n] * 100, set: (x) => { i.crop = [...val(i, "crop")]; i.crop[n] = x / 100; }, fmt: pctText, key: "crop" + n + i.id });
  d.append(s, slider(T("Size"), { min: 5, max: 400, get: () => val(i, "s") * 100, set: (x) => { i.s = x / 100; }, fmt: pctText, key: "s" + i.id, tick: 100 }), slider(T("Turn"), { min: -180, max: 180, get: () => val(i, "rot"), set: (x) => { i.rot = x; }, fmt: (x) => x + "°", key: "rot" + i.id, tick: 0 }),
    crop(0, T("Cut off left")), crop(2, T("Cut off right")), crop(1, T("Cut off top")), crop(3, T("Cut off bottom")),
    btn(T("Back to normal"), () => stEdit(() => { for (const k of ["x", "y", "s", "rot", "crop"]) delete i[k]; if (!inMain(i.id)) i.s = .4; }), "small"));
  return d;
}
function zoomBlock(i) {
  const v = [];
  (i.zooms || []).forEach((z, k) => {
    const on = st.zoom === k, c = mk("div", "st-zoomed" + (on ? " on" : ""));
    if (!on) { c.append(btn(TF("Zoom at {time}", { time: stTime(z.at) }), () => { st.zoom = k; stSeek(starts()[st.doc.items.indexOf(i)] + z.at + Math.floor(z.len / 2)); tlMarks(); inspect(); }, "wide")); v.push(c); return; }
    c.append(hint(T("Click in the video on what you want to see up close.")),
      slider(T("How close"), { min: 110, max: 500, step: 5, get: () => z.s * 100, set: (x) => { cur(i, k).s = x / 100; }, fmt: (x) => (x / 100).toLocaleString(LOC(), { maximumFractionDigits: 1 }) + "×", key: "zs" + i.id + k }),
      slider(T("How long"), { min: 12, max: Math.max(12, i.len - z.at), get: () => z.len, set: (x) => { cur(i, k).len = x; }, fmt: secsText, key: "zl" + i.id + k }),
      slider(T("Moving in and out"), { min: 1, max: 60, get: () => z.ease, set: (x) => { cur(i, k).ease = x; }, fmt: (x) => (x < 4 ? T("At once") : secsText(x)), key: "ze" + i.id + k }),
      btn(T("Remove this zoom"), () => { st.zoom = null; stEdit(() => { i.zooms.splice(k, 1); if (!i.zooms.length) delete i.zooms; }); }, "small"));
    v.push(c);
  });
  const add = btn(T("Zoom in here"), () => {
    const n = clamp(Math.round(st.t) - starts()[st.doc.items.indexOf(i)], 0, i.len - 1), zs = i.zooms || [];
    const room = Math.min(i.len, ...zs.filter((z) => z.at > n).map((z) => z.at)) - n;
    if (zs.some((z) => n >= z.at && n < z.at + z.len) || room < 12) return moSay(T("There is a zoom here already, or there is no room. Move the line first."));
    stEdit(() => { i.zooms = [...zs, { at: n, len: Math.min(150, room), s: 2, x: .5, y: .5, ease: 20 }].sort((a, b) => a.at - b.at); st.zoom = i.zooms.findIndex((z) => z.at === n); });
    stSeek(st.t + Math.min(30, room / 2));
  }, "wide");
  add.innerHTML = ico("zoom"); add.append(T("Zoom in here"));
  return block(T("Zoom"), ...v, add);
}
const cur = (i, k) => i.zooms[k];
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
  if (!m) return textPanel(i);
  const head = mk("div", "st-title");
  head.append(mk("h2", "", tlLabel(i)), mk("small", "", [m.made ? fmtWhen(m.made) : "", secsText(i.len)].filter(Boolean).join(" · ")));
  if (m.gone) return [head, hint(T("This file can't be found any more. Delete it here, or ask your friend to send it again."))];
  const v = [head];
  if (main) v.push(zoomBlock(i));
  if (!main && m.kind === "video") v.push(placeBlock(i));
  v.push(volumeBlock(i));
  if (m.kind !== "image") v.push(block(T("Speed"), chips("", [[.25, "¼×"], [.5, "½×"], [1, T("Normal")], [1.5, `${(1.5).toLocaleString(LOC())}×`], [2, "2×"], [4, "4×"]], val(i, "speed"), (s) => stEdit(() => {
    const len = i.len * val(i, "speed") / s;
    for (const z of i.zooms || []) { z.at = Math.round(z.at * val(i, "speed") / s); z.len = Math.round(z.len * val(i, "speed") / s); }
    i.speed = s; i.len = clamp(Math.round(len), 6, room(i));
  }, { ripple: main }))));
  v.push(fadeBlock(i));
  if (m.kind !== "audio") {
    const fill = rectOf({ ...i, s: 1 }, m), full = Math.max(st.doc.w / fill.w, st.doc.h / fill.h);
    if (main && full > 1.01) v.push(block(T("Picture"), chips("", [[1, T("Black bars")], [full, T("Fill the screen")]], Math.abs(val(i, "s") - full) < .01 ? full : val(i, "s") === 1 ? 1 : -1, (s) => stEdit(() => { i.s = s; i.x = i.y = .5; }))));
    if (!main) v.push(block(T("Place"), placeGrid(i), slider(T("See-through"), { min: 0, max: 90, get: () => 100 - val(i, "op") * 100, set: (x) => { i.op = 1 - x / 100; }, fmt: pctText, key: "op" + i.id })));
    v.push(moreBlock(i));
    if (!m.clip || !main) v.push(btn(main ? T("Lay it over the clips") : T("Make it a piece of its own"), () => swapTrack(i, main), "wide"));
  }
  return placeFirst(v.filter(Boolean));
}
// From a layer to a piece on the main track and back.
function swapTrack(i, main) {
  const at = main ? starts()[st.doc.items.indexOf(i)] : i.at, k = main ? 0 : cutNear(at);
  stEdit(() => {
    if (main) { st.doc.items = st.doc.items.filter((x) => x !== i); delete i.trans; delete i.zooms; Object.assign(i, { at, lane: 0, s: .4 }); st.doc.layers.push(i); }
    else { st.doc.layers = st.doc.layers.filter((x) => x !== i); for (const q of ["at", "lane", "s", "x", "y", "op"]) delete i[q]; st.doc.items.splice(k, 0, i); }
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
      const r = i.m ? rectOf(i) : drawText(i), W = st.doc.w, H = st.doc.h, pad = H * .03, w = r.w / 2 + pad, h = r.h / 2 + pad;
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
  return [mk("h2", "", T("Text")), a,
    block(T("Look"), slider(T("Size"), { min: 2, max: 40, step: .5, get: () => i.size * 100, set: (x) => { i.size = x / 100; }, fmt: (x) => String(Math.round(x * 2)), key: "size" + i.id }),
      swatches(T("Color"), i.color, set("color")), swatches(T("Edge"), i.line, set("line"), true), swatches(T("Box behind it"), i.box, set("box"), true)),
    block(T("Font"), fonts, own), block(T("Place"), placeGrid(i), slider(T("Turn"), { min: -45, max: 45, get: () => val(i, "rot"), set: (x) => { i.rot = x; }, fmt: (x) => x + "°", key: "rot" + i.id, tick: 0 }),
      chips(T("Lines"), [["left", T("Left")], ["center", T("Middle")], ["right", T("Right")]], i.align, set("align"))), fadeBlock(i)];
}
function cutPanel() {
  const k = transPlace(st.cut), i = st.doc.items[k], most = Math.min(180, st.doc.items[k - 1].len, i.len);
  const v = [mk("h2", "", T("Transition")), hint(T("Between these two clips."))];
  v.push(block("", chips("", [["", T("None")], ...TRANS.map(([a, n]) => [a, T(n)])], i.trans?.kind || "", (x) => setTrans(x))));
  if (i.trans) v.push(block("", slider(T("How long"), { min: 6, max: Math.max(6, most), step: 2, get: () => Math.min(most, i.trans.len), set: (x) => { i.trans.len = x; }, fmt: secsText, key: "tr" + i.id }), btn(T("Use this one everywhere"), () => stEdit(() => { for (const x of st.doc.items.slice(1)) x.trans = { ...i.trans }; }), "wide")));
  return v;
}
function manyPanel() {
  const v = [...st.sel].map(findItem).filter((i) => i && stMedia(i)?.tracks?.length);
  return [mk("h2", "", TP(st.sel.size, "{n} thing selected", "{n} things selected")),
    v.length ? block(T("Sound"), slider(T("Volume"), { min: 0, max: 300, get: () => val(v[0], "vol") * 100, set: (x) => { for (const i of v) i.vol = x / 100; }, fmt: pctText, key: "vols", tick: 100 })) : "",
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
  return i.m ? rectOf(i) : drawText(i);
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
    // What is under the mouse goes to the middle.
    const k = st.doc.items.indexOf(i), now = zoomAt(i, Math.floor(st.t) - starts()[k]) || { s: 1, x: .5, y: .5 };
    const to = (p, f) => { const src = f * (1 - 1 / now.s) + p / now.s; return clamp((src - .5 / z.s) / (1 - 1 / z.s), 0, 1); };
    const x = to(px, now.x), y = to(py, now.y);
    stEdit(() => { Object.assign(i.zooms[st.zoom], { x, y }); });
    return stSeek(starts()[k] + z.at + Math.floor(z.len / 2));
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
$("st-frame").addEventListener("dblclick", () => { if (only() && !only().m) $("st-inspect").querySelector("textarea")?.focus(); });

// ---------- help ----------
// Search a word, read three lines, and "Show me" lights up the button itself.
const HELP = [
  { q: K("Put a clip on the timeline"), w: "clip timeline add tijdlijn toevoegen", a: K("Clips of this month go there by themselves. Took one off? Click it under Clips."), tab: "clips", at: "#st-panel" },
  { q: K("Cut a piece out of a clip"), w: "cut split trim delete knippen splitsen weghalen inkorten", a: K("Put the line where the piece starts and click Split. Do the same where it ends. Click the piece in the middle and press Delete."), at: "#st-split" },
  { q: K("Make a clip shorter"), w: "shorter trim inkorten korter begin einde", a: K("Drag the left or right edge of the clip. You can always drag it back."), at: "#st-tl" },
  { q: K("Add text"), w: "text title tekst titel letters woorden", a: K("Put the line where the text should start and click a style. Type on the right, drag the text in the video."), tab: "text", at: "#st-panel" },
  { q: K("Zoom in on something"), w: "zoom close inzoomen dichterbij uitzoomen", a: K("Click the clip, put the line at the moment, and click Zoom in here. Then click in the video on what you want to see. It zooms out by itself."), at: "#st-right" },
  { q: K("Add a photo"), w: "photo picture image foto plaatje afbeelding", a: K("Click Add photos or videos and pick a file. Drag it to its place in the video."), tab: "photos", at: "#st-panel" },
  { q: K("Add music or a sound"), w: "music sound audio muziek geluid liedje", a: K("Click Add sound and pick a file. Click it on the timeline to make it softer."), tab: "sound", at: "#st-panel" },
  { q: K("Make a clip louder or softer"), w: "volume loud soft harder zachter geluid", a: K("Click the clip and drag Volume on the right. With Volume per sound you change the game and the voices apart."), at: "#st-right" },
  { q: K("A smooth change between clips"), w: "transition fade overgang vervagen", a: K("Click the + between two clips and pick one."), tab: "trans", at: "#st-panel" },
  { q: K("Put the clips in the right order"), w: "order sort volgorde sorteren", a: K("Click In order: all clips go to the moment they were made. Or drag a clip to another place."), at: "#st-sort" },
  { q: K("I did something wrong"), w: "undo mistake back ongedaan fout terug kwijt", a: K("Click Undo, as often as you like. Older versions are behind the three dots."), at: "#st-undo" },
  { q: K("Make a clip slower or faster"), w: "speed slow motion fast snelheid slowmotion langzaam vertragen versnellen", a: K("Click the clip and pick a Speed on the right. The sound goes along."), at: "#st-right" },
  { q: K("Record yourself with the camera"), w: "camera webcam record face opnemen gezicht opname", a: K("Click Turn the camera on and then Record. Choose if it comes between two clips or over the clip."), tab: "camera", at: "#st-panel" },
  { q: K("Put the camera next to the game"), w: "camera corner side place hoek naast plek kant", a: K("Click the camera video on the timeline. On the right you choose In the corner, Side by side or Only this."), at: "#st-right" },
  { q: K("Let a clip fade in or out"), w: "fade black vervagen zwart begin einde", a: K("Click the clip and drag In or Out under Fade on the right."), at: "#st-right" },
  { q: K("Get rid of the black bars"), w: "black bars fill crop zwarte balken randen vullen bijsnijden", a: K("Click the clip and pick Fill the screen on the right. A bit of the top and bottom falls off."), at: "#st-right" },
  { q: K("Send the finished video to a friend"), w: "send friend youtube versturen sturen vriend", a: K("Click Export. When the video is ready, click your friend's name."), at: "#st-export" },
  { q: K("Take the project to another PC"), w: "project file backup copy pc bestand kopie bewaren back-up", a: K("Click the three dots and Save as one file. On the other PC: Open a project file, under the months."), at: "#st-more" },
  { q: K("The video is finished"), w: "export finish save youtube klaar opslaan exporteren uploaden", a: K("Click Export. Clipper makes one video file of it, and you can watch it first."), at: "#st-export" },
];
function helpPanel() {
  const find = mk("input"), list = mk("div", "st-help");
  find.type = "text"; find.placeholder = T("What do you want to do?"); find.setAttribute("aria-label", find.placeholder);
  const draw = () => {
    const words = find.value.toLowerCase().split(/\s+/).filter(Boolean);
    const v = HELP.filter((h) => words.every((x) => `${T(h.q)} ${T(h.a)} ${h.w}`.toLowerCase().includes(x)));
    list.replaceChildren(...v.map((h) => {
      const d = mk("details"), p = mk("p", "", T(h.a));
      d.name = "st-help"; d.append(mk("summary", "", T(h.q)), p, btn(T("Show me"), () => showMe(h), "small"));
      if (v.length === 1) d.open = true;
      return d;
    }));
    if (!v.length) list.append(hint(T("Nothing found. Try another word, such as text or music.")));
  };
  find.oninput = draw; draw();
  return [find, list];
}
function showMe(h) {
  if (h.tab) stTab(h.tab);
  if (h.at === "#st-right" && !only()) { const m = itemAt(Math.floor(st.t)); if (m) select(m.i.id); }
  const e = document.querySelector(h.at);
  e.classList.remove("st-look"); void e.offsetWidth; e.classList.add("st-look");
  setTimeout(() => e.classList.remove("st-look"), 3200);
}
