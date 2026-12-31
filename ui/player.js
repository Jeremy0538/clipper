// The editor's document and its preview (0.10). Every place and length on the timeline is in
// frames, 60 a second. src-tauri/src/render.rs makes the video with the same sums: change the
// two together (fit, zoom, transitions, fades).
//   doc.items   the main track: clips one after another, never a gap
//   doc.layers  texts, photos, videos and sounds on top (`at`, `lane`)
const FPS = 60;
const TEXT_FONTS = ["Poppins", "Archivo Black", "Anton", "Bebas Neue", "Bangers", "Luckiest Guy", "Permanent Marker", "Press Start 2P"];
const OVERLAPS = ["fade", "blur", "slide", "cover", "wipe", "whip", "circle"];
const st = { id: null, doc: null, t: 0, playing: false, sel: new Set(), cut: null, pps: 1.2, undo: [], redo: [], tab: "clips", fresh: new Set() };
const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
const stUid = () => Math.random().toString(36).slice(2, 10);

// ---------- the document ----------
const stMedia = (i) => (i?.m ? st.doc.media[i.m] : null);
const isSound = (l) => stMedia(l)?.kind === "audio";
const ITEM = { in: 0, speed: 1, vol: 1, x: .5, y: .5, s: 1, rot: 0, crop: [0, 0, 0, 0], op: 1, fin: 0, fout: 0 };
const val = (i, k) => i[k] ?? ITEM[k];
function starts() {
  const v = []; let at = 0;
  for (const i of st.doc.items) { v.push(at); at += i.len; }
  v.push(at);
  return v;
}
const mainLen = () => st.doc.items.reduce((a, i) => a + i.len, 0);
const total = () => Math.max(mainLen(), ...st.doc.layers.map((l) => (l.off ? 0 : l.at + l.len)));
const findItem = (id) => st.doc.items.find((i) => i.id === id) || st.doc.layers.find((l) => l.id === id);
const inMain = (id) => st.doc.items.some((i) => i.id === id);
// The transition into item k, as render.rs `trans`: an even length both clips can carry.
function transOf(k) {
  const a = st.doc.items[k - 1], b = st.doc.items[k];
  if (!a || !b?.trans) return null;
  const len = Math.floor(Math.min(b.trans.len, a.len, b.len) / 2) * 2;
  return len >= 2 ? { ...b.trans, len } : null;
}
const overlapOf = (k) => { const t = transOf(k); return t && OVERLAPS.includes(t.kind) ? t.len : 0; };
// How long an item can be with what is left in its file.
function room(i) {
  if (i.still) return 1e7;
  const m = stMedia(i);
  if (!m || m.kind === "image") return 1e7;
  if (i.slow) return Math.max(6, Math.floor(tmLocal({ ...i, len: 1e6 }, m.dur) + .001));
  return Math.max(6, Math.floor((m.dur - val(i, "in")) / val(i, "speed") * FPS + .001));
}

