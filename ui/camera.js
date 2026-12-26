// The editor's Camera tab (0.10): record yourself, as a piece of the video or over a clip.
// The camera is only on while this tab is open and after a click on "Turn the camera on".
// What is recorded goes to disk every second (project_cam), so a crash loses a second at most.
const cam = { stream: null, rec: null, busy: false, id: "", from: 0, at: 0, tick: 0, over: localStorage.getItem("cam-over") === "1", queue: Promise.resolve(), done: null, turn: 0 };
const CAM_TYPES = ["video/webm;codecs=h264,opus", "video/webm;codecs=vp8,opus", "video/webm"];

// The chosen camera and microphone, and no other: as a mere wish ("ideal") the browser takes
// another camera that fits the picture size better. One that is gone is left out.
async function camOpen(cid, mid) {
  const only = (id) => (id ? { deviceId: { exact: id } } : {});
  const ways = [[cid, mid], [cid, ""], ["", mid], ["", ""]].filter(([c, m], i, all) => all.findIndex(([a, b]) => (a || "") === (c || "") && (b || "") === (m || "")) === i);
  for (const [c, m] of ways) {
    try {
      const s = await navigator.mediaDevices.getUserMedia({
        video: { ...only(c), width: { ideal: 1920 }, height: { ideal: 1080 }, frameRate: { ideal: 60 } },
        audio: { ...only(m), echoCancellation: true, noiseSuppression: true },
      });
      if (cid && !c) localStorage.removeItem("cam-id");
      if (mid && !m) localStorage.removeItem("cam-mic");
      return s;
    } catch (err) {
      if (!["OverconstrainedError", "NotFoundError"].includes(err?.name) || !(c || m)) throw err;
    }
  }
}
// Another camera or microphone. If it doesn't start, the ones from before come back.
async function camSwitch(key, id) {
  const now = (kind) => cam.stream?.getTracks().find((t) => t.kind === kind)?.getSettings().deviceId || "";
  const was = { "cam-id": now("video"), "cam-mic": now("audio") };
  localStorage.setItem(key, id);
  await camOn();
  if (cam.stream || !cam.error || st.tab !== "camera" || !st.doc) return;
  const why = cam.error;
  for (const k in was) if (was[k]) localStorage.setItem(k, was[k]);
  cam.error = "";
  await camOn();
  if (cam.stream) moSay(why);
}

async function camOn() {
  if (cam.busy) return;
  cam.busy = true;
  const turn = ++cam.turn, cid = localStorage.getItem("cam-id"), mid = localStorage.getItem("cam-mic");
  camDraw();
  try {
    cam.stream?.getTracks().forEach((t) => t.stop());
    cam.stream = null;
    const s = await camOpen(cid, mid);
    // The tab was left while Windows was still starting the camera.
    if (turn !== cam.turn || st.tab !== "camera" || !st.doc) { s.getTracks().forEach((t) => t.stop()); return; }
    cam.stream = s;
    cam.all = await navigator.mediaDevices.enumerateDevices();
    s.getVideoTracks()[0].onended = () => { if (cam.stream === s) { camClose(); camDraw(); moSay(T("The camera was unplugged or another program took it.")); } };
  } catch (err) {
    uiLog("camera: " + err);
    cam.error = err?.name === "NotAllowedError" ? T("Windows doesn't let Clipper use the camera. Turn it on in Windows: Settings → Privacy → Camera, and also for the microphone.")
      : err?.name === "NotFoundError" ? T("No camera or no microphone found. Plug it in and try again.")
      : T("The camera doesn't start. Another program, like Discord, may be using it. Turn it off there and try again.");
    // A camera that was chosen before and is gone now: next time any camera will do.
    localStorage.removeItem("cam-id"); localStorage.removeItem("cam-mic");
  } finally { cam.busy = false; if (turn === cam.turn) camDraw(); }
}
function camOff() {
  cam.turn++;
  cam.stream?.getTracks().forEach((t) => t.stop());
  cam.stream = null;
}
// Leaving the tab or the editor: what is being recorded is kept.
async function camClose() { cam.error = ""; if (cam.rec) await camStop(); camOff(); }

