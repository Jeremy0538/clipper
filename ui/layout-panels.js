// The side panels: drag their edge, double-click = normal, the arrow on it closes and opens.
// Loaded before studio.js: the edges get the arrow keys first.
// Where the arrow is that closes a panel. "edge": on the edge, only seen while the mouse is on the
// picture. "panel": always seen, at the top of the panel itself.
const PN_FOLD = "edge";
const PN = { l: { min: 220, size: 0 }, r: { min: 200, size: 0 }, u: { min: 500, size: 0 } };
const pnView = () => $("view-studio"), pnBox = (q) => pnView().querySelector(q);
const pnKeep = (k, v) => (v ? localStorage.setItem("panel-" + k, v) : localStorage.removeItem("panel-" + k));
// The left edge moves the picture itself where that stands on the right (very wide windows).
const pnOf = (side) => (side === "l" && pnView().classList.contains("la-u") ? "u" : side);
const pnWidth = (k) => (k === "u" ? pnBox(".st-mid") : k === "r" ? pnBox(".st-right") : [pnBox(".st-panel"), pnBox(".st-right")].find((e) => e.offsetWidth) || pnBox(".st-panel")).offsetWidth;
const pnShut = (k) => k !== "u" && pnView().classList.contains("pn-no-" + k);
function pnSwap(k, open) { pnView().classList.toggle("pn-no-" + k, !open); pnKeep(k + "-shut", open ? "" : "1"); pnPut(); }
// Closing and opening slides: the columns move, the panel keeps its width and goes behind the picture.
let pnMove = null;
// "finish" comes later by itself, and would clear away what began after it.
function pnStop() { const m = pnMove; pnMove = null; m?.cancel(); pnView().classList.remove("pn-move", "pn-move-l", "pn-move-r"); }
function pnShow(k, open) {
  pnStop();
  const v = pnView(), grid = v.classList.contains("la") ? v : pnBox(".st-body"), cols = () => getComputedStyle(grid).gridTemplateColumns;
  if (open !== pnShut(k) || !v.offsetWidth || calm()) return pnSwap(k, open);
  const from = cols(), was = pnWidth(k);
  pnSwap(k, open);
  const to = cols(), wide = open ? pnWidth(k) : was;
  if (from === to) return;
  v.style.setProperty("--pn-w", wide + "px"); v.classList.add("pn-move", "pn-move-" + k);
  const m = pnMove = grid.animate([{ gridTemplateColumns: from }, { gridTemplateColumns: to }], { duration: 220, easing: "cubic-bezier(.2,.8,.2,1)" });
  m.onfinish = () => { pnStop(); pnPut(); };
}

function pnPut() {
  const v = pnView(), W = v.clientWidth;
  if (!W) return;
  const saved = (k) => +localStorage.getItem("panel-" + k) || 0;
  // The picture keeps at least 320 px.
  const other = { l: pnBox(".st-right").offsetLeft > pnBox(".st-mid").offsetLeft ? pnWidth("r") : 0, r: pnShut("l") ? 0 : pnWidth("l"), u: 760 };
  for (const k in PN) {
    const px = saved(k), max = Math.max(PN[k].min, W - other[k] - (k === "u" ? 0 : 68 + 320));
    if (px) v.style.setProperty("--pn-" + k, clamp(px, PN[k].min, max) + "px"); else v.style.removeProperty("--pn-" + k);
  }
  for (const g of v.querySelectorAll(".pn-grip")) {
    const k = pnOf(g.dataset.side), shut = pnShut(k);
    g.setAttribute("aria-valuenow", shut ? 0 : pnWidth(k));
    g.firstChild.title = shut ? T("Open the panel") : T("Close the panel"); g.firstChild.setAttribute("aria-label", g.firstChild.title);
  }
}
function pnSet(k, px) {
  if (k !== "u" && px < PN[k].min - 60) { if (!pnShut(k)) pnShow(k, false); return; }
  if (pnShut(k)) pnSwap(k, true);
  pnStop();
  pnKeep(k, Math.round(Math.max(px, PN[k].min))); pnPut();
}

addEventListener("keydown", (e) => {
  const g = e.target.closest?.(".pn-grip");
  if (!g) return;
  const d = { ArrowLeft: -1, ArrowRight: 1 }[e.key], k = pnOf(g.dataset.side);
  // Enter and Space press the arrow button; the editor would start playing.
  if (e.target !== g) { if (e.key === " " || e.key === "Enter") e.stopImmediatePropagation(); return; }
  if (!d && e.key !== "Enter") return;
  e.preventDefault(); e.stopImmediatePropagation();
  if (!d) { pnKeep(k); pnShut(k) ? pnShow(k, true) : pnPut(); } else pnSet(k, (pnShut(k) ? PN[k].min - 1 : pnWidth(k)) + (k === "l" ? d : -d) * (e.shiftKey ? 60 : 12));
}, true);

addEventListener("DOMContentLoaded", () => {
  const v = pnView();
  v.classList.add("pn-" + PN_FOLD);
  for (const side of ["l", "r"]) {
    const g = mk("div", "pn-grip " + side), b = mk("button", "pn-fold");
    b.type = "button"; b.innerHTML = '<svg class="ico" viewBox="0 0 24 24" aria-hidden="true"><path d="M14.5 6l-6 6 6 6"/></svg>';
    b.onclick = () => pnShow(side, pnShut(side));
    b.onpointerdown = (e) => e.stopPropagation(); b.ondblclick = (e) => e.stopPropagation();
    g.dataset.side = side; g.tabIndex = 0; g.setAttribute("role", "separator"); g.setAttribute("aria-orientation", "vertical"); g.append(b);
    g.onpointerdown = (e) => {
      if (e.button) return;
      const k = pnOf(side), x = e.clientX, w = pnShut(k) ? 0 : pnWidth(k), way = k === "l" ? 1 : -1;
      g.setPointerCapture(e.pointerId); g.classList.add("on");
      g.onpointermove = (m) => { if (g.moved ||= Math.abs(m.clientX - x) > 2) pnSet(k, w + (m.clientX - x) * way); };
      g.onlostpointercapture = () => { g.onpointermove = null; g.moved = false; g.classList.remove("on"); };
    };
    g.ondblclick = () => { const k = pnOf(side); pnKeep(k); pnShut(k) ? pnShow(k, true) : pnPut(); };
    pnBox(".st-mid").append(g);
    v.classList.toggle("pn-no-" + side, !!localStorage.getItem("panel-" + side + "-shut"));
  }
  const label = () => { for (const g of v.querySelectorAll(".pn-grip")) { g.title = T("Drag to make it wider or narrower. Double-click: normal."); g.setAttribute("aria-label", T("Width of the panel")); } pnPut(); };
  label(); I18N.onLang(label);
  // A tab opens the panel again.
  pnBox(".st-left").addEventListener("click", (e) => { if (pnShut("l") && e.target.closest("button")) pnShow("l", true); }, true);
  const seen = new ResizeObserver(pnPut);
  seen.observe(v); seen.observe(pnBox(".st-mid"));
});
// For the three dots: everything back, only when something was changed.
const pnMenu = () => (["tl-height", "track-w", "panel-l", "panel-r", "panel-u", "panel-l-shut", "panel-r-shut"].some((k) => localStorage.getItem(k)) ? [{ label: T("Put the layout back"), sub: T("The panels and the timeline get their normal size."), click: () => {
  for (const k in PN) pnKeep(k);
  pnShow("l", true); pnShow("r", true);
  dispatchEvent(new Event("layout-reset"));
} }] : []);
