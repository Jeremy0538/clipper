// Fake Tauri backend for UI previews in a normal browser (see shot.sh).
// Every invoke() answers from R; change R (or override it in the JS that
// shot.sh runs) to show other states. No real files or OBS are involved.
const ICON = "data:image/svg+xml;utf8," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" rx="2" fill="#e5533d"/></svg>');
const now = Date.now() / 1000;
const folders = ["Cyberpunk 2077", "Hogwarts Legacy", "A Way Out", "Liar's Bar", "Detroit Become Human", "Desktop", "Recordings", "Screenshots"];
const clips = folders.map((f, i) => ({
  path: `/c/${f}/${f} ${i}.${f === "Screenshots" ? "png" : "mp4"}`, name: `${f} 2026-12-13 15-07-3${i}`, folder: f,
  kind: f === "Screenshots" ? "image" : "video", size: 7100000, modified: now - i * 99, recorded: now - i * 99, edited: false, favorite: false,
}));
window.MOCK = {
  get_settings: {
    toast_off: [], clipping_enabled: true, clip_mode: "games", master_hotkey_label: "Not set", buffer_hotkey_label: "Not set",
    hotkey_label: "F8", record_hotkey_label: "F9", screenshot_hotkey_label: "F10", buffer_secs: 120, max_buffer_secs: 300,
    sound: true, toast: true, storage_limit_gb: 0, theme: "dark", quality: "balanced", screen_monitor: "primary", setup_done: true,
    audio: { mic_enabled: true, discord_enabled: true, apps: [], music_apps: [] },
  },
  get_status: { obs: "ready", buffer: false, game: null, screen: false, recording: false, clipping_enabled: true },
  list_clips: clips,
  game_icons: { "Cyberpunk 2077": ICON, "Hogwarts Legacy": ICON },
  list_games: [{ name: "Cyberpunk 2077", enabled: true, store: "Steam" }, { name: "A Way Out", enabled: true, store: "EA" }],
  list_monitors: [], list_audio_devices: [], list_apps: [], whats_new: [],
};
window.__TAURI__ = {
  core: { invoke: async (c) => window.MOCK[c] ?? null, convertFileSrc: (p) => p },
  event: { listen: async () => () => {} },
  window: { getCurrentWindow: () => new Proxy({}, { get: () => async () => {} }) },
};
// Headless Chromium resizes the page once while taking the screenshot; the UI
// closes open menus on resize. A preview has no real resizes, so ignore them.
const addListener = window.addEventListener.bind(window);
window.addEventListener = (type, ...rest) => (type === "resize" ? undefined : addListener(type, ...rest));
