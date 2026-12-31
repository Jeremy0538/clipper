// ---------- library (0.9.0): tabs, search, one Filter menu, sort, select, cards, Undo ----------
// Loaded after main.js: it uses main.js's helpers ($, invoke, T, say, clipCard's share menu …),
// and main.js only reaches what is here from inside functions (at run time).

const LB_EASE = "cubic-bezier(.2,.8,.2,1)";
const lbStill = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
const LB_ICON = {
  all: '<path d="M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z"/>',
  clip: '<circle cx="6.5" cy="6.5" r="2.5"/><circle cx="6.5" cy="17.5" r="2.5"/><path d="M8.6 8 20 18.5M8.6 16 20 5.5"/>',
  rec: '<rect x="3" y="6.5" width="12" height="11" rx="2.5"/><path d="M15 10.5 21 7.5v9l-6-3"/>',
  shot: '<rect x="3.5" y="4.5" width="17" height="15" rx="2.5"/><circle cx="9" cy="10" r="1.6"/><path d="m20.5 15.5-5-4.5-8 8.5"/>',
  find: '<circle cx="10.5" cy="10.5" r="6"/><path d="m15 15 5 5"/>',
  filter: '<path d="M4 6h16M7 12h10M10 18h4"/>',
  sort: '<path d="M8 5v14M4.5 15.5 8 19l3.5-3.5M16 19V5M12.5 8.5 16 5l3.5 3.5"/>',
  x: '<path d="M6 6l12 12M18 6 6 18"/>',
  back: '<path d="M4 10h10a5.5 5.5 0 0 1 0 11h-3M8 6l-4 4 4 4"/>',
  chev: '<path d="m6 9 6 6 6-6"/>',
};
const lbIco = (n) => `<svg class="ico" viewBox="0 0 24 24" aria-hidden="true">${LB_ICON[n]}</svg>`;
const lbLbl = (t, extra = "") => `<span class="lbl"><span><span>${TH(t)}</span>${extra}</span></span>`;
const lbNorm = (s) => String(s).toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "");

// ---- what is filtered: one group = one choice; the tab, sort and search stay when filters are cleared ----
const LB_KINDS = [["", K("All"), "all"], ["clip", K("Clips"), "clip"], ["recording", K("Recordings"), "rec"], ["screenshot", K("Screenshots"), "shot"]];
const LB_SORTS = [["newest", K("Newest")], ["oldest", K("Oldest")], ["name", K("Name")], ["longest", K("Longest")], ["largest", K("Largest")]];
const LB_EDIT = [["edited", K("Edited")], ["plain", K("Not edited")]];
// Only the sort order is remembered after closing Clipper; filters start empty.
const lbSavedSort = (() => { try { const s = localStorage.getItem("clipper-sort"); return LB_SORTS.some(([k]) => k === s) ? s : "newest"; } catch { return "newest"; } })();
const lb = { kind: "", src: "", date: "", edit: "", star: false, q: "", sort: lbSavedSort };
let libAll = [];          // the library minus what waits for Undo
const CAM_ICON = `<svg class="ico" viewBox="0 0 24 24"><rect x="3" y="6.5" width="12.5" height="11" rx="2.5"/><path d="m15.5 11 5.5-3v8l-5.5-3"/></svg>`;
let shownClips = [];      // the clips shown (the editor's ◀ ▶ and the viewer walk these)
let selecting = false, selected = [];   // selecting: the bar of the selection shows
let lbSticky = false, lbFrom = null, lbHeld = false;   // the Select button is on; the clip Shift+click counts from; Ctrl or Shift is down
const lbMeta = new Map(); // path → { kind, src, text }
const kindOf = (c) => c.kind === "image" ? "screenshot" : c.folder === "Recordings" ? "recording" : "clip";
const srcLabel = (name) => name === "Desktop" ? T("Desktop") : name;
const LB_OK = {
  kind: (c) => !lb.kind || lbMeta.get(c.path).kind === lb.kind,
  src: (c) => !lb.src || lbMeta.get(c.path).src === lb.src,
  date: (c) => dateMatch(c, lb.date),
  edit: (c) => !lb.edit || (c.kind !== "image" && !!c.edited === (lb.edit === "edited")),
  star: (c) => !lb.star || !!c.favorite,
};
// Everything that passes the search and the filters; `skip` leaves one group out (for its own counts).
function lbMatches(skip) {
  const words = lbNorm(lb.q).split(/\s+/).filter(Boolean);
  return libAll.filter((c) => Object.entries(LB_OK).every(([k, f]) => k === skip || f(c)) && words.every((w) => lbMeta.get(c.path).text.includes(w)));
}
const LB_ORDER = {
  newest: (a, b) => b.modified - a.modified,
  oldest: (a, b) => a.modified - b.modified,
  name: (a, b) => shortName(a.name).localeCompare(shortName(b.name), LOC(), { numeric: true }) || b.modified - a.modified,
  longest: (a, b) => (b.duration || 0) - (a.duration || 0) || b.modified - a.modified,
  largest: (a, b) => b.size - a.size,
};
const lbShown = () => lbMatches().sort(LB_ORDER[lb.sort]);
const lbFiltered = () => !!(lb.src || lb.date || lb.edit || lb.star);

// ---- sources, folders, names ----
// Where a clip came from. Recordings sit together in "Recordings" and are
// named "<game|app|Desktop> recording <date>"; screenshots of the desktop sit
// in "Screenshots"; everything else is in its game's or app's folder.
function sourceOf(c) {
  if (c.folder === "Desktop" || c.folder === "Screenshots") return "Desktop";
  if (c.folder === "Recordings") {
    const m = c.name.match(/^(.*?) recording\b/i);
    const who = folderName(m ? m[1] : shortName(c.name));
    return who === "Screen" ? "Desktop" : who;
  }
  return c.folder || "Clipper";
}
// The folder "Open folder" opens for the current filters (folder names on disk stay English).
function openFolderTarget() {
  if (lb.kind === "recording") return "Recordings";
  if (lb.src === "Desktop") return lb.kind === "screenshot" ? "Screenshots" : "Desktop";
  if (lb.src && lb.src !== "Clipper") return lb.src;
  return null;
}
$("open-folder").onclick = () => invoke("open_clips_folder", { folder: openFolderTarget() }).catch(say);
// Shown name of a clip: the file name without the date and time Clipper puts in
// it ("Cyberpunk 2077 2026-12-14 19-15-15" → "Cyberpunk 2077"); the date is on
// the line below. The file keeps its full name.
function shortName(name) {
  const s = name.replace(/ ?\d{4}-\d{2}-\d{2} \d{2}-\d{2}-\d{2}/, "").replace(/\s+/g, " ").trim();
  return s || name;
}
// Cards are reused while their clip is unchanged: rebuilding every card (and
// its picture) on each star, rename or saved clip was slow with many clips.
const cardCache = new Map();
const cardKey = (c) => [c.path, c.name, c.modified, c.recorded, c.edited, c.size, !!c.favorite, !!c.camera, c.folder].join("\u0001");

// ---- dates ----
const clipDate = (c) => new Date((c.recorded ?? c.modified) * 1000);
const lbIso = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
const monthKey = (d) => lbIso(d).slice(0, 7);
const monthName = (key) => { const [y, m] = key.split("-"); return new Date(+y, +m - 1, 1).toLocaleString(LOC(), { month: "long", year: "numeric" }); };
function periodStart(f) {
  const n = new Date(), d = new Date(n.getFullYear(), n.getMonth(), n.getDate());
  if (f === "week") d.setDate(d.getDate() - ((d.getDay() + 6) % 7));
  if (f === "month") d.setDate(1);
  if (f === "year") d.setMonth(0, 1);
  return d;
}
const PERIODS = [["today", K("Today")], ["week", K("This week")], ["month", K("This month")], ["year", K("This year")]];
// "r:2026-12-01:2026-12-19" = picked dates, both days included; "m:2026-12" a month; "y:2026" a year.
const dayStart = (s) => { const [y, m, d] = s.split("-").map(Number); return new Date(y, m - 1, d); };
const fmtDay = (s) => DAY(dayStart(s), { day: "numeric", month: "short", year: dayStart(s).getFullYear() === new Date().getFullYear() ? undefined : "numeric" });
function dateMatch(c, f) {
  if (!f) return true;
  const d = clipDate(c);
  if (PERIODS.some(([k]) => k === f)) return d >= periodStart(f);
  if (f.startsWith("r:")) {
    const [, a, b] = f.split(":"), end = dayStart(b); end.setDate(end.getDate() + 1);
    return d >= dayStart(a) && d < end;
  }
  if (f.startsWith("m:")) return monthKey(d) === f.slice(2);
  if (f.startsWith("y:")) return String(d.getFullYear()) === f.slice(2);
  return true;
}
function dateLabel(f) {
  const p = PERIODS.find(([k]) => k === f);
  if (p) return T(p[1]);
  if (f.startsWith("r:")) { const [, a, b] = f.split(":"); return a === b ? fmtDay(a) : `${fmtDay(a)} – ${fmtDay(b)}`; }
  return f.startsWith("m:") ? monthName(f.slice(2)) : f.slice(2);
}
// On a card: "20 Dec, 14:03" (the year only when it isn't this year).
function cardWhen(t) {
  const d = new Date(t * 1000);
  const day = DAY(d, { day: "numeric", month: "short", year: d.getFullYear() === new Date().getFullYear() ? undefined : "numeric" });
  return `${day}, ${d.toLocaleTimeString(LOC(), { hour: "2-digit", minute: "2-digit" })}`;
}

