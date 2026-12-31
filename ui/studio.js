// The editor (0.10): a month's clips become one video. Laid out like CapCut, with less on it:
// tabs left, the video in the middle, settings right, the timeline below. The document and the
// preview are in player.js; every change is saved at once (project.rs keeps older versions).
const I = {
  split: '<path d="M12 3v18"/><path d="M8.5 7H4v10h4.5M15.5 7H20v10h-4.5"/>', copy: '<rect x="8.5" y="8.5" width="11" height="11" rx="2"/><path d="M15.5 5.5v-1h-11v11h1"/>',
  order: '<path d="M4 7h10M4 12h7M4 17h4"/><path d="M17.5 6v12m0 0-3-3m3 3 3-3"/>', plus: '<path d="M12 5v14M5 12h14"/>', minus: '<path d="M5 12h14"/>',
  text: '<path d="M5 6.5V5h14v1.5M12 5v14M9 19h6"/>', photo: '<rect x="3.5" y="5" width="17" height="14" rx="2"/><path d="m4 16 4.5-4.5 4 4 2.5-2.5 5 5"/><circle cx="15.5" cy="9.5" r="1.3"/>',
  sound: '<path d="M9 18V6l10-2v12"/><circle cx="6.5" cy="18" r="2.5"/><circle cx="16.5" cy="16" r="2.5"/>', trans: '<rect x="3" y="5.5" width="11.5" height="13" rx="2.5"/><rect x="9.5" y="5.5" width="11.5" height="13" rx="2.5"/><path d="M9.500 8a2.500 2.500 0 0 1 2.500-2.500h2.500V16a2.500 2.500 0 0 1-2.500 2.500H9.500Z" fill="currentColor" stroke="none" opacity=".45"/>',
  wand: '<path d="M4 20 14.5 9.5M17 3v4M15 5h4M20 11v3M18.500 12.5h3M9 3v3M7.500 4.5h3"/>',
  clips: '<rect x="3.5" y="5" width="17" height="14" rx="2"/><path d="M10 9.5v5l4.5-2.5L10 9.5Z"/>', help: '<circle cx="12" cy="12" r="8.5"/><path d="M9.7 9.6a2.4 2.4 0 1 1 3.4 2.3c-.8.4-1.1.9-1.1 1.7M12 16.6v.1"/>',
  zoom: '<circle cx="10.5" cy="10.5" r="6"/><path d="m15 15 5 5M10.5 8v5M8 10.5h5"/>', camera: '<rect x="3.5" y="7" width="12" height="10" rx="2"/><path d="m15.5 11 5-3v8l-5-3"/>',
};
const ico = (k) => `<svg class="ico" viewBox="0 0 24 24" aria-hidden="true">${I[k]}</svg>`;
const EASE = "cubic-bezier(.2,.8,.2,1)";
const stTime = (f) => { const s = Math.max(0, f) / FPS; return `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`; };
const stTimeF = (f) => `${stTime(f)}.${String(Math.floor((Math.max(0, f) % FPS) / FPS * 100)).padStart(2, "0")}`;
const secsText = (f) => TF("{n} s", { n: (f / FPS).toLocaleString(LOC(), { maximumFractionDigits: 1 }) });
const stOpen = () => !!st.doc;

// ---------- opening, saving ----------
const blank = (name, month) => ({ v: 1, name, month, w: 3440, h: 1440, media: {}, items: [], layers: [], known: [] });
const clipMedia = (c) => (c.own ? { path: c.path, kind: "video", dur: c.duration, w: 0, h: 0, tracks: [], own: true, made: c.made, who: "", name: c.game } : { path: c.path, kind: "video", dur: c.duration, w: 0, h: 0, tracks: [], clip: c.id, made: c.made, who: c.who, name: c.game });
/** `make`: gives the document when this video doesn't exist yet. */
async function studioOpen(id, month, make) {
  if (st.opening) return;
  st.opening = true;
  try {
    let doc = await invoke("project_load", { id });
    const isNew = !doc;
    if (isNew) doc = make ? await make() : blank(TF("Compilation of {month}", { month: monthName(month) }), month);
    Object.assign(st, { id, doc, t: 0, undo: [], redo: [], cut: null, zoom: null, range: null, tab: "clips", fresh: new Set(), saveState: "", leaveBad: false });
    doc.layers ||= []; doc.known ||= [];
    tieAll(doc);
    st.sel.clear(); tlEls.clear(); $("st-lanes").replaceChildren();
    $("st-name").value = doc.name;
    stBack();
    showView("studio");
    loadFonts().then(() => { textCache.clear(); if (st.doc === doc) stDraw(); });
    const n = await takeNew();
    st.undo = [];
    stFit(); tlFit(); stRefresh(false); stTab("clips");
    camLeft(id, doc);
    localStorage.setItem("st-last", id);
    if (!isNew && n) moSay(TP(n, "{n} new clip was put in its place on the timeline", "{n} new clips were put in their place on the timeline"));
    const gone = doc.items.concat(doc.layers).filter((i) => stMedia(i)?.gone).length;
    if (gone) moSay(TP(gone, "{n} clip can't be found any more. It is marked red on the timeline.", "{n} clips can't be found any more. They are marked red on the timeline."));
  } catch (err) { say(err); uiLog("editor: " + err); }
  st.opening = false;
}
// Friends' clips of this month that were never on this timeline go in by the moment they were made.
async function takeNew() {
  const { doc } = st;
  if (!doc.month || !mo.data) return 0;
  const add = moClips().filter((c) => monthOf(c) === doc.month && !doc.known.includes(c.id)).sort((a, b) => a.made - b.made);
  if (!add.length) return 0;
  const had = doc.items.length > 0, [probes, cams] = await Promise.all([Promise.all(add.map((c) => probeClip(c).catch(() => null))), Promise.all(add.map(probeCam))]);
  // Another round (a clip came in meanwhile) may have put them in already.
  if (st.doc !== doc || !add.some((c, k) => probes[k] && !doc.known.includes(c.id))) return 0;
  let n = 0;
  const put = [];
  stEdit(() => { add.forEach((c, k) => {
    if (!probes[k] || doc.known.includes(c.id)) return;
    const m = stUid(), item = { id: stUid(), m, in: 0, len: Math.max(6, Math.floor(probes[k].dur * FPS)) };
    doc.media[m] = probes[k]; doc.known.push(c.id);
    const before = doc.items.findIndex((i) => (stMedia(i).made || 0) > c.made);
    doc.items.splice(before < 0 ? doc.items.length : before, 0, item);
    if (had) st.fresh.add(item.id);
    put.push([c, item, cams[k]]);
    n++;
  }); for (const x of put) putCamera(...x); }, { ripple: true });
  return n;
}
async function probeClip(c) {
  const p = await invoke("project_probe", { path: c.path });
  return { ...clipMedia(c), ...p };
}
function stHome() {
  showView("clips");   // or the months, for the group's editor
  if (editorOn()) moLoad(); else loadClips();
}
/** `to`: where to go instead of the clips. */
async function studioClose(to = stHome) {
  if (!st.doc) return;
  stPause();
  await camClose();
  await stSaveNow();
  if (st.saveState === "bad" && !st.leaveBad) {
    st.leaveBad = true;
    return moSay(T("Not saved. Go back again to leave without your last changes."));
  }
  const v = $("view-studio");
  if (motionOk() && !v.classList.contains("hidden")) { v.classList.add("leaving"); await new Promise((r) => setTimeout(r, 150)); v.classList.remove("leaving"); }
  await stSaveNow();
  stClosePlayer();
  st.doc = st.id = null;
  await to();
}

