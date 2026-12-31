// Effects on a clip (0.10): a look, light and color, sharper, dark edges, film bars, a shake and
// a mirror. src-tauri/src/look.rs makes the export with the same sums: change the two together.
//   item.fx = { look, la, bri, con, sat, warm, sharp, vig, bars, shakes: [{ t, len, s }] }, item.flip
//   Everything is left out while it does nothing. la: how much of the look (1 = all of it).
//   shakes[].t is a time in the file, so it stays with its moment after a split, trim or speed.
const LOOKS = {
  "": { name: K("Normal") },
  warm: { name: K("Warm"), warm: .55, sat: .08, con: .04 },
  cold: { name: K("Cold"), warm: -.55, sat: .02, con: .05 },
  vivid: { name: K("Vivid"), sat: .38, con: .12 },
  movie: { name: K("Movie"), warm: .18, sat: -.18, con: .18, bri: -.02 },
  old: { name: K("Old"), warm: .75, sat: -.55, con: -.1, bri: .03 },
  gray: { name: K("Gray"), sat: -1, con: .1 },
};
// ---------- the sums ----------
/** Color as one table: rows for red, green and blue, each [r, g, b, plus]. null = nothing to do. */
function lookMatrix(fx) {
  const L = LOOKS[fx?.look || ""] || LOOKS[""], a = fx?.la ?? 1, get = (k) => (L[k] || 0) * a + (fx?.[k] || 0);
  const bri = get("bri"), con = 1 + get("con"), sat = Math.max(0, 1 + get("sat")), warm = get("warm");
  if (!bri && con === 1 && sat === 1 && !warm) return null;
  const gain = [1 + .16 * warm, 1 + .02 * warm, 1 - .2 * warm], lum = [.2126, .7152, .0722];
  return gain.map((g, r) => [...lum.map((l, c) => clamp(g * con * (l * (1 - sat) + (r === c ? sat : 0)), -2, 2)), clamp(g * (.5 - .5 * con + .3 * bri), -2, 2)]);
}
/** A knock that dies out: where the picture is n frames after it began. x, y in heights, k = size. */
function shakeAt(i, local) {
  for (const s of i.fx?.shakes || []) {
    const n = local - shakeAtOf(i, s);
    if (n < 0 || n >= s.len) continue;
    const a = .03 * s.s * (1 - n / s.len) ** 2;
    return { x: a * (.6 * Math.sin(n * .9) + .4 * Math.sin(n * 1.7 + 1)), y: a * (.6 * Math.sin(n * 1.1 + 2) + .4 * Math.sin(n * 2.1)), k: 1 + 2 * a };
  }
  return null;
}

