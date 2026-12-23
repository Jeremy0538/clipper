// First-start setup guide: keys, game sound, microphone, quality, extras.
// Every choice is saved right away through the same commands Settings uses,
// so skipping halfway keeps what was already chosen.
const suAll = [...document.querySelectorAll("#view-setup .step")];
const su = { step: 0, steps: suAll, busy: false, test: "untested" };

async function setupOpen() {
  // Known before the steps are drawn: without a camera that step isn't there.
  await Promise.race([loadCameras(), new Promise((r) => setTimeout(r, 1500))]);
  // Opened from Settings: the choices count once Save is pressed there (Cancel undoes them),
  // so the guide goes back to Settings at the end. On the first start every click counts at once.
  su.fromSettings = settingsOpen();
  const cam = camList.length > 0 || settings.camera_possible;
  su.steps = suAll.filter((s) => s.dataset.title !== "Camera" || cam);
  for (const s of suAll) s.classList.add("hidden");
  su.step = 0;
  su.shown = 0;
  su.test = "untested";
  su.micSilent = false;
  document.body.classList.add("in-setup");
  document.querySelectorAll(".view").forEach((v) => v.classList.toggle("hidden", v.id !== "view-setup"));
  $("setup-steps").replaceChildren(...su.steps.map((s, i) => {
    const li = document.createElement("li");
    const b = document.createElement("button");
    b.type = "button";
    b.innerHTML = "<i></i><span></span>";
    b.firstChild.textContent = String(i + 1);
    b.lastChild.textContent = T(s.dataset.title);
    b.title = T(s.dataset.title);
    b.onclick = () => { su.step = i; suShow(); };
    li.append(b);
    return li;
  }));
  testState("start");
  meters(true, "setup");
  suFill();
  suShow();
}

async function setupClose() {
  meters(false, "setup");
  document.body.classList.remove("in-setup");
  // The guide asked it already.
  if (settings.camera_possible && !settings.camera_asked) await setOption("camera_asked", true).catch(say);
  await invoke("finish_setup").catch(say);
  await loadSettings();
  document.querySelector(".tab.home").click();
  if (su.fromSettings) backToSettings();
}

function suShow() {
  $("su-test-video").pause();
  // Slide in the direction of travel: forward from the right, back from the left.
  const dir = su.step >= (su.shown ?? 0) ? "go-next" : "go-back";
  su.shown = su.step;
  su.steps.forEach((s, i) => {
    s.classList.remove("go-next", "go-back");
    if (i === su.step) s.classList.add(dir);
    s.classList.toggle("hidden", i !== su.step);
  });
  [...$("setup-steps").children].forEach((li, i) => {
    li.classList.toggle("done", i < su.step);
    li.classList.toggle("now", i === su.step);
    li.firstChild.setAttribute("aria-current", i === su.step ? "step" : "false");
  });
  const last = su.step === su.steps.length - 1;
  $("su-back").classList.toggle("hidden", su.step === 0);
  $("su-next").textContent = last ? T("Start using Clipper") : T("Next");
  $("su-skip").classList.toggle("hidden", last);
  if (last) suDone();
  suReady();
  suRole();
  $("view-setup").scrollTop = 0;
}

// The first step's choice (Windows): an editor needs none of the other steps.
$("su-role").onchange = () => suRole();
const suEditor = () => document.querySelector('input[name="su-role"]:checked')?.value === "editor";
function suRole() {
  const first = su.step === 0 && !$("su-role").classList.contains("hidden") && suEditor();
  if (first) $("su-next").textContent = T("Start as the editor");
  else if (su.step < su.steps.length - 1) $("su-next").textContent = T("Next");
}
async function suNext() {
  if (su.step || $("su-role").classList.contains("hidden")) return false;
  const editor = suEditor();
  if (editor === editorOn()) { if (editor) await setupClose(); return editor; }
  $("su-next").disabled = true;
  const ok = await setEditorMode(editor, editor || !!settings.receive_clips);
  $("su-next").disabled = false;
  if (ok && editor) { su.fromSettings = false; await setupClose(); }
  return editor || !ok;
}
$("su-next").onclick = async () => (await suNext()) || (su.step === su.steps.length - 1 ? setupClose() : (su.step++, suShow()));
$("su-back").onclick = () => { su.step = Math.max(0, su.step - 1); suShow(); };
$("su-skip").onclick = setupClose;
$("run-setup").onclick = setupOpen;

