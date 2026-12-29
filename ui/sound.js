// The editor's sound: every clip equally loud, and one place where each volume is worked out.
// The preview (player.js) asks `auMix` and `auAt` every frame; the export gets the same numbers
// through `auExport`, so render.rs never has to know why something is loud or soft.
//   doc.au      { level: "soft" | "normal" | "loud" }   not there = as recorded
//   item.even   true or false: not what is usual for its kind (videos join in, music doesn't)
// The other sound-*.js files hang on to this one with `au`; without them it works too.
const AU_LUFS = { soft: -18, normal: -14, loud: -11 };
const au = {
  part: () => 1,   // (item, track, live) => how loud this kind of sound is
  curves: [],      // (item) => [[second in the item, square root of the volume], …] or null
  tabs: [],        // the blocks of the Sound tab: { at, make }
  extras: [],      // things under Volume: { at, make(items) }
  marks: [],       // (element, item) => things on a clip on the timeline
  ends: [],        // (context, node) => hangs on to the sound that goes out
  beat: () => {},  // there is sound playing now
};
const auNow = () => st.doc?.au || {};
function auPut(key, value) {
  stEdit(() => {
    const a = { ...st.doc.au };
    if (value == null) delete a[key]; else a[key] = value;
    st.doc.au = Object.keys(a).length ? a : undefined;
  }, { key: typeof value === "object" ? "au" + key : "" });
}

// Undo keeps `doc.au` too: with the timeline's own list (tools.js) or else in studio.js `shot`.
document.addEventListener("DOMContentLoaded", () => { if (typeof TM !== "undefined" && TM.keep && !TM.keep.includes("au")) TM.keep.push("au"); });
// When a second of the file is heard, in seconds of the item: `srcTime` the other way round.
function auTime(i, s) {
  const t = (s - val(i, "in")) / val(i, "speed");
  if (Math.abs(srcTime(i, t * FPS) - s) < .002) return t;
  let a = -FPS, b = i.len + FPS;   // the speed changes within the clip
  for (let k = 0; k < 24; k++) { const m = (a + b) / 2; if (srcTime(i, m) < s) a = m; else b = m; }
  return a / FPS;
}

