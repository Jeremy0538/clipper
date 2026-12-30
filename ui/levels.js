// Three editors in one: Basic, Normal and Advanced. They work on the same video; a lower one only
// shows less. Chosen in Settings → Editor: Basic opens a clip in the quick editor, the others here.
// This file decides what is hidden, the other files don't know about it.
// It is loaded first, because its keys have to be asked before those of the editor.
const LV = {
  now: Math.min(3, Math.max(1, +(localStorage.getItem("clipper-editor") || localStorage.getItem("clipper-editor-level")) || 1)), was: 0,
  names: [], about: [],
  // ---- from which editor on something is there. 2 = Normal, 3 = Advanced; what isn't here is in all three.
  // Written as in the code, in English. A text that doesn't exist (yet) does no harm.
  tabs: { text: 2, photos: 2, camera: 2, effects: 2 },
  text: {
    2: ["Zoom", "Zoom in here", "Speed", "Fade", "Picture", "Effects", "More: size, place, crop", "Volume per sound", "Look", "Font", "Place", "Next to the clip", "Lay it over the clips", "Make it a piece of its own",
      "Music softer while you talk", "Older versions", "Make a copy", "Copy / paste", "Cut before / after the line", "Start / end of a piece", "Start a chapter", "End the chapter", "2:Text"],
    3: ["Slow moment here", "This moment", "Freeze the picture at the line", "Frozen picture", "While zoomed in", "What you set now", "How close at the end", "Direction", "cut:Color", "Take turns with my last ones",
      "Put it under the T key", "This one is under the T key", "Dark edges", "Film bars", "Mirror", "Shake at the line", "Make a part softer or louder", "Remove all points",
      "Drag the line on the clip. Double-click it for a point, double-click a point to remove it.", "Volume per kind", "Loosen the sound from the clip", "Put the sound back in the clip",
      "Give settings to other clips", "Choose another moment", "Switch off, but keep it", "Switch on", "Play around the line", "Back, stop, forward; again is faster", "Magnet on / off", "Switch off / on"],
  },
  keys: { 2: "ctrl+a ctrl+c ctrl+x ctrl+v ctrl+d i o m arrowup arrowdown shift+arrowup shift+arrowdown", 3: "j k l / n d alt+v alt+arrowleft alt+arrowright alt+shift+arrowleft alt+shift+arrowright" },
  trans: ["fade", "black", "blur", "cover", "wipe"],   // in Basic
  help: {
    2: "versions copy panels rightclick regain dup many speed range swap zoom zoomset bars size crop photo photopiece photolong place see stickers text textlook font subs musicpart soundfade apart duck voice sounds translen fade transblock look hide camera camplace camoff camwrong check chapters gif textgone",
    3: "jkl overview magnet pastelook slip slowhere clipoff zoommove soundline fadegrip meter kinds loosen transdir transkey shake mirror freeze backwards moving track part",
  },
};
const lvAt = (list, x) => (list[3].includes(x) ? 3 : list[2].includes(x) ? 2 : 1);
const lvWords = (o) => ({ 2: o[2].split(" "), 3: o[3].split(" ") });
LV.keys = lvWords(LV.keys); LV.help = lvWords(LV.help);

// ---------- keys ----------
const lvBusy = () => typeof st === "object" && st.doc && !$("view-studio").classList.contains("hidden") && !settingsOpen() && $("st-ex").classList.contains("hidden");
addEventListener("keydown", (e) => {
  if (LV.now === 3 || !lvBusy() || e.target.closest?.("input:not([type=range]), textarea, [contenteditable]") || document.querySelector(".share-menu:not(.closing)")) return;
  const at = lvAt(LV.keys, [(e.ctrlKey || e.metaKey) && "ctrl", e.altKey && "alt", e.shiftKey && "shift", e.key.toLowerCase()].filter(Boolean).join("+"));
  if (at <= LV.now) return;
  e.preventDefault(); e.stopImmediatePropagation();
  if (!e.repeat) moSay(TF("This key works in the editor {name}. Choose it in Settings.", { name: T(LV.names[at - 1]) }));
}, true);