let saveTimer = 0, saving = null;
function stSave() {
  st.saveState = "busy"; st.leaveBad = false; savedText();
  clearTimeout(saveTimer);
  saveTimer = setTimeout(stSaveNow, 350);
}
async function stSaveNow() {
  clearTimeout(saveTimer);
  if (saving) await saving;
  if (!["busy", "bad"].includes(st.saveState) || !st.doc) return;   // "bad": the last try failed, so again
  st.saveState = "";
  const data = JSON.parse(JSON.stringify(st.doc));
  for (const m of Object.values(data.media)) delete m.gone;
  saving = invoke("project_save", { id: st.id, data }).then(() => { if (!st.saveState) st.saveState = "ok"; }, (err) => { st.saveState = "bad"; say(err); });
  await saving; saving = null;
  savedText();
}
function savedText() {
  const e = $("st-saved");
  e.textContent = st.saveState === "bad" ? T("Not saved") : st.saveState === "ok" ? T("Saved") : st.saveState === "busy" ? T("Saving…") : "";
  e.classList.toggle("alert", st.saveState === "bad");
}
addEventListener("pagehide", stSaveNow);
document.addEventListener("visibilitychange", () => { if (document.hidden) { stPause(); stSaveNow(); } });

// ---------- changing ----------
const shot = () => JSON.stringify([st.doc.items, st.doc.layers, tmKeep()]);
let lastKey = "", lastAt = 0;
// Every change goes through here. `key`: a slider that is still moving is one step of Undo.
// `ripple`: the main track moved, and what was put on a clip goes along with it.
function stEdit(fn, { ripple = false, key = "", anim = true } = {}) {
  const same = key && key === lastKey && Date.now() - lastAt < 900, redo = st.redo;
  if (!same) { st.undo.push(shot()); if (st.undo.length > 200) st.undo.shift(); st.redo = []; }
  lastKey = key; lastAt = Date.now();
  let hold = [];
  if (ripple) {
    const s = starts();
    for (const l of st.doc.layers) {
      const own = tieOwner(l);
      if (!own && isSound(l) && l.len > 15 * FPS && !stMedia(l).of) continue;   // music stays where it is
      const k = own ? st.doc.items.indexOf(own.i) : st.doc.items.findIndex((i, n) => l.at >= s[n] && l.at < s[n + 1]);
      if (k < 0) continue;
      const i = st.doc.items[k];
      hold.push({ l, id: i.id, off: l.at - s[k], inside: l.at + l.len <= s[k + 1], tied: !!own && (isCam(l) || !!stMedia(l).of), was: { m: i.m, in: val(i, "in"), speed: val(i, "speed"), len: i.len } });
    }
    tmHold(hold, s);
    hold.ids = new Set(st.doc.items.map((i) => i.id));
  }
  fn();
  if (ripple) {
    const s = starts(), gone = new Set();
    for (const { l, id, off, inside, tied, was } of hold) {
      const k = st.doc.items.findIndex((i) => i.id === id), next = st.doc.items[k + 1];
      // Its clip was only split, and it lies on the second half: nothing moved.
      if (k >= 0 && next && off >= st.doc.items[k].len && next.m === was.m && !hold.ids.has(next.id)) { l.at = s[k] + off; continue; }
      if (k >= 0) { if (!stayWith(l, st.doc.items[k], s[k], off, was, inside)) gone.add(l.id); } else if (inside || tied) gone.add(l.id);
    }
    if (gone.size) st.doc.layers = st.doc.layers.filter((l) => !gone.has(l.id));
    for (const h of hold) if (!findItem(h.id)) h.l.lost?.();
    if (st.doc.marks) { const off = new Set(hold.filter((h) => !findItem(h.id)).map((h) => h.l.id)); st.doc.marks = st.doc.marks.filter((m) => !off.has(m.id)); }
  }
  stTidy();
  // Nothing changed: no step of Undo, and Redo stays.
  if (!same && st.undo.at(-1) === shot()) { st.undo.pop(); st.redo = redo; lastKey = ""; }
  stSave();
  stRefresh(anim);
}
const isCam = (l) => !!stMedia(l)?.camera_of;
// What lies on a clip stays with its moment in that clip, also when the clip's front, end or
// speed changed (`was`: how the clip was). A friend's camera is cut along with it, or his face
// would run behind the game. False: nothing of the camera is left.
function stayWith(l, i, start, off, was, inside) {
  if (!i.m || i.m !== was.m || stMedia(i).kind === "image") { l.at = start + off; return true; }
  const speed = val(i, "speed"), k = was.speed / speed, front = (was.in - val(i, "in")) / speed * FPS;   // frames given back at the front
  let at = Math.round(off * k + front);
  if (!tieCuts(l, k)) { l.at = start + Math.max(0, at); return true; }
  const end = Math.abs(off + l.len - was.len) <= 1;   // it stops where the clip does
  if ((i.slow || l.slow) && l.sync && tieLocked(l)) return staySlow(l, i, start, off, k, end);
  if (k !== 1) { l.speed = clamp(val(l, "speed") / k, .1, 10); l.len = Math.round(l.len * k); }
  const own = val(l, "speed"), cut = off < 0 ? Math.max(0, -start - at) : at < 0 ? -at : at > 0 && off === 0 ? -Math.min(at, Math.floor(val(l, "in") / own * FPS)) : 0;   // off < 0: a loose sound that begins before its clip
  if (cut) { l.in = Math.max(0, val(l, "in") + cut / FPS * own); l.len -= cut; at += cut; }
  if (end && i.len > at + l.len) l.len = Math.min(i.len - at, room(l));
  if (inside || end) l.len = Math.min(l.len, i.len - at);
  l.at = start + at;
  return l.len >= 6;
}
// The same for a clip with a slow moment: counting frames doesn't work there, so by the moments in the file.
function staySlow(l, i, start, off, k, end) {
  const { d } = l.sync, local = (t) => (i.slow ? tmLocal(i, t) : (t - val(i, "in")) / val(i, "speed") * FPS), last = srcTime(l, l.len) - d;
  let at = Math.max(off < 0 ? -start : 0, Math.round(local(val(l, "in") - d)));
  if (at > 0 && off === 0 && val(i, "in") + d >= 0) at = 0;   // the clip got more in front
  l.speed = clamp(val(l, "speed") / k, .1, 10);
  l.in = Math.max(0, srcTime(i, at) + d);
  if (i.slow) l.slow = i.slow.map((z) => ({ ...z, at: z.at - at })); else delete l.slow;
  l.len = Math.min(room(l), end ? i.len - at : Math.round(local(last)) - at, stMedia(l).of ? Infinity : i.len - at);
  l.at = start + at;
  return l.len >= 6;
}
function stTidy() {
  for (const i of st.doc.items) if (i.zooms) i.zooms = i.zooms.filter((z) => z.at < i.len - 6).map((z) => ({ ...z, len: Math.min(z.len, i.len - z.at) }));
  // Two things on one lane never overlap: the later one moves up.
  const done = [];
  for (const l of [...st.doc.layers].sort((a, b) => a.lane - b.lane || a.at - b.at)) {
    l.at = Math.max(0, Math.round(l.at)); l.len = Math.max(6, Math.round(l.len));
    while (done.some((d) => isSound(d) === isSound(l) && d.lane === l.lane && d.at < l.at + l.len && l.at < d.at + d.len)) l.lane++;
    done.push(l);
  }
  // No empty lanes.
  for (const snd of [true, false]) {
    const mine = st.doc.layers.filter((l) => isSound(l) === snd), used = [...new Set([...mine.map((l) => l.lane), ...tlKept(snd)])].sort((a, b) => a - b);
    for (const l of mine) l.lane = used.indexOf(l.lane);
    const r = st.doc.rows?.[snd ? "s" : "v"];
    if (r) st.doc.rows[snd ? "s" : "v"] = used.map((n) => r[n] || null);
  }
  for (const id of [...st.sel]) if (!findItem(id)) st.sel.delete(id);
  if (st.cut && !transPlace(st.cut)) st.cut = null;
  tmRun("tidy");
  st.t = clamp(st.t, 0, Math.max(0, total() - 1));
}
function stStep(from, to) {
  if (!from.length) return;
  to.push(shot());
  const was = JSON.parse(from.pop());
  [st.doc.items, st.doc.layers] = was; tmKept(was[2]);
  lastKey = ""; st.zoom = null;
  stTidy(); stSave(); stRefresh(true);
}
const stUndo = () => stStep(st.undo, st.redo), stRedo = () => stStep(st.redo, st.undo);
function stRefresh(anim) {
  auFresh();
  tlDraw(anim); stDraw(); stButtons(); inspect();
  if (st.tab === "clips") panelMarks();
}
const stCanSplit = () => stCan("st-split", splitAt().length, T("Split the clip at the playhead (S)"), T("Put the playhead on a clip to split it"));
function stButtons() {
  const some = st.sel.size > 0 || !!st.cut, pick = T("Click something on the timeline first");
  stCan("st-undo", st.undo.length, T("Undo (Ctrl+Z)"), T("Nothing to undo"));
  stCan("st-redo", st.redo.length, T("Redo (Ctrl+Y)"), T("Nothing to redo"));
  stCan("st-del", some, T("Delete what is selected (Delete)"), pick);
  stCan("st-copy", some, T("Put a copy next to it (Ctrl+C, Ctrl+V)"), pick);
  stCanSplit();
  const none = total() ? "" : T("Put a clip on the timeline first");
  // Not at the same time: both draw the texts into the same files.
  stCan("st-shot", total() && !stShooting, T("Screenshot of this frame (P)"), none);
  stCan("st-export", total() && !stShooting, "", none);
  stCan("st-sort", !inOrder(), T("Put all clips in the order they were made"), T("The clips are in order already"));
  $("st-empty").classList.toggle("hidden", total() > 0);
}
function select(id, more = false) {
  if (!more) st.sel.clear();
  if (id) { if (more && st.sel.has(id)) st.sel.delete(id); else st.sel.add(id); }
  st.cut = null; st.zoom = null;
  st.fresh.delete(id);
  tlMarks(); stButtons(); inspect(); stTick();
}
const only = () => (st.sel.size === 1 ? findItem([...st.sel][0]) : null);

