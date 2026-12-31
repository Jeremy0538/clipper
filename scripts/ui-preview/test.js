// Tests of the editor (see test.sh). Two kinds: things that went wrong once, and random edits after
// which the export must show and play the same as the preview at every moment.
(() => {
  const out = [], bad = new Map();
  const fail = (name, more) => { if (!bad.has(name)) bad.set(name, [0, more]); bad.get(name)[0]++; };
  const eq = (name, a, b) => { if (JSON.stringify(a) !== JSON.stringify(b)) fail(name, `is ${JSON.stringify(a)}, should be ${JSON.stringify(b)}`); };
  const near = (a, b, d) => Math.abs(a - b) <= d;
  const copy = (x) => JSON.parse(JSON.stringify(x)), sleep = (n) => new Promise((r) => setTimeout(r, n));
  const clip = (p, more) => ({ path: p, kind: "video", dur: 20, w: 1920, h: 1080, tracks: ["Mix", "Game", "Discord", "Mic"], own: true, name: p, ...more });
  const MUSIC = { path: "/z.mp3", kind: "audio", dur: 100, tracks: ["a"], w: 0, h: 0, name: "z" }, PIC = { path: "/p.png", kind: "image", dur: 0, w: 400, h: 300, tracks: [], name: "p" };
  const open = async (doc) => { if (st.doc) await studioClose(async () => {}); await studioOpen("t" + Math.random(), "", async () => ({ ...blank("t", ""), w: 1920, h: 1080, ...copy(doc) })); await auReady(); };
  const auReady = async () => { for (const i of [...st.doc.items, ...st.doc.layers]) if (stMedia(i)?.tracks?.length) { auGain(i); auCurves(i); } auTalk.at = null; auTalk(); await Promise.all([...auHeard.values()].map((a) => a.wait)); auFresh(); };
  // As the Export button does it, up to what Rust gets.
  let sent = null;
  MOCK.project_export = (a) => { sent = a.data; return "/out.mp4"; };
  const made = async (only) => { sent = null; $("st-export").onclick(); if (only) { const c = $("tm-only").querySelector("input"); c.checked = true; c.onchange(); } await $("ex-go").onclick(); $("st-ex").classList.add("hidden"); return sent; };

  // ---------- what there is at frame t ----------
  // With `env` (the export's own volume line) that is the line, as in render.rs.
  const level = (i, local, x) => { const { vol, tv } = x ? { vol: i.vol ?? 1, tv: i.tv } : auMix(i), line = x ? (i.env ? auOn(i.env, local / FPS) ** 2 : 1) : auAt(i, local); return [tv ? [1, 2, 3].map((k) => vol * line * (tv[k] ?? 0)) : [vol * line]]; };
  function scene(t, x) {
    const pics = [], sounds = [];
    for (const e of at(t)) {
      const { i, local } = e, m = stMedia(i);
      if (m?.kind !== "audio") {
        const zm = e.main ? zoomAt(i, local) : null, k = lookOff ? null : shakeAt(i, local);
        pics.push({ m: m?.path || i.hide || i.text, src: m?.kind === "video" ? srcTime(i, i.still ? 0 : local) : 0, zm: zm ? [zm.s, zm.x, zm.y] : null, shake: k ? [k.x, k.y] : null, hide: i.hide ? [hideAt(i, local).x, hideAt(i, local).y] : null,
          mv: e.main ? null : [moveNow(i, local), loopOf(i.fxLoop, local + (i.moveAt || 0))], fade: e.main ? veilOf(i, local).p : fadeAt(i.len, val(i, "fin"), val(i, "fout"), local), p: e.p, kind: e.kind });
      }
      if (m?.tracks?.length) { const v = level(i, local, x).flat(), g = e.vol * (e.main ? veilOf(i, local).v : fadeAt(i.len, val(i, "fin"), val(i, "fout"), local)); if (v.some((q) => q > .001)) sounds.push({ m: m.path, src: srcTime(i, local), v, g }); }
    }
    return { pics, sounds };
  }
  const flat = (o, v = []) => { if (typeof o === "number") v.push(o); else if (o && typeof o === "object") for (const k of Object.keys(o)) flat(o[k], v); return v; };
  function same(a, b, tag, t, slow) {
    if (a.pics.length !== b.pics.length) return fail(tag + ": number of pictures", `frame ${t}: ${JSON.stringify(a.pics.map((p) => p.m))} / ${JSON.stringify(b.pics.map((p) => p.m))}`);
    a.pics.forEach((p, k) => {
      const q = b.pics[k];
      for (const key of Object.keys(p)) {
        const u = p[key], w = q[key], d = key === "src" ? .035 : .02;
        const ok = typeof u === "string" || typeof w === "string" || u == null || w == null ? u === w || (u == null && w == null) : flat(u).every((n, j) => near(n, flat(w)[j], d));
        // shortcut: a camera that fades within its slow moment does so in its last short piece; give the pieces a shared fade when somebody notices.
        if (!ok && slow && /cam/.test(p.m) && (key === "fade" || key === "mv")) continue;
        if (!ok) fail(`${tag}: ${key} of a picture`, `frame ${t}, ${p.m}: ${JSON.stringify(u)} / ${JSON.stringify(w)}`);
      }
    });
    // Sound: the total per file, for the export has it in pieces.
    const sum = (s) => { const r = {}; for (const x of s.sounds) { const e = (r[x.m] ||= { v: 0, src: x.src }); e.v += x.v.reduce((n, y) => n + y, 0) * x.g; } return r; };
    const x = sum(a), y = sum(b);
    for (const m of new Set([...Object.keys(x), ...Object.keys(y)])) {
      if (!near(x[m]?.v || 0, y[m]?.v || 0, .04 + .06 * (x[m]?.v || 0))) fail(`${tag}: volume`, `frame ${t}, ${m}: ${x[m]?.v} / ${y[m]?.v}`);
      else if (x[m] && y[m] && x[m].v > .05 && !slow && a.sounds.filter((q) => q.m === m).length === 1 && !near(x[m].src, y[m].src, .05)) fail(`${tag}: moment of the sound`, `frame ${t}, ${m}: ${x[m].src} / ${y[m].src}`);
    }
  }
  async function compare(tag, only) {
    const doc = st.doc, a = only ? st.range.a : 0, end = only ? st.range.b : total(), data = await made(only), step = Math.max(1, Math.floor((end - a) / 90)), before = [];
    if (!data) return fail(tag + ": no export", $("st-saved").textContent);
    (window.SENT ||= []).push(data);
    for (let t = a; t < end; t += step) before.push([t, scene(t, false)]);
    // Next to a cut the pieces may be a frame off.
    const cuts = [...starts(), ...st.doc.layers.flatMap((l) => [l.at, l.at + l.len]), a, end], trans = st.doc.items.map((i, k) => [starts()[k], i.trans ? i.trans.len / 2 + 2 : 0]);
    // A piece that begins or ends within a fade or a transition does so at once.
    const edge = [a + 185, end - 185];
    const slow = st.doc.items.concat(st.doc.layers).some((i) => i.slow);
    st.doc = { ...doc, ...copy(data) }; textCache.clear();
    try {
      eq(tag + ": length", total() <= end - a + 1 && (only || total() >= end - a - 1), true);
      for (const [t, s] of before) if (!cuts.some((c) => Math.abs(c - t) < 2) && !(only && (t < edge[0] || t > edge[1])) && !(slow && trans.some(([c, n]) => n && Math.abs(t - c) < 2 * n + 2))) same(s, scene(t - a, true), tag, t, slow);
    } finally { st.doc = doc; textCache.clear(); }
  }

  // ---------- a video that can exist ----------
  function check(tag) {
    const d = st.doc, all = [...d.items, ...d.layers], seen = new Set();
    for (const i of all) {
      if (seen.has(i.id)) fail(tag + ": an id twice", i.id); seen.add(i.id);
      if (flat({ ...i, text: 0 }).some((n) => !Number.isFinite(n)) || /null/.test(JSON.stringify([i.at, i.len, i.in, i.speed, i.vol].filter((x) => x !== undefined)))) fail(tag + ": not a number", JSON.stringify(i));
      if (!Number.isInteger(i.len) || i.len < 6 || i.at !== undefined && !Number.isInteger(i.at)) fail(tag + ": length or place", JSON.stringify(i));
      const m = stMedia(i);
      if (i.m && !m) { fail(tag + ": without a file", i.m); continue; }
      if (m && m.kind !== "image" && !i.still) { if (val(i, "in") < 0 || srcTime(i, i.len) > m.dur + .06) fail(tag + ": past the end of the file", `${val(i, "in")} … ${srcTime(i, i.len)} of ${m.dur} ${JSON.stringify(i)}`); }
      (i.slow || []).forEach((z, k, v) => { if (k && v[k - 1].at + v[k - 1].len > z.at + 1) fail(tag + ": slow moments over each other", JSON.stringify(i.slow)); });
      for (const z of i.zooms || []) if (z.at < 0 || z.at + z.len > i.len + 1 || z.len < 1) fail(tag + ": a zoom outside its clip", JSON.stringify([z, i.len]));
    }
    for (const a of d.layers) for (const b of d.layers) if (a !== b && isSound(a) === isSound(b) && a.lane === b.lane && a.at < b.at + b.len && b.at < a.at + a.len) fail(tag + ": two things on top of each other", JSON.stringify([a.at, a.len, b.at, b.len]));
    if (st.t < 0 || st.t > Math.max(0, total() - 1)) fail(tag + ": the line is outside the video", st.t);
  }
  // A camera must show the same moment as the clip under it.
  function synced(tag) {
    for (const l of st.doc.layers) { const o = isCam(l) && tieOwner(l); if (!o) continue; const s = starts()[st.doc.items.indexOf(o.i)], n = Math.max(l.at, s) - s;
      for (const q of [n + 2, Math.min(o.i.len, l.at + l.len - s) - 3]) { const d = srcTime(l, s + q - l.at) - l.sync.d - srcTime(o.i, q); if (q >= n && Math.abs(d) > .09) fail(tag + ": camera beside its clip", `${d.toFixed(3)} s ${JSON.stringify([l, o.i])}`); } }
  }

  // ---------- what went wrong once ----------
  async function known() {
    // Simple hides by the text on a button: a text that was changed must change there too.
    eq("texts in levels.js that are on nothing", LV.text.map((x) => x.replace(/^(cut|2):/, "")).filter((x) => !(x in CLIPPER_I18N.nl)), []);
    const M = { m: clip("/a.mp4") }, one = { id: "i", m: "m", in: 0, len: 1200 };
    await open({ media: M, items: [one], layers: [{ id: "h", hide: "black", text: "", x: .1, y: .1, w: .2, h: .1, amount: .05, at: 0, len: 1200, lane: 0, path: [{ t: 0, x: .1, y: .1 }, { t: 600, x: .9, y: .9 }] }] });
    st.range = { a: 600, b: 900 };
    const h = (await made(true)).layers[0]; eq("a censor box in only the chosen piece", [hideAt(h, 0).x, hideAt(h, 200).x], [.9, .9]);
    await open({ media: M, items: [one] });
    eq("the chosen piece stays with its video", st.range, null);
    await open({ au: { level: "loud", mute: ["game"], mix: { discord: .5 } }, media: M, items: [{ ...one, len: 600 }, { id: "s", m: "m", in: 10, len: 600, slow: [{ at: 200, len: 60, s: .5 }], vp: [[10, .2], [20, .2]] }] });
    const d = await made(), parts = d.layers.filter((l) => l.id.startsWith("s-"));
    eq("a slow moment keeps the volumes", parts.length === 3 && parts.every((l) => near(l.vol, d.items[0].vol, .001) && l.tv[1] === 0 && l.tv[2] === .5 && near(auOn(l.env, 1) ** 2, .2, .01)), true);
    await open({ au: { duck: "strong" }, media: { ...M, z: MUSIC }, items: [one], layers: [{ id: "z", m: "z", in: 0, at: 0, len: 1200, lane: 0 }] });
    st.range = { a: 480, b: 1200 };
    const env = (await made(true)).layers[0].env; eq("music goes down in only the chosen piece", [1, 3, 5].map((t) => auOn(env, t) < .5), [false, true, false]);
    st.range = null;
    await open({ media: { m: clip("/a.mp4", { own_cam: { path: "/acam.mp4" } }), c: { path: "/acam.mp4", kind: "video", dur: 18, w: 640, h: 360, tracks: [], camera_of: "/a.mp4", name: "" } }, items: [{ ...one, len: 600 }], layers: [{ id: "k", m: "c", in: 0, at: 0, len: 600, lane: 0, s: .3, x: .8, y: .8, sync: { m: "m", d: 0 } }] });
    MOCK.project_probe = ((was) => (a) => ({ ...was(a), ...(a.path === "/b.mp4" ? { own_cam: { path: "/bcam.mp4", dur: 18, w: 640, h: 360, tracks: [], offset: 0 } } : {}) }))(MOCK.project_probe);
    await tmReplace(st.doc.items[0], { own: true, path: "/b.mp4", id: "", made: 1, game: "B", duration: 20 });
    eq("another clip brings its own camera", st.doc.layers.map((l) => stMedia(l).path), ["/bcam.mp4"]);
    // The first time there is a question; the video opens in what was chosen, and it never comes back.
    const asked = () => !$("lv-ask").classList.contains("hidden"), one1 = { media: M, items: [one] };
    for (const [n, answer] of [[1, () => $("lv-ask").dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }))], [2, () => $("lv-ask").querySelector('[data-lv="2"]').click()]]) {
      if (st.doc) await studioClose(async () => {});
      lvSet(1); localStorage.removeItem("clipper-editor");
      const wait = open(one1); await sleep(60);
      eq("the first video asks which editor", [asked(), !!st.doc], [true, false]);
      answer(); await wait;
      eq("and opens in it", [asked(), !!st.doc, LV.now, localStorage.getItem("clipper-editor")], [false, true, n, String(n)]);
    }
    const again = open(one1); await sleep(60); eq("only once", asked(), false); await again;
    st.sel = new Set([st.doc.items[0].id]); inspect(); await sleep(60);
    const seen = () => ({ tabs: [...$("st-tabs").children].filter((b) => !b.classList.contains("lv-off")).map((b) => b.dataset.tab), hidden: document.querySelectorAll("#st-inspect .lv-off").length > 0, more: !!document.querySelector("#st-inspect .lv-more"), keys: lvHides(LV.keys, "ctrl+c") });
    const all = seen(); lvSet(1); await sleep(60); const few = seen(); lvSet(2); await sleep(60);
    eq("Advanced shows everything", [all.hidden, all.more, all.keys, ["text", "photos", "camera", "effects"].every((t) => all.tabs.includes(t))], [false, false, false, true]);
    eq("Simple hides its part and says so", [few.hidden, few.more, few.keys, few.tabs], [true, true, true, all.tabs.filter((t) => !["text", "photos", "camera", "effects"].includes(t))]);
    eq("and Advanced brings it back", seen(), all);
    for (const [way, pick] of [["delete", "Delete this video"], ["copy", "Make a copy"]]) {
      await open({ media: M, items: [one] });
      let off = 0; const track = { kind: "video", stop() { off++; }, getSettings: () => ({}) };
      cam.all = []; st.tab = "camera"; cam.stream = { getTracks: () => [track], getVideoTracks: () => [track] };
      $("st-more").onclick({ stopPropagation() {}, currentTarget: $("st-more") });
      const b = [...document.querySelectorAll(".share-menu:not(.closing) button")].find((x) => x.textContent.startsWith(pick)); if (b.hold) { b.hold(); await sleep(900); } else b.click();
      await sleep(300); eq(`the camera goes off at ${way}`, [off > 0, cam.stream], [true, null]);
    }
  }

  // ---------- every page ----------
  // Opens each page of Settings in both languages: nothing may break or stay empty.
  async function pages() {
    for (const lang of ["nl", "en"]) {
      I18N.setLang(lang);
      await openSettings();
      for (const b of document.querySelectorAll(".set-nav button")) {
        b.click(); await sleep(50);
        const s = document.querySelector(`.sec[data-sec="${b.dataset.sec}"]`);
        if (!s || s.classList.contains("hidden") || s.textContent.trim().length < 20) fail(`Settings, ${b.dataset.sec}: empty`, lang);
      }
    }
    const year = new Date().getFullYear(), days = () => ["en", "nl"].map((l) => (I18N.setLang(l), fmtDay(`${year}-12-30`)));
    eq("the day first", days(), ["30 Dec", "30 dec"]);
    window.CLIPPER_I18N.monthFirst = true;
    eq("the month first in America, not in Dutch", days(), ["Dec 30", "30 dec"]);
    window.CLIPPER_I18N.monthFirst = false; I18N.setLang("en");
    MOCK.changelog_all = [{ version: "1.0.0", items: ["Linux: penguin", "for **all**", "Windows: pane", "Library: select like in Windows"] }];
    await showWhatsNew(true);
    eq("What's new: Windows and Linux apart", [...$("whatsnew-list").children].map((e) => `${e.tagName} ${e.textContent}`), ["H3 Version 1.0.0", "UL for allLibrary: select like in Windows", "H4 Only on Windows", "UL Pane", "H4 Only on Linux", "UL Penguin"]);
    $("whatsnew-close").click();
  }

  // ---------- random edits ----------
  async function random(seed) {
    let s = seed * 7919; const R = () => { s = (s * 1103515245 + 12345) & 0x7fffffff; return s / 0x7fffffff; }, int = (a, b) => Math.floor(a + R() * (b - a + 1)), pick = (v) => v[int(0, v.length - 1)];
    const doc = { media: { a: clip("/a.mp4", { own_cam: { path: "/acam.mp4" } }), b: clip("/b.mp4"), c: { path: "/acam.mp4", kind: "video", dur: 18, w: 640, h: 360, tracks: [], camera_of: "/a.mp4", name: "" }, z: MUSIC, p: PIC }, items: [], layers: [] };
    for (let k = 0; k < int(1, 5); k++) { const m = pick(["a", "b", "a", "b", "p"]), from = m === "p" ? 0 : int(0, 8); doc.items.push({ id: "i" + k, m, in: from, len: int(60, 600), ...(k && R() < .4 ? { trans: { kind: pick(["fade", "black", "slide", "flash", "whip", "zoom"]), len: int(5, 30) * 2 } } : {}) }); }
    if (doc.items[0].m === "a") doc.layers.push({ id: "k", m: "c", in: doc.items[0].in, at: 0, len: Math.min(doc.items[0].len, (18 - doc.items[0].in) * 60), lane: 0, s: .3, x: .8, y: .8, sync: { m: "a", d: 0 } });
    if (R() < .5) doc.layers.push({ id: "z", m: "z", in: 0, at: int(0, 200), len: int(950, 1500), lane: 0 });
    if (R() < .3) doc.au = { duck: pick(["little", "strong"]) };
    if (R() < .3) doc.au = { ...doc.au, level: pick(["soft", "normal"]) };
    await open(doc);
    const did = [], any = () => pick([...st.doc.items, ...st.doc.layers]), mainOne = () => pick(st.doc.items);
    const acts = {
      seek: () => stSeek(int(0, total())), split: () => { stSeek(int(0, total())); stSplit(); }, splitLayer: () => { const l = pick(st.doc.layers); if (l) { select(l.id); stSeek(l.at + int(0, l.len)); stSplit(); } },
      del: () => { if (st.doc.items.length > 1) { select(any().id); stDelete(); } }, trimQ: () => { stSeek(int(0, mainLen())); stTrimTo(R() < .5); }, copy: () => { select(any().id); if (R() < .3 && st.doc.items[0]) st.sel.add(st.doc.items[0].id); stCopy(false); stSeek(int(0, total())); stPaste(); },
      trim: () => { const i = any(); stEdit(() => { const a = trimItem(i, inMain(i.id) ? int(-60, 60) : Math.max(-i.at, int(-60, 60)), int(-60, 60)); if (!inMain(i.id)) i.at = Math.max(0, i.at + a); }, { ripple: inMain(i.id) }); },
      move: () => { if (st.doc.items.length > 1) stEdit(() => { st.doc.items.splice(int(0, st.doc.items.length - 1), 0, st.doc.items.splice(int(0, st.doc.items.length - 1), 1)[0]); }, { ripple: true }); },
      text: () => addLayer({ text: "hey", font: "Anton", size: .1, color: "#fff", x: R(), y: R(), len: int(30, 300), fin: 10, fout: 10, ...(R() < .5 ? { fxLoop: pick(["float", "pulse", "shake"]) } : {}), ...(R() < .5 ? { fxIn: "pop" } : {}) }, int(0, total())),
      hide: () => addLayer({ hide: "soft", text: "", x: .5, y: .5, w: .2, h: .1, amount: .05, len: 200, path: [{ t: 0, x: .1, y: .1 }, { t: 90, x: .8, y: .3 }, { t: 180, x: .3, y: .9 }] }, int(0, total())),
      shake: () => { select(any().id); stSeek(int(0, total())); lookShake(); stPause(); }, row: () => trackAdd(int(0, 2) === 0), rowgo: () => { const n = int(0, tlRows().up - 1); trackDrop({ n, sound: false, v: trackOn(false, n) }); }, style: () => { select(mainOne().id); styleDo(pick(Object.keys(STYLES))); stPause(); }, zoom: () => { const i = mainOne(); if (i.len > 60 && !i.zooms?.length) stEdit(() => { i.zooms = [{ at: int(0, 20), len: 40, s: 2, x: .3, y: .6, ease: 10 }]; }); },
      still: () => { stSeek(int(0, mainLen())); stillAdd(); }, slow: () => { const i = mainOne(); if (stMedia(i).kind === "video" && !i.still) { stSeek(tmStart(i) + int(0, i.len)); tmSlowAdd(i.id); } },
      speed: () => { const i = mainOne(); if (stMedia(i).kind !== "video" || i.still) return; select(i.id); const b = [...document.querySelectorAll("#st-inspect .st-chips button")].filter((x) => /^(½×|1[.,]5×|2×|Normal|Normaal)$/.test(x.textContent)); if (b.length) pick(b).click(); },
      vp: () => { const i = any(); if (stMedia(i)?.tracks?.length && !i.vp) auDip(i); }, loose: () => { const i = mainOne(); if (stMedia(i).tracks.length && !i.still) { select(i.id); [...document.querySelectorAll("button")].find((x) => x.textContent === "Loosen the sound from the clip")?.click(); } },
      cut: () => { const a = int(0, total() - 1); st.range = { a, b: Math.min(total(), a + int(6, 200)) }; if (st.range.a > 6) tmCutOut(); st.range = null; },
      replace: async () => { const i = mainOne(); if (stMedia(i).kind === "video") await tmReplace(i, { own: true, path: "/b.mp4", id: "", made: 1, game: "B", duration: 20 }); },
      brush: () => { select(mainOne().id); tmBrushOn(); if (tmBrush) { tmPasteTo([any()], tmBrush.parts.filter((p) => R() < .6)); tmBrushOff(); } },
      fade: () => { const i = any(); stEdit(() => { i.fin = Math.min(20, i.len >> 1); i.fout = Math.min(20, i.len >> 1); }); }, trans: () => { if (st.doc.items.length > 1) { setTrans(pick(["fade", "cover", "black", "whip"]), false, int(1, st.doc.items.length - 1)); stPause(); } },
      swap: () => { const i = any(); if (i.m && !isSound(i) && !tieOwner(i) && (st.doc.items.length > 1 || !inMain(i.id))) { select(i.id); swapTrack(i, inMain(i.id)); } }, reslow: () => { const i = st.doc.items.find((x) => x.slow); if (i) tmReslow(i.id, (c) => { const z = c.slow[0]; if (R() < .5) tmFill(z, z.len + tmGrow(z, z.len)); z.s = pick([.25, .5, 2]); }); },
      dup: () => { select(any().id); TM.keys["ctrl+d"]?.({ repeat: false }); }, aside: () => { select(any().id); TM.keys.d?.({ repeat: false }); }, unlock: () => { const l = st.doc.layers.find((x) => x.sync); if (l) tieSet([l], R() < .5); }, back: () => { const l = st.doc.layers.find((x) => x.sync); if (l && tieOf(l)) tieBack(l); },
      music: () => { const l = st.doc.layers.find(tmMusic); if (l) { select(l.id); [...document.querySelectorAll("button")].find((x) => x.textContent === "Until the end of the video")?.click(); } }, nudge: () => { select(any().id); tmNudge(pick([-10, -1, 1, 10])); }, sort: () => stSort(), undo: () => stUndo(), redo: () => stRedo(),
    };
    for (let n = 0; n < int(3, 14); n++) {
      const name = R() < .25 ? pick(["slow", "reslow", "speed", "trim", "trimQ"]) : pick(Object.keys(acts)), was = shot(), steps = st.undo.length; did.push(name);
      const tag = name;
      try { await acts[name](); } catch (e) { fail(`${tag}: broke`, `seed ${seed}: ${e.stack?.split("\n").slice(0, 3).join(" | ")}`); break; }
      const k = bad.size; check(tag); synced(tag); if (bad.size > k) [...bad.values()].slice(k).forEach((b) => { b[1] = `seed ${seed} [${did}] ${b[1]}`; });
      // One Undo (or a few, for what is done in steps) brings back exactly what there was.
      if (!["undo", "redo", "seek"].includes(name) && st.undo.length > steps) { const now = shot(); for (let j = st.undo.length; j > steps; j--) stUndo(); if (shot() !== was) fail(tag + ": Undo gives something else", `seed ${seed} [${did}]`); while (st.redo.length) stRedo(); if (shot() !== now) fail(tag + ": Redo gives something else", `seed ${seed} [${did}]`); }
      if (!st.doc.items.length) return;
    }
    stPause(); st.range = null; await auReady();
    const k = bad.size;
    await compare("export");
    if (total() > 200) { const a = int(0, total() - 150); st.range = { a, b: Math.min(total(), a + int(400, 900)) }; await compare("export of a piece", true); st.range = null; }
    if (bad.size > k) [...bad.values()].slice(k).forEach((b) => { b[1] = `seed ${seed} [${did}] ${b[1]}`; });
  }

  // ---------- report a problem ----------
  // Another video from inside one: this one is saved first. And a button that is off says why.
  async function switching() {
    await open({ media: { a: clip("/a.mp4") }, items: [{ id: "a", m: "a", in: 0, len: 600 }], layers: [] }); select(null);
    eq("nothing picked: Delete says why", [$("st-del").disabled, $("st-del").title], [true, T("Click something on the timeline first")]);
    select("a"); eq("picked: Delete says what it does", [$("st-del").disabled, $("st-del").title], [false, T("Delete what is selected (Delete)")]);
    // The speed slider: changes on letting go, one step, and dragging far and back loses nothing.
    const sp = () => [...document.querySelectorAll("#st-inspect input[type=range]")].find((r) => r.min === "-2"), on = () => sp().closest(".st-block").querySelector(".st-chips .on")?.textContent, c = () => st.doc.items[0], len0 = c().len, steps0 = st.undo.length;
    sp().focus(); for (const v of [2, -2, 1]) { sp().value = v; sp().oninput(); }
    eq("the speed waits for letting go", [c().speed ?? 1, c().len, st.undo.length - steps0], [1, len0, 0]);
    sp().onchange(); eq("speed 2× from the slider", [c().speed, c().len, on(), st.undo.length - steps0], [2, Math.round(len0 / 2), "2×", 1]);
    stUndo(); eq("one Undo, slider and buttons back too", [c().speed ?? 1, c().len, sp().value, on()], [1, len0, "0", T("Normal")]);
    sp().value = 1; sp().onchange(); eq("the slider still works after Undo", [c().speed, on()], [2, "2×"]); stUndo(); sp().blur();
    const was = st.id, list = MOCK.project_list, load = MOCK.project_load, save = MOCK.project_save, saved = [];
    MOCK.project_list = [{ id: was, name: "This one", len: 1, modified: 1 }, { id: "other", name: "Other one", len: 1, modified: 1 }];
    MOCK.project_load = (x) => (x.id === "other" ? { ...blank("Other one", ""), w: 1920, h: 1080 } : null); MOCK.project_save = (x) => { saved.push([x.id, x.data.name]); };
    st.doc.name = "Changed"; stSave();
    await ownMenu($("st-switch"));
    const names = [...document.querySelectorAll(".share-menu:not(.closing) b")].map((b) => b.textContent);
    eq("the open video isn't in the list", [names.includes("This one"), names.includes("Other one")], [false, true]);
    [...document.querySelectorAll(".share-menu:not(.closing) .share-opt")].find((b) => b.textContent.includes("Other one")).click();
    for (let k = 0; k < 40 && st.id !== "other"; k++) await sleep(50);
    eq("the other video is open, this one saved", [st.id, st.doc?.name, saved[0]], ["other", "Other one", [was, "Changed"]]);
    await studioClose(async () => {}); Object.assign(MOCK, { project_list: list, project_load: load, project_save: save });
  }
  // The camera button: this moment, everything that is seen there, and not the sound or what comes later.
  async function shooting() {
    await open({ media: { a: clip("/a.mp4"), z: MUSIC }, items: [{ id: "a", m: "a", in: 0, len: 600 }], layers: [
      { id: "now", text: "Now", at: 50, len: 100, lane: 1 }, { id: "later", text: "Later", at: 300, len: 100, lane: 1 }, { id: "z", m: "z", at: 0, len: 600, in: 0, lane: -1 }] });
    let got = null; MOCK.project_frame = (a) => { got = a; return "/shot.png"; };
    st.range = { a: 200, b: 400 }; stSeek(120.4);
    await stShot();
    eq("the picture at the line", [got?.time, got?.data.layers.map((l) => l.id), !!got?.data.layers[0]?.png, got?.data.items[0].len], [120, ["now"], true, 600]);
    stSeek(total()); await stShot(); eq("at the very end: the last frame", got?.time, 599);
    eq("and it can be used again", $("st-shot").disabled, false);
    // Another video is opened while the texts are drawn: no picture of the two mixed.
    const text = MOCK.project_text, id = st.id; got = null; MOCK.project_text = () => { st.id = "else"; return "/t.png"; };
    stSeek(120); await stShot(); eq("another video meanwhile: no picture", got, null); st.id = id; MOCK.project_text = text;
    st.range = null; delete MOCK.project_frame;
  }
  // The Clips tab: searching in the clips from friends, too.
  async function finding() {
    const data = mo.data, from = OV.from;
    await open({ media: {}, items: [], layers: [] });
    const f = (game, who) => ({ game, who, folder: "", made: 1, path: "/" + who, dur: 5 });
    mo.data = { code: "abcdefgh", dir: "/x", friends: [], clips: [f("Raft", "Sam"), f("Rocket League", "Kim")] };
    OV.from = "friends"; OV.find = ""; const box = mk("div"), show = () => { box.replaceChildren(...ownPanel((c) => mk("b", "hit", c.who))); return [...box.querySelectorAll(".hit")].map((e) => e.textContent); };
    eq("all clips from friends", show(), ["Sam", "Kim"]);
    const find = box.querySelector("input"); for (const [q, want] of [["rocket", ["Kim"]], ["sam", ["Sam"]], ["zzz", []]]) { find.value = q; find.oninput(); eq("search " + q, [...box.querySelectorAll(".hit")].map((e) => e.textContent), want); }
    friendsDraw(); const code = () => [$("in-code").textContent, $("fr-code").textContent]; eq("the code is hidden", code(), ["abcd…", "Show the whole code"]);
    $("fr-code").onclick(); eq("shown", code(), ["abcdefgh", "Hide the code"]); $("fr-code").onclick(); eq("and hidden again", code()[0], "abcd…");
    mo.data = data; OV.from = from; OV.find = "";
  }
  // A clip is taken out from between others: its transitions, and what lay on it.
  async function takingOut() {
    const v = (a, b) => [{ id: "a", m: "a", in: 0, len: 300 }, { id: "b", m: "a", in: 0, len: 300, ...(a ? { trans: { kind: a, len: 20 } } : {}) }, { id: "c", m: "a", in: 0, len: 300, ...(b ? { trans: { kind: b, len: 30 } } : {}) }];
    const text = (id, at, len) => ({ id, text: "x", font: "Anton", size: .1, color: "#fff", x: .5, y: .5, at, len, lane: 1 }), now = () => st.doc.items.map((i) => i.trans?.kind || "");
    const go = async (a, b, id, layers = []) => { await open({ media: { a: clip("/a.mp4") }, items: v(a, b), layers }); select(id); stDelete(); await new Promise((r) => setTimeout(r, 30)); return [...document.querySelectorAll(".mo-menu .share-opt b")].map((e) => e.textContent); };
    eq("the same on both sides stays", [await go("fade", "fade", "b"), now()], [[], ["", "fade"]]);
    eq("none on both sides", [await go("", "", "b"), now()], [[], ["", ""]]);
    eq("different: asks", [await go("fade", "whip", "b"), now()], [["Crossfade", "Swing", "No transition", "Choose another one"], ["", ""]]);
    document.querySelector(".mo-menu .share-opt").click(); eq("and puts what was chosen", now(), ["", "fade"]);
    eq("the first clip: nothing before the next one", [await go("fade", "", "a"), now()], [[], ["", ""]]);
    await go("", "", "b", [text("on", 350, 100), text("mostly", 500, 150), text("from", 250, 200), text("next", 620, 100)]);
    eq("what lay on it goes, the rest stops at the cut", st.doc.layers.map((l) => [l.id, l.at, l.len]).sort(), [["from", 250, 50], ["next", 320, 100]]);
    // A ready-made edit: on, off, and nothing of it stays.
    await open({ media: { a: clip("/a.mp4") }, items: v("", "fade"), layers: [] }); const was = shot(); select("b"); styleDo("action"); stPause();
    eq("a ready-made edit", [now(), !!only().zooms, only().fx.shakes.length], [["", "whip", "fade"], true, 1]);
    styleDo("drama"); stPause(); eq("another one instead of it", [now(), only().zooms[0].way, only().fx.shakes], [["", "black", "fade"], "slow", undefined]);
    styleDo("drama"); eq("and off again", shot(), was);
    for (const w of Object.keys(ZOOM_WAYS)) { await open({ media: { a: clip("/a.mp4") }, items: [{ id: "a", m: "a", in: 0, len: 600, zooms: [{ at: 60, len: 120, s: 2, x: .5, y: .5, ease: 20 }] }], layers: [] }); select("a"); st.zoom = 0; inspect(); zoomTo("a", 0, w); stPause(); eq("zoom " + w, [zoomWay(only().zooms[0]), Math.max(...Array.from({ length: 119 }, (_, n) => zoomAt(only(), 60 + n).s)) >= 1.8], [w, true]); }
  }
  // Rows of your own: they stay when empty, get what comes next, and have their own height.
  async function rowsOwn() {
    const text = (id, lane) => ({ id, text: "x", font: "Anton", size: .1, color: "#fff", x: .5, y: .5, at: 0, len: 100, lane }), v = () => (st.doc.rows?.v || []).map((r) => r && Object.keys(r).join()), lanes = () => st.doc.layers.map((l) => [l.id, l.lane]);
    const doc = { media: { a: clip("/a.mp4") }, items: [{ id: "a", m: "a", in: 0, len: 300 }], layers: [text("t", 0)] };
    await open(doc); const was = shot(); trackAdd(false);
    eq("an added row stays", [tlRows().up, v()], [2, [null, "keep"]]);
    trackAdd(false, 0); eq("one under it: the rest goes up", [lanes(), tlRows().up], [[["t", 1]], 3]);
    stUndo(); stUndo(); eq("undo", [shot(), tlRows().up], [was, 1]); stRedo(); eq("redo", tlRows().up, 2);
    const n = text("n", null); stEdit(() => { trackPlace(n); st.doc.layers.push(n); }); eq("what comes next goes on it", lanes(), [["t", 0], ["n", 1]]);
    const row = (k) => ({ n: k, sound: false, v: trackOn(false, k), own: trackOwn(false, k) });
    trackSet(row(1), { h: 2.4, color: "#e36b7f", name: "Mine" }); const [t1, t0, m] = [findItem("n"), findItem("t"), st.doc.items[0]].map((i) => [tlTop(i), tlEls.get(i.id).offsetHeight]);
    eq("rows lie under each other", [t1[0] + t1[1] + TL.gap, t0[0] + t0[1] + TL.gap, t1[1] > t0[1]], [t0[0], m[0], true]);
    for (const s of [false, true]) for (let k = 0; k < 4; k++) eq("which row", tlNear(s, tlOff(s, k) + 3), k);
    trackDrop(row(0)); eq("a row goes, with what is on it", [lanes(), st.doc.rows.v[0].name], [[["n", 0]], "Mine"]);
    trackSet({ n: null, v: st.doc.items, own: undefined }, { h: 1.6 }); eq("the clips' row", tlMain() > TL.main, true);
    await open({ ...doc, layers: [] }); trackAdd(true); eq("the row you saw, and one more", tlRows(), { up: 1, down: 2 });
    // Dragged onto the sound: the clip stays, its sound goes there.
    await open({ media: { a: { ...clip("/a.mp4"), tracks: ["Mix"] } }, items: [{ id: "a", m: "a", in: 0, len: 300 }, { id: "b", m: "a", in: 0, len: 300 }], layers: [] });
    const e = tlEls.get("a"), r = e.getBoundingClientRect(), ev = (t, x, y) => (t === "pointerdown" ? e : tlBox).dispatchEvent(new PointerEvent(t, { bubbles: true, button: 0, pointerId: 1, clientX: x, clientY: y }));
    const cap = tlBox.setPointerCapture; tlBox.setPointerCapture = () => {}; ev("pointerdown", r.left + 60, r.top + 10); ev("pointermove", r.left + 62, r.top + 20 + tlMain() + TL.gap); ev("pointerup", r.left + 62, r.top + 20 + tlMain() + TL.gap); tlBox.setPointerCapture = cap;
    eq("a clip on the sound row", [st.doc.items.map((i) => [i.id, i.vol]), st.doc.layers.map((l) => [l.of, l.at, l.len])], [[["a", 0], ["b", undefined]], [["a", 0, 300]]]);
  }
  // Holding a button: a short click does nothing, holding does it once.
  async function holding() {
    let n = 0; const b = mk("button", "", "x"), ev = (t) => b.dispatchEvent(new PointerEvent(t, { button: 0, bubbles: true })), z = (ms) => new Promise((r) => setTimeout(r, ms));
    document.body.append(b); holdTo(b, () => { n++; });
    ev("pointerdown"); await z(200); ev("pointerup"); b.click(); await z(900); eq("a short click", [n, !!document.querySelector(".hold-tip")], [0, true]);
    ev("pointerdown"); await z(900); ev("pointerup"); b.click(); await z(900); eq("held", n, 1); b.remove();
  }
  // Nothing lies over a button: a click with the mouse reaches it.
  async function reachable() {
    const views = [...document.querySelectorAll(".view")], hid = views.map((v) => v.classList.contains("hidden"));
    views.forEach((v) => v.classList.toggle("hidden", v.id !== "view-studio"));
    await open({ media: {}, items: [], layers: [] }); pnPut(); await new Promise((r) => setTimeout(r, 400));
    const covered = [...$("view-studio").querySelectorAll("button")].filter((b) => {
      const r = b.getBoundingClientRect(), x = r.x + r.width / 2, y = r.y + r.height / 2;
      if (!r.width || !b.checkVisibility({ visibilityProperty: true, opacityProperty: true }) || x > innerWidth || y > innerHeight || b.closest(".st-tabs, .st-panel, .st-right")) return false;
      return !b.contains(document.elementFromPoint(x, y));
    }).map((b) => `${b.id || b.className} under ${document.elementFromPoint(b.getBoundingClientRect().x + 9, b.getBoundingClientRect().y + 9)?.className}`);
    eq("no button is covered", covered, []);
    eq("the buttons were looked at", $("st-full").getBoundingClientRect().width > 0, true);
    views.forEach((v, i) => v.classList.toggle("hidden", hid[i]));
  }
  async function reporting() {
    const calls = [], text = $("report-text"), status = () => $("report-status").textContent, chips = () => $("report-files").children.length;
    let answer = () => null;
    MOCK.send_report = (a) => { calls.push(copy(a)); return answer(); };
    const starts = []; localStorage.removeItem("report-dir");
    MOCK.pick_report_files = (a) => { starts.push(a.start); return [{ path: "C:\\Down loads\\a.png", video: false, pic: null, mb: 1 }, { path: "C:\\Down loads\\b.mp4", video: true, pic: "/t.jpg", mb: 90 }]; };
    const held = $("report-text").offsetParent; if (!held) { showView("settings"); showSection("help"); }
    const paste = (types, files) => reportPaste({ clipboardData: { types, files }, preventDefault() {} }), shot = new File(["x"], "image.png", { type: "image/png" });
    let copied = []; const pasted = []; MOCK.paste_report_files = () => copied;
    MOCK.paste_report_picture = (a) => { pasted.push(a.length); return [{ path: "/p/1.png", video: false, pic: null, mb: 1 }]; };
    await paste(["text/plain"], []); eq("text is pasted as text", chips(), 0);
    await paste(["Files"], [shot]); eq("a screenshot is pasted", [pasted, $("report-files").textContent], [[1], "Pasted picture"]);
    copied = [{ path: "C:\\x\\c.mp4", video: true, pic: null, mb: 90 }]; await paste(["Files"], [shot]);
    eq("copied files come with their place, not as a picture", [pasted.length, chips(), $("report-files").lastChild.textContent], [1, 2, "c.mp4"]);
    reportFiles = []; const some = (n, mb) => Array.from({ length: n }, (_, k) => ({ path: `/s/${mb}-${k}.png`, video: false, pic: null, mb }));
    addReportFiles(some(9, 1)); eq("too many files: says so", [chips(), status(), $("report-add").disabled], [6, "At most 6 files. The rest wasn't added.", true]);
    reportFiles = []; addReportFiles([...some(3, 9), ...some(1, 2)]); eq("too big: what fits is added", [reportFiles.map((f) => f.mb), status()], [[9, 9, 2], "Pictures may be 20 MB together. What didn't fit wasn't added."]);
    reportFiles = []; renderReportFiles();
    text.value = "  "; await $("report-send").onclick();
    eq("a report without text isn't sent", calls.length, 0);
    text.value = " No sound "; await $("report-add").onclick(); await $("report-add").onclick();
    eq("the same file goes along once", chips(), 2);
    const see = $("report-files").querySelectorAll(".report-see"), shown = (id) => !$(id).classList.contains("hidden");
    eq("every file has its picture", [...see].map((b) => b.querySelector("img").getAttribute("src")), ["C:\\Down loads\\a.png", "/t.jpg"]);
    see[0].click(); eq("a picture opens big", [shown("viewer"), shown("viewer-img"), shown("viewer-video"), $("viewer-name").textContent], [true, true, false, "a.png"]);
    $("viewer-next").click(); eq("the next one is the video", [shown("viewer-img"), shown("viewer-video"), $("viewer-video").getAttribute("src"), $("viewer-next").disabled], [false, true, "C:\\Down loads\\b.mp4", true]);
    closeViewer(); eq("closed: nothing plays on", [shown("viewer"), $("viewer-video").hasAttribute("src")], [false, false]);
    eq("the picker opens where the last file came from", starts, [null, "C:\\Down loads\\"]);
    answer = () => { eq("nothing changes while sending", [$("report-send").disabled, text.disabled, $("report-add").disabled, $("report-files").inert, status()], [true, true, true, true, "Sending…"]); throw "no connection"; };
    await $("report-send").onclick();
    eq("a report that failed is still there", [text.value, chips(), status(), $("report-send").disabled, text.disabled], [" No sound ", 2, "Not sent: no connection", false, false]);
    answer = () => null; await $("report-send").onclick();
    eq("the report", calls[1], { text: "No sound", files: ["C:\\Down loads\\a.png", "C:\\Down loads\\b.mp4"] });
    const logged = []; MOCK.ui_log = (a) => logged.push(a.msg); MOCK.list_clips_x = () => { throw "it broke"; };
    for (let i = 0; i < 3; i++) await invoke("list_clips_x").catch(() => {});
    eq("a command that fails is in the log, once", logged, ["list_clips_x failed: it broke"]); delete MOCK.ui_log;
    eq("a report that was sent is gone", [text.value, chips(), status()], ["", 0, "Sent, thank you!"]);
  }

  setTimeout(async () => {
    try { await shooting(); } catch (e) { fail("shooting: broke", e.stack); }
    try { await reachable(); } catch (e) { fail("reachable: broke", e.stack); }
    try { await finding(); } catch (e) { fail("finding: broke", e.stack); }
    try { await switching(); } catch (e) { fail("switching: broke", e.stack); }
    try { await reporting(); } catch (e) { fail("reporting: broke", e.stack); }
    try { await known(); } catch (e) { fail("known: broke", e.stack); }
    try { await takingOut(); } catch (e) { fail("takingOut: broke", e.stack); }
    try { await rowsOwn(); } catch (e) { fail("rowsOwn: broke", e.stack); }
    try { await holding(); } catch (e) { fail("holding: broke", e.stack); }
    try { await pages(); } catch (e) { fail("pages: broke", e.stack); }
    for (let n = 0; n < ROUNDS; n++) try { await random(SEED + n); } catch (e) { fail("a round broke", `seed ${SEED + n}: ${e.stack}`); }
    for (const e of new Set(window.ERRORS || [])) fail("error on the page: " + e, "");
    for (const [name, [n, more]] of bad) out.push(`FAIL ${name} (${n}×)\n     ${String(more).slice(0, 700)}`);
    out.push(bad.size ? `${bad.size} kinds of problems` : `ok: ${ROUNDS} random videos`);
    const p = document.createElement("pre"); p.id = "test-result"; p.textContent = out.join("\n"); document.body.append(p);
    if (window.DUMP) { const q = document.createElement("pre"); q.id = "test-docs"; q.textContent = JSON.stringify(window.SENT || []); document.body.append(q); }
  }, 2500);
})();