// ---------- text ----------
// Drawn on a canvas in the video's own size; the export uses this very picture.
const textCache = new Map();
function drawText(l) {
  if (l.hide) return hideDraw(l);
  const key = JSON.stringify([l.text, l.font, l.size, l.color, l.line, l.box, l.align, l.x, l.y, l.rot, l.fx?.shadow, l.fx?.glow, st.doc.w, st.doc.h, document.fonts.check(`40px "${l.font}"`)]);
  const had = textCache.get(l.id);
  if (had?.key === key) return had;
  const c = document.createElement("canvas"), g = c.getContext("2d"), H = st.doc.h;
  const px = Math.max(8, l.size * H), font = `${px}px "${l.font}", "Segoe UI", sans-serif`, lh = px * 1.18, edge = l.line ? px * .16 : 0, pad = l.box ? px * .32 : px * .14;
  g.font = font;
  const lines = (l.text || " ").split("\n"), ws = lines.map((x) => g.measureText(x).width);
  const w = Math.max(4, ...ws) + 2 * (edge + pad), h = lines.length * lh + 2 * (edge + pad) - px * .1;
  const a = val(l, "rot") * Math.PI / 180, cw = Math.abs(w * Math.cos(a)) + Math.abs(h * Math.sin(a)), ch = Math.abs(w * Math.sin(a)) + Math.abs(h * Math.cos(a));
  // Room around it for the shadow and the glow.
  const more = Math.ceil(px * Math.max(l.fx?.shadow ? .3 : 0, l.fx?.glow ? .9 : 0)) * 2;
  c.width = Math.ceil(cw / 2) * 2 + more; c.height = Math.ceil(ch / 2) * 2 + more;
  g.translate(c.width / 2, c.height / 2); g.rotate(a);
  const back = () => { if (l.box) { g.fillStyle = l.box; g.beginPath(); g.roundRect(-w / 2, -h / 2, w, h, px * .22); g.fill(); } };
  g.font = font; g.textBaseline = "middle"; g.lineJoin = "round";
  const words = () => lines.forEach((x, k) => {
    const lx = l.align === "left" ? -w / 2 + edge + pad : l.align === "right" ? w / 2 - edge - pad - ws[k] : -ws[k] / 2, ly = -h / 2 + edge + pad + lh * (k + .46);
    if (l.line) { g.strokeStyle = l.line; g.lineWidth = edge * 2; g.strokeText(x, lx, ly); }
    g.fillStyle = l.color; g.fillText(x, lx, ly);
  });
  if (l.fx?.shadow) { g.save(); g.shadowColor = `rgb(0 0 0 / ${Math.min(1, .5 + l.fx.shadow * .5)})`; g.shadowBlur = px * .14; g.shadowOffsetX = g.shadowOffsetY = px * .1 * l.fx.shadow; (l.box ? back : words)(); g.restore(); }
  back();
  if (l.fx?.glow) { g.save(); g.shadowColor = l.color; g.shadowBlur = px * .6 * l.fx.glow; words(); words(); g.restore(); }
  words();
  const r = { key, canvas: c, x: Math.round(l.x * st.doc.w - c.width / 2), y: Math.round(l.y * H - c.height / 2), w: c.width, h: c.height, more };
  textCache.set(l.id, r);
  return r;
}
const loadFonts = () => Promise.all(TEXT_FONTS.map((f) => document.fonts.load(`40px "${f}"`).catch(() => {})));