// ---------- how loud is it ----------
const auHeard = new Map();   // file and track -> { v, bad, wait }
function auLoud(path, k = 0) {
  const key = k + path, had = auHeard.get(key);
  if (had) return had.v;
  const a = { v: null, bad: false };
  auHeard.set(key, a);
  a.wait = invoke("project_loud", { path, index: k }).then((v) => { a.v = v?.length ? v : null; a.bad = !a.v; }, (e) => { a.bad = true; uiLog("sound: " + e); }).then(() => { if (st.doc) { auFresh(); stDraw(); tlPictures(); } });
  return null;
}
// The loudness of these tenths of a second, as television and YouTube measure it (BS.1770):
// silence doesn't count, and neither does what is much softer than the rest.
function auGated(v) {
  const mean = (x) => 10 * Math.log10(x.reduce((a, b) => a + 10 ** (b / 10), 0) / x.length), loud = v.filter((x) => x > -70);
  if (!loud.length) return -120;
  const gate = mean(loud) - 10;
  return mean(loud.filter((x) => x > gate));
}
// One number for a whole clip, so its volume never changes halfway. A few seconds of shouting would
// make the talking around it far too soft: what is much louder than the rest counts less. So a shout
// stays louder than the talking; the limiter keeps it from going too far.
function auVoice(v) {
  const all = auGated(v), s = [...v].sort((a, b) => a - b), top = s[Math.floor(s.length * .9)] ?? -120, on = s.filter((x) => x > Math.max(-60, top - 30));
  if (on.length < 10) return all;
  return all - clamp(all - auGated(on.slice(0, Math.ceil(on.length * .7))) - 2, 0, 10);
}
// Of all parts of a file that are in the video together: splitting a clip changes nothing.
let auKnown = new Map();
function auLufs(m) {
  if (auKnown.has(m.path)) return auKnown.get(m.path);
  const v = auLoud(m.path);
  if (!v) return null;
  const parts = [...st.doc.items, ...st.doc.layers].filter((i) => stMedia(i)?.path === m.path).map((i) => [val(i, "in"), srcTime(i, i.len)]);
  const use = v.filter((_, n) => parts.some(([a, b]) => n / 10 - .3 >= a - .05 && n / 10 + .1 <= b + .05)), l = auVoice(use.length ? use : v);
  auKnown.set(m.path, l);
  return l;
}
const auJoins = (i) => i.even ?? (stMedia(i).kind !== "audio" || !!stMedia(i).of);
// What Clipper itself does to an item's volume. The user's own volume comes on top of it.
function auGain(i) {
  const to = AU_LUFS[auNow().level];
  if (to == null) return 1;
  // Music keeps its place: it only goes along with softer or louder.
  if (!auJoins(i)) return i.even === false ? 1 : 10 ** ((to - AU_LUFS.normal) / 20);
  const l = auLufs(stMedia(i));
  return l == null || l < -45 ? 1 : 10 ** (Math.min(20, to - l) / 20);   // nearly silent: only noise would get louder
}
// An item's volume, and its sources' volumes if they aren't all the same.
function auMix(i, live) {
  const m = stMedia(i), split = m.tracks?.length > 1 && /^mix$/i.test(m.tracks[0]);
  const f = split ? m.tracks.slice(1).map((_, k) => au.part(i, k + 1, live)) : [au.part(i, 0, live)];
  let vol = val(i, "vol") * auGain(i), tv = i.tv;
  if (f.every((x) => x === f[0])) vol *= f[0];
  else tv = Object.fromEntries(f.map((x, k) => [k + 1, (i.tv ? i.tv[k + 1] ?? 0 : 1) * x]));
  return { vol: Math.min(10, vol), tv };
}

// ---------- louder and softer along the time ----------
const auCurves = (i) => au.curves.map((f) => f(i)).filter((c) => c?.length);
function auOn(c, t) {
  if (t <= c[0][0]) return c[0][1];
  for (let k = 1; k < c.length; k++) if (t < c[k][0]) { const [a, p] = c[k - 1], [b, q] = c[k]; return p + (q - p) * (t - a) / (b - a); }
  return c[c.length - 1][1];
}
const auAt = (i, local) => auCurves(i).reduce((a, c) => a * auOn(c, local / FPS), 1) ** 2;
// All lines of an item as one, for the export.
function auEnv(i) {
  const v = auCurves(i), end = i.len / FPS + 1;
  if (!v.length) return null;
  const at = [...new Set([-1, end, ...v.flat().map((p) => p[0]).filter((t) => t > -1 && t < end)])].sort((a, b) => a - b), t = [];
  // Two slopes at once make a bend: a few points more.
  at.forEach((a, k) => { t.push(a); if (v.length > 1 && k + 1 < at.length) for (const p of [.25, .5, .75]) t.push(a + (at[k + 1] - a) * p); });
  const all = t.map((x) => [x, v.reduce((a, c) => a * auOn(c, x), 1)]), out = [];
  for (const p of all) {
    const [a, b] = out.slice(-2);
    if (b && Math.abs(a[1] + (p[1] - a[1]) * (b[0] - a[0]) / (p[0] - a[0]) - b[1]) < 1e-4) out.pop();   // on the line already
    out.push(p);
  }
  return out.map((p) => [+p[0].toFixed(4), +p[1].toFixed(4)]);
}
// The copy of the document that render.rs gets: every volume worked out.
async function auExport(data) {
  for (const i of [...st.doc.items, ...st.doc.layers]) { const m = stMedia(i); if (m?.tracks?.length) { auGain(i); auCurves(i); } }
  await Promise.all([...auHeard.values()].map((a) => a.wait));
  for (const i of [...data.items, ...data.layers]) {
    if (!stMedia(i)?.tracks?.length) continue;
    const { vol, tv } = auMix(i), env = auEnv(i);
    i.vol = vol;
    if (tv) i.tv = tv;
    if (env) i.env = env;
  }
}

