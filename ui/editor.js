// Clip editor: trim (timeline handles, I/O), per-track volume preview via
// WebAudio (tracks decoded from bytes the app hands over, so gain > 100% works; those of a
// long recording play from their file instead, decoded they'd take gigabytes),
// export through the app (ffmpeg). Loaded after main.js and uses its helpers.
const ed = { info: null, start: 0, end: 0, tracks: [], ctx: null, playingFrom: null, busy: false, opening: 0,
  // The clip split into parts; a part with keep=false is cut out on save.
  segs: [], undo: [], redo: [], rate: 1, view: { a: 0, b: 1 } };
const edv = $("ed-video");
// Dragging works like in other video editors: one surface (#ed-scrub, a canvas) that is never empty.
// WebKit on Linux shows a black video during every seek, so the video itself is covered from the first
// move until its frame is there. The canvas shows the clip's scrub pictures (editor.rs dense_thumbs, one
// per pixel or two of the timeline) and the exact frame once the mouse rests; zoomed in further than the
// pictures go, or while they are still being made, the video's own frames as they land.
function thumbAt(t) {
  const th = ed.info?.thumbs || [];
  if (!th.length) return null;
  let lo = 0, hi = th.length - 1;
  while (lo < hi) { const mid = (lo + hi + 1) >> 1; if (th[mid][0] <= t) lo = mid; else hi = mid - 1; }
  return th[lo][1];
}
const SCRUB_FAR = 0.75;   // s between the shown frame and the cursor before a coarse picture fills in
const SCRUB_PX = 8;       // pictures this close together on the timeline are enough while dragging
const SCRUB_REST = 90;    // ms without a move before the exact frame is fetched
// want: the picture to show next; at: the time of what is painted; seq: +1 when the video painted,
// so a picture that was still loading doesn't go over it.
const scrub = { want: null, busy: false, at: 0, seq: 0, got: new Map(), drag: false, wait: false, rest: 0, off: 0 };
const scrubOn = () => $("ed-scrub").classList.contains("on");
const bigOf = (f) => f.replace(/d(\d{5}\.jpg)$/, "s$1");   // a keyframe picture has no bigger one
function scrubPaint(src, at) {
  const c = $("ed-scrub"), w = Math.min(edv.videoWidth, Math.ceil(edv.clientWidth * devicePixelRatio)), h = Math.round(w * edv.videoHeight / edv.videoWidth);
  if (!w || !h) return false;
  if (c.width !== w || c.height !== h) { c.width = w; c.height = h; }
  c.getContext("2d").drawImage(src, 0, 0, w, h);
  scrub.at = at;
  return true;
}
// The frame on screen, over the video, before that starts a seek.
function scrubCover() {
  clearTimeout(scrub.off);
  if (scrubOn() || edv.readyState < 2 || edv.seeking || !scrubPaint(edv, edv.currentTime)) return false;
  $("ed-scrub").classList.add("on");
  return true;
}
function scrubOff() {
  clearTimeout(scrub.rest); clearTimeout(scrub.off);
  scrub.want = null; scrub.drag = false; scrub.seq++;
  $("ed-scrub").classList.remove("on");
}
const scrubFine = () => { const n = ed.info.thumbs?.length; return n > 1 && ed.info.duration / n / span() * tl().clientWidth <= SCRUB_PX; };
function preview(t) {
  scrub.drag = true;
  scrubCover();
  clearTimeout(scrub.rest);
  const f = thumbAt(t);
  if (scrubFine()) {
    ed.shownTime = t;
    scrubShow(f, t);
    scrub.rest = setTimeout(() => { if (ed.info && scrub.drag) seekTo(t); }, SCRUB_REST);
  } else {
    if (f && Math.abs(scrub.at - t) > SCRUB_FAR) scrubShow(f, t);
    seekTo(t);
  }
}
function scrubShow(f, t) {
  scrub.want = [bigOf(f), t];
  if (!scrub.busy) scrubNext();
}
// One picture loads at a time, then the newest wanted; the one before stays until then.
async function scrubNext() {
  scrub.busy = true;
  while (scrub.want) {
    const [f, t] = scrub.want, seq = scrub.seq, had = scrub.got.get(f), img = had || new Image();
    scrub.want = null;
    if (!had) {
      img.src = convertFileSrc(f);
      try { await img.decode(); } catch { continue; }
      scrub.got.set(f, img);
      if (scrub.got.size > 40) scrub.got.delete(scrub.got.keys().next().value);
    }
    if (seq === scrub.seq && scrubOn()) scrubPaint(img, t);
  }
  scrub.busy = false;
}
function endPreview() {
  edDraw();
  if (!scrub.drag) return;
  scrub.drag = false;
  clearTimeout(scrub.rest);
  if (ed.shownTime == null) scrubDone(); else seekTo(ed.shownTime);
}
// The video has the right frame: a moment later (it is still black right after a seek) it shows itself.
function scrubDone() {
  clearTimeout(scrub.off);
  scrub.off = setTimeout(() => { if (!edv.seeking && !scrub.wait && !scrub.drag) scrubOff(); }, 120);
}

// Seeking a big clip is slow: never queue seeks. While one runs, remember only
// the latest wanted time and jump there when it finishes.
let seekWanted = null;
function seekTo(t) {
  ed.shownTime = t;
  edDraw();
  if (edv.seeking || scrub.wait) { seekWanted = t; return; }
  if (scrubCover()) {   // the cover must be on screen before the video goes black
    scrub.wait = true;
    seekWanted = t;
    requestAnimationFrame(() => requestAnimationFrame(() => {
      scrub.wait = false;
      const to = seekWanted; seekWanted = null;
      if (to !== null) edv.currentTime = to + 0.0005;
    }));
    return;
  }
  edv.currentTime = t + 0.0005;   // a hair past the frame's start, or the frame before may show
}
// A jump of the player itself (back to the start, over a cut).
function jumpTo(t) { scrubCover(); edv.currentTime = t; }
edv.addEventListener("seeked", () => {
  const at = edv.currentTime, to = ed.shownTime ?? at;
  // Never back in time: only when it is nearer to the mouse than what is shown.
  if (scrubOn() && Math.abs(at - to) <= Math.abs(scrub.at - to) + 0.001) { scrub.seq++; scrub.want = null; scrubPaint(edv, at); }
  if (seekWanted !== null) {
    const t = seekWanted; seekWanted = null;
    edv.currentTime = t + 0.0005;
  } else if (!scrub.drag) {
    ed.shownTime = null;
    scrubDone();
  }
});
// m:ss.cc, rounded to hundredths first: 119.997 s is "2:00.00", not "1:60.00".
const fmtT = (s) => { const t = Math.round(s * 100) / 100; return `${Math.floor(t / 60)}:${(t % 60).toFixed(2).padStart(5, "0")}`; };
// Every edit lands on a frame: times are whole frames (frame k starts at k / fps).
const fps = () => ed.info?.fps || 60;
const snap = (t) => Math.max(0, Math.min(ed.info.duration, Math.round(t * fps()) / fps()));
const TRIM_MIN = 0.1;   // shortest trim, seconds