// ---------- fill from the current settings ----------
function radio(name, value) {
  for (const r of document.querySelectorAll(`input[name="${name}"]`)) r.checked = r.value === value;
}
function suFill() {
  const a = settings.audio;
  syncKeyLabels();
  suKeys();
  suLen();
  $("su-gm").value = a.game_mode;
  $("su-share").value = String(settings.share_mb || 0);
  const when = su.fromSettings ? T("You opened this guide from Settings. Your choices count once you press Save there.")
    : T("Every choice counts right away. You can change everything later in Settings.");
  $("su-when").textContent = when;
  $("su-done-when").textContent = su.fromSettings ? T("Press Save in Settings to keep your choices.") : T("Everything you chose is already in use.");
  $("su-discord").checked = a.discord_enabled;
  $("su-mic").checked = a.mic_enabled;
  $("su-noise").checked = a.mic_noise_suppression;
  $("su-mono").checked = !!a.mic_mono;
  radio("su-q", settings.quality);
  radio("su-mode", settings.clip_mode);
  $("su-role").classList.toggle("hidden", !settings.editor_possible);
  radio("su-role", settings.editor_mode ? "editor" : "clipper");
  $("su-storage").value = String(settings.storage_limit_gb);
  $("su-autostart").checked = settings.autostart;
  $("su-autostart_tray").checked = settings.autostart_tray;
  $("su-close_to_tray").checked = settings.close_to_tray;
  syncStartup();
  $("su-sound").checked = settings.sound;
  $("su-toast").checked = settings.toast;
  suToastKinds();
  syncClipsDir();
  const enc = $("su-encoder");
  enc.classList.toggle("warn", !settings.gpu_encoding);
  enc.textContent = settings.gpu_encoding
    ? TF("Clips are encoded by your graphics card: {encoder}. Your games keep their FPS.", { encoder: settings.encoder })
    : T("No supported graphics card found: clips are encoded by the processor. Pick Balanced or Small to keep games smooth.");
  suSync();
}
// The last step says what happens with the chosen mode.
const SU_DONE = {
  games: K("Start a game. Clipper starts clipping by itself (the dot at the bottom turns green)."),
  games_screen: K("Clipper is always clipping: your game while one runs, otherwise your screen (the dot at the bottom is green)."),
  screen: K("Clipper is always clipping your screen (the dot at the bottom is green)."),
  manual: K("Press Start clipping when you want to clip. It stays on until you stop it."),
};
function suToastKinds() {
  $("su-toast-kinds").classList.toggle("hidden", !settings.toast);
  for (const c of document.querySelectorAll("#su-toast-kinds [data-kind]")) c.checked = !(settings.toast_off || []).includes(c.dataset.kind);
}
function suKeys() {
  $("su-done-mode").textContent = T(SU_DONE[settings.clip_mode] || SU_DONE.games);
  $("su-k-clip").textContent = keyText(settings.hotkey_label);
  $("su-k-rec").textContent = keyText(settings.record_hotkey_label);
  $("su-k-shot").textContent = keyText(settings.screenshot_hotkey_label);
}
document.addEventListener("keys-changed", suKeys);

// The clip length: the same slider and quick picks as Settings.
function suLen(v = settings.buffer_secs) {
  const r = $("su-len");
  r.min = 10; r.max = settings.max_buffer_secs || 300;
  r.value = v;
  $("su-len-out").textContent = fmtClock(+v);
  for (const b of $("su-len-picks").children) b.classList.toggle("on", +b.dataset.s === +v);
}
async function suSetLen(secs) {
  try {
    settings.buffer_secs = await invoke("set_buffer", { secs });
    say(T("Saved."));
  } catch (err) { say(err); }
  suLen();
  syncLen();
  syncDock();
}
$("su-len").oninput = (e) => suLen(+e.target.value);
$("su-len").onchange = (e) => suSetLen(+e.target.value);
for (const b of $("su-len-picks").children) b.onclick = (e) => { e.preventDefault(); suSetLen(+b.dataset.s); };

