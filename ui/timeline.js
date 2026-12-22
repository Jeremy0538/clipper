// The editor's timeline (0.10): drawing it, and everything done to it with the mouse.
const TL = { ruler: 24, lane: 36, main: 62, gap: 4, pad: 14 };
const tlEls = new Map();
const tlBox = $("st-tl");
const tlRows = () => ({ up: Math.max(1, ...st.doc.layers.filter((l) => !isSound(l)).map((l) => l.lane + 1)), down: Math.max(1, ...st.doc.layers.filter(isSound).map((l) => l.lane + 1)) });
const tlTop = (i, rows = tlRows()) => {
  const step = TL.lane + TL.gap, main = TL.ruler + rows.up * step;
  return i === "main" || inMain(i.id) ? main : isSound(i) ? main + TL.main + TL.gap + i.lane * step : TL.ruler + (rows.up - 1 - i.lane) * step;
};
const tlX = (f) => TL.pad + f * st.pps;
const tlFrame = (clientX) => { const r = tlBox.getBoundingClientRect(); return (clientX - r.left + tlBox.scrollLeft - TL.pad) / st.pps; };

function tlLabel(i) {
  const m = stMedia(i);
  if (!m) return (i.text || "").split("\n")[0] || T("Text");
  return m.who ? `${m.name} · ${m.who}` : m.name || "";
}
function tlMake(i) {
  const m = stMedia(i), main = inMain(i.id), e = mk("div", `tl-c ${main ? "main" : m ? m.kind : "text"}`);
  e.dataset.id = i.id;
  if (m && m.kind !== "audio") e.append(mk("div", "tl-strip"));
  if (m && m.kind !== "image") e.append(mk("div", "tl-wave"));
  e.append(mk("span", "tl-name"), mk("div", "tl-zooms"), mk("i", "h-l"), mk("i", "h-r"));
  return e;
}
function tlDraw(anim) {
  if (!st.doc) return;
  const rows = tlRows(), s = starts(), step = TL.lane + TL.gap, lanes = $("st-lanes"), live = new Set(), move = anim && motionOk() && !tlDrag;
  $("st-tl-in").style.width = tlX(total()) + Math.max(200, tlBox.clientWidth * .5) + "px";
  $("st-tl-in").style.height = TL.ruler + (rows.up + rows.down) * step + TL.main + TL.gap + 8 + "px";
  const put = (i, at) => {
    live.add(i.id);
    let e = tlEls.get(i.id), fresh = !e;
    if (fresh) { e = tlMake(i); tlEls.set(i.id, e); lanes.append(e); }
    const left = tlX(at), w = Math.max(6, i.len * st.pps - 1), top = tlTop(i, rows), old = e.at;
    e.at = { left, w, top };
    e.style.left = left + "px"; e.style.width = w + "px"; e.style.top = top + "px";
    const name = tlLabel(i);
    if (e.name !== name) { e.querySelector(".tl-name").textContent = e.name = name; e.title = name; }
    e.classList.toggle("gone", !!stMedia(i)?.gone);
    tlFillZooms(e, i);
    if (move && fresh) e.animate([{ opacity: 0, transform: "scale(.9)" }, { opacity: 1, transform: "none" }], { duration: 180, easing: EASE });
    else if (move && old && (Math.abs(old.left - left) > .5 || Math.abs(old.top - top) > .5)) e.animate([{ transform: `translate(${old.left - left}px,${old.top - top}px)` }, { transform: "none" }], { duration: 220, easing: EASE });
  };
  st.doc.items.forEach((i, k) => put(i, s[k]));
  st.doc.layers.forEach((l) => put(l, l.at));
  for (const [id, e] of [...tlEls]) if (!live.has(id)) {
    tlEls.delete(id);
    if (move) e.animate([{ opacity: 1, transform: "none" }, { opacity: 0, transform: "scale(.92)" }], { duration: 140, easing: "ease-out", fill: "forwards" }).onfinish = () => e.remove(); else e.remove();
  }
  // Between two clips: the transition, or a place for one.
  const cuts = st.doc.items.slice(1).map((i, k) => {
    const b = mk("button", "tl-cut" + (i.trans ? " on" : "")), d = transOf(k + 1);
    b.innerHTML = i.trans ? ico("trans") : ico("plus"); b.dataset.cut = i.id;
    b.style.left = tlX(s[k + 1]) + "px"; b.style.top = tlTop("main", rows) + TL.main / 2 + "px";
    b.title = i.trans ? TF("Transition: {name}", { name: transName(i.trans.kind) }) : T("Add a transition");
    b.setAttribute("aria-label", b.title);
    // Too close together to be buttons.
    if (Math.min(st.doc.items[k].len, i.len) * st.pps < 34 && !i.trans) b.classList.add("hidden");
    if (d) { const w = mk("i", "tl-over"); w.style.width = d.len * st.pps + "px"; b.append(w); }
    return b;
  });
  $("st-cuts").replaceChildren(...cuts);
  $("st-main-bg").style.top = tlTop("main", rows) + "px";
  tlMarks(); tlPictures(); tlRuler(); stTick();
}
function tlFillZooms(e, i) {
  const box = e.querySelector(".tl-zooms"), key = JSON.stringify(i.zooms || []) + st.pps + st.zoom + st.sel.has(i.id);
  if (box.key === key) return;
  box.key = key;
  box.replaceChildren(...(i.zooms || []).map((z, k) => {
    const b = mk("div", "tl-zoom" + (st.zoom === k && st.sel.has(i.id) ? " on" : ""));
    b.innerHTML = ico("zoom") + '<i class="z-r"></i>'; b.dataset.zoom = k; b.title = T("Zoom: drag to move, drag the end to make it longer");
    b.style.left = z.at * st.pps + "px"; b.style.width = Math.max(8, z.len * st.pps) + "px";
    return b;
  }));
}
function tlMarks() {
  for (const [id, e] of tlEls) { e.classList.toggle("sel", st.sel.has(id)); e.classList.toggle("fresh", st.fresh.has(id)); const i = findItem(id); if (i) tlFillZooms(e, i); }
  for (const b of document.querySelectorAll(".tl-cut")) b.classList.toggle("sel", b.dataset.cut === st.cut);
}

