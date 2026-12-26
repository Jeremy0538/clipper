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
    const n = local - (s.t - val(i, "in")) / val(i, "speed") * FPS;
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
function lookDraw(r, i, local) {
  const fx = lookOff ? null : i.fx, main = inMain(i.id), W = st.doc.w, H = st.doc.h, z = main && fx?.bars ? zoomAt(i, local) : null, k = main && fx?.shakes ? shakeAt(i, local) : null;
  const key = JSON.stringify([r.css, fx, i.flip, scale, z, lookOff]);
  if (r.lookKey !== key) {
    r.lookKey = key;
    const q = rectOf(i), [l, t] = val(i, "crop"), m = stMedia(i), rot = val(i, "rot");
    lookFilter(r.el, lookMatrix(fx), fx?.sharp, scale);
    if (i.flip && !lookOff) { r.el.style.scale = "-1 1"; r.el.style.transformOrigin = `${pct(l * m.w * q.f + q.w / 2, m.w * q.f)} ${pct(t * m.h * q.f + q.h / 2, m.h * q.f)}`; } else r.el.style.scale = "";
    const part = (k, on) => { if (on && !r[k]) { r[k] = mk("div", "fx-" + k); r.veil.before(r[k]); } if (r[k]) r[k].style.display = on ? "" : "none"; return on ? r[k].style : null; };
    const v = part("vig", fx?.vig);
    if (v) {
      const [x0, y0, x1, y1] = rot ? [q.x, q.y, q.x + q.w, q.y + q.h] : [Math.max(0, q.x), Math.max(0, q.y), Math.min(W, q.x + q.w), Math.min(H, q.y + q.h)], R = Math.hypot(x1 - x0, y1 - y0) / 2, stops = [];
      for (let n = 0; n <= 16; n++) stops.push(`rgb(0 0 0 / ${(1 - Math.cos(n / 16 * 1.1 * fx.vig) ** 4).toFixed(4)}) ${n / 16 * 100}%`);
      v.left = pct(x0, W); v.top = pct(y0, H); v.width = pct(x1 - x0, W); v.height = pct(y1 - y0, H); v.rotate = rot ? rot + "deg" : "";
      v.background = `radial-gradient(circle ${R * scale}px at center, ${stops.join(", ")})`;
    }
    // The bars stay where they are while the picture zooms.
    for (const top of [true, false]) {
      const b = part(top ? "bar1" : "bar2", main && fx?.bars);
      if (!b) continue;
      const s = z?.s || 1, zy = z?.y ?? .5, edge = zy + ((top ? fx.bars : 1 - fx.bars) - zy) / s;
      b.top = top ? "-1px" : edge * 100 + "%"; b.bottom = top ? (1 - edge) * 100 + "%" : "-1px";
    }
  }
  // About the middle, while the zoom has its own point.
  const zm = k ? zoomAt(i, local) : null;
  const css = k ? `translate(${(k.x * H + (.5 - (zm?.x ?? .5)) * W * (1 - k.k)) * scale}px,${(k.y * H + (.5 - (zm?.y ?? .5)) * H * (1 - k.k)) * scale}px) scale(${k.k})` : "";
  if (r.shook !== css) r.wrap.style.transform = r.shook = css;
}