// ---------- hearing it ----------
let auBus = null;
function auOut() {
  if (auBus || auOut.bad) return auBus;
  try {
    actx = actx || new AudioContext({ sampleRate: 48000 });
    auBus = actx.createGain();
    // Never too loud, as `alimiter` in the export.
    const l = auLimit(actx);
    auBus.connect(l.in); l.out.connect(actx.destination);
    for (const f of au.ends) f(actx, l.out);
  } catch (e) { auOut.bad = true; uiLog("sound: louder than 100% isn't possible here: " + e); }
  return auBus;
}
function auLimit(ctx) {
  const c = ctx.createDynamicsCompressor(), g = ctx.createGain();
  c.threshold.value = -1; c.knee.value = 0; c.ratio.value = 20; c.attack.value = .001; c.release.value = .05;
  g.gain.value = 10 ** (-.95 * .6 / 20);   // it makes everything a little louder by itself
  c.connect(g);
  return { in: c, out: g };
}
// A <video> or <audio> as loud as x (1 = as recorded). False: only its own volume is possible.
function auPlay(v, x) {
  x = clamp(x, 0, 10);
  if (st.playing) au.beat();
  if (!v.gain && !v.plain && v.el.crossOrigin && auOut()) {
    try { v.gain = actx.createGain(); v.gain.gain.value = v.x = x; v.el.goal = v.el.goAt = v.el.ahead = null; actx.createMediaElementSource(v.el).connect(v.gain).connect(auBus); }
    catch (e) { v.gain = null; v.plain = true; uiLog("sound: " + e); }
  }
  if (!v.gain) return false;
  v.el.volume = 1;
  if (v.x !== x) v.gain.gain.setTargetAtTime(v.x = x, actx.currentTime, .008);   // no crackle while it changes
  return true;
}

// ---------- the wave on a clip ----------
// Drawn as loud as it will sound: after "equally loud" the waves are equally high.
const auPeaks = new Map();
function auPeaksOf(file) {
  if (auPeaks.has(file)) return auPeaks.get(file);
  auPeaks.set(file, null);
  const p = new Image();
  p.crossOrigin = "anonymous";
  p.onload = () => {
    try {
      const c = mk("canvas"), g = c.getContext("2d", { willReadFrequently: true }), w = c.width = p.naturalWidth, h = c.height = p.naturalHeight;
      g.drawImage(p, 0, 0);
      const d = g.getImageData(0, 0, w, h).data, v = new Float32Array(w);
      for (let x = 0; x < w; x++) { let n = 0; for (let y = 0; y < h; y++) if (d[(y * w + x) * 4 + 3] > 127) n++; v[x] = n / h; }
      auPeaks.set(file, v);
    } catch (e) { auPeaks.set(file, false); uiLog("sound: wave: " + e); }
    tlPictures();
  };
  p.onerror = () => { auPeaks.set(file, false); tlPictures(); };
  p.src = convertFileSrc(file);
  return null;
}
function auWave(box, i, file, per, from, to, wide) {
  const m = stMedia(i), v = auPeaksOf(file);
  let c = box.firstElementChild;
  if (!v) {
    c?.remove();
    if (v === false) box.style.cssText = `background-image:url("${convertFileSrc(file)}");background-size:${m.dur * per}px 100%;background-position:${-val(i, "in") * per}px 0`;
    return;
  }
  const a = Math.max(0, Math.floor(from / 128) * 128), w = Math.ceil(Math.min(wide, Math.ceil(to / 128) * 128) - a), h = box.clientHeight, { vol } = auMix(i), lines = auCurves(i);
  if (w <= 0 || !h) return;
  const color = getComputedStyle(box).color, d = devicePixelRatio || 1, key = [file, a, w, h, per, d, color, val(i, "in"), srcTime(i, i.len / 2), vol, val(i, "fin"), val(i, "fout"), i.len, JSON.stringify(lines)].join();
  if (c && box.drawn === key) return;
  box.drawn = key;
  if (!c) box.append(c = mk("canvas"));
  c.width = w * d; c.height = h * d; c.style.left = a + "px"; c.style.width = w + "px";
  const g = c.getContext("2d"), col = m.dur / v.length;
  g.scale(d, d); g.fillStyle = color; g.beginPath(); g.moveTo(0, h);
  for (let x = 0; x <= w; x++) {
    const f = (a + x) / st.pps, n = srcTime(i, f) / col, to = srcTime(i, f + 1 / st.pps) / col;
    let q = 0;
    for (let k = Math.floor(n); k < Math.max(to, Math.floor(n) + 1); k++) q = Math.max(q, v[k] || 0);
    const k = Math.sqrt(vol * fadeAt(i.len, val(i, "fin"), val(i, "fout"), f)) * lines.reduce((s, l) => s * auOn(l, f / FPS), 1);
    g.lineTo(x, h - Math.max(q ? 1 : 0, Math.min(1, q * k) * h));
  }
  g.lineTo(w, h); g.fill();
}