// ---------- the bar ----------
function lbBuild() {
  $("lib-tabs").replaceChildren(...LB_KINDS.map(([k, label, icon]) => {
    const b = document.createElement("button");
    b.dataset.k = k;
    b.innerHTML = lbIco(icon) + lbLbl(T(label), '<small class="tab-count" aria-hidden="true"></small>');
    b.title = T(label);
    b.setAttribute("aria-label", T(label));
    b.onclick = () => { lb.kind = k; lbDraw(); };
    return b;
  }));
  $("find-btn").innerHTML = lbIco("find");
  $("find-x").innerHTML = lbIco("x");
  $("filter-btn").innerHTML = lbIco("filter") + lbLbl(T("Filter")) + '<span class="badge" id="filter-n" hidden></span>';
  $("sort-btn").innerHTML = lbIco("sort") + lbLbl(T(LB_SORTS.find(([k]) => k === lb.sort)[1]));
  const opt = (g, v, label) => `<button data-g="${g}" data-v="${v}"><span>${TH(label)}</span><small></small></button>`;
  const chev = `<svg class="ico" viewBox="0 0 24 24" aria-hidden="true">${LB_ICON.chev}</svg>`;
  $("filter-pop").innerHTML = `<div class="fp-h"><b>${TH("Source")}</b><button class="clr none" id="fp-clear">${lbIco("back")}<span>${TH("Clear all")}</span></button></div>
    <div id="src-direct" class="src-grid"></div>
    <details id="src-more" hidden><summary><span>${TH("Browse sources")}</span><small id="src-picked"></small></summary>
      <input id="src-q" type="search" autocomplete="off" placeholder="${TH("Search sources")}" aria-label="${TH("Search sources")}"><div id="src-list" class="src-grid one"></div><p id="src-none" hidden>${TH("No matching sources")}</p></details>
    <b>${TH("Date")}</b>
    <div class="dates"><button class="dd" data-p="month" aria-expanded="false"><span>${TH("Month or year")}</span>${chev}</button><button class="dd" data-p="days" aria-expanded="false"><span>${TH("Pick dates")}</span>${chev}</button><button class="dd" data-p="recent" aria-expanded="false"><span>${TH("Recent")}</span>${chev}</button></div>
    <div class="fold" id="rfold"><div><div class="recent">${PERIODS.map(([k, l]) => opt("date", k, T(l))).join("")}</div></div></div>
    <div class="fold" id="cfold"><div><div class="cal-p"><div class="cal-h"><button id="cal-prev">‹</button><span class="tt"><button id="cal-m" title="${TH("Choose a month")}"></button><button id="cal-y" title="${TH("Choose a year")}"></button></span><button id="cal-next">›</button></div>
      <div class="calbox" id="cal-box"><div class="cal" id="cal-w">${[TH("Mo"), TH("Tu"), TH("We"), TH("Th"), TH("Fr"), TH("Sa"), TH("Su")].map((d) => `<span>${d}</span>`).join("")}</div><div class="cal" id="cal-g"></div></div></div></div></div>
    <section class="f-other"><b>${TH("Other")}</b><div class="other-grid">${LB_EDIT.map(([k, l]) => opt("edit", k, T(l))).join("")}${opt("star", "1", T("Favorites"))}</div></section>`;
  $("sort-pop").innerHTML = LB_SORTS.map(([k, l]) => `<button data-s="${k}">${TH(l)}</button>`).join("");
  srcKey = "";
  $("fp-clear").onclick = (e) => { e.stopPropagation(); lbClearFilters(); $("filter-btn").focus({ preventScroll: true }); };
  $("src-q").oninput = lbFilterSourceNames;
  for (const b of $("filter-pop").querySelectorAll(".dd")) b.onclick = (e) => { e.stopPropagation(); calOpen(b.dataset.p); };
  $("cal-m").onclick = (e) => { e.stopPropagation(); calMode(cal.mode === "months" ? "days" : "months"); };
  $("cal-y").onclick = (e) => { e.stopPropagation(); calMode(cal.mode !== "years" ? "years" : cal.pk === "month" ? "pick" : "days"); };
  for (const [id, by] of [["cal-prev", -1], ["cal-next", 1]]) $(id).onclick = (e) => {
    e.stopPropagation();
    cal.mode === "days" ? calGo(cal.view.getFullYear(), cal.view.getMonth() + by) : calGo(cal.view.getFullYear() + by, cal.view.getMonth());
    calDraw();
  };
  $("cal-g").onmouseleave = () => { if (cal.from) { cal.hover = ""; calPaint(); } };
  $("cfold").onclick = calClick;
  lbFit.key = "";
}
const lbClearFilters = () => { lb.src = lb.date = lb.edit = ""; lb.star = false; cal.from = cal.hover = ""; lbDraw(); };

// Group options: a second click turns the choice off.
$("filter-pop").addEventListener("click", (e) => {
  const b = e.target.closest("[data-g]");
  if (!b || !$("filter-pop").contains(b)) return;
  e.stopPropagation();
  const { g, v } = b.dataset;
  cal.from = cal.hover = "";
  if (g === "star") lb.star = !lb.star;
  else lb[g] = lb[g] === v ? "" : v;
  lbDraw();
});
$("sort-pop").onclick = (e) => {
  const b = e.target.closest("[data-s]");
  if (!b) return;
  lb.sort = b.dataset.s;
  try { localStorage.setItem("clipper-sort", lb.sort); } catch {}
  $("sort-btn").querySelector(".lbl span span").textContent = T(LB_SORTS.find(([k]) => k === lb.sort)[1]);
  lbPop("");
  lbDraw();
};
// The Filter and Sort menus open under their button, right-aligned, with their own scrollbar when the window is low.
function lbPop(id) {
  for (const [p, b] of [["filter-pop", "filter-btn"], ["sort-pop", "sort-btn"]]) {
    const on = p === id && !$(p).classList.contains("open");
    if (on) {
      const r = $(b).getBoundingClientRect(), host = $("lib").getBoundingClientRect(), z = host.width / $("lib").offsetWidth || 1;
      $(p).style.top = `${(r.bottom - host.top) / z + 6}px`;
      $(p).style.maxHeight = `${Math.max(160, (innerHeight - r.bottom) / z - 90)}px`;
    }
    $(p).classList.toggle("open", on);
    $(b).setAttribute("aria-expanded", on);
  }
}
$("filter-btn").onclick = (e) => { e.stopPropagation(); lbPop("filter-pop"); };
$("sort-btn").onclick = (e) => { e.stopPropagation(); lbPop("sort-pop"); };
document.addEventListener("click", (e) => { if (!e.target.closest?.(".lib-pop")) lbPop(""); });
document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape") return;
  const b = $("filter-pop").classList.contains("open") ? $("filter-btn") : $("sort-pop").classList.contains("open") ? $("sort-btn") : null;
  if (b) { e.preventDefault(); lbPop(""); b.focus({ preventScroll: true }); }
});

// ---- search: Ctrl+F; Esc empties it, a second Esc closes it (at the narrowest step) ----
const lbCloseFind = () => { lb.q = $("find-q").value = ""; $("lib").classList.remove("searching"); lbDraw(); };
$("find-btn").onclick = () => { if (lbFit.step >= 3) $("lib").classList.add("searching"); $("find-q").focus(); };
$("find-q").oninput = () => { lb.q = $("find-q").value; lbDraw(); };
$("find-x").onclick = () => { lbCloseFind(); (lbFit.step >= 3 ? $("find-btn") : $("find-q")).focus(); };
$("find-q").onkeydown = (e) => {
  if (e.key !== "Escape") return;
  e.stopPropagation();
  if (lb.q) { lb.q = $("find-q").value = ""; lbDraw(); } else { lbCloseFind(); $("find-btn").focus(); }
};
$("find-q").onblur = () => { if (!lb.q) $("lib").classList.remove("searching"); };
document.addEventListener("keydown", (e) => {
  if (!(e.ctrlKey || e.metaKey) || e.key.toLowerCase() !== "f" || $("view-clips").classList.contains("hidden")) return;
  e.preventDefault();
  $("find-btn").click();
});

// ---- the bar stays one row: it folds labels away step by step, measured in the current language ----
// 1 the sort label, 2 the names of the other tabs, 3 the search field (an icon that opens over the tabs),
// 4 the filter label, 5 the picked tab's name too. Labels come back only with 18 px to spare.
const lbFit = { step: 0, key: "", widths: [] };
function lbWidths() {
  const bar = $("lib").querySelector(".norm");
  const key = [bar.textContent, lb.kind, $("find").classList.contains("has"), I18N.lang()].join("|");
  if (key === lbFit.key && lbFit.widths.length) return lbFit.widths;
  lbFit.key = key;
  const probe = document.createElement("div");
  probe.className = "lib lib-probe";
  probe.inert = true;
  const shell = document.createElement("div");
  shell.className = "bars";
  const copy = bar.cloneNode(true);
  for (const el of copy.querySelectorAll("[id]")) el.removeAttribute("id");
  shell.append(copy);
  probe.append(shell);
  $("lib").after(probe);
  lbFit.widths = [copy.offsetWidth];
  for (let s = 1; s <= 5; s++) { probe.classList.add("s" + s); lbFit.widths.push(copy.offsetWidth); }
  probe.remove();
  return lbFit.widths;
}
function lbFitBar() {
  const bar = $("lib").querySelector(".norm"), width = bar.clientWidth;
  if (!width) return;
  const w = lbWidths();
  while (lbFit.step < 5 && width < w[lbFit.step] + 8) lbFit.step++;
  while (lbFit.step > 0 && width >= w[lbFit.step - 1] + 18) lbFit.step--;
  for (let s = 1; s <= 5; s++) $("lib").classList.toggle("s" + s, lbFit.step >= s);
  if (lbFit.step < 3) $("lib").classList.remove("searching");
  else if (document.activeElement === $("find-q") || lb.q) $("lib").classList.add("searching");
}
new ResizeObserver(lbFitBar).observe($("lib").querySelector(".norm"));

