// Your camera with your clips (0.10, `camera.rs`): the box in the simple editor, Settings →
// Clipping, the question after the update that brought it, and the choice when sending.
// A place is left, top and width as a part of the picture; editor.rs uses the same sums.
const camClamp = (v, a, b) => Math.min(b, Math.max(a, v));
const camHas = (path) => !!(lastAll || []).find((c) => c.path === path)?.camera;

// Makes `box` movable inside `area`, its corner makes it bigger. `get`/`set` = the place,
// `ratio` = the camera's width / height, `done` = after letting go.
function camBox(area, box, { get, set, ratio, done }) {
  // Not clientWidth: that is rounded, and the box would end a hair before the edge.
  const size = () => { const c = getComputedStyle(area); return [parseFloat(c.width) || 0, parseFloat(c.height) || 0, parseFloat(c.borderTopLeftRadius) || 0]; };
  const draw = () => {
    const p = get(), [W, H, R] = area.clientWidth ? size() : [0, 0, 0];
    if (!p || !W || !H) return;
    const w = p.w * W, h = w / ratio();
    box.style.width = `${w}px`; box.style.height = `${h}px`;
    box.style.left = `${p.x * W}px`;
    const y = camClamp(p.y * H, 0, Math.max(0, H - h));
    box.style.top = `${y}px`;
    // In a rounded corner the box is round there too, else the corner cuts through its line.
    const l = p.x * W < 1, t = y < 1, r = W - p.x * W - w < 1, b = H - y - h < 1;
    box.style.borderRadius = [t && l, t && r, b && r, b && l].map((on) => (on ? `${R}px` : "0")).join(" ");
  };
  const move = (x, y, w) => {
    const [W, H] = size();
    w = camClamp(w, .08, Math.min(1, H * ratio() / W));   // never higher than the picture
    const h = w * W / ratio() / H;
    set({ x: camClamp(x, 0, 1 - w), y: camClamp(y, 0, Math.min(.95, 1 - h)), w });
    draw();
  };
  box.onpointerdown = (e) => {
    if (e.button) return;
    e.preventDefault(); e.stopPropagation();
    box.focus({ preventScroll: true });
    box.setPointerCapture(e.pointerId);
    const p = { ...get() }, r = area.getBoundingClientRect(), bigger = !!e.target.closest(".cam-size");
    p.y = parseFloat(box.style.top) / size()[1];
    box.classList.add("drag");
    box.onpointermove = (m) => {
      const dx = (m.clientX - e.clientX) / r.width, dy = (m.clientY - e.clientY) / r.height;
      if (bigger) { const w = camClamp(p.w + Math.max(dx, dy * r.height * ratio() / r.width), .08, 1 - p.x); move(p.x, p.y, w); }
      else move(p.x + dx, p.y + dy, p.w);
    };
    box.onpointerup = box.onpointercancel = () => { box.onpointermove = box.onpointerup = box.onpointercancel = null; box.classList.remove("drag"); done(); };
  };
  box.onclick = (e) => e.stopPropagation();
  box.onkeydown = (e) => {
    const p = get(), s = .01, d = { ArrowLeft: [-s, 0], ArrowRight: [s, 0], ArrowUp: [0, -s], ArrowDown: [0, s] }[e.key];
    if (!d || e.ctrlKey || e.metaKey) return;
    e.preventDefault(); e.stopPropagation();
    if (e.shiftKey) move(p.x, p.y, p.w + d[0] + d[1]); else move(p.x + d[0], p.y + d[1], p.w);
    done();
  };
  new ResizeObserver(draw).observe(area);
  return draw;
}

// ---------- the simple editor ----------
const ec = { cam: null, on: true, sure: 0 };
const ecv = $("ed-cam-video"), ecArea = $("ed-cam-area"), ecBox = $("ed-cam");
const ecRatio = () => (ecv.videoWidth ? ecv.videoWidth / ecv.videoHeight : 16 / 9);
const ecDraw = camBox(ecArea, ecBox, { get: () => ec.cam?.place, set: (p) => { ec.cam.place = p; }, ratio: ecRatio,
  done: () => { if (ec.cam) invoke("clip_camera_place", { path: ec.path, place: ec.cam.place }).catch((e) => uiLog("camera place: " + e)); } });
