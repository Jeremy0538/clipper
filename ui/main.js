const { invoke: tauriInvoke, convertFileSrc } = window.__TAURI__.core;
// Every call that changes a setting while Settings is open re-checks whether
// Save/Cancel should show (see settingsDirtyCheck).
const SETTING_CMD = /^(set_(?!meters$|frame_color$|favorite$|report_token$|clips_dir$)|add_custom_game$|remove_custom_game$)/;
// Shared icons, so every menu arrow and every "done" tick looks the same.
const CARET_SVG = '<svg class="ico caret" viewBox="0 0 24 24" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg>';
const CHECK_SVG = '<svg class="ico" viewBox="0 0 24 24" aria-hidden="true"><path d="m5 12.5 4.5 4.5L19 7.5"/></svg>';
const touchedGames = new Set();   // games switched in Settings since it opened
async function invoke(cmd, args) {
  if (cmd === "set_game_enabled" && args?.name) touchedGames.add(args.name);
  try { return await tauriInvoke(cmd, args); }
  finally { if (SETTING_CMD.test(cmd)) settingsDirtyCheck(); }
}
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);
let status = { obs: "", buffer: false, game: null };
let settings = null;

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
  clearTimeout(dk.msgTimer);
  const back = () => { if (dk.panel === "msg") dockPanel(dk.note ? "note" : "who"); };
  if (!t) return back();
  put($("msg"), t);
  $("msg").parentNode.title = t;
  dockPanel("msg");
  // Long enough to read: about 2 s plus a little per word, at most 6 s.
  dk.msgTimer = setTimeout(back, Math.min(6000, 1800 + 45 * t.length));
}
const uiLog = (m) => invoke("ui_log", { msg: String(m) }).catch(() => {});
window.addEventListener("error", (e) => uiLog(`error: ${e.message} @ ${e.filename}:${e.lineno}`));
window.addEventListener("unhandledrejection", (e) => uiLog(`unhandled: ${e.reason}`));

// Everything clickable answers a click the same way: a short, small dip
// (restarted on each click), no bounce. Buttons to 96 %; clip thumbnails and
// choice cards to 98.5 %. Rows with a switch don't dip: the switch moves.
// The games filter chip is left out: its menu is placed right under it.
const SOFT_TAP = ".thumb, .choice";
document.addEventListener("click", (e) => {
  const t = e.target.closest?.("button, " + SOFT_TAP);
  if (!t || t.disabled || t.classList.contains("chip-menu")) return;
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
const UNDOABLE = ["sound", "toast", "autostart", "autostart_tray", "close_to_tray", "test_builds", "clipping_enabled", "clip_mode",
  "ui_scale", "share_mb", "toast_off", "buffer_secs", "quality", "hdr", "screen_monitor", "storage_limit_gb", "theme", "audio",
  "hotkey", "record_hotkey", "screenshot_hotkey", "master_hotkey", "buffer_hotkey", "language"];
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
      if (snap === settingsSnap) $("set-foot").classList.toggle("show", settingsDiffer(s, snap.s, g, snap.games));
    } catch (err) { uiLog("settings check: " + err); }
  }, 120);
}
const settingsOpen = () => !$("view-settings").classList.contains("hidden") && !$("view-settings").classList.contains("closing");
let settingsCloseTimer;
async function openSettings() {
  settingsSnap = null;
  touchedGames.clear();
  $("set-foot").classList.remove("show");
  clearTimeout(settingsCloseTimer);
  $("view-settings").classList.remove("hidden", "closing");
  $("tab-settings").classList.add("active");
  loadDevices(); loadGames(); loadMonitors();
  meters(true);
  try {
    const [s, g] = await Promise.all([invoke("get_settings"), invoke("list_games")]);
    settingsSnap = { s, games: g };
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
}
$("set-save").onclick = () => { flushAudio(true); closeSettings(); };   // every change is stored already
$("set-cancel").onclick = $("set-x").onclick = () => cancelSettings();
let cancelling = false;
async function cancelSettings() {
  const snap = settingsSnap;
  if (cancelling) return;
  await flushAudio(false);   // a slider moved just now: not stored, and now never
  if (!snap) return closeSettings();
  cancelling = true;
  const o = snap.s;
  let undone = 0;
  const run = async (cmd, args) => { undone++; await invoke(cmd, args).catch((e) => uiLog(`undo ${cmd}: ${e}`)); };
  try {
    const now = await invoke("get_settings");
    for (const k of ["sound", "toast", "autostart", "autostart_tray", "close_to_tray", "test_builds"]) {
      if (now[k] !== o[k]) await run("set_option", { name: k, value: o[k] });
    }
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
    if (now.theme !== o.theme) { await run("set_theme", { theme: o.theme }); applyTheme(o.theme); }
    if (now.language !== o.language) { undone++; await setLanguage(o.language).catch((e) => uiLog(`undo set_language: ${e}`)); }
    if (JSON.stringify(now.audio) !== JSON.stringify(o.audio)) await run("set_audio", { audio: o.audio });
    // Keys that were swapped can only go back one after the other: a key is
    // refused while another slot still has it. Retry until nothing changes.
    let keys = [["clip", "hotkey"], ["record", "record_hotkey"], ["screenshot", "screenshot_hotkey"],
      ["master", "master_hotkey"], ["buffer", "buffer_hotkey"]].filter(([, k]) => JSON.stringify(now[k]) !== JSON.stringify(o[k]));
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
}
for (const b of document.querySelectorAll(".set-nav button")) b.onclick = () => showSection(b.dataset.sec);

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
const fmtWhen = (t) => new Date(t * 1000).toLocaleString(LOC(), { dateStyle: "medium", timeStyle: "short" });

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
  const icon = err || !on ? "icons/off.svg" : desk ? "icons/desktop.svg" : status.game ? status.game_icon || "icons/game.svg"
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
  const len = settings?.buffer_secs || 120;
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
  $("toast-kinds").classList.toggle("hidden", !settings.toast);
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
    if (!thumb.isConnected || !thumb.matches(":hover") || selecting) return;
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

// Opens the filtered game's folder (All and Starred: the clips folder).
$("open-folder").onclick = () => invoke("open_clips_folder", { folder: openFolderTarget() }).catch(say);

// ---- icons: games/apps (Steam's or the program's own), the desktop, screenshots ----
let icons = {}, lastIconGame;
const FOLDER_ICONS = { "Desktop": "icons/desktop.svg", "Recordings": "icons/recording.svg", "Screenshots": "icons/screenshot.svg" };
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
    const want = folderIcon(img.title);
    if (img.getAttribute("src") !== want) img.src = want;
  }
  if (document.querySelector("#folders .chip-icon")) refilter();   // a chip with a game's icon: redraw the chips (cards are kept)
}

