// Settings layout (0.9.0, part 9 of the redesign), loaded after main.js, which keeps the
// controls, their commands, Save/Cancel (settingsSnap) and showSection.
// - Search filters the rows of every page (row text + data-find words).
// - A reset button next to a value that differs from a new install's (`setting_defaults`).
// - Rows that only matter with another setting (data-need) fold away.
let setDefaults = null;
const SET_LAST = "clipper-set-sec";
// Editor mode hides the pages about clipping (months.css).
const lastSection = () => {
  const s = localStorage.getItem(SET_LAST) || "clipping";
  return settings?.editor_mode && ["clipping", "keys", "audio", "games", "sharing"].includes(s) ? "editor" : s;
};
const setNarrow = matchMedia("(max-width: 740px)");

I18N.onLang(() => { if (setDefaults) syncResets(settings); });

// Called by openSettings: the last page again.
function settingsViewOnOpen() {
  findClear();
  showSection(lastSection());
  if (!setDefaults) invoke("setting_defaults").then((d) => { setDefaults = d; settingsSync(settings); }).catch(() => {});
}

// Save and Cancel come up once something differs from when Settings opened, and go
// once everything is back; they are disabled at once.
function setDirty(on) {
  $("set-foot").classList.toggle("dirty", on);
  $("set-save").disabled = $("set-cancel").disabled = !on;
}

// After every change (settingsDirtyCheck, with fresh settings from Rust).
function settingsSync(s) {
  syncResets(s);
}

// ---------- reset buttons ----------
// 0 and the old 1 both mean 100 % (as in settingsDiffer).
const uiScale = (s) => (s.ui_scale === 1 ? 0 : s.ui_scale || 0);
const RESETS = [
  { ctl: "buffer-len", now: (s) => s.buffer_secs, def: (d) => d.buffer_secs, show: (v) => fmtClock(v), apply: (v) => setLen(v) },
  { ctl: "quality", now: (s) => s.quality, def: (d) => d.quality, show: (v) => [...$("quality").options].find((o) => o.value === v)?.text || v,
    apply: (v) => { $("quality").value = v; $("quality").dispatchEvent(new Event("change")); } },
  { ctl: "ui-scale", now: uiScale, def: uiScale, show: () => "100%",
    apply: (v) => { $("ui-scale").value = String(v); $("ui-scale").dispatchEvent(new Event("change")); } },
  ...Object.entries(VOLUMES).map(([ctl, key]) => ({ ctl, now: (s) => Math.round(s.audio[key] * 100), def: (d) => Math.round(d.audio[key] * 100),
    show: (v) => `${v}%`, apply: (v) => { volSet($(ctl), v); saveAudio(); } })),
  { ctl: "a-mic-boost", now: (s) => s.audio.mic_boost_db, def: (d) => d.audio.mic_boost_db, show: (v) => `+${v} dB`,
    apply: (v) => { $("a-mic-boost").value = v; $("a-mic-boost").dispatchEvent(new Event("input")); } },
];
const RESET_SVG = '<svg class="ico" viewBox="0 0 24 24"><path d="M4 12a8 8 0 1 0 2.4-5.7"/><path d="M4 4v4h4"/></svg>';
for (const r of RESETS) {
  const ctl = $(r.ctl), row = ctl.closest(".set");
  const top = [...row.children].find((c) => c.contains(ctl));
  const b = document.createElement("button");
  b.type = "button"; b.className = "reset iconbtn"; b.innerHTML = RESET_SVG; b.tabIndex = -1;
  b.onclick = () => { if (setDefaults) r.apply(r.def(setDefaults)); };
  row.insertBefore(b, top);
  r.btn = b;
}
function syncResets(s) {
  if (!s || !setDefaults) return;
  for (const r of RESETS) {
    const def = r.def(setDefaults), on = r.now(s) !== def;
    r.btn.classList.toggle("on", on);
    r.btn.tabIndex = on ? 0 : -1;
    r.btn.setAttribute("aria-hidden", String(!on));
    const t = TF("Back to {value}", { value: r.show(def) });
    r.btn.title = t; r.btn.setAttribute("aria-label", t);
  }
}