// ---------- timeline view: zoom and scroll ----------
// ed.view = the part of the clip the timeline shows, in seconds. Zoomed all the way
// in, a frame is ~24 px wide; zoomed out, the whole clip.
const tl = () => $("ed-timeline");
const span = () => ed.view.b - ed.view.a;
const minSpan = () => Math.min(ed.info.duration, Math.max(0.25, tl().clientWidth / (24 * fps())));
function setView(a, s) {
  const d = ed.info.duration;
  s = Math.max(minSpan(), Math.min(d, s));
  a = Math.max(0, Math.min(d - s, a));
  ed.view = { a, b: a + s };
}
// Zoom by `f` (>1 = in) keeping time `t` at the same place on screen.
function zoomBy(f, t = null) {
  if (!ed.info) return;
  if (t == null) { const now = edNow(); t = now >= ed.view.a && now <= ed.view.b ? now : (ed.view.a + ed.view.b) / 2; }
  const frac = (t - ed.view.a) / span();
  const s = span() / f;
  setView(t - frac * s, s);
  renderTimeline();
}
const zoomFit = () => { if (ed.info) { setView(0, ed.info.duration); renderTimeline(); } };
const tlPct = (t) => (100 * (t - ed.view.a) / span()) + "%";

// Linux: the library stays laid out behind the editor, out of sight. Laying out all its cards
// again when the editor closed held up the page for a moment.
function keepLibrary(name) {
  const v = $("view-clips");
  if (!window.CLIPPER_MEDIA) return;
  if (name !== "editor") return v.classList.remove("under");
  v.classList.remove("at-once");
  if (v.classList.contains("hidden")) return;
  const r = v.getBoundingClientRect();
  v.style.setProperty("--under", `${r.top}px auto auto ${r.left}px`); v.style.setProperty("--uw", r.width + "px"); v.style.setProperty("--uh", r.height + "px");
  v.classList.add("under");
}
function showView(name) {
  if (name === "clips") name = homeView();
  keepLibrary(name);
  document.querySelectorAll(".tab").forEach((t) => t.classList.toggle("active", t.dataset.view === name));
  document.querySelectorAll(".view").forEach((v) => v.classList.toggle("hidden", v.id !== "view-" + name));
}

// Clicking a clip opens it here, paused on the first frame: playing is up to the user.
// The shortcut list stays folded unless the user opened it (remembered).
$("ed-keys-box").open = localStorage.getItem("ed-keys-open") === "1";
$("ed-keys-box").addEventListener("toggle", () => localStorage.setItem("ed-keys-open", $("ed-keys-box").open ? "1" : "0"));

async function openEditor(c) {
  // Each open gets a number; an older open that is still loading stops as soon
  // as it sees a newer one, so tracks of two clips never get mixed.
  const gen = ++ed.opening;
  ed.from = ed.was = null;
  ed.clip = c;   // the library entry (its star moves to the edited copy when the original goes)
  const stale = () => gen !== ed.opening;
  showView("editor");
  sendPaint($("view-editor"), c.path);
  $("ed-title").textContent = shortName(c.name);
  $("ed-title").title = c.name;
  syncNav();
  edv.pause();   // switching clips: stop the old one while the new one loads
  $("ed-status").textContent = "";   // no "Opening…" flash while switching
  slideIn(edv, ed.slideDir || 0); ed.slideDir = 0;
  $("ed-tracks").replaceChildren();
  closeMixer();
  $("ed-audio").disabled = true;
  $("ed-export").disabled = true;
  // Everything at once: the video, the sound and the timeline's pictures don't wait for each other.
  stopAudio(); dropTracks();
  scrubOff(); scrub.got.clear(); seekWanted = null;
  edv.defaultPlaybackRate = ed.rate;   // a new source resets playbackRate to this one: set both
  edv.src = videoSrc(c.path);
  edv.playbackRate = ed.rate;
  showPaused();   // a new source drops the "pause" event still waiting: the button said "playing"
  const camera = clipCamOpen(c.path, stale);
  try {
    const info = await invoke("editor_open", { path: c.path });
    if (stale()) return;
    stopAudio();
    ed.info = info; ed.start = 0; ed.end = info.duration;
    ed.view = { a: 0, b: info.duration }; ed.peaks = null; ed.drawKey = null;
    ed.segs = [{ a: 0, b: info.duration, keep: true }]; ed.undo = []; ed.redo = [];
    const parts = quickParts();
    renderTimeline();
    loadStrip(info);
    ed.ctx = ed.ctx || new AudioContext();
    const long = info.duration * info.sources.length > LONG;
    const tracks = await Promise.all(info.sources.map(async (s) => {
      if (long) return fileTrack(s);
      const buf = await ed.ctx.decodeAudioData(await invoke("editor_track", { path: info.path, index: s.index }));
      return { s, buf, gain: ed.ctx.createGain(), node: null };
    }));
    if (stale()) { for (const t of tracks) dropMedia(t.el); return; }
    // Connected only now: a stale open (newer clip took over) leaves nothing
    // attached to the speakers.
    if (ed.out?.context !== ed.ctx) { ed.out = ed.ctx.createGain(); ed.out.connect(ed.ctx.destination); }   // the fade's volume
    for (const t of tracks) t.gain.connect(ed.out);
    ed.tracks = tracks;
    makePeaks(info); ed.drawKey = null;
    renderTracks();
    renderTimeline();
    if (edv.paused) stopAudio(); else if (edv.readyState >= 3) startAudio();   // already playing: the sound joins in
    await camera;
    if (stale()) return;
    ed.was = { ...quickNow(), parts };   // ownvideos.js: what was changed here goes along to the big editor
    $("ed-status").textContent = "";
    $("ed-export").disabled = false;
  } catch (err) {
    if (stale()) return;   // a newer clip took over; its own open reports its errors
    $("ed-status").textContent = String(err); uiLog("editor open failed: " + err);
  }
}

// The timeline's pictures: one a second first (or all of them, kept from an earlier time).
function loadStrip(info) {
  invoke("editor_thumbs").then((th) => {
    if (ed.info !== info) return;
    info.thumbs = th;
    ed.drawKey = null; edDraw();   // the filmstrip can show now
    for (let i = 0, n = Math.max(1, th.length / 150); i < th.length; i += n) thumbImg(th[Math.floor(i)][1]);   // load them all (the cache serves scrubbing too)
    // Then about 900 for scrubbing and a closer filmstrip (loaded when shown, not all at once).
    return invoke("editor_thumbs_dense").then((dense) => {
      if (ed.info !== info || dense.length <= th.length) return;
      info.thumbs = dense;
      ed.drawKey = null; edDraw();
    });
  }).catch((e) => { if (e !== "stopped") uiLog("scrub images: " + e); });
}