function suSync() {
  const gm = $("su-gm").value;
  $("su-row-desktop").classList.toggle("hidden", gm !== "desktop");
  document.querySelector(".su-mic-on").classList.toggle("hidden", !$("su-mic").checked);
  // Only games never records the screen by itself; the choice still matters for Record.
  const mode = document.querySelector('input[name="su-mode"]:checked')?.value;
  // The screen choice only matters when Clipper records the screen by itself.
  if (typeof fold === "function") fold($("su-screen-row"), mode !== "games");
  else $("su-screen-row").classList.toggle("hidden", mode === "games");
}

// Device lists need OBS; until it's ready, say so instead of showing empty lists.
let suLoaded = false;
async function suReady() {
  const ready = status.obs === "ready";
  const o = status.obs || "";
  const pct = ready ? 100 : o.startsWith("downloading") ? +o.replace(/\D+/g, "") || 0 : null;
  $("su-rec").classList.toggle("ok", ready);
  $("su-rec").classList.toggle("bad", o.startsWith("error"));
  $("su-rec").classList.toggle("busy", pct === null);
  $("su-rec-fill").style.width = pct === null ? "" : pct + "%";
  $("su-obs").textContent = ready ? T("The recorder is ready.")
    : o.startsWith("downloading") ? TF("Downloading the recorder… {pct}%", { pct: o.replace(/\D+/g, "") })
    : o.startsWith("installing") ? T("Installing the Microsoft Visual C++ runtime the recorder needs. Windows may ask for permission.")
    : o.startsWith("error") ? TF("The recorder had a problem; Clipper keeps retrying. {error}", { error: o.replace(/^error:\s*/, "") })
    : T("Getting the recorder ready…");
  $("su-find-mic").disabled = $("su-level-mic").disabled = !ready || su.busy;
  if (!ready) {
    for (const id of ["su-mic-device", "su-desktop-device", "su-screen"]) {
      const sel = $(id);
      if (!sel.options.length) sel.replaceChildren(new Option(T("Waiting for the recorder…"), ""));
    }
    return;
  }
  if (suLoaded) return;
  suLoaded = true;
  try {
    const [ins, outs] = [await invoke("list_audio_devices", { output: false }), await invoke("list_audio_devices", { output: true })];
    suDevices("su-mic-device", ins, settings.audio.mic_device);
    suDevices("su-desktop-device", outs, settings.audio.desktop_device);
    const mons = await invoke("list_monitors");
    $("su-screen").replaceChildren(...screenOptions(mons));
    $("su-screen").value = settings.screen_monitor;
    if (!$("su-screen").value) $("su-screen").value = "primary";
  } catch (err) { suLoaded = false; say(TF("Could not list devices: {error}", { error: err })); }
}
function suDevices(id, list, current) {
  const sel = $(id);
  sel.replaceChildren(...list.map((d) => new Option(d.id === "default" ? T("Windows default") : d.name, d.id)));
  if (![...sel.options].some((o) => o.value === current)) sel.add(new Option(current, current));
  sel.value = current;
}
listen("status", () => { if (!$("view-setup").classList.contains("hidden")) suReady(); });

// ---------- saving ----------
async function suAudio(changes) {
  Object.assign(settings.audio, changes);
  showAudio(settings.audio);   // keep the Settings page in step
  await invoke("set_audio", { audio: settings.audio });
}
const suSave = (p) => p.then(() => say(T("Saved.")), say);