function camStart() {
  if (!cam.stream || cam.rec) return;
  const type = CAM_TYPES.find((t) => MediaRecorder.isTypeSupported(t)), r = new MediaRecorder(cam.stream, { mimeType: type, videoBitsPerSecond: 16e6, audioBitsPerSecond: 192e3 });
  const id = st.id, rec = stUid();
  let failed = null;
  cam.queue = Promise.resolve();
  r.ondataavailable = (e) => {
    if (!e.data.size) return;
    cam.queue = cam.queue.then(async () => { if (!failed) await invoke("project_cam", new Uint8Array(await e.data.arrayBuffer()), { headers: { "x-project": id, "x-rec": rec } }); }).catch((err) => { failed = err; if (r.state !== "inactive") camStop(); });
  };
  cam.done = new Promise((ok) => { r.onstop = () => cam.queue.then(() => ok(failed)); });
  cam.rec = r; cam.id = rec; cam.at = Math.round(st.t); cam.from = performance.now(); cam.wasOver = cam.over && st.doc.items.length > 0;
  r.start(1000);
  if (cam.wasOver) stPlay();
  cam.tick = setInterval(camTime, 200);
  camDraw();
}
async function camStop() {
  const r = cam.rec, id = st.id, doc = st.doc;
  if (!r) return cam.saving;
  cam.rec = null;
  clearInterval(cam.tick);
  if (cam.wasOver) stPause();
  if (r.state !== "inactive") r.stop();
  cam.saving = (async () => {
    camDraw();
    try {
      const failed = await cam.done;
      if (failed) uiLog("camera: " + failed);
      const m = await invoke("project_cam_done", { id, rec: cam.id });
      if (st.doc !== doc) return;
      const k = stUid();
      doc.media[k] = { ...m, name: T("Camera"), added: true, cam: true };
      if (cam.wasOver) { const l = mediaLayer(k, cam.at, 0); stEdit(() => { frameStart(l); camCorner(l); const o = itemAt(l.at); if (o) tieTo(l, o.i); }); } else addMain(k, cam.at);
      moSay(cam.wasOver ? T("Your camera lies over the clips. Drag it in the video to where you want it.") : T("Your recording is a piece of the video now."));
    } catch (err) { say(err); }
    cam.saving = null;
    camDraw();
  })();
  return cam.saving;
}
// Recorded, but Clipper stopped before it was saved.
async function camLeft(id, doc) {
  const v = await invoke("project_cam_left", { id }).catch(() => []);
  if (!v.length || st.doc !== doc) return;
  for (const m of v) doc.media[stUid()] = { ...m, name: T("Camera"), added: true, cam: true };
  stSave();
  if (st.tab === "photos") stTab("photos", true);
  moSay(T("A camera recording that was cut off is back. You find it under Photos."));
}
const camTime = () => { const e = $("cam-time"); if (e) e.textContent = stTime((performance.now() - cam.from) / 1000 * FPS); };

function camDraw() { if (st.doc && st.tab === "camera") stTab("camera", true); }
function camPanel() {
  if (cam.saving) return [hint(T("Saving your recording…"))];
  if (!cam.stream) {
    const on = btn(cam.busy ? T("Starting…") : T("Turn the camera on"), camOn, "primary wide");
    on.disabled = cam.busy;
    return [on, ...(cam.error ? [mk("p", "st-err", cam.error)] : []), hint(T("Record yourself, with sound. The camera goes off when you leave this tab."))];
  }
  const v = mk("video", "cam-view"), go = btn("", () => (cam.rec ? camStop() : camStart()), "wide cam-go" + (cam.rec ? " on" : " primary"));
  v.srcObject = cam.stream; v.muted = true; v.autoplay = true; v.playsInline = true;
  go.append(cam.rec ? T("Stop and keep it") : T("Record"));
  if (cam.rec) { const t = mk("span", "cam-time", stTime((performance.now() - cam.from) / 1000 * FPS)); t.id = "cam-time"; go.append(t); }
  const pick = (label, kind, key) => {
    const row = mk("label", "st-row"), s = mk("select"), now = cam.stream.getTracks().find((t) => t.kind === kind.slice(0, 5))?.getSettings().deviceId;
    for (const d of cam.all.filter((x) => x.kind === kind && !["default", "communications"].includes(x.deviceId))) s.add(new Option(d.label || label, d.deviceId, false, d.deviceId === now));
    s.onchange = () => camSwitch(key, s.value);
    s.disabled = !!cam.rec;
    row.append(mk("span", "", label), s);
    window.enhanceSelect?.(s);
    return row;
  };
  const how = chips(T("Where does it go?"), [[false, T("A piece of its own")], [true, T("Over the clip")]], cam.over, (o) => { cam.over = o; localStorage.setItem("cam-over", o ? "1" : "0"); camDraw(); });
  for (const b of how.querySelectorAll("button")) b.disabled = !!cam.rec;
  return [v, go, how, hint(cam.over ? T("Your video plays along from the line while you talk. Use a headset, or the sound gets in twice.") : T("It comes between two clips, at the line.")),
    pick(T("Camera"), "videoinput", "cam-id"), pick(T("Microphone"), "audioinput", "cam-mic"), frameSetting()];
}
document.addEventListener("visibilitychange", () => { if (document.hidden && cam.stream && !cam.rec) { camOff(); camDraw(); } });

// ---------- where the camera is, next to the game ----------
function camCorner(l) { Object.assign(l, { s: .3 }); const r = rectOf(l), pad = st.doc.h * .03; l.x = 1 - (r.w / 2 + pad) / st.doc.w; l.y = 1 - (r.h / 2 + pad) / st.doc.h; }
// "corner", "side" (next to each other) or "only". The clip under it is cut where this layer
// starts and ends, so the rest of it stays as it was.
function camPlace(l, how) {
  stEdit(() => {
    for (const t of [l.at, l.at + l.len]) { const m = itemAt(t); if (m && t - m.at >= 6 && m.at + m.i.len - t >= 6) cutItem(m.i, t - m.at); }
    const s = starts(), under = st.doc.items.filter((i, k) => Math.min(s[k] + i.len, l.at + l.len) - Math.max(s[k], l.at) > 6);
    for (const i of under) for (const k of ["s", "x", "y"]) delete i[k];
    delete l.crop;
    if (how === "corner") camCorner(l);
    if (how === "only") Object.assign(l, { s: 1, x: .5, y: .5 });
    if (how === "side") {
      Object.assign(l, { s: 1 }); l.s = Math.min(1, st.doc.w * .34 / rectOf(l).w); l.x = .825; l.y = .5;
      for (const i of under) { i.s = 1; i.s = Math.min(1, st.doc.w * .64 / rectOf(i).w); i.x = .325; }
    }
  });
}
const placeBlock = (l) => block(T("Next to the clip"), chips("", [["corner", T("In the corner")], ["side", T("Side by side")], ["only", T("Only this")]], null, (k) => camPlace(l, k)));