// Clips from 0.5.7–0.6.4 named the "Everything except my music" track like this; it didn't fit.
// Track names come from the clip (OBS writes them); the ones Clipper uses are shown translated.
const TRACK_NAMES = [K("Mix"), K("Game"), K("Discord"), K("Mic"), K("Game & apps")];
const trackName = (n) => { n = n === "Sound (no music)" ? "Game & apps" : n; return TRACK_NAMES.includes(n) ? T(n, "track") : n; };
function renderTracks() {
  // One row per track in the mixer: name | slider | percent.
  $("ed-tracks").replaceChildren(...ed.tracks.map((t) => {
    const row = document.createElement("div"); row.className = "track";
    const name = document.createElement("b"); name.textContent = name.title = trackName(t.s.name);
    const r = document.createElement("input");
    r.dataset.max = 500;   // 100 % = as recorded; past the tick it boosts
    r.setAttribute("aria-label", TF("{track} volume", { track: trackName(t.s.name) }));
    const out = document.createElement("output");
    volInit(r, (v) => { t.gain.gain.value = v / 100; plainVolume(); syncAudioDot(); });
    row.append(name, r, out);
    volSet(r, Math.round(t.gain.gain.value * 100));
    return row;
  }));
  $("ed-audio").disabled = !ed.tracks.length;
  syncAudioDot();
}
// The Audio button shows a dot while a track isn't at 100 %.
function syncAudioDot() {
  $("ed-audio").querySelector(".mix-dot").hidden = ed.tracks.every((t) => Math.abs(t.gain.gain.value - 1) < 0.001);
}
// The mixer opens above the Audio button (the video is above it, the page
// bottom below), centred on it and kept inside the window.
function openMixer() {
  const m = $("ed-mixer"), b = $("ed-audio");
  if (!m.classList.contains("hidden")) return closeMixer();
  m.classList.remove("hidden");
  const r = b.getBoundingClientRect(), w = m.getBoundingClientRect();
  m.style.left = `${Math.max(8, Math.min(r.left + r.width / 2 - w.width / 2, innerWidth - w.width - 8))}px`;
  m.style.top = `${Math.max(8, r.top - w.height - 8)}px`;
  b.classList.add("open"); b.setAttribute("aria-expanded", "true");
}
function closeMixer() {
  if ($("ed-mixer").classList.contains("hidden")) return false;
  $("ed-mixer").classList.add("hidden");
  $("ed-audio").classList.remove("open"); $("ed-audio").setAttribute("aria-expanded", "false");
  return true;
}
$("ed-audio").onclick = (e) => { e.stopPropagation(); openMixer(); };
$("ed-mix-reset").onclick = () => {
  for (const [i, r] of [...$("ed-tracks").querySelectorAll("input")].entries()) { volSet(r, 100); ed.tracks[i].gain.gain.value = 1; }
  syncAudioDot();
};
document.addEventListener("pointerdown", (e) => { if (!e.target.closest?.("#ed-mixer, #ed-audio")) closeMixer(); });

// --- audio follows the (muted) video ---
const LONG = 600;   // seconds of sound, all tracks together: decoded, 600 s is about 230 MB
function fileTrack(s) {
  const el = document.createElement("audio"), gain = ed.ctx.createGain();
  el.crossOrigin = "anonymous"; el.preload = "auto"; el.preservesPitch = false;   // as a decoded track sounds
  el.src = videoSrc(s.file);
  ed.ctx.createMediaElementSource(el).connect(gain);
  return { s, el, gain, node: null };
}
// WebKitGTK plays sound that goes through Web Audio at normal speed, whatever the rate: another
// speed plays from a second element without it (no louder than 100 %, only while previewing).
function playerOf(t) {
  if (!window.CLIPPER_MEDIA || ed.rate === 1) return t.el;
  if (!t.plain) { t.plain = document.createElement("audio"); t.plain.preload = "auto"; t.plain.preservesPitch = false; t.plain.src = videoSrc(t.s.file); }
  return t.plain;
}
function plainVolume() { for (const t of ed.tracks) if (t.plain) t.plain.volume = Math.max(0, Math.min(1, t.gain.gain.value * (ed.faded ?? 1))); }
let audioRest = 0;
function stopAudio() {
  for (const t of ed.tracks) { try { t.node?.stop(); } catch {} t.node = null; t.el?.pause(); t.plain?.pause(); }
  ed.playingFrom = null;
  // Nothing plays: let go of the sound output, it kept running for as long as Clipper was open.
  clearTimeout(audioRest);
  if (ed.ctx?.state === "running") audioRest = setTimeout(() => { if (edv.paused) ed.ctx.suspend(); }, 400);
}
function startAudio() {
  stopAudio();
  clearTimeout(audioRest);
  if (!ed.ctx) return;
  // Asleep: the sound starts once the output runs, at the spot the picture has by then.
  if (ed.ctx.state !== "running") {
    ed.ctx.resume().then(() => { if (!edv.paused && ed.ctx.state === "running") startAudio(); }, (e) => uiLog("editor sound: " + e));
    return;
  }
  const at = edv.currentTime;
  for (const t of ed.tracks) {
    if (t.el) {
      const el = playerOf(t);
      plainVolume();
      el.defaultPlaybackRate = el.playbackRate = ed.rate; el.currentTime = at;
      el.play().catch((e) => { if (e.name !== "AbortError") uiLog("editor sound: " + e); });   // AbortError = paused again before it began
      continue;
    }
    const n = ed.ctx.createBufferSource();
    n.buffer = t.buf;
    n.playbackRate.value = ed.rate;
    n.connect(t.gain);
    n.start(0, Math.min(at, t.buf.duration));
    t.node = n;
  }
  ed.playingFrom = { video: at, ctx: ed.ctx.currentTime };
}
// The sound (Web Audio) starts when the picture really moves ("playing"), not at "play":
// the first play of a big clip waits for the video to load, and the sound ran ahead of a
// frozen picture. While it waits, the button shows that it is loading.
edv.onplay = () => { $("ed-play").classList.add("playing"); $("ed-play").title = T("Pause (Space)"); };
edv.addEventListener("playing", () => { $("ed-play").classList.remove("waiting"); if (!edv.paused) startAudio(); });
edv.addEventListener("waiting", () => { if (!edv.paused) { $("ed-play").classList.add("waiting"); stopAudio(); } });
const showPaused = () => { $("ed-play").classList.remove("playing", "waiting"); $("ed-play").title = T("Play (Space)"); };
edv.onpause = () => { showPaused(); stopAudio(); };
edv.addEventListener("play", scrubOff);
edv.onseeked = () => { if (!edv.paused && edv.readyState >= 3) startAudio(); renderTimeline(); };
setInterval(() => {   // drift correction
  if (edv.paused || !ed.playingFrom) return;
  if (ed.tracks[0]?.el) {
    const els = ed.tracks.map(playerOf);
    if (edv.seeking || els.some((el) => el.seeking || el.readyState < 3)) return;
    // WebKitGTK says these are a second further than what is heard (what it has ready for Web
    // Audio), always the same amount: only a change in the difference is drift.
    const off = els.map((el) => (el.currentTime - edv.currentTime) / ed.rate), from = window.CLIPPER_MEDIA ? (ed.playingFrom.off ??= off) : off.map(() => 0);
    if (off.some((o, i) => Math.abs(o - from[i]) > 0.12)) startAudio();
    return;
  }
  const audioPos = ed.playingFrom.video + (ed.ctx.currentTime - ed.playingFrom.ctx) * ed.rate;
  if (Math.abs(audioPos - edv.currentTime) > 0.12) startAudio();
}, 500);