// ---------- the picture ----------
// One record per thing on screen: wrap (the whole video, zoomed) > el (its place) + veil (fades).
const recs = new Map();
let actx = null;
function recFor(i) {
  let r = recs.get(i.id);
  const m = stMedia(i), kind = m ? m.kind : "text", src = m ? m.path : "";
  if (r && r.src === src && r.kind === kind) return r;
  if (r) dropRec(i.id);
  const wrap = mk("div", "st-w"), veil = mk("div", "st-veil");
  let el = null;
  if (kind === "video" || kind === "audio") { el = document.createElement(kind); loadInto(el, videoSrc(src)); }
  else if (kind === "image") { el = document.createElement("img"); el.src = convertFileSrc(src); el.alt = ""; el.draggable = false; el.onload = el.onerror = () => { if (!st.playing) requestAnimationFrame(stDraw); }; }
  if (el && kind !== "audio") wrap.append(el);
  wrap.append(veil);
  if (kind !== "audio") (inMain(i.id) ? fxBox() : $("st-view")).append(wrap);
  r = { id: i.id, wrap, veil, el, kind, src, tracks: null, gain: null, on: false, seen: false, stale: false, used: 0 };
  if (kind === "video") el.addEventListener("seeked", () => { if (r.stale) r.stale = false; else if (r.on) r.seen = true; });
  recs.set(i.id, r);
  return r;
}
// Is its picture of this moment there? Until then the one before stays on screen: a video that
// still loads is black, and one that waited shows where it was left.
function seen(r) {
  if (r.kind === "image") return r.el.complete;
  if (r.kind !== "video" || r.el.error) return true;
  if (!r.el.seeking && r.el.readyState >= 2) { r.seen = true; r.stale = false; }
  return r.seen;
}
// Out of sight, but kept: scrubbing back over a cut must not load the video again.
const SPARE = 5;
function restRec(r) {
  r.on = r.seen = false;
  for (const el of [r.el, ...[...r.tracks?.values() || []].map((t) => t.el)]) if (el?.pause && !el.paused) el.pause();
}
// With CORS the sound can be made louder than 100 %; without it, it still plays.
function loadInto(el, url) {
  el.preload = "auto"; el.playsInline = true; el.crossOrigin = "anonymous";
  el.addEventListener("error", () => { if (el.crossOrigin && !el.dropped) { el.removeAttribute("crossorigin"); el.src = url; } }, { once: true });
  el.addEventListener("seeked", () => { if (!st.playing) requestAnimationFrame(stDraw); });
  el.addEventListener("loadeddata", () => { if (!st.playing) requestAnimationFrame(stDraw); });
  el.src = url;
}
function dropMedia(el) { if (el && el.pause) { el.dropped = true; el.pause(); el.removeAttribute("src"); el.load(); } }
function dropRec(id) {
  const r = recs.get(id);
  if (!r) return;
  recs.delete(id);
  dropMedia(r.el);
  for (const t of r.tracks?.values() || []) dropMedia(t.el);
  r.wrap.remove();
}
function setVol(v, x) {
  x = clamp(x, 0, 10);
  if (x > 1.001 && !v.gain && v.el.crossOrigin) {
    try {
      actx = actx || new AudioContext();
      v.gain = actx.createGain();
      actx.createMediaElementSource(v.el).connect(v.gain).connect(actx.destination);
    } catch (e) { v.gain = null; uiLog("editor: louder than 100% isn't possible here: " + e); }
  }
  if (v.gain) { v.el.volume = 1; v.gain.gain.value = x; } else v.el.volume = Math.min(1, x);
}

