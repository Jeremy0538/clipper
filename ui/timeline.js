// The editor's timeline (0.10): drawing it, and everything done to it with the mouse.
const TL = { ruler: 24, lane: 36, main: 62, gap: 4, pad: 14 };
const tlEls = new Map();
const tlBox = $("st-tl");
// A row someone added stays when it is empty (`keep`), and has its own height (`h`, times the normal one).
const tlKept = (sound) => (st.doc.rows?.[sound ? "s" : "v"] || []).flatMap((r, n) => (r?.keep ? [n] : []));
const tlCount = (sound) => Math.max(0, ...st.doc.layers.filter((l) => isSound(l) === sound).map((l) => l.lane + 1), ...tlKept(sound).map((n) => n + 1));
const tlRows = () => ({ up: Math.max(1, tlCount(false)), down: Math.max(1, tlCount(true)) });
const tlTimes = (r) => clamp(+r?.h || 1, .5, 3);
const tlLane = (sound, n) => Math.max(18, Math.round(TL.lane * tlTimes(st.doc.rows?.[sound ? "s" : "v"]?.[n])));
const tlMain = () => Math.max(30, Math.round(TL.main * tlTimes(st.doc.rows?.c)));
/** Where a row begins, from the top of the clips: above them (less than 0) or below. */
function tlOff(sound, n) {
  let y = sound ? tlMain() + TL.gap : 0;
  for (let k = 0; k < (sound ? n : n + 1); k++) y += (sound ? 1 : -1) * (tlLane(sound, k) + TL.gap);
  return y;
}
/** The row that begins nearest to there. */
function tlNear(sound, y) {
  let n = 0;
  while (n < 99 && Math.abs(tlOff(sound, n + 1) - y) < Math.abs(tlOff(sound, n) - y)) n++;
  return n;
}
const tlTop = (i, rows = tlRows()) => {
  const main = TL.ruler - tlOff(false, rows.up - 1);
  return i === "main" || inMain(i.id) ? main : main + tlOff(isSound(i), i.lane);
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
  tlRowsFit();
  const rows = tlRows(), s = starts(), lanes = $("st-lanes"), live = new Set(), move = anim && motionOk() && !tlDrag;
  $("st-tl-in").style.width = tlX(total()) + Math.max(200, tlBox.clientWidth * .5) + "px";
  $("st-tl-in").style.height = tlTop("main", rows) + tlOff(true, rows.down) + 8 + "px";
  tlBox.style.setProperty("--tl-main", tlMain() + "px");
  const put = (i, at) => {
    live.add(i.id);
    let e = tlEls.get(i.id), fresh = !e;
    if (fresh) { e = tlMake(i); tlEls.set(i.id, e); lanes.append(e); }
    const left = tlX(at), w = Math.max(6, i.len * st.pps - 1), top = tlTop(i, rows), old = e.at;
    e.at = { left, w, top };
    e.style.left = left + "px"; e.style.width = w + "px"; e.style.top = top + "px"; e.style.height = (inMain(i.id) ? tlMain() : tlLane(isSound(i), i.lane)) + "px";
    const name = tlLabel(i);
    if (e.name !== name) { e.querySelector(".tl-name").textContent = e.name = name; }
    e.classList.toggle("gone", !!stMedia(i)?.gone);
    tlFillZooms(e, i); for (const f of au.marks) f(e, i);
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
    b.innerHTML = i.trans ? fxIco(i.trans.kind) : ico("plus"); b.dataset.cut = i.id;
    b.style.left = tlX(s[k + 1]) + "px"; b.style.top = tlTop("main", rows) + tlMain() / 2 + "px";
    b.title = i.trans ? TF("Transition: {name}", { name: transName(i.trans.kind) }) : T("Add a transition");
    b.setAttribute("aria-label", b.title);
    // Too close together to be buttons.
    if (Math.min(st.doc.items[k].len, i.len) * st.pps < 34 && !i.trans) b.classList.add("hidden");
    if (d) { const w = mk("i", "tl-over"); w.style.width = d.len * st.pps + "px"; b.append(w); }
    window.cutSpan?.(b, k + 1, d);
    return b;
  });
  $("st-cuts").replaceChildren(...cuts);
  $("st-main-bg").style.top = tlTop("main", rows) + "px";
  tlMarks(); tlPictures(); tlRuler(); tmRun("draw"); stTick();
}
function tlFillZooms(e, i) {
  const box = e.querySelector(".tl-zooms"), key = JSON.stringify([i.zooms, i.fx?.shakes, i.fx?.shakes && [i.in, i.speed, i.len]]) + st.pps + st.zoom + st.sel.has(i.id);
  if (box.key === key) return;
  box.key = key;
  box.replaceChildren(...(i.zooms || []).map((z, k) => {
    const b = mk("div", "tl-zoom" + (st.zoom === k && st.sel.has(i.id) ? " on" : ""));
    b.innerHTML = ico("zoom") + '<i class="z-r"></i>'; b.dataset.zoom = k; b.title = T("Drag to move. Drag the end to change the length.");
    b.style.left = z.at * st.pps + "px"; b.style.width = Math.max(8, z.len * st.pps) + "px";
    return b;
  }), ...shakeBlocks(i));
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
    const h = inMain(id) ? tlMain() : tlLane(isSound(i), i.lane), per = FPS / val(i, "speed") * st.pps, strip = e.querySelector(".tl-strip"), wave = e.querySelector(".tl-wave");
    if (strip) {
      const tw = h * 16 / 9;
      if (m.kind === "image") { strip.style.cssText = `background:url("${CSS.escape ? encodeURI(convertFileSrc(m.path)).replace(/"/g, "%22") : ""}") 0 0 / auto 100% repeat-x`; }
      else {
        const v = artOf(m, "strip");
        if (v) {
          const [file, n, every] = v, a = Math.max(0, Math.floor((from - e.at.left) / tw)), b = Math.min(Math.ceil(e.at.w / tw), Math.ceil((to - e.at.left) / tw)), key = [file, h, a, b, per, val(i, "in"), JSON.stringify(i.slow)].join();
          if (strip.key !== key) {
            strip.key = key;
            const url = `url("${convertFileSrc(file)}")`, tiles = [];
            for (let k = a; k < b; k++) {
              const t = mk("i"), f = clamp(Math.floor(srcTime(i, (k + .5) * tw / st.pps) / every), 0, n - 1);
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
      if (f) auWave(wave, i, f, per, from - e.at.left, to - e.at.left, e.at.w);
    }
  }
  tmRun("pics");
}
const tlStep = () => [.1, .25, .5, 1, 2, 5, 10, 15, 30, 60, 120, 300, 600].find((s) => s * FPS * st.pps > 70) || 1200;   // seconds between two times
function tlRuler() {
  const c = $("st-ruler"), w = tlBox.clientWidth, d = devicePixelRatio || 1;
  if (!w) return;
  c.width = w * d; c.height = TL.ruler * d; c.style.width = w + "px";
  const g = c.getContext("2d"), css = getComputedStyle(document.body), sec = FPS * st.pps;
  const step = tlStep(), fine = step * sec / 10 >= 8 ? 10 : 5;
  g.scale(d, d); g.fillStyle = css.getPropertyValue("--dim"); g.strokeStyle = css.getPropertyValue("--ctl-border"); g.font = '11px "Segoe UI", system-ui, sans-serif'; g.textBaseline = "middle";
  for (let k = Math.max(0, Math.floor((tlBox.scrollLeft - TL.pad) / (step * sec))); ; k++) {
    const x = Math.round(TL.pad + k * step * sec - tlBox.scrollLeft) + .5;
    if (x > w) break;
    g.beginPath(); g.moveTo(x, 14); g.lineTo(x, TL.ruler); g.stroke();
    g.fillText(step < 1 ? stTimeF(k * step * FPS) : stTime(k * step * FPS), x + 5, 11);
    for (let j = 1; j < fine; j++) { const y = x + j * step * sec / fine; g.beginPath(); g.moveTo(y, fine === 10 && j !== 5 ? 21 : 18); g.lineTo(y, TL.ruler); g.stroke(); }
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
  } else stCanSplit();
  tmRun("tick"); pickBox();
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
// What an edge sticks to: the playhead, edges of clips, layers, zooms, slow moments, transitions
// and markers, and more lightly the marks of the ruler. A few px, and it sticks; but where two
// places are close together it lets go sooner, so there is always room between them.
//   cut: the transition you drag.
//   skip: places that don't count, like where the edge was. from: what comes after it moves along.
let snapHead = null, snapLight = false;   // while dragging the playhead goes along with the edge: this is where it was
function snapPlaces(not, skip, from, cut) {
  const s = starts(), moves = [...s], stay = [0, tlDrag?.head ?? snapHead ?? st.t];
  st.doc.items.forEach((i, k) => {
    for (const z of [...(i.zooms || []), ...(i.slow || [])]) moves.push(s[k] + z.at, s[k] + z.at + z.len);
    const t = i.id !== cut && transOf(k); if (t) moves.push(s[k] - t.len / 2, s[k] + t.len / 2);
  });
  for (const l of st.doc.layers) if (l.id !== not && !tlDrag?.mates?.some((x) => x.l === l)) moves.push(l.at, l.at + l.len);
  moves.push(...tmSnaps(not));
  return [...new Set([...stay, ...moves.filter((x) => from == null || x < from)])].filter((x) => x != null && !skip.some((y) => Math.abs(x - y) < .6)).sort((a, b) => a - b);
}
function snapTo(f, not, { skip = [], from, cut } = {}) {
  snapLight = false;
  if (TM.loose()) return null;
  const v = snapPlaces(not, skip, from, cut), k = v.reduce((a, x, n) => (Math.abs(x - f) < Math.abs(v[a] - f) ? n : a), 0);
  const gap = Math.min(v[k] - (v[k - 1] ?? -1e9), (v[k + 1] ?? 1e9) - v[k]) * st.pps;
  if (Math.abs(v[k] - f) * st.pps < Math.min(7, Math.max(1, gap / 3))) return v[k];
  const mark = tlStep() * FPS / 5, m = Math.round(Math.round(f / mark) * mark);
  if (m < 0 || skip.some((y) => Math.abs(m - y) < .6) || Math.abs(m - f) * st.pps >= 3) return null;
  snapLight = true;
  return m;
}
function snapLine(f) { const l = $("st-snap"); l.classList.toggle("on", f != null); l.classList.toggle("light", f != null && snapLight); if (f != null) l.style.transform = `translateX(${tlX(f)}px)`; }
tlBox.addEventListener("pointerdown", (e) => {
  if (e.button !== 0 || !st.doc || e.offsetX > tlBox.clientWidth && e.target === tlBox) return;
  const cut = e.target.closest(".tl-cut");
  if (cut) return;
  stPause(); document.activeElement?.blur?.();
  const c = e.target.closest(".tl-c"), y = e.clientY - tlBox.getBoundingClientRect().top;
  if (!c || y < TL.ruler) { if (!c || y < TL.ruler) { if (!c && !e.shiftKey && y >= TL.ruler) select(null); tlDrag = { kind: "seek" }; stSeek(tlFrame(e.clientX)); } }
  else {
    const i = findItem(c.dataset.id), z = e.target.closest(".tl-zoom"), main = inMain(i.id);
    const kind = z?.dataset.shake ? (e.target.classList.contains("z-r") ? "slen" : "smove") : z ? (e.target.classList.contains("z-r") ? "zlen" : "zmove") : e.target.classList.contains("h-l") ? "left" : e.target.classList.contains("h-r") ? "right" : "move";
    if (e.ctrlKey || e.shiftKey) { select(i.id, true); return; }
    if (z?.dataset.many) {   // several shakes in one wand: each click takes the next
      const of = z.dataset.many.split(",").map(Number), k = st.sel.has(i.id) ? of.indexOf(+String(st.zoom).slice(1)) : -1;
      e.preventDefault(); return shakePick(i, of[(k + 1) % of.length]);
    }
    if (z) { if (!st.sel.has(i.id) || st.sel.size > 1) select(i.id); st.zoom = z.dataset.shake || +z.dataset.zoom; tlMarks(); inspect(); }
    else if (!st.sel.has(i.id) || kind !== "move") select(i.id);
    tlDrag = { kind, i, main, el: c, head: st.t, x: e.clientX, y: e.clientY, f0: tlFrame(e.clientX), start: main ? starts()[st.doc.items.indexOf(i)] : i.at, was: shot(), base: JSON.parse(JSON.stringify(i)), order: [...st.doc.items], moved: false };
    // Several clips selected: they all go along, in a stack under the mouse.
    if (kind === "move" && !main) tlDrag.mates = st.doc.layers.filter((l) => l !== i && st.sel.has(l.id) && !tieLocked(l)).map((l) => ({ l, at: l.at }));
    tlDrag.lock = kind === "move" && !main && tieLocked(i);
    tlDrag.group = kind === "move" && main && st.sel.size > 1 && st.sel.has(i.id) ? st.doc.items.filter((x) => st.sel.has(x.id)) : [i];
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
  if (!d.moved) { if (Math.abs(e.clientX - d.x) + Math.abs(e.clientY - d.y) < 4) return; d.moved = true; d.el.classList.add("drag"); if (d.kind === "move") tlLift(d); }
  const { i, base } = d;
  let by = Math.round(f - d.f0);
  if (d.kind === "smove" || d.kind === "slen") return shakeDrag(d, by);
  if (d.kind === "zmove" || d.kind === "zlen") {
    const z = i.zooms[st.zoom], b = base.zooms[st.zoom], others = i.zooms.filter((x) => x !== z);
    const lo = Math.max(0, ...others.filter((x) => x.at < b.at).map((x) => x.at + x.len)), hi = Math.min(i.len, ...others.filter((x) => x.at > b.at).map((x) => x.at));
    z.at = b.at; z.len = b.len;
    const skip = [b.at, b.at + b.len].map((x) => d.start + x), stick = (x) => snapTo(d.start + x + by, null, { skip });
    let s = null;
    if (d.kind === "zlen") { s = stick(b.at + b.len); if (s != null) by = Math.round(s - d.start - b.at - b.len); }
    else { s = stick(b.at); if (s != null) by = Math.round(s - d.start - b.at); else { s = stick(b.at + b.len); if (s != null) by = Math.round(s - d.start - b.at - b.len); } }
    snapLine(s);
    if (d.kind === "zmove") z.at = clamp(b.at + by, lo, Math.max(lo, hi - b.len)); else z.len = clamp(b.len + by, 12, hi - b.at);
    tlFillZooms(d.el, i); stSeek(d.start + z.at + Math.floor(z.len / 2));
    return;
  }
  if (d.kind === "left" || d.kind === "right") {
    Object.assign(i, JSON.parse(JSON.stringify(base)));
    // Behind a clip that gets longer everything moves along: nothing there to stick to.
    const edge = d.kind === "left" ? d.start : d.start + base.len, stick = snapTo(edge + by, i.id, { skip: [edge], from: d.main && d.kind === "right" ? edge : undefined });
    if (stick != null) by = Math.round(stick - edge);
    snapLine(stick);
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
    // On the sound rows: only its sound goes there, and the clip stays.
    const low = d.group.length === 1 && LV.now > 1 && looseCan(i) && e.clientY - tlBox.getBoundingClientRect().top + tlBox.scrollTop > tlTop("main") + tlOff(true, 0);
    if (low !== !!d.low) { d.low = low; tlBox.classList.toggle("to-sound", low); }
    d.dx = dx; d.dy = low ? tlMain() * .6 : clamp(dy, -14, 14);
    d.el.style.transform = `translate(${d.dx}px,${d.dy}px)`;
    // Past the middle of a neighbour: they change places. Several clips move as one block.
    const g = d.group, len = g.reduce((a, x) => a + x.len, 0), mid = d.start + (f - d.f0) + len / 2, rest = d.order.filter((x) => !g.includes(x));
    let k = 0, at = 0;
    for (const x of rest) { if (mid > at + x.len / 2) { k++; at += x.len; } else break; }
    const next = [...rest.slice(0, k), ...g, ...rest.slice(k)];
    if (next.some((x, n) => x !== st.doc.items[n])) {
      st.doc.items = next;
      const s = starts();
      st.doc.items.forEach((x, n) => {
        if (x === i) return;
        const el = tlEls.get(x.id), left = tlX(s[n]), old = el.at.left;
        el.at.left = left; el.style.left = left + "px";
        if (!g.includes(x) && Math.abs(old - left) > .5 && motionOk()) el.animate([{ transform: `translateX(${old - left}px)` }, { transform: "none" }], { duration: 200, easing: EASE });
      });
    }
    return;
  }
  // A layer: along the time, and up or down to another lane. Locked: only to another lane.
  if (d.lock) { if (Math.abs(dx) > 12 && !d.said) { d.said = true; tieSay(i); } by = 0; }
  let at = Math.max(0, d.start + by);
  const a = snapTo(at, i.id), b = snapTo(at + i.len, i.id), use = d.lock ? null : a != null && (b == null || Math.abs(a - at) <= Math.abs(b - at - i.len)) ? a : b;
  if (use != null) at = Math.round(use === a ? a : b - i.len);
  snapLine(use);
  i.at = Math.max(0, d.start - Math.min(d.start, ...d.mates.map((x) => x.at)), at);
  for (const { l, at: from } of d.mates) {   // the other selected ones go along
    const el = tlEls.get(l.id);
    l.at = from + i.at - d.start;
    if (el) { el.style.left = tlX(l.at) + "px"; el.at.left = tlX(l.at); }
  }
  i.lane = tlNear(isSound(i), tlOff(isSound(i), base.lane) + dy);
  d.el.style.left = tlX(i.at) + "px"; d.el.at.left = tlX(i.at);
  d.el.style.transform = `translateY(${dy}px)`;
}
// While trimming, the video shows the picture at the edge.
function showEdge(i, local) {
  const k = st.doc.items.indexOf(i);
  st.t = Math.max(0, (k >= 0 ? starts()[k] : i.at) + local);
  stDraw();
}
// Picked up: the clip comes up a little. With more selected, the others fly to it and stay
// under it as a small stack, with how many there are on top (like moving apps on a phone).
function tlLift(d) {
  const others = d.group.filter((x) => x !== d.i).map((x) => tlEls.get(x.id)).filter(Boolean);
  if (!others.length) return;
  d.stack = others.map((el, n) => { el.classList.add("drag", "stacked"); el.style.zIndex = 3 - Math.min(n, 2); return { el, x: el.at.left, y: el.at.top, w: el.at.w, n: n + 1 }; });
  const badge = mk("b", "tl-count", String(d.group.length));
  d.el.append(badge); d.badge = badge;
  const step = () => {
    const k = motionOk() ? .22 : 1, g = d.el.at, gx = g.left + (d.dx || 0), gy = g.top + (d.dy || 0);
    for (const s of d.stack) {
      const off = Math.min(s.n, 3) * 5;
      s.x += (gx + off - s.x) * k; s.y += (gy + off - s.y) * k; s.w += (g.w - s.w) * k;
      s.el.style.transform = `translate(${s.x - s.el.at.left}px,${s.y - s.el.at.top}px)`; s.el.style.width = s.w + "px";
    }
    d.raf = requestAnimationFrame(step);
  };
  step();
}
// Let go: the stack goes back to the clips' places on the timeline.
function tlLand(d) {
  cancelAnimationFrame(d.raf);
  if (d.badge) { const b = d.badge; if (motionOk()) b.animate([{ opacity: 1, scale: 1 }, { opacity: 0, scale: .5 }], { duration: 140, easing: "ease-in" }).onfinish = () => b.remove(); else b.remove(); }
  const was = (d.stack || []).map((s) => ({ s, r: s.el.getBoundingClientRect() }));
  for (const { s } of was) { s.el.classList.remove("drag", "stacked"); s.el.style.transform = ""; s.el.style.zIndex = ""; }
  return () => {
    for (const { s, r } of was) {
      const to = s.el.getBoundingClientRect();
      if (motionOk() && to.width) s.el.animate([{ transform: `translate(${r.left - to.left}px,${r.top - to.top}px)`, width: r.width + "px" }, { transform: "none", width: to.width + "px" }], { duration: 260, delay: Math.min(s.n, 6) * 25, easing: EASE, fill: "backwards" });
    }
  };
}
function tlUp(e) {
  const d = tlDrag;
  if (!d || e.pointerId !== d.id) return;
  tlDrag = null;
  snapLine(null);
  if (d.kind === "seek") return;
  d.el.classList.remove("drag");
  const landing = tlLand(d);
  if (!d.moved) { if (d.kind === "move") { select(d.i.id); const at = tlFrame(e.clientX); stSeek(at); } return; }
  // One step: from how it was before the drag to how it is now.
  const now = shot();
  const from = d.el.getBoundingClientRect();
  d.el.style.transform = "";
  if (d.low) {
    tlBox.classList.remove("to-sound");
    if (e.type === "pointerup") { [st.doc.items, st.doc.layers] = JSON.parse(d.was); landing(); return looseSound(findItem(d.i.id)); }
  }
  if (now === d.was) { tlDraw(false); return landing(); }
  const after = JSON.parse(now);
  [st.doc.items, st.doc.layers] = JSON.parse(d.was);
  stEdit(() => {
    if (!d.main) { [st.doc.items, st.doc.layers] = after; return; }
    // The same objects, so texts on the clips go along.
    st.doc.items = after[0];
  }, { ripple: d.main });
  const to = d.el.getBoundingClientRect();
  if (motionOk() && d.kind === "move") d.el.animate([{ transform: `translate(${from.left - to.left}px,${from.top - to.top}px)` }, { transform: "none" }], { duration: 220, easing: EASE });
  landing();
  if (d.main && !/^[zs]/.test(d.kind)) { const k = st.doc.items.findIndex((i) => i.id === d.i.id); if (k >= 0) stSeek(d.kind === "right" ? starts()[k + 1] - 1 : starts()[k]); }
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
  const x0 = e.clientX, y0 = e.clientY, r0 = el.getBoundingClientRect(), gx = x0 - r0.left, gy = y0 - r0.top;
  let ghost = null, raf = 0, pos = null, to = null, size = 1, sizeTo = 1.06;
  const place = (v) => {
    const r = tlBox.getBoundingClientRect(), y = v.clientY - r.top + tlBox.scrollTop, inside = v.clientX > r.left && v.clientX < r.right && v.clientY > r.top && v.clientY < r.bottom;
    if (!inside) return null;
    const main = tlTop("main"); let lane = 0;
    while (lane < tlRows().up - 1 && y - main < tlOff(false, lane)) lane++;
    return { f: Math.max(0, tlFrame(v.clientX)), main: y >= main - 4 && y < main + tlMain() + 4, lane };
  };
  const paint = () => { ghost.style.transform = `translate(${pos.x}px,${pos.y}px) scale(${size})`; };
  const step = () => {
    const k = motionOk() ? .35 : 1;
    pos.x += (to.x - pos.x) * k; pos.y += (to.y - pos.y) * k; size += (sizeTo - size) * (motionOk() ? .25 : 1);
    paint(); raf = requestAnimationFrame(step);
  };
  const move = (v) => {
    if (!ghost) {
      if (Math.abs(v.clientX - x0) + Math.abs(v.clientY - y0) < 6) return;
      ghost = el.cloneNode(true); ghost.classList.add("st-ghost"); ghost.style.width = r0.width + "px"; ghost.style.height = r0.height + "px";
      ghost.style.transformOrigin = `${gx}px ${gy}px`;
      pos = { x: r0.left, y: r0.top }; to = { ...pos };
      document.body.append(ghost); el.classList.add("lifted"); stPause();
      step();
    }
    const p = place(v);
    // Over the timeline it gets smaller, as it is about to go in.
    to = { x: v.clientX - gx, y: v.clientY - gy }; sizeTo = p ? .62 : 1.06;
    $("st-tl").classList.toggle("over", !!p);
    snapLine(p ? (p.main ? starts()[cutNear(p.f)] : snapTo(p.f) ?? p.f) : null);
  };
  const up = (v) => {
    removeEventListener("pointermove", move); removeEventListener("pointerup", up); removeEventListener("pointercancel", up);
    $("st-tl").classList.remove("over"); snapLine(null);
    if (!ghost) return v.type === "pointerup" && click();
    cancelAnimationFrame(raf);
    const p = v.type === "pointerup" && place(v), g = ghost, done = () => { g.remove(); el.classList.remove("lifted"); };
    if (!motionOk()) done();
    // Dropped: it melts into the timeline. Not dropped: back to where it came from.
    else if (p) g.animate([{ opacity: 1 }, { opacity: 0, transform: `translate(${pos.x}px,${pos.y + 10}px) scale(${size * .7})` }], { duration: 160, easing: "ease-in", fill: "forwards" }).onfinish = done;
    else g.animate([{ transform: g.style.transform }, { transform: `translate(${r0.left}px,${r0.top}px) scale(1)` }], { duration: 280, easing: EASE, fill: "forwards" }).onfinish = done;
    if (p) drop(Math.round(p.main ? p.f : snapTo(p.f) ?? p.f), p.main, p.lane);
  };
  addEventListener("pointermove", move); addEventListener("pointerup", up); addEventListener("pointercancel", up);
  e.preventDefault();
}
