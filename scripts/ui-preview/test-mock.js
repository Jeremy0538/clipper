// The backend for test.js: files with a known length, and someone who talks from 10 to 12 s.
MOCK.get_settings.language = MOCK.get_settings.language_now = "en";
window.CALLS = [];
window.__TAURI__.core.invoke = async (c, a) => { CALLS.push(c); const v = MOCK[c]; return typeof v === "function" ? v(a) : v ?? null; };
Object.assign(MOCK, {
  clip_thumb: () => ["/t.jpg"], project_list: [], project_strip: null, project_text: () => "x.png", project_cam_left: [], project_copy: () => "p-copy", project_versions: [],
  project_probe: (a) => (/cam/.test(a.path) ? { path: a.path, dur: 18, w: 640, h: 360, tracks: [] } : { path: a.path, dur: 20, w: 1920, h: 1080, tracks: ["Mix", "Game", "Discord", "Mic"] }),
  project_loud: (a) => Array.from({ length: 200 }, (_, n) => (a.index === 2 ? (n >= 100 && n < 120 ? -20 : -90) : a.index === 3 ? -90 : -20)),
});
window.onerror = (m, f, l) => { (window.ERRORS ||= []).push(`${m} (${f?.split("/").pop()}:${l})`); };
window.addEventListener("unhandledrejection", (e) => { (window.ERRORS ||= []).push("promise: " + (e.reason?.stack || e.reason)); });
localStorage.setItem("clipper-editor", 1);   // no question about the editor, except where it is tested