// WebKitGTK (Linux): once its sound goes through Web Audio, a playing video or sound says it is
// 1.02 s (times its speed) further than what is seen and heard, from the start of playing after a
// seek until the next seek. Believing it sent the video back over and over: it crawled.
// Read and set the time of what plays with these two.
const AHEAD = 1.02;
function elNow(el) {
  const raw = el.currentTime;
  if (!window.CLIPPER_MEDIA || el.seeking) return raw;
  const rate = el.playbackRate;
  if (el.ahead == null && !el.paused) {
    el.goal ??= raw; el.goAt ??= performance.now();
    const far = raw - el.goal, could = (performance.now() - el.goAt) / 1000 * rate;
    if (far > could + .6 * rate) el.ahead = true; else if (far > .3 * rate) el.ahead = false;
  }
  if (!el.ahead) return raw;
  // Its clock can also stand still for a second (another clip stopped) while the picture plays on:
  // count on from where it stood.
  const now = performance.now();
  if (el.paused || el.stood?.raw !== raw) el.stood = { raw, at: now };
  const still = (now - el.stood.at) / 1000;
  return raw - AHEAD * rate + (still > .1 && still < 2 ? still * rate : 0);
}
function elGo(el, t) { el.goal = t; el.goAt = el.ahead = el.stood = null; el.currentTime = t; }
// Where an item is in its own time, and where its file should be.
const srcTime = (i, local) => (i.slow ? tmSrc(i, local) : val(i, "in") + local / FPS * val(i, "speed"));
function follow(el, i, local, run) {
  if (i.still) local = run = 0;   // a frozen picture stays at its one moment
  const m = stMedia(i), want = srcTime(i, local), t = clamp(want, 0, Math.max(0, m.dur - .05)), inside = Math.abs(t - want) < .001;
  const rate = clamp(tmSpeed(i, local) * (st.rate || 1), .0625, 16);
  if (el.playbackRate !== rate) el.playbackRate = el.defaultPlaybackRate = rate;
  if (run && inside) {
    if (el.paused) { if (Math.abs(elNow(el) - t) > .05 && !el.seeking) elGo(el, t); el.goal ??= el.currentTime; el.play().catch(() => {}); }
  } else {
    if (!el.paused) el.pause();
    // One jump at a time: "seeked" draws again and goes on to the newest spot.
    if (!el.seeking && Math.abs(el.currentTime - t) > .007) elGo(el, t + .0005);
  }
  return inside;
}
// An item's sound: the clip's own mix, or every source with its own volume.
function sound(r, i, local, run, gain) {
  const m = stMedia(i), { vol: own, tv } = auMix(i, true), vol = own * auAt(i, local) * gain;
  if (!tv) { if (r.tracks) { for (const t of r.tracks.values()) dropMedia(t.el); r.tracks = null; } r.el.muted = vol <= 0; if (!auPlay(r, vol)) setVol(r, vol); return; }
  r.el.muted = true;
  r.tracks = r.tracks || new Map();
  for (const k of Object.keys(tv)) {
    let t = r.tracks.get(k);
    if (!t) {
      t = { el: null, gain: null };
      r.tracks.set(k, t);
      invoke("project_track", { path: m.path, index: +k }).then((f) => { if (recs.get(r.id) === r && r.tracks?.get(k) === t) { t.el = document.createElement("audio"); loadInto(t.el, videoSrc(f)); } }, (e) => uiLog("track: " + e));
    }
    if (!t.el) continue;
    if (!auPlay(t, tv[k] * vol)) setVol(t, tv[k] * vol);
    follow(t.el, i, local, run);
    if (run && Math.abs(elNow(t.el) - elNow(r.el)) > .12 && !t.el.seeking && !r.el.seeking && r.el.readyState > 2) elGo(t.el, elNow(r.el));
  }
}

// The cropped picture's rectangle in the video (render.rs `place`), in px of the video.
function rectOf(i, m = stMedia(i)) {
  const [l, t, r, b] = val(i, "crop"), W = st.doc.w, H = st.doc.h, sw = m.w * Math.max(.02, 1 - l - r), sh = m.h * Math.max(.02, 1 - t - b);
  const f = Math.min(W / sw, H / sh) * val(i, "s"), w = sw * f, h = sh * f;
  return { f, w, h, x: val(i, "x") * W - w / 2, y: val(i, "y") * H - h / 2 };
}
function zoomAt(i, local) {
  for (const z of i.zooms || []) {
    if (local < z.at || local >= z.at + z.len) continue;
    const e = clamp(z.ease, 1, Math.max(1, Math.floor(z.len / 2))), p = clamp(Math.min((local - z.at) / e, (z.at + z.len - local) / e), 0, 1);
    const to = z.to || z, g = clamp((local - z.at) / Math.max(1, z.len - 1), 0, 1), q = g * g * (3 - 2 * g), go = (k) => z[k] + (to[k] - z[k]) * q;
    const k = z.bounce ? 1 + 2.70158 * (p - 1) ** 3 + 1.70158 * (p - 1) ** 2 : p * p * (3 - 2 * p);
    return { s: 1 + (go("s") - 1) * k, x: go("x"), y: go("y") };
  }
  return null;
}
const fadeAt = (len, fin, fout, local) => (fin > 0 ? clamp(local / fin, 0, 1) : 1) * (fout > 0 ? clamp((len - local) / fout, 0, 1) : 1);
// The export zooms first and slides or wipes after that: this cuts the bigger picture off where it leaves the video.
function clipOf(zm, wipe) {
  const { x, y, s } = zm || { x: 0, y: 0, s: 1 }, side = (o, edge) => 100 * (o + (edge - o) / s);
  return zm || wipe ? `inset(${side(y, 0)}% ${100 - side(x, 1)}% ${100 - side(y, 1)}% ${side(x, wipe)}%)` : "";
}