$("su-gm").onchange = (e) => { suSync(); suSave(suAudio({ game_mode: e.target.value })); };
$("su-share").onchange = (e) => suSave(invoke("set_share_mb", { mb: +e.target.value }).then(() => {
  settings.share_mb = +e.target.value;
  $("share-mb").value = e.target.value;
}));
$("su-desktop-device").onchange = (e) => suSave(suAudio({ desktop_device: e.target.value || "default" }));
$("su-discord").onchange = (e) => suSave(suAudio({ discord_enabled: e.target.checked }));
$("su-mic").onchange = (e) => { suSync(); suSave(suAudio({ mic_enabled: e.target.checked })); };
$("su-mic-device").onchange = (e) => suSave(suAudio({ mic_device: e.target.value || "default" }));
$("su-noise").onchange = (e) => suSave(suAudio({ mic_noise_suppression: e.target.checked }));
$("su-mono").onchange = (e) => suSave(suAudio({ mic_mono: e.target.checked }));
for (const r of document.querySelectorAll('input[name="su-q"]')) {
  r.onchange = () => suSave(invoke("set_quality", { quality: r.value }).then(() => { settings.quality = r.value; $("quality").value = r.value; }));
}
$("su-storage").onchange = (e) => suSave(invoke("set_storage_limit", { gb: +e.target.value }).then(() => { settings.storage_limit_gb = +e.target.value; }));
$("su-screen").onchange = (e) => suSave(invoke("set_screen_monitor", { monitor: e.target.value }).then(() => { settings.screen_monitor = e.target.value; }));
for (const name of ["autostart", "autostart_tray", "close_to_tray", "sound", "toast"]) {
  $("su-" + name).onchange = (e) => suSave(setOption(name, e.target.checked).then(suToastKinds));
}
for (const r of document.querySelectorAll('input[name="su-mode"]')) {
  r.onchange = () => {
    suSync();
    suSave(invoke("set_clip_mode", { mode: r.value }).then(() => { settings.clip_mode = r.value; suKeys(); syncClipping(); }));
  };
}
for (const c of document.querySelectorAll("#su-toast-kinds [data-kind]")) {
  c.onchange = () => suSave(invoke("set_toast_kind", { kind: c.dataset.kind, on: c.checked }).then(() => {
    settings.toast_off = (settings.toast_off || []).filter((k) => k !== c.dataset.kind).concat(c.checked ? [] : [c.dataset.kind]);
    syncToastKinds();
  }));
}

// ---------- microphone helpers ----------
// Loudest Mic level (dB) seen during `ms`, from the 10/s meter events.
function listenMic(ms) {
  return new Promise(async (resolve) => {
    let peak = -100;
    const un = await listen("meters", (e) => { peak = Math.max(peak, e.payload["Mic"] ?? -100); });
    setTimeout(() => { un(); resolve(peak); }, ms);
  });
}
function micMsg(t) { $("su-mic-msg").classList.remove("hidden"); $("su-mic-msg").textContent = t; }
function busy(on) { su.busy = on; suReady(); $("su-mic-device").disabled = on; }

// Try every microphone for a moment while the user talks; keep the loudest.
$("su-find-mic").onclick = async () => {
  const devs = [...$("su-mic-device").options].map((o) => ({ id: o.value, name: o.text })).filter((d) => d.id && d.id !== "default");
  if (!devs.length) return micMsg(T("No microphones found. Is one plugged in?"));
  busy(true);
  const results = [], before = settings.audio.mic_device;
  try {
    for (const [i, d] of devs.entries()) {
      micMsg(TF("Keep talking… listening to {device} ({n} of {total})", { device: d.name, n: i + 1, total: devs.length }));
      await suAudio({ mic_device: d.id, mic_enabled: true });
      await new Promise((r) => setTimeout(r, 900));   // let the new input start
      results.push({ ...d, peak: await listenMic(2500) });
    }
    results.sort((a, b) => b.peak - a.peak);
    const best = results[0];
    if (best.peak < -55) {
      await suAudio({ mic_device: before });
      $("su-mic-device").value = before;
      micMsg(T("Clipper heard nothing on any microphone. Is it muted, or did you talk during the test? Try again."));
    } else {
      await suAudio({ mic_device: best.id });
      $("su-mic-device").value = best.id;
      micMsg(TF("Found it: {device}. Now press \"Set my volume\" so your voice isn't too quiet.", { device: best.name }));
    }
  } catch (err) { micMsg(TF("Something went wrong: {error}", { error: err })); }
  busy(false);
};