// ---------- the Sound tab, and Sound on the right ----------
let auSoon = 0;
auDrawTab.on = false;
// Something changed: work out the loudness again and show it.
function auFresh() {
  auKnown = new Map();
  cancelAnimationFrame(auSoon);
  auSoon = requestAnimationFrame(auDrawTab);
}
const auBlocks = (first) => au.tabs.filter((b) => b.at < 0 === first).sort((a, b) => a.at - b.at).map((b) => {
  const e = b.make();
  if (e) e.dataset.au = b.at;
  return e;
}).filter(Boolean);
const auPanel = (files) => [...auBlocks(true), ...files, ...auBlocks(false)];
function auDrawTab() {
  const p = $("st-panel"), on = document.activeElement;
  if (document.body.classList.toggle("au-on", !!st.doc && st.tab === "sound") !== auDrawTab.on) { auDrawTab.on = !auDrawTab.on; tlPictures(); }
  if (!st.doc || st.tab !== "sound" || p.contains(on) && on.type === "range") return;
  const key = p.contains(on) && on.dataset.k, was = [...p.querySelectorAll("[data-au]")], files = [...p.children].filter((e) => !e.dataset.au);
  if (!was.length && !au.tabs.length) return;
  const first = auBlocks(true), rest = auBlocks(false);
  was.forEach((e) => e.remove());
  p.prepend(...first); p.append(...rest);
  if (files.length && key) p.querySelector(`[data-k="${key}"]`)?.focus({ preventScroll: true });
}
// Chips that keep the keyboard's place when the tab is drawn again.
function auChips(name, opts, now, pick) {
  const row = chips("", opts, now, pick);
  row.classList.add("au-chips"); row.setAttribute("role", "group"); row.setAttribute("aria-label", name);
  row.querySelectorAll("button").forEach((b, n) => { b.dataset.k = name + n; });
  return row;
}
au.tabs.push({ at: -1, make() {
  const { level } = auNow(), clips = [...st.doc.items, ...st.doc.layers].filter((i) => stMedia(i)?.tracks?.length && !stMedia(i).gone && auJoins(i));
  const files = [...new Set(clips.map((i) => stMedia(i).path))], left = level ? files.filter((f) => !auHeard.get("0" + f)?.v && !auHeard.get("0" + f)?.bad).length : 0;
  const say = left ? TF("Listening to your clips: {n} of {all}", { n: files.length - left, all: files.length })
    : level && files.some((f) => auHeard.get("0" + f)?.bad) ? T("One of your clips couldn't be measured. It sounds as it was recorded.")
    : { soft: T("Calm, for a quiet video. YouTube doesn't make it louder."), normal: T("Right for YouTube. New clips go along by themselves."), loud: T("Loud, for Discord. YouTube turns this down again.") }[level] || T("Every clip sounds as loud as it was recorded.");
  return block(T("All clips equally loud"), auChips(T("All clips equally loud"), [["", T("Off")], ["soft", T("Soft")], ["normal", T("Normal")], ["loud", T("Loud")]], level || "", (v) => auPut("level", v || null)), mk("p", "hint au-say", say));
} });
// Under Volume, for one item or for all that are selected.
function auExtra(v) {
  const kids = au.extras.sort((a, b) => a.at - b.at).flatMap((x) => x.make(v) || []).filter(Boolean);
  const { level } = auNow(), clips = v.filter((i) => auJoins(i) || i.even === false);
  if (!clips.length) return kids;
  if (!level) return [btn(T("Make all clips equally loud"), () => { auPut("level", "normal"); stTab("sound", true); }, "small"), ...kids];
  const on = clips.every(auJoins) || (clips.some(auJoins) ? null : false), i = clips[0], l = clips.length === 1 && on ? auLufs(stMedia(i)) : null, by = l == null ? null : AU_LUFS[level] - l;
  const row = auChips(T("Sound"), [[true, T("Equally loud")], [false, T("As recorded")]], on, (x) => stEdit(() => { for (const c of clips) if (x) delete c.even; else c.even = false; }));
  const say = by == null ? "" : l < -45 ? T("This is nearly silent, so Clipper leaves it as it is.") : by > 3 ? T("This clip was soft. Clipper makes it louder for you.") : by < -3 ? T("This clip was loud. Clipper makes it softer for you.") : T("This clip was about right already.");
  return [row, say && mk("p", "hint", say), ...kids].filter(Boolean);
}
// Dragging something of a clip's sound on the timeline: live to see and hear, and one step of
// Undo when let go. `move` gets the mouse's event; a click without dragging is a click on the clip.
function auHold(e, el, id, move) {
  if (e.button !== 0 || e.ctrlKey || e.shiftKey) return;   // Ctrl: choose several
  e.stopPropagation(); e.preventDefault();
  const was = shot(), x = e.clientX, y = e.clientY;
  let moved = false;
  el.setPointerCapture(e.pointerId); el.classList.add("held");
  const stop = () => { el.removeEventListener("pointermove", go); el.removeEventListener("pointerup", end); el.removeEventListener("pointercancel", end); el.classList.remove("held"); };
  const go = (v) => {
    if (!moved && Math.abs(v.clientX - x) + Math.abs(v.clientY - y) < 3) return;
    // Sideways on the line: that is moving the clip itself.
    if (!moved && el.classList.contains("hit") && Math.abs(v.clientX - x) > Math.abs(v.clientY - y)) {
      stop(); el.releasePointerCapture(e.pointerId);
      return el.closest(".au-line").dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, cancelable: true, button: 0, buttons: 1, pointerId: e.pointerId, pointerType: e.pointerType, clientX: x, clientY: y }));
    }
    if (!moved) { moved = true; if (!st.sel.has(id)) select(id); }
    move(v); auMark(id); tlPictures();
    if (!st.playing) stDraw();
  };
  const end = (v) => {
    stop();
    if (!moved) { if (v.type === "pointerup") { select(id); if (!st.playing) stSeek(tlFrame(v.clientX)); } return; }
    const now = JSON.parse(shot());
    [st.doc.items, st.doc.layers] = JSON.parse(was);
    if (v.type === "pointerup") stEdit(() => { [st.doc.items, st.doc.layers] = now; }, { anim: false }); else stRefresh(false);
  };
  el.addEventListener("pointermove", go); el.addEventListener("pointerup", end); el.addEventListener("pointercancel", end);
}
function auMark(id) { const e = tlEls.get(id), i = findItem(id); if (e && i) for (const f of au.marks) f(e, i); }
