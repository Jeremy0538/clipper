// The big editor for everyone (0.10): videos made of your own clips, without editor mode. Your
// clips stay in the library; a video only points at them (Rust: project.rs, `own`).
// Ways in: Videos above the library, Combine, and the quick editor (the choice of editor, Add a clip).
const OV = { find: "", from: "", max: 60 };
const SHAPES = [["16:9", K("For most screens"), 2560, 1440], ["21:9", K("For wide screens"), 3440, 1440]];

// ---------- your own clips, in the form of a friend's clip ----------
const ownFile = (p) => String(p || "").replace(/\\/g, "/").toLowerCase().split("/").slice(-2).join("/");
/** What says that a clip and something in the video are the same: a friend's clip has an id. */
const clipKey = (c) => c && (c.clip || (typeof c.id === "string" && c.id) || (c.own ? "own:" + ownFile(c.path) : ""));
const ownClip = (c) => ({ own: true, path: c.path, id: "", key: c.path + "|" + c.modified, made: c.recorded ?? c.modified, who: "", game: shortName(c.name), folder: srcLabel(sourceOf(c)), duration: c.duration });
const ownClips = () => (lastAll || []).filter((c) => c.kind === "video" && !UNDO.holds(c.path)).sort((a, b) => (b.recorded ?? b.modified) - (a.recorded ?? a.modified)).map(ownClip);
const friendClips = () => (mo.data ? moClips() : []).filter((c) => !st.doc.month || monthOf(c) === st.doc.month).sort((a, b) => a.made - b.made);

// ---------- the Clips tab ----------
function ownPanel(card) {
  const friends = friendClips(), both = friends.length > 0 || !!st.doc.month, own = !both || OV.from === "own", out = [];
  if (both) { out.push(chips("", [["friends", T("From friends")], ["own", T("My clips")]], own ? "own" : "friends", (v) => { OV.from = v; OV.max = 60; stTab("clips", true); })); out[0].classList.add("au-chips", "own-from"); }
  const grid = mk("div", "st-grid");
  if (!own) {
    if (!friends.length) return [...out, hint(T("No clips yet. They come in by themselves."))];
    grid.append(...friends.map(card));
    return [...out, grid];
  }
  if (!lastAll) { loadClips().then(() => { if (st.doc && st.tab === "clips" && lastAll) stTab("clips", true); }); return out; }
  const find = mk("input"), none = hint(T("No clips found.")), more = mk("button", "wide", T("Show more"));
  find.type = "text"; find.value = OV.find; find.placeholder = T("Search clips"); find.setAttribute("aria-label", T("Search clips")); find.autocomplete = "off"; find.spellcheck = false;
  const fill = () => {
    const words = lbNorm(OV.find).split(/\s+/).filter(Boolean), all = ownClips().filter((c) => { const t = lbNorm(`${c.game} ${c.folder}`); return words.every((w) => t.includes(w)); });
    grid.replaceChildren(...all.slice(0, OV.max).map(card));
    none.classList.toggle("hidden", all.length > 0); more.classList.toggle("hidden", all.length <= OV.max);
  };
  find.oninput = () => { OV.find = find.value; OV.max = 60; fill(); };
  more.onclick = () => { OV.max += 60; fill(); };
  fill();
  return [...out, find, grid, none, more];
}

// ---------- starting a video ----------
const even = (n) => Math.max(2, Math.round(n / 2) * 2);
/** A new video. `fill(doc)` puts the first clips in; it isn't kept until something changes, or `keep`. */
async function ownStart(name, w, h, fill, keep) {
  const id = "p-" + Math.floor(Date.now() / 1000);
  await studioOpen(id, "", async () => { const doc = { ...blank(name, ""), w, h }; await fill?.(doc); return doc; });
  if (keep && st.doc && st.id === id) stSave();
}
const ownName = () => TF("Video of {date}", { date: DAY(new Date(), { day: "numeric", month: "long" }) });
async function ownPut(doc, c) {
  const m = stUid(), p = await probeClip(c), i = { id: stUid(), m, in: 0, len: Math.max(6, Math.floor(p.dur * FPS)) };
  doc.media[m] = p; doc.items.push(i);
  return [i, p];
}
/** Several clips of the library, in the order they were made. */
async function ownFrom(paths) {
  const list = ownClips().filter((c) => paths.includes(c.path)).sort((a, b) => a.made - b.made), cams = [];
  if (!list.length) return;
  await ownStart(ownName(), 2560, 1440, async (doc) => {
    let big = null;
    for (const c of list) { const [i, p] = await ownPut(doc, c); cams.push([c, i, p.own_cam]); if (!big || p.w * p.h > big.w * big.h) big = p; }
    if (big.w && big.h) Object.assign(doc, { w: even(big.w), h: even(big.h) });
  }, true);
  ownCams(cams);
}
// The camera of your own clips lies over them, as a friend's does. Not a step of Undo.
function ownCams(list, keep = true) {
  if (!st.doc || !list.some((x) => x[2])) return;
  for (const [c, i, cam] of list) if (cam && st.doc.items.includes(i)) putCamera({ ...c, camera_path: cam.path, camera: cam }, i, cam);
  stDraw(); stTab(st.tab, true); if (keep) stSave();
}

