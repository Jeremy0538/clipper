// What the README's pictures show (demo.sh). The stills in demo/ have no names, chat or faces in them: keep it so.
(() => {
  const A = window.DEMO_ART, pic = (n) => `${A}/${n}.jpg`, RL = "Rocket League", MC = "Minecraft", MD = "Minecraft Dungeons II", SM = "Marvel's Spider-Man 2";
  const at = Date.now() / 1000, list = [], art = {}, len = {};
  const add = (folder, n, secs, more) => { const image = more?.kind === "image", path = `/c/${folder}/${list.length}.${image ? "png" : "mp4"}`; art[path] = pic(n); len[path] = secs;
    list.push({ path, name: folder, folder, kind: "video", size: secs * 4.1e6 + 2e6, duration: secs, modified: at - list.length * 2700, recorded: at - list.length * 2700, edited: false, favorite: false, ...more }); };
  add(RL, "rocket2", 42, { favorite: true }); add(SM, "spider2", 65); add(MD, "dungeons2", 30); add(MC, "mine3", 120);
  add(SM, "spider1", 28, { favorite: true }); add(RL, "rocket3", 54); add(MC, "mine1", 0, { kind: "image", size: 2.1e6 }); add(MD, "dungeons3", 36);
  const icons = Object.fromEntries([[RL, "rl"], [MC, "mc"], [MD, "md"], [SM, "sm"]].map(([g, n]) => [g, `${A}/logo-${n}.png`]));
  const S = MOCK.get_settings; Object.assign(S, { hotkey: "F8", clips_dir: "/c", audio: { ...S.audio, mic_boost_db: 0, game_mode: "game", game_volume: 1, discord_volume: 1, mic_volume: 1 } });
  Object.assign(MOCK, { list_clips: list, game_icons: icons, list_games: [[RL, "Epic"], [MC, ""], [MD, "Xbox"], [SM, "Steam"]].map(([name, store]) => ({ name, enabled: true, store })),
    get_status: { obs: "ready", buffer: true, game: "Rocket League", screen: false, recording: false, clipping_enabled: true, buffer_since: at - 95 },
    clip_thumb: (a) => [art[a.path] || pic("rocket2"), len[a.path] || 0], project_strip: (a) => [art[a.path].replace(".jpg", "-strip.jpg"), 8, a.dur / 8], project_wave: () => `${A}/wave.png`,
    project_probe: (a) => ({ path: a.path, dur: 40, w: 1920, h: 1080, tracks: ["Mix", "Game", "Discord", "Mic"] }), project_loud: () => Array.from({ length: 400 }, () => -18), project_list: [], project_cam_left: [], project_versions: [], editor_level: "advanced" });
  localStorage.setItem("hp-tour", "1");
  window.__TAURI__.core.convertFileSrc = (p) => (/\.png$/.test(p) && art[p]) || p;
  window.__TAURI__.core.invoke = async (c, a) => { const v = MOCK[c]; return typeof v === "function" ? v(a) : v ?? null; };
  // A video has no picture without a real file: its still stands in.
  const stills = () => { for (const v of document.querySelectorAll("video")) { const s = decodeURI(v.src || v.dataset.was || ""), p = Object.keys(art).find((k) => s.includes(k)); if (p && v.poster !== art[p]) { v.dataset.was = s; v.poster = art[p]; } } };
  setInterval(stills, 60);
  window.demoAudio = async () => {
    await openSettings(); document.querySelector('.set-nav [data-sec="audio"]').click();
    [82, 64, 47].forEach((w, k) => { const b = document.querySelectorAll('.sec[data-sec="audio"] .meter i')[k]; if (b) { b.style.width = w + "%"; b.style.setProperty("--w", 1e4 / w + "%"); } });
  };
  window.demoEditor = async () => {
    const m = (k) => { const c = list[k]; return { path: c.path, kind: "video", dur: 40, w: 1920, h: 1080, tracks: ["Mix", "Game", "Discord", "Mic"], own: true, name: c.folder, made: c.recorded }; };
    localStorage.setItem("clipper-editor", 2);   // no question about the editor
    await studioOpen("demo", "", async () => ({ ...blank("Best of December", ""), w: 1920, h: 1080, media: { a: m(5), b: m(1), c: m(3), d: m(2), mu: { path: "/music.mp3", kind: "audio", dur: 90, tracks: ["Music"], w: 0, h: 0, name: "Night Ride" } },
      items: [{ id: "a", m: "a", in: 4, len: 520, zooms: [{ at: 180, len: 160, ease: 20, s: 1.4, x: .5, y: .7 }] }, { id: "b", m: "b", in: 2, len: 420, trans: { kind: "fade", len: 40 } }, { id: "c", m: "c", in: 6, len: 380 }, { id: "d", m: "d", in: 1, len: 460, trans: { kind: "slide", len: 30 } }],
      layers: [{ id: "t", text: "WHAT A SAVE!", font: "Bebas Neue", size: .14, color: "#ffffff", x: .5, y: .17, at: 60, len: 260, lane: 0, fin: 10, fout: 10 }, { id: "t2", text: "BOOM", font: "Bangers", size: .13, color: "#ffd66b", x: .5, y: .2, at: 600, len: 220, lane: 0, fin: 10, fout: 10 }, { id: "u", m: "mu", in: 0, at: 0, len: 1720, lane: 1, vol: .5 }] }));
    window.seen = () => true;
    stSeek(130);
    setInterval(stDraw, 200);
  };
})();