// ---------- pictures and sound waves ----------
// Only what is in view is drawn; each file's pictures are made once and kept.
const art = new Map();
function artOf(m, what) {
  const k = what + m.path, had = art.get(k);
  if (had) return had.v;
  const a = { v: null };
  art.set(k, a);
  const p = what === "strip" ? invoke("project_strip", { path: m.path, dur: m.dur, hdr: !!m.hdr }) : invoke("project_wave", { path: m.path });
  p.then((v) => { a.v = v; tlPictures(); }, (e) => uiLog(`timeline ${what}: ${e}`));
  return null;
}
let picFrame = 0;
const tlPictures = () => { cancelAnimationFrame(picFrame); picFrame = requestAnimationFrame(tlPicturesNow); };
function tlPicturesNow() {
  if (!st.doc) return;
  const from = tlBox.scrollLeft - 200, to = from + tlBox.clientWidth + 400;
  for (const [id, e] of tlEls) {
    const i = findItem(id), m = stMedia(i);
    if (!i || !m || m.gone || e.at.left > to || e.at.left + e.at.w < from) continue;
    const h = inMain(id) ? TL.main : TL.lane, per = FPS / val(i, "speed") * st.pps, strip = e.querySelector(".tl-strip"), wave = e.querySelector(".tl-wave");
    if (strip) {
      const tw = h * 16 / 9;
      if (m.kind === "image") { strip.style.cssText = `background:url("${CSS.escape ? encodeURI(convertFileSrc(m.path)).replace(/"/g, "%22") : ""}") 0 0 / auto 100% repeat-x`; }
      else {
        const v = artOf(m, "strip");
        if (v) {
          const [file, n, every] = v, a = Math.max(0, Math.floor((from - e.at.left) / tw)), b = Math.min(Math.ceil(e.at.w / tw), Math.ceil((to - e.at.left) / tw)), key = [file, a, b, per, val(i, "in")].join();
          if (strip.key !== key) {
            strip.key = key;
            const url = `url("${convertFileSrc(file)}")`, tiles = [];
            for (let k = a; k < b; k++) {
              const t = mk("i"), f = clamp(Math.floor((val(i, "in") + (k + .5) * tw / per) / every), 0, n - 1);
              t.style.cssText = `left:${k * tw}px;width:${tw + .5}px;background-image:${url};background-size:${n * tw}px 100%;background-position:${-f * tw}px 0`;
              tiles.push(t);
            }
            strip.replaceChildren(...tiles);
          }
        }
      }
    }
    if (wave && m.tracks?.length) {
      const f = artOf(m, "wave");
      if (f) { wave.style.backgroundImage = `url("${convertFileSrc(f)}")`; wave.style.backgroundSize = `${m.dur * per}px 100%`; wave.style.backgroundPosition = `${-val(i, "in") * per}px 0`; wave.style.opacity = Math.min(1, .35 + .4 * val(i, "vol")); }
    }
  }
}
function tlRuler() {
  const c = $("st-ruler"), w = tlBox.clientWidth, d = devicePixelRatio || 1;
  if (!w) return;
  c.width = w * d; c.height = TL.ruler * d; c.style.width = w + "px";
  const g = c.getContext("2d"), css = getComputedStyle(document.body), sec = FPS * st.pps;
  const step = [.1, .25, .5, 1, 2, 5, 10, 15, 30, 60, 120, 300, 600].find((s) => s * sec > 70) || 1200;
  g.scale(d, d); g.fillStyle = css.getPropertyValue("--dim"); g.strokeStyle = css.getPropertyValue("--ctl-border"); g.font = '11px "Segoe UI", system-ui, sans-serif'; g.textBaseline = "middle";
  for (let k = Math.max(0, Math.floor((tlBox.scrollLeft - TL.pad) / (step * sec))); ; k++) {
    const x = Math.round(TL.pad + k * step * sec - tlBox.scrollLeft) + .5;
    if (x > w) break;
    g.beginPath(); g.moveTo(x, 14); g.lineTo(x, TL.ruler); g.stroke();
    g.fillText(step < 1 ? stTimeF(k * step * FPS) : stTime(k * step * FPS), x + 5, 11);
    for (let j = 1; j < 5; j++) { const y = x + j * step * sec / 5; g.beginPath(); g.moveTo(y, 19); g.lineTo(y, TL.ruler); g.stroke(); }
  }
}
// The playhead, the time and the box around what is selected in the picture: every frame.
function stTick() {
  if (!st.doc) return;
  $("st-line").style.transform = `translateX(${tlX(st.t)}px)`;
  $("st-time").textContent = `${stTimeF(st.t)} / ${stTime(total())}`;
  if (st.playing) {
    const x = tlX(st.t) - tlBox.scrollLeft;
    if (x > tlBox.clientWidth - 60 || x < 0) tlBox.scrollLeft = tlX(st.t) - 80;
    if (st.stopAt && st.t >= st.stopAt) { st.stopAt = null; stPause(); }
  } else $("st-split").disabled = !splitAt().length;
  pickBox();
}
tlBox.addEventListener("scroll", () => { tlPictures(); tlRuler(); $("st-ruler").style.transform = `translate(${tlBox.scrollLeft}px,${tlBox.scrollTop}px)`; });
new ResizeObserver(() => { if (st.doc) { tlDraw(false); $("st-ruler").style.transform = `translate(${tlBox.scrollLeft}px,${tlBox.scrollTop}px)`; } }).observe(tlBox);