// ---------- doing things ----------
const itemAt = (t) => { const s = starts(), k = st.doc.items.findIndex((i, n) => t >= s[n] && t < s[n + 1]); return k < 0 ? null : { k, i: st.doc.items[k], at: s[k] }; };
// What Split cuts: the selected things under the playhead, else the clip there.
function splitAt() {
  if (!st.doc) return [];
  const t = Math.round(st.t), inside = (at, len) => t - at >= 6 && at + len - t >= 6, m = itemAt(t);
  const v = st.doc.layers.filter((l) => st.sel.has(l.id) && inside(l.at, l.len));
  if (m && inside(m.at, m.i.len) && (st.sel.has(m.i.id) || !v.length)) v.push(m.i);
  return v;
}
// Item `i` ends after `n` frames; the rest is a new item behind it.
const timed = (i) => !!i.m && stMedia(i).kind !== "image" && !i.still;   // a text or photo has no time of its own
function cutItem(i, n) {
  const main = inMain(i.id), b = JSON.parse(JSON.stringify(i));
  b.id = stUid(); b.len = i.len - n;
  if (i.m && stMedia(i).kind !== "image") b.in = srcTime(i, n);
  if (i.slow) tmCutSlow(i, b, n);
  b.fin = 0; i.fout = 0;
  if (i.fxLoop) b.moveAt = (i.moveAt || 0) + n;
  if (i.zooms) { b.zooms = i.zooms.filter((z) => z.at + z.len > n).map((z) => ({ ...z, at: Math.max(0, z.at - n), len: z.at < n ? z.at + z.len - n : z.len })); i.zooms = i.zooms.filter((z) => z.at < n); }
  delete b.trans;
  // The camera on it is cut there too, so each half keeps its own.
  if (main) {
    const t = starts()[st.doc.items.indexOf(i)] + n;
    const mine = st.doc.layers.filter((l) => tieOwner(l)?.i === i), half = (l) => { if (l.of === i.id) l.of = b.id; };
    for (const l of st.doc.layers.filter((l) => (isCam(l) || mine.includes(l)) && t - l.at >= 6 && l.at + l.len - t >= 6)) half(cutItem(l, t - l.at));
    for (const l of mine) if (l.at >= t) half(l);
  }
  i.len = n;
  if (i.still) b.in = i.in;
  if (main) st.doc.items.splice(st.doc.items.indexOf(i) + 1, 0, b); else { b.at = i.at + n; st.doc.layers.push(b); }
  if (i.path) b.path = i.path.map((q) => ({ ...q, t: q.t - n }));
  if (i.fx?.shakes && !timed(i)) { const d = n / FPS * val(i, "speed"), t = val(i, "in") + d; lookSet(b, "shakes", i.fx.shakes.filter((q) => q.t >= t).map((q) => ({ ...q, t: q.t - d }))); lookSet(i, "shakes", i.fx.shakes.filter((q) => q.t < t)); }
  return b;
}
function stSplit() {
  const v = splitAt(), t = Math.round(st.t);
  if (!v.length) return;
  stEdit(() => {
    for (const i of v) {
      const b = cutItem(i, t - (inMain(i.id) ? starts()[st.doc.items.indexOf(i)] : i.at));
      st.sel.clear(); st.sel.add(b.id);
    }
  }, { ripple: true });
}
function stDelete() {
  if (shakeOn()) return shakeOff();
  if (st.cut) { const i = findItem(st.cut); return stEdit(() => { delete i.trans; st.cut = null; }); }
  if (!st.sel.size) return;
  const gone = new Set(st.sel), before = st.doc.layers.length, layers = st.doc.layers.filter((l) => gone.has(l.id)).length;
  // Stay at the spot where it was.
  const s = starts(), k = st.doc.items.findIndex((i) => gone.has(i.id)), was = [...st.doc.items]; let ask = [];
  stEdit(() => {
    dropOver(gone, s);
    st.doc.items = st.doc.items.filter((i) => !gone.has(i.id));
    ask = mendTrans(was);
    st.doc.layers = st.doc.layers.filter((l) => !gone.has(l.id));
    st.sel.clear();
    if (k >= 0) st.t = s[k];
  }, { ripple: true });
  if (before - layers > st.doc.layers.length) moSay(T("Deleted, with everything on the clip."));
  if (ask.length) setTimeout(() => st.doc && askTrans(ask));   // after the click that deleted it
}
// What lay on a clip that goes doesn't move on to the clip that comes after it.
function dropOver(gone, s) {
  const v = st.doc.items, off = new Set();
  for (const l of st.doc.layers) {
    if (gone.has(l.id) || tieOwner(l) || tmMusic(l)) continue;
    const a = v.findIndex((_, n) => l.at >= s[n] && l.at < s[n + 1]);
    if (a < 0) continue;
    if (gone.has(v[a].id)) { if (s[a + 1] - l.at >= l.len / 2) off.add(l); continue; }
    const cut = v.findIndex((i, n) => n > a && gone.has(i.id) && s[n] < l.at + l.len);
    if (cut > 0) l.len = Math.max(6, s[cut] - l.at);
  }
  if (off.size) st.doc.layers = st.doc.layers.filter((l) => !off.has(l));
}
/** Between two clips that are next to each other now: the transition that was on both sides of what is gone
 *  stays. Were they different, then there is none, and it comes back in the list to ask about. */