// Draws the editor on the next frame, and on every frame while it plays. Paused, nothing moves by
// itself: whatever changes something calls this (drawing on every frame took most of a core).
let edFrame = 0;
function edDraw() { edFrame ||= requestAnimationFrame(tick); }
function tick() {
  edFrame = 0;
  if (!ed.info || $("view-editor").classList.contains("hidden")) return;
  if (!edv.paused && edv.currentTime >= ed.end) { edv.pause(); jumpTo(ed.start); }
  else if (!edv.paused && !edv.seeking) {   // jump over parts that are cut out
    const s = segAt(edv.currentTime);
    if (s && !s.keep) { if (s.b >= ed.end) { edv.pause(); jumpTo(ed.start); } else jumpTo(s.b); }
  }
  showFade();
  renderTimeline();
  ecFollow();
  if (!edv.paused) edDraw();
}
for (const e of ["play", "playing", "pause", "seeking", "seeked", "timeupdate", "loadedmetadata", "loadeddata", "canplay", "ratechange"]) edv.addEventListener(e, edDraw);
for (const e of ["pointerdown", "pointerup", "keydown", "input", "change", "resize"]) addEventListener(e, edDraw, true);
// Shown again, and another theme (the colours of the ruler and the wave).
new MutationObserver(edDraw).observe($("view-editor"), { attributes: true, attributeFilter: ["class"] });
new MutationObserver(edDraw).observe(document.documentElement, { attributes: true });

// A clip saved with a fade knows it (tag in the file): an end that still has
// its fade isn't faded again, and the switch says so.
function fadeNote() {
  const i = ed.info, parts = keptParts().map(([a, b]) => [Math.max(a, ed.start), Math.min(b, ed.end)]).filter(([a, b]) => b > a);
  const first = parts.length ? parts[0][0] : ed.start, last = parts.length ? parts[parts.length - 1][1] : ed.end;
  const kin = !!i && i.fade_in > 0 && first < i.fade_in, kout = !!i && i.fade_out > 0 && last > i.duration - i.fade_out;
  return kin && kout ? T("Already fades in and out: it isn't faded twice.")
    : kin ? T("Already fades in: only the end gets a fade.")
    : kout ? T("Already fades out: only the start gets a fade.") : "";
}
// How visible the finished clip is at a moment of this one (1 = fully), the same sum as
// editor.rs: the fades count over what is kept, and an end with its own fade gets no second one.
function fadeLevel(t) {
  if (!$("ed-fade").checked) return 1;
  const i = ed.info, parts = (ed.segs.length ? keptParts() : [[ed.start, ed.end]]).map(([a, b]) => [Math.max(a, ed.start), Math.min(b, ed.end)]).filter(([a, b]) => b > a);
  if (!parts.length) return 1;
  const len = parts.reduce((n, [a, b]) => n + b - a, 0), fade = Math.min(0.5, len / 3);
  const at = parts.reduce((n, [a, b]) => n + Math.max(0, Math.min(t, b) - a), 0);
  const fin = i.fade_in > 0 && parts[0][0] < i.fade_in ? 1 : at / fade;
  const fout = i.fade_out > 0 && parts[parts.length - 1][1] > i.duration - i.fade_out ? 1 : (len - at) / fade;
  return Math.max(0, Math.min(1, fin, fout));
}
// Playing shows and plays the fade; a paused picture stays whole, or the first frame would be black while trimming.
function showFade() {
  const v = edv.paused ? 1 : fadeLevel(edv.currentTime);
  if (v === ed.faded) return;
  ed.faded = v;
  edv.style.opacity = v;
  if (ed.out) ed.out.gain.setTargetAtTime(v, ed.ctx.currentTime, 0.008);
  plainVolume();
}
function syncFadeNote() {
  const n = fadeNote(), el = $("ed-fade-note");
  if (el.textContent !== n) { el.textContent = n; el.classList.toggle("hidden", !n); }
}
function renderTimeline() {
  if (!ed.info) return;
  syncFadeNote();
  const d = ed.info.duration, pct = tlPct;
  const now = ed.head ?? ed.shownTime ?? edv.currentTime ?? 0;   // follow the mouse while seeking
  // Playing past the right edge of a zoomed view: turn the page.
  if (!edv.paused && span() < d && (now > ed.view.b || now < ed.view.a)) setView(now - span() * 0.05, span());
  drawTimeline();
  $("ed-range").style.left = pct(ed.start);
  $("ed-range").style.width = (100 * (ed.end - ed.start) / span()) + "%";
  $("ed-h-start").style.left = pct(ed.start);
  $("ed-h-end").style.left = pct(ed.end);
  $("ed-playhead").style.left = pct(now);
  $("ed-time").textContent = `${fmtT(now)} / ${fmtT(d)}`;

  const cur = segAt(now);
  // Rebuilt only when the parts, the trim or the current part change (this runs every frame while playing).
  const key = `${ed.start}-${ed.end}#` + ed.segs.map((s) => `${s.a}-${s.b}-${s.keep}`).join("|") + "#" + (cur?.a ?? "") + `#${ed.view.a},${ed.view.b}`;
  if (key !== ed.marksKey) {
    ed.marksKey = key;
    ed.keptLength = keptLength();
    const mark = (cls, a, b) => { const e = document.createElement("div"); e.className = cls; e.style.left = pct(a); if (b != null) e.style.width = (100 * (b - a) / span()) + "%"; return e; };
    const marks = [];
    for (const s of ed.segs) {
      if (!s.keep) marks.push(mark("ed-cut", s.a, s.b));
      if (s.a > 0) marks.push(mark("ed-split", s.a));
    }
    if (cur && ed.segs.length > 1) marks.push(mark("ed-cur", cur.a, cur.b));
    $("ed-cuts").replaceChildren(...marks);
  }
  $("ed-length").textContent = fmtT(ed.keptLength);
  renderScroll();
  $("ed-zoom-in").disabled = span() <= minSpan() + 1e-6;
  $("ed-zoom-out").disabled = $("ed-zoom-fit").disabled = span() >= d - 1e-6;
  $("ed-remove").textContent = cur && !cur.keep ? T("Restore part") : T("Remove part");
  stCan("ed-remove", ed.segs.length > 1, T("Cut out the part under the playhead, or bring it back (Delete)"), T("Split the clip first"));
  stCan("ed-undo", ed.undo.length, T("Undo (Ctrl+Z)"), T("Nothing to undo"));
  stCan("ed-redo", ed.redo.length, T("Redo (Ctrl+Y)"), T("Nothing to redo"));
}