function tlShow(t) {
  const x = tlX(t) - tlBox.scrollLeft;
  if (x < 40 || x > tlBox.clientWidth - 80) tlBox.scrollTo({ left: tlX(t) - tlBox.clientWidth / 3, behavior: motionOk() ? "smooth" : "auto" });
}
const fitPps = () => clamp((tlBox.clientWidth - 60) / Math.max(FPS * 4, total()), .004, 8);
function tlFit() { st.pps = fitPps(); tlBox.scrollLeft = 0; tlDraw(false); }
// Around the playhead, or around the mouse.
function tlZoom(f, clientX) {
  const r = tlBox.getBoundingClientRect(), t = clientX == null ? st.t : tlFrame(clientX), x = clientX == null ? clamp(tlX(t) - tlBox.scrollLeft, 0, tlBox.clientWidth) : clientX - r.left;
  st.pps = clamp(st.pps * f, Math.min(.05, fitPps()), 12);
  tlDraw(false);
  tlBox.scrollLeft = tlX(t) - x;
}
tlBox.addEventListener("wheel", (e) => {
  if (e.ctrlKey) { e.preventDefault(); return tlZoom(Math.exp(-e.deltaY / 400), e.clientX); }
  if (!e.shiftKey && Math.abs(e.deltaY) > Math.abs(e.deltaX) && (tlBox.scrollHeight <= tlBox.clientHeight + 1)) { e.preventDefault(); tlBox.scrollLeft += e.deltaY; }
}, { passive: false });