// ---------- between the quick editor and this one ----------
const itemEnd = (i) => srcTime(i, i.len), moving = () => st.doc.items.filter((i) => !i.still);
/** Whether a video is made of one clip of your own. */
function ownOne(doc) {
  const v = doc.items.filter((i) => !i.still), m = doc.media[v[0]?.m];
  return !doc.month && !!m?.own && !m.gone && v.every((i) => doc.media[i.m]?.path === m.path);
}
/** The parts of the clip that are in the video, or null: more than one clip, or a moment that is in it twice. */
function ownQuickParts(doc = st.doc) {
  if (!ownOne(doc)) return null;
  const out = [];
  for (const [a, b] of doc.items.filter((i) => !i.still).map((i) => [srcTime(i, 0), itemEnd(i)]).sort((x, y) => x[0] - y[0])) {
    const last = out.at(-1);
    if (last && a < last[1] - 1.5 / FPS) return null;
    out.push([a, b]);
  }
  return out;
}
const quickParts = () => keptParts().map(([a, b]) => [Math.max(a, ed.start), Math.min(b, ed.end)]).filter(([a, b]) => b - a > .05);
const quickNow = () => ({ parts: quickParts(), vols: ed.tracks.map((t) => [t.s.index, t.gain.gain.value]), fade: $("ed-fade").checked, cam: clipCamPlace() && { ...clipCamPlace() } });
const ownCamsOf = () => { const p = stMedia(moving()[0])?.own_cam?.path; return st.doc.layers.filter((l) => p && isCam(l) && stMedia(l).path === p); };

/** Simple: the video closes, kept as it is, and its clip opens in the quick editor with the same cuts. */
async function ownToQuick() {
  const parts = ownQuickParts(), v = moving(), m = stMedia(v[0]), id = st.id;
  if (!lastAll) await loadClips();
  const c = lastAll?.find((c) => c.path === m.path) || lastAll?.find((c) => sameFile(c.path, m.path));
  if (!c) { moSay(T("This file is gone")); return false; }
  const l = ownCamsOf()[0], r = l && rectOf(l), cam = r && { x: r.x / st.doc.w, y: r.y / st.doc.h, w: r.w / st.doc.w };
  const vol = val(v[0], "vol"), tv = v[0].tv, fade = val(v[0], "fin") > 0 || val(v.at(-1), "fout") > 0;
  let there = false;
  if (!st.doc.source) { st.doc.source = { path: m.path }; stSave(); }
  await studioClose(async () => {
    await openEditor(c);
    if (ed.clip !== c || !ed.info) return;
    const d = ed.info.duration, segs = [];
    let at = 0;
    for (const [a, b] of parts.map((p) => p.map(snap))) {
      if (a - at > .5 / fps()) segs.push({ a: at, b: a, keep: false }); else if (segs.length) segs.at(-1).b = a;
      segs.push({ a: segs.length ? a : at, b, keep: true }); at = b;
    }
    if (d - at > .5 / fps()) segs.push({ a: at, b: d, keep: false }); else segs.at(-1).b = d;
    ed.start = snap(parts[0][0]); ed.end = Math.min(d, segs.findLast((s) => s.keep).b);
    // What is before the start and behind the end is trimmed, not a part that was cut out.
    if (!segs[0].keep) { segs.shift(); segs[0].a = 0; }
    if (!segs.at(-1).keep) { segs.pop(); segs.at(-1).b = d; }
    ed.segs = segs;
    ed.tracks.forEach((t) => { t.gain.gain.value = vol * (tv ? tv[t.s.index] ?? 0 : 1); });
    $("ed-fade").checked = fade;
    if (ec.cam) { ec.on = !!cam; if (cam) ec.cam.place = cam; ecSync(); }
    renderTracks(); ed.drawKey = ed.marksKey = null; renderTimeline(); jumpTo(ed.start);
    ed.from = id; ed.was = quickNow();
    there = true;
  });
  return there;
}