// ---- select clips: combine (in the order clicked) or delete ----
let selecting = false, selected = [];
const clipTime = new Map(); // path -> recorded (s): edits keep the original's time
const byAge = (a, b) => (clipTime.get(a) ?? 0) - (clipTime.get(b) ?? 0) || a.localeCompare(b);
const isImage = (path) => /\.(png|jpe?g)$/i.test(path);
// Delete buttons are trash cans. The first click arms one: it turns red and
// says "Sure?"; a second click within 3 s deletes. Returns whether it was armed.
const TRASH = '<svg class="ico" viewBox="0 0 24 24"><path d="M3.5 6.5h17"/><path d="M8.5 6.5V5a1.5 1.5 0 0 1 1.5-1.5h4A1.5 1.5 0 0 1 15.5 5v1.5"/><path d="M5.5 6.5l.9 12.6a2 2 0 0 0 2 1.9h7.2a2 2 0 0 0 2-1.9l.9-12.6"/><path d="M10 11v5.5M14 11v5.5"/></svg>';
function armTrash(btn, text = T("Sure?")) {
  if (btn.classList.contains("armed")) return true;
  btn.classList.add("armed");
  const s = document.createElement("span");
  s.className = "sure"; s.textContent = text;
  btn.append(s);
  btn.armTimer = setTimeout(() => disarmTrash(btn), 3000);
  return false;
}
function disarmTrash(btn) {
  clearTimeout(btn.armTimer);
  btn.classList.remove("armed");
  btn.querySelector(".sure")?.remove();
}
function disarmDelete() {
  const d = $("sel-delete");
  disarmTrash(d);
  d.title = selected.length ? TP(selected.length, "Move the selected clip to the recycle bin (Shift+click: no question)", "Move the {n} selected clips to the recycle bin (Shift+click: no question)")
    : T("Move the selected clips to the recycle bin (Shift+click: no question)");
}
// The filter chips show their names when they fit on one line next to the tools (Select
// mode makes those wider); only when they don't, chips with an icon show just it and the count.
function fitChips() {
  const f = $("folders");
  const wraps = () => {
    // By their middles: the divider is shorter than a chip and centred on the row.
    const mid = (k) => k.offsetTop + k.offsetHeight / 2;
    const kids = [...f.children].filter((k) => k.offsetParent);
    return kids.some((k) => mid(k) > mid(kids[0]) + 10);
  };
  // Step 1: chips as icons. Step 2: the selection bar drops its words and dividers too.
  f.classList.remove("compact");
  document.body.classList.remove("sel-tight");
  if (wraps()) f.classList.add("compact");
  if (wraps()) document.body.classList.add("sel-tight");
  animateMenuChips(f);
}
// The Games/Apps chip shows the picked game's name: when its width changes (a long title), it
// grows or shrinks smoothly from its old width instead of jumping.
// The width on screen of the chip being replaced (also mid-animation), taken just before the
// chips are rebuilt (keepMenuChipWidths), so a redraw during the animation carries on from there.
let menuChipFrom = new Map();   // kind → width shown just before the rebuild
function keepMenuChipWidths() {
  menuChipFrom = new Map([...document.querySelectorAll("#folders .chip-menu")].map((b) => [b.dataset.kind, b.getBoundingClientRect().width]));
}
function animateMenuChips(f) {
  const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
  for (const b of f.querySelectorAll(".chip-menu")) {
    const kind = b.dataset.kind, from = menuChipFrom.get(kind);
    menuChipFrom.delete(kind);   // used once: a later fitChips (resize) on the same chip does nothing
    const to = b.offsetWidth;
    if (still || !from || Math.abs(from - to) < 2) continue;
    b.animate([{ width: `${from}px` }, { width: `${to}px` }], { duration: 220, easing: "cubic-bezier(.2,.8,.2,1)" });
  }
}
{
  let w = 0;
  new ResizeObserver(([e]) => { if (Math.round(e.contentRect.width) !== w) { w = Math.round(e.contentRect.width); fitChips(); } })
    .observe(document.querySelector(".chip-row"));
}

// Selected clips stay in the order they were clicked: that is the order Combine joins them
// in (the number on each card). Before 0.6.7 they were sorted by age, so the numbers jumped.
// Shows or hides a toolbar item; one that appears grows in instead of popping up.
function reveal(el, on) {
  const was = !el.classList.contains("hidden");
  el.classList.toggle("hidden", !on);
  if (on && !was && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
    el.animate([{ opacity: 0, transform: "scale(.85)" }, { opacity: 1, transform: "none" }], { duration: 160, easing: "cubic-bezier(.2,.8,.2,1)" });
  }
}
function syncSelection() {
  document.body.classList.toggle("selecting", selecting);
  $("sel-mode").textContent = selecting ? T("Done") : T("Select");
  for (const id of ["sel-info", "sel-clear", "sel-all"]) reveal($(id), selecting);
  for (const d of document.querySelectorAll(".sel-div")) reveal(d, selecting);
  disarmCombine();
  // Combine is always shown while selecting, so it can be found; it works from two videos.
  const canCombine = selected.length >= 2 && !selected.some(isImage);
  reveal($("sel-combine"), selecting);
  $("sel-combine").disabled = !canCombine;
  $("sel-combine").title = canCombine ? T("Join the selected videos into one, in the order of their numbers")
    : selected.some(isImage) ? T("Screenshots can't be combined: select only videos") : T("Select two or more videos to join them into one");
  reveal($("sel-delete"), selecting && selected.length > 0);
  disarmDelete();
  // Info, not a button: a count badge and plain text.
  if (selected.length) {
    const n = document.createElement("b"); n.className = "sel-count"; n.textContent = selected.length;
    const t = document.createElement("span"); t.className = "sel-word"; t.textContent = T("selected");
    $("sel-info").replaceChildren(n, t);
  } else $("sel-info").textContent = T("Click clips to select them");
  $("sel-info").classList.toggle("empty", !selected.length);
  fitChips();
  for (const el of document.querySelectorAll(".clip")) {
    const i = selected.indexOf(el.dataset.path);
    const was = el.classList.contains("selected");
    el.classList.toggle("selected", i >= 0);
    el.querySelector(".order")?.remove();
    if (i >= 0) {
      const b = document.createElement("span"); b.className = was ? "order" : "order pop"; b.textContent = i + 1;
      el.querySelector(".thumb").append(b);
    }
  }
}
$("sel-mode").onclick = () => { selecting = !selecting; if (!selecting) selected = []; syncSelection(); };
$("sel-clear").onclick = () => { selected = []; syncSelection(); };
// All clips shown right now (respects the folder / Starred filter); the ones not picked
// yet are added oldest first, after the picked ones.
$("sel-all").onclick = () => {
  const more = [...document.querySelectorAll("#clips .clip")].map((el) => el.dataset.path).filter((p) => !selected.includes(p));
  selected.push(...more.sort(byAge));
  syncSelection();
};
// Windows can't move a file to the recycle bin while a <video> still has it
// open: let go of it everywhere (editor, thumbnails) first.
function releaseMedia(path) {
  const url = convertFileSrc(path);
  for (const v of document.querySelectorAll("video")) {
    const src = v.getAttribute("src") || "";
    if (src && src.split("#")[0] === url) {
      v.pause();
      v.removeAttribute("src");
      v.load();
    }
  }
}
// Deleting always asks first ("Sure?", click again), unless Shift is held.
$("sel-delete").onclick = async (e) => {
  const d = $("sel-delete");
  if (!e.shiftKey && !armTrash(d, TF("Delete {n}?", { n: selected.length }))) return;   // first click arms, second deletes
  disarmTrash(d);
  d.disabled = true;
  let ok = 0;
  const failed = [];
  for (const path of [...selected]) {
    releaseMedia(path);
    try { await invoke("delete_clip", { path }); ok++; }
    catch (err) { failed.push(err); }
  }
  d.disabled = false;
  for (const card of document.querySelectorAll(".clip.selected")) card.classList.add("removing");
  if (ok) await afterAnim(240);
  selected = []; selecting = false; syncSelection();
  say(failed.length ? TF("Moved {n} to the recycle bin; {failed} failed: {error}", { n: ok, failed: failed.length, error: failed[0] })
    : TF("Moved {n} to the recycle bin.", { n: ok }));
  loadClips();
};
// Combine asks first, in a small menu under the button: keep the original clips or delete them
// (to the recycle bin). Shift-click combines right away and keeps them.
function disarmCombine() { if (document.querySelector(".combine-menu:not(.closing)")) closeShare(); }
$("sel-combine").onclick = (e) => {
  e.stopPropagation();
  if (e.shiftKey) return combineSelected(false);
  if (document.querySelector(".combine-menu:not(.closing)")) return closeShare();   // a second click closes it
  closeShare();
  const n = selected.length;
  const menu = document.createElement("div");
  menu.className = "share-menu combine-menu";
  const head = document.createElement("div");
  head.className = "share-head";
  head.textContent = TF("Combine {n} videos", { n });
  const opt = (label, sub, del) => {
    const b = document.createElement("button");
    b.className = "share-opt" + (del ? " danger-opt" : "");
    b.innerHTML = "<span><b></b><small></small></span>";
    b.querySelector("b").textContent = label;
    b.querySelector("small").textContent = sub;
    b.onclick = (ev) => { ev.stopPropagation(); closeShare(); combineSelected(del); };
    return b;
  };
  menu.append(head,
    opt(T("Keep the clips"), T("Adds the combined video; the clips stay"), false),
    opt(T("Delete the clips"), TF("Adds the combined video; the {n} clips go to the recycle bin", { n }), true));
  document.body.append(menu);
  const r = $("sel-combine").getBoundingClientRect(), m = menu.getBoundingClientRect();
  menu.style.top = `${Math.max(4, r.bottom + 4 + m.height > innerHeight ? r.top - 4 - m.height : r.bottom + 4)}px`;
  menu.style.left = `${Math.max(4, Math.min(r.left, innerWidth - m.width - 4))}px`;
};
async function combineSelected(deleteOld) {
  const paths = [...selected];
  $("sel-combine").disabled = true;
  say(T("Combining… (first time: downloading ffmpeg)"));
  try {
    await invoke("combine_clips", { paths });
  } catch (err) { say(TF("Combine failed: {error}", { error: err })); syncSelection(); return; }
  let failed = 0;
  if (deleteOld) {
    // The combined video is made: now the originals can go (the cards fade out first).
    for (const card of document.querySelectorAll(".clip.selected")) card.classList.add("removing");
    for (const path of paths) {
      releaseMedia(path);
      try { await invoke("delete_clip", { path }); } catch { failed++; }
    }
    await afterAnim(240);
  }
  selected = []; selecting = false; syncSelection();
  say(!deleteOld ? T("Combined into a new clip.") : failed ? TP(failed, "Combined; {n} clip could not be moved to the recycle bin.", "Combined; {n} clips could not be moved to the recycle bin.")
    : TF("Combined into a new clip; the {n} clips are in the recycle bin.", { n: paths.length }));
  loadClips();
}
listen("combine-progress", (e) => say(TF("Combining… {pct}%", { pct: e.payload })));

