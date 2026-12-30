// Editor mode (0.10): the months. Friends' clips come in by themselves (inbox.rs); every month
// is one big block, and inside a month the clips are in the order they were made.
// Also the switch between clipper and editor (settings.editor_mode).
const mo = { data: null, videos: [], month: null, who: "", unused: false, list: [], playing: -1, again: 0 };
const editorOn = () => !!settings?.editor_mode;
const homeView = () => (editorOn() ? "months" : "clips");
const isoMonth = (secs) => { const d = new Date(secs * 1000); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}`; };
const monthOf = (c) => c.file.slice(0, 7);
const moTitle = (m) => { const t = monthName(m); return t[0].toUpperCase() + t.slice(1); };
const mk = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
const MO_PLAY = '<svg class="ico" viewBox="0 0 24 24"><path d="M8 5.5v13l10.5-6.5L8 5.5Z"/></svg>';

// ---------- clipper or editor ----------
function editorSync() {
  const on = editorOn(), was = document.body.classList.contains("editor-mode");
  document.body.classList.toggle("editor-mode", on);
  document.querySelector(".tab.home").dataset.view = homeView();
  if (on !== was && settings.setup_done && !document.body.classList.contains("in-setup")) goHome();
  if (on || settings.receive_clips) moLoad();
}
function goHome() {
  if (ed.info) closeEditor();
  for (const v of document.querySelectorAll(".view:not(#view-settings)")) v.classList.toggle("hidden", v.id !== "view-" + homeView());
}

// Messages: the bottom bar isn't there in editor mode, so they float where it was.
let moMsgTimer = 0;
function moSay(t) {
  const m = $("mo-msg");
  clearTimeout(moMsgTimer);
  m.textContent = t || "";
  m.classList.toggle("open", !!t);
  if (t) moMsgTimer = setTimeout(() => m.classList.remove("open"), Math.min(7000, 2200 + 45 * t.length));
}

// ---------- loading ----------
let moLoading = false;
async function moLoad() {
  if (moLoading) { mo.again = 1; return; }
  moLoading = true;
  try {
    [mo.data, mo.videos] = await Promise.all([invoke("inbox_state"), invoke("project_list").then((v) => v || [])]);
    if (typeof st !== "undefined" && st.doc) { if (await takeNew() && st.fresh.size) moSay(T("New clips came in. They are on the timeline, with an orange edge.")); if (st.doc && st.tab === "clips") stTab("clips", true); }
    moDraw();
  } catch (err) { uiLog("inbox: " + err); }
  moLoading = false;
  if (mo.again) { mo.again = 0; moLoad(); }
}
listen("inbox", (e) => {
  // Only progress: one line changes, nothing is drawn again.
  if (e.payload && mo.data) return invoke("inbox_state").then((d) => { mo.data.coming = d.coming; moComing(); }).catch(() => {});
  thumbsOff = false;   // ffmpeg may have come in
  if (editorOn() || settings?.receive_clips) moLoad();
});

const moClips = () => (mo.data?.clips || []).filter((c) => !UNDO.holds(c.path));
function moDraw() {
  if (!mo.data) return;
  moAsk();
  moComing();
  friendsDraw();
  $("mo-full").classList.toggle("hidden", !mo.data.full);
  // In and out of a month: pushed sideways, like the setup guide's pages.
  const was = $("mo-in").classList.contains("hidden") ? null : 1, on = mo.month ? 1 : null;
  $("mo-home").classList.toggle("hidden", !!mo.month);
  $("mo-in").classList.toggle("hidden", !mo.month);
  mo.month ? moMonth() : moHome();
  if (was !== on && $("mo-home").dataset.drawn) slideIn(on ? $("mo-in") : $("mo-home"), on ? 1 : -1);
  $("mo-home").dataset.drawn = 1;
}

// Friends who want to send: calm, at the top, until answered.
function moAsk() {
  const asking = mo.data.friends.filter((f) => f.state === "asking"), is = JSON.stringify([asking.map((f) => [f.id, f.name, f.needs]), I18N.lang()]);
  if (is === moAsk.is) return;   // the editor may be typing in it
  moAsk.is = is;
  $("mo-ask").replaceChildren(...asking.map((f) => {
    const row = mk("div", "mo-ask"), no = mk("button", "", T("Don't allow")), c = checkField(f);
    const text = mk("div");
    text.append(mk("b", "", TF("{name} wants to send you clips", { name: f.name })), c.hint);
    no.onclick = async () => { no.disabled = true; await invoke("inbox_friend", { id: f.id, allow: false }).catch(say); moLoad(); };
    row.append(text, c.box, no, c.yes);
    return row;
  }));
}
// The second step: the friend's Clipper shows six digits, and the editor types them in here.
function checkField(f) {
  const box = mk("input", "check-in"), yes = mk("button", "primary", T("Allow")), old = f.needs === "old";
  const hint = mk("small", "", old ? TF("{name} has an older Clipper. They have to update it first.", { name: f.name })
    : TF("Ask {name} for the 6 digits in their Clipper, for example while you are calling. Type them here.", { name: f.name }));
  Object.assign(box, { type: "text", inputMode: "numeric", maxLength: 7, autocomplete: "off", placeholder: "000 000", hidden: old });
  box.setAttribute("aria-label", T("The 6 digits"));
  const digits = () => box.value.replace(/\D/g, "").slice(0, 6), sync = () => { yes.disabled = old || digits().length < 6; };
  box.oninput = () => { const d = digits(); box.value = d.length > 3 ? d.slice(0, 3) + " " + d.slice(3) : d; sync(); };
  box.onkeydown = (e) => { if (e.key === "Enter" && !yes.disabled) yes.click(); };
  yes.onclick = async () => {
    yes.disabled = true;
    try { await invoke("inbox_friend", { id: f.id, allow: true, code: digits() }); moLoad(); }
    catch (err) { hint.textContent = String(err); hint.classList.add("wrong"); box.value = ""; box.focus(); }
  };
  sync();
  return { box, yes, hint };
}
function moComing() {
  const c = mo.data?.coming || [], line = $("mo-coming");
  line.classList.toggle("on", c.length > 0);
  if (!c.length) return;
  const pct = Math.floor(100 * c.reduce((a, x) => a + x.got, 0) / Math.max(1, c.reduce((a, x) => a + x.size, 0)));
  line.textContent = c.length === 1 ? TF("{name} is sending a clip of {game}: {pct}%", { name: c[0].who, game: c[0].game, pct })
    : TF("{n} clips are coming in: {pct}%", { n: c.length, pct });
}

// ---------- all months ----------
function moHome() {
  const months = new Map(), clips = moClips();
  for (const c of clips) (months.get(monthOf(c)) || months.set(monthOf(c), []).get(monthOf(c))).push(c);
  // This month is always there, also while it is empty.
  const now = isoMonth(Date.now() / 1000);
  if (clips.length && !months.has(now)) months.set(now, []);
  $("mo-empty").classList.toggle("hidden", clips.length > 0);
  moNext(now, months);
  $("mo-code").textContent = mo.data.code;
  moOthers();
  $("mo-months").replaceChildren(...[...months.keys()].sort().reverse().map((m) => moBlock(m, months.get(m), m === now)));
}
// New: not seen yet and not in a video either.
const clipNew = (c) => !c.seen && !c.used;
function moBlock(m, list, current) {
  const b = mk("button", "mo-block" + (current ? " now" : "") + (list.length ? "" : " none"));
  b.type = "button";
  const fresh = list.filter(clipNew).length, used = list.filter((c) => c.used).length;
  const head = mk("div", "mo-b-text"), pics = mk("div", "mo-pics");
  if (current) head.append(mk("span", "mo-now", T("This month")));
  head.append(mk("h2", "", moTitle(m)));
  head.append(mk("div", "mo-count", list.length ? TP(list.length, "{n} clip", "{n} clips") : T("No clips yet. They come in by themselves.")));
  const tags = mk("div", "mo-tags");
  if (fresh) tags.append(mk("span", "mo-tag new", TF("{n} new", { n: fresh })));
  const video = mo.videos.find((v) => v.id === m);
  if (video) { tags.append(vidTag(video)); b.oncontextmenu = (e) => vidMenu(e, video); }
  if (used) tags.append(mk("span", "mo-tag", TF("{n} already used", { n: used })));
  if (list.length) tags.append(mk("span", "mo-who", [...new Set(list.map((c) => c.who))].join(", ")));
  head.append(tags);
  // The newest pictures, the new ones first.
  for (const c of [...list].sort((a, z) => clipNew(z) - clipNew(a) || z.made - a.made).slice(0, 4)) pics.append(moThumb(c, false));
  b.append(head, pics);
  b.disabled = !list.length;
  b.onclick = () => { Object.assign(mo, { month: m, who: "", unused: false }); moDraw(); $("view-months").scrollTop = 0; $("mo-back").focus({ preventScroll: true }); };
  return b;
}
function moThumb(c, card) {
  const t = mk("div", "thumb");
  t.innerHTML = "<img alt=''><span class='dur'></span>";
  const key = c.key || c.id;
  Object.assign(t.dataset, { src: videoSrc(c.path), path: c.path, key });
  t.querySelector(".dur").textContent = c.duration > 0 ? fmtClock(c.duration) : "";
  const memo = thumbMemo.get(c.path);
  if (memo?.key === key) showThumb(t, memo); else lazy.observe(t);
  if (card) { t.addEventListener("mouseenter", () => startHover(t)); t.addEventListener("mouseleave", stopHover); }
  return t;
}

// ---------- one month ----------
function moMonth() {
  const all = moClips().filter((c) => monthOf(c) === mo.month).sort((a, z) => a.made - z.made);
  if (!all.length) { mo.month = null; return moDraw(); }
  const people = [...new Set(all.map((c) => c.who))].sort();
  if (mo.who && !people.includes(mo.who)) mo.who = "";
  mo.list = all.filter((c) => (!mo.who || c.who === mo.who) && (!mo.unused || !c.used));
  $("mo-title").textContent = moTitle(mo.month);
  const v = mo.videos.find((x) => x.id === mo.month), left = v && all.filter((c) => !v.clips.includes(c.id)).length;
  $("mo-make-t").textContent = v ? T("Go on with the video") : T("Make the video");
  $("mo-make-s").textContent = !v ? TP(all.length, "{n} clip is ready", "{n} clips are ready") : left ? TP(left, "{n} clip isn't in it yet", "{n} clips aren't in it yet") : TF("Last changed {when}", { when: fmtWhen(v.modified) });
  $("mo-n").textContent = TP(mo.list.length, "{n} clip", "{n} clips");
  const chip = (text, on, click) => { const b = mk("button", "mo-chip" + (on ? " on" : ""), text); b.setAttribute("aria-pressed", String(on)); b.onclick = () => { click(); moMonth(); }; return b; };
  const chips = [chip(T("Everyone"), !mo.who, () => (mo.who = ""))];
  for (const p of people) chips.push(chip(p, mo.who === p, () => (mo.who = p)));
  if (people.length < 2) chips.length = 0;
  if (all.some((c) => c.used)) chips.push(chip(T("Not used yet"), mo.unused, () => (mo.unused = !mo.unused)));
  $("mo-chips").replaceChildren(...chips);
  stopHover();
  // Cards that stay slide to their new place, like in the library.
  const grid = $("mo-grid"), before = grid.dataset.month === mo.month && !lbStill() ? [...grid.children].filter((e) => e.classList.contains("clip")).slice(0, 60).map((e) => ({ e, r: e.getBoundingClientRect() })) : [];
  grid.dataset.month = mo.month;
  const cards = new Map();
  for (const c of mo.list) { const key = [c.seen, c.used, c.path, I18N.lang()].join(), had = moCards.get(c.id); cards.set(c.id, had?.key === key ? had : { key, el: moCard(c) }); }
  moCards = cards;
  grid.replaceChildren(...[...cards.values()].map((x) => x.el));
  lbMoveCards(grid, before);
}
let moCards = new Map();
// What to do next, in one line and one button.
function moNext(now, months) {
  const box = $("mo-next"), days = new Date().getDate(), made = (m) => mo.videos.find((v) => v.id === m);
  // The month that is over and has no video yet, else the video last worked on.
  const past = [...months.keys()].filter((m) => m < now && months.get(m).length).sort().pop();
  const m = past && (!made(past) || days <= 14) ? past : mo.videos.find((v) => v.month)?.id || (months.get(now)?.length ? now : null);
  box.classList.toggle("hidden", !m);
  if (!m) return;
  const v = made(m), left = (months.get(m) || []).filter((c) => !v?.clips.includes(c.id)).length, text = mk("div"), go = mk("button", "primary", v ? T("Go on") : T("Make the video"));
  text.append(mk("b", "", v ? TF("Go on with the video of {month}", { month: monthName(m) }) : TF("Make the video of {month}", { month: monthName(m) })),
    mk("small", "", v ? (left ? TP(left, "{n} clip isn't in it yet", "{n} clips aren't in it yet") : TF("Last changed {when}", { when: fmtWhen(v.modified) })) : TP(left, "{n} clip is ready", "{n} clips are ready")));
  go.onclick = () => studioOpen(m, m);
  box.oncontextmenu = v ? (e) => vidMenu(e, v) : null;
  box.replaceChildren(text, go);
}
// Copies, and videos that don't belong to a month.
function moOthers() {
  const v = mo.videos.filter((x) => !x.month), list = $("mo-others");
  $("mo-others-h").classList.toggle("hidden", !v.length);
  list.replaceChildren(...v.map((x) => {
    const b = mk("button", "mo-other"), s = mk("span");
    s.append(mk("b", "", x.name), mk("small", "", TF("Last changed {when}", { when: fmtWhen(x.modified) })));
    b.append(s, vidTag(x), mk("span", "mo-n", stTime(x.len))); b.onclick = () => studioOpen(x.id, "");
    const row = mk("div", "mo-row"), more = mk("button", "icon iconbtn");
    more.innerHTML = $("st-more").innerHTML; more.title = T("More"); more.setAttribute("aria-label", T("More")); more.setAttribute("aria-haspopup", "menu");
    more.onclick = (e) => { e.stopPropagation(); vidMenu(e, x, more); };
    row.oncontextmenu = (e) => vidMenu(e, x);
    row.append(b, more);
    return row;
  }));
}
function moCard(c) {
  const el = mk("div", "clip"), thumb = moThumb(c, true), meta = mk("div", "meta"), box = mk("div"), row = mk("div", "name-row");
  el.dataset.path = c.path;
  const icon = mo.data.icons[c.game] || folderIcon(c.game);
  row.append(iconImg(icon, "clip-icon"), mk("div", "name", c.game));
  if (clipNew(c)) row.append(mk("span", "mo-tag new", T("New")));
  else if (c.used) row.append(mk("span", "mo-tag", T("Used")));
  const sub = mk("div", "sub", `${c.who} · ${fmtWhen(c.made)}`);
  if (isoMonth(c.arrived) > monthOf(c)) { sub.append(mk("span", "mo-late", " · " + T("came in later"))); sub.title = TF("Came in on {date}", { date: fmtWhen(c.arrived) }); }
  box.append(row, sub); meta.append(box);
  const act = mk("div", "actions"), play = mk("button"), show = mk("button", "iconbtn"), del = mk("button", "iconbtn trash");
  play.innerHTML = MO_PLAY; play.append(T("Play"));
  show.innerHTML = $("open-folder").innerHTML; show.title = T("Show in folder"); show.setAttribute("aria-label", T("Show in folder"));
  del.innerHTML = TRASH; del.title = T("Delete"); del.setAttribute("aria-label", T("Delete"));
  play.onclick = thumb.onclick = () => { if (!dragJustEnded()) moPlay(mo.list.findIndex((x) => x.id === c.id)); };
  show.onclick = () => invoke("reveal_clip", { path: c.path }).catch(say);
  del.onclick = (e) => { const v = mo.data.videos?.[c.id]; if (v) return moSay(TF("This clip is in the video “{name}”. Take it out there first.", { name: v })); UNDO.remove([moItem(c)], !e.detail); moDraw(); };
  act.append(play, show, mk("span", "spacer"), del);
  el.append(thumb, meta, act);
  dragHooks(thumb, el, moItem(c));
  return el;
}
// As the library's Undo and dragging know a clip; `original`: never made smaller for Discord.
const moItem = (c) => c.item || (c.item = { path: c.path, name: c.file.slice(8), folder: c.game, kind: "video", size: c.size, original: true });
// Leaving a month: what was in it is no longer new.
function moLeave() {
  const ids = moClips().filter((c) => monthOf(c) === mo.month && !c.seen).map((c) => c.id);
  mo.month = null;
  for (const c of mo.data.clips) if (ids.includes(c.id)) c.seen = true;
  if (ids.length) invoke("inbox_seen", { ids }).catch(() => {});
  moDraw();
  $("view-months").scrollTop = 0;
}
$("mo-back").onclick = moLeave;
$("mo-make").oncontextmenu = (e) => { const v = mo.videos.find((x) => x.id === mo.month); if (v) vidMenu(e, v); };
$("mo-make").onclick = () => studioOpen(mo.month, mo.month);
listen("projects", () => { if (!st.doc && editorOn()) moLoad(); });
$("mo-folder").onclick = () => invoke("inbox_open", { month: mo.month }).catch(say);
$("mo-gear").innerHTML = $("tab-settings").innerHTML;
$("mo-gear").onclick = () => $("tab-settings").click();
for (const b of document.querySelectorAll(".ed-gear")) {
  b.innerHTML = $("tab-settings").innerHTML;
  b.onclick = () => { if (st.doc) stPause(); else if (!edv.paused) togglePlay(); openSettings(); if (editorOn()) showSection("editor"); };
}
$("mo-copy").onclick = () => copyCode($("mo-copy"));
async function copyCode(btn) {
  try {
    await navigator.clipboard.writeText(mo.data.code);
    const was = T("Copy the code");
    btn.textContent = T("Copied");
    setTimeout(() => { btn.textContent = was; }, 1800);
  } catch (err) { say(T("Copying didn't work. Select the code and press Ctrl+C.")); }
}

// ---------- playing ----------
function moPlay(i) {
  const c = mo.list[i];
  if (!c) return;
  stopHover();
  mo.playing = i;
  const v = $("mo-video");
  v.src = videoSrc(c.path);
  $("mo-player").classList.remove("hidden");
  $("mo-p-name").textContent = `${c.game} · ${c.who} · ${fmtWhen(c.made)}`;
  $("mo-prev").disabled = i === 0; $("mo-p-next").disabled = i === mo.list.length - 1;
  v.play().catch(() => {});
  (v.pbFocus || (() => v.focus({ preventScroll: true })))();
}
function moStop() {
  if (mo.playing < 0) return;
  mo.playing = -1;
  const v = $("mo-video");
  v.pause(); v.removeAttribute("src"); v.load();
  const p = $("mo-player");
  if (!motionOk()) return p.classList.add("hidden");
  p.classList.add("closing");
  setTimeout(() => { p.classList.remove("closing"); if (mo.playing < 0) p.classList.add("hidden"); }, 150);
}
$("mo-close").onclick = moStop;
$("mo-prev").onclick = () => moPlay(mo.playing - 1);
$("mo-p-next").onclick = () => moPlay(mo.playing + 1);
$("mo-player").onclick = (e) => { if (e.target === $("mo-player")) moStop(); };
addEventListener("keydown", (e) => {
  if (e.key !== "Escape" || !editorOn() || settingsOpen() || st.doc) return;
  if (mo.playing >= 0) { e.stopImmediatePropagation(); moStop(); }
  else if (mo.month && !$("view-months").classList.contains("hidden") && !document.querySelector(".share-menu:not(.closing)")) moLeave();
}, true);

// ---------- switching ----------
async function setEditorMode(on, receive) {
  try {
    await invoke("set_editor_mode", { on, receive });
    if (settingsOpen()) closeSettings();
    await loadSettings();
    if (on) {
      const ok = await invoke("editor_firewall", { ask: true });
      wallShow(ok);   // not allowed: the notice above the months stays
    }
    return true;
  } catch (err) { say(err); return false; }
}
function editorMenu(anchor) {
  closeShare();
  const menu = mk("div", "share-menu mo-menu");
  const opt = (label, sub, click) => {
    const b = mk("button", "share-opt"), s = mk("span");
    s.append(mk("b", "", label), mk("small", "", sub));
    b.append(s);
    b.onclick = (e) => { e.stopPropagation(); closeShare(); click(); };
    return b;
  };
  if (editorOn()) menu.append(
    opt(T("Clip for a while"), T("Clipping, keys and your library are back. Friends' clips keep coming in."), () => setEditorMode(false, true)),
    opt(T("Stop being the editor"), T("Friends can't send you clips any more. The clips you have stay."), () => setEditorMode(false, false)));
  else menu.append(
    opt(T("Turn on editor mode"), T("Windows asks once whether Clipper may receive clips. Choose Yes."), () => setEditorMode(true, true)));
  document.body.append(menu);
  const r = anchor.getBoundingClientRect(), m = menu.getBoundingClientRect();
  menu.style.top = `${Math.max(4, r.bottom + 4 + m.height > innerHeight ? r.top - 4 - m.height : r.bottom + 4)}px`;
  menu.style.left = `${Math.max(4, r.right - m.width)}px`;
}
$("editor-switch").onclick = (e) => { e.stopPropagation(); editorMenu(e.currentTarget); };
I18N.onLang(() => { if (mo.data) moDraw(); });
window.editorReady = true;
if (settings) { editorSync(); editorPage(); }
outLoad();