// ---------- showing it ----------
let lookSvg = null, lookCount = 0, lookOff = false;
function lookNode(tag, set, ...kids) { const e = document.createElementNS("http://www.w3.org/2000/svg", tag); for (const k in set) e.setAttribute(k, set[k]); e.append(...kids); return e; }
const lookValues = (m) => m.map((r) => `${r[0]} ${r[1]} ${r[2]} 0 ${r[3]}`).join(" ") + " 0 0 0 1 0";
function lookFilter(e, m, sharp, px) {
  if (!m && !sharp) { e.style.filter = ""; return; }
  if (!lookSvg) { lookSvg = lookNode("svg", { width: 0, height: 0, "aria-hidden": "true", class: "fx-svg" }); document.body.append(lookSvg); }
  if (!e.look) { for (const f of [...lookSvg.children]) if (!f.of.isConnected) f.remove(); e.look = lookNode("filter", { id: "fx-l" + ++lookCount, x: 0, y: 0, width: 1, height: 1, "color-interpolation-filters": "sRGB" }); e.look.of = e; }
  if (!e.look.isConnected) lookSvg.append(e.look);
  e.look.replaceChildren(...(m ? [lookNode("feColorMatrix", { values: lookValues(m), result: "c" })] : [lookNode("feOffset", { result: "c" })]),
    ...(sharp ? [lookNode("feGaussianBlur", { stdDeviation: 1.73 * px }), lookNode("feComponentTransfer", { result: "b" }, lookNode("feFuncA", { type: "linear", slope: 1000 })), lookNode("feComposite", { in: "c", in2: "b", operator: "arithmetic", k1: 0, k2: 1 + 1.5 * sharp, k3: -1.5 * sharp, k4: 0 })] : []));
  e.style.filter = `url(#${e.look.id})`;
}
// From lay(): the picture is in its place, now what is done to it.
/** The same for a text: only color and a mirror; its shadow and glow are drawn with it (drawText). */
function lookText(r, i) {
  const key = JSON.stringify([i.fx, i.flip, scale, lookOff]);
  if (r.lookKey === key) return;
  r.lookKey = key;
  lookFilter(r.el, lookOff ? null : lookMatrix(i.fx), 0, scale);
  r.el.style.scale = i.flip && !lookOff ? "-1 1" : "";
}
function lookDraw(r, i, local) {
  const fx = lookOff ? null : i.fx, main = inMain(i.id), W = st.doc.w, H = st.doc.h, z = main && fx?.bars ? zoomAt(i, local) : null, k = main && fx?.shakes ? shakeAt(i, local) : null;
  const bars = main && fx?.bars ? fx.bars * (fx.barsGo ? fadeAt(i.len, fx.barsGo, fx.barsGo, local) ** 2 * (3 - 2 * fadeAt(i.len, fx.barsGo, fx.barsGo, local)) : 1) : 0;
  const key = JSON.stringify([r.css, i.frame, !main && moveAny(i), fx, i.flip, scale, z, lookOff, bars]);
  if (r.lookKey !== key) {
    r.lookKey = key;
    const q = rectOf(i), [l, t] = val(i, "crop"), m = stMedia(i), rot = val(i, "rot");
    lookFilter(r.el, lookMatrix(fx), fx?.sharp, scale);
    if (i.flip && !lookOff) { r.el.style.scale = "-1 1"; r.el.style.transformOrigin = `${pct(l * m.w * q.f + q.w / 2, m.w * q.f)} ${pct(t * m.h * q.f + q.h / 2, m.h * q.f)}`; } else r.el.style.scale = "";
    const part = (k, on) => { if (on && !r[k]) { r[k] = mk("div", "fx-" + k); r.veil.before(r[k]); } if (r[k]) r[k].style.display = on ? "" : "none"; return on ? r[k].style : null; };
    const v = part("vig", fx?.vig);
    if (v) {
      const [x0, y0, x1, y1] = rot || !main && layWhole(i) ? [q.x, q.y, q.x + q.w, q.y + q.h] : [Math.max(0, q.x), Math.max(0, q.y), Math.min(W, q.x + q.w), Math.min(H, q.y + q.h)], R = Math.hypot(x1 - x0, y1 - y0) / 2, stops = [];
      for (let n = 0; n <= 16; n++) stops.push(`rgb(0 0 0 / ${(1 - Math.cos(n / 16 * 1.1 * fx.vig) ** 4).toFixed(4)}) ${n / 16 * 100}%`);
      v.left = pct(x0, W); v.top = pct(y0, H); v.width = pct(x1 - x0, W); v.height = pct(y1 - y0, H); v.rotate = rot ? rot + "deg" : "";
      v.borderRadius = i.frame && !main ? frameRadius(i.frame, q.w, q.h) * scale + "px" : "";
      v.background = `radial-gradient(circle ${R * scale}px at center, ${stops.join(", ")})`;
    }
    // On a camera or photo the bars are part of the picture, and the border lies over all of it.
    const box = (e, round) => { e.left = pct(q.x, W); e.top = pct(q.y, H); e.width = pct(q.w, W); e.height = pct(q.h, H); e.rotate = rot ? rot + "deg" : ""; e.borderRadius = round + "px"; }, round = i.frame ? frameRadius(i.frame, q.w, q.h) * scale : 0;
    const bb = !main && part("barbox", fx?.bars), line = !main && part("line", i.frame?.line);
    if (bb) { box(bb, round); const n = fx.bars * 100; bb.background = `linear-gradient(#000 ${n}%, transparent ${n}% ${100 - n}%, #000 ${100 - n}%)`; }
    if (line) { box(line, 0); r.line.replaceChildren(frameDraw(i.frame, q.w, q.h)); r.veil.before(r.line); }
    // The bars stay where they are while the picture zooms.
    for (const top of [true, false]) {
      const b = part(top ? "bar1" : "bar2", main && fx?.bars);
      if (!b) continue;
      const s = z?.s || 1, zy = z?.y ?? .5, edge = zy + ((top ? bars : 1 - bars) - zy) / s;
      b.top = top ? "-1px" : edge * 100 + "%"; b.bottom = top ? (1 - edge) * 100 + "%" : "-1px";
    }
  }
  // About the middle, while the zoom has its own point.
  const zm = k ? zoomAt(i, local) : null;
  const css = k ? `translate(${(k.x * H + (.5 - (zm?.x ?? .5)) * W * (1 - k.k)) * scale}px,${(k.y * H + (.5 - (zm?.y ?? .5)) * H * (1 - k.k)) * scale}px) scale(${k.k})` : "";
  if (main && r.shook !== css) r.wrap.style.transform = r.shook = css;
}