function mendTrans(was) {
  const ask = [], look = (t) => (t ? [fxKind(t.kind), t.dir, t.color].join() : "");
  st.doc.items.forEach((n, k) => {
    const p = st.doc.items[k - 1], j = was.indexOf(n);
    if (was[j - 1] === p) return;
    if (!p) { delete n.trans; return; }
    // One that belongs to the ready-made edit of a clip that is gone, goes with it.
    const mine = (t) => (t?.by && was.some((i) => i.id === t.by && !st.doc.items.includes(i)) ? undefined : t);
    const a = mine(was[was.indexOf(p) + 1].trans), b = mine(n.trans);
    if (look(a) === look(b)) { if (!b) delete n.trans; return; }
    delete n.trans; ask.push({ id: n.id, a, b });
  });
  return ask;
}
function askTrans(ask) {
  const one = ask.length === 1 && ask[0], cut = one && tlBox.querySelector(`[data-cut="${one.id}"]:not(.hidden)`);
  const put = (side) => stEdit(() => { for (const x of ask) { const i = findItem(x.id); if (i && x[side]) i.trans = { ...x[side] }; } });
  const row = (side, name, sub) => (one && !one[side] ? [] : [{ label: one ? transName(one[side].kind) : name, sub: one ? sub : "", any: true, click: () => put(side) }]);
  // stMenu: the menu of the right mouse button isn't there in Simple.
  stMenu(cut || $("st-del"), [...row("a", T("The one before it"), T("Was before the clip")), ...row("b", T("The one after it"), T("Was after the clip")), { label: T("No transition"), any: true, click: () => {} },
    ...(one ? [{ label: T("Choose another one"), any: true, click: () => { st.sel.clear(); st.cut = one.id; tlMarks(); stButtons(); inspect(); stTab("trans"); } }] : [])], T("Which transition goes here now?"));
}
// Q and W: throw away the part before or after the playhead.
function stTrimTo(left) {
  const m = itemAt(Math.round(st.t));
  if (!m) return;
  const n = Math.round(st.t) - m.at;
  if (left ? n < 1 || m.i.len - n < 6 : n < 6) return;
  st.zoom = null;
  stEdit(() => trimItem(m.i, left ? n : 0, left ? 0 : m.i.len - n), { ripple: true });
  if (left) stSeek(m.at);
}
// Takes frames off the front and the end (negative: gives them back).
function trimItem(i, a, b) {
  const img = !i.m || i.still || stMedia(i).kind === "image", sp = val(i, "speed");
  if (!img) a = Math.max(a, -Math.floor(val(i, "in") / sp * FPS));
  a = Math.min(a, i.len - 6);
  if (i.slow && a) tmTrimSlow(i, a);
  if (!img && a) i.in = Math.max(0, val(i, "in") + a / FPS * sp);
  if (a && i.zooms) i.zooms = i.zooms.filter((z) => z.at + z.len - a >= 12).map((z) => ({ ...z, at: Math.max(0, z.at - a), len: z.len - Math.max(0, a - z.at) }));
  i.len = clamp(i.len - a - b, 6, room(i));
  for (const q of i.path || []) q.t -= a;
  if (a && i.fx?.shakes && !timed(i)) lookSet(i, "shakes", i.fx.shakes.map((q) => ({ ...q, t: q.t - a / FPS * sp })));
  return a;
}
let board = [];   // `md`: the file's entry, for pasting into another video
const forBoard = (i) => ({ i: JSON.parse(JSON.stringify(i)), md: i.m ? JSON.parse(JSON.stringify(st.doc.media[i.m])) : null });
function stCopy(cut) {
  const s = starts();
  board = st.doc.items.filter((i) => st.sel.has(i.id)).map((i) => ({ ...forBoard(i), main: true }));
  const from = Math.min(...st.doc.layers.filter((l) => st.sel.has(l.id)).map((l) => l.at), ...st.doc.items.map((i, k) => (st.sel.has(i.id) ? s[k] : 1e9)));
  board.push(...st.doc.layers.filter((l) => st.sel.has(l.id)).map((l) => ({ ...forBoard(l), off: l.at - from })));
  if (!board.length) return;
  if (cut) stDelete(); else moSay(TP(board.length, "Copied. Ctrl+V puts it at the playhead.", "{n} things copied. Ctrl+V puts them at the playhead."));
}
// The nearest place between two clips.
function cutNear(t) {
  let best = 0;
  starts().forEach((s, k, all) => { if (Math.abs(s - t) < Math.abs(all[best] - t)) best = k; });
  return best;
}
function stPaste() {
  if (!board.length) return;
  const t = Math.round(st.t), k = cutNear(t), fresh = board.map((b) => ({ ...b, i: { ...JSON.parse(JSON.stringify(b.i)), id: stUid() } }));
  for (const b of fresh) if (b.md && !st.doc.media[b.i.m]) st.doc.media[b.i.m] = { ...b.md };
  // A camera without its clip can go anywhere; with it, both are the new ones.
  for (const b of fresh) {
    if (b.i.sync && !fresh.some((x) => x.main && x.i.m === b.i.sync.m)) b.i.lock = false;
    if (b.i.of) b.i.of = fresh[board.findIndex((x) => x.i.id === b.i.of)]?.i.id || b.i.of;
  }
  stEdit(() => {
    st.doc.items.splice(k, 0, ...fresh.filter((b) => b.main).map((b) => b.i));
    const at0 = fresh.some((b) => b.main) ? starts()[k] : t;
    st.sel.clear();
    for (const b of fresh) { if (!b.main) { b.i.at = at0 + b.off; st.doc.layers.push(b.i); } st.sel.add(b.i.id); }
    // Next to a piece of the clip it does not belong to: then it is loose.
    for (const b of fresh) if (!b.main && b.i.sync && Math.abs(tieOff(b.i)) > 1) b.i.lock = false;
  }, { ripple: true });
}
// By the moment a clip was made; what has no moment stays behind the clip before it.
const madeOf = (i) => stMedia(i)?.made;
function sorted() {
  let m = 0;
  return st.doc.items.map((i, n) => ({ i, n, m: (m = madeOf(i) ?? m), in: madeOf(i) ? val(i, "in") : 1e9 }))
    .sort((a, b) => a.m - b.m || a.in - b.in || a.n - b.n).map((x) => x.i);
}
const inOrder = () => { const v = sorted(); return v.every((i, k) => i === st.doc.items[k]); };
function stSort() {
  stEdit(() => { st.doc.items = sorted(); }, { ripple: true });
  moSay(T("All clips are in the order they were made."));
}
function addMain(m, t = st.t, len, also) {
  const md = st.doc.media[m], i = { id: stUid(), m, in: 0, len: len || (md.kind === "image" ? 4 * FPS : Math.max(6, Math.floor(md.dur * FPS))) }, k = cutNear(t);
  stEdit(() => { st.doc.items.splice(k, 0, i); st.sel.clear(); st.sel.add(i.id); st.cut = null; also?.(i); }, { ripple: true });
  stSeek(starts()[k]); tlShow(st.t);
  return i;
}
function addLayer(l, t = st.t, lane) {
  const n = { id: stUid(), at: Math.round(t), lane: lane ?? 0, ...l };
  stEdit(() => { if (lane == null && l.lane == null) trackPlace(n); st.doc.layers.push(n); st.sel.clear(); st.sel.add(n.id); st.cut = null; });
  tlShow(n.at);
  return n;
}
function mediaLayer(m, t, lane) {
  const md = st.doc.media[m];
  if (md.kind === "audio") return addLayer({ m, in: 0, len: Math.floor(md.dur * FPS), fout: 60 }, t, lane);
  return addLayer({ m, in: 0, len: md.kind === "image" ? 3 * FPS : Math.floor(md.dur * FPS), s: .4, fin: 10, fout: 10 }, t, lane);
}
/** Where this clip is in the video's media; put there when it is new. */
async function mediaOf(c) {
  let m = c.id && Object.keys(st.doc.media).find((k) => st.doc.media[k].clip === c.id);
  if (!m) {
    const doc = st.doc, p = await probeClip(c).catch((e) => (say(e), null));
    if (!p || st.doc !== doc) return null;
    // One of your own is known by its whole path, as Rust gives it.
    m = c.own && Object.keys(doc.media).find((k) => doc.media[k].own && doc.media[k].path === p.path);
    if (!m) { m = stUid(); doc.media[m] = p; }
  }
  if (c.id && !st.doc.known.includes(c.id)) st.doc.known.push(c.id);
  return m;
}
async function addClip(c, t = st.t) {
  const m = await mediaOf(c);
  if (!m) return;
  // Not twice by accident: the same clip again is only shown.
  const had = st.doc.items.find((i) => i.m === m);
  if (had) { select(had.id); stSeek(starts()[st.doc.items.indexOf(had)]); tlShow(st.t); return moSay(T("This clip is already in your video.")); }
  const own = c.own && st.doc.media[m].own_cam, cam = own || await probeCam(c);
  if (own) c = { ...c, camera_path: own.path, camera: own };
  if (st.doc) addMain(m, t, undefined, (i) => putCamera(c, i, cam));
}
// The friend's camera with the clip: a layer of its own over it, in the corner, to move freely.
const probeCam = (c) => (c.camera_path ? invoke("project_probe", { path: c.camera_path }).catch((e) => (uiLog("camera: " + e), null)) : null);
function putCamera(c, i, p) {   // inside the edit that puts the clip there, so Undo takes both away
  if (!p) return;
  const off = Math.round((c.camera.offset - val(i, "in")) * FPS), skip = Math.max(0, -off), wait = Math.max(0, off);
  const len = Math.min(Math.floor(p.dur * FPS) - skip, i.len - wait);
  if (len < 6) return;
  const m = Object.keys(st.doc.media).find((k) => st.doc.media[k].camera_of && st.doc.media[k].path === c.camera_path) || stUid(), l = { id: stUid(), at: starts()[st.doc.items.indexOf(i)] + wait, lane: 0, m, in: skip / FPS, len };   // `in` is in seconds, the rest in frames
  st.doc.media[m] = { path: c.camera_path, kind: "video", ...p, camera_of: c.id || c.path, name: c.own ? T("Your camera") : TF("Camera of {name}", { name: c.who }) };
  trackPlace(l);
  st.doc.layers.push(l);
  tieTo(l, i);
  frameStart(l);
  camCorner(l);
  const p0 = c.camera.at;   // where the quick editor had it: left, top and width as a part of the picture
  if (p0 && !wait && i.fin) l.fin = i.fin;   // it fades with the clip, as in the quick editor
  if (p0 && i.fout && wait + len >= i.len) l.fout = i.fout;
  if (p0) camAt(l, p0);
}
function camAt(l, p) { l.s = 1; l.s = p.w * st.doc.w / rectOf(l).w; const r = rectOf(l); l.x = p.x + r.w / 2 / st.doc.w; l.y = p.y + r.h / 2 / st.doc.h; }
async function importFiles(sound) {
  try {
    const v = await invoke("project_import", { id: st.id, sound });
    if (!v?.length || !st.doc) return;
    // One after the other, and one step of Undo.
    const steps = st.undo.length;
    let t = st.t;
    for (const m of v) { const k = stUid(); st.doc.media[k] = { ...m, added: true }; t += mediaLayer(k, t).len; }
    st.undo.length = Math.min(st.undo.length, steps + 1);
    stTab(st.tab, true);
  } catch (err) { say(err); }
}
const transPlace = (id) => { const k = st.doc.items.findIndex((i) => i.id === id); return k > 0 ? k : 0; };

