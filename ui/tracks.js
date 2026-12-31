// The names left of the timeline (0.10): what lies on each row. Found from what is on it, so a
// name is never wrong; or the name and the type someone gave it (doc.rows). A click selects everything on that row.
const TRACKS = {
  clips: [K("Clips"), '<rect x="3.5" y="5.5" width="17" height="13" rx="2"/><path d="M8 5.500v13M16 5.500v13"/>'],
  camera: [K("Camera"), '<rect x="3" y="6.5" width="12.5" height="11" rx="2.5"/><path d="m15.5 11 5.5-3v8l-5.5-3"/>'],
  text: [K("Text"), '<path d="M5 7V5h14v2M12 5v14M9.5 19h5"/>'],
  photo: [K("Photos"), '<rect x="4" y="5" width="16" height="14" rx="2"/><path d="m5 17 5-5 4 4 2-2 4 4"/><circle cx="15.5" cy="9.5" r="1.2"/>'],
  video: [K("Video"), '<rect x="3.5" y="5.5" width="17" height="13" rx="2"/><path d="m10.5 9.5 4 2.5-4 2.500z"/>'],
  hide: [K("Censored spot"), '<path d="M2.5 12C5 7.8 8.3 5.8 12 5.800s7 2 9.5 6.200c-2.5 4.2-5.8 6.2-9.5 6.200S5 16.2 2.5 12zM4.5 4.500l15 15"/>'],
  music: [K("Music"), '<path d="M9 17.500V6l10-2v11.5"/><circle cx="6.5" cy="17.5" r="2.5"/><circle cx="16.5" cy="15.5" r="2.5"/>'],
  sound: [K("Sound"), '<path d="M4 10v4M8 7v10M12 4v16M16 8v8M20 10.500v3"/>'],
  layer: [K("Layer"), '<path d="m12 4 8.5 4.500L12 13 3.5 8.500zM3.5 13 12 17.5 20.5 13"/>'],
};
function trackKind(l) {
  const m = stMedia(l);
  if (l.hide) return "hide";
  if (!m) return "text";
  if (m.kind === "audio") return tmMusic(l) ? "music" : "sound";
  return m.cam || m.camera_of ? "camera" : m.kind === "image" ? "photo" : "video";
}
// Each type has its own colour: on the name, on its row and on what lies there.
const TRACK_COLOR = { clips: "#5aa9e6", camera: "#f0a03c", text: "#b18cf0", photo: "#45c1a4", video: "#7a8ff5", hide: "#e36b7f", music: "#62c370", sound: "#3cb9cc", layer: "#9aa3ad" };
// From the clips on, outwards: a text lies over a camera, and a censored spot over any picture.
const TRACK_ORDER = ["video", "photo", "camera", "hide", "text", "sound", "music"];
const trackOn = (sound, n) => st.doc.layers.filter((l) => isSound(l) === sound && l.lane === n);
const trackOwn = (sound, n) => st.doc.rows?.[sound ? "s" : "v"]?.[n];
// The colors to choose from. A file from someone else can have anything in it.
const ROW_COLORS = { "#5aa9e6": K("Blue"), "#7a8ff5": K("Indigo"), "#b18cf0": K("Purple"), "#e36b7f": K("Red"), "#f0a03c": K("Orange"), "#e3c94a": K("Yellow"), "#62c370": K("Green"), "#3cb9cc": K("Turquoise"), "#9aa3ad": K("Steel gray") };
const ROW_HEIGHTS = { .65: K("Low"), 1: K("Normal"), 1.6: K("High"), 2.4: K("Very high") };
const trackKinds = (sound, n) => { const k = trackOwn(sound, n)?.kind; return k ? [k] : [...new Set(trackOn(sound, n).map(trackKind))]; };
/** Something new goes to a row with its own type that has room, else on a new row in the right place. Inside an edit. */
function trackPlace(l) {
  const sound = isSound(l), kind = trackKind(l), all = st.doc.layers.filter((x) => x !== l && isSound(x) === sound), rows = Math.max(tlKept(sound).at(-1) + 1 || 0, ...all.map((x) => x.lane + 1)), rank = (k) => TRACK_ORDER.indexOf(k);
  // A row that was just added is for what comes next.
  const free = tlKept(sound).find((n) => !all.some((x) => x.lane === n) && [undefined, kind].includes(trackOwn(sound, n)?.kind));
  if (free != null) { l.lane = free; return; }
  let at = 0;
  for (let n = 0; n < rows; n++) {
    const k = trackKinds(sound, n);
    if (k.length === 1 && k[0] === kind && !all.some((x) => x.lane === n && x.at < l.at + l.len && l.at < x.at + x.len)) { l.lane = n; return; }
    if (Math.min(...k.map(rank)) <= rank(kind)) at = n + 1;
  }
  for (const x of all) if (x.lane >= at) x.lane++;
  const r = st.doc.rows?.[sound ? "s" : "v"];
  if (r) { while (r.length < at) r.push(null); r.splice(at, 0, null); }
  l.lane = at;
}
// `x.n` is null for the row of the clips. An empty row that gets something of its own stays.
function trackSet(x, what) {
  stEdit(() => {
    const own = { ...x.own, ...(x.n != null && !x.v.length ? { keep: true } : {}), ...what }, all = (st.doc.rows ||= {});
    for (const k in own) if (!own[k]) delete own[k];
    const is = Object.keys(own).length ? own : null;
    if (x.n == null) { if (is) all.c = is; else delete all.c; return; }
    const r = (all[x.sound ? "s" : "v"] ||= []);
    while (r.length < x.n) r.push(null);
    r[x.n] = is;
  }, { anim: false });
}
/** An empty row; `at` counts from the clips on. */
function trackAdd(sound, at = tlCount(sound)) {
  stEdit(() => {
    const r = ((st.doc.rows ||= {})[sound ? "s" : "v"] ||= []);
    if (!tlCount(sound)) { r[0] = { ...r[0], keep: true }; at = 1; }   // the one you see already is a row too
    for (const l of st.doc.layers) if (isSound(l) === sound && l.lane >= at) l.lane++;
    while (r.length < at) r.push(null);
    r.splice(at, 0, { keep: true });
  });
  const y = tlTop("main") + tlOff(sound, at);
  if (y < tlBox.scrollTop + TL.ruler || y + TL.lane > tlBox.scrollTop + tlBox.clientHeight) tlBox.scrollTo({ top: y - TL.ruler - TL.gap, behavior: motionOk() ? "smooth" : "auto" });
}
function trackDrop(x) {
  stEdit(() => {
    const gone = new Set(x.v.map((l) => l.id)), r = st.doc.rows?.[x.sound ? "s" : "v"];
    st.doc.layers = st.doc.layers.filter((l) => !gone.has(l.id));
    if (r) r[x.n] = null;   // and stTidy closes the gap
  });
}
/** Drag the bottom edge of a name: the row gets higher or lower. */
function trackSize(e, x) {
  if (e.button) return;
  e.preventDefault(); e.stopPropagation();
  const was = shot(), base = x.n == null ? TL.main : TL.lane, y = e.clientY; let moved = false;
  const put = (h) => { const r = (st.doc.rows ||= {}); if (x.n == null) r.c = { ...r.c, h }; else { const v = (r[x.sound ? "s" : "v"] ||= []); while (v.length < x.n) v.push(null); v[x.n] = { ...v[x.n], ...(x.v.length ? {} : { keep: true }), h }; } };
  const move = (v) => {
    if (!moved && Math.abs(v.clientY - y) < 3) return;
    moved = true; document.body.classList.add("row-sizing");
    put(+clamp((x.h + v.clientY - y) / base, .5, 3).toFixed(2)); tlDraw(false);
  };
  const up = () => {
    for (const t of ["pointermove", "pointerup", "pointercancel"]) removeEventListener(t, t === "pointermove" ? move : up);
    document.body.classList.remove("row-sizing");
    if (!moved) return;
    // One step for Undo.
    const now = JSON.parse(shot()), old = JSON.parse(was);
    [st.doc.items, st.doc.layers] = old; tmKept(old[2]);
    stEdit(() => { tmKept(now[2]); }, { anim: false });
  };
  addEventListener("pointermove", move); addEventListener("pointerup", up); addEventListener("pointercancel", up);
}
/** Rows in another order: `order` has the old numbers, from the clips on. */
function trackOrder(sound, order) {
  stEdit(() => {
    const r = st.doc.rows?.[sound ? "s" : "v"];
    for (const l of st.doc.layers) if (isSound(l) === sound) l.lane = order.indexOf(l.lane);
    if (r) st.doc.rows[sound ? "s" : "v"] = order.map((n) => r[n] || null);
  });
}
function rowName(x, name, px, py) { nameBox(T("Name of this row"), x.own?.name || name, 40, px, py, (v) => trackSet(x, { name: v })); }
const rowDot = (c) => `<circle cx="12" cy="12" r="7.5" fill="${c}" stroke="none"/>`;
function trackMenu(x, name, px, py) {
  const clips = x.n == null, n = clips ? 0 : tlCount(x.sound), all = [...Array(n).keys()], swap = (by) => trackOrder(x.sound, all.map((k) => (k === x.n ? x.n + by : k === x.n + by ? x.n : k))), out = x.sound ? -1 : 1;
  const type = (k) => trackKinds(x.sound, k).join("+"), first = all.map((k) => all.findIndex((q) => type(q) === type(k))), group = [...all].sort((a, b) => first[a] - first[b] || a - b);
  const h = tlTimes(x.own), near = Object.keys(ROW_HEIGHTS).sort((a, b) => Math.abs(a - h) - Math.abs(b - h))[0];
  tmMenu(px, py, [
    { label: T("Rename"), pic: '<path d="M4 20l1-4L16.500 4.500l3 3L8 19l-4 1ZM14 7l3 3"/>', click: () => rowName(x, name, px, py) },
    ...(x.own?.name ? [{ label: T("Use the automatic name"), pic: '<path d="M5 12a7 7 0 1 1 2 5M5 7v5h5"/>', click: () => trackSet(x, { name: "" }) }] : []),
    { label: T("Color"), pic: rowDot(x.color), val: ROW_COLORS[x.own?.color] ? T(ROW_COLORS[x.own.color]) : T("Automatic"), click: () => tmMenu(px, py, [
      { label: T("Automatic"), on: !x.own?.color, pic: rowDot(x.auto), click: () => trackSet(x, { color: "" }) }, null,
      ...Object.entries(ROW_COLORS).map(([c, t]) => ({ label: T(t), on: x.own?.color === c, pic: rowDot(c), click: () => trackSet(x, { color: c }) }))], T("Color")) },
    { label: T("Height"), pic: '<path d="M4 4h16M4 20h16M12 7.500v9M9 10l3-3 3 3M9 14l3 3 3-3"/>', val: T(ROW_HEIGHTS[near]), click: () => tmMenu(px, py, Object.entries(ROW_HEIGHTS).map(([v, t]) => ({ label: T(t), on: v === near, click: () => trackSet(x, { h: +v === 1 ? 0 : +v }) })), T("Height")) },
    ...(clips ? [] : [{ label: T("Type"), pic: '<path d="M4 5h16v5H4zM4 14h7v5H4zM15 14h5v5h-5z"/>', val: x.own?.kind ? T(TRACKS[x.own.kind][0]) : T("Automatic"), click: () => tmMenu(px, py, [
      { label: T("Automatic"), on: !x.own?.kind, click: () => trackSet(x, { kind: "" }) }, null,
      ...TRACK_ORDER.filter((k) => (k === "sound" || k === "music") === x.sound).map((k) => ({ label: T(TRACKS[k][0]), on: x.own?.kind === k, click: () => trackSet(x, { kind: k }) }))], T("Type")) }]),
    null,
    ...(x.sound ? [] : [{ label: T("Add a layer above it"), pic: ROW_ADD, click: () => trackAdd(false, clips ? 0 : x.n + 1) }]),
    ...(x.sound || clips ? [{ label: T("Add a sound row below it"), pic: ROW_ADD, click: () => trackAdd(true, clips ? 0 : x.n + 1) }] : []),
    ...(clips ? [] : [null,
      { label: T("Up"), pic: '<path d="M12 19V5M6 11l6-6 6 6"/>', off: x.n + out < 0 || x.n + out >= n, click: () => swap(out) },
      { label: T("Down"), pic: '<path d="M12 5v14M6 13l6 6 6-6"/>', off: x.n - out < 0 || x.n - out >= n, click: () => swap(-out) },
      { label: T("Put the same types together"), pic: '<path d="M4 6h10M4 10h10M4 15h16M4 19h16"/>', off: group.every((k, q) => k === q), click: () => trackOrder(x.sound, group) },
      null,
      { label: T("Delete this row"), g: 90, danger: true, off: !x.v.length && !x.own?.keep, click: () => trackDrop(x) }]),
  ], name);
}
const ROW_ADD = '<path d="M12 5v14M5 12h14"/>';
TM.keep.push("rows");
const tkBg = mk("div"); tkBg.id = "st-rows"; $("st-lanes").before(tkBg);
// The edge of the names: drag it to make them wider, double-click = normal.
const tkGrip = mk("div");
tkGrip.id = "tk-grip"; tkGrip.tabIndex = 0; tkGrip.setAttribute("role", "separator"); tkGrip.setAttribute("aria-orientation", "vertical");
const tkWide = (px) => {
  if (px) localStorage.setItem("track-w", Math.round(clamp(px, 34, Math.min(260, $("view-studio").clientWidth * .4)))); else if (px === 0) localStorage.removeItem("track-w");
  const w = localStorage.getItem("track-w");
  if (w) $("view-studio").style.setProperty("--tk", w + "px"); else $("view-studio").style.removeProperty("--tk");
};
tkGrip.onpointerdown = (e) => {
  if (e.button) return;
  const x = e.clientX, w = tkBox.offsetWidth;
  tkGrip.setPointerCapture(e.pointerId); tkGrip.classList.add("on");
  tkGrip.onpointermove = (m) => { if (Math.abs(m.clientX - x) > 2) tkWide(w + m.clientX - x); };
  tkGrip.onlostpointercapture = () => { tkGrip.onpointermove = null; tkGrip.classList.remove("on"); };
};
tkGrip.ondblclick = () => tkWide(0);
addEventListener("keydown", (e) => {
  const d = e.target === tkGrip && { ArrowLeft: -1, ArrowRight: 1, Enter: 0 }[e.key];
  if (d === false || d == null) return;
  e.preventDefault(); e.stopImmediatePropagation(); tkWide(d ? tkBox.offsetWidth + d * 12 : 0);
}, true);
addEventListener("layout-reset", () => tkWide(0));
I18N.onLang(() => { tkGrip.title = T("Drag to make it wider or narrower. Double-click: normal."); tkGrip.setAttribute("aria-label", tkGrip.title); });
tkGrip.title = T("Drag to make it wider or narrower. Double-click: normal."); tkGrip.setAttribute("aria-label", tkGrip.title);
tkWide();
const tkBox = mk("div"), tkIn = mk("div");
const tkAdd = mk("button");
tkAdd.id = "tk-add"; tkAdd.setAttribute("aria-haspopup", "menu"); tkAdd.innerHTML = `<svg class="ico" viewBox="0 0 24 24" aria-hidden="true">${ROW_ADD}</svg><span></span>`;
const tkAddSay = () => { tkAdd.lastChild.textContent = T("Layer"); tkAdd.title = T("Add a layer or a sound row"); tkAdd.setAttribute("aria-label", tkAdd.title); };
tkAddSay(); I18N.onLang(tkAddSay);
tkAdd.onclick = (e) => {
  e.stopPropagation(); const r = tkAdd.getBoundingClientRect();
  tmMenu(r.left, r.bottom + 4, [{ label: T("Layer over the video"), sub: T("For text, photos and your camera"), pic: TRACKS.layer[1], click: () => trackAdd(false) }, { label: T("Sound row"), sub: T("For music and sounds"), pic: TRACKS.sound[1], click: () => trackAdd(true) }], T("Add"));
};
tkBox.id = "st-tracks"; tkBox.append(tkIn, tkAdd, tkGrip);
tlBox.before(tkBox);
TM.draw.push(() => {
  const r = tlRows(), rows = [], main = tlTop("main", r), at = (sound, n) => ({ top: main + tlOff(sound, n), h: tlLane(sound, n) });
  const lane = (sound, n) => { const v = trackOn(sound, n), own = trackOwn(sound, n), kinds = own?.kind ? [own.kind] : [...new Set(v.map(trackKind))]; return { v, sound, n, own, kinds: kinds.length ? kinds : [sound ? "sound" : "layer"] }; };
  for (let n = r.up - 1; n >= 0; n--) rows.push({ ...lane(false, n), ...at(false, n) });
  rows.push({ v: st.doc.items, own: st.doc.rows?.c, kinds: ["clips"], top: main, h: tlMain() });
  for (let n = 0; n < r.down; n++) rows.push({ ...lane(true, n), ...at(true, n) });
  // Counted from the clips on: Camera, then Camera 2 further away from them.
  const names = rows.map((x) => x.own?.name || x.kinds.map((k) => T(TRACKS[k][0])).join(" + ")), near = [...rows.keys()].sort((a, b) => Math.abs(rows[a].top - main) - Math.abs(rows[b].top - main)), had = {};
  for (const k of near) { if (rows[k].own?.name) continue; const n = had[names[k]] = (had[names[k]] || 0) + 1; if (n > 1) names[k] += " " + n; }
  for (const x of rows) { x.auto = TRACK_COLOR[x.kinds.length > 1 ? "layer" : x.kinds[0]]; x.color = ROW_COLORS[x.own?.color] ? x.own.color : x.auto; }
  const color = (x) => x.color;
  for (const x of rows) for (const i of x.v) tlEls.get(i.id)?.style.setProperty("--tkc", color(x));
  const key = JSON.stringify([rows.map((x) => [x.kinds, x.top, x.h, x.color, x.own, x.v.length > 0]), names, I18N.lang(), LV.now]);
  if (tkIn.key === key) return;
  tkIn.key = key;
  tkIn.style.height = $("st-tl-in").style.height;
  tkBg.replaceChildren(...rows.map((x) => { const e = mk("i"); e.style.cssText = `top:${x.top}px;height:${x.h}px;--tkc:${color(x)}`; return e; }));
  tkIn.replaceChildren(...rows.map((x, k) => {
    const b = mk("button", "tl-head" + (x.v.length ? "" : " empty") + (x.h < 32 ? " one" : ""));
    b.style.top = x.top + "px"; b.style.height = x.h + "px"; b.style.setProperty("--tkc", color(x));
    b.innerHTML = `<svg class="ico" viewBox="0 0 24 24" aria-hidden="true">${TRACKS[x.kinds.length > 1 ? "layer" : x.kinds[0]][1]}</svg>`;
    b.append(mk("span", "", names[k]));
    const more = LV.now > 1, menu = (px, py) => trackMenu(x, names[k], px, py), say = more ? "\n" + T("Right-click for its name, color and height.") : "";
    b.title = (x.v.length ? TF("{name}: click to select everything on this row", { name: names[k] }) : names[k]) + say;
    b.setAttribute("aria-label", names[k]); b.disabled = !x.v.length && !more;
    b.onclick = (e) => { if (x.v.length) return trackPick(x.v.map((i) => i.id)); e.stopPropagation(); const r = b.getBoundingClientRect(); menu(r.right, r.top); };
    if (more) {
      const g = mk("i", "tk-h"); g.title = T("Drag to make this row higher or lower. Double-click: normal.");
      g.onpointerdown = (e) => trackSize(e, x); g.onclick = (e) => e.stopPropagation(); g.ondblclick = (e) => { e.stopPropagation(); trackSet(x, { h: 0 }); };
      b.append(g);
      b.oncontextmenu = (e) => { e.preventDefault(); const r = b.getBoundingClientRect(), key = !e.clientX && !e.clientY; menu(key ? r.right : e.clientX, key ? r.top : e.clientY); };
      b.ondblclick = (e) => x.v.length && rowName(x, names[k], e.clientX, e.clientY);
    }
    return b;
  }));
});
function trackPick(ids) {
  const v = ids.filter(findItem);
  if (v.length === 1) return select(v[0]);
  st.sel.clear(); for (const id of v) st.sel.add(id);
  st.cut = null; st.zoom = null;
  tlMarks(); stButtons(); inspect(); stDraw();
}
tlBox.addEventListener("scroll", () => { tkIn.style.transform = `translateY(${-tlBox.scrollTop}px)`; }, { passive: true });
tkBox.addEventListener("wheel", (e) => { tlBox.scrollTop += e.deltaY; }, { passive: true });
