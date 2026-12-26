// The editor's layout: of four, the one with the biggest picture in this window.
// a  panel, picture and settings side by side
// b  panel and settings share one place (small windows)
// c  picture on top, panel and settings under it (tall windows)
// u  picture at full height on the right, the rest beside it (very wide windows)
// Every size below grows evenly with the window, so the picture never jumps when you resize.
const LA = { tabs: 68, right: 240, pad: 16, big: 800, under: 330, beside: 1500 };
let laMode = "b";
const laShared = () => laMode === "b";

function laFit() {
  const v = $("view-studio"), W = v.clientWidth, H = v.clientHeight;
  if (!W || !st.doc) return;
  const high = (q) => v.querySelector(q).offsetHeight, head = high(".st-head"), bars = head + high(".st-tools") + ($("tm-map")?.offsetHeight || 0), row = high(".st-transport") + 24;
  const panel = clamp(W * .25, 216, 232), base = clamp(innerHeight * .27, 168, 300), free = H - bars - base - row;
  const shape = st.doc.w / st.doc.h, pic = (w, h) => Math.max(0, Math.min(w - LA.pad, h * shape));
  const size = {
    a: pic(W - LA.tabs - panel - LA.right, free),
    // From this size on the panel grows instead, until the settings fit beside the picture.
    b: Math.min(LA.big, pic(W - LA.tabs - panel, free)),
    c: pic(W, free - LA.under),
    u: pic(W - LA.beside, H - head - row),
  };
  const mode = ["a", "b", "c", "u"].reduce((best, k) => (size[k] > size[best] + .5 ? k : best)), w = size[mode], h = w / shape;
  const wide = Math.max(0, W - LA.tabs - panel - LA.pad - w), more = Math.max(0, wide - LA.right), low = Math.max(0, free - h);
  const px = {
    tabs: LA.tabs + (mode === "a" ? Math.min(12, more * .1) : 0),
    panel: panel + (mode === "b" ? Math.min(wide, 230) : Math.min(more * .5, 130)),
    right: mode === "c" ? clamp(W * .33, 240, 360) : mode === "u" ? 300 : LA.right + Math.min(more * .4, 80),
    pic: mode === "c" ? h + row : w + LA.pad,
    // Room above and under the picture goes to the timeline.
    tl: mode === "u" ? clamp(H * .4, 168, 420) : base + (mode === "c" ? Math.min(100, (low - LA.under) * .3) : clamp(H - bars - base - 350, 0, Math.min(90, low))),
  };
  for (const k in px) v.style.setProperty("--la-" + k, Math.round(px[k]) + "px");
  if (mode === laMode) return;
  laMode = mode;
  for (const k of ["a", "b", "c", "u"]) v.classList.toggle("la-" + k, k === mode);
}

addEventListener("DOMContentLoaded", () => {
  // With one shared place, a button of its own for the settings: it shows where you are, and
  // brings you there. Nothing picked yet: the clip at the line.
  const b = mk("button"), label = () => { b.lastChild.textContent = T("Adjust"); };
  b.id = "la-adjust"; b.type = "button";
  b.innerHTML = '<svg class="ico" viewBox="0 0 24 24" aria-hidden="true"><path d="M4 8h8M18 8h2M4 16h2M12 16h8"/><circle cx="15" cy="8" r="2.6"/><circle cx="9" cy="16" r="2.6"/></svg><span></span>';
  b.onclick = () => {
    if (st.sel.size || st.cut) return;
    const s = starts(), i = st.doc.items.find((x, k) => st.t < s[k] + x.len) || st.doc.items.at(-1);
    if (i) select(i.id); else moSay(T("Click a clip or a text on the timeline to change it."));
  };
  label(); I18N.onLang(label);
  $("st-tabs").after(b);
  $("view-studio").classList.add("la", "la-b");
  new ResizeObserver(laFit).observe($("view-studio"));
});