// ---------- keys ----------
addEventListener("keydown", (e) => {
  if (!stOpen() || $("view-studio").classList.contains("hidden") || settingsOpen() || !$("st-ex").classList.contains("hidden")) return;
  const typing = e.target.closest?.("input:not([type=range]), textarea, [contenteditable]"), c = e.ctrlKey || e.metaKey, k = e.key.toLowerCase();
  if (typing) { if (e.key === "Escape") { e.target.blur(); e.stopImmediatePropagation(); } return; }
  const go = (f) => { e.preventDefault(); e.stopImmediatePropagation(); f(); };
  if (e.key === "Escape") return go(() => (document.querySelector(".share-menu:not(.closing)") ? closeShare() : st.sel.size || st.cut ? select(null) : studioClose()));
  if (c && k === "z") return go(e.shiftKey ? stRedo : stUndo);
  if (c && k === "y") return go(stRedo);
  if (c && k === "c") return go(() => stCopy(false));
  if (c && k === "x") return go(() => stCopy(true));
  if (c && k === "v") return go(stPaste);
  if (c && k === "b") return go(stSplit);
  if (c && k === "a") return go(() => { st.doc.items.concat(st.doc.layers).forEach((i) => st.sel.add(i.id)); st.cut = null; tlMarks(); stButtons(); inspect(); });
  if (c || e.altKey) return;
  if (e.key === " ") return go(() => (st.playing ? stPause() : stPlay()));
  if (e.key === "Delete" || e.key === "Backspace") return go(stDelete);
  if (k === "s") return go(stSplit);
  if (k === "t") return go(fxPress);
  if (k === "q") return go(() => stTrimTo(true));
  if (k === "w") return go(() => stTrimTo(false));
  if (e.key === "ArrowLeft" || e.key === "ArrowRight") return go(() => { stPause(); stSeek(st.t + (e.key === "ArrowLeft" ? -1 : 1) * (e.shiftKey ? FPS : 1)); tlShow(st.t); });
  if (e.key === "Home") return go(() => { stSeek(0); tlShow(0); });
  if (e.key === "End") return go(() => { stSeek(total()); tlShow(st.t); });
  if (k === "+" || k === "=") return go(() => tlZoom(1.4));
  if (k === "-") return go(() => tlZoom(1 / 1.4));
}, true);

