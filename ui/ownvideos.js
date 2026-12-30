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
  if (both) out.push(chips("", [["friends", T("From friends")], ["own", T("My clips")]], own ? "own" : "friends", (v) => { OV.from = v; OV.max = 60; stTab("clips", true); }));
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
const ownName = () => TF("Video of {date}", { date: new Date().toLocaleDateString(LOC(), { day: "numeric", month: "long" }) });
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
function ownCams(list) {
  if (!st.doc || !list.some((x) => x[2])) return;
  for (const [c, i, cam] of list) if (cam && st.doc.items.includes(i)) putCamera({ ...c, camera_path: cam.path, camera: cam }, i, cam);
  stDraw(); stTab(st.tab, true); stSave();
}

/** From the quick editor: the same cuts, volumes and fade go along. */
async function ownFromQuick(level) {
  const c = ed.clip, info = ed.info;
  if (!c || !info || ed.busy || st.opening) return;
  const parts = keptParts().map(([a, b]) => [Math.max(a, ed.start), Math.min(b, ed.end)]).filter(([a, b]) => b - a > .05);
  if (!parts.length) { $("ed-status").textContent = T("Nothing left to save: every part is cut out"); return; }
  const vols = ed.tracks.map((t) => [t.s.index, t.gain.gain.value]), place = clipCamPlace();
  // As the quick editor saves it: an end that fades already isn't faded twice.
  const secs = parts.reduce((n, [a, b]) => n + b - a, 0), fade = $("ed-fade").checked ? Math.round(Math.min(.5, secs / 3) * FPS) : 0;
  const fin = info.fade_in > 0 && parts[0][0] < info.fade_in ? 0 : fade, fout = info.fade_out > 0 && parts.at(-1)[1] > info.duration - info.fade_out ? 0 : fade;
  if (level) lvSet(level);
  // Went on with this clip before: that video opens, as it was left.
  const had = (await invoke("project_list").catch(() => []))?.find((v) => v.source === info.path);
  await releaseEditor();
  if (had) { await studioOpen(had.id, had.month); if (st.doc) moSay(T("You went on with this clip before. This is that video.")); return; }
  const cams = [];
  await ownStart(shortName(c.name), 2560, 1440, async (doc) => {
    const [first, p] = await ownPut(doc, ownClip(c)), all = Math.floor(p.dur * FPS), m = first.m;
    if (p.w && p.h) Object.assign(doc, { w: even(p.w), h: even(p.h) });
    doc.source = { path: p.path };
    // Every edge is rounded once, so no frame falls out between two pieces.
    doc.items = parts.map(([a, b]) => { const from = Math.round(a * FPS), to = Math.min(all, Math.round(b * FPS)); return { id: stUid(), m, in: from / FPS, len: Math.max(6, to - from) }; });
    for (const i of doc.items) {
      // Without a mix every sound is named, or only the first would be heard.
      const same = vols.every(([, v]) => Math.abs(v - 1) < .001), mix = /^mix$/i.test(p.tracks[0] || "");
      if (p.tracks.length === 1) { if (!same) i.vol = vols[0]?.[1] ?? 1; } else if (vols.length && !(same && mix)) i.tv = Object.fromEntries(vols);
    }
    if (fin) doc.items[0].fin = Math.min(fin, doc.items[0].len);
    if (fout) doc.items.at(-1).fout = Math.min(fout, doc.items.at(-1).len);
    // The camera only when it was in the picture, and where it was.
    if (place && p.own_cam) for (const i of doc.items) cams.push([ownClip(c), i, { ...p.own_cam, at: place }]);
  }, true);
  ownCams(cams);
}

// ---------- Videos, above the library ----------
const shapeOpts = (pick, now) => SHAPES.map(([label, sub, w, h]) => ({ label: now && now.w === w && now.h === h ? `${label} ✓` : label, sub: T(sub), any: true, click: () => pick(w, h) }));
async function ownMenu(a) {
  if (document.querySelector(".share-menu:not(.closing)")) return closeShare();
  const v = await invoke("project_list").catch(() => []) || [];
  stMenu(a, [
    { label: T("New video"), sub: T("Put your clips together"), any: true, click: () => stMenu(a, shapeOpts((w, h) => ownStart(ownName(), w, h))) },
    ...v.map((x) => ({ label: x.name, sub: `${stTime(x.len)} · ${TF("Last changed {when}", { when: fmtWhen(x.modified) })}`, any: true, click: () => studioOpen(x.id, x.month) })),
    { label: T("Open a project file"), any: true, click: async () => { try { const id = await invoke("project_unpack"); if (id) await studioOpen(id, ""); } catch (err) { say(err); } } },
  ]);
}
$("my-videos").onclick = (e) => { e.stopPropagation(); ownMenu(e.currentTarget); };

// ---------- the quick editor ----------
{
  const pick = mk("div", "lv-pick"), small = mk("button", "lv-one"), names = [K("Basic"), K("Normal"), K("Advanced")], about = [K("Put clips together and add a transition"), K("Also text, photos, zoom and effects"), K("Everything")];
  pick.setAttribute("role", "group"); small.type = "button";
  const all = names.map((n, k) => { const b = mk("button", k ? "" : "on"); b.type = "button"; b.setAttribute("aria-pressed", String(!k)); if (k) b.onclick = () => ownFromQuick(k + 1); pick.append(b); return b; });
  small.onclick = (e) => { e.stopPropagation(); stMenu(small, names.map((n, k) => ({ label: T(n), sub: k ? T(about[k]) : T("What you see now"), any: true, click: () => k && ownFromQuick(k + 1) }))); };
  $("ed-status").after(pick, small);
  const show = () => {
    pick.setAttribute("aria-label", T("Which editor")); small.title = T("Which editor");
    all.forEach((b, k) => { b.textContent = T(names[k]); b.title = k ? T(about[k]) : T("What you see now"); });
    small.replaceChildren(mk("span", "", T("Basic")));
    small.insertAdjacentHTML("beforeend", '<svg class="ico" viewBox="0 0 24 24" aria-hidden="true"><path d="M7 10l5 5 5-5"/></svg>');
  };
  I18N.onLang(show); show();
  $("ed-add").onclick = () => ownFromQuick(0);
}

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