// The area lies exactly over the picture (the stage has bars when the shapes differ).
function ecFit() {
  const s = $("ed-stage"), W = s.clientWidth, H = s.clientHeight, vw = edv.videoWidth, vh = edv.videoHeight;
  if (!vw || !W) return;
  const k = Math.min(W / vw, H / vh), w = vw * k, h = vh * k;
  Object.assign(ecArea.style, { left: `${(W - w) / 2}px`, top: `${(H - h) / 2}px`, width: `${w}px`, height: `${h}px` });
  ecDraw();
}
new ResizeObserver(ecFit).observe($("ed-stage"));
edv.addEventListener("loadedmetadata", ecFit);
ecv.addEventListener("loadedmetadata", ecFit);
const ecShown = () => !!ec.cam && ec.on;
function ecSync() {
  $("ed-cam-box").classList.toggle("hidden", !ec.cam);
  ecArea.classList.toggle("hidden", !ecShown());
  $("ed-cam-on").checked = ec.on;
  if (!ecShown()) ecv.pause(); else ecFit();
}
async function clipCamOpen(path, stale) {
  clipCamClose();
  const cam = await invoke("clip_camera", { path }).catch((e) => (uiLog("camera: " + e), null));
  if (stale() || !cam) return;
  Object.assign(ec, { cam, path, on: true });
  ecv.src = videoSrc(cam.file);
  ecSync();
  ecTick();
}
function clipCamClose() {
  if (!ec.cam) return;
  ec.cam = null; ec.path = null;
  ecv.pause(); ecv.removeAttribute("src"); ecv.load();
  ecDrop(false);
  ecSync();
}
// Follows the clip: the same moment while it plays, is paused or is scrubbed.
function ecTick() {
  if (!ec.cam) return;
  requestAnimationFrame(ecTick);
  if (!ec.on || $("view-editor").classList.contains("hidden") || ecv.readyState < 1) return;
  const t = (ed.shownTime ?? edv.currentTime) - ec.cam.offset, there = t >= 0 && t <= ecv.duration;
  ecBox.classList.toggle("away", !there);
  const v = there ? edv.style.opacity || "1" : "";
  if (ecv.style.opacity !== v) ecv.style.opacity = v;   // fades with the clip
  const plays = there && !edv.paused && !edv.seeking && edv.readyState >= 3;
  if (plays !== !ecv.paused) { if (plays) { ecv.playbackRate = ed.rate; ecv.play().catch(() => {}); } else ecv.pause(); }
  if (ecv.playbackRate !== ed.rate) ecv.playbackRate = ed.rate;
  if (there && !ecv.seeking && Math.abs(ecv.currentTime - t) > (plays ? .12 : .01)) ecv.currentTime = t;
}
// For the export: where it goes, or null (then the new clip keeps it as a loose video).
const clipCamPlace = () => (ecShown() ? ec.cam.place : null);
$("ed-cam-on").onchange = (e) => { ec.on = e.target.checked; ecSync(); };
function ecDrop(ask) {
  clearTimeout(ec.sure);
  ec.asked = ask;
  $("ed-cam-drop").textContent = ask ? T("Yes, delete it") : T("Delete");
  $("ed-cam-drop").classList.toggle("danger", ask);
  if (ask) ec.sure = setTimeout(() => ecDrop(false), 4000);
}
$("ed-cam-drop").onclick = async () => {
  if (!ec.asked) return ecDrop(true);
  const path = ec.path;
  clipCamClose();
  try { await invoke("clip_camera_drop", { path }); say(T("The camera of this clip is deleted.")); loadClips(); } catch (err) { say(err); }
};
listen("clip-camera", () => loadClips());