// ---------- the mouse ----------
let tlDrag = null;
// The nearest of: playhead, edges of clips and layers. A few px, and it sticks.
function snapTo(f, not) {
  const list = [0, st.t, ...starts()];
  for (const l of st.doc.layers) if (l.id !== not) list.push(l.at, l.at + l.len);
  let best = null;
  for (const x of list) if (Math.abs(x - f) * st.pps < 7 && (best == null || Math.abs(x - f) < Math.abs(best - f))) best = x;
  return best;
}
function snapLine(f) { const l = $("st-snap"); l.classList.toggle("on", f != null); if (f != null) l.style.transform = `translateX(${tlX(f)}px)`; }
tlBox.addEventListener("pointerdown", (e) => {
  if (e.button !== 0 || !st.doc || e.offsetX > tlBox.clientWidth && e.target === tlBox) return;
  const cut = e.target.closest(".tl-cut");
  if (cut) return;
  stPause(); document.activeElement?.blur?.();
  const c = e.target.closest(".tl-c"), y = e.clientY - tlBox.getBoundingClientRect().top;
  if (!c || y < TL.ruler) { if (!c || y < TL.ruler) { if (!c && !e.shiftKey && y >= TL.ruler) select(null); tlDrag = { kind: "seek" }; stSeek(tlFrame(e.clientX)); } }
  else {
    const i = findItem(c.dataset.id), z = e.target.closest(".tl-zoom"), main = inMain(i.id);
    const kind = z ? (e.target.classList.contains("z-r") ? "zlen" : "zmove") : e.target.classList.contains("h-l") ? "left" : e.target.classList.contains("h-r") ? "right" : "move";
    if (e.ctrlKey || e.shiftKey) { select(i.id, true); return; }
    if (z) { if (!st.sel.has(i.id) || st.sel.size > 1) select(i.id); st.zoom = +z.dataset.zoom; tlMarks(); inspect(); }
    else if (!st.sel.has(i.id) || kind !== "move") select(i.id);
    tlDrag = { kind, i, main, el: c, x: e.clientX, y: e.clientY, f0: tlFrame(e.clientX), start: main ? starts()[st.doc.items.indexOf(i)] : i.at, was: shot(), base: JSON.parse(JSON.stringify(i)), order: [...st.doc.items], moved: false };
  }
  tlDrag.id = e.pointerId; tlDrag.last = e;
  tlBox.setPointerCapture(e.pointerId);
  e.preventDefault();
});
tlBox.addEventListener("pointermove", (e) => { if (tlDrag && e.pointerId === tlDrag.id) { tlDrag.last = e; tlMove(e); tlEdge(); } });
// Held at the edge, the timeline scrolls along.
let edgeTimer = 0;
function tlEdge() {
  if (edgeTimer) return;
  const run = () => {
    edgeTimer = 0;
    if (!tlDrag || (!tlDrag.moved && tlDrag.kind !== "seek")) return;
    const r = tlBox.getBoundingClientRect(), x = tlDrag.last.clientX, d = x < r.left + 30 ? x - r.left - 30 : x > r.right - 30 ? x - r.right + 30 : 0;
    if (!d) return;
    tlBox.scrollLeft += clamp(d, -40, 40) * .4;
    tlMove(tlDrag.last);
    edgeTimer = requestAnimationFrame(run);
  };
  edgeTimer = requestAnimationFrame(run);
}
function tlMove(e) {
  const d = tlDrag, f = tlFrame(e.clientX);
  if (d.kind === "seek") return stSeek(f);
  if (!d.moved) { if (Math.abs(e.clientX - d.x) + Math.abs(e.clientY - d.y) < 4) return; d.moved = true; d.el.classList.add("drag"); }
  const { i, base } = d;
  let by = Math.round(f - d.f0);
  if (d.kind === "zmove" || d.kind === "zlen") {
    const z = i.zooms[st.zoom], b = base.zooms[st.zoom], others = i.zooms.filter((x) => x !== z);
    const lo = Math.max(0, ...others.filter((x) => x.at < b.at).map((x) => x.at + x.len)), hi = Math.min(i.len, ...others.filter((x) => x.at > b.at).map((x) => x.at));
    if (d.kind === "zmove") z.at = clamp(b.at + by, lo, Math.max(lo, hi - b.len)); else z.len = clamp(b.len + by, 12, hi - b.at);
    tlFillZooms(d.el, i); stSeek(d.start + z.at + Math.floor(z.len / 2));
    return;
  }
  if (d.kind === "left" || d.kind === "right") {
    const edge = d.kind === "left" ? d.start : d.start + base.len, stick = snapTo(edge + by, i.id);
    if (stick != null && !(d.main && d.kind === "right" && stick >= edge)) by = Math.round(stick - edge);
    snapLine(stick);
    Object.assign(i, JSON.parse(JSON.stringify(base)));
    if (d.kind === "right") {
      trimItem(i, 0, -by);
      d.el.style.width = Math.max(6, i.len * st.pps - 1) + "px"; d.el.at.w = i.len * st.pps;
      showEdge(i, i.len - 1);
    } else {
      if (!d.main) by = Math.max(by, -d.start);
      const a = trimItem(i, by, 0);
      if (!d.main) i.at = base.at + a;
      // The clip stays under the mouse; the rest closes up when you let go.
      d.el.style.left = tlX(d.start + a) + "px"; d.el.at.left = tlX(d.start + a);
      d.el.style.width = Math.max(6, i.len * st.pps - 1) + "px"; d.el.at.w = i.len * st.pps;
      showEdge(i, 0);
    }
    tlFillZooms(d.el, i); tlPictures();
    return;
  }
  const dx = (f - d.f0) * st.pps, dy = e.clientY - d.y;
  if (d.main) {
    d.el.style.transform = `translate(${dx}px,${clamp(dy, -14, 14)}px)`;
    // Past the middle of a neighbour: they change places.
    const mid = d.start + (f - d.f0) + i.len / 2, rest = d.order.filter((x) => x !== i);
    let k = 0, at = 0;
    for (const x of rest) { if (mid > at + x.len / 2) { k++; at += x.len; } else break; }
    if (rest[k - 1] !== st.doc.items[st.doc.items.indexOf(i) - 1] || st.doc.items[0] === i && k) {
      st.doc.items = [...rest.slice(0, k), i, ...rest.slice(k)];
      const s = starts();
      st.doc.items.forEach((x, n) => {
        if (x === i) return;
        const el = tlEls.get(x.id), left = tlX(s[n]), old = el.at.left;
        el.at.left = left; el.style.left = left + "px";
        if (Math.abs(old - left) > .5 && motionOk()) el.animate([{ transform: `translateX(${old - left}px)` }, { transform: "none" }], { duration: 200, easing: EASE });
      });
    }
    return;
  }
  // A layer: along the time, and up or down to another lane.
  let at = Math.max(0, d.start + by);
  const a = snapTo(at, i.id), b = snapTo(at + i.len, i.id), use = a != null && (b == null || Math.abs(a - at) <= Math.abs(b - at - i.len)) ? a : b;
  if (use != null) at = Math.round(use === a ? a : b - i.len);
  snapLine(use);
  i.at = Math.max(0, at);
  const up = isSound(i) ? 1 : -1;
  i.lane = Math.max(0, base.lane + up * Math.round(dy / (TL.lane + TL.gap)));
  d.el.style.left = tlX(i.at) + "px"; d.el.at.left = tlX(i.at);
  d.el.style.transform = `translateY(${dy}px)`;
}
// While trimming, the video shows the picture at the edge.
function showEdge(i, local) {
  const k = st.doc.items.indexOf(i);
  st.t = Math.max(0, (k >= 0 ? starts()[k] : i.at) + local);
  stDraw();
}
function tlUp(e) {
  const d = tlDrag;
  if (!d || e.pointerId !== d.id) return;
  tlDrag = null;
  snapLine(null);
  if (d.kind === "seek") return;
  d.el.classList.remove("drag");
  if (!d.moved) { if (d.kind === "move") { select(d.i.id); const at = tlFrame(e.clientX); stSeek(at); } return; }
  // One step: from how it was before the drag to how it is now.
  const now = shot();
  const from = d.el.getBoundingClientRect();
  d.el.style.transform = "";
  if (now === d.was) return tlDraw(false);
  const after = JSON.parse(now);
  [st.doc.items, st.doc.layers] = JSON.parse(d.was);
  stEdit(() => {
    if (!d.main) { [st.doc.items, st.doc.layers] = after; return; }
    // The same objects, so texts on the clips go along.
    st.doc.items = after[0];
  }, { ripple: d.main });
  const to = d.el.getBoundingClientRect();
  if (motionOk() && d.kind === "move") d.el.animate([{ transform: `translate(${from.left - to.left}px,${from.top - to.top}px)` }, { transform: "none" }], { duration: 200, easing: EASE });
  if (d.main && d.kind !== "zmove" && d.kind !== "zlen") { const k = st.doc.items.findIndex((i) => i.id === d.i.id); if (k >= 0) stSeek(d.kind === "right" ? starts()[k + 1] - 1 : starts()[k]); }
}
tlBox.addEventListener("pointerup", tlUp);
tlBox.addEventListener("pointercancel", tlUp);
$("st-cuts").addEventListener("click", (e) => {
  const b = e.target.closest(".tl-cut");
  if (!b) return;
  st.sel.clear(); st.cut = b.dataset.cut; st.zoom = null;
  tlMarks(); stButtons(); inspect(); stTab("trans");
  stSeek(starts()[transPlace(st.cut)]);
});