// ---------- the buttons around it ----------
for (const [id, k] of [["st-split", "split"], ["st-copy", "copy"], ["st-sort", "order"], ["st-out", "minus"], ["st-in", "plus"]]) $(id).insertAdjacentHTML("afterbegin", ico(k)); // keeps the text node, so i18n can still translate it
$("st-del").insertAdjacentHTML("afterbegin", TRASH);
$("st-back").onclick = () => studioClose();
function stBack() {
  $("st-back").lastElementChild.textContent = editorOn() ? T("Months") : T("Clips");
  $("st-back").title = editorOn() ? T("Back to the months (Esc)") : T("Back to the clips (Esc)");
}
I18N.onLang(stBack);
$("st-undo").onclick = stUndo; $("st-redo").onclick = stRedo;
$("st-split").onclick = stSplit; $("st-del").onclick = stDelete; $("st-copy").onclick = () => { stCopy(false); stPaste(); };
$("st-sort").onclick = stSort;
$("st-play").onclick = () => { st.stopAt = null; st.playing ? stPause() : stPlay(); };
$("st-prev-f").onclick = () => { stPause(); stSeek(st.t - 1); }; $("st-next-f").onclick = () => { stPause(); stSeek(st.t + 1); };
$("st-full").onclick = () => (document.fullscreenElement ? document.exitFullscreen() : $("st-stage").requestFullscreen()).catch(() => {});
$("st-in").onclick = () => tlZoom(1.4); $("st-out").onclick = () => tlZoom(1 / 1.4); $("st-fit").onclick = () => tlFit(true);
$("st-name").onchange = () => { st.doc.name = $("st-name").value.trim() || st.doc.name; $("st-name").value = st.doc.name; stSave(); };
$("st-name").onkeydown = (e) => { if (e.key === "Enter") e.target.blur(); };
function stMenu(anchor, opts, title) {
  closeShare();
  const menu = mk("div", "share-menu mo-menu");
  if (title) menu.append(mk("div", "share-head", title));
  for (const o of opts) {
    if (o.line) menu.append(mk("i", "menu-line"));
    const b = mk("button", "share-opt" + (o.danger ? " danger-opt" : "")), s = mk("span");
    s.append(mk("b", "", o.label)); if (o.sub) s.append(mk("small", "", o.sub));
    b.append(s);
    if (o.hold) holdTo(b, () => { closeShare(); o.click(); }); else b.onclick = (e) => { e.stopPropagation(); closeShare(); o.click(); };
    menu.append(b);
  }
  document.body.append(menu);
  const r = anchor.getBoundingClientRect(), m = menu.getBoundingClientRect();
  menu.style.top = `${clamp(r.bottom + 4, 4, innerHeight - m.height - 4)}px`; menu.style.left = `${Math.max(12, r.right - m.width)}px`;
}
$("st-more").onclick = (e) => { e.stopPropagation(); const a = e.currentTarget; stMenu(a, [
  { label: T("Older versions"), sub: T("Go back to how the video was before."), click: () => versionsMenu(a) },
  { label: T("Make a copy"), sub: T("Try something without changing this one."), click: async () => {
    try { await camClose(); await stSaveNow(); const id = await invoke("project_copy", { id: st.id, name: TF("{name} (copy)", { name: st.doc.name }) }); stClosePlayer(); st.doc = null; await studioOpen(id, ""); moSay(T("This is the copy.")); } catch (err) { say(err); }
  } },
  { label: T("Save as one file"), sub: T("With all clips in it, for another PC or to keep."), click: async () => {
    try { await stSaveNow(); if (await invoke("project_pack", { id: st.id })) moSay(T("The project file is ready.")); } catch (err) { say(err); }
  } },
  ...(st.doc.month ? [] : [{ label: T("Shape of the picture"), sub: T("Clips always fit in it, with black bars if needed."), any: true, click: () => stMenu(a, shapeOpts((w, h) => { Object.assign(st.doc, { w, h }); textCache.clear(); stSave(); dispatchEvent(new Event("resize")); stDraw(); inspect(); }, st.doc)) }]),
  ...pnMenu(),
  { label: T("Delete this video"), sub: T("Hold the button. Your clips stay."), danger: true, hold: true, click: async () => { const id = st.id; await camClose(); clearTimeout(saveTimer); st.saveState = ""; if (saving) await saving; stClosePlayer(); st.doc = null; await invoke("project_delete", { id }).catch(say); stHome(); } },
]); };
async function versionsMenu(anchor) {
  const v = await invoke("project_versions", { id: st.id }).catch(() => []);
  if (!v?.length) return moSay(T("There are no older versions yet."));
  stMenu(anchor, v.slice(0, 10).map((at) => ({ label: fmtWhen(at), click: async () => {
    try {
      const old = await invoke("project_version", { id: st.id, at });
      stEdit(() => { st.doc.items = old.items; st.doc.layers = old.layers || []; tmKept(TM.keep.map((k) => old[k])); Object.assign(st.doc.media, { ...old.media, ...st.doc.media }); st.sel.clear(); });
      moSay(TF("This is how it was on {when}. Ctrl+Z goes back.", { when: fmtWhen(at) }));
    } catch (err) { say(err); }
  } })));
}