// Measure the voice and set the boost so it peaks around -12 dB (yellow).
$("su-level-mic").onclick = async () => {
  busy(true);
  try {
    micMsg(T("Talk normally for 5 seconds, like you would while playing…"));
    const peak = await listenMic(5000);
    if (peak < -55) {
      micMsg(T("Clipper heard nothing. Check the device above (or use \"Find my microphone\") and try again."));
    } else {
      const old = settings.audio.mic_boost_db || 0;
      let boost = Math.max(0, Math.min(30, Math.round(old + (-12 - peak))));
      if (Math.abs(boost - old) <= 2) boost = old;   // close enough: don't keep nudging
      await suAudio({ mic_boost_db: boost });
      micMsg(boost === old ? T("Your volume is good as it is.")
        : boost >= 30 && peak < -24 ? T("Boosted as much as possible (+30 dB). Your mic is very quiet: raise it in Windows sound settings too.")
        : TF("Done: your voice is boosted by {db} dB. Talk again to see the bar reach yellow.", { db: boost }));
    }
  } catch (err) { micMsg(TF("Something went wrong: {error}", { error: err })); }
  busy(false);
};

// ---------- test clip ----------
// Clip ~10 s of whatever runs now (the game, else the screen), play it back here and
// say per source whether Clipper heard it. Three states: start, running, done.
function testMsg(t) { $("su-test-msg").classList.toggle("hidden", !t); $("su-test-msg").textContent = t || ""; }
function testState(st) { $("su-test-box").dataset.state = st; if (st !== "done") $("su-test-video").pause(); }
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// The path of the next saved video clip, or null after `ms`. Screenshots and
// clips recovered from an earlier run also send clip-saved: skip those.
function nextClip(ms) {
  return new Promise(async (resolve) => {
    let done = false;
    const isTestClip = (p) => /\.(mp4|mkv|mov)$/i.test(p) && !/[\\/]Recovered[\\/]/.test(p);
    const un = await listen("clip-saved", (e) => {
      if (!done && isTestClip(String(e.payload))) { done = true; un(); resolve(e.payload); }
    });
    setTimeout(() => { if (!done) { done = true; un(); resolve(null); } }, ms);
  });
}

// Loudest level per source while the test runs (the same inputs as the meters).
const HEARD_DB = -55;
async function listenSources() {
  const peak = { game: -100, discord: -100, mic: -100 };
  const un = await listen("meters", (e) => {
    for (const [name, db] of Object.entries(e.payload || {})) {
      const k = name === "Mic" ? "mic" : name === "Discord" ? "discord"
        : (name === "Game Audio" || name === "Game Capture" || name.startsWith("Sound: ")) ? "game" : null;
      if (k) peak[k] = Math.max(peak[k], db);
    }
  });
  return { peak, stop: un };
}

function showResults(peak) {
  const a = settings.audio;
  const rows = [
    [T("Picture"), "ok", T("Recorded")],
    [T("Game sound"), a.game_mode === "off" ? "off" : peak.game > HEARD_DB ? "ok" : "quiet",
      a.game_mode === "off" ? T("Off") : peak.game > HEARD_DB ? T("Heard") : T("Nothing heard. Was the game making sound?")],
    [T("Discord"), !a.discord_enabled ? "off" : peak.discord > HEARD_DB ? "ok" : "quiet",
      !a.discord_enabled ? T("Off") : peak.discord > HEARD_DB ? T("Heard") : T("Nothing heard (fine if you weren't in a call)")],
    [T("Microphone"), !a.mic_enabled ? "off" : peak.mic > HEARD_DB ? "ok" : "bad",
      !a.mic_enabled ? T("Off") : peak.mic > HEARD_DB ? T("Heard") : T("Nothing heard")],
  ];
  $("su-results").replaceChildren(...rows.map(([what, cls, text]) => {
    const li = document.createElement("li");
    li.className = cls;
    li.innerHTML = "<i></i><b></b><span></span>";
    li.children[1].textContent = what;
    li.children[2].textContent = text;
    return li;
  }));
  su.micSilent = a.mic_enabled && peak.mic <= HEARD_DB;
  $("su-mic-fix").classList.toggle("hidden", !su.micSilent);
}