// ---------- dragging something in from the left ----------
// `drop(frame, onMain, lane)`; a click without dragging is `click`.
function dragIn(e, el, click, drop) {
  if (e.button !== 0) return;
  const x0 = e.clientX, y0 = e.clientY;
  let ghost = null;
  const place = (v) => {
    const r = tlBox.getBoundingClientRect(), y = v.clientY - r.top + tlBox.scrollTop, inside = v.clientX > r.left && v.clientX < r.right && v.clientY > r.top && v.clientY < r.bottom;
    if (!inside) return null;
    const main = tlTop("main"), rows = tlRows();
    return { f: Math.max(0, tlFrame(v.clientX)), main: y >= main - 4 && y < main + TL.main + 4, lane: Math.max(0, rows.up - 1 - Math.floor((y - TL.ruler) / (TL.lane + TL.gap))) };
  };
  const move = (v) => {
    if (!ghost) {
      if (Math.abs(v.clientX - x0) + Math.abs(v.clientY - y0) < 6) return;
      const r = el.getBoundingClientRect();
      ghost = el.cloneNode(true); ghost.classList.add("st-ghost"); ghost.style.width = r.width + "px"; ghost.style.height = r.height + "px";
      document.body.append(ghost); stPause();
    }
    ghost.style.transform = `translate(${v.clientX - 40}px,${v.clientY - 20}px)`;
    const p = place(v);
    $("st-tl").classList.toggle("over", !!p);
    snapLine(p ? (p.main ? starts()[cutNear(p.f)] : snapTo(p.f) ?? p.f) : null);
  };
  const up = (v) => {
    removeEventListener("pointermove", move); removeEventListener("pointerup", up); removeEventListener("pointercancel", up);
    $("st-tl").classList.remove("over"); snapLine(null);
    if (!ghost) return v.type === "pointerup" && click();
    ghost.remove();
    const p = v.type === "pointerup" && place(v);
    if (p) drop(Math.round(p.main ? p.f : snapTo(p.f) ?? p.f), p.main, p.lane);
  };
  addEventListener("pointermove", move); addEventListener("pointerup", up); addEventListener("pointercancel", up);
  e.preventDefault();
}