// ---------- choosing ----------
const canLook = (i) => i && stMedia(i) && !isSound(i) && !stMedia(i).gone;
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
const LOOK_MORE = [["sharp", K("Sharper"), .5], ["vig", K("Dark edges"), .6], ["bars", K("Film bars"), .09]];
function lookStill(e, i) {
  const m = i && stMedia(i);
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
    if (fx.vig) pic.append(mk("i", "fx-still-vig"));
    if (fx.bars) pic.append(mk("i", "fx-still-bars"));
    return b;
  };
  grid.append(...Object.keys(LOOKS).map((k) => { const b = tile(T(LOOKS[k].name), { look: k }, false, () => lookDo((x) => lookSet(x, "look", k))); b.dataset.look = k; return b; }));
  const toggle = (get, set) => () => { const on = lookOn().every(get); lookDo((x) => set(x, !on)); };
  more.append(...LOOK_MORE.map(([k, name, v]) => { const b = tile(T(name), { [k]: k === "sharp" ? 1 : v }, false, toggle((x) => x.fx?.[k], (x, on) => lookSet(x, k, on ? v : 0))); b.dataset.more = k; return b; }));
  const mirror = tile(T("Mirror"), {}, true, toggle((x) => x.flip, (x, on) => { if (on) x.flip = true; else delete x.flip; })); mirror.dataset.more = "flip";
  more.append(mirror);
  const shake = btn(T("Shake at the line"), lookShake, "wide");
  setTimeout(lookMarks);
  return [hint(T("For the clip you picked, or the one at the line.")), block(T("Color"), grid), block(T("Extra"), more, shake), ...(window.hidePanel?.() || [])];
}
/** A knock from the line on, for a hit or an explosion. */
function lookShake() {
  const m = itemAt(Math.floor(st.t));
  if (!m || !canLook(m.i)) return moSay(T("Put a clip on the timeline first."));
  const t = +srcTime(m.i, Math.floor(st.t) - m.at).toFixed(4), was = (m.i.fx?.shakes || []).filter((s) => Math.abs(s.t - t) > .3);
  stEdit(() => lookSet(m.i, "shakes", [...was, { t, len: 45, s: 1 }].sort((a, b) => a.t - b.t)));
  if (innerWidth > 900) select(m.i.id);
  stSeek(st.t - 15); st.stopAt = st.t + 75; stPlay();
}
function lookMarks() {
  const v = st.doc ? lookOn() : [], mark = (b, on) => { b.classList.toggle("on", on); b.setAttribute("aria-pressed", String(on)); };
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
  if (fx.bars && main) v.push(s(T("Film bars"), "bars", 2, 25));
  if (main) (fx.shakes || []).forEach((q, n) => v.push(slider(TF("Shake at {time}", { time: stTime(starts()[st.doc.items.indexOf(i)] + Math.max(0, Math.round((q.t - val(i, "in")) / val(i, "speed") * FPS))) }), { min: 0, max: 200, get: () => (i.fx?.shakes?.[n]?.s ?? 0) * 100, set: (x) => { const w = [...(i.fx?.shakes || [])]; if (w[n]) { w[n] = { ...w[n], s: x / 100 }; lookSet(i, "shakes", w); } }, fmt: (x) => (x ? pctText(x) : T("Off")), key: "fxsh" + n + i.id })));
  const d = mk("details", "st-more"); d.append(mk("summary", "", T("Light and color")), s(T("Light"), "bri", -100, 100), s(T("Contrast"), "con", -50, 50), s(T("Color"), "sat", -100, 60), s(T("Warmer"), "warm", -100, 100));
  d.open = lookBlock.open || false; d.addEventListener("toggle", () => { lookBlock.open = d.open; });
  const hold = btn(T("Hold to see it without"), null, "wide"), off = (on) => { if (lookOff !== on) { lookOff = on; stDraw(); } };
  hold.onpointerdown = (e) => { hold.setPointerCapture(e.pointerId); off(true); }; hold.onpointerup = hold.onpointercancel = hold.onblur = () => off(false);
  hold.onkeydown = (e) => { if (e.key === "Enter") { e.preventDefault(); off(true); } }; hold.onkeyup = () => off(false);
  const v2 = [hold];
  if (main && i.fx && st.doc.items.length > 1) v2.push(btn(T("The same on all clips"), () => { const { shakes, ...rest } = i.fx; stEdit(() => { for (const x of st.doc.items) if (x !== i && canLook(x)) { const own = x.fx?.shakes; if (Object.keys(rest).length) x.fx = { ...rest }; else delete x.fx; if (own) lookSet(x, "shakes", own); } }); moSay(T("Now on all clips. Ctrl+Z goes back.")); }, "wide"));
  v2.push(btn(T("All effects off"), () => stEdit(() => { delete i.fx; delete i.flip; }), "wide"));
  return block(T("Effects"), ...v, d, ...v2);
}