// Canvas layers (ruler, filmstrip, sound wave): redrawn only when the view, the size,
// the theme or the material (pictures, sound) changes; renderTimeline runs every frame while playing.
function canvasFit(c) {
  const r = window.devicePixelRatio || 1, w = Math.round(c.clientWidth * r), h = Math.round(c.clientHeight * r);
  if (c.width !== w || c.height !== h) { c.width = w; c.height = h; }
  const g = c.getContext("2d");
  g.setTransform(r, 0, 0, r, 0, 0);
  g.clearRect(0, 0, c.clientWidth, c.clientHeight);
  return g;
}
function drawTimeline() {
  const W = tl().clientWidth;
  const key = [ed.view.a, ed.view.b, W, $("ed-strip").clientHeight, window.devicePixelRatio, document.documentElement.dataset.theme, JSON.stringify(ACCENT.matugen),
    ed.info.thumbs?.length || 0, ed.thumbsLoaded || 0, ed.peaks ? 1 : 0].join(",");
  if (key === ed.drawKey || !W) return;
  ed.drawKey = key;
  const css = getComputedStyle(document.documentElement);
  drawRuler(W, css);
  drawStrip(W);
  drawWave(W, css);
}
// Ticks a label at least ~90 px apart: whole frames when zoomed in, else seconds.
function rulerStep(W) {
  const f = fps(), perPx = span() / W;
  const steps = [1, 2, 5, 10, 15, 30].map((n) => n / f).concat([0.5, 1, 2, 5, 10, 15, 30, 60, 120, 300, 600]);
  return steps.find((s) => s / perPx >= 90) || 600;
}
function rulerLabel(t, step) {
  const m = Math.floor(t / 60), s = t - m * 60;
  if (step >= 1) return `${m}:${String(Math.round(s)).padStart(2, "0")}`;
  if (step >= 0.1 - 1e-9) return `${m}:${s.toFixed(1).padStart(4, "0")}`;
  return `${m}:${s.toFixed(2).padStart(5, "0")}`;
}
function drawRuler(W, css) {
  const c = $("ed-ruler"), g = canvasFit(c), H = c.clientHeight;
  const step = rulerStep(W), minor = step / (step / span() * W >= 160 ? 10 : 5), x = (t) => (t - ed.view.a) / span() * W;
  g.fillStyle = css.getPropertyValue("--faint");
  for (let t = Math.ceil(ed.view.a / minor) * minor; t <= ed.view.b; t += minor) g.fillRect(Math.round(x(t)), H - 4, 1, 4);
  g.fillStyle = css.getPropertyValue("--dim");
  g.font = `500 11px ${getComputedStyle(document.body).fontFamily}`;
  g.textBaseline = "top";
  for (let i = Math.ceil(ed.view.a / step - 1e-6); i * step <= ed.view.b + 1e-6; i++) {
    const t = i * step, px = Math.round(x(t));
    g.fillRect(px, H - 8, 1, 8);
    const label = rulerLabel(t, step);
    if (px + 4 + g.measureText(label).width <= W) g.fillText(label, px + 4, 2);   // no half labels at the right edge
  }
}
// Filmstrip: tiles of the clip's scrub pictures (one per keyframe), each the picture at its middle.
const thumbImgs = new Map();
function thumbImg(path) {
  let img = thumbImgs.get(path);
  if (!img) {
    img = new Image();
    img.onload = () => { ed.thumbsLoaded = (ed.thumbsLoaded || 0) + 1; edDraw(); };
    img.src = convertFileSrc(path);
    thumbImgs.set(path, img);
    if (thumbImgs.size > 600) thumbImgs.delete(thumbImgs.keys().next().value);
  }
  return img;
}
function drawStrip(W) {
  const c = $("ed-strip"), g = canvasFit(c), H = c.clientHeight;
  if (!ed.info.thumbs?.length || !H) return;
  const tw = Math.max(24, H * 16 / 9), n = Math.ceil(W / tw);
  for (let i = 0; i < n; i++) {
    const f = thumbAt(ed.view.a + (i + 0.5) * tw / W * span());
    const img = f && thumbImg(f);
    if (!img?.complete || !img.naturalWidth) continue;
    // Cover the tile (pictures are 16:9-ish; crop the rest).
    const s = Math.max(tw / img.naturalWidth, H / img.naturalHeight), sw = tw / s, sh = H / s;
    g.drawImage(img, (img.naturalWidth - sw) / 2, (img.naturalHeight - sh) / 2, sw, sh, i * tw, 0, tw - 1, H);
  }
}
// Sound wave of the Mix track: the loudest sample per 1/200 s, worked out once per clip.
const PEAKS_PER_S = 200;
function makePeaks(info) {
  const t = ed.tracks.find((x) => x.s.name === "Mix") || ed.tracks[0];
  if (!t) { ed.peaks = null; return; }
  if (t.el) {   // not decoded here: ffmpeg reads it
    invoke("editor_peaks", { path: info.path, index: t.s.index }).then((b) => {
      if (ed.info !== info) return;
      ed.peaks = Float32Array.from(new Uint16Array(b), (v) => v / 32767);
      ed.drawKey = null; edDraw();
    }).catch((e) => uiLog("sound wave: " + e));
    return;
  }
  const b = t.buf, per = Math.max(1, Math.round(b.sampleRate / PEAKS_PER_S)), n = Math.ceil(b.length / per);
  const peaks = new Float32Array(n);
  for (let ch = 0; ch < Math.min(2, b.numberOfChannels); ch++) {
    const d = b.getChannelData(ch);
    for (let i = 0; i < n; i++) {
      let m = peaks[i];
      for (let j = i * per, e = Math.min(d.length, j + per); j < e; j++) { const v = d[j] < 0 ? -d[j] : d[j]; if (v > m) m = v; }
      peaks[i] = m;
    }
  }
  ed.peaks = peaks;
}
function drawWave(W, css) {
  const c = $("ed-wave"), g = canvasFit(c), H = c.clientHeight, p = ed.peaks;
  if (!p || !H) return;
  g.fillStyle = css.getPropertyValue("--dim");
  const mid = H / 2;
  for (let x = 0; x < W; x++) {
    const i0 = Math.floor((ed.view.a + x / W * span()) * PEAKS_PER_S), i1 = Math.max(i0 + 1, Math.floor((ed.view.a + (x + 1) / W * span()) * PEAKS_PER_S));
    let m = 0;
    for (let i = i0; i < i1 && i < p.length; i++) if (p[i] > m) m = p[i];
    const h = Math.max(1, Math.min(1, Math.sqrt(m)) * (H - 2));   // sqrt: quiet sounds still show
    g.fillRect(x, mid - h / 2, 1, h);
  }
}
new ResizeObserver(() => { ed.drawKey = null; if (ed.info) { setView(ed.view.a, span()); renderTimeline(); } }).observe($("ed-timeline"));

