// Clip editor: trim (timeline handles, I/O), per-track volume preview via
// WebAudio (tracks decoded from bytes the app hands over, so gain > 100% works),
// export through the app (ffmpeg). Loaded after main.js and uses its helpers.
const ed = { info: null, start: 0, end: 0, tracks: [], ctx: null, playingFrom: null, busy: false, opening: 0,
  // The clip split into parts; a part with keep=false is cut out on save.
  segs: [], undo: [], redo: [], rate: 1 };
const edv = $("ed-video");
// While dragging, show the nearest keyframe image instantly and only seek the
// real video when the mouse is released (seeking a big clip is slow).
function thumbAt(t) {
  const th = ed.info?.thumbs || [];
  if (!th.length) return null;
  let lo = 0, hi = th.length - 1;
  while (lo < hi) { const mid = (lo + hi + 1) >> 1; if (th[mid][0] <= t) lo = mid; else hi = mid - 1; }
  return th[lo][1];
}
function preview(t) {
  ed.shownTime = t;
  const f = thumbAt(t);
  if (!f) return seekTo(t);   // no images: fall back to seeking
  $("ed-scrub").src = convertFileSrc(f);
  $("ed-scrub").classList.add("on");
}
function endPreview() {
  if (ed.shownTime == null) return;
  const t = ed.shownTime;
  edv.addEventListener("seeked", () => $("ed-scrub").classList.remove("on"), { once: true });
  seekTo(t);
}

// Seeking a big clip is slow: never queue seeks. While one runs, remember only
// the latest wanted time and jump there when it finishes.
let seekWanted = null;
function seekTo(t) {
  ed.shownTime = t;
  if (edv.seeking) { seekWanted = t; return; }
  edv.currentTime = t;
}
edv.addEventListener("seeked", () => {
  if (seekWanted !== null) { const t = seekWanted; seekWanted = null; edv.currentTime = t; }
  else ed.shownTime = null;
});
// Rounded to tenths first: 119.97 s is "2:00.0", not "1:60.0".
const fmtT = (s) => { const t = Math.round(s * 10) / 10; return `${Math.floor(t / 60)}:${(t % 60).toFixed(1).padStart(4, "0")}`; };

function showView(name) {
  document.querySelectorAll(".tab").forEach((t) => t.classList.toggle("active", t.dataset.view === name));
  document.querySelectorAll(".view").forEach((v) => v.classList.toggle("hidden", v.id !== "view-" + name));
}

// Clicking a clip opens it here, paused on the first frame: playing is up to the user.
async function openEditor(c) {
  // Each open gets a number; an older open that is still loading stops as soon
  // as it sees a newer one, so tracks of two clips never get mixed.
  const gen = ++ed.opening;
  ed.clip = c;   // the library entry (its star moves to the edited copy when the original goes)
  const stale = () => gen !== ed.opening;
  showView("editor");
  $("ed-title").textContent = shortName(c.name);
  $("ed-title").title = c.name;
  syncNav();
  edv.pause();   // switching clips: stop the old one while the new one loads
  $("ed-status").textContent = "Opening…";
  $("ed-tracks").replaceChildren();
  closeMixer();
  $("ed-audio").disabled = true;
  $("ed-export").disabled = true;
  try {
    const info = await invoke("editor_open", { path: c.path });
    if (stale()) return;
    stopAudio();
    ed.info = info; ed.start = 0; ed.end = info.duration;
    ed.segs = [{ a: 0, b: info.duration, keep: true }]; ed.undo = []; ed.redo = [];
    $("ed-scrub").classList.remove("on");
    // A new source resets playbackRate to defaultPlaybackRate: set both.
    edv.defaultPlaybackRate = ed.rate;
    edv.src = convertFileSrc(info.path);
    edv.playbackRate = ed.rate;
    ed.ctx = ed.ctx || new AudioContext();
    dropTracks();
    const tracks = [];
    for (const s of info.sources) {
      const bytes = await invoke("editor_track", { path: info.path, index: s.index });
      if (stale()) return;
      const buf = await ed.ctx.decodeAudioData(bytes);
      if (stale()) return;
      tracks.push({ s, buf, gain: ed.ctx.createGain(), node: null });
    }
    // Connected only now: a stale open (newer clip took over) leaves nothing
    // attached to the speakers.
    for (const t of tracks) t.gain.connect(ed.ctx.destination);
    ed.tracks = tracks;
    renderTracks();
    renderTimeline();
    const forPath = info.path;
    invoke("editor_thumbs").then((th) => {
      if (ed.info?.path !== forPath) return;
      ed.info.thumbs = th;
      for (const [, f] of th.slice(0, 400)) { new Image().src = convertFileSrc(f); }   // warm the cache
    }).catch((e) => uiLog("scrub images: " + e));
    uiLog(`editor ready: ${ed.tracks.length} tracks decoded (${ed.tracks.map((t) => `${t.s.name} ${t.buf.duration.toFixed(1)}s`).join(", ")})`);
    $("ed-status").textContent = "";
    $("ed-export").disabled = false;
  } catch (err) {
    if (stale()) return;   // a newer clip took over; its own open reports its errors
    $("ed-status").textContent = String(err); uiLog("editor open failed: " + err);
  }
}