// ---------- Settings → Clipping, and the question ----------
const camPick = (area, box, place, done) => camBox(area, box, { get: () => place.v, set: (p) => { place.v = p; }, ratio: () => 16 / 9, done });
const setPlace = { v: null }, askPlace = { v: null };
const drawSet = camPick($("cam-place"), $("cam-place-box"), setPlace, () => saveCamPlace(setPlace.v));
const drawAsk = camPick($("cam-ask-place"), $("cam-ask-box"), askPlace, () => {});
async function saveCamPlace(place) {
  try { await invoke("set_camera_place", { place }); settings.camera_place = place; } catch (err) { say(err); }
}
let camNow = "off";
function camState(s) {
  camNow = s;
  $("clip-cam-state").textContent = !settings?.clip_camera ? T("Only while your camera is on in Discord. It is a loose video with your clip: you choose later whether it stays.")
    : { on: T("Your camera is coming along right now."), nocopy: T("Discord has your camera, but there is no second virtual camera Clipper can look at."),
      busy: T("Another program is looking at your camera. Close it and Clipper tries again.") }[s] || T("Waits until you clip and your camera is on in Discord.");
}
listen("camera-state", (e) => camState(e.payload));
function clipCamSettings() {
  $("clip-cam").classList.toggle("hidden", !settings.camera_possible && !settings.clip_camera);
  $("opt-clip_camera").checked = settings.clip_camera;
  $("clip-cam-where").classList.toggle("hidden", !settings.clip_camera);
  $("clip-cam-share").classList.toggle("hidden", !settings.clip_camera);
  $("opt-camera_share").checked = settings.camera_share;
  setPlace.v = settings.camera_place;
  drawSet();
  invoke("camera_state").then(camState).catch(() => {});
}
$("opt-clip_camera").onchange = (e) => setOption("clip_camera", e.target.checked).then(clipCamSettings, say);
$("opt-camera_share").onchange = (e) => setOption("camera_share", e.target.checked).catch(say);
function clipCamAsk() {
  if (!settings?.camera_possible || settings.camera_asked || !settings.setup_done || settings.clip_camera || editorOn()) return;
  askPlace.v = settings.camera_place;
  $("cam-ask").classList.remove("hidden");
  drawAsk();
  $("cam-ask-yes").focus({ preventScroll: true });
}
$("cam-ask-no").onclick = () => { $("cam-ask").classList.add("hidden"); setOption("camera_asked", true).catch(say); };
$("cam-ask-yes").onclick = async () => {
  $("cam-ask").classList.add("hidden");
  await saveCamPlace(askPlace.v);
  await setOption("clip_camera", true).then(() => say(T("Your camera comes along from now on.")), say);
  settings.camera_asked = true;
  clipCamSettings();
};

// ---------- sending ----------
// Clips with a camera: does it go along? Gives true, false, or null (not sent).
function camSendAsk(paths) {
  const n = paths.filter(camHas).length;
  if (!n) return Promise.resolve(false);
  if (settings?.camera_share) return Promise.resolve(true);   // chosen once, in Settings
  return new Promise((done) => {
    $("cam-send-text").textContent = TP(n, "Your camera is with this clip. The editor gets it as a loose video and can put it anywhere.", "Your camera is with {n} of these clips. The editor gets it as loose videos and can put them anywhere.");
    const end = (v) => { $("cam-send").classList.add("hidden"); removeEventListener("keydown", key, true); done(v); };
    const key = (e) => { if (e.key === "Escape") { e.stopImmediatePropagation(); end(null); } };
    addEventListener("keydown", key, true);
    $("cam-send").classList.remove("hidden");
    $("cam-send").onclick = (e) => { if (e.target === $("cam-send")) end(null); };
    $("cam-send-with").onclick = () => end(true);
    $("cam-send-without").onclick = () => end(false);
    $("cam-send-with").focus({ preventScroll: true });
  });
}
I18N.onLang(() => { ecDrop(false); if (settings) camState(camNow); });
if (settings) clipCamSettings();