// ---------- exporting ----------
let exFile = null;
function exShow(step) {
  $("st-ex").classList.remove("hidden");
  for (const e of document.querySelectorAll("#st-ex [data-step]")) e.classList.toggle("hidden", e.dataset.step !== step);
}
function exHide() {
  const v = $("st-ex"), d = $("st-ex-v");
  dropMedia(d); d.dropped = false;
  if (!motionOk()) return v.classList.add("hidden");
  v.classList.add("closing");
  setTimeout(() => { v.classList.add("hidden"); v.classList.remove("closing"); }, 160);
}
$("st-export").onclick = () => {
  stPause();
  const gone = st.doc.items.concat(st.doc.layers).filter((i) => stMedia(i)?.gone).length;
  if (gone) return moSay(TP(gone, "{n} clip can't be found any more. It is marked red on the timeline.", "{n} clips can't be found any more. They are marked red on the timeline."));
  const small = Math.round(st.doc.w / st.doc.h * 1080 / 2) * 2;
  $("ex-big").textContent = TF("For YouTube: {size}, 60 frames a second.", { size: `${st.doc.w}×${st.doc.h}` });
  $("ex-small").textContent = TF("{size}. Handy for a quick look.", { size: `${small}×1080` });
  $("ex-small-row").classList.toggle("hidden", st.doc.h <= 1080);
  if (st.doc.h <= 1080) document.querySelector("input[name=ex-size][value='0']").checked = true;
  $("ex-len").textContent = stTime(total()); $("ex-name").textContent = st.doc.name;
  exShow("ask"); tmRun("ask");
  $("ex-go").focus();
};
$("ex-cancel").onclick = $("ex-again").onclick = exHide;
// The texts and frames as pictures: what you see is what is exported.
async function drawnExport(data, go = () => true) {
  for (const l of data.layers) if (!go()) return; else if (!l.m) { const t = drawText(l); l.png = [await invoke("project_text", { id: st.id, layer: l.id, png: t.canvas.toDataURL("image/png") }), t.x, t.y]; } else await frameExport(l);
}
// The picture at the line as a screenshot, made like the video itself.
let stShooting = false;
async function stShot() {
  if (stShooting || !st.doc || !total()) return;
  const id = st.id, here = () => st.doc && st.id === id, t = clamp(Math.floor(st.t + 1e-6), 0, total() - 1);
  stShooting = true; stButtons();
  snapFlash($("st-frame"));
  try {
    await loadFonts();
    if (!here()) return;
    const data = tmExport(JSON.parse(JSON.stringify(st.doc)), 90);   // not cut to the chosen piece
    data.layers = data.layers.filter((l) => !isSound(l) && l.at <= t && t < l.at + l.len);
    await drawnExport(data, here);
    if (!here()) return;   // another video was opened: its size and texts are not these
    const file = await invoke("project_frame", { data, time: t }), pic = new Image();   // "clip-saved" shows the message
    pic.src = convertFileSrc(file);
    pic.decode().then(() => { if (here()) snapFly($("st-frame"), $("st-shot"), pic, pic.naturalWidth, pic.naturalHeight); }, () => {});
  } catch (err) { if (here()) say(TF("Could not save the frame: {error}", { error: err })); }
  finally { stShooting = false; if (st.doc) stButtons(); }
}
$("st-shot").onclick = stShot;
$("ex-go").onclick = async () => {
  exShow("busy"); exPct(0); exStopped = false;
  try {
    await loadFonts();
    // The volumes first: after tmExport the clips aren't those of the video any more.
    const doc = JSON.parse(JSON.stringify(st.doc));
    await auExport(doc);
    const data = tmExport(doc);
    await drawnExport(data);
    await stSaveNow();
    if (exStopped) throw "";   // nothing ran yet that the app could stop
    exFile = await invoke("project_export", { id: st.id, data, height: +document.querySelector("input[name=ex-size]:checked").value });
    exShow("done"); tmRun("done");
    const v = $("st-ex-v"); v.removeAttribute("poster"); v.src = videoSrc(exFile);
    // A video that fades in starts black: show a picture from a second in until it plays.
    const file = exFile;
    invoke("clip_thumb", { path: file }).then(([jpg]) => { if (exFile === file) v.poster = convertFileSrc(jpg); }, () => {});
    exFriends();
  } catch (err) { exHide(); if (err) say(err); else moSay(T("Exporting stopped.")); }
};
const exPct = (p) => { $("ex-bar").style.width = p + "%"; $("ex-pct").textContent = p + "%"; };
listen("project-packing", () => moSay(T("Busy with the project file. With many clips this takes a while.")));
$("mo-open").onclick = async (e) => {
  const b = e.currentTarget; b.disabled = true;
  try { const id = await invoke("project_unpack"); if (id) await studioOpen(id, ""); } catch (err) { say(err); }
  b.disabled = false;
};
listen("project-progress", (e) => exPct(e.payload));
let exStopped = false;
$("ex-stop").onclick = () => { exStopped = true; invoke("project_export_stop"); };
$("ex-show").onclick = () => invoke("project_reveal", { path: exFile }).catch(say);

I18N.onLang(() => { if (st.doc) { stTab(st.tab, true); stRefresh(false); savedText(); } });