addEventListener("DOMContentLoaded", () => {
  LV.names = [K("Basic"), K("Normal"), K("Advanced")];
  LV.about = [K("Cut a clip, or put clips together"), K("Also text, photos, zoom and effects"), K("Everything")];
  const view = $("view-studio"), boxes = [$("st-panel"), $("st-inspect")];
  // ---------- what is in the panels ----------
  // By the text on it, so a new block or button needs one word in the table and nothing else.
  let words = null;
  const level = (text, where) => {
    if (!words) { words = new Map(); for (const n of [2, 3]) for (const x of LV.text[n]) { const [, w, en] = /^(?:(cut|2):)?(.*)$/s.exec(x); words.set((w === "cut" ? "cut:" : w ? "h2:" : "") + T(en), n); } }
    const t = (text || "").trim();
    return words.get(`${where}:${t}`) || words.get(t) || 1;
  };
  I18N.onLang(() => { words = null; });
  const own = (e) => (e.firstChild?.nodeType === 3 ? e.firstChild.data : e.textContent);
  function sift(box) {
    const cut = box.id === "st-inspect" && st.cut ? "cut" : "", now = LV.now, need = [];
    const hide = (e, at) => { const off = at > now; if (off) need.push(at); e.classList.toggle("lv-off", off); return off; };
    for (const e of box.querySelectorAll(".lv-off")) e.classList.remove("lv-off");
    for (const e of box.querySelectorAll(".st-block")) { const h = e.querySelector(":scope > h3"); if (h) hide(e, level(own(h))); }
    for (const e of box.querySelectorAll("button:not(.lv-more), p.hint, .keys dl > div")) if (!e.closest(".lv-off, .hp, .st-chips")) hide(e, level(own(e.querySelector("dt") || e), cut));
    for (const e of box.querySelectorAll("details.st-more")) hide(e, level(own(e.querySelector("summary"))));
    for (const e of box.querySelectorAll(".st-row")) { const s = e.querySelector(":scope > span"); if (s && !e.closest(".lv-off")) hide(e, level(own(s), cut)); }
    // The transitions: tiles on the left, and chips on the right where that has no room.
    for (const e of box.querySelectorAll(".fx-tile")) hide(e, !e.dataset.fx || LV.trans.includes(e.dataset.fx) ? 1 : 2);
    if (typeof FX === "object") box.querySelectorAll(".fx-narrow .st-chips button").forEach((e, n) => hide(e, !n || LV.trans.includes(Object.keys(FX)[n - 1]) ? 1 : 2));
    // Text on its own: nothing of it is in Basic.
    const h2 = box.querySelector(":scope > h2");
    if (h2 && !cut && level(own(h2), "h2") > now) for (const e of box.querySelectorAll(":scope > textarea")) hide(e, 2);
    // A heading or a group with nothing under it goes too.
    for (const g of box.querySelectorAll(".fx-grid, .keys dl")) { const none = ![...g.children].some((e) => !e.classList.contains("lv-off")); for (const e of g.matches("dl") ? [g.parentNode] : [g, g.previousElementSibling]) e?.classList.toggle("lv-off", none); }
    for (const b of box.querySelectorAll(".st-block")) if (!b.classList.contains("lv-off") && b.querySelector(".lv-off") && [...b.children].every((e) => e.tagName === "H3" || e.classList.contains("lv-off"))) b.classList.add("lv-off");
    if (box.id === "st-panel" && st.tab === "help" && LV.hidHelp) need.push(now + 1);
    // Only when it changes: others look at this box too, and would answer each other for ever.
    const old = box.querySelector(":scope > .lv-more"), at = Math.min(...need), text = need.length ? TF("More in {name}", { name: T(LV.names[at - 1]) }) : "";
    if (old && old.textContent === text) return;
    old?.remove();
    if (!text) return;
    const b = mk("button", "lv-more", text);
    b.type = "button"; b.title = T("Choose it in Settings. Your video stays the same."); b.onclick = lvSettings;
    box.append(b);
  }
  const redo = () => { if (st.doc) for (const b of boxes) sift(b); };
  for (const b of boxes) {
    const o = new MutationObserver(() => { if (st.doc) { sift(b); o.takeRecords(); } });
    o.observe(b, { childList: true, subtree: true });
  }

  // ---------- menus ----------
  const fits = (o) => !o || o.any || level(o.label) <= LV.now;
  const trim = (v) => v.filter(fits).filter((o, n, a) => o || (n && a[n - 1] && a.slice(n).some(Boolean)));
  if (typeof tmMenu === "function") { const was = tmMenu; window.tmMenu = (x, y, rows, title) => (LV.now > 1 ? was(x, y, trim(rows), title) : closeShare()); }
  const menu = stMenu; window.stMenu = (a, opts) => menu(a, opts.filter(fits));

  // ---------- the timeline ----------
  if (typeof TM === "object") {
    // Rolling a cut and choosing another moment are drags of the Advanced editor.
    TM.down.unshift((e) => LV.now < 3 && e.button === 0 && (!!e.target.closest(".tl-cut") && !e.target.closest(".tl-side") || (e.altKey && !!e.target.closest(".tl-c"))));
    const loose = TM.loose;   // the magnet has no button there, so it is on
    TM.loose = () => (LV.now < 3 && typeof tmMagnet === "boolean" && !tmMagnet ? false : loose());
  }

  // ---------- choosing, in Settings ----------
  $("opt-level").onchange = (e) => { lvSet(+e.target.value); settingsDirtyCheck(); };
  function lvSettings() {
    stPause(); openEditorSettings().then(() => $("opt-level").focus());
  }
  function show() {
    const pick = $("opt-level");
    pick.replaceChildren(...LV.names.map((n, k) => new Option(T(n), k + 1)));
    pick.value = LV.now; $("opt-level-hint").textContent = T(LV.about[LV.now - 1]);
    for (const n of [1, 2, 3]) view.classList.toggle("lv-" + n, LV.now === n);
    for (const b of $("st-tabs").children) b.classList.toggle("lv-off", (LV.tabs[b.dataset.tab] || 1) > LV.now);
    if (typeof stFitTools === "function") requestAnimationFrame(stFitTools);   // layout-bars.js: other buttons, other room
    // Help only tells about what is there (help.js keeps in `ok` whether a topic can be shown).
    LV.hidHelp = false;
    if (typeof HP_TOPICS === "object") for (const t of HP_TOPICS) { const off = lvAt(LV.help, t.id) > LV.now; if (off) LV.hidHelp = true; if (off) t.ok = false; else if (t.lv) delete t.ok; t.lv = off; }
  }
  // What the video holds that a lower editor doesn't show.
  function used() {
    const { items, layers, marks } = st.doc, v = [...items, ...layers];
    if (v.some((i) => i.slow?.length || i.still || i.off || i.vp?.length || i.zooms?.some((z) => z.to) || i.fx?.shakes?.length)) return 3;
    return marks?.length || v.some((i) => i.zooms?.length || val(i, "speed") !== 1 || i.fx || i.tv) || layers.some((l) => !l.m || !isSound(l)) ? 2 : 1;
  }
  window.lvSet = (n) => {
    if (n === LV.now) return;
    LV.now = n; localStorage.setItem("clipper-editor", n);
    closeShare(); show();
    if (!st.doc) return;
    for (const f of typeof TM === "object" ? TM.esc : []) if (n < 3 && f()) break;   // a brush or a slip that is still on
    stTab((LV.tabs[st.tab] || 1) > n ? "clips" : st.tab, true); inspect(); redo();
  };
  /** Settings closed: what is open goes on in the editor that was chosen. */
  window.lvApply = async () => {
    const was = LV.was || LV.now, n = LV.now;
    LV.was = 0;
    if (was === n || editorOn()) return;
    if (!st.doc) { if (n > 1 && ed.info && !$("view-editor").classList.contains("hidden")) await ownFromQuick(); return; }
    const has = n < was ? used() : 0, stays = () => has > n && moSay(TF("Nothing is lost. What you made in {name} stays in your video.", { name: T(LV.names[has - 1]) }));
    if (n > 1) return stays();
    if (!ownQuickParts()) return moSay(T("Basic opens one clip at a time. This video has more in it, so it stays here."));
    if (await ownToQuick()) stays();
  };
  // The group's editor had every tool before this choice was there.
  window.lvFirst = () => { if (editorOn() && !localStorage.getItem("clipper-editor") && !localStorage.getItem("clipper-editor-level")) lvSet(3); };
  const open = studioOpen;
  window.studioOpen = async (...a) => { lvFirst(); const r = await open(...a); if (st.doc && (LV.tabs[st.tab] || 1) > LV.now) stTab("clips", true); return r; };
  I18N.onLang(show); show();
});