// ---------- the Filter menu ----------
let srcKey = "";
function lbRenderSources(names) {
  const key = names.join("\u0001") + "|" + I18N.lang();
  if (key !== srcKey) {
    srcKey = key;
    const many = names.length > 5;
    $("src-more").hidden = !many;
    for (const [target, list] of [["src-direct", many ? [] : names], ["src-list", many ? names : []]]) {
      $(target).replaceChildren(...list.map((name) => {
        const b = document.createElement("button");
        b.dataset.g = "src"; b.dataset.v = name; b.title = srcLabel(name);
        const icon = iconImg(folderIcon(name), "src-icon");
        const label = document.createElement("span"); label.className = "src-name"; label.textContent = srcLabel(name);
        b.append(icon, label, document.createElement("small"));
        return b;
      }));
    }
    lbFilterSourceNames();
  }
  $("src-picked").textContent = lb.src ? srcLabel(lb.src) : "";
}
function lbFilterSourceNames() {
  const q = lbNorm($("src-q").value.trim());
  let found = false;
  for (const b of $("src-list").children) { b.hidden = !lbNorm(b.title).includes(q); found ||= !b.hidden; }
  $("src-none").hidden = found;
}

// The calendar: "Month or year" picks a whole month or year, "Pick dates" two days (in either order).
// It keeps one height (212 px) whatever it shows; the week starts on Monday.
const cal = { view: new Date(new Date().getFullYear(), new Date().getMonth(), 1), from: "", hover: "", mode: "days", pk: "" };
const calToday = () => lbIso(new Date());
function calRange() {
  if (cal.from) return [cal.from, cal.hover || cal.from].sort();
  return lb.date.startsWith("r:") ? lb.date.split(":").slice(1) : ["", ""];
}
function calPaint() {
  const [a, b] = calRange();
  for (const d of $("cal-g").querySelectorAll("[data-day]")) {
    const k = d.dataset.day;
    d.classList.toggle("in", !!a && k >= a && k <= b);
    d.classList.toggle("from", k === a);
    d.classList.toggle("to", k === b);
  }
}
function calGo(y, m) { const now = dayStart(calToday().slice(0, 7) + "-01"), v = new Date(y, m, 1); cal.view = v > now ? now : v; }
function calMode(to) {
  cal.mode = to;
  calDraw();
  if (!lbStill()) $("cal-box").animate([{ opacity: 0, transform: "scale(.97)" }, { opacity: 1, transform: "none" }], { duration: 160, easing: "ease-out" });
}
function calDraw() {
  const today = calToday(), y = cal.view.getFullYear(), m = cal.view.getMonth(), list = lbMatches("date");
  const perKey = new Map();
  for (const c of list) { const k = lbIso(clipDate(c)); for (const p of [k, k.slice(0, 7), k.slice(0, 4)]) perKey.set(p, (perKey.get(p) || 0) + 1); }
  const firstYear = Math.min(+today.slice(0, 4), ...libAll.map((c) => clipDate(c).getFullYear()));
  $("cal-m").textContent = cal.view.toLocaleDateString(LOC(), { month: "long" });
  $("cal-y").textContent = y;
  $("cal-m").setAttribute("aria-expanded", cal.mode === "months");
  $("cal-y").setAttribute("aria-expanded", cal.mode === "years");
  $("cal-m").hidden = cal.pk === "month";
  $("cal-w").hidden = cal.mode !== "days";
  $("cal-g").classList.toggle("big", cal.mode !== "days");
  $("cal-prev").style.visibility = $("cal-next").style.visibility = cal.mode === "years" ? "hidden" : "";
  $("cal-prev").setAttribute("aria-label", cal.mode === "days" ? T("Previous month") : T("Previous year"));
  $("cal-next").setAttribute("aria-label", cal.mode === "days" ? T("Next month") : T("Next year"));
  $("cal-prev").disabled = cal.mode !== "days" && y <= firstYear;
  $("cal-next").disabled = cal.mode === "days" ? lbIso(new Date(y, m + 1, 1)) > today : y >= +today.slice(0, 4);
  const cell = (text, k, off) => {
    const b = document.createElement("button"), n = perKey.get(k) || 0;
    b.textContent = text; b.disabled = off;
    if (n) { b.classList.add("has"); b.title = TP(n, "{n} item", "{n} items"); }
    return b;
  };
  let cells;
  if (cal.mode === "pick") {
    const pb = (text, f, k, off) => {
      const b = document.createElement("button"), n = perKey.get(k) || 0, s = document.createElement("span"), q = document.createElement("small");
      s.textContent = text; q.textContent = n || "";
      b.append(s, q); b.dataset.v = f; b.disabled = off;
      b.classList.toggle("empty", !n); b.classList.toggle("now", lb.date === f); b.setAttribute("aria-pressed", lb.date === f);
      return b;
    };
    cells = [pb(TF("All of {year}", { year: y }), "y:" + y, String(y), false), ...Array.from({ length: 12 }, (_, i) => {
      const k = lbIso(new Date(y, i, 1)).slice(0, 7);
      return pb(new Date(y, i, 1).toLocaleDateString(LOC(), { month: "short" }), "m:" + k, k, k > today.slice(0, 7));
    })];
    cells[0].classList.add("all");
  } else if (cal.mode === "days") {
    const lead = (cal.view.getDay() + 6) % 7, n = new Date(y, m + 1, 0).getDate();
    cells = Array.from({ length: 42 }, (_, i) => {
      const d = i - lead + 1;
      if (d < 1 || d > n) return document.createElement("span");
      const k = lbIso(new Date(y, m, d)), b = cell(d, k, k > today);
      b.dataset.day = k;
      b.classList.toggle("today", k === today);
      b.onmouseenter = () => { if (cal.from) { cal.hover = k; calPaint(); } };
      return b;
    });
  } else if (cal.mode === "months") {
    cells = Array.from({ length: 12 }, (_, i) => {
      const k = lbIso(new Date(y, i, 1)).slice(0, 7), b = cell(new Date(y, i, 1).toLocaleDateString(LOC(), { month: "short" }), k, k > today.slice(0, 7));
      b.dataset.m = i; b.classList.toggle("now", i === m && !b.disabled);
      return b;
    });
  } else {
    const last = +today.slice(0, 4), first = Math.min(last, y, firstYear);
    cells = Array.from({ length: last - first + 1 }, (_, i) => {
      const b = cell(last - i, String(last - i), false);
      b.dataset.y = last - i; b.classList.toggle("now", last - i === y);
      return b;
    });
  }
  $("cal-g").replaceChildren(...cells);
  calPaint();
}
function calClick(e) {
  e.stopPropagation();
  const b = e.target.closest("button");
  if (!b || b.closest(".cal-h")) return;
  if (b.dataset.v) { lb.date = lb.date === b.dataset.v ? "" : b.dataset.v; return lbDraw(); }
  if (b.dataset.y) { calGo(+b.dataset.y, cal.view.getMonth()); return calMode(cal.pk === "month" ? "pick" : "months"); }
  if (b.dataset.m) { calGo(cal.view.getFullYear(), +b.dataset.m); return calMode("days"); }
  const k = b.dataset.day;
  if (!k) return;
  if (!cal.from) { cal.from = cal.hover = k; return calPaint(); }
  const [a, z] = [cal.from, k].sort();
  cal.from = cal.hover = "";
  lb.date = `r:${a}:${z}`;
  lbDraw();
}
// One part folds open under the three date buttons at a time.
function calOpen(which) {
  cal.pk = cal.pk === which ? "" : which;
  cal.from = cal.hover = "";
  $("cfold").classList.toggle("open", cal.pk === "month" || cal.pk === "days");
  $("rfold").classList.toggle("open", cal.pk === "recent");
  for (const b of $("filter-pop").querySelectorAll(".dd")) b.setAttribute("aria-expanded", b.dataset.p === cal.pk);
  if (!cal.pk || cal.pk === "recent") return;
  cal.mode = cal.pk === "month" ? "pick" : "days";
  const f = lb.date, k = f.startsWith("r:") ? f.slice(2, 9) : f.startsWith("m:") ? f.slice(2) : f.startsWith("y:") ? f.slice(2) + (cal.pk === "month" ? "-01" : "-12") : "";
  if (k) calGo(+k.slice(0, 4), +k.slice(5) - 1);
  calDraw();
  setTimeout(() => $("filter-pop").scrollTo({ top: $("cfold").offsetTop - 44, behavior: lbStill() ? "auto" : "smooth" }), 240);
}

