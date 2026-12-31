const { invoke: tauriInvoke, convertFileSrc } = window.__TAURI__.core;
// A video's address: on Linux from Clipper's own server (media.rs), WebKit can't seek otherwise.
const videoSrc = (path) => window.CLIPPER_MEDIA ? window.CLIPPER_MEDIA + path.split("/").map(encodeURIComponent).join("/") : convertFileSrc(path);
// Linux: the title bar can be hidden (Settings → Appearance). From the first frame, so nothing jumps.
const showTitlebar = (on) => document.documentElement.classList.toggle("no-titlebar", !on);
showTitlebar(!window.CLIPPER_NO_TITLEBAR);
// Every call that changes a setting while Settings is open re-checks whether
// Save/Cancel should show (see settingsDirtyCheck).
const SETTING_CMD = /^(set_(?!meters$|frame_color$|favorite$|clips_dir$)|add_custom_game$|remove_custom_game$)/;
// Shared icons, so every menu arrow and every "done" tick looks the same.
const CARET_SVG = '<svg class="ico caret" viewBox="0 0 24 24" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg>';
const CHECK_SVG = '<svg class="ico" viewBox="0 0 24 24" aria-hidden="true"><path d="m5 12.5 4.5 4.5L19 7.5"/></svg>';
const touchedGames = new Set();   // games switched in Settings since it opened
async function invoke(cmd, args, options) {
  if (cmd === "set_game_enabled" && args?.name) touchedGames.add(args.name);
  try { return await tauriInvoke(cmd, args, options); }
  catch (e) { if (cmd !== "ui_log" && e && e !== "stopped") uiLog(`${cmd} failed: ${e}`); throw e; }   // what the user got to see, also in a report
  finally { if (SETTING_CMD.test(cmd)) settingsDirtyCheck(); }
}
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);
let status = { obs: "", buffer: false, game: null };
let settings = null;
let camNow = "off", camList = [];   // clipcam.js fills them; the bar at the bottom shows them

// The bottom bar's left side shows one of three panels: what Clipper follows (who),
// what was just saved (note, with Copy) or a short message (msg). Messages go away
// after a while; they aren't a log.
const dk = { panel: "who", note: null, noteTimer: 0, msgTimer: 0, hover: false, savedAt: 0, full: 1, sig: "" };
const put = (el, t) => { if (el.textContent !== t) el.textContent = t; };
function dockPanel(which) {
  if (dk.panel === which) return;
  const old = dk.panel;
  dk.panel = which;
  for (const [k, el] of [["who", $("dk-who")], ["note", $("dk-note")], ["msg", $("msg").parentNode]]) {
    el.classList.toggle("shown", k === which);
    el.classList.toggle("gone", k === old);   // leaves upwards; the next one comes up from below
  }
  setTimeout(() => { for (const el of document.querySelectorAll(".dock .swap > .gone")) el.classList.remove("gone"); }, 240);
}
function say(t) {
  t = t == null ? "" : String(t);
  if (document.body.classList.contains("editor-mode")) return moSay(t);
  clearTimeout(dk.msgTimer);
  const back = () => { if (dk.panel === "msg") dockPanel(dk.note ? "note" : "who"); };
  if (!t) return back();
  put($("msg"), t);
  $("msg").parentNode.title = t;
  dockPanel("msg");
  // Long enough to read: about 2 s plus a little per word, at most 6 s.
  dk.msgTimer = setTimeout(back, Math.min(6000, 1800 + 45 * t.length));
}
/** A button that can't be used now says why. */
function stCan(id, can, does, why) { const b = $(id), t = can ? does : why; b.disabled = !can; if (b.title !== t) b.title = t; }
const uiLogged = new Map();   // the same line at most once a minute: an error in every frame would push the rest out of the log
function uiLog(m) {
  m = String(m); const now = performance.now();
  if (now - uiLogged.get(m) < 60000) return;
  if (uiLogged.size > 200) uiLogged.clear();
  uiLogged.set(m, now);
  tauriInvoke("ui_log", { msg: m }).catch(() => {});
}
const where = (e) => (e?.stack ? " | " + e.stack.split("\n").slice(0, 5).map((l) => l.trim()).join(" < ") : "");
// "ResizeObserver loop" is the browser's own remark: nothing is wrong.
window.addEventListener("error", (e) => { if (!e.message.startsWith("ResizeObserver loop")) uiLog(`error: ${e.message} @ ${e.filename}:${e.lineno}${where(e.error)}`); });
window.addEventListener("unhandledrejection", (e) => uiLog(`unhandled: ${e.reason}${where(e.reason)}`));

// Everything clickable answers a click the same way: a short, small dip
// (restarted on each click), no bounce. Buttons to 96 %; clip thumbnails and
// choice cards to 98.5 %. Rows with a switch don't dip: the switch moves.
// Dropdowns are left out: there the menu unrolls and the arrow turns, as in Games & apps.
const SOFT_TAP = ".thumb, .choice";
document.addEventListener("click", (e) => {
  const t = e.target.closest?.("button, " + SOFT_TAP);
  if (!t || t.disabled || t.matches("[aria-expanded], [aria-haspopup], .select-menu button, .share-menu:not(.tm-box) button, .lib-pop.list button")) return;
  const cls = t.matches("button") ? "tap" : "tap-soft";
  t.classList.remove(cls);
  void t.offsetWidth;   // restart the animation
  t.classList.add(cls);
}, true);
document.addEventListener("animationend", (e) => {
  if (e.animationName === "tap") e.target.classList.remove("tap");
  if (e.animationName === "tap-soft") e.target.classList.remove("tap-soft");
});
const motionOk = () => !matchMedia("(prefers-reduced-motion: reduce)").matches;
// Let an exit animation play before the list redraws.
const afterAnim = (ms) => new Promise((r) => setTimeout(r, motionOk() ? ms : 0));

// ---------- volume sliders ----------
// The first 60 % of the track is 0-100 % (as recorded), the rest boosts up to
// data-max (300 in Settings, 500 in the editor). The input runs 0-1000 inside;
// volGet/volSet speak percent. Near 100 % it snaps; double-click resets.
const BOOST_AT = 0.6;
const volMax = (r) => +r.dataset.max || 300;
function volGet(r) {
  const f = r.value / 1000, max = volMax(r);
  let v = f <= BOOST_AT ? f / BOOST_AT * 100 : 100 + (f - BOOST_AT) / (1 - BOOST_AT) * (max - 100);
  v = Math.round(v / 5) * 5;
  return Math.abs(v - 100) <= 5 ? 100 : v;
}
function volPaint(r) {
  const v = volGet(r);
  r.style.setProperty("--fill", r.value / 10 + "%");
  r.classList.toggle("boosted", v > 100);
  const out = r.parentElement?.querySelector("output") || r.closest(".track")?.querySelector("output");
  if (out) { out.textContent = v + "%"; out.classList.toggle("boosted", v > 100); out.title = v > 100 ? T("Boosted above the recorded volume") : ""; }
}
function volSet(r, v) {
  const max = volMax(r);
  v = Math.max(0, Math.min(max, v));
  r.value = Math.round((v <= 100 ? v / 100 * BOOST_AT : BOOST_AT + (v - 100) / (max - 100) * (1 - BOOST_AT)) * 1000);
  volPaint(r);
}
// Makes an <input type=range class=vol> behave: snaps to 100 % on release,
// paints while dragging, double-click = 100 %. `changed(percent)` on each move.
function volInit(r, changed) {
  r.type = "range"; r.min = 0; r.max = 1000; r.step = 1;
  r.classList.add("vol");
  r.addEventListener("input", () => { volPaint(r); changed(volGet(r)); });
  r.addEventListener("change", () => { volSet(r, volGet(r)); });
  r.addEventListener("dblclick", () => { volSet(r, 100); changed(100); });
}

// ---------- tabs ----------
for (const tab of document.querySelectorAll(".tab")) {
  tab.onclick = () => {
    // Settings is a window over the app: the gear opens it, or cancels it when open.
    if (tab.dataset.view === "settings") return settingsOpen() ? cancelSettings() : openSettings();
    if (settingsOpen()) closeSettings();
    if (ed.info) closeEditor();
    document.querySelectorAll(".tab").forEach((t) => t.classList.toggle("active", t === tab));
    document.querySelectorAll(".view:not(#view-settings)").forEach((v) => v.classList.toggle("hidden", v.id !== "view-" + tab.dataset.view));
  };
}

// ---------- settings window ----------
// Changes apply as they are made (so theme and audio can be tried out); Save
// keeps them, Cancel puts back what was there when the window opened.
// Not undone: a moved clips folder (the files have moved) and a removed added app.
let settingsSnap = null;
// What Cancel puts back (see cancelSettings); Save/Cancel only show when one differs.
const UNDOABLE = ["sound", "toast", "autostart", "autostart_tray", "close_to_tray", "hide_titlebar", "test_builds", "clipping_enabled", "clip_mode",
  "ui_scale", "share_mb", "toast_off", "buffer_secs", "quality", "hdr", "screen_monitor", "storage_limit_gb", "theme", "accent", "accent_color", "audio",
  "hotkey", "record_hotkey", "screenshot_hotkey", "master_hotkey", "buffer_hotkey", "short_hotkey", "long_hotkey",
  "short_secs", "long_secs", "per_game", "language", "clip_camera", "camera_share", "camera_place", "camera_id"];
function settingsDiffer(a, b, ga, gb) {
  const norm = (k, v) => k === "ui_scale" ? (v === 1 ? 0 : v || 0) : k === "share_mb" ? (v || 0) : k === "toast_off" ? [...(v || [])].sort() : v;
  if (UNDOABLE.some((k) => JSON.stringify(norm(k, a[k])) !== JSON.stringify(norm(k, b[k])))) return true;
  const key = (gs) => JSON.stringify(gs.map((g) => [g.name, !!g.enabled]).sort());
  return key(ga) !== key(gb);
}
let dirtyTimer;
function settingsDirtyCheck() {
  clearTimeout(dirtyTimer);
  dirtyTimer = setTimeout(async () => {
    const snap = settingsSnap;
    if (!snap || cancelling || !settingsOpen()) return;
    try {
      const [s, g] = await Promise.all([tauriInvoke("get_settings"), tauriInvoke("list_games")]);
      if (snap === settingsSnap) { setDirty(settingsDiffer(s, snap.s, g, snap.games) || LV.now !== LV.was); settingsSync(s); }
    } catch (err) { uiLog("settings check: " + err); }
  }, 120);
}
const settingsOpen = () => !$("view-settings").classList.contains("hidden") && !$("view-settings").classList.contains("closing");
let settingsCloseTimer;
async function openSettings() {
  settingsSnap = null;
  touchedGames.clear();
  setDirty(false);
  settingsViewOnOpen();
  lvFirst(); LV.was = LV.now;
  clearTimeout(settingsCloseTimer);
  $("view-settings").classList.remove("hidden", "closing");
  $("tab-settings").classList.add("active");
  loadDevices(); loadGames(); loadMonitors(); loadCameras();
  meters(true);
  try {
    const [s, g] = await Promise.all([invoke("get_settings"), invoke("list_games")]);
    settingsSnap = { s, games: g };
    settingsSync(s);
  } catch (err) { uiLog("settings snapshot: " + err); }
}
function closeSettings() {
  // Fade out, then hide (settingsOpen() is already false while it fades).
  const v = $("view-settings");
  if (!v.classList.contains("hidden")) {
    v.classList.add("closing");
    clearTimeout(settingsCloseTimer);
    settingsCloseTimer = setTimeout(() => { v.classList.add("hidden"); v.classList.remove("closing"); }, matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : 160);
  }
  $("tab-settings").classList.remove("active");
  meters(false);
  settingsSnap = null;
  lvApply();
}
$("set-save").onclick = () => { flushAudio(true); closeSettings(); };   // every change is stored already
$("set-cancel").onclick = $("set-x").onclick = () => cancelSettings();
let cancelling = false;
async function cancelSettings() {
  const snap = settingsSnap;
  if (cancelling) return;
  await flushAudio(false);   // a slider moved just now: not stored, and now never
  if (LV.was) lvSet(LV.was);
  if (!snap) return closeSettings();
  cancelling = true;
  const o = snap.s;
  let undone = 0;
  const run = async (cmd, args) => { undone++; await invoke(cmd, args).catch((e) => uiLog(`undo ${cmd}: ${e}`)); };
  try {
    const now = await invoke("get_settings");
    for (const k of ["sound", "toast", "autostart", "autostart_tray", "close_to_tray", "hide_titlebar", "test_builds", "clip_camera", "camera_share"]) {
      if (now[k] !== o[k]) await run("set_option", { name: k, value: o[k] });
    }
    if (JSON.stringify(now.camera_place) !== JSON.stringify(o.camera_place)) await run("set_camera_place", { place: o.camera_place });
    if ((now.camera_id || "") !== (o.camera_id || "")) await run("set_camera", { id: o.camera_id || "", name: o.camera_name || "" });
    if (now.clipping_enabled !== o.clipping_enabled) await run("set_clipping_enabled", { on: o.clipping_enabled });
    if (now.clip_mode !== o.clip_mode) await run("set_clip_mode", { mode: o.clip_mode });
    if ((now.ui_scale || 0) !== (o.ui_scale || 0)) await run("set_ui_scale", { scale: o.ui_scale || 0 });
    if ((now.share_mb || 0) !== (o.share_mb || 0)) await run("set_share_mb", { mb: o.share_mb || 0 });
    for (const kind of ["saved", "game", "clipping", "problems", "other"]) {
      const was = !(o.toast_off || []).includes(kind);
      if (was !== !(now.toast_off || []).includes(kind)) await run("set_toast_kind", { kind, on: was });
    }
    if (now.buffer_secs !== o.buffer_secs) await run("set_buffer", { secs: o.buffer_secs });
    if (now.quality !== o.quality) await run("set_quality", { quality: o.quality });
    if (!!now.hdr !== !!o.hdr) await run("set_hdr", { on: !!o.hdr });
    if (now.screen_monitor !== o.screen_monitor) await run("set_screen_monitor", { monitor: o.screen_monitor });
    if (now.storage_limit_gb !== o.storage_limit_gb) await run("set_storage_limit", { gb: o.storage_limit_gb });
    if (now.theme !== o.theme) await run("set_theme", { theme: o.theme });
    if (now.accent !== o.accent || now.accent_color !== o.accent_color) await run("set_accent", { accent: o.accent, color: o.accent_color });
    if (now.theme !== o.theme || now.accent !== o.accent || now.accent_color !== o.accent_color)
      applyTheme(o.theme, { accent: o.accent, own: o.accent_color });
    if (now.language !== o.language) { undone++; await setLanguage(o.language).catch((e) => uiLog(`undo set_language: ${e}`)); }
    if (JSON.stringify(now.audio) !== JSON.stringify(o.audio)) await run("set_audio", { audio: o.audio });
    // Keys that were swapped can only go back one after the other: a key is
    // refused while another slot still has it. Retry until nothing changes.
    for (const w of ["short", "long"]) if (now[w + "_secs"] !== o[w + "_secs"]) await run("set_clip_len", { which: w, secs: o[w + "_secs"] });
    for (const name of new Set([...Object.keys(now.per_game || {}), ...Object.keys(o.per_game || {})]))
      if (JSON.stringify(now.per_game?.[name] || {}) !== JSON.stringify(o.per_game?.[name] || {}))
        await run("set_game_override", { name, settings: o.per_game?.[name] || {} });
    let keys = [["clip", "hotkey"], ["record", "record_hotkey"], ["screenshot", "screenshot_hotkey"], ["short", "short_hotkey"], ["long", "long_hotkey"],
      ["master", "master_hotkey"], ["buffer", "buffer_hotkey"]].filter(([, k]) => JSON.stringify(now[k]) !== JSON.stringify(o[k]));
    // Two keys that changed places can never go back one by one: free them first.
    if (keys.length > 1) for (const [which] of keys) await run("set_hotkey", { hotkey: { code: "", shift: false, ctrl: false, alt: false }, which });
    for (let round = 0; keys.length && round < keys.length + 1; round++) {
      const left = [];
      for (const [which, key] of keys) {
        undone++;
        try { await invoke("set_hotkey", { hotkey: o[key], which }); } catch (e) { left.push([which, key]); if (round >= 4) uiLog(`undo set_hotkey: ${e}`); }
      }
      if (left.length === keys.length) { uiLog("undo: some keys could not be put back"); break; }
      keys = left;
    }
    const was = new Map(snap.games.map((g) => [g.name, g]));
    for (const g of await invoke("list_games")) {
      const old = was.get(g.name);
      if (!old && g.custom) await run("remove_custom_game", { name: g.name });
      else if (old && old.enabled !== g.enabled) await run("set_game_enabled", { name: g.name, enabled: old.enabled });
    }
  } catch (err) { say(err); }
  cancelling = false;
  closeSettings();
  await loadSettings();
  loadGames();
  if (undone) say(T("Changes undone."));
}
window.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && !$("whatsnew").classList.contains("hidden")) return $("whatsnew-close").click();
  if (e.key !== "Escape" || !settingsOpen() || listening || !$("picker").classList.contains("hidden")) return;
  if (document.querySelector(".share-menu:not(.hidden)")) return;
  cancelSettings();
});