// --- parts, undo ---
const segAt = (t) => ed.segs.find((s) => t >= s.a && t < s.b) || ed.segs[ed.segs.length - 1];
// Kept parts as sent to the app; the app clamps them to start..end and merges them
// (editor::keep_ranges). Here only for the "Length" display.
const keptParts = () => ed.segs.filter((s) => s.keep).map((s) => [s.a, s.b]);
const keptLength = () => keptParts().reduce((n, [a, b]) => n + Math.max(0, Math.min(b, ed.end) - Math.max(a, ed.start)), 0);
const snapshot = () => JSON.stringify({ start: ed.start, end: ed.end, segs: ed.segs });
function remember() { ed.undo.push(snapshot()); if (ed.undo.length > 100) ed.undo.shift(); ed.redo = []; }
function restore(from, to) {
  if (!ed.info || !from.length) return;
  to.push(snapshot());
  const s = JSON.parse(from.pop());
  ed.start = s.start; ed.end = s.end; ed.segs = s.segs;
  renderTimeline();
}
const edNow = () => snap(ed.head ?? ed.shownTime ?? edv.currentTime);
function split() {
  if (!ed.info) return;
  const t = edNow(), s = segAt(t);
  if (t - s.a < 0.5 / fps() || s.b - t < 0.5 / fps()) return;   // on an existing split
  remember();
  ed.segs.splice(ed.segs.indexOf(s), 1, { a: s.a, b: t, keep: s.keep }, { a: t, b: s.b, keep: s.keep });
  renderTimeline();
}
function toggleRemove() {
  if (!ed.info || ed.segs.length < 2) return;
  const s = segAt(edNow());
  remember();
  s.keep = !s.keep;   // parts are never merged, so each one can always be brought back
  renderTimeline();
}
function stepFrame(n) {
  if (!ed.info) return;
  edv.pause();
  seekTo(snap(edNow() + n / fps()));
}
// Saving a picture, in both editors: it flashes, and a small copy of it flies into the camera button.
const snapStill = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
function snapFlash(stage) {
  if (snapStill()) return;
  const flash = document.createElement("i"); flash.className = "ed-flash"; stage.append(flash);
  flash.animate([{ opacity: .9 }, { opacity: 0 }], { duration: 380, easing: "ease-out" }).onfinish = () => flash.remove();
}
function snapFly(stage, btn, src, w, h) {
  if (!w || !h || snapStill()) return;
  const s = stage.getBoundingClientRect(), b = btn.getBoundingClientRect(), k = Math.min(s.width / w, s.height / h);
  const c = document.createElement("canvas"); c.className = "ed-ghost";
  c.width = Math.min(640, w); c.height = Math.round(c.width * h / w);
  c.getContext("2d").drawImage(src, 0, 0, c.width, c.height);
  Object.assign(c.style, { width: w * k + "px", height: h * k + "px", left: s.left + (s.width - w * k) / 2 + "px", top: s.top + (s.height - h * k) / 2 + "px" });
  document.body.append(c);
  const dx = b.left + b.width / 2 - (s.left + s.width / 2), dy = b.top + b.height / 2 - (s.top + s.height / 2);
  // Shrinks, stays a moment to be seen, then flies.
  c.animate([{ transform: "none", easing: "ease-out" }, { transform: "scale(.4)", offset: .3 }, { transform: "scale(.4)", offset: .55, easing: "ease-in" }, { transform: `translate(${dx}px,${dy}px) scale(.03)` }],
    { duration: 1000 }).onfinish = () => {
    c.remove();
    btn.animate([{ scale: 1 }, { scale: 1.25 }, { scale: 1 }], { duration: 260, easing: "ease-out" });
  };
}
async function saveFrame() {
  if (!ed.info) return;
  snapFlash($("ed-stage")); snapFly($("ed-stage"), $("ed-snap"), scrubOn() ? $("ed-scrub") : edv, edv.videoWidth, edv.videoHeight);
  try { await invoke("editor_frame", { time: edNow() }); }   // "clip-saved" shows the message
  catch (err) { $("ed-status").textContent = TF("Could not save the frame: {error}", { error: err }); }
}

function timeAt(ev) {
  const r = $("ed-timeline").getBoundingClientRect();
  return ed.view.a + Math.max(0, Math.min(1, (ev.clientX - r.left) / r.width)) * span();
}
let dragging = null, grabOffset = 0;
// Grab the nearest handle when the press lands within GRAB_PX of it (the visible
// bar is only 6px wide), and keep the offset so the handle doesn't jump to the cursor.
const GRAB_PX = 14;
function handleNear(ev) {
  const r = $("ed-timeline").getBoundingClientRect();
  const px = (t) => r.left + ((t - ed.view.a) / span()) * r.width;
  const ds = Math.abs(ev.clientX - px(ed.start)), de = Math.abs(ev.clientX - px(ed.end));
  // Handles on top of each other: pick by side so both can still be pulled apart.
  if (ds <= GRAB_PX && de <= GRAB_PX && ds === de) return ev.clientX < px(ed.start) ? "start" : "end";
  if (Math.min(ds, de) > GRAB_PX) return null;
  return ds <= de ? "start" : "end";
}
let headFrom = null;   // where the playhead was when a trim began
$("ed-timeline").onpointerdown = (ev) => {
  if (!ed.info || ev.button !== 0) return;
  dragging = handleNear(ev) || "seek";
  grabOffset = dragging === "seek" ? 0 : timeAt(ev) - ed[dragging];
  ed.dragFrom = dragging !== "seek" ? snapshot() : null;
  // Trimming shows the picture at the edge, but the playhead stays where it was, as in other
  // editors. Only an edge that passes it pushes it along.
  const head = dragging !== "seek" ? edNow() : null;
  ed.head = head;
  headFrom = head;
  $("ed-timeline").setPointerCapture(ev.pointerId);
  ev.preventDefault();
  if (dragging === "seek") $("ed-timeline").onpointermove(ev);
};
$("ed-timeline").onpointermove = (ev) => {
  if (!ed.info) return;
  if (!dragging) { $("ed-timeline").style.cursor = handleNear(ev) ? "ew-resize" : ""; return; }
  // Dragging past an edge of a zoomed view moves the view along.
  const r = $("ed-timeline").getBoundingClientRect(), over = ev.clientX < r.left ? ev.clientX - r.left : ev.clientX > r.right ? ev.clientX - r.right : 0;
  if (over) setView(ed.view.a + over / r.width * span() * 0.15, span());
  const t = snap(timeAt(ev) - grabOffset);
  if (dragging === "start") { ed.start = Math.min(t, snap(ed.end - TRIM_MIN)); preview(ed.start); }
  else if (dragging === "end") { ed.end = Math.max(t, snap(ed.start + TRIM_MIN)); preview(ed.end); }
  else preview(Math.max(ed.start, Math.min(t, ed.end)));
  if (headFrom !== null) ed.head = Math.max(ed.start, Math.min(headFrom, ed.end));
  renderTimeline();
};
$("ed-timeline").onpointerup = () => {
  if (headFrom !== null) {
    if (scrub.drag) ed.shownTime = ed.head;   // the picture goes back to the playhead
    ed.head = headFrom = null;
  }
  if (dragging) endPreview();
  // Only a handle that actually moved is an undo step (a plain click must not wipe Redo).
  if (ed.dragFrom && ed.dragFrom !== snapshot()) { ed.undo.push(ed.dragFrom); ed.redo = []; }
  ed.dragFrom = null;
  dragging = null;
};
$("ed-timeline").onpointercancel = $("ed-timeline").onpointerup;