// ---------- the labels under the bar (one per active filter) ----------
// Kept and updated, so the ones behind a removed label slide to the left. Too narrow? First the
// game's label keeps only its icon, then Clear all does, and only then labels get dots.
function lbFitChips() {
  const a = $("act-row"), cut = () => [...a.querySelectorAll(".fchip:not(.off) .fl")].some((e) => e.scrollWidth > e.clientWidth + 1);
  a.classList.remove("ico", "slim");
  if (cut()) a.classList.add("ico");
  if (cut()) a.classList.add("slim");
}
new ResizeObserver(lbFitChips).observe($("act"));
function lbDrawChips(act) {
  const row = $("act"), open = row.dataset.open === "1";
  $("fp-clear").classList.toggle("none", !act.length);
  row.inert = !act.length;
  row.dataset.open = act.length ? "1" : "";
  $("act-row").classList.toggle("open", !!act.length);
  if (!act.length) return;   // the whole row closes with the labels still in it
  if (!open) row.replaceChildren();
  const left = (e) => e.getBoundingClientRect().left, z = row.getBoundingClientRect().width / row.offsetWidth || 1;
  const had = [...row.children].filter((e) => !e.classList.contains("off")), from = new Map(had.map((e) => [e, left(e)])), box = left(row);
  const chips = new Map(had.filter((e) => e.dataset.g).map((e) => [e.dataset.g, e])), keep = new Set(act.map((a) => a[0]));
  for (const [g, e] of chips) if (!keep.has(g)) {
    const i = had.indexOf(e), w = e.offsetWidth, y = e.offsetTop;
    if (document.activeElement === e) (had[i + 1] || had[i - 1])?.focus({ preventScroll: true });
    if (lbStill()) { e.remove(); continue; }
    e.classList.add("off"); e.inert = true;
    e.style.cssText = `left:${(from.get(e) - box) / z}px;top:${y}px;width:${w}px`;
    e.animate([{ opacity: 1, transform: "none" }, { opacity: 0, transform: "scale(.9)" }], { duration: 130, easing: "ease-out", fill: "forwards" }).onfinish = () => e.remove();
  }
  let clear = had.find((e) => e.classList.contains("clr"));
  if (!clear) {
    clear = document.createElement("button");
    clear.className = "clr";
    clear.innerHTML = lbIco("back") + `<span>${TH("Clear all")}</span>`;
    clear.onclick = lbClearFilters;
    row.append(clear);
  }
  clear.title = T("Clear all"); clear.setAttribute("aria-label", T("Clear all"));
  let next = clear;   // only new labels are inserted: moving one would drop its focus and animation
  for (const [g, t, icon] of [...act].reverse()) {
    let b = chips.get(g);
    if (!b) {
      b = document.createElement("button");
      b.className = "fchip" + (g === "src" ? " src-chip" : "");
      b.dataset.g = g;
      b.innerHTML = `<span class="fl"></span>${lbIco("x")}`;
      b.onclick = () => { if (g === "star") lb.star = false; else lb[g] = ""; lbDraw(); };
    }
    if (b.dataset.t !== t) {
      b.dataset.t = t;
      b.querySelector(".fl").textContent = t;
      b.querySelector(".fi")?.remove();
      if (icon) { const i = iconImg(icon, "fi"); b.prepend(i); }
      b.setAttribute("aria-label", TF("Remove filter {name}", { name: t }));
      b.title = TF("Remove filter {name}", { name: t });
      b.style.flexShrink = Math.max(1, t.length - 8) ** 2;
    }
    if (!b.parentNode) next.before(b);
    next = b;
  }
  lbFitChips();
  if (open) for (const e of row.children) {
    if (e.classList.contains("off")) continue;
    if (!from.has(e)) { if (!lbStill()) e.animate([{ opacity: 0, transform: "scale(.9)" }, { opacity: 1, transform: "none" }], { duration: 180, easing: LB_EASE }); continue; }
    const d = (from.get(e) - left(e)) / z;
    if (Math.abs(d) > .5 && !lbStill()) e.animate([{ transform: `translateX(${d}px)` }, { transform: "none" }], { duration: 220, easing: LB_EASE });
  }
}

// ---------- draw: counts, menus, labels, then the cards ----------
let lbDrawFrame = 0;
function lbDraw() {
  if (lbDrawFrame) return;
  lbDrawFrame = requestAnimationFrame(() => { lbDrawFrame = 0; lbDrawNow(); });
}
function lbDrawNow() {
  // Tabs: each kind's count under the search and the filters, whatever tab is picked.
  const avail = lbMatches("kind"), counts = { "": avail.length, clip: 0, recording: 0, screenshot: 0 };
  for (const c of avail) counts[lbMeta.get(c.path).kind]++;
  for (const b of $("lib-tabs").children) {
    const on = b.dataset.k === lb.kind;
    b.classList.toggle("on", on);
    b.setAttribute("aria-pressed", on);
    put(b.querySelector(".tab-count"), String(counts[b.dataset.k]));
    b.title = `${T(LB_KINDS.find(([k]) => k === b.dataset.k)[1])} (${counts[b.dataset.k]})`;
  }
  // Sources: every game, app and the desktop the library has, by name.
  const names = [...new Set(libAll.map((c) => lbMeta.get(c.path).src))].sort((a, b) => srcLabel(a).localeCompare(srcLabel(b), LOC(), { numeric: true }));
  if (lb.src && !names.includes(lb.src)) lb.src = "";
  lbRenderSources(names);
  for (const b of $("filter-pop").querySelectorAll("[data-g]")) {
    const { g, v } = b.dataset, on = g === "star" ? lb.star : lb[g] === v;
    const n = lbMatches(g).filter((c) => g === "src" ? lbMeta.get(c.path).src === v : g === "date" ? dateMatch(c, v)
      : g === "star" ? c.favorite : c.kind !== "image" && !!c.edited === (v === "edited")).length;
    b.classList.toggle("on", on); b.classList.toggle("empty", !n); b.setAttribute("aria-pressed", on);
    put(b.querySelector("small"), String(n));
  }
  // The date buttons show what was picked with them.
  const recent = PERIODS.find(([k]) => k === lb.date);
  for (const b of $("filter-pop").querySelectorAll(".dd")) {
    const p = b.dataset.p, on = p === "recent" ? !!recent : p === "month" ? /^[my]:/.test(lb.date) : lb.date.startsWith("r:");
    const base = p === "recent" ? T("Recent") : p === "month" ? T("Month or year") : T("Pick dates");
    b.classList.toggle("on", on);
    put(b.firstElementChild, on ? dateLabel(lb.date) : base);
  }
  if ($("cfold").classList.contains("open")) calDraw();
  for (const b of $("sort-pop").children) b.classList.toggle("on", b.dataset.s === lb.sort);
  $("find").classList.toggle("has", !!lb.q);
  const act = [lb.src && ["src", srcLabel(lb.src), folderIcon(lb.src)], lb.date && ["date", dateLabel(lb.date)],
    lb.edit && ["edit", T(LB_EDIT.find(([k]) => k === lb.edit)[1])], lb.star && ["star", T("Favorites")]].filter(Boolean);
  $("filter-n").hidden = !act.length;
  put($("filter-n"), String(act.length));
  lbDrawChips(act);
  lbFitBar();
  lbCards(lbShown());
}

// Summary above the bar: what is shown, with its size.
function lbSummary(list) {
  const total = $("clip-count"), target = openFolderTarget();
  $("open-folder").title = target ? TF("Open the {folder} folder", { folder: target }) : T("Open the clips folder");
  if (!libAll.length) {
    total.textContent = TF("No clips yet: start a game and press {key}", { key: keyName(settings?.hotkey_label) || T("Save clip") });
    return;
  }
  total.textContent = `${TP(list.length, "{n} item", "{n} items")} · ${fmtSize(list.reduce((n, c) => n + c.size, 0))}`;
}
// Nothing to show: say why, with the one button that helps.
function lbNone(list) {
  const box = $("lib-none");
  box.classList.toggle("hidden", !!list.length || !libAll.length);
  if (list.length || !libAll.length) return;
  const narrowed = lbFiltered() || lb.kind;
  const text = lb.q ? TF("Nothing for “{q}” here.", { q: lb.q }) : T("Nothing here with these filters.");
  const b = document.createElement("button");
  b.className = "small";
  if (lb.q && narrowed) { b.textContent = T("Search everything"); b.onclick = () => { lb.kind = ""; lbClearFilters(); }; }
  else if (lb.q) { b.textContent = T("Clear search"); b.onclick = lbCloseFind; }
  else { b.textContent = T("Clear filters"); b.onclick = () => { lb.kind = ""; lbClearFilters(); }; }
  const p = document.createElement("span"); p.textContent = text;
  box.replaceChildren(p, b);
}