// Clips from 0.5.7–0.6.4 named the "Everything except my music" track like this; it didn't fit.
const trackName = (n) => (n === "Sound (no music)" ? "Game & apps" : n);
function renderTracks() {
  // One row per track in the mixer: name | slider | percent.
  $("ed-tracks").replaceChildren(...ed.tracks.map((t) => {
    const row = document.createElement("div"); row.className = "track";
    const name = document.createElement("b"); name.textContent = name.title = trackName(t.s.name);
    const r = document.createElement("input");
    r.dataset.max = 500;   // 100 % = as recorded; past the tick it boosts
    r.setAttribute("aria-label", `${trackName(t.s.name)} volume`);
    const out = document.createElement("output");
    volInit(r, (v) => { t.gain.gain.value = v / 100; syncAudioDot(); });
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
function stopAudio() {
  for (const t of ed.tracks) { try { t.node?.stop(); } catch {} t.node = null; }
  ed.playingFrom = null;
}
function startAudio() {
  stopAudio();
  if (!ed.ctx) return;
  ed.ctx.resume();
  const at = edv.currentTime;
  for (const t of ed.tracks) {
    const n = ed.ctx.createBufferSource();
    n.buffer = t.buf;
    n.playbackRate.value = ed.rate;
    n.connect(t.gain);
    n.start(0, Math.min(at, t.buf.duration));
    t.node = n;
  }
  ed.playingFrom = { video: at, ctx: ed.ctx.currentTime };
}
edv.onplay = () => { $("ed-play").classList.add("playing"); $("ed-play").title = "Pause (Space)"; startAudio(); };
edv.onpause = () => { $("ed-play").classList.remove("playing"); $("ed-play").title = "Play (Space)"; stopAudio(); };
edv.addEventListener("play", () => $("ed-scrub").classList.remove("on"));
edv.onseeked = () => { if (!edv.paused) startAudio(); renderTimeline(); };
setInterval(() => {   // drift correction
  if (edv.paused || !ed.playingFrom) return;
  const audioPos = ed.playingFrom.video + (ed.ctx.currentTime - ed.playingFrom.ctx) * ed.rate;
  if (Math.abs(audioPos - edv.currentTime) > 0.12) startAudio();
}, 500);

function tick() {
  if (ed.info && !$("view-editor").classList.contains("hidden")) {
    if (!edv.paused && edv.currentTime >= ed.end) { edv.pause(); edv.currentTime = ed.start; }
    else if (!edv.paused && !edv.seeking) {   // jump over parts that are cut out
      const s = segAt(edv.currentTime);
      if (s && !s.keep) { if (s.b >= ed.end) { edv.pause(); edv.currentTime = ed.start; } else edv.currentTime = s.b; }
    }
    renderTimeline();
  }
  requestAnimationFrame(tick);
}
requestAnimationFrame(tick);

function renderTimeline() {
  if (!ed.info) return;
  const d = ed.info.duration, pct = (x) => (100 * x / d) + "%";
  $("ed-range").style.left = pct(ed.start);
  $("ed-range").style.width = pct(ed.end - ed.start);
  $("ed-h-start").style.left = pct(ed.start);
  $("ed-h-end").style.left = pct(ed.end);
  const now = ed.shownTime ?? edv.currentTime ?? 0;   // follow the mouse while seeking
  $("ed-playhead").style.left = pct(now);
  $("ed-time").textContent = `${fmtT(now)} / ${fmtT(d)}`;

  const cur = segAt(now);
  // Rebuilt only when the parts, the trim or the current part change (this runs every frame).
  const key = `${ed.start}-${ed.end}#` + ed.segs.map((s) => `${s.a}-${s.b}-${s.keep}`).join("|") + "#" + (cur?.a ?? "");
  if (key !== ed.marksKey) {
    ed.marksKey = key;
    ed.keptLength = keptLength();
    const mark = (cls, a, b) => { const e = document.createElement("div"); e.className = cls; e.style.left = pct(a); if (b != null) e.style.width = pct(b - a); return e; };
    const marks = [];
    for (const s of ed.segs) {
      if (!s.keep) marks.push(mark("ed-cut", s.a, s.b));
      if (s.a > 0) marks.push(mark("ed-split", s.a));
    }
    if (cur && ed.segs.length > 1) marks.push(mark("ed-cur", cur.a, cur.b));
    $("ed-cuts").replaceChildren(...marks);
  }
  $("ed-length").textContent = fmtT(ed.keptLength);
  $("ed-remove").textContent = cur && !cur.keep ? "Restore part" : "Remove part";
  $("ed-remove").disabled = ed.segs.length < 2;
  $("ed-undo").disabled = !ed.undo.length;
  $("ed-redo").disabled = !ed.redo.length;
}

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
const edNow = () => ed.shownTime ?? edv.currentTime;
function split() {
  if (!ed.info) return;
  const t = edNow(), s = segAt(t);
  if (t - s.a < 0.2 || s.b - t < 0.2) return;   // too close to an existing split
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
  seekTo(Math.max(0, Math.min(ed.info.duration, edNow() + n / (ed.info.fps || 60))));
}
async function saveFrame() {
  if (!ed.info) return;
  try { await invoke("editor_frame", { time: edNow() }); }   // "clip-saved" shows the message
  catch (err) { $("ed-status").textContent = "Could not save the frame: " + err; }
}

function timeAt(ev) {
  const r = $("ed-timeline").getBoundingClientRect();
  return Math.max(0, Math.min(1, (ev.clientX - r.left) / r.width)) * ed.info.duration;
}
let dragging = null, grabOffset = 0;
// Grab the nearest handle when the press lands within GRAB_PX of it (the visible
// bar is only 6px wide), and keep the offset so the handle doesn't jump to the cursor.
const GRAB_PX = 14;
function handleNear(ev) {
  const r = $("ed-timeline").getBoundingClientRect(), d = ed.info.duration;
  const px = (t) => r.left + (t / d) * r.width;
  const ds = Math.abs(ev.clientX - px(ed.start)), de = Math.abs(ev.clientX - px(ed.end));
  // Handles on top of each other: pick by side so both can still be pulled apart.
  if (ds <= GRAB_PX && de <= GRAB_PX && ds === de) return ev.clientX < px(ed.start) ? "start" : "end";
  if (Math.min(ds, de) > GRAB_PX) return null;
  return ds <= de ? "start" : "end";
}
$("ed-timeline").onpointerdown = (ev) => {
  if (!ed.info || ev.button !== 0) return;
  dragging = handleNear(ev) || "seek";
  grabOffset = dragging === "seek" ? 0 : timeAt(ev) - ed[dragging];
  ed.dragFrom = dragging !== "seek" ? snapshot() : null;
  $("ed-timeline").setPointerCapture(ev.pointerId);
  ev.preventDefault();
  if (dragging === "seek") $("ed-timeline").onpointermove(ev);
};
$("ed-timeline").onpointermove = (ev) => {
  if (!ed.info) return;
  if (!dragging) { $("ed-timeline").style.cursor = handleNear(ev) ? "ew-resize" : ""; return; }
  const t = Math.max(0, Math.min(ed.info.duration, timeAt(ev) - grabOffset));
  if (dragging === "start") { ed.start = Math.min(t, ed.end - 0.5); preview(ed.start); }
  else if (dragging === "end") { ed.end = Math.max(t, ed.start + 0.5); preview(ed.end); }
  else preview(Math.max(ed.start, Math.min(t, ed.end)));
  renderTimeline();
};
$("ed-timeline").onpointerup = () => {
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
    if (edv.currentTime < ed.start || edv.currentTime >= ed.end - 0.05) edv.currentTime = ed.start;
    edv.play();
  } else edv.pause();
};
const setStart = () => { remember(); ed.start = Math.min(edNow(), ed.end - 0.5); renderTimeline(); };
const setEnd = () => { remember(); ed.end = Math.max(edNow(), ed.start + 0.5); renderTimeline(); };
$("ed-play").onclick = togglePlay;
$("ed-set-start").onclick = setStart;
$("ed-set-end").onclick = setEnd;
$("ed-reset").onclick = () => {
  if (!ed.info) return;
  remember();
  ed.start = 0; ed.end = ed.info.duration; ed.segs = [{ a: 0, b: ed.info.duration, keep: true }];
  renderTimeline();
};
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
  else if (ctrl) return;
  // Held keys only repeat for moving around, not for actions (P would save dozens of pictures).
  else if (e.repeat && !["ArrowLeft", "ArrowRight", "Comma", "Period"].includes(e.code)) { if (e.code === "Space") e.preventDefault(); return; }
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
  else if (e.code === "ArrowLeft") seekTo(Math.max(0, edNow() - step));
  else if (e.code === "ArrowRight") seekTo(Math.min(ed.info.duration, edNow() + step));
});

// Unhook the previous clip's gain nodes, or they pile up on the speakers.
function dropTracks() {
  for (const t of ed.tracks || []) { try { t.gain.disconnect(); } catch {} }
  ed.tracks = [];
}

// Let go of the open clip (video, audio tracks, the backend's copy): Windows
// can't move a file to the recycle bin while it is still open.
async function releaseEditor() {
  ed.opening++;   // a clip that is still loading stops
  edv.pause(); stopAudio();
  edv.removeAttribute("src"); edv.load();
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
  $("ed-prev").disabled = i <= 0;
  $("ed-next").disabled = i < 0 || i >= list.length - 1;
  $("ed-pos").textContent = i < 0 ? "" : `${i + 1} / ${list.length}`;
}
// Unsaved changes (trim, cuts) are lost on a switch: the first press only warns.
let navArmed = 0;
function switchClip(dir) {
  const { c } = neighbour(dir);
  if (!c) return;
  if (ed.info && ed.undo.length && navArmed !== dir) {
    navArmed = dir;
    $("ed-status").textContent = "Unsaved changes: press again to switch clip";
    setTimeout(() => { if (navArmed === dir) { navArmed = 0; if ($("ed-status").textContent.startsWith("Unsaved")) $("ed-status").textContent = ""; } }, 3000);
    return;
  }
  navArmed = 0;
  openEditor(c);
}
$("ed-prev").onclick = () => switchClip(-1);
$("ed-next").onclick = () => switchClip(1);

// Delete the whole clip from the editor, then go on with the next one (older
// first, like going through a pile), so clearing out clips needs no trips back
// to the library. First click arms ("Sure?"), the second deletes; with Shift
// held one click deletes.
$("ed-delete").onclick = async (e) => {
  if (ed.busy || !ed.clip) return;
  if (!e.shiftKey && !armTrash($("ed-delete"))) return;   // first click arms, second deletes
  disarmTrash($("ed-delete"));
  const gone = ed.clip;
  const { list, i } = neighbour(0);
  const next = list[i - 1] || list[i + 1] || null;   // the older one, else the newer one
  await releaseEditor();
  releaseMedia(gone.path);
  try {
    await invoke("delete_clip", { path: gone.path });
    say("Moved to the recycle bin.");
  } catch (err) {
    say(err);
    return openEditor(gone);   // still there: show it again
  }
  await loadClips();
  const still = next && shownClips.find((c) => c.path === next.path);
  if (still) openEditor(still);
  else showView("clips");
};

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
  if (ed.busy) { $("ed-status").textContent = "Still saving the previous clip…"; return; }
  if (keptLength() < 0.1) { $("ed-status").textContent = "Nothing left to save: every part is cut out"; return; }
  ed.busy = true;
  $("ed-export").disabled = true;
  edv.pause();
  $("ed-status").textContent = "Saving…";
  // Fixed when the save starts: the user may tick the box, go back or open
  // another clip while it runs.
  const original = ed.info.path, shown = ed.clip?.path, starred = !!ed.clip?.favorite, replace = $("ed-replace").checked;
  ed.savingPath = original;
  try {
    const out = await invoke("editor_export", { request: {
      path: original, start: ed.start, end: ed.end,
      volumes: ed.tracks.map((t) => t.gain.gain.value),
      keep: keptParts(), fade: $("ed-fade").checked ? 0.5 : 0,
    } });
    // The editor stays open, so the next clip is one ← / → away. Only touch
    // it if it still shows the clip that was saved (not one opened since).
    const here = ed.info?.path === original;
    if (replace) {
      if (here) await releaseEditor();
      try {
        releaseMedia(original); if (shown) releaseMedia(shown);
        await invoke("delete_clip", { path: original });
        if (starred) await invoke("set_favorite", { path: out, on: true });
        uiLog("editor: original moved to the recycle bin");
        say("Saved · the original is in the recycle bin.");
      } catch (err) { say("Saved: " + out + " · could not delete the original: " + err); }
      await loadClips();
      // Show the saved copy: it keeps the original's time, so ◀ ▶ go on from the same place.
      if (here) {
        const copy = shownClips.find((c) => c.path === out) || shownClips.find((c) => sameFile(c.path, out));
        if (copy) await openEditor(copy); else showView("clips");
      }
    } else {
      say("Saved as a new clip.");
      await loadClips();
      if (here) { ed.undo = []; ed.redo = []; }   // saved: switching clips needs no warning
    }
    if (here) $("ed-status").textContent = "Saved · Ctrl+← / → for another clip";
  } catch (err) {
    if (ed.info?.path === original) $("ed-status").textContent = "Save failed: " + err;
    else say("Could not save " + shortName(ed.clip && original === ed.clip.path ? ed.clip.name : original.split(/[\\/]/).pop()) + ": " + err);
  }
  finally { ed.busy = false; ed.savingPath = null; $("ed-export").disabled = !ed.info; }
};
// Progress only under the clip that is being saved.
listen("export-progress", (e) => { if (ed.busy && ed.info?.path === ed.savingPath) $("ed-status").textContent = `Saving… ${e.payload}%`; });
listen("tools-progress", (e) => { $("ed-status").textContent = `Downloading ffmpeg (first time only)… ${e.payload}%`; });