const togglePlay = () => {
  if (!ed.info) return;
  if (edv.paused) {
    if (edv.currentTime < ed.start || edv.currentTime >= ed.end - 0.05) jumpTo(ed.start);
    // A play() that fails (the clip not loaded yet, a codec error) must not leave the button on pause.
    edv.play().catch((err) => { uiLog("editor play: " + err); $("ed-play").classList.remove("playing", "waiting"); });
  } else edv.pause();
};
const setEdge = (k, t) => { if (!ed.info || ed[k] === t) return; remember(); ed[k] = t; renderTimeline(); };   // no undo step for nothing
const setStart = () => setEdge("start", Math.min(edNow(), snap(ed.end - TRIM_MIN)));
const setEnd = () => setEdge("end", Math.max(edNow(), snap(ed.start + TRIM_MIN)));
$("ed-play").onclick = togglePlay;
$("ed-set-start").onclick = setStart;
$("ed-set-end").onclick = setEnd;
$("ed-reset").onclick = () => {
  if (!ed.info) return;
  remember();
  ed.start = 0; ed.end = ed.info.duration; ed.segs = [{ a: 0, b: ed.info.duration, keep: true }];
  renderTimeline();
};
// Wheel: zoom around the mouse; Shift+wheel or a sideways swipe moves along the clip.
$("ed-timeline").addEventListener("wheel", (ev) => {
  if (!ed.info) return;
  ev.preventDefault();
  const r = $("ed-timeline").getBoundingClientRect();
  const sideways = ev.shiftKey || Math.abs(ev.deltaX) > Math.abs(ev.deltaY);
  const dy = ev.deltaMode === 1 ? ev.deltaY * 33 : ev.deltaY, dx = ev.deltaMode === 1 ? ev.deltaX * 33 : ev.deltaX;
  if (sideways) setView(ed.view.a + (dx || dy) / r.width * span(), span());
  else { zoomBy(Math.exp(-dy * 0.002), timeAt(ev)); return; }
  renderTimeline();
}, { passive: false });
// The bar under the timeline: shows and moves the zoomed part.
function renderScroll() {
  const d = ed.info.duration, on = span() < d - 1e-6, i = $("ed-scroll").firstElementChild;
  $("ed-scroll").classList.toggle("on", on);
  i.style.left = (100 * ed.view.a / d) + "%";
  i.style.width = (100 * span() / d) + "%";
}
$("ed-scroll").onpointerdown = (ev) => {
  if (!ed.info || ev.button !== 0) return;
  const bar = $("ed-scroll"), r = bar.getBoundingClientRect(), d = ed.info.duration;
  const thumb = bar.firstElementChild.getBoundingClientRect();
  // Pressed beside the handle: jump there first, then drag.
  if (ev.clientX < thumb.left || ev.clientX > thumb.right) setView((ev.clientX - r.left) / r.width * d - span() / 2, span());
  const from = ev.clientX, a0 = ed.view.a;
  bar.setPointerCapture(ev.pointerId);
  bar.classList.add("drag");
  bar.onpointermove = (e) => { setView(a0 + (e.clientX - from) / r.width * d, span()); renderTimeline(); };
  bar.onpointerup = bar.onpointercancel = () => { bar.onpointermove = null; bar.classList.remove("drag"); };
  renderTimeline();
};
$("ed-zoom-in").onclick = () => zoomBy(2);
$("ed-zoom-out").onclick = () => zoomBy(0.5);
$("ed-zoom-fit").onclick = zoomFit;
$("ed-split").onclick = split;
$("ed-remove").onclick = toggleRemove;
$("ed-undo").onclick = () => restore(ed.undo, ed.redo);
$("ed-redo").onclick = () => restore(ed.redo, ed.undo);
$("ed-frame-back").onclick = () => stepFrame(-1);
$("ed-frame-fwd").onclick = () => stepFrame(1);
$("ed-snap").onclick = saveFrame;
$("ed-speed").onchange = () => {
  ed.rate = Number($("ed-speed").value) || 1;
  edv.defaultPlaybackRate = ed.rate;
  edv.playbackRate = ed.rate;
  if (!edv.paused) startAudio();
  $("ed-speed").blur();   // keep the editor's keys working (arrows would change the speed)
};

window.addEventListener("keydown", (e) => {
  if ($("view-editor").classList.contains("hidden") || listening || !ed.info || settingsOpen()) return;
  if ((e.target.tagName === "INPUT" && e.target.type !== "checkbox") || e.target.tagName === "SELECT") return;
  const ctrl = e.ctrlKey || e.metaKey, step = e.shiftKey ? 5 : 1;
  if (ctrl && e.code === "KeyZ") { e.preventDefault(); e.shiftKey ? restore(ed.redo, ed.undo) : restore(ed.undo, ed.redo); }
  else if (ctrl && e.code === "KeyY") { e.preventDefault(); restore(ed.redo, ed.undo); }
  else if (ctrl && (e.code === "ArrowLeft" || e.code === "ArrowRight")) { e.preventDefault(); if (!e.repeat) switchClip(e.code === "ArrowLeft" ? -1 : 1); }
  else if (ctrl || e.altKey) return;
  // Held keys only repeat for moving around, not for actions (P would save dozens of pictures).
  else if (e.repeat && !["ArrowLeft", "ArrowRight", "Comma", "Period", "Equal", "Minus", "NumpadAdd", "NumpadSubtract"].includes(e.code)) { if (e.code === "Space") e.preventDefault(); return; }
  else if (e.code === "Escape") { if (closeMixer()) return; if (!ed.busy && !document.querySelector(".share-menu")) closeEditor(); }
  else if (e.code === "Space") { e.preventDefault(); togglePlay(); }
  else if (e.code === "KeyI") setStart();
  else if (e.code === "KeyO") setEnd();
  else if (e.code === "KeyS") split();
  else if (e.code === "Delete" || e.code === "Backspace") { e.preventDefault(); toggleRemove(); }
  else if (e.code === "KeyP") saveFrame();
  else if (e.code === "Comma") stepFrame(-1);
  else if (e.code === "Period") stepFrame(1);
  else if (e.code === "Home") { e.preventDefault(); seekTo(ed.start); }
  else if (e.code === "End") { e.preventDefault(); seekTo(Math.max(ed.start, ed.end - 0.05)); }
  else if (e.code === "ArrowLeft") seekTo(snap(edNow() - step));
  else if (e.code === "ArrowRight") seekTo(snap(edNow() + step));
  else if (e.key === "+" || e.key === "=" || e.code === "NumpadAdd") zoomBy(2);
  else if (e.key === "-" || e.code === "NumpadSubtract") zoomBy(0.5);
  else if (e.key === "0" || e.code === "Numpad0") zoomFit();
});

// Unhook the previous clip's gain nodes, or they pile up on the speakers.
function dropTracks() {
  for (const t of ed.tracks || []) { try { t.gain.disconnect(); } catch {} dropMedia(t.el); dropMedia(t.plain); }
  ed.tracks = [];
}

// Let go of the open clip (video, audio tracks, the backend's copy): Windows
// can't move a file to the recycle bin while it is still open.
async function releaseEditor() {
  ed.opening++;   // a clip that is still loading stops
  edv.pause(); stopAudio();
  edv.removeAttribute("src"); edv.load();
  clipCamClose();
  showPaused();   // load() drops the "pause" event still waiting: the next clip's button said "playing"
  ed.info = null; dropTracks();
  await invoke("editor_close").catch(() => {});
}
async function closeEditor() {
  const v = $("view-editor"), gen = ed.opening;
  if (v.classList.contains("leaving")) return;   // already closing (Esc pressed twice)
  if (!v.classList.contains("hidden") && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
    v.classList.add("leaving");
    await new Promise((r) => setTimeout(r, 150));
    v.classList.remove("leaving");
    if (gen !== ed.opening) return;   // another clip was opened meanwhile
  }
  // A tab click hides the editor itself: then don't switch back to the clips.
  const shown = !v.classList.contains("hidden");
  // Linux: letting go of the video takes 70 ms, so only once the library is there and stands still.
  if (shown && window.CLIPPER_MEDIA) {
    edv.pause(); stopAudio(); showPaused(); ed.info = null;
    const mine = ++ed.opening;
    // The editor fades out; easing the library in as well made WebKit miss frames.
    $("view-clips").classList.add("at-once");
    showView("clips");
    await new Promise((r) => setTimeout(r, 320));
    if (mine === ed.opening) await releaseEditor();
    return;
  }
  await releaseEditor();
  if (shown) showView("clips");
}
$("ed-back").onclick = closeEditor;