function clipCard(c) {
  const el = document.createElement("div");
  el.className = "clip";
  const isImg = c.kind === "image";
  el.innerHTML = `<div class="thumb${isImg ? " img" : ""}" title="${isImg ? TH("View") : TH("Play and edit")}">${isImg ? "<img alt=''>" : "<img alt=''><span class='dur'></span>"}</div>
    <div class="meta"><div><div class="name-row"><div class="name" title="${TH("Double-click to rename")}"></div></div><div class="sub"></div></div>
      <button class="star iconbtn" aria-label="${TH("Star")}"><svg class="ico" viewBox="0 0 24 24"><path d="m12 3.2 2.7 5.6 6.1.8-4.5 4.2 1.1 6.1L12 17l-5.4 2.9 1.1-6.1-4.5-4.2 6.1-.8Z"/></svg></button></div>
    <div class="actions"><span class="split"><button data-a="share" class="primary" title="${TH("Copy it to paste in Discord (Ctrl+V)")}"><svg class="ico" viewBox="0 0 24 24"><rect x="8" y="8" width="12" height="13" rx="2.5"/><path d="M16 8V5.5A2.5 2.5 0 0 0 13.5 3h-7A2.5 2.5 0 0 0 4 5.5v9A2.5 2.5 0 0 0 6.5 17H8"/></svg>${TH("Copy")}</button>${isImg ? "" : `<button data-a="share-more" class="primary" title="${TH("Copy in another size (for Discord)")}" aria-label="${TH("Other sizes")}"><svg class="ico" viewBox="0 0 24 24"><path d="m6 9 6 6 6-6"/></svg></button>`}</span>
      <button data-a="reveal" class="iconbtn" title="${TH("Show in folder")}" aria-label="${TH("Show in folder")}"><svg class="ico" viewBox="0 0 24 24"><path d="M3 7.5A2.5 2.5 0 0 1 5.5 5h3.6l2.2 2.2h7.2A2.5 2.5 0 0 1 21 9.7v7.8a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 17.5Z"/></svg></button><span class="spacer"></span>
      <button data-a="delete" class="danger iconbtn trash" aria-label="${TH("Delete")}">${TRASH}</button></div>`;
  if (isImg) {
    el.querySelector("img").src = convertFileSrc(c.path);
  } else {
    const thumb = el.querySelector(".thumb"), key = cardKey(c), memo = thumbMemo.get(c.path);
    thumb.dataset.src = convertFileSrc(c.path);
    thumb.dataset.path = c.path; thumb.dataset.key = key;
    if (memo?.key === key) showThumb(thumb, memo);   // made before: no wait, no new request
    else lazy.observe(thumb);
    thumb.addEventListener("mouseenter", () => startHover(thumb));
    thumb.addEventListener("mouseleave", stopHover);
  }
  const nameEl = el.querySelector(".name");
  const shown = shortName(c.name);
  nameEl.textContent = shown;
  nameEl.title = `${c.name}\n${T("Double-click to rename")}`;
  if (c.folder) { const ic = iconImg(folderIcon(c.folder), "clip-icon"); ic.title = c.folder; nameEl.before(ic); }
  nameEl.ondblclick = () => {
    const inp = document.createElement("input");
    inp.className = "rename"; inp.value = shown;
    nameEl.replaceWith(inp); inp.focus(); inp.select();
    let done = false;
    const finish = async (save) => {
      if (done) return; done = true;
      if (save && inp.value.trim() && inp.value.trim() !== shown) {
        try { await invoke("rename_clip", { path: c.path, name: inp.value.trim() }); say(T("Renamed.")); }
        catch (err) { say(err); }
      }
      inp.replaceWith(nameEl); // the card may be reused when nothing changed
      loadClips();
    };
    inp.onkeydown = (e) => { if (e.key === "Enter") finish(true); if (e.key === "Escape") finish(false); e.stopPropagation(); };
    inp.onblur = () => finish(true);
  };
  const star = el.querySelector(".star");
  const showStar = (on) => {
    star.classList.toggle("on", on);
    star.setAttribute("aria-pressed", String(on));
    star.title = on ? T("Starred: never deleted by the storage limit. Click to remove the star.")
      : T("Star it: the storage limit never deletes it");
  };
  showStar(!!c.favorite);
  star.onclick = () => {
    const on = !c.favorite;
    showStar(on);
    if (on) { star.classList.remove("pop"); void star.offsetWidth; star.classList.add("pop"); }
    invoke("set_favorite", { path: c.path, on })
      // The card is redrawn by loadClips: let the pop finish first.
      .then(async () => { c.favorite = on; say(on ? T("Starred: the storage limit never deletes it.") : T("Star removed.")); await afterAnim(400); loadClips(); },
        (err) => { showStar(!on); say(err); }); // not stored: don't show it as starred
  };
  const when = (t) => fmtWhen(t);
  const sub = el.querySelector(".sub");
  sub.textContent = (c.edited ? TF("Edited {when}", { when: when(c.modified) }) : when(c.modified))
    + ` · ${fmtSize(c.size)}`;
  sub.title = c.edited ? TF("Recorded {when}", { when: when(c.recorded) }) + "\n" + TF("Edited {when}", { when: when(c.modified) })
    : TF("Recorded {when}", { when: when(c.modified) });
  el.dataset.path = c.path;
  const thumb = el.querySelector(".thumb");
  thumb.onclick = () => {
    stopHover();
    if (selecting) {
      const i = selected.indexOf(c.path);
      if (i >= 0) selected.splice(i, 1); else selected.push(c.path);
      return syncSelection();
    }
    isImg ? openViewer(c) : openEditor(c);
  };
  // Reachable with Tab, opened with Enter or Space, like a button.
  thumb.tabIndex = 0;
  thumb.setAttribute("role", "button");
  thumb.setAttribute("aria-label", `${isImg ? T("View") : T("Play and edit")}: ${c.name}`);
  thumb.onkeydown = (e) => {
    if (e.target === thumb && (e.key === "Enter" || e.key === " ")) { e.preventDefault(); thumb.click(); }
  };
  const copyBtn = el.querySelector('[data-a="share"]');
  copyBtn.onclick = (e) => { e.stopPropagation(); closeShare(); shareClip(copyBtn, c, isImg ? null : shareDefault()); };
  const more = el.querySelector('[data-a="share-more"]');
  if (more) more.onclick = (e) => { e.stopPropagation(); openShare(more, copyBtn, c); };
  el.querySelector('[data-a="reveal"]').onclick = () => invoke("reveal_clip", { path: c.path }).catch(say);
  const del = el.querySelector('[data-a="delete"]');
  del.title = T("Move to the recycle bin (Shift+click: no question)");
  del.onclick = async (e) => {
    if (!e.shiftKey && !armTrash(del)) return;   // first click arms, second deletes
    disarmTrash(del);
    releaseMedia(c.path);
    try {
      await invoke("delete_clip", { path: c.path });
      say(T("Moved to the recycle bin."));
      el.classList.add("removing");
      await afterAnim(240);
      loadClips();
    } catch (err) { say(err); }
  };
  return el;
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
  if (matchMedia("(prefers-reduced-motion: reduce)").matches) return m.remove();
  m.animate([{ opacity: 1, transform: "none" }, { opacity: 0, transform: "scale(.97)" }], { duration: 120, easing: "ease-in" })
    .onfinish = () => m.remove();
}
document.addEventListener("click", (e) => { if (!e.target.closest(".share-menu")) closeShare(); });
window.addEventListener("keydown", (e) => { if (e.key === "Escape") closeShare(); });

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
  menu.className = "share-menu";
  menu.dataset.path = c.path;
  const head = document.createElement("div");
  head.className = "share-head";
  head.textContent = T("Copy for…");
  menu.append(head, ...SHARE.map((o) => {
    const b = document.createElement("button");
    const fits = o.mb === null || c.size <= o.mb * 1e6 * 0.97;
    b.className = "share-opt" + (o.mb === def ? " on" : "");
    b.innerHTML = `<span><b></b><small></small></span>`;
    b.querySelector("b").textContent = T(o.label);
    if (o.mb === def) b.title = T("Default (Settings → General)");
    b.querySelector("small").textContent = T(o.sub) + (o.mb && !fits ? " · " + T("made smaller") : "");
    b.onclick = (e) => { e.stopPropagation(); closeShare(); shareClip(btn, c, o.mb); };
    b.dataset.mb = String(o.mb);
    return b;
  }));
  // Sizes made before: copied again right away, no waiting.
  invoke("shared_sizes", { path: c.path }).then((ready) => {
    for (const mb of ready) {
      const small = menu.querySelector(`[data-mb="${mb}"] small`);
      if (!small || small.querySelector(".ready")) continue;
      const tag = document.createElement("em");
      tag.className = "ready"; tag.textContent = T("Ready"); tag.title = T("Made before: copied right away");
      small.append(tag);
      small.firstChild.textContent = small.firstChild.textContent.replace(" · " + T("made smaller"), "");
    }
  }).catch(() => {});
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
  const needsFit = mb !== null && c.size > mb * 1e6 * 0.97;
  btn.textContent = needsFit ? T("Preparing…") : T("Copying…");
  if (needsFit) say(T("Getting it ready for Discord… you can keep using Clipper."));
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