/** What was changed in the quick editor goes into the video; the rest of it stays. One step of Undo. */
function ownTake(was, now) {
  const same = (k) => JSON.stringify(was[k]) === JSON.stringify(now[k]), key = "quick" + Date.now();
  if (Object.keys(was).every(same) || !ownQuickParts()) return;
  const edit = (fn) => stEdit(fn, { ripple: true, key, anim: false });
  if (!same("parts")) {
    // Every part belongs to the piece of the video it has the most of, or else the nearest.
    const mine = new Map(moving().map((i) => [i, []]));
    for (const p of now.parts) {
      const over = (i) => Math.min(p[1], itemEnd(i)) - Math.max(p[0], srcTime(i, 0));
      mine.get([...mine.keys()].reduce((a, b) => (over(b) > over(a) ? b : a))).push(p);
    }
    const local = (i, t) => Math.round(i.slow ? tmLocal(i, t) : (t - val(i, "in")) / val(i, "speed") * FPS), pieces = [];
    // Give back first, then cut in two, then take off: so what lies on it stays at its moment.
    edit(() => { for (const [i, ps] of mine) if (ps.length) trimItem(i, Math.min(0, local(i, ps[0][0])), Math.min(0, i.len - local(i, ps.at(-1)[1]))); });
    edit(() => { for (const [i, ps] of mine) {
      let rest = i;
      ps.forEach((p, n) => {
        pieces.push([rest, p]);
        const at = ps[n + 1] && local(rest, p[1]);
        if (at) rest = cutItem(rest, clamp(at, 6, rest.len - 6));
      });
    } });
    edit(() => {
      for (const [i, p] of pieces) { const end = i.len - local(i, p[1]), front = local(i, p[0]); trimItem(i, 0, Math.max(0, end)); trimItem(i, Math.max(0, front), 0); }
      const keep = new Set(pieces.map(([i]) => i));
      st.doc.items = st.doc.items.filter((i) => i.still || keep.has(i));
    });
  }
  edit(() => {
    const v = moving(), cams = ownCamsOf();
    if (!same("vols")) for (const i of v) ownVols(i, stMedia(i).tracks, now.vols);
    if (!same("fade")) {
      const n = now.fade ? Math.round(Math.min(.5, v.reduce((a, i) => a + i.len, 0) / FPS / 3) * FPS) : 0;
      for (const [i, k] of [[v[0], "fin"], [v.at(-1), "fout"]]) { i[k] = Math.min(n, i.len); for (const l of cams) if (tieOwner(l)?.i === i) l[k] = i[k]; }
    }
    if (!same("cam")) {
      if (!now.cam) st.doc.layers = st.doc.layers.filter((l) => !cams.includes(l));
      else for (const l of cams) { delete l.path; camAt(l, now.cam); }
      if (now.cam && !cams.length) for (const i of v) { const o = stMedia(i).own_cam; if (o) putCamera({ own: true, path: stMedia(i).path, camera_path: o.path, camera: { ...o, at: now.cam } }, i, o); }
    }
  });
  moSay(T("What you changed in Simple is in your video now. Ctrl+Z goes back."));
}
// Without a mix every sound is named, or only the first would be heard. `vols`: [track, volume].
function ownVols(i, tracks, vols) {
  const same = vols.every(([, v]) => Math.abs(v - 1) < .001), mix = /^mix$/i.test(tracks[0] || "");
  delete i.tv; delete i.vol;
  if (tracks.length === 1) { if (!same) i.vol = vols[0]?.[1] ?? 1; } else if (vols.length && !(same && mix)) i.tv = Object.fromEntries(vols);
}