// ---------- cards: reused, moved smoothly when the list changes ----------
// A card that stays slides to its new place, one that goes fades out on its old place,
// one that comes fades in. Typing in the search box doesn't animate (it would never settle).
let lbLastQ = "";
function lbCards(list) {
  shownClips = list;
  lbSummary(list);
  lbNone(list);
  $("clips").classList.toggle("by-size", lb.sort === "largest");
  const fresh = new Map();
  const cards = list.map((c) => {
    const k = cardKey(c);
    const el = cardCache.get(k) || clipCard(c);
    fresh.set(k, el);
    return el;
  });
  const inLibrary = new Set(libAll.map(cardKey));
  for (const k of [...cardCache.keys()]) if (!inLibrary.has(k)) cardCache.delete(k);
  for (const [k, el] of fresh) cardCache.set(k, el);
  const box = $("clips"), typed = lb.q !== lbLastQ;
  lbLastQ = lb.q;
  const before = typed || lbStill() || !box.offsetWidth ? [] : [...box.children].slice(0, 60).map((e) => ({ e, r: e.getBoundingClientRect() }));
  // Only insert, move or drop what changed: a card taken out and put back reloads its picture.
  cards.forEach((c, i) => { if (box.children[i] !== c) box.insertBefore(c, box.children[i] || null); });
  while (box.children.length > cards.length) box.lastElementChild.remove();
  lbMoveCards(box, before);
  if (hoverThumb && !hoverThumb.isConnected) stopHover();
  for (const v of box.querySelectorAll("video")) if (v.parked) { v.parked = false; videoQueue.push(v); }
  nextVideo();
  // Only what is shown stays picked: Delete must never take clips you can't see.
  const visible = new Set(list.map((c) => c.path));
  selected = selected.filter((p) => visible.has(p));
  syncSelection();
  lbKeepLayout();
}
function lbMoveCards(box, before) {
  if (!before.length) return;
  const top = box.getBoundingClientRect(), z = top.width / box.offsetWidth || 1, old = new Map(before.map((x) => [x.e, x.r]));
  let n = 0;
  for (const e of [...box.children].slice(0, 60)) {
    const a = old.get(e), r = e.getBoundingClientRect();
    if (a) {
      const x = (a.left - r.left) / z, y = (a.top - r.top) / z;
      if (Math.abs(x) + Math.abs(y) > 1) e.animate([{ transform: `translate(${x}px,${y}px)` }, { transform: "none" }], { duration: 240, easing: LB_EASE });
    } else e.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 220, delay: Math.min(n++, 7) * 18, easing: "ease-in-out", fill: "backwards" });
  }
  const gone = before.filter((x) => !x.e.isConnected);
  if (!gone.length) return;
  // Gone cards: a copy fades out where the card was, over the grid.
  const layer = document.createElement("div");
  layer.className = "ghosts"; layer.inert = true; layer.setAttribute("aria-hidden", "true");
  for (const { e, r } of gone) {
    const g = e.cloneNode(true);
    g.style.cssText = `left:${(r.left - top.left) / z}px;top:${(r.top - top.top) / z}px;width:${r.width / z}px;height:${r.height / z}px`;
    layer.append(g);
  }
  box.append(layer);
  layer.animate([{ opacity: 1, transform: "none" }, { opacity: 0, transform: "scale(.97)" }], { duration: 160, easing: "ease-out", fill: "forwards" }).onfinish = () => layer.remove();
}
// When the window changes the number of columns, the cards slide (and resize) to their new place.
const lbLayout = { cols: 0, at: new Map() };
const lbCols = () => getComputedStyle($("clips")).gridTemplateColumns.split(/\s+/).filter(Boolean).length;
function lbKeepLayout() {
  lbLayout.cols = lbCols();
  lbLayout.at = new Map([...$("clips").children].filter((e) => e.classList.contains("clip")).slice(0, 60)
    .map((e) => [e, { x: e.offsetLeft, y: e.offsetTop, w: e.offsetWidth, h: e.offsetHeight }]));
}
new ResizeObserver(() => {
  const box = $("clips");
  if (!box.offsetWidth) return;
  const cols = lbCols();
  if (cols !== lbLayout.cols && lbLayout.cols && !lbStill()) {
    for (const [e, a] of lbLayout.at) {
      if (!e.isConnected || !e.offsetWidth) continue;
      const x = a.x - e.offsetLeft, y = a.y - e.offsetTop, sx = a.w / e.offsetWidth, sy = a.h / e.offsetHeight;
      if (Math.abs(x) + Math.abs(y) < 1 && Math.abs(sx - 1) < .01) continue;
      e.animate([{ transformOrigin: "0 0", transform: `translate(${x}px,${y}px) scale(${sx},${sy})` }, { transformOrigin: "0 0", transform: "none" }], { duration: 220, easing: LB_EASE });
    }
  }
  lbKeepLayout();
}).observe($("clips"));

// ---------- loading the library ----------
// One load at a time; calls during a load ask for one more run afterwards, so an older answer is
// never drawn over a newer one. A filter change only redraws (refilter): no new scan of the disk.
let clipsLoading = null, clipsAgain = false, lastAll = null;
function loadClips(cached = false) {
  if (clipsLoading) { clipsAgain = clipsAgain === "fresh" || !cached ? "fresh" : "cached"; return clipsLoading; }
  clipsLoading = loadClipsNow(cached && lastAll).catch((e) => say(e)).finally(() => {
    clipsLoading = null;
    const again = clipsAgain; clipsAgain = false;
    if (again) loadClips(again === "cached");
  });
  return clipsLoading;
}
function refilter() { lbSetAll(); lbDraw(); }
async function loadClipsNow(cached = false) {
  const all = cached ? lastAll : await invoke("list_clips");
  lastAll = all;
  clipTime.clear();
  for (const c of all) clipTime.set(c.path, c.recorded ?? c.modified);
  lbSetAll();
  $("lib").classList.toggle("hidden", !all.length);
  lbDrawNow();
  loadAhead();
}
// The list the library works with: Undo's clips are left out until they are really gone or back.
function lbSetAll() {
  if (!lastAll) return;
  libAll = lastAll.filter((c) => !UNDO.holds(c.path));
  lbMeta.clear();
  for (const c of libAll) {
    const src = sourceOf(c);
    lbMeta.set(c.path, { kind: kindOf(c), src, text: lbNorm(`${shortName(c.name)} ${c.name} ${src} ${srcLabel(src)}`) });
  }
}

// ---------- select: combine (in the order clicked) or delete ----------
// Selected clips stay in the order they were clicked: that is the order Combine joins them in
// (the number on each card).
// As in Windows: Ctrl+click adds one, Shift+click takes all up to there, and the clips stay selected
// after the key is let go. A normal click then opens a clip again. Only the Select button makes
// every click select, until Done.
function syncSelection() {
  if (!selecting) lbSticky = false; else if (!lbSticky && !selected.length) selecting = false;
  lbPointer();
  $("lib").classList.toggle("selecting", selecting);
  for (const el of $("lib").querySelectorAll(".pick button")) el.tabIndex = selecting ? 0 : -1;
  for (const el of $("lib").querySelectorAll(".norm button, .norm input")) el.tabIndex = selecting ? -1 : 0;
  disarmCombine();
  put($("sel-info"), TP(selected.length, "{n} selected", "{n} selected"));
  const canCombine = selected.length >= 2 && !selected.some(isImage);
  $("sel-combine").disabled = !canCombine;
  $("sel-combine").title = canCombine ? T("Join the selected videos into one, in the order of their numbers")
    : selected.some(isImage) ? T("Screenshots can't be combined: select only videos") : T("Select two or more videos to join them into one");
  stCan("sel-delete", selected.length, "", T("Select something first"));
  stCan("sel-send", selected.length && !selected.every(isImage), "", selected.length ? T("Screenshots can't be sent: select a video too") : T("Select something first"));
  for (const el of document.querySelectorAll("#clips > .clip")) {
    const i = selected.indexOf(el.dataset.path);
    const was = el.classList.contains("selected");
    el.classList.toggle("selected", i >= 0);
    el.querySelector(".order")?.remove();
    if (i >= 0) {
      const b = document.createElement("span"); b.className = was ? "order" : "order pop"; b.textContent = i + 1;
      el.querySelector(".thumb").append(b);
    }
  }
}
const lbPointer = () => document.body.classList.toggle("selecting", lbSticky || lbHeld);
function lbToggleSelect(path) {
  lbFrom = path;
  const i = selected.indexOf(path);
  if (i >= 0) selected.splice(i, 1); else selected.push(path);
  syncSelection();
}
/** All clips from the last one you clicked up to this one; `add`: next to what was selected. */
function lbSelectTo(path, add) {
  const all = shownClips.map((c) => c.path), to = all.indexOf(path), a = all.indexOf(lbFrom), from = a < 0 ? to : a;
  if (a < 0) lbFrom = path;
  const range = all.slice(Math.min(from, to), Math.max(from, to) + 1);
  if (from > to) range.reverse();
  selected = add ? [...selected, ...range.filter((p) => !selected.includes(p))] : range;
  selecting = true; syncSelection();
}
function lbClear() { selecting = false; selected = []; syncSelection(); }
const lbHere = (e) => !$("view-clips").classList.contains("hidden") && !settingsOpen() && !viewing && !e.target.closest?.("input, textarea, select, [contenteditable]") && !document.querySelector(".share-menu:not(.closing)");
document.addEventListener("keydown", (e) => {
  if (!lbHere(e)) return;
  if (e.key === "Control" || e.key === "Shift") { lbHeld = true; return lbPointer(); }
  if (e.ctrlKey && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "a" && shownClips.length) { e.preventDefault(); stopHover(); selecting = true; $("sel-all").click(); }
  else if (e.key === "Escape" && selecting && !e.defaultPrevented) lbClear();
  else if (e.key === "Delete" && selected.length) { e.preventDefault(); $("sel-delete").click(); }
});
const lbLetGo = () => { if (lbHeld) { lbHeld = false; lbPointer(); } };
document.addEventListener("keyup", (e) => { if (!e.ctrlKey && !e.shiftKey) lbLetGo(); });
addEventListener("blur", lbLetGo);
// A click beside the clips lets go of the selection.
$("lib").addEventListener("click", (e) => { if (selecting && !lbSticky && !dragJustEnded() && !e.ctrlKey && !e.shiftKey && !e.target.closest(".clip, .bars, button, input, a, summary")) lbClear(); });
$("sel-mode").onclick = () => { selecting = lbSticky = true; lbPop(""); stopHover(); syncSelection(); $("sel-done").focus({ preventScroll: true }); };
$("sel-done").onclick = () => { selecting = false; selected = []; syncSelection(); $("sel-mode").focus({ preventScroll: true }); };
// All shown clips; the ones not picked yet are added oldest first, after the picked ones.
$("sel-all").onclick = () => {
  const more = shownClips.map((c) => c.path).filter((p) => !selected.includes(p));
  selected.push(...more.sort(byAge));
  syncSelection();
};
$("sel-delete").onclick = (e) => {
  const list = libAll.filter((c) => selected.includes(c.path));
  selected = [];
  UNDO.remove(list, !e.detail);
};
// Combine asks first, in a small menu under the button: keep the original clips or delete them
// (to the recycle bin). Shift-click combines right away and keeps them.
function disarmCombine() { if (document.querySelector(".combine-menu:not(.closing)")) closeShare(); }
$("sel-combine").onclick = (e) => {
  e.stopPropagation();
  if (e.shiftKey) return combineSelected(false);
  if (document.querySelector(".combine-menu:not(.closing)")) return closeShare();   // a second click closes it
  closeShare();
  const n = selected.length;
  const menu = document.createElement("div");
  menu.className = "share-menu combine-menu";
  const head = document.createElement("div");
  head.className = "share-head";
  head.textContent = TF("Combine {n} videos", { n });
  const opt = (label, sub, del) => {
    const b = document.createElement("button");
    b.className = "share-opt" + (del ? " danger-opt" : "");
    b.innerHTML = "<span><b></b><small></small></span>";
    b.querySelector("b").textContent = label;
    b.querySelector("small").textContent = sub;
    b.onclick = (ev) => { ev.stopPropagation(); closeShare(); combineSelected(del); };
    return b;
  };
  const video = opt(T("Make a video of them"), T("In the big editor, with transitions, text and music"), false), paths = [...selected];
  video.onclick = (ev) => { ev.stopPropagation(); closeShare(); selected = []; selecting = false; syncSelection(); ownFrom(paths); };
  menu.append(head, video,
    opt(T("Keep the clips"), T("Adds the combined video; the clips stay"), false),
    opt(T("Delete the clips"), TF("Adds the combined video; the {n} clips go to the recycle bin", { n }), true));
  document.body.append(menu);
  const r = $("sel-combine").getBoundingClientRect(), m = menu.getBoundingClientRect();
  menu.style.top = `${Math.max(4, r.bottom + 4 + m.height > innerHeight ? r.top - 4 - m.height : r.bottom + 4)}px`;
  menu.style.left = `${Math.max(4, Math.min(r.right - m.width, innerWidth - m.width - 4))}px`;
};
async function combineSelected(deleteOld) {
  const paths = [...selected];
  $("sel-combine").disabled = true;
  say(T("Combining… (first time: downloading ffmpeg)"));
  try {
    await invoke("combine_clips", { paths });
  } catch (err) { say(TF("Combine failed: {error}", { error: err })); syncSelection(); return; }
  selected = []; selecting = false; syncSelection();
  say(T("Combined into a new clip."));
  await loadClips();
  // The originals go like any delete: with Undo.
  if (deleteOld) UNDO.remove(libAll.filter((c) => paths.includes(c.path)), false);
}
listen("combine-progress", (e) => say(TF("Combining… {pct}%", { pct: e.payload })));

