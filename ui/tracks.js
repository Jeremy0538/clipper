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
const trackKinds = (sound, n) => { const k = trackOwn(sound, n)?.kind; return k ? [k] : [...new Set(trackOn(sound, n).map(trackKind))]; };
/** Something new goes to a row with its own type that has room, else on a new row in the right place. Inside an edit. */
function trackPlace(l) {
  const sound = isSound(l), kind = trackKind(l), all = st.doc.layers.filter((x) => x !== l && isSound(x) === sound), rows = all.length ? Math.max(...all.map((x) => x.lane)) + 1 : 0, rank = (k) => TRACK_ORDER.indexOf(k);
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
function trackSet(x, what) {
  stEdit(() => {
    const r = ((st.doc.rows ||= {})[x.sound ? "s" : "v"] ||= []), own = { ...r[x.n], ...what };
    while (r.length < x.n) r.push(null);
    for (const k in own) if (!own[k]) delete own[k];
    r[x.n] = Object.keys(own).length ? own : null;
  }, { anim: false });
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
function trackMenu(x, name, px, py) {
  const n = tlRows()[x.sound ? "down" : "up"], all = [...Array(n).keys()], swap = (by) => trackOrder(x.sound, all.map((k) => (k === x.n ? x.n + by : k === x.n + by ? x.n : k))), out = x.sound ? -1 : 1;
  const type = (k) => trackKinds(x.sound, k).join("+"), first = all.map((k) => all.findIndex((q) => type(q) === type(k))), group = [...all].sort((a, b) => first[a] - first[b] || a - b);
  tmMenu(px, py, [
    { label: T("Rename"), click: () => rowName(x, name, px, py) },
    ...(x.own?.name ? [{ label: T("Use the automatic name"), click: () => trackSet(x, { name: "" }) }] : []),
    { label: T("Type"), sub: x.own?.kind ? T(TRACKS[x.own.kind][0]) : T("Automatic"), click: () => tmMenu(px, py, [
      { label: T("Automatic"), on: !x.own?.kind, click: () => trackSet(x, { kind: "" }) }, null,
      ...TRACK_ORDER.filter((k) => (k === "sound" || k === "music") === x.sound).map((k) => ({ label: T(TRACKS[k][0]), on: x.own?.kind === k, click: () => trackSet(x, { kind: k }) }))], T("Type")) },
    null,
    { label: T("Up"), off: x.n + out < 0 || x.n + out >= n, click: () => swap(out) },
    { label: T("Down"), off: x.n - out < 0 || x.n - out >= n, click: () => swap(-out) },
    { label: T("Put the same types together"), off: group.every((k, q) => k === q), click: () => trackOrder(x.sound, group) },
  ], name);
}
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
tkBox.id = "st-tracks"; tkBox.append(tkIn, tkGrip);
tlBox.before(tkBox);
TM.draw.push(() => {
  const r = tlRows(), step = TL.lane + TL.gap, rows = [], main = TL.ruler + r.up * step;
  const lane = (sound, n) => { const v = trackOn(sound, n), own = trackOwn(sound, n), kinds = own?.kind ? [own.kind] : [...new Set(v.map(trackKind))]; return { v, sound, n, own, kinds: kinds.length ? kinds : [sound ? "sound" : "layer"] }; };
  for (let n = r.up - 1; n >= 0; n--) rows.push({ ...lane(false, n), top: TL.ruler + (r.up - 1 - n) * step, h: TL.lane });
  rows.push({ v: st.doc.items, kinds: ["clips"], top: main, h: TL.main });
  for (let n = 0; n < r.down; n++) rows.push({ ...lane(true, n), top: main + TL.main + TL.gap + n * step, h: TL.lane });
  // Counted from the clips on: Camera, then Camera 2 further away from them.
  const names = rows.map((x) => x.own?.name || x.kinds.map((k) => T(TRACKS[k][0])).join(" + ")), near = [...rows.keys()].sort((a, b) => Math.abs(rows[a].top - main) - Math.abs(rows[b].top - main)), had = {};
  for (const k of near) { if (rows[k].own?.name) continue; const n = had[names[k]] = (had[names[k]] || 0) + 1; if (n > 1) names[k] += " " + n; }
  const color = (x) => TRACK_COLOR[x.kinds.length > 1 ? "layer" : x.kinds[0]];
  for (const x of rows) for (const i of x.v) tlEls.get(i.id)?.style.setProperty("--tkc", color(x));
  const key = JSON.stringify([rows.map((x) => [x.kinds, x.top, x.h, x.v.length > 0]), names, I18N.lang()]);
  if (tkIn.key === key) return;
  tkIn.key = key;
  tkIn.style.height = $("st-tl-in").style.height;
  tkBg.replaceChildren(...rows.map((x) => { const e = mk("i"); e.style.cssText = `top:${x.top}px;height:${x.h}px;--tkc:${color(x)}`; return e; }));
  tkIn.replaceChildren(...rows.map((x, k) => {
    const b = mk("button", "tl-head" + (x.v.length ? "" : " empty"));
    b.style.top = x.top + "px"; b.style.height = x.h + "px"; b.style.setProperty("--tkc", color(x));
    b.innerHTML = `<svg class="ico" viewBox="0 0 24 24" aria-hidden="true">${TRACKS[x.kinds.length > 1 ? "layer" : x.kinds[0]][1]}</svg>`;
    b.append(mk("span", "", names[k]));
    b.title = x.v.length ? TF("{name}: click to select everything on this row", { name: names[k] }) + (x.n == null ? "" : "\n" + T("Right-click for its name and type.")) : names[k];
    b.setAttribute("aria-label", names[k]); b.disabled = !x.v.length;
    b.onclick = () => trackPick(x.v.map((i) => i.id));
    if (x.n != null) {
      b.oncontextmenu = (e) => { e.preventDefault(); const r = b.getBoundingClientRect(), key = !e.clientX && !e.clientY; trackMenu(x, names[k], key ? r.right : e.clientX, key ? r.top : e.clientY); };
      b.ondblclick = (e) => rowName(x, names[k], e.clientX, e.clientY);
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