// ---------- choosing ----------
const canLook = (i) => i && !i.hide && (!i.m || stMedia(i) && !isSound(i) && !stMedia(i).gone);
/** What a click works on: what is selected, else the clip at the line. */
function lookOn() {
  const v = [...st.sel].map(findItem).filter(canLook);
  if (v.length) return v;
  const m = itemAt(Math.min(Math.floor(st.t), mainLen() - 1));
  return m && canLook(m.i) ? [m.i] : [];
}
// Values that do nothing are not kept, so a project stays small and as it was.
function lookSet(i, k, v) {
  const fx = { ...i.fx };
  if (!v || (k === "la" && v === 1) || (Array.isArray(v) && !v.length)) delete fx[k]; else fx[k] = v;
  if (k === "look" && !v) delete fx.la;
  if (Object.keys(fx).length) i.fx = fx; else delete i.fx;
}
function lookDo(f) {
  const v = lookOn();
  if (!v.length) return moSay(T("Put a clip on the timeline first."));
  stEdit(() => v.forEach(f));
  // Next to it there is room for the sliders; on a small window the tiles stay.
  if (!st.sel.size && innerWidth > 900) select(v[0].id);
  inspect(); lookMarks();
}
// Ready-made edits: a look with bars, a zoom, a shake and the transitions around the clip in one click.
// What such an edit adds is marked `by` that clip, and goes when it is switched off. What was there stays.
const STYLES = {
  cinema: { name: K("Cinema"), fx: { look: "movie", bars: .11, barsGo: 45, vig: .3 } },
  action: { name: K("Action"), fx: { look: "vivid", sharp: .4 }, zoom: "hit", trans: "whip" },
  memory: { name: K("Memory"), fx: { look: "old", vig: .7 }, zoom: "slow", trans: "flash" },
  dream: { name: K("Dream"), fx: { look: "warm", bri: .1 }, zoom: "slow", trans: "blur" },
  drama: { name: K("Drama"), fx: { look: "gray", bars: .11, barsGo: 45, vig: .5 }, zoom: "slow", trans: "black" },
  night: { name: K("Night"), fx: { look: "cold", bri: -.12, vig: .9 }, trans: "fade" },
};
function styleSet(i, k) {
  const S = STYLES[k], v = st.doc.items, n = v.indexOf(i), around = n < 0 ? [] : [n > 0 && i, v[n + 1]].filter(Boolean);
  const own = (i.fx?.shakes || []).filter((s) => !s.by);
  if (i.fx?.style || S) i.fx = { ...S?.fx, ...(S ? { style: k } : {}), ...(own.length ? { shakes: own } : {}) };
  if (i.fx && !Object.keys(i.fx).length) delete i.fx;
  if (i.zooms) { i.zooms = i.zooms.filter((z) => !z.by); if (!i.zooms.length) delete i.zooms; }
  for (const x of around) if (x.trans?.by === i.id) delete x.trans;
  if (!S || n < 0) return;
  if (S.zoom && !i.zooms && i.len >= 30) i.zooms = [S.zoom === "hit" ? { at: 0, len: Math.min(50, i.len), s: 1.35, x: .5, y: .5, ease: 18, bounce: true, by: i.id }
    : { at: 0, len: i.len, s: 1, x: .5, y: .5, ease: 1, way: "slow", to: { x: .5, y: .5, s: 1.18 }, by: i.id }];
  if (S.zoom === "hit" && !own.length) i.fx.shakes = [{ t: +srcTime(i, 0).toFixed(4), len: Math.min(45, i.len), s: 1, by: i.id }];
  if (S.trans) for (const x of around) x.trans ||= { kind: S.trans, len: FX[S.trans].len, ...(FX[S.trans].dirs ? { dir: "left" } : {}), by: i.id };
}
function styleDo(k) {
  const v = lookOn(), on = v.length && v.every((i) => i.fx?.style === k);
  st.zoom = null;
  lookDo((i) => styleSet(i, on ? "" : k));
  if (on || v.length !== 1) return;
  const at = inMain(v[0].id) ? tmStart(v[0]) : v[0].at;
  stSeek(Math.max(0, at - 30)); st.stopAt = at + Math.min(v[0].len, 180); stPlay();
}
const LOOK_TEXT = [["shadow", K("Shadow"), 1], ["glow", K("Glow"), 1]];
const lookHas = (i, k) => (LOOK_TEXT.some((x) => x[0] === k) ? !i.m : !!i.m);   // which of these a text has, and which a picture
const LOOK_MORE = [["sharp", K("Sharper"), .5], ["vig", K("Dark edges"), .6], ["bars", K("Film bars"), .09]];
function lookStill(e, i) {
  const m = i && stMedia(i);
  if (i && !i.m) { e.textContent = "Aa"; e.classList.add("fx-aa"); return; }
  if (!m) return;
  if (m.kind === "image") { e.style.background = `url("${encodeURI(convertFileSrc(m.path))}") 50% / cover`; return; }
  const v = artOf(m, "strip");
  if (!v) { if ((e.tries = (e.tries || 0) + 1) < 20) setTimeout(() => e.isConnected && lookStill(e, i), 250); return; }
  const [file, n, every] = v, k = clamp(Math.floor((val(i, "in") + i.len / FPS * val(i, "speed") / 2) / every), 0, n - 1);
  e.style.background = `url("${convertFileSrc(file)}") ${n > 1 ? k / (n - 1) * 100 : 0}% 50% / ${n * 100}% 100%`;
}
function lookPanel() {
  const i = lookOn()[0], grid = mk("div", "fx-looks"), more = mk("div", "fx-looks two");
  const tile = (name, fx, flip, click) => {
    const b = mk("button", "fx-look"), pic = mk("i", "fx-still"), u = mk("u");
    pic.append(u); b.append(pic, mk("span", "", name)); b.title = name; b.onclick = click;
    lookStill(u, i); setTimeout(() => lookFilter(u, lookMatrix(fx), fx.sharp, .6));
    if (flip) u.style.scale = "-1 1";
    if (fx.shadow) u.style.textShadow = "3px 3px 4px #000"; if (fx.glow) u.style.textShadow = "0 0 9px #fff, 0 0 9px #fff";
    if (fx.vig) pic.append(mk("i", "fx-still-vig"));
    if (fx.bars) pic.append(mk("i", "fx-still-bars"));
    return b;
  };
  grid.append(...Object.keys(LOOKS).map((k) => { const b = tile(T(LOOKS[k].name), { look: k }, false, () => lookDo((x) => lookSet(x, "look", k))); b.dataset.look = k; return b; }));
  const toggle = (get, set) => () => { const on = lookOn().every(get); lookDo((x) => set(x, !on)); };
  more.append(...(i && !i.m ? LOOK_TEXT : LOOK_MORE).map(([k, name, v]) => { const b = tile(T(name), { [k]: k === "sharp" ? 1 : v }, false, toggle((x) => x.fx?.[k] || !lookHas(x, k), (x, on) => { if (lookHas(x, k)) lookSet(x, k, on ? v : 0); })); b.dataset.more = k; return b; }));
  const mirror = tile(T("Mirror"), {}, true, toggle((x) => x.flip, (x, on) => { if (on) x.flip = true; else delete x.flip; })); mirror.dataset.more = "flip";
  more.append(mirror);
  const shake = btn(T("Shake at this moment"), lookShake, "wide");
  setTimeout(lookMarks);
  const ready = mk("div", "fx-looks");
  ready.append(...Object.entries(STYLES).map(([k, s]) => { const b = tile(T(s.name), s.fx, false, () => styleDo(k)); b.dataset.style = k; return b; }));
  return [i && !i.m ? null : block(T("Ready-made"), ready), block(T("Color"), grid), block(T("Extra"), more, shake), ...(window.hidePanel?.() || [])].filter(Boolean);
}
// ---------- the shake: a block of its own on the timeline ----------
// st.zoom = "s0", "s1"…: that shake is the one you clicked, as a number is for a zoom.
const shakeAtOf = (i, q) => (i.slow ? tmLocal(i, q.t) : (q.t - val(i, "in")) / val(i, "speed") * FPS);   // its first frame in the item
const shakeOn = () => { const i = only(), n = /^s\d/.test(st.zoom) ? +st.zoom.slice(1) : -1; return i?.fx?.shakes?.[n] ? { i, n, q: i.fx.shakes[n] } : null; };
const shakeEdit = (id, n, f) => { const i = findItem(id), w = (i.fx?.shakes || []).map((q) => ({ ...q })); if (w[n]) { f(w[n]); lookSet(i, "shakes", w); } };
function shakeOff() { const { i, n } = shakeOn(); st.zoom = null; stEdit(() => { const x = findItem(i.id); lookSet(x, "shakes", x.fx.shakes.filter((_, k) => k !== n)); }); }
const SHAKE_PIC = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 20 13.5 10.5M11.5 8.5l4 4M17 3v4M15 5h4M20.5 11v3M19 12.5h3M8.5 3.5v3M7 5h3"/></svg>';
/** A magic wand for each shake. Those that would lie on top of each other are one wand with their number. */
function shakeBlocks(i) {
  const least = 24, all = (i.fx?.shakes || []).map((q, n) => ({ n, at: shakeAtOf(i, q), end: shakeAtOf(i, q) + q.len })).filter((x) => x.end > 0 && x.at < i.len).sort((a, b) => a.at - b.at), groups = [];
  for (const x of all) {
    const left = Math.max(0, Math.min(x.at * st.pps, i.len * st.pps - least)), right = Math.max(left + least, x.end * st.pps), g = groups.at(-1);
    if (g && left < g.right - 1) { g.of.push(x.n); g.right = Math.max(g.right, right); } else groups.push({ left, right, of: [x.n] });
  }
  return groups.map((g) => {
    const on = st.sel.has(i.id) && g.of.some((n) => st.zoom === "s" + n), b = mk("div", "tl-zoom knock" + (on ? " on" : ""));
    b.innerHTML = SHAKE_PIC;
    if (g.of.length > 1) { b.append(mk("b", "", String(g.of.length))); b.dataset.many = g.of.join(); b.title = T("Click to choose the next one."); }
    else { b.append(mk("i", "z-r")); b.title = T("Drag to move. Drag the end to change the length."); }
    b.dataset.shake = "s" + g.of[0];
    b.style.left = g.left + "px"; b.style.width = g.right - g.left - 1 + "px";
    return b;
  });
}
/** Choose shake `n` of a clip and show it. */
function shakePick(i, n) {
  if (!st.sel.has(i.id) || st.sel.size > 1) select(i.id);
  st.zoom = "s" + n; stSeek(tmStart(i) + Math.max(0, Math.round(shakeAtOf(i, i.fx.shakes[n])))); tlMarks(); inspect();
}
function shakeDrag(d, by) {
  const { i, base } = d, n = +st.zoom.slice(1), q = base.fx.shakes[n], a = Math.round(shakeAtOf(base, q)), end = a + q.len, skip = [a, end].map((x) => d.start + x);
  const all = base.fx.shakes.filter((x) => x !== q).map((x) => [shakeAtOf(base, x), x.len]), lo = Math.max(0, ...all.filter((x) => x[0] < a).map((x) => x[0] + x[1])), hi = Math.min(i.len, ...all.filter((x) => x[0] > a).map((x) => x[0]));
  const s = snapTo(d.start + (d.kind === "slen" ? end : a) + by, null, { skip });
  if (s != null) by = Math.round(s - d.start - (d.kind === "slen" ? end : a));
  snapLine(s);
  let at = a;
  shakeEdit(i.id, n, (x) => {
    x.t = q.t; x.len = q.len;
    if (d.kind === "slen") x.len = Math.round(clamp(q.len + by, 10, Math.max(10, hi - a)));
    else { at = clamp(a + by, lo, Math.max(lo, hi - q.len)); x.t = +srcTime(i, at).toFixed(4); }
  });
  tlFillZooms(d.el, i); stSeek(d.start + Math.round(at));
}
/** A knock from the line on, for a hit or an explosion: on what is selected there, else on the clip. */
function lookShake() {
  const now = Math.floor(st.t), sel = only(), m = sel && !inMain(sel.id) && canLook(sel) && now >= sel.at && now < sel.at + sel.len ? { i: sel, at: sel.at } : itemAt(now);
  if (!m || !canLook(m.i)) return moSay(T("Put a clip on the timeline first."));
  const n = now - m.at, t = +srcTime(m.i, n).toFixed(4), was = (m.i.fx?.shakes || []).filter((q) => { const a = shakeAtOf(m.i, q); return n + 45 <= a || n >= a + q.len; });
  const all = [...was, { t, len: 45, s: 1 }].sort((a, b) => a.t - b.t);
  if (!st.sel.has(m.i.id) || st.sel.size > 1) select(m.i.id);
  st.zoom = "s" + all.findIndex((q) => q.t === t);
  stEdit(() => lookSet(m.i, "shakes", all));
  stSeek(Math.max(0, st.t - 15)); st.stopAt = st.t + 75; stPlay();
}
/** On the right: only the shake you clicked on the timeline. A clip can have twenty of them. */
function shakePanel(i) {
  const on = shakeOn();
  if (!on || on.i !== i) return null;
  const { n, q } = on, at = Math.max(0, Math.round(shakeAtOf(i, q))), get = (k) => findItem(i.id)?.fx?.shakes?.[n]?.[k] ?? 0;
  const c = mk("div", "st-zoomed on");
  const all = i.fx.shakes.map((x, k) => k).sort((a, b) => i.fx.shakes[a].t - i.fx.shakes[b].t), k = all.indexOf(n);
  if (all.length > 1) {
    const nav = mk("div", "knock-nav"), go = (d, name, way) => { const b = btn("", () => shakePick(i, all[k + d]), "small"); b.innerHTML = `<svg class="ico" viewBox="0 0 24 24" aria-hidden="true"><path d="${way}"/></svg>`; b.title = name; b.setAttribute("aria-label", name); b.disabled = all[k + d] == null; return b; };
    nav.append(go(-1, T("Previous"), "M15 5l-7 7 7 7"), mk("span", "", `${k + 1} / ${all.length}`), go(1, T("Next"), "M9 5l7 7-7 7")); c.append(nav);
  }
  c.append(slider(T("How hard"), { min: 10, max: 300, get: () => get("s") * 100, set: (x) => shakeEdit(i.id, n, (w) => { w.s = x / 100; }), fmt: pctText, key: "fxsh" + n + i.id, tick: 100 }),
    slider(T("How long"), { min: 10, max: Math.max(10, Math.min(240, i.len - at)), get: () => get("len"), set: (x) => shakeEdit(i.id, n, (w) => { w.len = x; }), fmt: secsText, key: "fxsl" + n + i.id }),
    btn(T("Remove this shake"), shakeOff, "small"));
  return block(TF("Shake at {time}", { time: stTime(tmStart(i) + at) }), c);
}
(TM.panel.place ||= []).push((i) => shakePanel(i));
function lookMarks() {
  const v = st.doc ? lookOn() : [], mark = (b, on) => { b.classList.toggle("on", on); b.setAttribute("aria-pressed", String(on)); };
  for (const b of document.querySelectorAll("#st-panel [data-style]")) mark(b, v.length > 0 && v.every((i) => i.fx?.style === b.dataset.style));
  for (const b of document.querySelectorAll("#st-panel [data-look]")) mark(b, v.length > 0 && v.every((i) => (i.fx?.look || "") === b.dataset.look));
  for (const b of document.querySelectorAll("#st-panel [data-more]")) mark(b, v.length > 0 && v.every((i) => (b.dataset.more === "flip" ? i.flip : i.fx?.[b.dataset.more])));
}
/** On the right: how much of it, for the clip that is selected. */
function lookBlock(i) {
  if (!canLook(i)) return null;
  setTimeout(lookMarks);
  const fx = i.fx || {}, main = inMain(i.id), any = i.fx || i.flip;
  if (!any) return block(T("Effects"), btn(T("Choose an effect"), () => { stTab("effects"); }, "wide"));
  const s = (name, k, min, max, by = 100) => slider(name, { min, max, get: () => (i.fx?.[k] ?? (k === "la" ? 1 : 0)) * by, set: (x) => lookSet(i, k, x / by), fmt: pctText, key: "fx" + k + i.id, tick: min < 0 ? 0 : undefined }), v = [];
  if (fx.look) v.push(slider(T((LOOKS[fx.look] || LOOKS[""]).name), { min: 5, max: 150, get: () => (i.fx?.la ?? 1) * 100, set: (x) => lookSet(i, "la", x / 100), fmt: pctText, key: "fxla" + i.id, tick: 100 }));
  if (fx.sharp) v.push(s(T("Sharper"), "sharp", 5, 100));
  if (fx.vig) v.push(s(T("Dark edges"), "vig", 10, 100));
  if (fx.bars) v.push(s(T("Film bars"), "bars", 2, 25), main && chips("", [[0, T("Always there")], [45, T("Slide in and out")]], fx.barsGo ? 45 : 0, (x) => stEdit(() => lookSet(i, "barsGo", x))));
  if (fx.shadow) v.push(s(T("Shadow"), "shadow", 10, 200));
  if (fx.glow) v.push(s(T("Glow"), "glow", 10, 150));
  const d = mk("details", "st-more"); d.append(mk("summary", "", T("Light and color")), s(T("Light"), "bri", -100, 100), s(T("Contrast"), "con", -50, 50), s(T("Color"), "sat", -100, 60), s(T("Warmer"), "warm", -100, 100));
  d.open = lookBlock.open || false; d.addEventListener("toggle", () => { lookBlock.open = d.open; });
  const hold = btn(T("Hold to compare"), null, "wide"), off = (on) => { if (lookOff !== on) { lookOff = on; stDraw(); } };
  hold.onpointerdown = (e) => { hold.setPointerCapture(e.pointerId); off(true); }; hold.onpointerup = hold.onpointercancel = hold.onblur = () => off(false);
  hold.onkeydown = (e) => { if (e.key === "Enter") { e.preventDefault(); off(true); } }; hold.onkeyup = () => off(false);
  const v2 = [hold];
  if (main && i.fx && st.doc.items.length > 1) v2.push(btn(T("The same on all clips"), () => { const { shakes, ...rest } = i.fx; stEdit(() => { for (const x of st.doc.items) if (x !== i && canLook(x)) { const own = x.fx?.shakes; if (Object.keys(rest).length) x.fx = { ...rest }; else delete x.fx; if (own) lookSet(x, "shakes", own); } }); moSay(T("Now on all clips. Ctrl+Z goes back.")); }, "wide"));
  v2.push(btn(T("All effects off"), () => stEdit(() => { styleSet(i, ""); delete i.fx; delete i.flip; }), "wide"));
  return block(T("Effects"), ...v, d, ...v2);
}