let scale = 1;   // px on screen per px of the video
const pct = (v, of) => (100 * v / of) + "%";
function lay(r, i, local) {
  const W = st.doc.w, H = st.doc.h;
  if (r.kind === "text") {
    const t = drawText(i);
    if (r.el !== t.canvas) { r.el?.remove(); r.el = t.canvas; r.wrap.prepend(r.el); }
    const css = `left:${pct(t.x, W)};top:${pct(t.y, H)};width:${pct(t.w, W)};height:${pct(t.h, H)}`;
    if (r.css !== css || r.of !== r.el) { r.el.style.cssText = r.css = css; r.of = r.el; r.lookKey = ""; }
    if (!i.hide) lookText(r, i);
  } else {
    const m = stMedia(i), [l, t, rr, b] = val(i, "crop"), q = rectOf(i, m), w = m.w * q.f, h = m.h * q.f;
    const css = `left:${pct(q.x - l * w, W)};top:${pct(q.y - t * h, H)};width:${pct(w, W)};height:${pct(h, H)};clip-path:inset(${t * 100}% ${rr * 100}% ${b * 100}% ${l * 100}%${i.frame && !inMain(i.id) ? ` round ${frameRadius(i.frame, q.w, q.h) * scale}px` : ""});`
      + (val(i, "rot") ? `transform-origin:${pct(l * w + q.w / 2, w)} ${pct(t * h + q.h / 2, h)};rotate:${val(i, "rot")}deg` : "");
    if (r.css !== css) r.el.style.cssText = r.css = css;
    window.lookDraw?.(r, i, local);
  }
}

// What there is to see and hear at frame t.
function at(t) {
  const s = starts(), v = [], items = st.doc.items;
  items.forEach((i, k) => {
    const a = overlapOf(k) / 2, b = overlapOf(k + 1) / 2, from = s[k] - a, to = s[k + 1] + b;
    if (t < from || t >= to) return;
    const e = { i, local: t - s[k], main: true, p: 1, kind: null, vol: 1 };
    if (a && t < s[k] + a) { e.kind = items[k].trans.kind; e.p = (t - from) / (2 * a); e.vol = e.p; }
    else if (b && t >= s[k + 1] - b) { e.out = items[k + 1].trans.kind; e.q = (t - s[k + 1] + b) / (2 * b); e.vol = 1 - e.q; }
    v.push(e);
  });
  for (const l of [...st.doc.layers].sort((a, b) => a.lane - b.lane)) if (!l.off && t >= l.at && t < l.at + l.len) v.push({ i: l, local: t - l.at, p: 1, vol: 1 });
  return v;
}
// "Through black" and "flash": half before the cut, half after it.
function veilOf(i, local) {
  const k = st.doc.items.indexOf(i), a = transOf(k), b = transOf(k + 1);
  let c = "#000", p = fadeAt(i.len, val(i, "fin"), val(i, "fout"), local), v = p;
  const half = (x) => (x && FX_DIPS.includes(x.kind) ? x.len / 2 : 0);
  if (half(a)) { const q = clamp(local / half(a), 0, 1); v *= q; if (q < p) { p = q; c = fxColor(a); } }
  if (half(b)) { const q = clamp((i.len - local) / half(b), 0, 1); v *= q; if (q < p) { p = q; c = fxColor(b); } }
  return { c, p, v };
}