// ◀ ▶: the previous/next clip in time (when it was recorded; edits keep the
// original's time), within the folder filter of the clip list. Images are skipped.
function navList() {
  return shownClips.filter((c) => c.kind !== "image").sort((a, b) => byAge(a.path, b.path));
}
function neighbour(dir) {
  const list = navList();
  const i = list.findIndex((c) => c.path === ed.clip?.path);
  return { list, i, c: i < 0 ? null : list[i + dir] || null };
}
function syncNav() {
  const { list, i } = neighbour(0);
  stCan("ed-prev", i > 0, T("Previous (older) clip (Ctrl+←)"), T("This is the oldest clip"));
  stCan("ed-next", i >= 0 && i < list.length - 1, T("Next (newer) clip (Ctrl+→)"), T("This is the newest clip"));
  // When it was recorded (an edit keeps the original's time), then where it is in the list.
  const c = ed.clip;
  const when = c ? fmtWhen(c.recorded ?? c.modified) : "";
  $("ed-pos").textContent = [when, i < 0 ? "" : `${i + 1} / ${list.length}`].filter(Boolean).join(" · ");
  $("ed-pos").title = !c ? "" : c.edited
    ? TF("Recorded {when}", { when: fmtWhen(c.recorded) }) + "\n" + TF("Edited {when}", { when: fmtWhen(c.modified) })
    : TF("Recorded {when}", { when: fmtWhen(c.modified) });
}
// Unsaved changes (trim, cuts) are lost on a switch: the first press only warns.
let navArmed = 0;
function switchClip(dir) {
  const { c } = neighbour(dir);
  if (!c) return;
  if (ed.info && ed.undo.length && navArmed !== dir) {
    navArmed = dir;
    const warn = T("Unsaved changes: press again to switch clip");
    $("ed-status").textContent = warn;
    setTimeout(() => { if (navArmed === dir) { navArmed = 0; if ($("ed-status").textContent === warn) $("ed-status").textContent = ""; } }, 3000);
    return;
  }
  navArmed = 0;
  ed.slideDir = dir;
  openEditor(c);
}
$("ed-prev").onclick = () => switchClip(-1);
$("ed-next").onclick = () => switchClip(1);

// Delete the whole clip from the editor, then go on with the next one (older
// first, like going through a pile), so clearing out clips needs no trips back
// to the library. Hold the button; with Shift one click is enough.
async function deleteOpen() {
  if (ed.busy || !ed.clip) return;
  const gone = ed.clip;
  const { list, i } = neighbour(0);
  const next = list[i - 1] || list[i + 1] || null;   // the older one, else the newer one
  await releaseEditor();
  releaseMedia(gone.path);
  try {
    await invoke("delete_clip", { path: gone.path });
    say(T("Moved to the recycle bin."));
  } catch (err) {
    say(err);
    return openEditor(gone);   // still there: show it again
  }
  await loadClips();
  const still = next && shownClips.find((c) => c.path === next.path);
  if (still) { ed.slideDir = next === list[i - 1] ? -1 : 1; openEditor(still); }
  else showView("clips");
}
holdTo($("ed-delete"), deleteOpen);
$("ed-delete").addEventListener("click", (e) => { if (e.shiftKey) { e.stopImmediatePropagation(); deleteOpen(); } }, true);

// "Delete the original" is remembered on this PC.
try { $("ed-replace").checked = localStorage.getItem("ed-replace") === "1"; } catch {}
$("ed-replace").onchange = () => { try { localStorage.setItem("ed-replace", $("ed-replace").checked ? "1" : "0"); } catch {} };

// The same file in two spellings (a mapped network drive, a junction or subst
// drive gives the editor another form of the path than the library).
const sameFile = (a, b) => {
  const k = (p) => String(p || "").replace(/^\\\\\?\\(UNC\\)?/i, "").replace(/\//g, "\\").toLowerCase().split("\\").slice(-2).join("\\");
  return k(a) === k(b);
};
$("ed-export").onclick = async () => {
  if (!ed.info) return;
  if (ed.busy) { $("ed-status").textContent = T("Still saving the previous clip…"); return; }
  if (keptLength() < 0.1) { $("ed-status").textContent = T("Nothing left to save: every part is cut out"); return; }
  ed.busy = true;
  $("ed-export").disabled = true;
  edv.pause();
  $("ed-status").textContent = T("Saving…");
  // Fixed when the save starts: the user may tick the box, go back or open
  // another clip while it runs.
  const original = ed.info.path, shown = ed.clip?.path, starred = !!ed.clip?.favorite, replace = $("ed-replace").checked;
  ed.savingPath = original;
  try {
    const out = await invoke("editor_export", { request: {
      path: original, start: ed.start, end: ed.end,
      volumes: ed.tracks.map((t) => t.gain.gain.value),
      keep: keptParts(), fade: $("ed-fade").checked ? 0.5 : 0, camera: clipCamPlace(),
    } });
    // The editor stays open, so the next clip is one ← / → away. Only touch
    // it if it still shows the clip that was saved (not one opened since).
    const here = ed.info?.path === original;
    if (replace) {
      if (here) await releaseEditor();
      try {
        releaseMedia(original); if (shown) releaseMedia(shown);
        await invoke("delete_clip", { path: original });
        uiLog("editor: original moved to the recycle bin");
        say(T("Saved · the original is in the recycle bin."));
        if (starred) {
          try { await invoke("set_favorite", { path: out, on: true }); }
          catch (err) { say(TF("Saved · the original is in the recycle bin, but the star could not be kept: {error}", { error: err })); }
        }
      } catch (err) { say(TF("Saved: {name} · could not delete the original: {error}", { name: out, error: err })); }
      await loadClips();
      // Show the saved copy: it keeps the original's time, so ◀ ▶ go on from the same place.
      if (here) {
        const copy = shownClips.find((c) => c.path === out) || shownClips.find((c) => sameFile(c.path, out));
        if (copy) await openEditor(copy); else showView("clips");
      }
    } else {
      say(T("Saved as a new clip."));
      await loadClips();
      if (here) { ed.undo = []; ed.redo = []; }   // saved: switching clips needs no warning
    }
    if (here) $("ed-status").textContent = T("Saved · Ctrl+← / → for another clip");
  } catch (err) {
    if (ed.info?.path === original) $("ed-status").textContent = TF("Save failed: {error}", { error: err });
    else say(TF("Could not save {name}: {error}", { name: shortName(ed.clip && original === ed.clip.path ? ed.clip.name : original.split(/[\\/]/).pop()), error: err }));
  }
  finally { ed.busy = false; ed.savingPath = null; $("ed-export").disabled = !ed.info; }
};
// Progress only under the clip that is being saved.
listen("export-progress", (e) => { if (ed.busy && ed.info?.path === ed.savingPath) $("ed-status").textContent = TF("Saving… {pct}%", { pct: e.payload }); });
listen("tools-progress", (e) => { $("ed-status").textContent = TF("Downloading ffmpeg (first time only)… {pct}%", { pct: e.payload }); });
// Another language: the texts the editor wrote itself.
I18N.onLang(() => {
  if (!ed.info) return;
  renderTracks(); syncNav(); ed.marksKey = null; $("ed-fade-note").textContent = ""; renderTimeline();
  $("ed-play").title = edv.paused ? T("Play (Space)") : T("Pause (Space)");
});
