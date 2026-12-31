// Two editors in one: Simple and Advanced (the names of the Settings views). They work on the same video;
// Simple only shows less. Chosen in Settings → Editor: Simple opens a clip in the quick editor, Advanced here.
// This file decides what is hidden, the other files don't know about it.
// It is loaded first, because its keys have to be asked before those of the editor.
const LV = {
  // Before 0.10.0-test.24 there were three (2 = Normal, 3 = Advanced): both are Advanced now.
  now: Math.min(2, Math.max(1, +(localStorage.getItem("clipper-editor") || localStorage.getItem("clipper-editor-level")) || 1)), was: 0,
  names: [], about: [],
  // ---- what is only in Advanced; what isn't here is in both.
  // Written as in the code, in English. A text that doesn't exist (yet) does no harm.
  tabs: ["text", "photos", "camera", "effects"],
  text: ["Zoom", "Zoom in here", "Speed", "Fade", "Picture", "Effects", "More: size, place, crop", "Volume per sound", "Look", "Font", "Place", "Next to the clip", "Put above the clips", "Put between the clips",
      "Music softer while you talk", "Older versions", "Make a copy", "Copy / paste", "Cut before / after the playhead", "Start / end of a piece", "Start a chapter", "End the chapter", "2:Text",
      "Slow moment here", "This moment", "Freeze frame here", "Freeze frame", "While zoomed in", "Set", "How close at the end", "Direction", "cut:Color", "Alternate my last ones",
      "Put it under the T key", "This one is under the T key", "Dark edges", "Film bars", "Mirror", "Shake at this moment", "Make a part softer or louder", "Remove all points",
      "Drag the line on the clip. Double-click it for a point, double-click a point to remove it.", "Volume per kind", "Loosen the sound from the clip", "Put the sound back in the clip",
      "Give settings to other clips", "Choose another moment", "Switch off, but keep it", "Switch on", "Play around the playhead", "Back, stop, forward; again is faster", "Magnet on / off", "Switch off / on"],
  keys: "ctrl+a ctrl+c ctrl+x ctrl+v ctrl+d i o m arrowup arrowdown shift+arrowup shift+arrowdown j k l / n d alt+v alt+arrowleft alt+arrowright alt+shift+arrowleft alt+shift+arrowright".split(" "),
  trans: ["fade", "black", "blur", "cover", "wipe"],   // in Simple
  help: "versions copy panels rightclick regain dup many speed range swap zoom zoomset bars size crop photo photopiece photolong place see stickers text textlook font subs musicpart soundfade apart duck voice sounds translen fade transblock look hide camera camplace camoff camwrong check chapters gif textgone jkl overview magnet pastelook slip slowhere clipoff zoommove soundline fadegrip meter kinds loosen transdir transkey shake mirror freeze backwards moving track rows part".split(" "),
};
const lvHides = (list, x) => LV.now === 1 && list.includes(x);

// ---------- keys ----------
const lvBusy = () => typeof st === "object" && st.doc && !$("view-studio").classList.contains("hidden") && !settingsOpen() && $("st-ex").classList.contains("hidden");
addEventListener("keydown", (e) => {
  if (LV.now === 2 || !lvBusy() || e.target.closest?.("input:not([type=range]), textarea, [contenteditable]") || document.querySelector(".share-menu:not(.closing)")) return;
  if (!lvHides(LV.keys, [(e.ctrlKey || e.metaKey) && "ctrl", e.altKey && "alt", e.shiftKey && "shift", e.key.toLowerCase()].filter(Boolean).join("+"))) return;
  e.preventDefault(); e.stopImmediatePropagation();
  if (!e.repeat) moSay(TF("This key works in the editor {name}. Choose it in Settings.", { name: T(LV.names[1]) }));
}, true);