let held = null, drawn = 0;   // the main picture last shown
function stDraw() {
  if (!st.doc) return;
  const t = st.t, now = at(Math.floor(t + 1e-6)), run = st.playing, need = new Set(), items = st.doc.items;
  now.forEach((e, z) => {
    const { i } = e, k = e.main ? items.indexOf(i) : -1;
    // A clip that was only split plays on: the same video, no hiccup.
    if (e.main && !recs.has(i.id)) {
      const joins = (a, b, kb) => a && b && a.m === b.m && !overlapOf(kb) && val(a, "speed") === val(b, "speed") && Math.abs(srcTime(a, a.len) - val(b, "in")) < .02;
      const p = joins(items[k - 1], i, k) && recs.has(items[k - 1].id) ? items[k - 1] : joins(i, items[k + 1], k + 1) ? items[k + 1] : null, r = p && recs.get(p.id);
      if (r && r.kind === "video") { recs.delete(p.id); r.id = i.id; recs.set(i.id, r); }
    }
    if (stMedia(i)?.gone) return;
    const r = recFor(i);
    need.add(i.id);
    if (!r.on) { r.on = true; r.stale = r.kind === "video" && r.el.seeking; }
    e.r = r;
    // Selected and not playing: always in full, or a text you just added would still be faded out.
    const fade = e.main ? null : !run && st.sel.has(i.id) ? 1 : fadeAt(i.len, val(i, "fin"), val(i, "fout"), e.local), veil = e.main ? veilOf(i, e.local) : null;
    if (r.kind !== "audio") {
      lay(r, i, e.local);
      const zm = e.main ? zoomAt(i, e.local) : null, w = r.wrap.style;
      w.zIndex = z + 1;
      if (e.main) w.transformOrigin = zm ? `${zm.x * 100}% ${zm.y * 100}%` : "";
      w.scale = zm ? zm.s : "";
      if (!e.main) w.opacity = val(i, "op") * (i.hide ? fade : moveDraw(r, i, e.local, !run && st.sel.has(i.id)));   // of a clip: fxDraw
      r.wrap.classList.toggle("base", !!e.main);
      r.veil.style.background = veil ? veil.c : ""; r.veil.style.opacity = veil ? 1 - veil.p : 0;
      if (!window.fxDraw) w.clipPath = clipOf(zm, e.kind === "wipe" ? 1 - e.p : 0);   // effects.js has a frame for it
    }
    if (r.kind === "video" || r.kind === "audio") {
      e.rec = r;
      follow(r.el, i, e.local, run);
      const has = stMedia(i).tracks?.length;
      if (has) sound(r, i, e.local, run, e.vol * (veil ? veil.v : fade)); else r.el.muted = true;
    }
  });
  fxDraw(now, Math.floor(t + 1e-6));
  // The main picture that was there stays until the new one has something to show.
  const mains = now.filter((e) => e.main && e.r), ready = mains.filter((e) => seen(e.r));
  for (const e of now) if (e.r && e.r.kind !== "audio") e.r.wrap.style.visibility = seen(e.r) ? "visible" : "hidden";
  if (ready.length) held = ready[ready.length - 1].r;
  const hold = mains.length && !ready.length && held && recs.get(held.id) === held ? held : null;
  if (hold) hold.wrap.style.zIndex = 0;
  // What comes next is loaded and waits on its first picture.
  const s = starts(), soon = 2.5 * FPS;
  const next = items.filter((i, k) => s[k] > t && s[k] - t < soon && !(items[k - 1]?.m === i.m && Math.abs(srcTime(items[k - 1], items[k - 1].len) - val(i, "in")) < .02))
    .map((i) => [i, -overlapOf(items.indexOf(i)) / 2]).concat(st.doc.layers.filter((l) => !l.off && l.at > t && l.at - t < soon).map((l) => [l, 0]));
  for (const [i, local] of next) {
    if (need.has(i.id) || stMedia(i)?.gone || need.size > 7) continue;
    const r = recFor(i);
    need.add(i.id);
    r.on = r.seen = false;
    if (r !== hold) r.wrap.style.visibility = "hidden";
    if (r.kind === "video" || r.kind === "audio") follow(r.el, i, local, false);
  }
  drawn++;
  const spare = [];
  for (const r of [...recs.values()]) {
    if (need.has(r.id)) { r.used = drawn; continue; }
    restRec(r);
    if (r === hold) continue;
    r.wrap.style.visibility = "hidden";
    if (r.kind === "video" && (items.some((i) => i.id === r.id) || st.doc.layers.some((l) => l.id === r.id))) spare.push(r); else dropRec(r.id);
  }
  spare.sort((a, b) => b.used - a.used).slice(SPARE).forEach((r) => dropRec(r.id));
  st.now = now;
  stTick();
}