// ---------- settings sections ----------
function showSection(name) {
  for (const b of document.querySelectorAll(".set-nav button")) b.classList.toggle("active", b.dataset.sec === name);
  for (const s of document.querySelectorAll(".sec")) s.classList.toggle("hidden", s.dataset.sec !== name);
  document.querySelector(".set-body").scrollTop = 0;
  if (name !== "simple") localStorage.setItem("clipper-set-sec", name);   // Advanced opens there next time
}
for (const b of document.querySelectorAll(".set-nav button")) b.onclick = () => { findClear(); showSection(b.dataset.sec); };

// "What to record without a game": the same choices in Settings and the setup guide.
function screenOptions(mons) {
  return [new Option(T("Main screen"), "primary"), new Option(T("Screen I'm using (follows the active window)"), "focused"),
    new Option(T("Active window only"), "window"), new Option(T("All screens together"), "all"),
    ...mons.map((m) => new Option(`${m.name.split(":")[0]} (${m.w}×${m.h})`, m.id))];
}

// ---------- status ----------
const fmtClock = (s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;
// Sizes in the unit that fits: 512 KB, 84 MB, 1.2 GB, 2.05 TB.
function fmtSize(b) {
  const u = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  while (b >= 1000 && i < u.length - 1) { b /= 1000; i++; }
  const one = i >= 2 && b < 10;
  return `${NUM(one ? Math.round(b * 10) / 10 : Math.round(b), one ? { minimumFractionDigits: 1, maximumFractionDigits: 1 } : undefined)} ${u[i]}`;
}
// A clip's date and time, in the language's style: "19 Dec 2026, 14:03" / "19 dec 2026, 14:03".
const fmtWhen = (t) => `${DAY(new Date(t * 1000), { dateStyle: "medium" })}, ${new Date(t * 1000).toLocaleTimeString(LOC(), { timeStyle: "short" })}`;

function render() {
  const ready = status.obs === "ready";
  if (status.game !== lastIconGame) { lastIconGame = status.game; if (status.game) loadIcons(); }
  syncDock();
  // Once per OBS start (each call creates probe inputs in OBS); "Refresh" retries by hand.
  if (ready && settings && !devicesLoaded && !devicesTried) { devicesTried = true; loadDevices(); }
  if (!ready) devicesTried = false;
}

// ---------- bottom bar ----------
// Middle: Record, Save clip and Screenshot. Save clip has one face per state
// (save, done = just saved, on = clipping turned off, start = Manual, fix = recorder
// stopped); all faces share one cell, so the button never changes width. Its edge
// fills with the buffer, clockwise from the top left.
const isErr = () => (status.obs || "").startsWith("error");
function dockFace() {
  if (isErr()) return "fix";
  if (status.clipping_enabled === false) return "on";
  if (Date.now() - dk.savedAt < 1600) return "done";
  if (status.obs === "ready" && !status.buffer && settings?.clip_mode === "manual") return "start";
  return "save";
}
const calm = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
function tip(el, t) { if (el.title !== t) { el.title = t; el.setAttribute("aria-label", t); } }
// quiet: don't play the "buffer is full" pulse (the window was just shown).
function syncDock(quiet) {
  const ready = status.obs === "ready", err = isErr(), on = status.clipping_enabled !== false;
  const busy = status.buffer || status.recording, desk = status.screen && !status.game;
  const mode = settings?.clip_mode || "games";
  const reason = err ? status.obs.replace(/^error:\s*/, "") : "";
  // Left: what Clipper follows and its state.
  const icon = err || !on ? "icons/off.svg" : desk ? "icons/desktop.svg" : status.game ? icons[folderName(status.game)] || status.game_icon || "icons/game.svg"   // the library's icon first: one game, one icon
    : busy ? "icons/desktop.svg" : "icons/idle.png";
  if ($("dk-icon").getAttribute("src") !== icon) $("dk-icon").src = icon;
  put($("dk-name"), err ? T("Recorder stopped") : desk ? T("Desktop") : status.game || (busy ? T("Your screen") : on ? T("Not clipping") : T("Clipping is off")));
  put($("dk-state"), err ? reason
    : !ready ? (status.obs.startsWith("downloading") ? T("Downloading the recorder…")
      : status.obs.startsWith("installing") ? T("Installing the Visual C++ runtime…") : T("Starting the recorder…"))
    : status.recording ? (status.recording_since ? TF("Recording · {time}", { time: fmtClock((Date.now() - status.recording_since) / 1000) }) : T("Recording", "status"))
    : status.buffer ? T("Clipping")
    : !on ? T("Nothing is clipped now")
    : mode === "manual" ? T("Press Start clipping") : T("Waiting for a game"));
  const who = $("dk-who");
  who.title = err ? reason : T("What Clipper is following");
  who.classList.toggle("live", ready && !!status.buffer && !status.recording);
  who.classList.toggle("recd", ready && !!status.recording);
  who.classList.toggle("bad", err);
  // Middle
  const face = dockFace(), box = $("dk-main"), act = $("save");
  if (box.dataset.face !== face) {
    box.dataset.face = face;
    for (const f of act.querySelectorAll("[data-f]")) { f.classList.toggle("see", f.dataset.f === face); f.setAttribute("aria-hidden", String(f.dataset.f !== face)); }
  }
  const len = settings ? clipLen() : 120;
  const have = status.buffer && status.buffer_since ? Math.max(0, Math.min(len, (Date.now() - status.buffer_since) / 1000)) : 0;
  const frac = have / len;
  box.style.setProperty("--n", (frac * 100).toFixed(1));
  box.classList.toggle("idle", face === "save" && !status.buffer);
  if (!quiet && face === "save" && status.buffer && dk.full < 1 && frac >= 1 && !calm()) {
    box.classList.remove("full"); void box.offsetWidth; box.classList.add("full");
    setTimeout(() => box.classList.remove("full"), 650);
  }
  dk.full = status.buffer ? frac : 1;
  const key = keyName(settings?.hotkey_label);
  put($("save-key"), key);
  $("save-kb").classList.toggle("none", !key);
  const length = fmtLen(len);
  tip(act, face === "on" ? T("Turn on clipping") : face === "fix" ? T("Restart recorder") : face === "done" ? T("Saved")
    : face === "start" ? T("Start clipping") : !status.buffer ? T("Saves the last minutes while clipping is on.")
    : have < len ? TF("{have} of {length} ready to save", { have: fmtClock(have), length: fmtClock(len) })
    : key ? TF("Save the last {length} ({key})", { length, key }) : TF("Save the last {length}", { length }));
  const recKey = keyName(settings?.record_hotkey_label), shotKey = keyName(settings?.screenshot_hotkey_label);
  const rec = $("record");
  rec.classList.toggle("rec", !!status.recording);
  rec.disabled = !ready;
  tip(rec, (status.recording ? T("Stop recording") : T("Record")) + (recKey ? ` (${recKey})` : ""));
  $("shot").disabled = !ready;
  tip($("shot"), T("Screenshot") + (shotKey ? ` (${shotKey})` : ""));
  if (!dk.note || !$("dk-copy").disabled) put($("dk-copy-text"), $("dk-copy").classList.contains("ok") ? T("Copied") : T("Copy"));
  // Right: quick settings, the same values as in Settings.
  if (settings) {
    const a = settings.audio, micBad = a.mic_enabled && !!status.mic_missing;
    const q = (id, yes, text, hear) => { const b = $(id); b.classList.toggle("yes", !!yes); b.classList.toggle("hear", !!hear); tip(b, text); };
    q("q-mic", a.mic_enabled, micBad ? T("Microphone not found (click to fix)")
      : a.mic_enabled ? T("Microphone: recorded (click to stop)") : T("Microphone: not recorded (click to record)"), ready && !micBad);
    $("q-mic").classList.toggle("warn", micBad);
    // Only for who has a camera: Clipper asked them once whether it comes along.
    const camBad = settings.clip_camera && ["gone", "denied", "busy"].includes(camNow);
    $("q-cam").classList.toggle("hidden", !settings.clip_camera && !(settings.camera_possible && (camList.length || settings.camera_asked)));
    q("q-cam", settings.clip_camera, camBad ? $("clip-cam-state").textContent : settings.clip_camera ? T("Camera with your clips: on (click to turn off)") : T("Camera with your clips: off (click to turn on)"));
    $("q-cam").classList.toggle("warn", camBad);
    q("q-discord", a.discord_enabled, a.discord_enabled ? T("Discord audio: recorded (click to stop)") : T("Discord audio: not recorded (click to record)"), ready);
    q("q-mode", settings.clipping_enabled, settings.clipping_enabled ? TF("Clipping on: {mode} (click to change)", { mode: T(MODE_NAMES[settings.clip_mode]) })
      : T("Clipping is turned off (click to change)"));
    q("q-toast", settings.toast, settings.toast ? T("Pop-up notifications: on (click to turn off)") : T("Pop-up notifications: off (click to turn on)"));
    $("a-mic-gone").classList.toggle("hidden", !micBad);
  }
  // Text that changes length (language, keys): see again how much fits.
  const sig = [I18N.lang(), key].join();
  if (sig !== dk.sig) { dk.sig = sig; fitDock(); }
}
// The bar stays one row: it measures itself and takes the first step that fits
// (n1 no pictures, n2 short texts without the key, n3 icons only, n4 less room).
// Going back to a wider step needs 8 px to spare, so it doesn't flip back and forth.
function fitDock() {
  const d = $("dock"), W = d.clientWidth;
  if (!W) return;
  const mid = d.querySelector(".mid"), quick = d.querySelector(".quick"), old = +d.dataset.n || 0;
  const step = (n) => { for (const i of [1, 2, 3, 4]) d.classList.toggle("n" + i, n >= i); d.dataset.n = n; };
  const room = (n) => {
    step(n);
    const c = getComputedStyle(d);
    return (W - parseFloat(c.paddingLeft) * 2 - parseFloat(c.columnGap) * 2 - mid.offsetWidth) / 2 - Math.max(quick.offsetWidth, [215, 150, 0, 0, 0][n]);
  };
  d.classList.add("nofx");
  let n = 0;
  while (n < 4 && room(n) < (n < old ? 8 : 0)) n++;
  step(old); void d.offsetWidth; d.classList.remove("nofx");
  step(n);
  d.classList.toggle("nc", W < 900);
}
new ResizeObserver(() => fitDock()).observe($("dock"));
setInterval(() => { if (!document.hidden && (status.buffer || status.recording)) syncDock(); }, 250);
document.addEventListener("visibilitychange", () => {
  meters(!document.hidden, "dock");
  if (!document.hidden) syncDock(true);
});

// Just saved: for 6 s the left shows a picture, what it was and a Copy button (kept while the mouse is on it).
let capturedSeq = 0;
listen("captured", async (e) => {
  const { path, kind } = e.payload;
  const seq = ++capturedSeq;   // a newer capture wins, also when its picture is ready first
  if (kind === "clip") { dk.savedAt = Date.now(); syncDock(); setTimeout(() => syncDock(), 1650); }
  let pic = "", dur = 0;
  try {
    if (kind === "screenshot") pic = convertFileSrc(path);
    else { const [file, d] = await invoke("clip_thumb", { path }); pic = convertFileSrc(file); dur = d; }
  } catch { /* no ffmpeg yet: no picture */ }
  if (seq !== capturedSeq) return;
  dk.note = { path, kind };
  const img = $("dk-pic");
  img.classList.toggle("hidden", !pic);
  if (pic) img.src = pic;
  put($("dk-what"), kind === "screenshot" ? T("Screenshot")
    : kind === "recording" ? TF("Recording · {time}", { time: fmtClock(dur) }) : TF("Clip · {time}", { time: fmtClock(dur) }));
  $("dk-copy").classList.remove("ok");
  put($("dk-copy-text"), T("Copy"));
  clearTimeout(dk.msgTimer);
  dockPanel("note");
  noteFor(6000);
});
function noteFor(ms) {
  clearTimeout(dk.noteTimer);
  dk.noteTimer = setTimeout(() => {
    if (dk.hover) return;   // mouseleave starts it again
    dk.note = null;
    if (dk.panel === "note") dockPanel("who");
  }, ms);
}
$("dk-note").onmouseenter = () => { dk.hover = true; };
$("dk-note").onmouseleave = () => { dk.hover = false; if (dk.note) noteFor(1500); };
$("dk-copy").onclick = async () => {
  if (!dk.note) return;
  if (shareBusy) return say(T("Still preparing the previous clip…"));
  const b = $("dk-copy"), text = $("dk-copy-text"), path = dk.note.path;
  shareBusy = true;
  b.disabled = true;
  put(text, T("Copying…"));
  const un = await listen("share-progress", (ev) => put(text, TF("Preparing {pct}%", { pct: ev.payload })));
  try {
    await invoke("share_clip", { path, maxMb: shareDefault() });
    b.classList.add("ok");
    put(text, T("Copied"));
    noteFor(4000);
    setTimeout(() => { b.classList.remove("ok"); put(text, T("Copy")); }, 1600);
  } catch (err) {
    put(text, T("Copy"));
    say(err);
  }
  un();
  b.disabled = false;
  shareBusy = false;
};
$("save").onclick = () => {
  const f = dockFace();
  if (f === "on") return setClipping(true);
  if (f === "fix") return invoke("restart_recorder").catch(say);
  if (f === "start") return invoke("start_buffer").catch(say);
  if (f === "save" && status.buffer) invoke("save_clip").catch(say);
};
$("record").onclick = () => invoke("toggle_recording").catch(say);
$("shot").onclick = () => invoke("screenshot").catch(say);

// The microphone picked in Settings is gone: the bar's mic button opens a small
// menu with the fixes, and Settings → Audio shows the same problem.
function useDefaultMic() {
  selectDevice("a-mic-device", "default");
  saveAudio();
  status.mic_missing = false;
  syncDock();
}
$("a-mic-default").onclick = useDefaultMic;
function openMicMenu(e) {
  e.stopPropagation();
  const open = document.querySelector(".share-menu:not(.closing)");
  closeShare();
  if (open?.dataset.for === "mic") return;
  const menu = document.createElement("div");
  menu.className = "share-menu mic-menu";
  menu.dataset.for = "mic";
  const p = document.createElement("p");
  p.innerHTML = `<b>${TH("Microphone not found")}</b>${TH("The microphone you chose is not connected. Your voice is not in your clips.")}`;
  const item = (label, f) => {
    const b = document.createElement("button");
    b.innerHTML = "<b></b>";
    b.querySelector("b").textContent = label;
    b.onclick = () => { closeShare(); f(); };
    return b;
  };
  menu.append(p, document.createElement("hr"), item(T("Use the Windows default"), useDefaultMic),
    item(T("Turn microphone off"), () => { $("a-mic-enabled").checked = false; saveAudio(); }));
  document.body.append(menu);
  const r = e.currentTarget.getBoundingClientRect();
  menu.style.right = `${Math.max(8, innerWidth - r.right)}px`;
  menu.style.bottom = `${innerHeight - r.top + 8}px`;
}

function syncQuick() {
  if (!settings) return;
  syncDock();
  syncToastKinds();
  syncLen();
}
// ---- clipping: the main switch and when to clip (same values as in Settings) ----
// English; shown through T().
const MODE_NAMES = { games: K("Only games"), games_screen: K("Games + screen"), screen: K("Always the screen"), manual: K("Manual") };
const MODE_HINTS = {
  games: K("Clipping starts when a game opens and stops when it closes."),
  games_screen: K("Always clipping: the game while one runs, otherwise your screen."),
  screen: K("Always clipping your screen, also during games."),
  manual: K("Only when you press Start clipping (or its key). It stays on until you stop it."),
};
async function setClipping(on) {
  try { await invoke("set_clipping_enabled", { on }); settings.clipping_enabled = on; } catch (err) { say(err); }
  syncClipping();
}
async function setMode(mode) {
  try { await invoke("set_clip_mode", { mode }); settings.clip_mode = mode; } catch (err) { say(err); }
  syncClipping();
}
function syncClipping() {
  if (!settings) return;
  $("opt-clipping").checked = settings.clipping_enabled;
  $("opt-clipping-text").textContent = settings.clipping_enabled ? T("Clipping on") : T("Clipping off");
  $("clip-mode").value = settings.clip_mode;
  $("clip-mode-hint").textContent = T(MODE_HINTS[settings.clip_mode] || "");
  syncQuick();
  render();
}
$("opt-clipping").onchange = (e) => setClipping(e.target.checked);
$("clip-mode").onchange = (e) => setMode(e.target.value);
// The bottom bar's power button: a small menu with the switch and the modes.
$("q-mode").onclick = (e) => {
  e.stopPropagation();
  const open = document.querySelector(".share-menu:not(.closing)");
  closeShare();
  if (open?.dataset.for === "mode") return;
  const menu = document.createElement("div");
  menu.className = "share-menu mode-menu";
  menu.dataset.for = "mode";
  const modes = Object.entries(MODE_NAMES).map(([m, name]) => {
    const b = document.createElement("button");
    b.className = "mode-opt" + (m === settings.clip_mode ? " on" : "");
    b.disabled = !settings.clipping_enabled;
    b.innerHTML = `<b></b><small></small>`;
    b.querySelector("b").textContent = T(name);
    b.querySelector("small").textContent = T(MODE_HINTS[m]);
    b.onclick = () => { closeShare(); setMode(m); };
    return b;
  });
  // The on/off switch sits at the bottom, right above the power button: a
  // quick off is one short move. The menu stays open to show the result.
  const bar = document.createElement("label");
  bar.className = "mode-switch";
  bar.innerHTML = `<span><b>${TH("Clipping")}</b><small></small></span><input type="checkbox" class="switch">`;
  const box = bar.querySelector("input");
  const sync = () => {
    box.checked = settings.clipping_enabled;
    bar.querySelector("small").textContent = settings.clipping_enabled ? T("On") : T("Off: nothing is clipped");
    for (const b of modes) b.disabled = !settings.clipping_enabled;
  };
  box.onchange = async () => { await setClipping(box.checked); sync(); };
  bar.onclick = (ev) => ev.stopPropagation();
  sync();
  menu.append(...modes);
  // Manual: clipping stays on until it is stopped, here or with its key.
  if (settings.clip_mode === "manual" && status.buffer) {
    const stop = document.createElement("button");
    stop.className = "mode-opt";
    stop.innerHTML = "<b></b>";
    stop.querySelector("b").textContent = T("Stop clipping");
    stop.onclick = () => { closeShare(); invoke("stop_buffer").catch(say); };
    menu.append(document.createElement("hr"), stop);
  }
  menu.append(document.createElement("hr"), bar);
  document.body.append(menu);
  const r = e.currentTarget.getBoundingClientRect();
  menu.style.right = `${Math.max(8, innerWidth - r.right)}px`;
  menu.style.bottom = `${innerHeight - r.top + 8}px`;
};
$("q-toast").onclick = () => setOption("toast", !settings.toast).then(syncQuick, say);
// Pop-ups per kind (Settings → Notifications); only shown while pop-ups are on.
function syncToastKinds() {
  if (!settings) return;
  if (typeof foldNeeds === "function") foldNeeds(); else $("toast-kinds").classList.toggle("hidden", !settings.toast);
  for (const c of document.querySelectorAll("#toast-kinds [data-kind]")) c.checked = !(settings.toast_off || []).includes(c.dataset.kind);
}
for (const c of document.querySelectorAll("#toast-kinds [data-kind]")) {
  c.onchange = async () => {
    try {
      await invoke("set_toast_kind", { kind: c.dataset.kind, on: c.checked });
      settings.toast_off = (settings.toast_off || []).filter((k) => k !== c.dataset.kind).concat(c.checked ? [] : [c.dataset.kind]);
    } catch (err) { say(err); syncToastKinds(); }
  };
}
$("q-mic").onclick = (e) => {
  if (settings.audio.mic_enabled && status.mic_missing) return openMicMenu(e);
  $("a-mic-enabled").checked = !settings.audio.mic_enabled;
  saveAudio();
};
$("q-discord").onclick = () => { $("a-discord-enabled").checked = !settings.audio.discord_enabled; saveAudio(); };

// ---- clip length: a slider in Settings (10 s to the maximum, 5 s steps) with quick picks ----
const MIN_LEN = 10;
const fmtLen = (s) => s < 60 ? `${s} s` : s % 60 ? `${fmtClock(s)} min` : `${s / 60} min`;
function syncLen(v = settings.buffer_secs) {
  const r = $("buffer-len");
  r.min = MIN_LEN; r.max = settings.max_buffer_secs || 300;
  r.value = v;
  // Always minutes:seconds (0:58, 2:00), so the number doesn't switch between "s" and "min" while dragging.
  $("buffer-len-out").textContent = fmtClock(+v);
  for (const b of $("len-picks").children) b.classList.toggle("on", +b.dataset.s === +v);
}
async function setLen(secs) {
  try {
    settings.buffer_secs = await invoke("set_buffer", { secs });
    say(status.buffer ? T("Clip length changed (clipping restarted).") : T("Clip length saved."));
  } catch (err) { say(err); }
  syncLen();
  syncDock();
}
// Dragging shows the length; letting go saves it (saving restarts the buffer, so not on every step).
$("buffer-len").oninput = (e) => syncLen(+e.target.value);
$("buffer-len").onchange = (e) => setLen(+e.target.value);
for (const b of $("len-picks").children) b.onclick = (e) => { e.preventDefault(); setLen(+b.dataset.s); };


// ---------- clips ----------

// Thumbnails only load when the card scrolls into view (big clips are heavy).
// Cards show a still picture made once per clip by ffmpeg (clip_thumb, cached in <data>/thumbs),
// not a live <video>: a video per card loaded again on every filter switch, and many players
// starting at once could crash the page. Without ffmpeg (not downloaded yet) a card falls back
// to the video, at most two loading at a time.
const thumbMemo = new Map();   // path → { src, dur, key } for this session
let thumbsOff = false;         // ffmpeg isn't installed: use videos
const videoQueue = [];
let videosLoading = 0;
function nextVideo() {
  while (videosLoading < 2 && videoQueue.length) {
    const v = videoQueue.shift();
    if (!v.isConnected) { v.parked = true; continue; }   // card hidden by a filter: queued again when shown
    videosLoading++;
    let done = false;
    const finish = () => { if (done) return; done = true; videosLoading--; nextVideo(); };
    v.addEventListener("loadeddata", finish, { once: true });
    v.addEventListener("error", finish, { once: true });
    setTimeout(finish, 8000);
    v.src = v.dataset.src + "#t=1";
  }
}
function videoFallback(thumb) {
  const v = document.createElement("video");
  v.muted = true; v.preload = "metadata"; v.dataset.src = thumb.dataset.src;
  v.onloadedmetadata = () => { thumb.querySelector(".dur").textContent = fmtClock(v.duration); };
  thumb.querySelector("img").replaceWith(v);
  videoQueue.push(v); nextVideo();
}
// Hover preview (like YouTube): resting on a card plays the clip muted after a short pause. One
// shared player for the whole library, let go of the file as soon as the mouse leaves, so it
// never adds up to many players (that is what crashed the library before).
const hoverVideo = document.createElement("video");
hoverVideo.className = "hover-preview";
hoverVideo.muted = true; hoverVideo.loop = true; hoverVideo.playsInline = true; hoverVideo.preload = "auto";
let hoverTimer = 0, hoverThumb = null;
function stopHover() {
  clearTimeout(hoverTimer); hoverTimer = 0;
  if (!hoverThumb) return;
  hoverThumb = null;
  hoverVideo.classList.remove("on");
  hoverVideo.pause();
  hoverVideo.removeAttribute("src");
  hoverVideo.load();   // let go of the file (Windows can't delete or move it while open)
  hoverVideo.remove();
}
function startHover(thumb) {
  stopHover();
  hoverTimer = setTimeout(() => {
    if (!thumb.isConnected || !thumb.matches(":hover") || lbSticky || lbHeld) return;
    hoverThumb = thumb;
    hoverVideo.src = thumb.dataset.src + "#t=1";
    thumb.querySelector(".dur").before(hoverVideo);
    hoverVideo.play().catch(() => {});
  }, 450);
}
hoverVideo.addEventListener("playing", () => hoverVideo.classList.add("on"));
hoverVideo.addEventListener("error", stopHover);
document.addEventListener("visibilitychange", () => { if (document.hidden) stopHover(); });
window.addEventListener("blur", stopHover);
function showThumb(thumb, t) {
  const img = thumb.querySelector("img");
  if (img) img.src = t.src;
  if (t.dur > 0) thumb.querySelector(".dur").textContent = fmtClock(t.dur);
}
const lazy = new IntersectionObserver((entries) => {
  for (const e of entries) {
    if (!e.isIntersecting) continue;
    const thumb = e.target, path = thumb.dataset.path, key = thumb.dataset.key;
    lazy.unobserve(thumb);
    if (thumbsOff) { videoFallback(thumb); continue; }
    invoke("clip_thumb", { path }).then(([file, dur]) => {
      const t = { src: convertFileSrc(file), dur, key };
      thumbMemo.set(path, t);
      showThumb(thumb, t);
    }).catch((err) => {
      if (String(err).includes("isn't installed")) thumbsOff = true;
      else uiLog(`card picture failed: ${err}`);
      videoFallback(thumb);
    });
  }
}, { rootMargin: "200px" });
// The other cards get their picture ahead of the scroll, one at a time while nothing else is
// going on: pictures arriving during the first scroll made it stutter.
let aheadTimer = 0, scrolledAt = 0;
document.addEventListener("scroll", () => { scrolledAt = performance.now(); }, { capture: true, passive: true });
function loadAhead(wait = 700) {
  clearTimeout(aheadTimer);
  aheadTimer = setTimeout(async () => {
    if (thumbsOff) return;
    if (document.hidden || status.game || performance.now() - scrolledAt < 400) return loadAhead(1500);
    const thumb = [...document.querySelectorAll("#clips .thumb[data-key]")].slice(0, 300)
      .find((t) => !t.dataset.ahead && thumbMemo.get(t.dataset.path)?.key !== t.dataset.key);
    if (!thumb) return;
    const { path, key } = thumb.dataset;
    thumb.dataset.ahead = "1";
    try {
      const [file, dur] = await invoke("clip_thumb", { path });
      const t = { src: convertFileSrc(file), dur, key };
      thumbMemo.set(path, t); lazy.unobserve(thumb); showThumb(thumb, t);
      await thumb.querySelector("img")?.decode();
    } catch { /* its turn comes when it is scrolled into view */ }
    loadAhead(20);
  }, wait);
}

$("open-folder").onclick = () => invoke("open_clips_folder", { folder: openFolderTarget() }).catch(say);

// ---- icons: games/apps (Steam's or the program's own), the desktop, screenshots ----
let icons = {}, lastIconGame;
const FOLDER_ICONS = { "Desktop": "icons/desktop.svg", "Recordings": "icons/recording.svg", "Screenshots": "icons/screenshot.svg" };
// Folders of the apps the user added (their names as Clipper writes folder names).
let appFolders = new Set();
const folderName = (n) => n.replace(/[™®©]/g, "").replace(/[<>:"/\\|?*\u0000-\u001f]/g, " ").split(/\s+/).filter(Boolean).join(" ");
const folderIcon = (f) => icons[f] || FOLDER_ICONS[f] || (appFolders.has(f) ? "icons/app.svg" : "icons/game.svg");
function iconImg(src, cls) {
  const i = document.createElement("img");
  i.className = cls; i.alt = ""; i.src = src;
  i.onerror = () => { i.onerror = null; i.src = "icons/game.svg"; };
  return i;
}
// New icons only update the icons: the cards stay (rebuilding them reloaded every preview,
// each time a game started or a game was switched on or off in Settings).
async function loadIcons() {
  let fresh;
  try { fresh = await invoke("game_icons"); } catch (err) { return uiLog("icons: " + err); }
  if (JSON.stringify(fresh) === JSON.stringify(icons)) return;
  icons = fresh;
  refreshIcons();
  if (games.length) renderGames();
}
// Point every game/app icon that is already on screen (cards, chips) at its current picture.
function refreshIcons() {
  for (const img of document.querySelectorAll("#clips .clip-icon")) {
    const want = folderIcon(img.dataset.src);
    if (img.getAttribute("src") !== want) img.src = want;
  }
  syncDock(true);
  srcKey = "";   // the Filter menu's sources and the labels get the new pictures at the next draw
  for (const c of document.querySelectorAll("#act .fchip")) c.dataset.t = "";
  lbDraw();
}

const clipTime = new Map(); // path -> recorded (s): edits keep the original's time
const byAge = (a, b) => (clipTime.get(a) ?? 0) - (clipTime.get(b) ?? 0) || a.localeCompare(b);
const isImage = (path) => /\.(png|jpe?g)$/i.test(path);
// What can't be undone is done by holding its button: the edge fills, and only then it happens. A short
// click says so. (What Undo brings back is one click.)
const HOLD_MS = 800;
function holdTo(b, run) {
  let timer = 0, done = false;
  const stop = () => { clearTimeout(timer); timer = 0; b.classList.remove("holding"); };
  b.hold = (e) => {
    if (timer || b.disabled || e?.repeat) return;
    done = false; b.classList.add("holding");
    timer = setTimeout(() => { done = true; stop(); run({ currentTarget: b }); }, HOLD_MS);
  };
  b.classList.add("hold");
  b.addEventListener("pointerdown", (e) => { if (e.button === 0) b.hold(); });
  b.addEventListener("keydown", (e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); e.stopPropagation(); b.hold(e); } });
  for (const n of ["pointerup", "pointerleave", "pointercancel", "keyup", "blur"]) b.addEventListener(n, stop);
  b.onclick = (e) => {
    e.stopPropagation();
    if (done) { done = false; return; }
    document.querySelector(".hold-tip")?.remove();
    const t = document.createElement("div"), r = b.getBoundingClientRect();
    t.className = "hold-tip"; t.setAttribute("role", "status"); t.textContent = T("Keep holding"); document.body.append(t);
    t.style.left = Math.min(innerWidth - t.offsetWidth - 6, Math.max(6, r.left + (r.width - t.offsetWidth) / 2)) + "px"; t.style.top = (r.top > 40 ? r.top - t.offsetHeight - 6 : r.bottom + 6) + "px";
    setTimeout(() => t.remove(), 1400);
  };
}
const TRASH = '<svg class="ico" viewBox="0 0 24 24"><path d="M3.5 6.5h17"/><path d="M8.5 6.5V5a1.5 1.5 0 0 1 1.5-1.5h4A1.5 1.5 0 0 1 15.5 5v1.5"/><path d="M5.5 6.5l.9 12.6a2 2 0 0 0 2 1.9h7.2a2 2 0 0 0 2-1.9l.9-12.6"/><path d="M10 11v5.5M14 11v5.5"/></svg>';
// Windows can't move a file to the recycle bin while a <video> still has it
// open: let go of it everywhere (editor, thumbnails) first.
function releaseMedia(path) {
  const url = videoSrc(path);
  for (const v of document.querySelectorAll("video")) {
    const src = v.getAttribute("src") || "";
    if (src && src.split("#")[0] === url) {
      v.pause();
      v.removeAttribute("src");
      v.load();
    }
  }
}
// ---------- share ----------
// Share = copy to the clipboard, ready to paste in Discord (no upload). Video
// clips can first be made to fit Discord's upload limit for your account.
const SHARE = [
  { mb: 20, label: "Discord", sub: K("free account · 20 MB") },
  { mb: 50, label: "Discord Nitro Basic", sub: "50 MB" },
  { mb: 1000, label: "Discord Nitro", sub: "1 GB" },
  { mb: null, label: K("Original file"), sub: K("full quality") },
];
let shareBusy = false;
// Menus fade out quickly instead of vanishing.
function closeShare() {
  const m = document.querySelector(".share-menu:not(.closing)");
  if (!m) return;
  m.classList.add("closing");
  m.owner?.setAttribute("aria-expanded", "false");
  if (matchMedia("(prefers-reduced-motion: reduce)").matches) return m.remove();
  setTimeout(() => m.remove(), 140);   // it rolls up (style.css)
}
// A menu above the place you clicked unrolls upwards.
let menuFrom = 0;
addEventListener("pointerdown", (e) => { menuFrom = e.clientY; }, true);
addEventListener("click", (e) => { if (!e.detail) { const r = e.target.getBoundingClientRect(); menuFrom = r.top + r.height / 2; } }, true);
new MutationObserver((list) => {
  for (const { addedNodes } of list) for (const m of addedNodes) if (m.classList?.contains("share-menu")) m.classList.toggle("up", m.offsetTop + m.offsetHeight <= menuFrom + 2);
}).observe(document.body, { childList: true });
document.addEventListener("click", (e) => { if (!e.target.closest(".share-menu")) closeShare(); });
window.addEventListener("keydown", (e) => { if (e.key === "Escape") closeShare(); });
// The browser's own menu (Back, Refresh, Print) only where you can copy or paste text.
document.addEventListener("contextmenu", (e) => { if (!e.target.closest?.("input, textarea, .mo-code, .check-out")) e.preventDefault(); });

// The size Copy uses (Settings → General → Copy button); null = the original file.
function shareDefault() {
  const mb = settings?.share_mb || 0;
  return SHARE.some((o) => o.mb === mb) ? mb : null;
}

// The arrow next to Copy: copy once in another size. The default (highlighted) is set in Settings.
function openShare(anchor, btn, c) {
  const open = document.querySelector(".share-menu:not(.closing)");
  closeShare();
  if (open?.dataset.path === c.path) return;   // second click closes it
  const def = shareDefault();
  const menu = document.createElement("div");
  menu.className = "share-menu size-menu";
  menu.dataset.path = c.path;
  // Four lines: "Discord (20 MB)" … "Original file"; the default (Settings → General) in the accent colour.
  menu.append(...SHARE.map((o) => {
    const b = document.createElement("button");
    const fits = o.mb === null || c.size <= o.mb * 1e6 * 0.97;
    b.className = "share-opt" + (o.mb === def ? " on" : "");
    b.innerHTML = "<span></span>";
    b.firstChild.textContent = o.mb === null ? T(o.label) : `${T(o.label)} (${o.mb >= 1000 ? "1 GB" : `${o.mb} MB`})`;
    b.title = [o.mb === def ? T("Default (Settings → General)") : "", o.mb && !fits ? T("made smaller") : ""].filter(Boolean).join(" · ");
    b.onclick = (e) => { e.stopPropagation(); closeShare(); shareClip(btn, c, o.mb); };
    b.dataset.mb = String(o.mb ?? 0);
    return b;
  }));
  // Sizes made before: copied again right away, no waiting.
  invoke("shared_sizes", { path: c.path }).then((ready) => {
    for (const mb of ready) {
      const line = menu.querySelector(`[data-mb="${mb}"]`);
      if (!line || line.querySelector(".ready")) continue;
      const tag = document.createElement("em");
      tag.className = "ready"; tag.textContent = T("Ready"); tag.title = T("Made before: copied right away");
      line.append(tag);
    }
  }).catch(() => {});
  anchor.setAttribute("aria-expanded", "true");
  menu.owner = anchor;
  document.body.append(menu);
  const r = anchor.parentElement.getBoundingClientRect(), m = menu.getBoundingClientRect();
  const top = r.bottom + 4 + m.height > innerHeight ? r.top - 4 - m.height : r.bottom + 4;
  menu.style.top = Math.max(4, top) + "px";
  menu.style.left = Math.max(4, Math.min(r.left, innerWidth - m.width - 4)) + "px";
}

async function shareClip(btn, c, mb) {
  if (shareBusy) return say(T("Still preparing the previous clip…"));
  shareBusy = true;
  const html = btn.innerHTML;   // icon + "Copy", put back afterwards
  btn.disabled = true;
  const wait = needsFit(c, mb);
  btn.textContent = wait ? T("Preparing…") : T("Copying…");
  if (wait) say(T("Getting it ready for Discord… you can keep using Clipper."));
  const un = await listen("share-progress", (e) => { btn.textContent = TF("Preparing {pct}%", { pct: e.payload }); });
  try {
    const how = await invoke("share_clip", { path: c.path, maxMb: mb });
    say(how === "reused" ? T("Copied (already prepared earlier)! Paste it in Discord with Ctrl+V.") : T("Copied! Paste it in Discord with Ctrl+V."));
    btn.innerHTML = `${CHECK_SVG}${TH("Copied")}`;
    setTimeout(() => { btn.innerHTML = html; }, 2500);
  } catch (err) {
    say(err);
    btn.innerHTML = html;
  }
  un();
  btn.disabled = false;
  shareBusy = false;
}

// Switching to the next/previous clip or screenshot: the picture slides in a little from that side.
function slideIn(el, dir) {
  if (!dir || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  el.animate([{ opacity: 0.2, transform: `translateX(${dir * 28}px)` }, { opacity: 1, transform: "none" }],
    { duration: 220, easing: "cubic-bezier(.2,.8,.2,1)" });
}

// ---------- screenshot viewer ----------
// A screenshot opens big over the app; ← → go through the screenshots shown. The files of a
// problem report (`list`) open in it too, videos with their own controls.
let viewing = null;
function viewList() { return viewing?.list || shownClips.filter((c) => c.kind === "image"); }
function openViewer(c) {
  viewing = c;
  const v = $("viewer-video");
  v.classList.toggle("hidden", !c.video); $("viewer-img").classList.toggle("hidden", !!c.video);
  if (c.video) { v.src = videoSrc(c.path); $("viewer-img").removeAttribute("src"); }
  else { v.removeAttribute("src"); v.load(); $("viewer-img").src = convertFileSrc(c.path); }
  $("viewer-name").textContent = shortName(c.name);
  $("viewer-name").title = c.name;
  const list = viewList(), i = list.findIndex((x) => x.path === c.path);
  $("viewer-prev").disabled = i <= 0;
  $("viewer-next").disabled = i < 0 || i >= list.length - 1;
  $("viewer").classList.remove("hidden");
}
function closeViewer() {
  viewing = null;
  $("viewer").classList.add("hidden");
  $("viewer-img").removeAttribute("src");
  $("viewer-video").removeAttribute("src"); $("viewer-video").load();
}
function stepViewer(d) {
  const list = viewList(), i = list.findIndex((x) => x.path === viewing?.path);
  const next = list[i + d];
  if (next) { openViewer({ ...next, list: viewing.list }); slideIn($(next.video ? "viewer-video" : "viewer-img"), d); }
}
$("viewer-prev").onclick = (e) => { e.stopPropagation(); stepViewer(-1); };
$("viewer-next").onclick = (e) => { e.stopPropagation(); stepViewer(1); };
$("viewer-close").onclick = (e) => { e.stopPropagation(); closeViewer(); };
$("viewer").onclick = (e) => { if (e.target === $("viewer")) closeViewer(); };
window.addEventListener("keydown", (e) => {
  if (!viewing) return;
  if (e.key === "Escape") { e.stopImmediatePropagation(); closeViewer(); }
  else if (e.key === "ArrowLeft") stepViewer(-1);
  else if (e.key === "ArrowRight") stepViewer(1);
}, true);

// ---------- settings: recording ----------
const MODIFIERS = ["ShiftLeft", "ShiftRight", "ControlLeft", "ControlRight", "AltLeft", "AltRight", "MetaLeft", "MetaRight"];
let listening = false;

async function loadSettings() {
  settings = await invoke("get_settings");
  syncKeyLabels();
  const sl = $("storage-limit");
  if (![...sl.options].some((o) => +o.value === settings.storage_limit_gb)) sl.add(new Option(settings.storage_limit_gb + " GB", settings.storage_limit_gb));
  sl.value = String(settings.storage_limit_gb);
  $("quality").value = settings.quality;
  loadMonitors();
  syncLen();
  $("opt-sound").checked = settings.sound;
  syncHdr();
  $("opt-toast").checked = settings.toast;
  syncClipping();
  $("ui-scale").value = !settings.ui_scale || settings.ui_scale === 1 ? "0" : String(settings.ui_scale);
  $("share-mb").value = String(settings.share_mb || 0);
  $("opt-autostart").checked = settings.autostart;
  $("opt-autostart_tray").checked = settings.autostart_tray;
  $("opt-close_to_tray").checked = settings.close_to_tray;
  $("opt-hide_titlebar").checked = !!settings.hide_titlebar;
  window.clipCamSettings?.();
  $("row-titlebar").classList.toggle("hidden", !window.CLIPPER_MEDIA);
  showTitlebar(!settings.hide_titlebar);
  syncStartup();
  $("opt-test_builds").checked = settings.test_builds;
  $("version").textContent = settings.version;
  ACCENT.matugen = settings.matugen || null;
  applyTheme(settings.theme);
  I18N.setLang(settings.language_now);
  syncLang();
  syncQuick();
  showAudio(settings.audio);
  syncClipsDir();
  // (months.js loads after this file, and then does it itself.)
  if (window.editorReady) { editorSync(); editorPage(); }
}

// ---------- clips folder (Settings and the setup guide) ----------
function syncClipsDir() {
  for (const p of ["", "su-"]) {
    $(p + "clips-dir").textContent = settings.clips_dir;
    $(p + "clips-dir-default").classList.toggle("hidden", !settings.clips_dir_custom);
  }
}
async function refreshClipsDir() {
  const s = await invoke("get_settings").catch(() => null);
  if (s) for (const k of ["clips_dir", "clips_dir_custom"]) settings[k] = s[k];
  syncClipsDir();
}
const CLIP_DIR_BUTTONS = ["clips-dir-change", "clips-dir-default", "su-clips-dir-change", "su-clips-dir-default"];
async function changeClipsFolder(reset, move) {
  try {
    const path = reset ? "" : await invoke("pick_folder", { start: settings.clips_dir });
    if (path === null) return;
    CLIP_DIR_BUTTONS.forEach((id) => ($(id).disabled = true));
    say(T("Changing the clips folder…"));
    const r = await invoke("set_clips_dir", { path, moveClips: move });
    say(r.left ? TP(r.left, "New clips now go to {dir}. {n} clip stays in {old} and still shows in Clipper.", "New clips now go to {dir}. {n} clips stay in {old} and still show in Clipper.", { dir: r.dir, old: r.old })
      : TF("Clips folder: {dir}", { dir: r.dir }));
  } catch (err) {
    say(String(err));
  } finally {
    CLIP_DIR_BUTTONS.forEach((id) => ($(id).disabled = false));
    await refreshClipsDir();
    loadClips();
  }
}
// While clips move (can take minutes across drives), the library is in flux:
// hide it behind a message instead of showing half-moved clips.
listen("clips-moving", (e) => {
  document.body.classList.toggle("moving-clips", !!e.payload);
  if (e.payload) say(T("Moving your clips… this can take a while. New clips already go to the new folder."));
  else loadClips();
});
for (const p of ["", "su-"]) {
  $(p + "clips-dir-change").onclick = () => changeClipsFolder(false, $(p + "clips-move").checked);
  $(p + "clips-dir-default").onclick = () => changeClipsFolder(true, $(p + "clips-move").checked);
}

/// A key label for text, "" when the action has no key ("Not set").
function keyName(label) { return label && label !== "Not set" ? label : ""; }
/// A key label to show: the app says "Not set" in English.
function keyText(label) { return label === "Not set" ? T("Not set") : label; }

function syncKeyLabels() {
  const labels = { clip: settings.hotkey_label, record: settings.record_hotkey_label, screenshot: settings.screenshot_hotkey_label,
    master: settings.master_hotkey_label, buffer: settings.buffer_hotkey_label,
    short: settings.short_hotkey_label, long: settings.long_hotkey_label };
  for (const b of document.querySelectorAll(".keybtn")) { b.textContent = keyText(labels[b.dataset.which]); b.closest(".keywrap")?.classList.toggle("has-key", !!keyName(labels[b.dataset.which])); }
  syncClipKeys();
}

// ---------- extra clip keys (0.9.0, part 3) ----------
// A short and a long clip key, each with its own length. A row shows while it has
// a key (or waits for one after "Add clip key"); the buffer runs for the longest.
function lenText(s) {
  if (s < 60) return TF("{n} s", { n: s });
  return s % 60 ? `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}` : TF("{n} min", { n: s / 60 });
}
const extraKey = (w) => !!keyName(settings?.[w + "_hotkey_label"]);
// The normal clip key's length now: a running game can have its own (not when only the screen is clipped).
const clipLen = () => (settings.clip_mode !== "screen" && status.game && settings.per_game?.[status.game]?.buffer_secs) || settings.buffer_secs;
function bufferLen() {
  let n = clipLen();
  for (const w of ["short", "long"]) if (extraKey(w)) n = Math.max(n, settings[w + "_secs"]);
  return Math.min(n, settings.max_buffer_secs || 300);
}
function syncClipKeys() {
  if (!settings) return;
  for (const w of ["short", "long"]) {
    const row = $("row-" + w), show = extraKey(w) || listening === $(w + "-hotkey");
    if (typeof fold === "function") fold(row, show); else row.classList.toggle("hidden", !show);
    const sel = $(w + "-len");
    if (sel.value !== String(settings[w + "_secs"])) sel.value = String(settings[w + "_secs"]);
  }
  const both = ["short", "long"].every((w) => !$("row-" + w).classList.contains("hidden") || extraKey(w));
  stCan("add-clip-key", !both, "", T("You have both extra keys already"));
  $("buffer-keeps").textContent = TF("The buffer keeps {len}", { len: lenText(bufferLen()) });
  $("save-more").classList.toggle("hidden", !extraKey("short") && !extraKey("long"));
}
$("add-clip-key").onclick = () => {
  const w = !extraKey("short") && $("row-short").classList.contains("hidden") ? "short" : "long";
  $(w + "-hotkey").click();   // waits for the key; the row shows meanwhile
  syncClipKeys();
};
for (const w of ["short", "long"]) {
  $(w + "-remove").onclick = () => { stopListening(); saveKey($(w + "-hotkey"), null); };
  $(w + "-len").onchange = (e) => invoke("set_clip_len", { which: w, secs: +e.target.value })
    .then((secs) => { settings[w + "_secs"] = secs; syncClipKeys(); }, say);
}
// Save clip's arrow: the clip keys and their lengths.
$("save-more").onclick = (e) => {
  e.stopPropagation();
  const open = document.querySelector(".share-menu:not(.closing)");
  closeShare();
  if (open?.dataset.for === "lengths") return;
  const menu = document.createElement("div");
  menu.className = "share-menu len-menu";
  menu.dataset.for = "lengths";
  const item = (label, secs, key) => {
    const b = document.createElement("button");
    b.className = "share-opt";
    b.innerHTML = "<span><b></b><small></small></span>";
    b.querySelector("b").textContent = label;
    b.querySelector("small").textContent = [lenText(secs), keyName(key)].filter(Boolean).join(" · ");
    b.disabled = !status.buffer;
    b.onclick = () => { closeShare(); invoke("save_clip", { secs }).catch(say); };
    return b;
  };
  menu.append(item(T("Save clip"), clipLen(), settings.hotkey_label));
  if (extraKey("short")) menu.append(item(T("Save short clip"), settings.short_secs, settings.short_hotkey_label));
  if (extraKey("long")) menu.append(item(T("Save long clip"), settings.long_secs, settings.long_hotkey_label));
  document.body.append(menu);
  const r = e.currentTarget.getBoundingClientRect();
  menu.style.left = `${Math.max(8, r.left + r.width / 2 - menu.offsetWidth / 2)}px`;
  menu.style.bottom = `${innerHeight - r.top + 8}px`;
};
let listenTimer;
function stopListening() {
  if (!listening) return;
  listening.classList.remove("listening");
  listening = false;
  clearTimeout(listenTimer);
  syncKeyLabels();
}
for (const b of document.querySelectorAll(".keybtn")) {
  b.onclick = () => {
    stopListening();
    listening = b;
    b.classList.add("listening");
    b.textContent = T("Press keys… (Esc cancels)");
    // The buttons of the extra clip keys are narrower: the short text.
    if (b.scrollWidth > b.clientWidth) b.textContent = T("Press keys…");
    // Never keep waiting: a key typed much later (or elsewhere) must not become the hotkey.
    listenTimer = setTimeout(stopListening, 10000);
  };
  // Right-click removes the key, as in most apps (also while it waits for keys).
  b.oncontextmenu = (e) => {
    e.preventDefault();
    stopListening();
    saveKey(b, null);
  };
}
// A small cross on the button takes the key away too. The short and long clip key have their own remove button.
for (const b of document.querySelectorAll(".keybtn:not([data-which=short], [data-which=long])")) {
  const wrap = document.createElement("div"), x = document.createElement("button");
  wrap.className = "keywrap"; x.className = "key-x"; x.type = "button";
  x.innerHTML = '<svg viewBox="0 0 10 10" aria-hidden="true"><path d="M1.5 1.5l7 7M8.5 1.5l-7 7"/></svg>';
  const name = () => { x.title = T("Remove this key"); x.setAttribute("aria-label", x.title); };
  name(); I18N.onLang(name);
  x.onclick = () => { b.focus(); saveKey(b, null); };
  b.replaceWith(wrap); wrap.append(b, x);
}
window.addEventListener("blur", stopListening);
document.addEventListener("pointerdown", (e) => { if (listening && e.target !== listening) stopListening(); }, true);
window.addEventListener("keydown", async (e) => {
  if (!listening) return;
  e.preventDefault();
  if (MODIFIERS.includes(e.code)) return; // wait for the real key
  const btn = listening;
  listening = false;
  clearTimeout(listenTimer);
  btn.classList.remove("listening");
  // Esc leaves the key as it was.
  if (e.code === "Escape") return syncKeyLabels();
  saveKey(btn, { code: e.code, shift: e.shiftKey, ctrl: e.ctrlKey, alt: e.altKey });
});

/// Store a new key for a key button; `null` removes it.
async function saveKey(btn, key) {
  const clear = !key;
  try {
    const label = await invoke("set_hotkey", {
      hotkey: key || { code: "", shift: false, ctrl: false, alt: false },
      which: btn.dataset.which,
    });
    settings[{ clip: "hotkey_label", record: "record_hotkey_label", screenshot: "screenshot_hotkey_label",
      master: "master_hotkey_label", buffer: "buffer_hotkey_label", short: "short_hotkey_label", long: "long_hotkey_label" }[btn.dataset.which]] = label;
    syncKeyLabels();
    document.dispatchEvent(new Event("keys-changed"));
    say(clear ? T("Key removed.") : T("Key saved."));
  } catch (err) { say(err); loadSettings(); }
}

// Settings and the setup guide show the same options: keep both in step.
function syncStartup() {
  for (const p of ["opt-", "su-"]) $(p + "autostart_tray").disabled = !settings.autostart;
  $("win-close").title = settings.close_to_tray ? T("Close to tray") : T("Quit Clipper");
}
async function setOption(name, value) {
  try {
    await invoke("set_option", { name, value });
    settings[name] = value;
    for (const p of ["opt-", "su-"]) { const el = $(p + name); if (el) el.checked = value; }
    syncStartup();
    syncQuick();
  } catch (err) { loadSettings(); throw err; }
}
for (const name of ["sound", "toast", "autostart", "autostart_tray", "close_to_tray", "hide_titlebar", "test_builds"]) {
  $("opt-" + name).onchange = (e) => setOption(name, e.target.checked)
    // Another channel: check again, so a found test build is forgotten (or one is found).
    .then(() => { if (name === "test_builds") $("check-update").click(); })
    .catch(say);
}
$("logs").onclick = () => invoke("open_log_folder").catch(say);

// ---------- report a problem ----------
// Pictures and videos for the report.
let reportFiles = [];   // {path, video, pic, name}
function renderReportFiles() {
  $("report-files").replaceChildren(...reportFiles.map((f, i) => {
    const c = document.createElement("div"), see = document.createElement("button"), n = document.createElement("span"), x = document.createElement("button");
    c.className = "report-pic";
    see.className = "report-see"; see.title = T("View"); see.setAttribute("aria-label", TF("View {name}", { name: f.name }));
    const pic = f.video ? f.pic : f.path;
    if (pic) { const im = document.createElement("img"); im.alt = ""; im.src = convertFileSrc(pic); see.append(im); }
    if (f.video) see.insertAdjacentHTML("beforeend", '<svg class="ico" viewBox="0 0 24 24"><path d="M8 5v14l11-7z"/></svg>');
    see.onclick = () => openViewer({ ...f, list: reportFiles });
    n.textContent = f.name;
    n.title = f.path;
    x.className = "iconbtn"; x.title = T("Remove"); x.setAttribute("aria-label", T("Remove file"));
    x.innerHTML = '<svg class="ico" viewBox="0 0 24 24"><path d="M6 6l12 12M18 6 6 18"/></svg>';
    x.onclick = () => { reportFiles.splice(i, 1); renderReportFiles(); };
    c.append(see, n, x);
    return c;
  }));
  $("report-add").disabled = reportFiles.length >= 6;
  $("report-add").title = reportFiles.length >= 6 ? T("At most 6 files.") : T("Or paste them here (Ctrl+V)");
}
$("report-add").onclick = async () => {
  try {
    const picked = await invoke("pick_report_files", { start: localStorage.getItem("report-dir") });
    if (picked.length) localStorage.setItem("report-dir", picked[0].path.replace(/[^\\/]+$/, ""));
    addReportFiles(picked);
  } catch (err) { reportSay(err); }
};
// Next to the buttons: the bar at the bottom is behind Settings. Gone after a while.
function reportSay(t, stays) {
  clearTimeout(reportSay.timer);
  $("report-status").textContent = t;
  if (!stays) reportSay.timer = setTimeout(() => { $("report-status").textContent = ""; }, 6000);
}
// At most 6, and pictures of 20 MB together (videos are made smaller, each takes at least 1): as `check_files`.
function addReportFiles(files, name) {
  const room = (p) => [...reportFiles, p].reduce((n, f) => n + (f.video ? 1 : f.mb), 0) <= 20;
  let many = false, big = false;
  for (const p of files) {
    if (reportFiles.some((f) => f.path === p.path)) continue;
    if (reportFiles.length >= 6) many = true;
    else if (!room(p)) big = true;
    else reportFiles.push({ ...p, name: name || p.path.split(/[\\/]/).pop() });
  }
  if (many) reportSay(T("At most 6 files. The rest wasn't added."));
  else if (big) reportSay(T("Pictures may be 20 MB together. What didn't fit wasn't added."));
  renderReportFiles();
}
// Ctrl+V on the Help page: files copied in Explorer (the page doesn't get their place on the disk,
// so Clipper asks Windows), or a picture that is on the clipboard itself.
async function reportPaste(e) {
  const d = e.clipboardData, types = [...(d?.types || [])];
  if (!$("report-text").offsetParent || viewing || $("report-send").disabled) return;
  if (types.includes("text/plain") && !types.includes("text/uri-list") || !d.files.length && !types.includes("text/uri-list")) return;
  e.preventDefault();
  const pics = [...d.files].filter((f) => /^image\/(png|jpeg|gif|webp)$/.test(f.type));   // before the first await: gone after it
  try {
    const files = await invoke("paste_report_files");
    if (files.length) return addReportFiles(files);
    for (const f of pics) addReportFiles(await invoke("paste_report_picture", new Uint8Array(await f.arrayBuffer()), { headers: { "x-ext": f.type.slice(6) } }), T("Pasted picture"));
    if (!pics.length) reportSay(T("Only pictures and videos can go along."));
  } catch (err) { reportSay(err); }
}
document.addEventListener("paste", reportPaste);
$("report-send").onclick = async () => {
  const text = $("report-text").value.trim();
  if (!text) return reportSay(T("Describe the problem first."));
  // Nothing changes on the way: all of it is gone once it was sent.
  const busy = (on) => { for (const id of ["report-text", "report-add", "report-send"]) $(id).disabled = on; $("report-files").inert = on; };
  busy(true);
  const un = await listen("report-progress", (e) => reportSay(e.payload < 100 ? TF("Preparing {pct}%", { pct: e.payload }) : T("Sending…"), true));
  try {
    reportSay(T("Sending…"), true);
    await invoke("send_report", { text, files: reportFiles.map((f) => f.path) });
    reportSay(T("Sent, thank you!"));
    $("report-text").value = "";
    reportFiles = [];
  } catch (err) { reportSay(TF("Not sent: {error}", { error: err }), true); }
  un(); busy(false); renderReportFiles();
};

// ---------- window frame ----------
const win = window.__TAURI__.window.getCurrentWindow();
$("win-min").onclick = () => win.minimize();
$("win-max").onclick = () => win.toggleMaximize();
$("win-close").onclick = () => win.close();   // the app hides to the tray

// ---------- language ----------
// English or Dutch (Settings → General and the first step of the setup guide). The
// names stay in their own language; the flags only decorate.
const FLAGS = {
  en: '<svg class="flag" viewBox="0 0 20 14" aria-hidden="true"><rect width="20" height="14" fill="#fff"/><path fill="#b22234" d="M0 0h20v1.08H0zm0 2.15h20v1.08H0zm0 2.16h20v1.07H0zm0 2.15h20v1.08H0zm0 2.15h20v1.08H0zm0 2.16h20v1.07H0zm0 2.15h20V14H0z"/><rect width="8.6" height="7.54" fill="#3c3b6e"/></svg>',
  nl: '<svg class="flag" viewBox="0 0 20 14" aria-hidden="true"><rect width="20" height="4.67" fill="#ae1c28"/><rect y="4.67" width="20" height="4.66" fill="#fff"/><rect y="9.33" width="20" height="4.67" fill="#21468b"/></svg>',
};
for (const box of document.querySelectorAll(".lang-pick")) {
  box.replaceChildren(...[["en", "English"], ["nl", "Nederlands"]].map(([l, name]) => {
    const b = document.createElement("button");
    b.type = "button"; b.className = "lang-opt"; b.dataset.lang = l;
    b.setAttribute("role", "radio"); b.lang = l;
    b.innerHTML = `${FLAGS[l]}<span></span>`;
    b.querySelector("span").textContent = name;
    b.onclick = () => setLanguage(l).catch(say);
    return b;
  }));
}
function syncLang() {
  for (const b of document.querySelectorAll(".lang-opt")) {
    const on = b.dataset.lang === I18N.lang();
    b.classList.toggle("on", on);
    b.setAttribute("aria-checked", String(on));
  }
}
async function setLanguage(lang) {
  const now = await invoke("set_language", { lang });
  if (settings) { settings.language = lang; settings.language_now = now; }
  I18N.setLang(now);
  syncLang();
}
// Everything the code wrote is written again in the new language (index.html's own
// texts are done by I18N itself).
I18N.onLang(() => {
  if (settings) {
    syncKeyLabels(); syncHdr(); syncStartup(); renderAudioApps(settings.audio); loadMonitors();
    syncClipping();   // also the dock (render) and the quick buttons
  } else render();
  renderGames();
  if (checkedAt) showUpdate(pendingUpdate, true);
  loadClips(true);
  syncLang();
});

// ---------- appearance ----------
// Theme and accent (0.9.0). A change cross-fades the whole window in 220 ms (one
// view transition, so no part changes colour on its own); live changes (the hue
// slider, Windows switching light/dark) and reduced motion switch at once.
function applyTheme(t, o = {}) {
  const root = document.documentElement;
  const accent = o.accent ?? settings?.accent ?? "blue", own = o.own ?? settings?.accent_color ?? "#ff5fa2";
  const paint = () => {
    root.classList.add("theme-switching");
    root.dataset.theme = t;
    ACCENT.apply(root, accent, own);
    requestAnimationFrame(() => requestAnimationFrame(() => root.classList.remove("theme-switching")));
    syncAppearance(t, accent, own);
    syncFrame();
  };
  const look = t === "matugen" ? JSON.stringify(ACCENT.matugen) : "";
  const changed = root.dataset.theme !== t || (root.dataset.look || "") !== look || root.dataset.accent !== accent || (accent === "custom" && root.dataset.own !== own);
  root.dataset.own = own;
  root.dataset.look = look;
  if (changed && !o.instant && document.startViewTransition && !matchMedia("(prefers-reduced-motion: reduce)").matches
      && document.visibilityState === "visible") document.startViewTransition(paint).ready.catch(() => {});
  else paint();
  try { localStorage.setItem("theme", t); localStorage.setItem("accent", JSON.stringify([accent, own])); localStorage.setItem("matugen", JSON.stringify(ACCENT.matugen)); } catch {}
}
// Settings → Appearance: which theme and accent are picked, the previews in their
// own theme with the picked accent, the accent dots in their real colour.
const accProbe = document.createElement("i");
accProbe.hidden = true;
document.body.append(accProbe);
function syncAppearance(t, accent, own) {
  const pick = (box, v) => { for (const b of $(box).children) { const on = b.dataset.v === v; b.classList.toggle("on", on); b.setAttribute("aria-pressed", on); } };
  pick("theme", t);
  $("theme").querySelector('[data-v="matugen"]').classList.toggle("hidden", !ACCENT.matugen && t !== "matugen");
  $("accent").querySelector('[data-v="blue"] span').textContent = t === "matugen" ? T("Matugen") : T("Blue");
  pick("accent", accent);
  for (const el of $("theme").querySelectorAll("[data-theme]")) ACCENT.apply(el, accent, own);
  accProbe.dataset.theme = t;
  for (const b of $("accent").children) {
    ACCENT.apply(accProbe, b.dataset.v, own);
    b.querySelector(".sw").style.background = getComputedStyle(accProbe).getPropertyValue("--accent");
  }
  if (typeof fold === "function") fold($("row-accent-own"), accent === "custom"); else $("row-accent-own").classList.toggle("hidden", accent !== "custom");
  const grounds = ACCENT.grounds(document.documentElement), need = ACCENT.need(document.documentElement);
  const stops = Array.from({ length: 25 }, (_, i) => ACCENT.fit(grounds, ACCENT.vivid(i * 15), need).accent);
  const hue = $("acc-hue");
  hue.style.setProperty("--hues", `linear-gradient(90deg, ${stops.join(", ")})`);
  hue.style.setProperty("--pick", ACCENT.fit(grounds, own, need).accent);
  if (document.activeElement !== hue) hue.value = Math.round(ACCENT.toLch(ACCENT.rgb(own) || [255, 95, 162])[2]) % 360;
  if (document.activeElement !== $("acc-hex")) { $("acc-hex").value = own; $("acc-hex").classList.remove("bad"); }
}
// The window border: drawn by Windows 11 (rounded) when possible, else by the page.
async function syncFrame() {
  const frame = getComputedStyle(document.documentElement).getPropertyValue("--frame").trim();
  const native = await invoke("set_frame_color", { color: ACCENT.hex(ACCENT.rgb(frame) || [96, 205, 255]) }).catch(() => false);
  document.documentElement.classList.toggle("native-frame", !!native);
}
matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => applyTheme(document.documentElement.dataset.theme || "system", { instant: true }));
// Linux: the desktop draws the window's edge (syncFrame says so later; this avoids a flash of our own line).
if (window.CLIPPER_I18N?.linux) { document.documentElement.classList.add("native-frame"); $("in-wall-row").remove(); }
try {
  const t = localStorage.getItem("theme"), [a, o] = JSON.parse(localStorage.getItem("accent") || "[]");
  if (t) document.documentElement.dataset.theme = t;
  ACCENT.matugen = JSON.parse(localStorage.getItem("matugen") || "null");
  if (a) ACCENT.apply(document.documentElement, a, o);
} catch {}
// Linux: the wallpaper's colours changed (matugen.rs).
listen("matugen", (e) => { ACCENT.matugen = e.payload; if (settings) applyTheme(settings.theme); });
$("share-mb").onchange = (e) => invoke("set_share_mb", { mb: +e.target.value }).then(() => { settings.share_mb = +e.target.value; }, say);
$("ui-scale").onchange = (e) => invoke("set_ui_scale", { scale: +e.target.value }).then(() => { settings.ui_scale = +e.target.value; }, say);
// Ask for the zoom again once the page is there (WebView2 resets it on load),
// and report what the page got (goes into the log for reports).
const pageReady = () => {
  invoke("page_ready", { width: innerWidth, height: innerHeight, dpr: devicePixelRatio }).catch(() => {});
  // Windows "Animation effects" off turns every animation off (prefers-reduced-motion).
  if (!pageReady.logged && matchMedia("(prefers-reduced-motion: reduce)").matches) uiLog("animations off: Windows asks for reduced motion");
  pageReady.logged = true;
};
pageReady();
setTimeout(pageReady, 1500);
$("theme").onclick = (e) => {
  const b = e.target.closest("button[data-v]");
  if (!b || !settings || b.dataset.v === settings.theme) return;
  settings.theme = b.dataset.v;
  applyTheme(settings.theme);
  invoke("set_theme", { theme: settings.theme }).catch(say);
};
let accSave = 0;
const saveAccent = (now) => {
  clearTimeout(accSave);
  const send = () => invoke("set_accent", { accent: settings.accent, color: settings.accent_color }).catch(say);
  if (now) send(); else accSave = setTimeout(send, 250);
};
$("accent").onclick = (e) => {
  const b = e.target.closest("button[data-v]");
  if (!b || !settings || b.dataset.v === settings.accent) return;
  settings.accent = b.dataset.v;
  applyTheme(settings.theme);
  saveAccent(true);
};
$("acc-hue").oninput = (e) => {
  settings.accent_color = ACCENT.vivid(+e.target.value);
  applyTheme(settings.theme, { instant: true });
  saveAccent();
};
$("acc-hex").oninput = (e) => {
  const v = e.target.value.trim().replace(/^#?/, "#"), ok = /^#([\da-f]{3}|[\da-f]{6})$/i.test(v);
  e.target.classList.toggle("bad", !ok);
  if (!ok) return;
  settings.accent_color = ACCENT.hex(ACCENT.rgb(v));
  applyTheme(settings.theme, { instant: true });
  saveAccent();
};
$("acc-hex").onblur = () => syncAppearance(settings.theme, settings.accent, settings.accent_color);
$("acc-hex").onkeydown = (e) => { if (e.key === "Enter") e.target.blur(); };

// ---------- updates ----------
let pendingUpdate = null, checkedAt = null;
function showUpdate(u, again = false) {
  pendingUpdate = u;
  if (!again || !checkedAt) checkedAt = new Date();
  const at = checkedAt.toLocaleTimeString(LOC(), { hour: "2-digit", minute: "2-digit", second: "2-digit" });
  $("update-text").textContent = u ? TF("Version {version} is available", { version: u.version }) : TF("You have the latest version (checked {time})", { time: at });
  $("install-update").classList.toggle("hidden", !u);
  $("tab-settings").classList.toggle("has-update", !!u);
  document.querySelector('.set-nav [data-sec="updates"]').classList.toggle("has-update", !!u);
}
$("check-update").onclick = async () => {
  // Every click really checks (github.com pages, no hourly limit); "Checking…" stays
  // at least half a second so a fast answer still shows the click did something.
  $("check-update").disabled = true;
  $("update-text").textContent = T("Checking…");
  const [r] = await Promise.allSettled([invoke("check_update"), new Promise((ok) => setTimeout(ok, 500))]);
  $("check-update").disabled = false;
  if (r.status === "fulfilled") showUpdate(r.value);
  else $("update-text").textContent = String(r.reason);
};
$("install-update").onclick = async () => {
  if (!pendingUpdate) return;
  $("install-update").disabled = $("check-update").disabled = true;
  $("update-text").textContent = T("Downloading…");
  try { await invoke("install_update", { version: pendingUpdate.version }); }
  catch (err) {
    $("update-text").textContent = TF("Update failed: {error}", { error: err });
    $("install-update").disabled = $("check-update").disabled = false;
  }
};
listen("update-available", (e) => {
  showUpdate(e.payload);
  say(TF("Clipper {version} is available: Settings → Updates.", { version: e.payload.version }));
});
listen("update-checked", () => { if (!pendingUpdate) showUpdate(null); });
listen("update-progress", (e) => { $("update-text").textContent = TF("Downloading… {pct}%", { pct: e.payload }); });

// ---------- settings: games ----------
let games = [];
async function loadGames() {
  try {
    games = await invoke("list_games");
    const apps = new Set(games.filter((g) => g.custom).map((g) => folderName(g.name)));
    const changed = apps.size !== appFolders.size || [...apps].some((a) => !appFolders.has(a));
    appFolders = apps;
    renderGames();
    if (changed) { refreshIcons(); loadClips(); }   // the library splits games and apps
  } catch (err) { say(err); }
}
// Settings → Games & apps (0.9.0, part 4): every game folds open to its own clip
// length, quality and game sound; "Custom" shows when one differs. One open at a time.
let openGame = null;
const GAME_LENS = [15, 30, 45, 60, 120, 180, 300];
function gameChoices() {
  const q = { high: T("High"), balanced: T("Balanced"), small: T("Small files") };
  const m = { game: T("Only the game"), desktop: T("Everything I hear (output device)"), except_music: T("Everything except my music"), off: T("Off") };
  return [
    ["buffer_secs", T("Clip length"), GAME_LENS.map((n) => [n, lenText(n)]), lenText(settings.buffer_secs)],
    ["quality", T("Quality"), Object.entries(q), q[settings.quality] || settings.quality],
    ["game_mode", T("Game sound"), Object.entries(m), m[settings.audio?.game_mode] || ""],
  ];
}
function gameRow(g, i) {
  const own = () => settings.per_game?.[g.name] || {};
  const box = document.createElement("div");
  box.className = "game-row";
  const head = document.createElement("div");
  head.className = "set game-head";
  head.tabIndex = 0;
  head.setAttribute("role", "button");
  const cb = document.createElement("input");
  cb.id = `game-sw-${i}`;
  cb.type = "checkbox";
  cb.className = "switch";
  cb.checked = g.enabled;
  cb.setAttribute("aria-label", g.name);
  cb.onclick = (e) => e.stopPropagation();   // the switch only switches; it doesn't open the row
  cb.onchange = () => {
    g.enabled = cb.checked;
    invoke("set_game_enabled", { name: g.name, enabled: cb.checked }).catch(say);
  };
  head.append(iconImg(icons[g.name] || (g.custom ? "icons/app.svg" : "icons/game.svg"), "game-icon"));
  const text = document.createElement("span"); text.className = "set-text";
  const name = document.createElement("b"); name.textContent = g.name;
  const tag = document.createElement("i"); tag.className = "custom-tag"; tag.textContent = T("Custom", "game");
  const line = document.createElement("span"); line.className = "game-name"; line.append(name, tag);
  text.append(line);
  if (g.store) { const st = document.createElement("small"); st.textContent = g.store; text.append(st); }
  head.append(text);
  const back = document.createElement("button");
  back.className = "small ghost game-back"; back.textContent = T("Back to default");
  head.append(back);
  if (g.custom) {
    const rm = document.createElement("button"); rm.className = "small"; rm.textContent = T("Remove");
    rm.onclick = (ev) => { ev.stopPropagation(); invoke("remove_custom_game", { name: g.name }).then(loadGames, say); };
    head.append(rm);
  }
  const caret = document.createElement("span"); caret.className = "game-caret"; caret.innerHTML = CARET_SVG;
  head.append(caret, cb);
  const panel = document.createElement("div");
  panel.className = "game-panel hidden";
  const sels = {};
  for (const [key, label, opts, general] of gameChoices()) {
    const row = document.createElement("div"); row.className = "set";
    const l = document.createElement("span"); l.className = "set-text"; l.innerHTML = "<b></b>"; l.firstChild.textContent = label;
    const sel = document.createElement("select");
    sel.add(new Option(general ? TF("Default ({value})", { value: general }) : T("Default"), ""));
    for (const [v, t] of opts) sel.add(new Option(t, String(v)));
    sel.value = own()[key] != null ? String(own()[key]) : "";
    sel.onchange = save;
    sels[key] = sel;
    row.append(l, sel);
    panel.append(row);
    window.enhanceSelect?.(sel);
  }
  const note = document.createElement("p"); note.className = "hint game-note";
  note.textContent = T("A different quality or game sound restarts the recorder before the game's clipping starts.");
  panel.append(note);
  function sync() {
    const on = Object.keys(own()).length > 0;
    box.classList.toggle("custom", on);
    for (const [k, sel] of Object.entries(sels)) sel.closest(".set").classList.toggle("differs", sel.value !== "");
  }
  async function save() {
    const o = {};
    if (sels.buffer_secs.value) o.buffer_secs = +sels.buffer_secs.value;
    if (sels.quality.value) o.quality = sels.quality.value;
    if (sels.game_mode.value) o.game_mode = sels.game_mode.value;
    try {
      await invoke("set_game_override", { name: g.name, settings: o });
      settings.per_game = { ...(settings.per_game || {}) };
      if (Object.keys(o).length) settings.per_game[g.name] = o; else delete settings.per_game[g.name];
    } catch (e) { say(e); }
    sync();
  }
  back.onclick = (e) => { e.stopPropagation(); for (const sel of Object.values(sels)) sel.value = ""; save(); };
  const toggle = () => {
    const open = panel.classList.contains("hidden");
    if (open && openGame && openGame !== box) openGame.close();
    box.classList.toggle("open", open);
    if (typeof fold === "function") fold(panel, open); else panel.classList.toggle("hidden", !open);
    openGame = open ? box : null;
  };
  box.close = () => { box.classList.remove("open"); if (typeof fold === "function") fold(panel, false); else panel.classList.add("hidden"); };
  head.onclick = (e) => { if (!e.target.closest("button, input")) toggle(); };
  head.onkeydown = (e) => { if ((e.key === "Enter" || e.key === " ") && e.target === head) { e.preventDefault(); toggle(); } };
  box.append(head, panel);
  box.custom = g.custom;
  sync();
  return box;
}
function renderGames() {
  const f = $("game-filter").value.trim().toLowerCase();
  openGame = null;
  const rows = games.filter((g) => g.name.toLowerCase().includes(f)).map(gameRow);
  const apps = rows.filter((l) => l.custom), found = rows.filter((l) => !l.custom);
  $("apps-list").replaceChildren(...apps);
  $("apps-list").classList.toggle("hidden", !apps.length);
  $("games").replaceChildren(...found);
}
$("game-filter").oninput = renderGames;

// ---------- settings: audio ----------
const VOLUMES = { "a-game-volume": "game_volume", "a-discord-volume": "discord_volume", "a-mic-volume": "mic_volume" };
let devicesLoaded = false, devicesTried = false, devicesLoading = false;

// ---------- quality / screen ----------
// HDR clips: only with a graphics card that records AV1 (no HEVC; owner, 2026-12-19).
function syncHdr() {
  const sup = settings.hdr_support;
  $("opt-hdr").checked = !!settings.hdr && sup === "yes";
  $("opt-hdr").disabled = sup !== "yes";
  $("hdr-hint").textContent = sup === "yes"
    ? T("Keeps the bright colours of HDR games on an HDR screen. Recorded in AV1: plays in Clipper, Chrome and Discord, but older phones may play it badly. Copies for Discord get normal colours.")
    : sup === "no"
      ? T("Needs a graphics card that records AV1 (NVIDIA RTX 40, AMD RX 7000, Intel Arc or newer). Clips stay in normal colours.")
      : T("Clipper checks whether your graphics card records AV1 once the recorder has started.");
}
$("opt-hdr").onchange = async (e) => {
  try {
    const restarted = await invoke("set_hdr", { on: e.target.checked });
    settings.hdr = e.target.checked;
    say(e.target.checked
      ? (restarted ? T("HDR clips are on.") : T("HDR clips are on once the game closes or the recording stops."))
      : (restarted ? T("HDR clips are off.") : T("HDR clips are off once the game closes or the recording stops.")));
  } catch (err) { e.target.checked = !e.target.checked; say(err); }
};
$("quality").onchange = async (e) => {
  try {
    const restarted = await invoke("set_quality", { quality: e.target.value });
    say(restarted ? T("Quality saved and in use.") : T("Quality saved. It's used once the game closes or the recording stops."));
  } catch (err) { say(err); }
};
async function loadMonitors() {
  const sel = $("screen-monitor");
  const want = settings?.screen_monitor || "primary";
  try {
    const mons = status.obs === "ready" ? await invoke("list_monitors") : [];
    sel.replaceChildren(...screenOptions(mons));
  } catch (err) { say(err); }
  if (![...sel.options].some((o) => o.value === want)) sel.add(new Option(want, want));
  sel.value = want;
}
$("storage-limit").onchange = (e) => invoke("set_storage_limit", { gb: +e.target.value })
  .then(() => say(+e.target.value ? T("Storage limit saved.") : T("No storage limit.")), say);
$("screen-monitor").onchange = (e) => invoke("set_screen_monitor", { monitor: e.target.value })
  .then(() => { settings.screen_monitor = e.target.value; say(T("Saved.")); }, say);

// ---------- app picker ----------
// `skip`: exe names that are in the list already (not offered again).
function pickApp(title, skip = []) {
  return new Promise(async (resolve) => {
    $("picker-title").textContent = title;
    $("picker-list").textContent = T("Loading…");
    $("picker").classList.remove("hidden");
    const done = (v) => { $("picker").classList.add("hidden"); resolve(v); };
    $("picker-close").onclick = () => done(null);
    try {
      const have = new Set(skip.map((e) => e.toLowerCase()));
      const apps = (await invoke("list_running_apps")).filter((a) => !have.has(a.exe.toLowerCase()));
      $("picker-list").replaceChildren(...apps.map((a) => {
        const b = document.createElement("button");
        // The program's own icon and name; the exe name only as a tooltip.
        const n = document.createElement("span"); n.textContent = a.name;
        b.append(iconImg(a.icon || "icons/app.svg", "picker-icon"), n);
        b.title = a.exe;
        b.onclick = () => done(a);
        return b;
      }));
      if (!apps.length) $("picker-list").textContent = T("No apps with a window found.");
    } catch (err) { $("picker-list").textContent = String(err); }
  });
}
$("add-game").onclick = async () => {
  const a = await pickApp(T("Add a clip application"), games.filter((g) => g.custom).map((g) => g.exe || ""));
  if (!a) return;
  try { await invoke("add_custom_game", { app: a }); say(TF("{app} will now start clipping like a game.", { app: a.name })); loadGames(); loadIcons(); }
  catch (err) { say(err); }
};


// ---------- level meters ----------
listen("meters", (e) => {
  // The bar's mic and Discord buttons: a thin level line under the icon.
  for (const [id, name] of [["q-mic", "Mic"], ["q-discord", "Discord"]]) {
    const pct = Math.max(0, Math.min(1, ((e.payload[name] ?? -100) + 60) / 60));
    $(id).querySelector(".lv i").style.transform = `translateX(${Math.round(pct * 100) - 100}%)`;
  }
  for (const m of document.querySelectorAll(".meter")) {
    // A name ending in * stands for every input starting with it ("Sound: *" = the
    // per-program sources of "Everything except my music").
    const names = m.dataset.inputs.split(",");
    const levels = Object.entries(e.payload);
    const db = Math.max(-100, ...names.flatMap((n) => n.endsWith("*")
      ? levels.filter(([k]) => k.startsWith(n.slice(0, -1))).map(([, v]) => v)
      : [e.payload[n] ?? -100]));
    const pct = Math.max(0, Math.min(100, (db + 60) / 60 * 100));   // -60 dB .. 0 dB
    const bar = m.querySelector("i");
    bar.style.width = pct + "%";
    bar.style.setProperty("--w", pct > 0 ? (100 / pct * 100) + "%" : "100%");
  }
});
// Settings, the setup guide and the bottom bar each want them; they run while one does.
const meterUsers = new Set();
const meters = (on, who = "settings") => {
  if (on) meterUsers.add(who); else meterUsers.delete(who);
  invoke("set_meters", { on: meterUsers.size > 0 }).catch(() => {});
};
meters(!document.hidden, "dock");

function renderAudioApps(a) {
  $("audio-apps").replaceChildren(...a.apps.map((app, i) => {
    const row = document.createElement("div");
    row.className = "set";
    const name = document.createElement("div"); name.className = "set-text";
    const nb = document.createElement("b"); nb.textContent = app.name; name.append(nb);
    const r = document.createElement("input");
    r.dataset.max = 300;
    const out = document.createElement("output");
    volInit(r, (v) => { settings.audio.app_volumes[i] = v / 100; saveAudio(); });
    const meter = document.createElement("div"); meter.className = "meter"; meter.dataset.inputs = `App ${i + 1}`;
    meter.append(document.createElement("i"));
    const rm = document.createElement("button"); rm.textContent = T("Remove"); rm.className = "small";
    rm.onclick = () => { settings.audio.apps.splice(i, 1); settings.audio.app_volumes.splice(i, 1); saveAudio(); renderAudioApps(settings.audio); };
    const slider = document.createElement("div"); slider.className = "slider"; slider.append(r, out);
    volSet(r, Math.round((a.app_volumes[i] ?? 1) * 100));
    row.append(name, slider, meter, rm);
    return row;
  }));
  stCan("add-audio-app", a.apps.length < 2, "", T("At most two extra apps"));
}
$("add-audio-app").onclick = async () => {
  // Discord has its own source; apps already added aren't offered twice.
  const app = await pickApp(T("Record the sound of…"), ["Discord.exe", ...settings.audio.apps.map((x) => x.exe)]);
  if (!app) return;
  settings.audio.apps.push(app);
  settings.audio.app_volumes.push(1);
  renderAudioApps(settings.audio);
  saveAudio();
};

function showAudio(a) {
  $("a-game-mode").value = a.game_mode;
  $("a-music-apps").value = (a.music_apps || []).join(", ");
  $("a-discord-enabled").checked = a.discord_enabled;
  $("a-mic-enabled").checked = a.mic_enabled;
  $("a-mic-noise").checked = a.mic_noise_suppression;
  $("a-mic-mono").checked = !!a.mic_mono;
  $("a-mic-boost").value = a.mic_boost_db;
  $("a-mic-boost").nextElementSibling.textContent = "+" + a.mic_boost_db + " dB";
  renderAudioApps(a);
  for (const [id, key] of Object.entries(VOLUMES)) volSet($(id), Math.round(a[key] * 100));
  selectDevice("a-mic-device", a.mic_device);
  selectDevice("a-desktop-device", a.desktop_device);
  syncAudioRows();
}

// Rows that only matter with another setting fold away (foldNeeds, settings-view.js, loaded later).
function syncAudioRows() {
  if (typeof foldNeeds === "function") return foldNeeds();
  $("row-desktop").classList.toggle("hidden", $("a-game-mode").value !== "desktop");
  $("row-music").classList.toggle("hidden", $("a-game-mode").value !== "except_music");
}

function selectDevice(id, value) {
  const sel = $(id);
  if (![...sel.options].some((o) => o.value === value)) {
    sel.add(new Option(value === "default" ? T("Windows default") : value, value));
  }
  sel.value = value;
}

function fillDevices(id, devices, current) {
  const sel = $(id);
  sel.replaceChildren(...devices.map((d) => new Option(d.name, d.id)));
  selectDevice(id, current);
}

async function loadDevices() {
  if (status.obs !== "ready" || !settings || devicesLoading) return;
  devicesLoading = true;
  try {
    const [inputs, outputs] = [await invoke("list_audio_devices", { output: false }),
                               await invoke("list_audio_devices", { output: true })];
    fillDevices("a-mic-device", inputs, settings.audio.mic_device);
    fillDevices("a-desktop-device", outputs, settings.audio.desktop_device);
    devicesLoaded = true;
  } catch (err) { say(TF("Could not list audio devices: {error}", { error: err })); }
  finally { devicesLoading = false; }
}
$("refresh-devices").onclick = loadDevices;

let audioTimer;
function saveAudio() {
  const a = {
    game_mode: $("a-game-mode").value,
    desktop_device: $("a-desktop-device").value || "default",
    game_volume: volGet($("a-game-volume")) / 100,
    discord_enabled: $("a-discord-enabled").checked,
    discord_volume: volGet($("a-discord-volume")) / 100,
    mic_enabled: $("a-mic-enabled").checked,
    mic_device: $("a-mic-device").value || "default",
    mic_volume: volGet($("a-mic-volume")) / 100,
    mic_noise_suppression: $("a-mic-noise").checked,
    mic_mono: $("a-mic-mono").checked,
    mic_boost_db: +$("a-mic-boost").value,
    apps: settings.audio.apps || [],
    app_volumes: settings.audio.app_volumes || [],
    music_apps: $("a-music-apps").value.split(",").map((x) => x.trim()).filter(Boolean),
  };
  settings.audio = a;
  syncQuick();
  syncAudioRows();
  clearTimeout(audioTimer);
  // Sliders fire continuously: apply once they settle.
  audioPending = () => { audioPending = null; return invoke("set_audio", { audio: a }).then(() => say(T("Audio settings saved.")), say); };
  audioTimer = setTimeout(() => audioPending?.(), 250);
}
// Save stores a change still waiting for its 250 ms; Cancel drops it.
let audioPending = null;
function flushAudio(keep) {
  clearTimeout(audioTimer);
  const p = audioPending;
  audioPending = null;
  return keep && p ? p() : Promise.resolve();
}
for (const id of ["a-game-mode", "a-desktop-device", "a-discord-enabled", "a-mic-enabled", "a-mic-device", "a-mic-noise", "a-mic-mono", "a-music-apps"]) {
  $(id).onchange = saveAudio;
}
$("a-mic-boost").oninput = (e) => { e.target.nextElementSibling.textContent = "+" + e.target.value + " dB"; saveAudio(); };
for (const id of Object.keys(VOLUMES)) volInit($(id), saveAudio);

// ---------- events ----------
listen("status", (e) => {
  const was = status?.obs;
  status = e.payload;
  render();
  // The recorder just started: it may have found out whether this card records AV1 (HDR clips).
  if (status.obs === "ready" && was !== "ready" && settings) {
    invoke("get_settings").then((s) => { settings.hdr_support = s.hdr_support; settings.hdr_active = s.hdr_active; syncHdr(); }).catch(() => {});
  }
});
// Changed outside the page (tray menu, a toast button): show the new values.
listen("settings-changed", () => { foldExternal(); loadSettings().then(() => { syncClipping(); if (games.length) loadGames(); }); });
// A change from the tray, a key or a toast while Settings is open is not the
// page's to undo: Cancel keeps it (only games the page didn't touch).
async function foldExternal() {
  const snap = settingsSnap;
  if (!snap || cancelling) return;
  try {
    const [s, g] = await Promise.all([tauriInvoke("get_settings"), tauriInvoke("list_games")]);
    if (snap !== settingsSnap) return;
    snap.s.clipping_enabled = s.clipping_enabled;
    const now = new Map(g.map((x) => [x.name, x]));
    for (const old of snap.games) {
      const n = now.get(old.name);
      if (n && !touchedGames.has(old.name)) old.enabled = n.enabled;
    }
  } catch (err) { uiLog("settings fold: " + err); }
}
listen("clip-saved", (e) => { say(TF("Saved: {name}", { name: e.payload })); loadClips(); });
listen("clips-changed", () => loadClips());
// Play or Edit in the "Clip saved" pop-up.
listen("open-clip", async ({ payload }) => {
  let c;
  for (let i = 0; i < 3 && !c; i++) { await loadClips(); c = lastAll?.find((x) => x.path === payload.path); }
  if (!c) return;
  if (c.kind === "image") return openViewer(c);
  await (payload.play ? openEditor : openClip)(c);
  if (payload.play && ed.info?.path === c.path && edv.paused) togglePlay();
});
listen("error", (e) => say(e.payload));

// ---------- what's new after an update ----------
function inline(t) {
  const span = document.createElement("span");
  t.split("**").forEach((part, i) => span.append(i % 2 ? Object.assign(document.createElement("b"), { textContent: part }) : part));
  return span;
}
// Releases that come with pictures: slides above the list (files in ui/whatsnew/<version>/).
const WHATS_NEW_MEDIA = {
  "0.10.0": [   // made by scripts/ui-preview/demo.sh
    { img: "editor.jpg", caption: "The new editor: put clips together with text, music and effects" },
    { img: "library.jpg", caption: "All your clips, recordings and screenshots in one place" },
    { img: "settings.jpg", caption: "Game, Discord and microphone each on their own track" },
  ],
};
function whatsNewSlides(entries) {
  const version = entries.map((e) => e.version).find((v) => WHATS_NEW_MEDIA[v]);
  const box = $("wn-slides"), dots = $("wn-dots");
  $("whatsnew-media").classList.toggle("hidden", !version);
  $("whatsnew").querySelector(".picker-box").classList.toggle("wide", !!version);
  if (!version) return;
  const items = WHATS_NEW_MEDIA[version];
  box.replaceChildren(...items.map((s) => {
    const fig = document.createElement("figure");
    const m = document.createElement(s.video ? "video" : "img");
    m.src = `whatsnew/${version}/${s.video || s.img}`;
    if (s.video) Object.assign(m, { muted: true, loop: true, autoplay: true, playsInline: true });
    else m.alt = s.caption;
    const cap = document.createElement("figcaption");
    cap.textContent = s.caption;
    fig.append(m, cap);
    return fig;
  }));
  const go = (k) => box.children[k]?.scrollIntoView({ behavior: "smooth", block: "nearest", inline: "start" });
  dots.replaceChildren(...items.map((s, k) => {
    const b = document.createElement("button");
    b.type = "button";
    b.setAttribute("aria-label", TF("Picture {n}: {caption}", { n: k + 1, caption: s.caption }));
    b.classList.toggle("on", k === 0);
    b.onclick = () => go(k);
    return b;
  }));
  const cur = () => Math.round(box.scrollLeft / Math.max(1, box.clientWidth));
  box.onscroll = () => [...dots.children].forEach((d, k) => d.classList.toggle("on", k === cur()));
  $("whatsnew").onkeydown = (e) => {
    if (e.key === "ArrowRight") go(Math.min(items.length - 1, cur() + 1));
    if (e.key === "ArrowLeft") go(Math.max(0, cur() - 1));
  };
}
// What is only for Windows or Linux comes last, under its own line (scripts/notes.py does the same).
function whatsNewParts(items) {
  const parts = [["", []], ["Windows", []], ["Linux", []]];
  for (const t of items) {
    const m = t.match(/^(Windows|Linux): (.)/);
    parts.find((p) => p[0] === (m ? m[1] : ""))[1].push(m ? m[2].toUpperCase() + t.slice(m[0].length) : t);
  }
  return parts.filter((p) => p[1].length);
}
// After an update: the versions since the last one seen. From Settings: every version.
async function showWhatsNew(all = false) {
  const entries = await invoke(all ? "changelog_all" : "whats_new").catch(() => []);
  if (!entries.length) return void (all || clipCamAsk());
  whatsNewSlides(all ? [] : entries);
  // The entries themselves stay English (CHANGELOG.md).
  $("whatsnew-title").textContent = all ? T("Changes in Clipper") : T("What's new in Clipper");
  $("whatsnew-close").textContent = all ? T("Close") : T("Got it");
  $("whatsnew-list").replaceChildren(...entries.flatMap((e) => {
    const h = document.createElement("h3");
    h.textContent = TF("Version {version}", { version: e.version });
    return [h, ...whatsNewParts(e.items).flatMap(([os, items]) => {
      const ul = document.createElement("ul");
      ul.append(...items.map((t) => { const li = document.createElement("li"); li.append(inline(t)); return li; }));
      return os ? [Object.assign(document.createElement("h4"), { textContent: TF("Only on {system}", { system: os }) }), ul] : [ul];
    })];
  }));
  $("whatsnew").classList.remove("hidden");
  $("whatsnew").querySelector(".picker-scroll").scrollTop = 0;
}
$("licences").onclick = () => invoke("open_licences").catch(say);
$("show-changelog").onclick = () => showWhatsNew(true);
$("whatsnew-close").onclick = () => {
  $("whatsnew").classList.add("hidden"); uiLog("what's new closed");
  $("wn-slides").querySelectorAll("video").forEach((v) => v.pause());
  clipCamAsk();
};

// The questions after it live in scripts that load later (clipcam.js): wait for those.
const scriptsLoaded = new Promise((r) => (document.readyState === "loading" ? document.addEventListener("DOMContentLoaded", r, { once: true }) : r()));
const settingsReady = loadSettings();
settingsReady.then(() => invoke("get_status")).then((s) => { status = s; render(); return scriptsLoaded; }).then(() => showWhatsNew());
// Scrollbars show while scrolling and fade from view a moment after (see style.css).
document.addEventListener("scroll", (e) => {
  const el = e.target === document ? document.scrollingElement : e.target;
  if (!el?.classList) return;
  el.classList.add("scrolling");
  clearTimeout(el.scrollHide);
  el.scrollHide = setTimeout(() => el.classList.remove("scrolling"), 1200);
}, { capture: true, passive: true });

// Scroll edges: fade the top/bottom where more content is hidden, so it doesn't look cut off.
function scrollEdges(el) {
  // Only when it changes: WebKit works out every card's style again on each set, also of the
  // same value, and scrolling stuttered.
  const fade = (name, px) => {
    // WebKitGTK paints the mask on the CPU, the whole window each time: on or off there.
    const v = `${window.CLIPPER_MEDIA ? (px >= 1 ? 28 : 0) : Math.min(28, Math.max(0, Math.round(px)))}px`;
    if (el.style.getPropertyValue(name) !== v) el.style.setProperty(name, v);
  };
  fade("--ft", el.scrollTop);
  fade("--fb", el.scrollHeight - el.clientHeight - el.scrollTop);
}
// The frame rate the page really gets, once, for the log ("everything is laggy" reports).
setTimeout(() => {
  if (document.hidden) return;
  let n = 0, from = 0;
  const f = (t) => { from ||= t; if (t - from < 1000) { n++; requestAnimationFrame(f); } else uiLog(`page: ${Math.round(n * 1000 / (t - from))} fps`); };
  requestAnimationFrame(f);
}, 4000);
for (const el of document.querySelectorAll(".view:not(#view-settings), .set-body, .ed-scroll, .picker-scroll, #st-inspect")) {
  el.addEventListener("scroll", () => scrollEdges(el), { passive: true });
  new ResizeObserver(() => scrollEdges(el)).observe(el);
  new MutationObserver(() => scrollEdges(el)).observe(el, { childList: true, subtree: true });
}