// ---------- rows that only matter with another setting ----------
// They fold away (height and fade) instead of showing as disabled.
function fold(row, show) {
  if (row.classList.contains("hidden") === !show && !row._fold) return;
  row._fold?.cancel(); row._fold = null;
  const visible = row.closest(".sec")?.offsetParent && !calm();
  if (!visible) { row.classList.toggle("hidden", !show); return; }
  row.classList.remove("hidden");
  const h = row.offsetHeight, cs = getComputedStyle(row);
  const full = { height: h + "px", opacity: 1, paddingTop: cs.paddingTop, paddingBottom: cs.paddingBottom };
  const none = { height: "0px", opacity: 0, paddingTop: "0px", paddingBottom: "0px" };
  row.style.overflow = "hidden";
  const anim = row.animate(show ? [none, full] : [full, none], { duration: 200, easing: "cubic-bezier(.2,.8,.2,1)" });
  row._fold = anim;
  anim.onfinish = () => { row._fold = null; row.style.overflow = ""; if (!show) row.classList.add("hidden"); };
}
function foldNeeds() {
  const on = { game: $("a-game-mode").value !== "off", discord: $("a-discord-enabled").checked, mic: $("a-mic-enabled").checked };
  for (const row of document.querySelectorAll("#view-settings [data-need]")) fold(row, on[row.dataset.need]);
  fold($("row-desktop"), $("a-game-mode").value === "desktop");
  fold($("row-music"), $("a-game-mode").value === "except_music");
  if (settings) fold($("toast-kinds"), !!settings.toast);
}

// ---------- search ----------
// Every page at once, only the rows that match every word; headings and groups
// without a match fold away. A page in the side bar ends the search.
function findRun() {
  const words = $("set-find").value.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return findClear(true);
  $("view-settings").classList.add("finding");
  for (const b of document.querySelectorAll(".set-nav button")) b.classList.remove("active");
  let hits = 0;
  for (const sec of document.querySelectorAll("#view-settings .sec")) {
    const title = sec.querySelector("h2")?.textContent || "";
    let n = 0;
    for (const row of sec.querySelectorAll(".set")) {
      const head = row.closest(".group")?.previousElementSibling;   // the group's heading ("Microphone")
      const text = `${title} ${head?.tagName === "H3" ? head.textContent : ""} ${row.textContent} ${row.dataset.find || ""}`.toLowerCase();
      const ok = words.every((w) => text.includes(w));
      row.classList.toggle("miss", !ok);
      if (ok && !row.classList.contains("hidden")) n++;
    }
    for (const g of sec.querySelectorAll(".group, details")) g.classList.toggle("miss", !g.querySelector(".set:not(.miss):not(.hidden)"));
    for (const h of sec.querySelectorAll("h3")) h.classList.toggle("miss", !!h.nextElementSibling?.classList.contains("miss"));
    sec.classList.toggle("hidden", !n);
    if (n) for (const d of sec.querySelectorAll("details")) d.open = true;
    hits += n;
  }
  $("set-none").classList.toggle("hidden", hits > 0);
  document.querySelector(".set-body").scrollTop = 0;
}
function findClear(keepText) {
  if (!keepText) $("set-find").value = "";
  if (!$("view-settings").classList.contains("finding")) return;
  $("view-settings").classList.remove("finding");
  for (const el of document.querySelectorAll("#view-settings .miss")) el.classList.remove("miss");
  $("set-none").classList.add("hidden");
  showSection(lastSection());
}
$("set-find").addEventListener("input", findRun);
$("set-find").addEventListener("keydown", (e) => {
  if (e.key === "Escape" && $("set-find").value) { e.stopPropagation(); findClear(); }
});
// Narrow windows: the side bar is icons only, so the search goes into the header.
function placeFind() {
  const box = $("set-find-box");
  if (setNarrow.matches) document.querySelector(".set-head .head-switch").before(box);
  else document.querySelector(".set-nav").prepend(box);
}
setNarrow.addEventListener("change", placeFind);
placeFind();

// The setup guide opened from Settings comes back here, with the same Save/Cancel.
function backToSettings() {
  $("view-settings").classList.remove("hidden", "closing");
  $("tab-settings").classList.add("active");
  meters(true);
  settingsViewOnOpen();
  settingsDirtyCheck();
}
if (settings) foldNeeds();