// ---------- playing ----------
// The clock follows the main clip's video, so picture and sound can't drift apart.
let last = 0, stuck = 0, gaveUp = null;   // gaveUp: the clip that never came
function stFrame(ts) {
  if (!st.playing) return;
  const dt = Math.min(100, ts - last) / 1000; last = ts;
  const main = st.now?.find((e) => e.main && e.rec && !e.kind), el = main?.rec.el;
  const ready = el && !el.error && !el.seeking && el.readyState >= 3;
  if (ready) gaveUp = null;
  // A clip that can't be opened doesn't hold up the rest: at most 3 s, once.
  if (el && !ready && !el.error && gaveUp !== main.i.id) { stuck += dt; if (stuck >= 3) gaveUp = main.i.id; $("st-play").classList.toggle("waiting", stuck > .3); }
  else {
    stuck = 0; $("st-play").classList.remove("waiting");
    st.t += dt * FPS * (st.rate || 1);
    if (ready && !el.paused) {
      const err = (main.i.slow ? tmLocal(main.i, elNow(el)) : (elNow(el) - val(main.i, "in")) / val(main.i, "speed") * FPS) - (st.t - starts()[st.doc.items.indexOf(main.i)]);
      if (Math.abs(err) > 45) elGo(el, srcTime(main.i, st.t - starts()[st.doc.items.indexOf(main.i)]));
      else if (Math.abs(err) > 1.5) st.t += err * .25;
    }
    for (const e of st.now || []) {
      if (e.main || !e.rec || e.rec.el.seeking || e.rec.el.paused) continue;
      const want = srcTime(e.i, st.t - e.i.at);
      if (Math.abs(elNow(e.rec.el) - want) > .15) elGo(e.rec.el, want);
    }
  }
  if (st.t >= total()) { st.t = Math.max(0, total() - 1); return stPause(); }
  stDraw();
  requestAnimationFrame(stFrame);
}
function stPlay() {
  if (!st.doc || !total()) return;
  if (st.t >= total() - 2) st.t = 0;
  st.playing = true; last = performance.now(); stuck = 0; gaveUp = null;
  clearTimeout(actxRest);
  actx?.resume();
  $("st-play").classList.add("playing"); $("st-play").title = T("Pause (Space)");
  stDraw();
  requestAnimationFrame(stFrame);
}
let actxRest = 0;
const stQuiet = () => { clearTimeout(actxRest); actxRest = setTimeout(() => actx?.suspend(), 400); };   // lets go of the sound output
function stPause() {
  st.stopAt = null;   // only for the look at a new transition
  if (!st.playing) return;
  st.playing = false; st.rate = 1;
  stQuiet();
  st.t = Math.round(st.t);
  $("st-play").classList.remove("playing", "waiting"); $("st-play").title = T("Play (Space)");
  stDraw();
}
function stSeek(t) {
  st.t = clamp(Math.round(t), 0, Math.max(0, total() - 1));
  stDraw();
}
function stClosePlayer() {
  st.playing = false;
  stQuiet();
  for (const id of [...recs.keys()]) dropRec(id);
  textCache.clear(); st.now = null;
}
// The stage keeps the video's shape in whatever room there is.
function stFit() {
  if (!st.doc) return;
  const box = $("st-stage"), w = box.clientWidth, h = box.clientHeight;
  if (!w || !h) return;
  const k = Math.min(w / st.doc.w, h / st.doc.h);
  scale = k;
  $("st-frame").style.width = Math.floor(st.doc.w * k) + "px"; $("st-frame").style.height = Math.floor(st.doc.h * k) + "px";
  stTick();
}
new ResizeObserver(stFit).observe($("st-stage"));
