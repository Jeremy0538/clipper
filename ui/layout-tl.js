// The timeline's height: drag the edge above it (or focus it and use the arrow keys);
// double-click = normal. The rows fill the height, so none is ever cut in half.
// Loaded before studio.js: its edge gets the arrow keys first.
const TLH = { min: 130, grip: null };
const tlHeight = () => +localStorage.getItem("tl-height") || 0;

// Called by tlDraw. The rows keep their height while something is dragged, and there is always
// room for the scroll bar (11 px), so zooming in changes nothing.
function tlRowsFit() {
  if (tlDrag) return;
  const r = tlRows(), n = r.up + r.down, room = tlBox.offsetHeight - 11 - TL.ruler - (n + 1) * TL.gap - 8;
  if (room <= 0) return;
  const k = clamp(room / (n * 36 + 62), .66, 1.6);
  const lane = Math.floor(36 * k), main = Math.floor(62 * k);
  if (lane === TL.lane && main === TL.main && tlBox.style.getPropertyValue("--tl-lane")) return;
  TL.lane = lane; TL.main = main;
  for (const e of tlBox.querySelectorAll(".tl-strip")) e.key = "";   // the pictures get the new size
  tlBox.classList.toggle("low", TL.lane <= 28);   // low rows get smaller corners
  tlBox.style.setProperty("--tl-lane", TL.lane + "px"); tlBox.style.setProperty("--tl-main", TL.main + "px");
}
// How high it can be: the picture, or the panels where they are above it, keep some room.
function tlHighest() {
  const box = (q) => $("view-studio").querySelector(q).getBoundingClientRect(), mid = box(".st-mid"), tools = box(".st-tools"), d = tools.top - mid.bottom;
  const keep = Math.abs(d) < 3 ? 190 : d > 0 ? mid.height + 130 : 180;
  return Math.max(TLH.min, $("view-studio").clientHeight - box(".st-head").height - tools.height - keep);
}
function tlSetHeight(h) {
  if (h) localStorage.setItem("tl-height", Math.round(clamp(h, TLH.min, tlHighest()))); else localStorage.removeItem("tl-height");
  tlPutHeight();
}
function tlPutHeight() {
  if (!$("view-studio").clientHeight) return;
  const h = tlHeight(), max = tlHighest();
  tlBox.style.height = h ? clamp(h, TLH.min, max) + "px" : "";
  TLH.grip.setAttribute("aria-valuemax", Math.round(max)); TLH.grip.setAttribute("aria-valuenow", tlBox.offsetHeight);
}

addEventListener("keydown", (e) => {
  if (e.target !== TLH.grip || !["ArrowUp", "ArrowDown", "Enter"].includes(e.key)) return;
  e.preventDefault(); e.stopImmediatePropagation();
  tlSetHeight(e.key === "Enter" ? 0 : tlBox.offsetHeight + (e.key === "ArrowUp" ? 1 : -1) * (e.shiftKey ? 60 : 12));
}, true);
addEventListener("DOMContentLoaded", () => {
  const g = TLH.grip = mk("div"), label = () => { g.title = T("Drag to make the timeline higher or lower. Double-click: normal."); g.setAttribute("aria-label", T("Height of the timeline")); };
  g.id = "tl-grip"; g.tabIndex = 0;
  g.setAttribute("role", "separator"); g.setAttribute("aria-orientation", "horizontal"); g.setAttribute("aria-valuemin", TLH.min);
  label(); I18N.onLang(label);
  g.onpointerdown = (e) => {
    if (e.button) return;
    const y = e.clientY, h = tlBox.offsetHeight;
    g.setPointerCapture(e.pointerId); g.classList.add("on");
    g.onpointermove = (m) => { if (Math.abs(m.clientY - y) > 2 || tlHeight()) tlSetHeight(h + y - m.clientY); };
    g.onlostpointercapture = () => { g.onpointermove = null; g.classList.remove("on"); };
  };
  g.ondblclick = () => tlSetHeight(0);
  $("view-studio").querySelector(".st-tools").append(g);
  const seen = new ResizeObserver(tlPutHeight);
  seen.observe($("view-studio")); seen.observe($("view-studio").querySelector(".st-mid"));
  addEventListener("layout-reset", () => tlSetHeight(0));
});