let folderFilter = "";   // source: "", GROUP_GAMES, GROUP_APPS, "Desktop" or one game/app
let kindFilter = "";     // "", "recording", "clip", "screenshot"
let starOnly = false;
// Line icons for the library chips and the summary (currentColor, so they
// follow the chip's text colour).
const SVG_ICONS = {
  rec: '<rect x="3" y="6.5" width="12" height="11" rx="2.5"/><path d="M15 10.5 21 7.5v9l-6-3"/>',
  clip: '<circle cx="6.5" cy="6.5" r="2.5"/><circle cx="6.5" cy="17.5" r="2.5"/><path d="M8.6 8 20 18.5M8.6 16 20 5.5"/>',
  shot: '<rect x="3.5" y="4.5" width="17" height="15" rx="2.5"/><circle cx="9" cy="10" r="1.6"/><path d="m20.5 15.5-5-4.5-8 8.5"/>',
  game: '<path d="M7.5 7.5h9a4.5 4.5 0 0 1 4.4 5.4l-.8 3.9a2.3 2.3 0 0 1-3.9 1.1l-2-2.4h-4.4l-2 2.4a2.3 2.3 0 0 1-3.9-1.1l-.8-3.9a4.5 4.5 0 0 1 4.4-5.4Z"/><path d="M8 10.5v3M6.5 12h3"/><path d="M15.5 11.5h.01M17 13h.01"/>',
  app: '<rect x="3.5" y="4.5" width="17" height="15" rx="2.5"/><path d="M3.5 9h17"/><path d="M6.5 6.8h.01M8.8 6.8h.01"/>',
  desk: '<rect x="3" y="4.5" width="18" height="12" rx="2"/><path d="M9 20h6M12 16.5V20"/>',
  star: '<path d="m12 4 2.4 5 5.4.6-4 3.7 1.1 5.4L12 16l-4.9 2.7 1.1-5.4-4-3.7 5.4-.6Z"/>',
};
function svgIcon(name) {
  const t = document.createElement("template");
  t.innerHTML = `<svg class="ico" viewBox="0 0 24 24" aria-hidden="true">${SVG_ICONS[name]}</svg>`;
  return t.content.firstChild;
}
// Where a clip came from. Recordings sit together in "Recordings" and are
// named "<game|app|Desktop> recording <date>"; screenshots of the desktop sit
// in "Screenshots"; everything else is in its game's or app's folder.
function sourceOf(c, gameFolders, apps) {
  if (c.folder === "Desktop" || c.folder === "Screenshots") return { group: "desktop", name: "Desktop" };
  if (c.folder === "Recordings") {
    const m = c.name.match(/^(.*?) recording\b/i);
    const who = folderName(m ? m[1] : shortName(c.name));
    if (who === "Desktop" || who === "Screen") return { group: "desktop", name: "Desktop" };
    return { group: apps.includes(who) || appFolders.has(who) ? "apps" : "games", name: who };
  }
  if (apps.includes(c.folder)) return { group: "apps", name: c.folder };
  if (gameFolders.includes(c.folder)) return { group: "games", name: c.folder };
  return { group: "", name: c.folder };
}
// The folder "Open folder" opens for the current filters.
function openFolderTarget() {
  if (folderFilter && folderFilter[0] !== "\u0000" && folderFilter !== "Desktop" && kindFilter !== "recording") return folderFilter;
  if (kindFilter === "recording") return "Recordings";
  if (folderFilter === "Desktop") return kindFilter === "screenshot" ? "Screenshots" : "Desktop";
  return null;
}
const GROUP_GAMES = "\u0000games", GROUP_APPS = "\u0000apps";   // filter values for "all games" / "all apps"
// Folders of the apps the user added (their names as Clipper writes folder names).
let appFolders = new Set();
const folderName = (n) => n.replace(/[™®©]/g, "").replace(/[<>:"/\\|?*\u0000-\u001f]/g, " ").split(/\s+/).filter(Boolean).join(" ");
// Cards are reused while their clip is unchanged: rebuilding every card (and
// its <video> thumbnail) on each star, rename or saved clip was slow with many clips.
const cardCache = new Map();
// Shown name of a clip: the file name without the date and time Clipper puts in
// it ("Cyberpunk 2077 2026-12-14 19-15-15" → "Cyberpunk 2077"); the date is on
// the line below. The file keeps its full name.
function shortName(name) {
  const s = name.replace(/ ?\d{4}-\d{2}-\d{2} \d{2}-\d{2}-\d{2}/, "").replace(/\s+/g, " ").trim();
  return s || name;
}
const cardKey = (c) => [c.path, c.name, c.modified, c.recorded, c.edited, c.size, !!c.favorite, c.folder].join("\u0001");
// One load at a time; calls during a load ask for one more run afterwards, so
// an older answer can never be drawn over a newer one.
// A filter change only redraws from the last list (refilter): it doesn't scan the disk again,
// and clicking filters quickly coalesces into one redraw per frame.
let clipsLoading = null, clipsAgain = false, lastAll = null, refilterFrame = 0;
function loadClips(cached = false) {
  if (clipsLoading) { clipsAgain = clipsAgain === "fresh" || !cached ? "fresh" : "cached"; return clipsLoading; }
  clipsLoading = loadClipsNow(cached && lastAll).catch((e) => say(e)).finally(() => {
    clipsLoading = null;
    const again = clipsAgain; clipsAgain = false;
    if (again) loadClips(again === "cached");
  });
  return clipsLoading;
}
function refilter() {
  if (refilterFrame) return;
  refilterFrame = requestAnimationFrame(() => { refilterFrame = 0; loadClips(true); });
}
function closeGamesMenu() {
  const m = document.querySelector(".games-menu");
  if (!m) return false;
  m.owner.classList.remove("open");
  m.owner.setAttribute("aria-expanded", "false");
  m.remove();
  return true;
}
// The games list opens under the chip as its own card (like Copy's menu). The
// chip itself stays exactly where and how it is: nothing next to it moves or is covered.
function openGamesMenu(btn, games, kind = "games", countOf = null) {
  const group = kind === "apps" ? GROUP_APPS : GROUP_GAMES;
  if (closeGamesMenu()) return;   // a second click closes it
  const menu = document.createElement("div");
  menu.className = "games-menu";
  menu.setAttribute("role", "listbox");
  menu.owner = btn;
  for (const f of [group, ...games]) {
    const item = document.createElement("button");
    item.setAttribute("role", "option");
    item.classList.toggle("on", f === folderFilter);
    item.append(iconImg(f !== group ? folderIcon(f) : kind === "apps" ? "icons/app.svg" : "icons/game.svg", "chip-icon"),
      f !== group ? f : kind === "apps" ? T("All apps") : T("All games"));
    if (countOf) { const n = document.createElement("span"); n.className = "count"; n.textContent = countOf(f); item.append(n); item.classList.toggle("empty", !countOf(f)); }
    item.onclick = () => { closeGamesMenu(); folderFilter = f; refilter(); };
    menu.append(item);
    // A line between "All games" (or "All apps") and the list of games.
    if (f === group && games.length) { const hr = document.createElement("div"); hr.className = "menu-div"; hr.setAttribute("aria-hidden", "true"); menu.append(hr); }
  }
  document.body.append(menu);
  const r = btn.getBoundingClientRect(), m = menu.getBoundingClientRect();
  menu.style.left = `${Math.max(4, Math.min(r.left, innerWidth - m.width - 4))}px`;
  menu.style.top = `${r.bottom + 4}px`;
  menu.style.maxHeight = `${Math.max(120, innerHeight - r.bottom - 16)}px`;
  btn.classList.add("open");
  btn.setAttribute("aria-expanded", "true");
  menu.querySelector(".on")?.scrollIntoView({ block: "nearest" });
}
document.addEventListener("click", (e) => { if (!e.target.closest?.(".games-menu")) closeGamesMenu(); });
document.addEventListener("keydown", (e) => { if (e.key === "Escape") closeGamesMenu(); });
window.addEventListener("resize", closeGamesMenu);
$("clips")?.addEventListener("scroll", closeGamesMenu);
let shownClips = [];   // the clips under the current filter (the editor's ◀ ▶ walks these)
async function loadClipsNow(cached = false) {
  const all = cached ? lastAll : await invoke("list_clips");
  lastAll = all;
  clipTime.clear();
  for (const c of all) clipTime.set(c.path, c.recorded ?? c.modified);
  const folders = [...new Set(all.map((c) => c.folder).filter(Boolean))].sort((a, b) => a.localeCompare(b));
  const anyStar = all.some((c) => c.favorite);
  // Games and the apps the user added (Settings → Games & apps) apart.
  const isApp = (f) => appFolders.has(f);
  const gameFolders = folders.filter((f) => !FOLDER_ICONS[f] && !isApp(f));
  const apps = folders.filter(isApp);
  // Three filters, combined: what it is (kind), where it came from (source)
  // and starred. Each chip counts what it would show with the other filters.
  const KIND = { recording: (c) => c.kind !== "image" && c.folder === "Recordings", screenshot: (c) => c.kind === "image",
    clip: (c) => c.kind !== "image" && c.folder !== "Recordings" };
  const src = new Map(all.map((c) => [c.path, sourceOf(c, gameFolders, apps)]));
  const games = [...new Set(all.map((c) => src.get(c.path)).filter((x) => x.group === "games").map((x) => x.name))].sort((a, b) => a.localeCompare(b));
  const appNames = [...new Set(all.map((c) => src.get(c.path)).filter((x) => x.group === "apps").map((x) => x.name))].sort((a, b) => a.localeCompare(b));
  if (!(folderFilter === "" || folderFilter === GROUP_GAMES || folderFilter === GROUP_APPS
    || folderFilter === "Desktop" || games.includes(folderFilter) || appNames.includes(folderFilter))) folderFilter = "";
  if (starOnly && !anyStar) starOnly = false;
  const kindOk = (c, k = kindFilter) => !k || KIND[k](c);
  const srcOk = (c, f = folderFilter) => {
    const x = src.get(c.path);
    return !f || (f === GROUP_GAMES ? x.group === "games" : f === GROUP_APPS ? x.group === "apps"
      : f === "Desktop" ? x.group === "desktop" : x.name === f && x.group !== "desktop");
  };
  const starOk = (c, on = starOnly) => !on || c.favorite;
  const count = (k, f, st) => all.filter((c) => kindOk(c, k) && srcOk(c, f) && starOk(c, st)).length;
  const chip = (label, icon, n, active, onclick, cls = "") => {
    const b = document.createElement("button");
    if (cls) b.className = cls;
    if (icon) {
      // While selecting, chips with an icon show only it (and the count): the selection tools need the room.
      const l = document.createElement("span"); l.className = "lbl"; l.textContent = label;
      b.append(svgIcon(icon), l);
      b.setAttribute("aria-label", label); b.title = label;
    } else b.append(label);
    const i = document.createElement("span"); i.className = "count"; i.textContent = n; b.append(i);
    b.classList.toggle("zero", !n && !active);
    b.classList.toggle("active", active);
    b.onclick = onclick;
    return b;
  };
  // A chip stays as long as the library has such items (its count may drop to 0 under the other
  // filters): chips that came and went with every click made the whole row jump around.
  const kindChip = (k, label, icon) => {
    if (!count(k, "", false) && kindFilter !== k) return [];
    return [chip(label, icon, count(k, folderFilter, starOnly), kindFilter === k, () => { kindFilter = kindFilter === k ? "" : k; refilter(); })];
  };
  // Games (and apps, when more than one) toggle like every chip; their arrow opens a menu to pick
  // one game or app. One game or app is a plain chip.
  const srcChip = (kind, list, all_, label, icon) => {
    const n = count(kindFilter, all_, starOnly);
    const on = folderFilter === all_ || list.includes(folderFilter);
    if (!list.length && !on) return [];
    const one = list.includes(folderFilter) ? folderFilter : null;
    const toggle = () => { closeGamesMenu(); folderFilter = on ? "" : all_; refilter(); };
    if (list.length < 2) return [chip(label, icon, n, on, toggle)];
    const b = chip(one || label, one ? null : icon, one ? count(kindFilter, one, starOnly) : n, on, (e) => {
      if (!e.target.closest(".chip-caret")) return toggle();
      e.stopPropagation();
      openGamesMenu(b, list, kind, (f) => count(kindFilter, f, starOnly));
    }, "chip-menu");
    // The name in its own span (shortened with "…" when long); fitChips gives the chip one width.
    const nameNode = one ? b.firstChild : b.querySelector(".lbl");
    const nameSpan = document.createElement("span"); nameSpan.className = "chip-name" + (one ? "" : " lbl");
    nameSpan.textContent = one || label;
    nameNode.replaceWith(nameSpan);
    b.dataset.kind = kind;
    if (one) b.prepend(iconImg(folderIcon(one), "chip-icon"));
    b.title = kind === "apps" ? T("Show apps (the arrow picks one app)") : T("Show games (the arrow picks one game)");
    b.setAttribute("aria-haspopup", "listbox");
    b.insertAdjacentHTML("beforeend", `<span class="chip-caret" title="${kind === "apps" ? TH("Pick one app") : TH("Pick one game")}">${CARET_SVG}</span>`);
    return [b];
  };
  const divider = () => { const d = document.createElement("i"); d.className = "chip-div"; return d; };
  const kinds = [...kindChip("recording", T("Recordings"), "rec"), ...kindChip("clip", T("Clips"), "clip"), ...kindChip("screenshot", T("Screenshots"), "shot")];
  const sources = [...srcChip("games", games, GROUP_GAMES, T("Games"), "game"), ...srcChip("apps", appNames, GROUP_APPS, T("Apps"), "app")];
  const dn = count(kindFilter, "Desktop", starOnly);
  if (count("", "Desktop", false) || folderFilter === "Desktop") sources.push(chip(T("Desktop"), "desk", dn, folderFilter === "Desktop", () => { folderFilter = folderFilter === "Desktop" ? "" : "Desktop"; refilter(); }));
  const sn = count(kindFilter, folderFilter, true);
  const stars = anyStar || starOnly ? [chip(T("Starred"), "star", sn, starOnly, () => { starOnly = !starOnly; refilter(); })] : [];
  const els = [chip(T("All"), null, all.length, !kindFilter && !folderFilter && !starOnly, () => { kindFilter = ""; folderFilter = ""; starOnly = false; refilter(); }),
    ...kinds, ...(sources.length ? [divider(), ...sources] : []), ...(stars.length ? [divider(), ...stars] : [])];
  // Counts keep one width (as wide as the library's total), so a chip doesn't resize when its number changes.
  $("folders").style.setProperty("--count-digits", String(all.length).length);
  keepMenuChipWidths();
  $("folders").replaceChildren(...els);
  $("folders").classList.toggle("hidden", !all.length);
  fitChips();
  const inFolder = all.filter((c) => kindOk(c) && srcOk(c) && starOk(c));
  const clips = renderDateFilter(all, inFolder);
  shownClips = clips;
  const fresh = new Map();
  const cards = clips.map((c) => {
    const k = cardKey(c);
    const el = cardCache.get(k) || clipCard(c);
    fresh.set(k, el);
    return el;
  });
  // Cards of clips hidden by the filter are kept too: switching back reuses them (picture loaded).
  const inLibrary = new Set(all.map(cardKey));
  for (const k of [...cardCache.keys()]) if (!inLibrary.has(k)) cardCache.delete(k);
  for (const [k, el] of fresh) cardCache.set(k, el);
  // Only insert, move or drop what changed: a card that is taken out and put back loses its
  // preview frame (it reloads), so cards that stay where they are are left alone.
  const box = $("clips");
  cards.forEach((c, i) => { if (box.children[i] !== c) box.insertBefore(c, box.children[i] || null); });
  while (box.children.length > cards.length) box.lastElementChild.remove();
  if (hoverThumb && !hoverThumb.isConnected) stopHover();   // its card was filtered away
  for (const v of box.querySelectorAll("video")) if (v.parked) { v.parked = false; videoQueue.push(v); }
  nextVideo();
  selected = selected.filter((p) => all.some((c) => c.path === p));
  syncSelection();
  const bytes = clips.reduce((n, c) => n + c.size, 0);
  // "12 items · 878 MB", below it each kind on its own with its icon.
  const nRec = clips.filter(KIND.recording).length, nClip = clips.filter(KIND.clip).length, nShot = clips.filter(KIND.screenshot).length;
  const kinds2 = [["rec", TP(nRec, "{n} recording", "{n} recordings"), nRec], ["clip", TP(nClip, "{n} clip", "{n} clips"), nClip],
    ["shot", TP(nShot, "{n} screenshot", "{n} screenshots"), nShot]].filter(([, , n]) => n);
  // Folder names on disk stay English.
  $("open-folder").title = openFolderTarget() ? TF("Open the {folder} folder", { folder: openFolderTarget() }) : T("Open the clips folder");
  const total = $("clip-count");
  if (!clips.length) {
    total.replaceChildren(all.length ? T("Nothing here with these filters")
      : TF("No clips yet: start a game and press {key}", { key: keyName(settings?.hotkey_label) || T("Save clip") }));
    $("clip-kinds").replaceChildren();
  } else {
    total.textContent = `${TP(clips.length, "{n} item", "{n} items")} · ${fmtSize(bytes)}`;
    $("clip-kinds").replaceChildren(...kinds2.map(([icon, w]) => {
      const sp = document.createElement("span"); sp.append(svgIcon(icon), w); return sp;
    }));
  }
}

// Switching to the next/previous clip or screenshot: the picture slides in a little from that side.
function slideIn(el, dir) {
  if (!dir || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  el.animate([{ opacity: 0.2, transform: `translateX(${dir * 28}px)` }, { opacity: 1, transform: "none" }],
    { duration: 220, easing: "cubic-bezier(.2,.8,.2,1)" });
}

// ---------- screenshot viewer ----------
// A screenshot opens big over the app; ← → go through the screenshots shown.
let viewing = null;
function viewList() { return shownClips.filter((c) => c.kind === "image"); }
function openViewer(c) {
  viewing = c;
  $("viewer-img").src = convertFileSrc(c.path);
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
}
function stepViewer(d) {
  const list = viewList(), i = list.findIndex((x) => x.path === viewing?.path);
  const next = list[i + d];
  if (next) { openViewer(next); slideIn($("viewer-img"), d); }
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

// ---------- date filter ----------
// Only there when it helps: clips from more than one month, or a lot of them.
// Picks today, the last 7 days, a month or a year (local time, recording date).
let dateFilter = "";   // "", "today", "week", "m:2026-12", "y:2026"
const clipDate = (c) => new Date((c.recorded ?? c.modified) * 1000);
const monthKey = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}`;
const monthName = (key) => { const [y, m] = key.split("-"); return new Date(+y, +m - 1, 1).toLocaleString(LOC(), { month: "long", year: "numeric" }); };
// Start of today / this week (Monday) / this month / this year, local time.
function periodStart(f) {
  const n = new Date(), d = new Date(n.getFullYear(), n.getMonth(), n.getDate());
  if (f === "week") d.setDate(d.getDate() - ((d.getDay() + 6) % 7));
  if (f === "month") d.setDate(1);
  if (f === "year") d.setMonth(0, 1);
  return d;
}
const PERIODS = [["today", K("Today")], ["week", K("This week")], ["month", K("This month")], ["year", K("This year")]];
// "r:2026-12-01:2026-12-19" = picked dates, both days included.
const dayStart = (s) => { const [y, m, d] = s.split("-").map(Number); return new Date(y, m - 1, d); };
const fmtDay = (s) => dayStart(s).toLocaleDateString(LOC(), { day: "numeric", month: "short", year: dayStart(s).getFullYear() === new Date().getFullYear() ? undefined : "numeric" });
function dateMatch(c, f) {
  if (!f) return true;
  const d = clipDate(c);
  if (PERIODS.some(([k]) => k === f)) return d >= periodStart(f);
  if (f.startsWith("r:")) {
    const [, a, b] = f.split(":"), end = dayStart(b); end.setDate(end.getDate() + 1);
    return d >= dayStart(a) && d < end;
  }
  if (f.startsWith("m:")) return monthKey(d) === f.slice(2);
  if (f.startsWith("y:")) return String(d.getFullYear()) === f.slice(2);
  return true;
}
function dateLabel(f) {
  if (!f) return T("All dates");
  const p = PERIODS.find(([k]) => k === f);
  if (p) return T(p[1]);
  if (f.startsWith("r:")) { const [, a, b] = f.split(":"); return a === b ? fmtDay(a) : `${fmtDay(a)} – ${fmtDay(b)}`; }
  return f.startsWith("m:") ? monthName(f.slice(2)) : f.slice(2);
}
function renderDateFilter(all, list) {
  const btn = $("date-filter");
  // Always there once the library has clips; a period that has nothing just shows 0
  // (like the other filters) instead of switching itself off.
  btn.classList.toggle("hidden", !all.length);
  if (!all.length) dateFilter = "";
  const shown = list.filter((c) => dateMatch(c, dateFilter));
  btn.classList.toggle("active", !!dateFilter);
  btn.replaceChildren();
  btn.insertAdjacentHTML("afterbegin", '<svg class="ico" viewBox="0 0 24 24"><rect x="3.5" y="5" width="17" height="15" rx="2"/><path d="M3.5 10h17M8 3v4M16 3v4"/></svg>');
  btn.append(dateLabel(dateFilter));
  btn.insertAdjacentHTML("beforeend", CARET_SVG);
  btn.onclick = (e) => { e.stopPropagation(); openDateMenu(btn, list); };
  return shown;
}
function openDateMenu(btn, list) {
  if (closeGamesMenu()) return;   // same kind of list; a second click closes it
  const count = (f) => list.filter((c) => dateMatch(c, f)).length;
  const rows = [["", T("All dates"), list.length]];
  for (const [f, label] of PERIODS) rows.push([f, T(label), count(f), count(f) ? "" : "empty"]);
  rows.push(["pick", T("Pick dates…"), null, "pick"]);
  rows.push(["-"]);
  const byYear = new Map();
  for (const c of list) {
    const d = clipDate(c), y = String(d.getFullYear());
    if (!byYear.has(y)) byYear.set(y, new Map());
    const m = byYear.get(y), k = monthKey(d);
    m.set(k, (m.get(k) || 0) + 1);
  }
  const years = [...byYear.keys()].sort().reverse();
  for (const y of years) {
    if (years.length > 1) rows.push(["y:" + y, y, count("y:" + y), "year"]);
    for (const [k, n] of [...byYear.get(y)].sort().reverse()) rows.push(["m:" + k, monthName(k), n, years.length > 1 ? "sub" : ""]);
  }
  const menu = document.createElement("div");
  menu.className = "games-menu date-menu";
  menu.setAttribute("role", "listbox");
  menu.owner = btn;
  for (const [f, label, n, kind] of rows) {
    if (f === "-") { const hr = document.createElement("div"); hr.className = "menu-div"; hr.setAttribute("aria-hidden", "true"); menu.append(hr); continue; }
    const item = document.createElement("button");
    item.setAttribute("role", "option");
    if (kind) item.classList.add(kind);
    item.classList.toggle("on", f === dateFilter || (f === "pick" && dateFilter.startsWith("r:")));
    const name = document.createElement("span"); name.textContent = label;
    item.append(name);
    if (n !== null) { const num = document.createElement("small"); num.textContent = n; item.append(num); }
    item.onclick = f === "pick" ? (e) => { e.stopPropagation(); showDatePicker(menu, item, list); }
      : () => { closeGamesMenu(); dateFilter = f; refilter(); };
    menu.append(item);
  }
  document.body.append(menu);
  const r = btn.getBoundingClientRect(), m = menu.getBoundingClientRect();
  menu.style.left = `${Math.max(4, Math.min(r.right - m.width, innerWidth - m.width - 4))}px`;   // right-aligned under it
  menu.style.top = `${r.bottom + 4}px`;
  menu.style.maxHeight = `${Math.max(120, innerHeight - r.bottom - 16)}px`;
  btn.classList.add("open");
  btn.setAttribute("aria-expanded", "true");
  menu.querySelector(".on")?.scrollIntoView({ block: "nearest" });
}

// "Pick dates…": a month calendar right under the item, in the same menu. Click the first
// day, then the last (the days in between light up while you point); the second click shows
// them. Days with clips have a dot; future days can't be picked. Six rows always, so the
// menu keeps its size from month to month.
function showDatePicker(menu, item, list) {
  const open = menu.querySelector(".date-pick");
  if (open) return open.remove();   // a second click on "Pick dates…" folds it away
  const iso = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  const today = iso(new Date());
  const perDay = new Map();
  for (const c of list) { const k = iso(clipDate(c)); perDay.set(k, (perDay.get(k) || 0) + 1); }
  let [, start, end] = dateFilter.startsWith("r:") ? dateFilter.split(":") : [];
  let picking = false, hover = null;
  const first = start ? new Date(start + "T00:00") : new Date();
  let view = new Date(first.getFullYear(), first.getMonth(), 1);
  const box = document.createElement("div");
  box.className = "date-pick";
  box.innerHTML = `<div class="dp-head"><button class="dp-nav" aria-label="${TH("Previous month")}">‹</button><b></b><button class="dp-nav" aria-label="${TH("Next month")}">›</button></div>
    <div class="dp-week">${[T("Mo"), T("Tu"), T("We"), T("Th"), T("Fr"), T("Sa"), T("Su")].map((d) => `<span>${d}</span>`).join("")}</div>
    <div class="dp-grid"></div><div class="dp-hint"></div>`;
  const [prev, next] = box.querySelectorAll(".dp-nav");
  const grid = box.querySelector(".dp-grid");
  const paint = () => {
    // The range shown: while picking, from the first day to the day pointed at.
    let a = start, b = picking ? (hover || start) : end;
    if (a && b && a > b) [a, b] = [b, a];
    for (const d of grid.querySelectorAll("button[data-day]")) {
      const k = d.dataset.day;
      d.classList.toggle("in", !!a && k >= a && k <= b);
      d.classList.toggle("from", k === a);
      d.classList.toggle("to", k === b);
    }
    box.querySelector(".dp-hint").textContent = picking ? TF("From {day}: now click the last day", { day: fmtDay(start) })
      : start ? (start === end ? fmtDay(start) : `${fmtDay(start)} – ${fmtDay(end)}`) + " · " + T("click a day to pick again")
      : T("Click the first day, then the last");
  };
  const render = () => {
    box.querySelector(".dp-head b").textContent = view.toLocaleDateString(LOC(), { month: "long", year: "numeric" });
    next.disabled = iso(new Date(view.getFullYear(), view.getMonth() + 1, 1)) > today;
    const cells = [];
    const lead = (view.getDay() + 6) % 7, days = new Date(view.getFullYear(), view.getMonth() + 1, 0).getDate();
    for (let i = 0; i < 42; i++) {
      const n = i - lead + 1;
      if (n < 1 || n > days) { const s = document.createElement("span"); cells.push(s); continue; }
      const k = iso(new Date(view.getFullYear(), view.getMonth(), n));
      const d = document.createElement("button");
      d.dataset.day = k;
      d.textContent = n;
      d.disabled = k > today;
      if (k === today) d.classList.add("today");
      const c = perDay.get(k);
      if (c) { d.classList.add("has"); d.title = TP(c, "{n} item", "{n} items"); }
      d.onmouseenter = () => { if (picking) { hover = k; paint(); } };
      d.onclick = (e) => {
        e.stopPropagation();
        if (!picking) { start = end = k; picking = true; hover = k; return paint(); }
        let [a, b] = start <= k ? [start, k] : [k, start];
        closeGamesMenu(); dateFilter = `r:${a}:${b}`; refilter();
      };
      cells.push(d);
    }
    grid.replaceChildren(...cells);
    paint();
  };
  const step = (by) => (e) => { e.stopPropagation(); view = new Date(view.getFullYear(), view.getMonth() + by, 1); render(); };
  prev.onclick = step(-1);
  next.onclick = step(1);
  grid.onmouseleave = () => { if (picking) { hover = null; paint(); } };
  item.after(box);
  render();
  // The menu keeps its place; it may need more room now.
  menu.style.maxHeight = `${Math.max(menu.offsetHeight, parseFloat(menu.style.maxHeight) || 0)}px`;
  box.scrollIntoView({ block: "nearest" });
  if (!matchMedia("(prefers-reduced-motion: reduce)").matches) {
    box.animate([{ opacity: 0, transform: "translateY(-4px)" }, { opacity: 1, transform: "none" }], { duration: 160, easing: "ease-out" });
  }
}

// ---------- settings: recording ----------
const MODIFIERS = ["ShiftLeft", "ShiftRight", "ControlLeft", "ControlRight", "AltLeft", "AltRight", "MetaLeft", "MetaRight"];
let listening = false;

async function loadSettings() {
  settings = await invoke("get_settings");
  syncKeyLabels();
  reportSync();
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
  syncStartup();
  $("opt-test_builds").checked = settings.test_builds;
  $("version").textContent = settings.version;
  applyTheme(settings.theme);
  I18N.setLang(settings.language_now);
  syncLang();
  syncQuick();
  showAudio(settings.audio);
  syncClipsDir();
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
    master: settings.master_hotkey_label, buffer: settings.buffer_hotkey_label };
  for (const b of document.querySelectorAll(".keybtn")) b.textContent = keyText(labels[b.dataset.which]);
}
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
      master: "master_hotkey_label", buffer: "buffer_hotkey_label" }[btn.dataset.which]] = label;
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
for (const name of ["sound", "toast", "autostart", "autostart_tray", "close_to_tray", "test_builds"]) {
  $("opt-" + name).onchange = (e) => setOption(name, e.target.checked)
    // Another channel: check again, so a found test build is forgotten (or one is found).
    .then(() => { if (name === "test_builds") $("check-update").click(); })
    .catch(say);
}
$("logs").onclick = () => invoke("open_log_folder").catch(say);

// ---------- report a problem ----------
function reportSync() {
  $("report-token").placeholder = settings?.report_ready ? T("Token saved (empty + Save removes it)") : T("Paste your API token");
  $("report-send").textContent = settings?.report_ready ? T("Send to Todoist") : T("Report on GitHub");
}
$("report-token-save").onclick = async () => {
  const btn = $("report-token-save");
  btn.disabled = true;
  try {
    await invoke("set_report_token", { token: $("report-token").value });
    settings.report_ready = !!$("report-token").value.trim();
    $("report-token").value = "";
    reportSync();
    say(settings.report_ready ? T("Todoist token saved.") : T("Todoist token removed."));
  } catch (err) { say(err); }
  btn.disabled = false;
};
// Pictures for the report (paths; shown as name chips with a remove button).
let reportPics = [];
function renderReportPics() {
  const box = $("report-pics");
  box.replaceChildren(...reportPics.map((p, i) => {
    const c = document.createElement("span");
    c.className = "report-pic";
    const n = document.createElement("span");
    n.textContent = p.split(/[\\/]/).pop();
    n.title = p;
    const x = document.createElement("button");
    x.className = "iconbtn"; x.title = T("Remove"); x.setAttribute("aria-label", T("Remove picture"));
    x.innerHTML = '<svg class="ico" viewBox="0 0 24 24"><path d="M6 6l12 12M18 6 6 18"/></svg>';
    x.onclick = () => { reportPics.splice(i, 1); renderReportPics(); };
    c.append(n, x);
    return c;
  }));
  $("report-add-pics").disabled = reportPics.length >= 6;
}
$("report-add-pics").onclick = async () => {
  try {
    const picked = await invoke("pick_pictures");
    for (const p of picked) if (!reportPics.includes(p)) reportPics.push(p);
    if (reportPics.length > 6) { reportPics = reportPics.slice(0, 6); say(T("At most 6 pictures.")); }
    renderReportPics();
  } catch (err) { say(err); }
};
$("report-send").onclick = async () => {
  const text = $("report-text").value.trim();
  if (!text) return say(T("Describe the problem first."));
  const btn = $("report-send");
  btn.disabled = true;
  try {
    if (settings.report_ready) {
      $("report-status").textContent = T("Sending…");
      await invoke("report_problem", { text, pictures: reportPics });
      $("report-status").textContent = reportPics.length ? T("Sent to your Todoist Inbox, with the logs and pictures.") : T("Sent to your Todoist Inbox, with the logs.");
    } else {
      await invoke("report_github", { text, pictures: reportPics });
      $("report-status").textContent = reportPics.length
        ? T("Opened in your browser. Select everything in the \"Clipper report\" folder that opened and drag it into the report, then press Create.")
        : T("Opened in your browser. Drag the selected \"Clipper report\" file from the window that opened into the report, then press Create.");
    }
    $("report-text").value = "";
    reportPics = [];
    renderReportPics();
  } catch (err) { $("report-status").textContent = TF("Not sent: {error}", { error: err }); }
  btn.disabled = false;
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
  cardCache.clear();
  syncSelection();
  if (settings) {
    syncKeyLabels(); reportSync(); syncHdr(); syncStartup(); renderAudioApps(settings.audio); loadMonitors();
    syncClipping();   // also the dock (render) and the quick buttons
  } else render();
  renderGames();
  if (checkedAt) showUpdate(pendingUpdate, true);
  loadClips(true);
  syncLang();
});

// ---------- appearance ----------
function applyTheme(t) {
  const root = document.documentElement;
  root.classList.add("theme-switching");
  root.dataset.theme = t;
  requestAnimationFrame(() => requestAnimationFrame(() => root.classList.remove("theme-switching")));
  $("theme").value = t;
  try { localStorage.setItem("theme", t); } catch {}
  syncFrame();
}
// The window border: drawn by Windows 11 (rounded) when possible, else by the page.
async function syncFrame() {
  const accent = getComputedStyle(document.documentElement).getPropertyValue("--accent").trim();
  const native = await invoke("set_frame_color", { color: accent }).catch(() => false);
  document.documentElement.classList.toggle("native-frame", !!native);
}
matchMedia("(prefers-color-scheme: dark)").addEventListener("change", syncFrame);
try { const t = localStorage.getItem("theme"); if (t) document.documentElement.dataset.theme = t; } catch {}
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
$("theme").onchange = (e) => { applyTheme(e.target.value); invoke("set_theme", { theme: e.target.value }).catch(say); };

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
function renderGames() {
  const f = $("game-filter").value.trim().toLowerCase();
  const rows = games.filter((g) => g.name.toLowerCase().includes(f)).map((g, i) => {
    const l = document.createElement("label");
    l.className = "set";
    const cb = document.createElement("input");
    // A label clicks its first control, which for an added app is Remove: point it at the switch.
    cb.id = l.htmlFor = `game-sw-${i}`;
    cb.type = "checkbox";
    cb.className = "switch";
    cb.checked = g.enabled;
    cb.onchange = () => {
      g.enabled = cb.checked;
      invoke("set_game_enabled", { name: g.name, enabled: cb.checked }).catch(say);
    };
    l.append(iconImg(icons[g.name] || (g.custom ? "icons/app.svg" : "icons/game.svg"), "game-icon"));
    const text = document.createElement("span"); text.className = "set-text";   // a label holds no div
    const name = document.createElement("b"); name.textContent = g.name;
    text.append(name);
    l.append(text);
    if (g.store) { const tag = document.createElement("small"); tag.textContent = g.store; text.append(tag); }
    if (g.custom) {
      const rm = document.createElement("button"); rm.className = "small"; rm.textContent = T("Remove");
      rm.onclick = (ev) => { ev.preventDefault(); invoke("remove_custom_game", { name: g.name }).then(loadGames, say); };
      l.append(rm);
    }
    l.append(cb);
    l.custom = g.custom;
    return l;
  });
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
  $("add-audio-app").disabled = a.apps.length >= 2;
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

function syncAudioRows() {
  $("row-desktop").classList.toggle("hidden", $("a-game-mode").value !== "desktop");
  $("row-music").classList.toggle("hidden", $("a-game-mode").value !== "except_music");
  $("a-game-volume").disabled = $("a-game-mode").value === "off";
  $("a-discord-volume").disabled = !$("a-discord-enabled").checked;
  for (const id of ["a-mic-device", "a-mic-volume", "a-mic-noise", "a-mic-mono", "a-mic-boost"]) $(id).disabled = !$("a-mic-enabled").checked;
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
listen("error", (e) => say(e.payload));

// ---------- what's new after an update ----------
function inline(t) {
  const span = document.createElement("span");
  t.split("**").forEach((part, i) => span.append(i % 2 ? Object.assign(document.createElement("b"), { textContent: part }) : part));
  return span;
}
// Releases that come with pictures: slides above the list (files in ui/whatsnew/<version>/).
const WHATS_NEW_MEDIA = {
  "0.6.0": [
    { video: "intro.mp4", caption: "Clipper 0.6 in 15 seconds" },
    { img: "library.jpg", caption: "Clips, recordings and screenshots in one place" },
    { img: "clipping.jpg", caption: "Choose when Clipper clips (Settings → Clipping)" },
    { img: "editor.jpg", caption: "Trim, cut and share in the editor" },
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
// After an update: the versions since the last one seen. From Settings: every version.
async function showWhatsNew(all = false) {
  const entries = await invoke(all ? "changelog_all" : "whats_new").catch(() => []);
  if (!entries.length) return;
  whatsNewSlides(all ? [] : entries);
  // The entries themselves stay English (CHANGELOG.md).
  $("whatsnew-title").textContent = all ? T("Changes in Clipper") : T("What's new in Clipper");
  $("whatsnew-close").textContent = all ? T("Close") : T("Got it");
  $("whatsnew-list").replaceChildren(...entries.flatMap((e) => {
    const h = document.createElement("h3");
    h.textContent = TF("Version {version}", { version: e.version });
    const ul = document.createElement("ul");
    ul.append(...e.items.map((t) => { const li = document.createElement("li"); li.append(inline(t)); return li; }));
    return [h, ul];
  }));
  $("whatsnew").classList.remove("hidden");
  $("whatsnew").querySelector(".picker-scroll").scrollTop = 0;
}
$("show-changelog").onclick = () => showWhatsNew(true);
$("whatsnew-close").onclick = () => {
  $("whatsnew").classList.add("hidden");
  $("wn-slides").querySelectorAll("video").forEach((v) => v.pause());
};

loadSettings().then(() => invoke("get_status")).then((s) => { status = s; render(); }).then(() => showWhatsNew());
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
  const fade = (px) => `${Math.min(28, Math.max(0, px))}px`;
  el.style.setProperty("--ft", fade(el.scrollTop));
  el.style.setProperty("--fb", fade(el.scrollHeight - el.clientHeight - el.scrollTop));
}
for (const el of document.querySelectorAll(".view:not(#view-settings), .set-body, .ed-scroll, .picker-scroll")) {
  el.addEventListener("scroll", () => scrollEdges(el), { passive: true });
  new ResizeObserver(() => scrollEdges(el)).observe(el);
  new MutationObserver(() => scrollEdges(el)).observe(el, { childList: true, subtree: true });
}
loadClips();
loadIcons();
loadGames();