// ---------- delete with six seconds to undo ----------
// The card goes at once; the file moves to the recycle bin after the six seconds (or when Clipper
// quits: Rust keeps the list, `hold_delete`). If Clipper crashes, the clip is simply still there.
const UNDO = (() => {
  const bar = document.createElement("div");
  bar.className = "undo"; bar.setAttribute("role", "status"); bar.inert = true;
  bar.innerHTML = "<span></span><button></button>";
  document.body.append(bar);
  let held = [], timer = 0;   // [clip, …] in the order deleted
  const paths = () => held.map((c) => c.path);
  const flush = () => {
    clearTimeout(timer);
    const gone = held;
    held = [];
    bar.classList.remove("open"); bar.inert = true;
    // Gone from the cached list too, or the next redraw (a filter, the search) would bring the card back.
    const goneSet = new Set(gone.map((c) => c.path));
    if (lastAll) lastAll = lastAll.filter((c) => !goneSet.has(c.path));
    for (const c of gone) {
      releaseMedia(c.path);
      invoke("delete_clip", { path: c.path }).catch((err) => { say(err); invoke("hold_delete", { paths: [c.path], on: false }).catch(() => {}); loadClips(); });
    }
  };
  const wait = () => { clearTimeout(timer); if (held.length) timer = setTimeout(flush, 6000); };
  const stay = () => clearTimeout(timer);
  const undo = () => {
    if (!held.length) return;
    clearTimeout(timer);
    invoke("hold_delete", { paths: paths(), on: false }).catch(() => {});
    held = [];
    bar.classList.remove("open"); bar.inert = true;
    refilter();
    if (editorOn()) moDraw();
  };
  bar.addEventListener("mouseenter", stay); bar.addEventListener("mouseleave", wait);
  bar.addEventListener("focusin", stay); bar.addEventListener("focusout", wait);
  bar.lastChild.onclick = undo;
  document.addEventListener("keydown", (e) => {
    if (held.length && (e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z" && !e.target.matches?.("input, textarea")) { e.preventDefault(); undo(); }
  });
  return {
    holds: (path) => held.some((c) => c.path === path),
    remove(list, focus) {
      list = list.filter((c) => !held.includes(c));
      // In a video of the big editor: that would be left with a hole.
      const kept = list.filter((c) => c.video);
      if (kept.length) { say(TF("This clip is in the video “{name}”. Take it out there first.", { name: kept[0].video })); list = list.filter((c) => !c.video); }
      if (!list.length) return;
      stopHover();
      held.push(...list);
      invoke("hold_delete", { paths: list.map((c) => c.path), on: true }).catch(() => {});
      refilter();
      const kinds = new Set(held.map(kindOf));
      bar.firstChild.textContent = held.length > 1 ? TF("{n} items deleted", { n: held.length })
        : kinds.has("recording") ? T("Recording deleted") : kinds.has("screenshot") ? T("Screenshot deleted") : T("Clip deleted");
      bar.lastChild.textContent = T("Undo");
      const was = bar.classList.contains("open");
      bar.inert = false;
      bar.classList.add("open");
      if (!was && !lbStill()) bar.animate([{ opacity: 0, transform: "translate(-50%, 8px)" }, { opacity: 1, transform: "translate(-50%, 0)" }], { duration: 200, easing: LB_EASE });
      if (!bar.matches(":hover, :focus-within")) wait();
      if (focus) bar.lastChild.focus({ preventScroll: true });
    },
  };
})();

// ---------- a card ----------
function clipCard(c) {
  const el = document.createElement("div");
  el.className = "clip";
  const isImg = c.kind === "image";
  el.innerHTML = `<div class="thumb${isImg ? " img" : ""}">${isImg ? "<img alt=''>" : "<img alt=''><span class='dur'></span>"}</div>
    <div class="meta"><div><div class="name-row"><div class="name"></div>
      <button class="star iconbtn" aria-label="${TH("Star")}"><svg class="ico" viewBox="0 0 24 24"><path d="m12 3.2 2.7 5.6 6.1.8-4.5 4.2 1.1 6.1L12 17l-5.4 2.9 1.1-6.1-4.5-4.2 6.1-.8Z"/></svg></button></div><div class="sub"></div></div></div>
    <div class="actions"><span class="split"><button data-a="share" class="primary" title="${TH("Copy it to paste in Discord (Ctrl+V)")}"><svg class="ico" viewBox="0 0 24 24"><rect x="8" y="8" width="12" height="13" rx="2.5"/><path d="M16 8V5.5A2.5 2.5 0 0 0 13.5 3h-7A2.5 2.5 0 0 0 4 5.5v9A2.5 2.5 0 0 0 6.5 17H8"/></svg>${TH("Copy")}</button>${isImg ? "" : `<button data-a="share-more" aria-haspopup="menu" class="primary" title="${TH("Copy in another size (for Discord)")}" aria-label="${TH("Other sizes")}" aria-expanded="false"><svg class="ico" viewBox="0 0 24 24"><path d="m6 9 6 6 6-6"/></svg></button>`}</span>
      <button data-a="reveal" class="iconbtn" title="${TH("Show in folder")}" aria-label="${TH("Show in folder")}"><svg class="ico" viewBox="0 0 24 24"><path d="M3 7.5A2.5 2.5 0 0 1 5.5 5h3.6l2.2 2.2h7.2A2.5 2.5 0 0 1 21 9.7v7.8a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 17.5Z"/></svg></button><span class="spacer"></span>
      <button data-a="delete" class="iconbtn trash" title="${TH("Delete")}" aria-label="${TH("Delete")}">${TRASH}</button></div>`;
  if (isImg) {
    el.querySelector("img").src = convertFileSrc(c.path);
  } else {
    const thumb = el.querySelector(".thumb"), key = cardKey(c), memo = thumbMemo.get(c.path);
    thumb.dataset.src = videoSrc(c.path);
    thumb.dataset.path = c.path; thumb.dataset.key = key;
    if (c.duration > 0) thumb.querySelector(".dur").textContent = fmtClock(c.duration);
    if (c.camera) { const m = document.createElement("span"); m.className = "with-cam"; m.title = T("With your camera"); m.innerHTML = CAM_ICON; thumb.append(m); }
    if (memo?.key === key) showThumb(thumb, memo);   // made before: no wait, no new request
    else lazy.observe(thumb);
    thumb.addEventListener("mouseenter", () => startHover(thumb));
    thumb.addEventListener("mouseleave", stopHover);
  }
  const nameEl = el.querySelector(".name");
  const shown = shortName(c.name);
  nameEl.textContent = shown;
  nameEl.title = `${c.name}\n${T("Double-click to rename")}`;
  const src = sourceOf(c);
  const ic = iconImg(folderIcon(src), "clip-icon"); ic.title = srcLabel(src); ic.dataset.src = src;
  nameEl.before(ic);
  nameEl.ondblclick = () => {
    const inp = document.createElement("input");
    inp.className = "rename"; inp.value = shown;
    nameEl.replaceWith(inp); inp.focus(); inp.select();
    let done = false;
    const finish = async (save) => {
      if (done) return; done = true;
      if (save && inp.value.trim() && inp.value.trim() !== shown) {
        try { await invoke("rename_clip", { path: c.path, name: inp.value.trim() }); say(T("Renamed.")); }
        catch (err) { say(err); }
      }
      inp.replaceWith(nameEl); // the card may be reused when nothing changed
      loadClips();
    };
    inp.onkeydown = (e) => { if (e.key === "Enter") finish(true); if (e.key === "Escape") finish(false); e.stopPropagation(); };
    inp.onblur = () => finish(true);
  };
  const star = el.querySelector(".star");
  const showStar = (on) => {
    star.classList.toggle("on", on);
    star.setAttribute("aria-pressed", String(on));
    star.title = on ? T("Starred: never deleted by the storage limit. Click to remove the star.")
      : T("Star it: the storage limit never deletes it");
  };
  showStar(!!c.favorite);
  star.onclick = (e) => {
    e.stopPropagation();
    const on = !c.favorite;
    showStar(on);
    if (on) { star.classList.remove("pop"); void star.offsetWidth; star.classList.add("pop"); }
    invoke("set_favorite", { path: c.path, on })
      // The card is redrawn by loadClips: let the pop finish first.
      .then(async () => { c.favorite = on; say(on ? T("Starred: the storage limit never deletes it.") : T("Star removed.")); await afterAnim(400); loadClips(); },
        (err) => { showStar(!on); say(err); }); // not stored: don't show it as starred
  };
  const sub = el.querySelector(".sub");
  const edited = document.createElement("span");
  edited.textContent = T("Edited") + " · ";
  const when = document.createElement("span");
  when.textContent = cardWhen(c.modified);
  const size = document.createElement("span");
  size.className = "sz";
  size.textContent = ` · ${fmtSize(c.size)}`;
  sub.append(...(c.edited ? [edited] : []), when, size);
  sub.title = (c.edited ? TF("Recorded {when}", { when: fmtWhen(c.recorded) }) + "\n" + TF("Edited {when}", { when: fmtWhen(c.modified) })
    : TF("Recorded {when}", { when: fmtWhen(c.modified) })) + "\n" + fmtSize(c.size);
  el.dataset.path = c.path;
  const thumb = el.querySelector(".thumb");
  thumb.onclick = () => {
    stopHover();
    if (lbSticky || dragJustEnded()) return;   // the card's own click selects it; a drag is no click
    if (selecting) lbClear();
    lbFrom = c.path;
    isImg ? openViewer(c) : openClip(c);
  };
  // While selecting, a click anywhere on the card picks it.
  el.addEventListener("click", (e) => { if (lbSticky && !dragJustEnded() && !e.target.closest(".actions button, .star, input")) lbToggleSelect(c.path); });
  // Ctrl+click adds a clip, Shift+click everything up to it; to drag, combine or delete them together.
  el.addEventListener("click", (e) => {
    if (!e.ctrlKey && !e.metaKey && !e.shiftKey || e.target.closest(".actions button, .star, input")) return;
    e.preventDefault(); e.stopPropagation();
    if (!selecting) { selecting = true; lbPop(""); stopHover(); }
    if (e.shiftKey) lbSelectTo(c.path, e.ctrlKey || lbSticky); else lbToggleSelect(c.path);
  }, true);
  dragHooks(thumb, el, c);
  prepPaint(c.path, el);
  if (!isImg) { el.querySelector('[data-a="reveal"]').before(sendButton(c)); sendPaint(el); }
  // Reachable with Tab, opened with Enter or Space, like a button.
  thumb.tabIndex = 0;
  thumb.setAttribute("role", "button");
  thumb.setAttribute("aria-label", `${isImg ? T("View") : T("Play and edit")}: ${c.name}`);
  thumb.onkeydown = (e) => {
    if (e.target === thumb && (e.key === "Enter" || e.key === " ")) { e.preventDefault(); lbSticky ? lbToggleSelect(c.path) : thumb.click(); }
  };
  const copyBtn = el.querySelector('[data-a="share"]');
  copyBtn.onclick = (e) => { e.stopPropagation(); closeShare(); shareClip(copyBtn, c, isImg ? null : shareDefault()); };
  const more = el.querySelector('[data-a="share-more"]');
  if (more) more.onclick = (e) => { e.stopPropagation(); openShare(more, copyBtn, c); };
  el.querySelector('[data-a="reveal"]').onclick = (e) => { e.stopPropagation(); invoke("reveal_clip", { path: c.path }).catch(say); };
  // One click deletes; Undo brings it back (no "Sure?" any more in the library).
  el.querySelector('[data-a="delete"]').onclick = (e) => { e.stopPropagation(); UNDO.remove([c], !e.detail); };
  return el;
}

// ---------- dragging clips out (into Discord) ----------
// The system does the drag itself (`start_clip_drag`: the shell's own drag, GTK's on Linux). The page notices
// the start (5 px with the button held on a picture), picks the files (the selected clips
// when this one is selected, else this one) and the size of the Copy button (Settings →
// General). A clip bigger than that, or with a camera that goes along, gets a copy first: dragging it starts that, and the
// card says "Preparing 42%", then "Ready to drag"; the too-big original never goes along.
const PREP = new Map();   // path → { state: "wait" | "busy" | "ready", pct, mb }
let prepQueue = [], prepRunning = false, dragBusy = false, dragEnded = 0, dragPress = false;
// The press that became a drag is no click, however late the page hears that the button came up.
const dragJustEnded = () => dragPress || Date.now() - dragEnded < 400;
for (const t of ["pointerdown", "keydown"]) addEventListener(t, () => { dragPress = false; }, true);
const needsFit = (c, mb) => c.kind !== "image" && ((mb !== null && c.size > mb * 1e6 * 0.97) || (!!c.camera && !c.original && !!settings?.camera_share));

function dragHooks(thumb, el, c) {
  el.addEventListener("dragstart", (e) => e.preventDefault());   // no in-page picture drag
  for (const img of thumb.querySelectorAll("img")) img.draggable = false;
  thumb.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || e.ctrlKey || e.shiftKey || dragBusy) return;
    const x0 = e.clientX, y0 = e.clientY, zoom = pageZoom();
    // Whether the button is still down, also while the drag is being prepared (that takes longer with many clips).
    const held = { up: false, onUp: null };
    const off = () => { removeEventListener("pointermove", move); };
    const up = () => { off(); held.up = true; for (const t of ["pointerup", "pointercancel"]) removeEventListener(t, up); held.onUp?.(); };
    const move = (m) => {
      if (Math.hypot(m.clientX - x0, m.clientY - y0) < 5) return;
      off(); stopHover(); dragEnded = Date.now(); dragPress = true;
      dragClips(c, m, zoom, held);
    };
    addEventListener("pointermove", move); addEventListener("pointerup", up); addEventListener("pointercancel", up);
  });
}