addEventListener("DOMContentLoaded", () => {
  LV.names = [K("Simple"), K("Advanced")];
  LV.about = [K("Cut a clip, or put clips together"), K("Everything, also text, photos, zoom and effects")];
  const view = $("view-studio"), boxes = [$("st-panel"), $("st-inspect")];
  // ---------- what is in the panels ----------
  // By the text on it, so a new block or button needs one word in the table and nothing else.
  let words = null;
  const only = (text, where) => {   // only in Advanced?
    if (!words) { words = new Set(); for (const x of LV.text) { const [, w, en] = /^(?:(cut|2):)?(.*)$/s.exec(x); words.add((w === "cut" ? "cut:" : w ? "h2:" : "") + T(en)); } }
    const t = (text || "").trim();
    return words.has(`${where}:${t}`) || words.has(t);
  };
  I18N.onLang(() => { words = null; });
  const own = (e) => (e.firstChild?.nodeType === 3 ? e.firstChild.data : e.textContent);
  function sift(box) {
    const cut = box.id === "st-inspect" && st.cut ? "cut" : ""; let more = false;
    const hide = (e, adv) => { const off = adv && LV.now === 1; more ||= off; e.classList.toggle("lv-off", off); };
    for (const e of box.querySelectorAll(".lv-off")) e.classList.remove("lv-off");
    for (const e of box.querySelectorAll(".st-block")) { const h = e.querySelector(":scope > h3"); if (h) hide(e, only(own(h))); }
    for (const e of box.querySelectorAll("button:not(.lv-more), p.hint, .keys dl > div")) if (!e.closest(".lv-off, .hp, .st-chips")) hide(e, only(own(e.querySelector("dt") || e), cut));
    for (const e of box.querySelectorAll("details.st-more")) hide(e, only(own(e.querySelector("summary"))));
    for (const e of box.querySelectorAll(".st-row")) { const s = e.querySelector(":scope > span"); if (s && !e.closest(".lv-off")) hide(e, only(own(s), cut)); }
    // The transitions: tiles on the left, and chips on the right where that has no room.
    for (const e of box.querySelectorAll(".fx-tile")) hide(e, !!e.dataset.fx && !LV.trans.includes(e.dataset.fx));
    if (typeof FX === "object") box.querySelectorAll(".fx-narrow .st-chips button").forEach((e, n) => hide(e, n > 0 && !LV.trans.includes(Object.keys(FX)[n - 1])));
    // Text on its own: nothing of it is in Simple.
    const h2 = box.querySelector(":scope > h2");
    if (h2 && !cut && only(own(h2), "h2")) for (const e of box.querySelectorAll(":scope > textarea")) hide(e, true);
    // A heading or a group with nothing under it goes too.
    for (const g of box.querySelectorAll(".fx-grid, .keys dl")) { const none = ![...g.children].some((e) => !e.classList.contains("lv-off")); for (const e of g.matches("dl") ? [g.parentNode] : [g, g.previousElementSibling]) e?.classList.toggle("lv-off", none); }
    for (const b of box.querySelectorAll(".st-block")) if (!b.classList.contains("lv-off") && b.querySelector(".lv-off") && [...b.children].every((e) => e.tagName === "H3" || e.classList.contains("lv-off"))) b.classList.add("lv-off");
    if (box.id === "st-panel" && st.tab === "help" && LV.hidHelp) more = true;
    // Only when it changes: others look at this box too, and would answer each other for ever.
    const old = box.querySelector(":scope > .lv-more"), text = more ? TF("More in {name}", { name: T(LV.names[1]) }) : "";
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
  const fits = (o) => !o || o.any || LV.now === 2 || !only(o.label);
  const trim = (v) => v.filter(fits).filter((o, n, a) => o || (n && a[n - 1] && a.slice(n).some(Boolean)));
  if (typeof tmMenu === "function") { const was = tmMenu; window.tmMenu = (x, y, rows, title) => (LV.now > 1 ? was(x, y, trim(rows), title) : closeShare()); }
  const menu = stMenu; window.stMenu = (a, opts, title) => menu(a, opts.filter(fits), title);

  // ---------- the timeline ----------
  if (typeof TM === "object") {
    // Rolling a cut and choosing another moment are drags of the Advanced editor.
    TM.down.unshift((e) => LV.now < 2 && e.button === 0 && (!!e.target.closest(".tl-cut") && !e.target.closest(".tl-side") || (e.altKey && !!e.target.closest(".tl-c"))));
    const loose = TM.loose;   // the magnet has no button there, so it is on
    TM.loose = () => (LV.now < 2 && typeof tmMagnet === "boolean" && !tmMagnet ? false : loose());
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
    for (const n of [1, 2]) view.classList.toggle("lv-" + n, LV.now === n);
    for (const b of $("st-tabs").children) b.classList.toggle("lv-off", lvHides(LV.tabs, b.dataset.tab));
    if (typeof stFitTools === "function") requestAnimationFrame(stFitTools);   // layout-bars.js: other buttons, other room
    // Help only tells about what is there (help.js keeps in `ok` whether a topic can be shown).
    LV.hidHelp = false;
    if (typeof HP_TOPICS === "object") for (const t of HP_TOPICS) { const off = lvHides(LV.help, t.id); if (off) { LV.hidHelp = true; t.ok = false; } else if (t.lv) delete t.ok; t.lv = off; }
  }
  // What the video holds that Simple doesn't show.
  function used() {
    const { items, layers, marks } = st.doc, v = [...items, ...layers];
    return marks?.length || v.some((i) => i.slow?.length || i.still || i.off || i.vp?.length || i.zooms?.length || val(i, "speed") !== 1 || i.fx || i.tv) || layers.some((l) => !l.m || !isSound(l));
  }
  window.lvSet = (n) => {
    if (n === LV.now) return;
    LV.now = n; localStorage.setItem("clipper-editor", n);
    closeShare(); show();
    if (!st.doc) return;
    for (const f of typeof TM === "object" ? TM.esc : []) if (n < 2 && f()) break;   // a brush or a slip that is still on
    stTab(lvHides(LV.tabs, st.tab) ? "clips" : st.tab, true); inspect(); redo();
  };
  /** Settings closed: what is open goes on in the editor that was chosen. */
  window.lvApply = async () => {
    const was = LV.was || LV.now, n = LV.now;
    LV.was = 0;
    if (was === n || editorOn()) return;
    if (!st.doc) { if (n > 1 && ed.info && !$("view-editor").classList.contains("hidden")) await ownFromQuick(); return; }
    if (n > 1) return;
    const has = used(), stays = () => has && moSay(TF("Nothing is lost. What you made in {name} stays in your video.", { name: T(LV.names[1]) }));
    if (!ownQuickParts()) return moSay(T("Simple opens one clip at a time. This video has more in it, so it stays here."));
    if (await ownToQuick()) stays();
  };
  // The group's editor had every tool before this choice was there.
  const chosen = () => localStorage.getItem("clipper-editor") || localStorage.getItem("clipper-editor-level");
  window.lvFirst = () => { if (editorOn() && !chosen()) lvSet(2); };
  /** The first time a clip or a video opens: which editor? Escape is Simple, as it was. */
  function first() {
    lvFirst();
    if (editorOn() || chosen()) return;
    const box = $("lv-ask"), buttons = [...box.querySelectorAll("button")];
    return new Promise((done) => {
      const pick = (n) => { box.classList.add("hidden"); lvSet(n); localStorage.setItem("clipper-editor", n); done(); };
      for (const b of buttons) b.onclick = () => pick(+b.dataset.lv);
      box.onkeydown = (e) => {   // the library's keys stay out of it
        e.stopPropagation();
        if (e.key === "Escape") pick(1);
        if (e.key === "Tab") { e.preventDefault(); buttons.find((b) => b !== document.activeElement).focus(); }
      };
      box.classList.remove("hidden"); buttons[0].focus({ preventScroll: true });
    });
  }
  const clip = openClip;
  window.openClip = async (c) => { await first(); return clip(c); };
  const open = studioOpen;
  window.studioOpen = async (...a) => { await first(); const r = await open(...a); if (st.doc && lvHides(LV.tabs, st.tab)) stTab("clips", true); return r; };
  I18N.onLang(show); show();
});