/** From the quick editor: the same cuts, volumes and fade go along. */
async function ownFromQuick() {
  const c = ed.clip, info = ed.info;
  if (!c || !info || ed.busy || st.opening) return;
  const now = quickNow(), was = ed.was || now, from = ed.from, { parts, vols, cam: place } = now;
  if (!parts.length) { $("ed-status").textContent = T("Nothing left to save: every part is cut out"); return; }
  // As the quick editor saves it: an end that fades already isn't faded twice.
  const secs = parts.reduce((n, [a, b]) => n + b - a, 0), fade = now.fade ? Math.round(Math.min(.5, secs / 3) * FPS) : 0;
  const fin = info.fade_in > 0 && parts[0][0] < info.fade_in ? 0 : fade, fout = info.fade_out > 0 && parts.at(-1)[1] > info.duration - info.fade_out ? 0 : fade;
  // Went on with this clip before: that video opens, with what was changed here. If that can't go in, it's a new video.
  let had = await ownHad(info.path, from);
  if (had && !ownQuickParts(had.doc) && JSON.stringify(was) !== JSON.stringify(now)) had = null;
  await releaseEditor();
  if (had) { await studioOpen(had.id, had.month); if (st.doc) { if (!from) moSay(T("You went on with this clip before. This is that video.")); ownTake(was, now); } return; }
  const cams = [];
  await ownStart(shortName(c.name), 2560, 1440, async (doc) => {
    const [first, p] = await ownPut(doc, ownClip(c)), all = Math.floor(p.dur * FPS), m = first.m;
    if (p.w && p.h) Object.assign(doc, { w: even(p.w), h: even(p.h) });
    doc.source = { path: p.path };
    // Every edge is rounded once, so no frame falls out between two pieces.
    doc.items = parts.map(([a, b]) => { const from = Math.round(a * FPS), to = Math.min(all, Math.round(b * FPS)); return { id: stUid(), m, in: from / FPS, len: Math.max(6, to - from) }; });
    for (const i of doc.items) ownVols(i, p.tracks, vols);
    if (fin) doc.items[0].fin = Math.min(fin, doc.items[0].len);
    if (fout) doc.items.at(-1).fout = Math.min(fout, doc.items.at(-1).len);
    // The camera only when it was in the picture, and where it was.
    if (place && p.own_cam) for (const i of doc.items) cams.push([ownClip(c), i, { ...p.own_cam, at: place }]);
  }, true);
  ownCams(cams);
}

/** The video that was made of only this clip (`id`: the one it came from), with its document. */
async function ownHad(path, id) {
  const v = await invoke("project_list").catch(() => []) || [];
  const same = v.filter((x) => x.source === path);
  for (const x of (same.length ? same : v.filter((x) => x.source && sameFile(x.source, path))).sort((a, b) => (b.id === id) - (a.id === id))) {
    const doc = await invoke("project_load", { id: x.id }).catch(() => null);
    if (doc && ownOne(doc)) return { ...x, doc };
  }
}
/** A clip of the library, in the editor chosen in Settings. Here it is only kept once something changes. */
async function openClip(c) {
  if (LV.now === 1 || editorOn()) return openEditor(c);
  if (st.opening) return;
  const had = await ownHad(c.path), cams = [];
  if (had) return studioOpen(had.id, had.month);
  await ownStart(shortName(c.name), 2560, 1440, async (doc) => {
    const own = ownClip(c), [i, p] = await ownPut(doc, own);
    if (p.w && p.h) Object.assign(doc, { w: even(p.w), h: even(p.h) });
    doc.source = { path: p.path };
    if (p.own_cam) cams.push([own, i, p.own_cam]);
  });
  ownCams(cams, false);
}

// ---------- Videos, above the library ----------
const shapeOpts = (pick, now) => SHAPES.map(([label, sub, w, h]) => ({ label: now && now.w === w && now.h === h ? `${label} ✓` : label, sub: T(sub), any: true, click: () => pick(w, h) }));
async function ownMenu(a) {
  if (document.querySelector(".share-menu:not(.closing)")) return closeShare();
  const v = await invoke("project_list").catch(() => []) || [];
  // From inside a video: that one is saved and closed first. It stays open when it can't be saved.
  const to = (f) => () => (st.doc ? studioClose(f) : f());
  stMenu(a, [
    { label: T("New video"), sub: T("Put your clips together"), any: true, click: () => stMenu(a, shapeOpts((w, h) => to(() => ownStart(ownName(), w, h))())) },
    ...v.filter((x) => x.id !== st.id).map((x) => ({ label: x.name, sub: `${stTime(x.len)} · ${TF("Last changed {when}", { when: fmtWhen(x.modified) })}`, any: true, click: to(() => studioOpen(x.id, x.month)) })),
    { label: T("Open a project file"), any: true, click: async () => { try { const id = await invoke("project_unpack"); if (id) await to(() => studioOpen(id, ""))(); } catch (err) { say(err); } } },
  ]);
}
$("my-videos").onclick = $("st-switch").onclick = (e) => { e.stopPropagation(); ownMenu(e.currentTarget); };

$("ed-add").onclick = ownFromQuick;

// ---------- the clips folder moves while a video is open ----------
// Rust writes the new places in the kept video (also when an old one is saved after that); the one
// on screen is saved first, so that it is all there, and then takes them over.
listen("clips-moving", async (e) => {
  if (!st.doc) return;
  if (e.payload) return;
  st.saveState = "busy"; await stSaveNow();
  if (!st.doc) return;
  const doc = st.doc, now = await invoke("project_load", { id: st.id }).catch(() => null);
  if (!now || st.doc !== doc) return;
  for (const [k, m] of Object.entries(now.media)) if (doc.media[k]) Object.assign(doc.media[k], { path: m.path, gone: m.gone });
  if (now.source) doc.source = now.source;
  stDraw();
});