async function runTest() {
  testMsg("");
  if (status.obs !== "ready") return testMsg(T("The recorder isn't ready yet. Wait a moment and try again."));
  if (status.recording) return testMsg(T("A recording is running. Stop it first."));
  testState("run");
  $("su-test-fill").style.width = "0%";
  const startedHere = !status.buffer;
  uiLog(`setup test clip: start (game: ${status.game || "none"}, buffer was ${status.buffer ? "on" : "off"})`);
  let ears = null;
  try {
    if (startedHere) {
      $("su-test-now").textContent = T("Starting…");
      await invoke("start_buffer");
    }
    ears = await listenSources();
    for (let s = 10; s > 0; s--) {
      $("su-test-now").textContent = status.game ? TF("Recording {game}… talk and make some sound. {s}", { game: status.game, s })
        : TF("Recording your screen… talk and make some sound. {s}", { s });
      $("su-test-fill").style.width = `${(11 - s) * 10}%`;
      await sleep(1000);
    }
    ears.stop();
    $("su-test-now").textContent = T("Saving…");
    const saved = nextClip(20000);
    await invoke("save_clip", { secs: 10 });
    const path = await saved;
    if (!path) throw T("the clip was not saved in time. Use \"Report a problem\" in Settings so the log can be checked.");
    uiLog(`setup test clip: saved ${path}, peaks ${JSON.stringify(ears.peak)}`);
    showResults(ears.peak);
    su.test = su.micSilent ? "silent" : "ok";
    const v = $("su-test-video");
    v.src = videoSrc(path);
    testState("done");
    v.play().catch(() => {});
  } catch (err) {
    ears?.stop();
    uiLog(`setup test clip failed: ${err}`);
    su.test = "failed";
    testState("start");
    testMsg(TF("The test clip failed: {error}", { error: err }));
  } finally {
    // With a game running, clipping stays on: stopping it by hand would also
    // switch off auto-clipping for that game for the rest of the session.
    if (startedHere && !status.game) await invoke("stop_buffer").catch(() => {});
  }
}
$("su-test").onclick = runTest;
$("su-test-again").onclick = runTest;
// A silent microphone: back to Sound, where "Find my microphone" runs at once.
$("su-fix-mic").onclick = () => {
  su.step = su.steps.findIndex((s) => s.dataset.title === "Sound");
  suShow();
  $("su-find-mic").click();
};

// The last step: what happened with the test clip.
function suDone() {
  const box = $("su-done-test");
  const t = { ok: [T("The test clip worked: picture and sound are recorded."), "ok"],
    silent: [T("The test clip was made, but your microphone was silent. Check it under Sound."), "warn"],
    failed: [T("The test clip failed. You can try it again later from Settings → General → Setup guide."), "warn"],
    untested: [T("Not tested yet. You can make a test clip later from Settings → General → Setup guide."), ""] }[su.test];
  box.textContent = t[0];
  box.className = "callout " + t[1];
}

// Another language (the first step has the choice): write the guide's own texts again.
I18N.onLang(() => {
  if ($("view-setup").classList.contains("hidden")) return;
  [...$("setup-steps").children].forEach((li, i) => {
    li.firstChild.lastChild.textContent = li.firstChild.title = T(su.steps[i].dataset.title);
  });
  if (su.step === su.steps.length - 1) suDone();
  const last = su.step === su.steps.length - 1;
  $("su-next").textContent = last ? T("Start using Clipper") : T("Next");
  suFill();
  suLoaded = false; suReady();
});

// ---------- open on the first start ----------
const suWait = setInterval(() => {
  if (!settings) return;
  clearInterval(suWait);
  if (!settings.setup_done) setupOpen();
}, 100);