async function dragClips(c, at, zoom, held) {
  if (dragBusy) return;
  dragBusy = true;
  // The grabbed clip in front, the others behind it in the order they were picked.
  const list = selecting && selected.includes(c.path)
    ? [c, ...selected.filter((p) => p !== c.path).map((p) => shownClips.find((x) => x.path === p)).filter(Boolean)] : [c];
  const mb = c.original ? null : shareDefault();   // a friend's clip goes to the video editor whole
  let pile = null;
  try {
    // Which big ones already have their Discord copy (made earlier, also by Copy).
    const big = list.filter((x) => needsFit(x, mb));   // asked each time: the camera may have moved since
    const made = await Promise.all(big.map((x) => invoke("shared_sizes", { path: x.path }).then((r) => r.includes(mb ?? 0), () => false)));
    const todo = big.filter((_, i) => !made[i]);
    if (todo.length) {
      prepAdd(todo, mb);
      say(TP(todo.length, "This clip is made ready first. Drag again when it says “Ready to drag”.",
        "These clips are made ready first. Drag again when they say “Ready to drag”."));
      return;
    }
    const cards = list.map((x) => prepCard(x.path));
    const accent = ACCENT.rgb(getComputedStyle(document.documentElement).getPropertyValue("--accent").trim());
    // The cards fly to the mouse first; the system's drag takes over when they are there.
    const z = await zoom;
    if (held.up) return;   // let go already: there is nothing to pick up any more
    pile = flyPile(list, cards, at, z);
    const started = await listen("clip-drag-started", () => pile.handOver());
    try {
      if (!(await pile.landed) || held.up) { pile.home(); pile = null; return; }   // let go before that: nothing is dragged
      held.onUp = () => invoke("clip_drag_let_go").catch(() => {});
      const [taken, spot] = await invoke("start_clip_drag", { paths: list.map((x) => x.path), maxMb: mb, accent: accent ? accent.map(Math.round) : null, badge: list.length > 1 ? badgePng(list.length) : null });
      if (taken) {
        say(TP(list.length, "1 file is ready to send", "{n} files are ready to send"));
        for (const x of list) if (PREP.get(x.path)?.state === "ready") { PREP.delete(x.path); prepPaint(x.path); }
      } else if (spot) { pile.home(spot); pile = null; }
    } finally { started(); }
  } catch (err) {
    say(err);
  } finally {
    pile?.done();
    held.onUp = null;
    dragBusy = false;
    dragEnded = Date.now();   // the button came up during the drag: no click afterwards
  }
}

// ---------- the cards fly to the mouse ----------
// Picked up, the clips lift out of the list and gather under the mouse, the grabbed one in front
// and up to two behind it, with how many on the front card's corner (like moving several apps on
// a phone). That is the same pile the system then shows while dragging (drag_pic.rs: a card of
// 224×126 screen px, 7 px behind each other, the mouse at the middle, 82 % down). The page's pile
// waits, hidden, until the end: let go over Clipper, the same cards fly back to their places.
const PILE = { w: 224, h: 126, step: 7, badge: 24, badgeIn: 3, up: 180, home: 340 };
// CSS px per screen px of the window (the page's zoom).
async function pageZoom() {
  try { const w = window.__TAURI__.window.getCurrentWindow(), [s, f] = await Promise.all([w.innerSize(), w.scaleFactor()]); return s.width / f / innerWidth || 1; } catch { return 1; }
}
// The picture of a dragged card fades back in.
function cardBack(el) {
  el.classList.remove("dragging");
  if (motionOk()) for (const c of el.querySelector(".thumb")?.children || []) c.animate([{ opacity: 0 }, {}], { duration: 140, easing: "ease-out" });
}
function flyPile(list, cards, at, zoom) {
  const W = PILE.w / zoom, H = PILE.h / zoom, step = PILE.step / zoom, motion = motionOk();
  let mx = at.clientX, my = at.clientY, raf = 0, over = false, settle = null;
  // Picked up again while it still flew back: the newest drag has the card.
  const mine = {};
  for (const el of cards) if (el) { el.pile = mine; el.classList.add("dragging"); }
  const back = (el) => { if (el?.pile === mine) { el.pile = null; cardBack(el); } };
  // Where a clip's picture is in the list now; null when it isn't in view.
  const place = (el) => { const r = el?.isConnected && el.getBoundingClientRect(); return r && r.width && r.bottom > 0 && r.top < innerHeight ? { x: r.left, y: r.top, s: r.width / W } : null; };
  const aim = (i) => { const k = Math.min(i, 2); return { x: mx - W / 2 - step * k, y: my - H * .82 - step * k, s: 1 }; };
  const css = (p) => `translate(${p.x}px,${p.y}px) scale(${p.s})`;
  // The page scales a card's picture, corners and edge included: divided by that scale they look right on screen.
  // `t`: 0 on the card (11 px round at the top, straight below, no edge) … 1 in the pile (12 px round, with edge and shadow).
  const look = (s, t) => { const k = Math.min(1, t * 1.6), top = (11 + k) / s + "px", low = 12 * k / s + "px"; return { borderRadius: `${top} ${top} ${low} ${low}`, boxShadow: `0 0 0 ${2 * k / s}px var(--accent), 0 ${8 * k / s}px ${22 * k / s}px rgba(0,0,0,${.4 * k})` }; };
  const extra = [];   // what only the pile has: the shade behind, the play button, the count
  const fly = cards.slice(0, 6).map((el, i) => {
    const d = mk("div", "drag-fly"), img = el?.querySelector(".thumb img"), from = place(el);
    if (img?.src) d.style.backgroundImage = `url("${img.src}")`;
    d.style.width = W + "px"; d.style.height = H + "px"; d.style.zIndex = 900 - i;
    if (i) extra.push(d.appendChild(mk("i")));
    else if (list[0].kind !== "image") { const u = d.appendChild(mk("u")); u.style.scale = 1 / zoom; extra.push(u); }
    // A clip that isn't in view comes from under the pile.
    if (!from || i > 2) d.style.opacity = 0;
    document.body.append(d);
    return { d, el, i, from, p: from || aim(i) };
  });
  if (list.length > 1) {
    const badge = mk("b", "drag-count", String(list.length));
    Object.assign(badge.style, { width: PILE.badge / zoom + "px", height: PILE.badge / zoom + "px", fontSize: 13 / zoom + "px", right: PILE.badgeIn / zoom - PILE.badge / zoom / 2 + "px", top: PILE.badgeIn / zoom - PILE.badge / zoom / 2 + "px" });
    fly[0].d.append(badge);
    extra.push(badge);
  }
  const fade = (el, to, ms) => el.animate([{ opacity: getComputedStyle(el).opacity }, { opacity: to }], { duration: motion ? ms : 0, easing: "ease-out", fill: "forwards" });
  for (const x of extra) if (x.tagName !== "B") x.animate([{ opacity: 0 }, { opacity: getComputedStyle(x).opacity }], { duration: motion ? PILE.up : 0 });
  for (const f of fly) if (f.i > 2 ? f.from : !f.from) f.d.animate(f.i > 2 ? [{ opacity: .92 }, { opacity: 0 }] : [{ opacity: 0 }, { opacity: .92 }], { duration: motion ? PILE.up : 0, fill: "forwards" });
  // A fixed time from its place to wherever the mouse is now, then along with the mouse: a pile
  // that trails behind would jump when the system's picture takes over.
  const landed = new Promise((done) => {
    settle = done;
    const t0 = performance.now();
    const frame = (now) => {
      const k = motion ? Math.min(1, Math.max(0, now - t0) / PILE.up) : 1, e = 1 - (1 - k) ** 3;
      for (const f of fly) {
        const to = aim(f.i), a = f.from || to;
        f.p = { x: a.x + (to.x - a.x) * e, y: a.y + (to.y - a.y) * e, s: a.s + (to.s - a.s) * e };
        f.d.style.transform = css(f.p);
        Object.assign(f.d.style, look(f.p.s, f.from ? e : 1));
      }
      if (k === 1) done(true);
      if (!over) raf = requestAnimationFrame(frame);
    };
    frame(t0);
  });
  const move = (e) => { mx = e.clientX; my = e.clientY; };
  const up = () => settle(false);
  const stop = () => { over = true; cancelAnimationFrame(raf); removeEventListener("pointermove", move); removeEventListener("pointerup", up); removeEventListener("pointercancel", up); };
  addEventListener("pointermove", move); addEventListener("pointerup", up); addEventListener("pointercancel", up);
  return {
    landed,
    // The picture outside the page is there, at the same spot (on Windows a window of our own, drag.rs): the page's can go.
    handOver() {
      if (over) return;
      stop();
      if (!this.flying) for (const f of fly) f.d.classList.add("hold");
    },
    // Let go over Clipper (`spot`: where, as parts of the window) or before the drag began: every card flies back to its place.
    async home(spot) {
      this.flying = true;
      stop();
      if (!motion) return this.done();
      if (spot) { mx = spot[0] * innerWidth; my = spot[1] * innerHeight; for (const f of fly) f.p = aim(f.i); }
      for (const x of extra) fade(x, 0, 160);
      await Promise.all(fly.map(async (f) => {
        const to = place(f.el), d = f.d, opts = { duration: PILE.home, easing: "cubic-bezier(.35,0,.1,1)", fill: "forwards" };
        d.style.transform = css(f.p);
        d.classList.remove("hold");
        // A clip that isn't in view goes out where it is.
        if (!to) { d.animate([{ transform: css(f.p) }, { transform: css({ x: f.p.x + W * .2, y: f.p.y + H * .2, s: .6 }) }], opts); await fade(d, 0, 200).finished; return; }
        if (f.i > 2) fade(d, .92, 120);
        await d.animate([{ transform: css(f.p), ...look(f.p.s, 1) }, { transform: css(to), ...look(to.s, 0) }], opts).finished;
        back(f.el);
        await fade(d, 0, 140).finished;
      }));
      this.done();
    },
    done() { stop(); for (const f of fly) f.d.remove(); cards.forEach(back); },
  };
}
// The count for the system's picture, drawn like the page's.
function badgePng(n) {
  const c = document.createElement("canvas"), x = c.getContext("2d"), css = getComputedStyle(document.documentElement);
  c.width = c.height = 96;
  x.fillStyle = css.getPropertyValue("--accent").trim() || "#4dabf7";
  x.beginPath(); x.arc(48, 48, 46, 0, Math.PI * 2); x.fill();
  x.fillStyle = css.getPropertyValue("--on-accent").trim() || "#fff";
  x.font = `700 ${n > 9 ? 44 : 52}px ${getComputedStyle(document.body).fontFamily}`; x.textAlign = "center"; x.textBaseline = "middle";
  x.fillText(String(n), 48, 51);
  return c.toDataURL("image/png");
}

function prepAdd(list, mb) {
  for (const c of list) {
    if (["wait", "busy"].includes(PREP.get(c.path)?.state)) continue;
    PREP.set(c.path, { state: "wait", pct: 0, mb });
    prepQueue.push(c);
    prepPaint(c.path);
  }
  prepRun();
}

// One at a time: making a clip smaller keeps the encoder busy.
async function prepRun() {
  if (prepRunning) return;
  prepRunning = true;
  const un = await listen("prepare-progress", (e) => {
    const s = PREP.get(e.payload.path);
    if (s?.state === "busy") { s.pct = e.payload.pct; prepPaint(e.payload.path); }
  });
  while (prepQueue.length) {
    const c = prepQueue.shift(), s = PREP.get(c.path);
    if (s?.state !== "wait") continue;
    s.state = "busy"; prepPaint(c.path);
    try {
      await invoke("prepare_share", { path: c.path, maxMb: s.mb });
      s.state = "ready"; prepPaint(c.path);
      // "Ready to drag" stays a minute, then the card shows its date again.
      setTimeout(() => { if (PREP.get(c.path) === s) { PREP.delete(c.path); prepPaint(c.path); } }, 60000);
    } catch (err) {
      PREP.delete(c.path); prepPaint(c.path); say(err);
    }
  }
  un();
  prepRunning = false;
}

const prepCard = (path) => document.querySelector(`#clips > .clip[data-path="${CSS.escape(path)}"]`);
// The status takes the place of the date line (same height, nothing shifts); the bar runs along the picture's bottom edge.
function prepPaint(path, el = prepCard(path)) {
  if (!el) return;
  const s = PREP.get(path), sub = el.querySelector(".sub"), thumb = el.querySelector(".thumb");
  let st = sub.querySelector(".prep"), bar = thumb.querySelector(".prep-bar");
  if (!s) {
    el.classList.remove("prepping");
    st?.remove(); bar?.remove();
    return;
  }
  if (!st) { st = document.createElement("span"); st.className = "prep"; st.setAttribute("aria-live", "polite"); sub.append(st); }
  if (!bar) { bar = document.createElement("span"); bar.className = "prep-bar"; bar.append(document.createElement("i")); thumb.append(bar); }
  el.classList.add("prepping");
  st.className = "prep " + s.state;
  st.textContent = s.state === "ready" ? T("Ready to drag") : s.state === "busy" ? TF("Preparing {pct}%", { pct: s.pct }) : T("Made ready first");
  bar.hidden = s.state !== "busy";
  bar.firstChild.style.width = `${s.pct}%`;
}

// ---------- language and start ----------
I18N.onLang(() => { lbBuild(); cardCache.clear(); lbDrawNow(); syncSelection(); });
lbBuild();
syncSelection();
// Started here, not in main.js: their answers redraw the library, which must be loaded by then.
loadClips();
loadIcons();
settingsReady.then(loadGames);   // its rows show the settings
