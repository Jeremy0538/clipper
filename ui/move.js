// How a text, photo or camera comes in, moves and goes (0.10), and the border around a camera.
// src-tauri/src/moves.rs makes the export with the same sums: change the two together.
//   layer.fxIn, fxOut   how it comes in and goes, during fin and fout; without one it fades
//   layer.fxLoop        what it does all the time; moveAt: frames of that already gone (after a split)
//   layer.frame = { shape: "" | "round" | "circle", line: part of the smallest side, color, glow }
const MOVES = { fade: K("Fade"), zoom: K("Zoom"), pop: K("Pop"), left: K("From the left"), right: K("From the right"), up: K("From below"), down: K("From above"), spin: K("Spin") };
const MOVES_OUT = { fade: K("Fade"), zoom: K("Zoom"), pop: K("Pop"), left: K("To the left"), right: K("To the right"), up: K("To below"), down: K("To above"), spin: K("Spin") };
const LOOPS = { float: K("Float"), pulse: K("Pulse"), shake: K("Shake"), wobble: K("Wobble"), slow: K("Slow zoom") };
/** q: 0 = gone, 1 = in its place. dx, dy in parts of the video, s = size, r = degrees, o = how solid. */
function moveOf(kind, q) {
  const e = 1 - (1 - q) ** 3, v = { dx: 0, dy: 0, s: 1, r: 0, o: 1 };
  if (kind === "zoom") { v.s = .3 + .7 * e; v.o = q; }
  else if (kind === "pop") { v.s = q < .6 ? .2 + .98 * q / .6 : q < .8 ? 1.18 - .24 * (q - .6) / .2 : .94 + .06 * (q - .8) / .2; v.o = Math.min(1, q / .6); }
  else if (kind === "left") v.dx = e - 1; else if (kind === "right") v.dx = 1 - e;
  else if (kind === "up") v.dy = 1 - e; else if (kind === "down") v.dy = e - 1;
  else if (kind === "spin") { v.s = .2 + .8 * e; v.r = -270 * (1 - e); v.o = q; }
  else v.o = q;
  return v;
}
/** f: frames since it began. dx, dy here in parts of the thing itself. */
function loopOf(kind, f) {
  const w = (n) => 2 * Math.PI * f / n;
  return { x: kind === "shake" ? .02 * Math.sin(w(20)) : 0, y: kind === "float" ? -.04 * Math.cos(w(156)) : kind === "shake" ? .01 * Math.sin(2 * w(20)) : 0,
    s: kind === "pulse" ? 1 + .04 * (1 - Math.cos(w(66))) : kind === "slow" ? 1 + .09 * (1 - Math.cos(w(480))) : 1, r: kind === "wobble" ? -3 * Math.cos(w(84)) : 0 };
}
function moveNow(l, local) {
  const fin = val(l, "fin"), fout = val(l, "fout"), a = moveOf(l.fxIn, fin > 0 ? clamp(local / fin, 0, 1) : 1), b = moveOf(l.fxOut, fout > 0 ? clamp((l.len - local) / fout, 0, 1) : 1);
  return { dx: a.dx + b.dx, dy: a.dy + b.dy, s: a.s * b.s, r: a.r + b.r, o: a.o * b.o };
}
/** It moves, so all of it is needed, also what is outside the video at first. */
const moveAny = (l) => !!(l.fxLoop || l.fx?.shakes || l.fxIn && l.fxIn !== "fade" && val(l, "fin") > 0 || l.fxOut && l.fxOut !== "fade" && val(l, "fout") > 0);
const layWhole = (l) => !!val(l, "rot") || moveAny(l) || !!l.fx?.bars || !!l.frame;
/** From stDraw: puts layer `l` where it is at this frame. `still`: you hold it, so it lies in its place. Gives how solid it is. */
function moveDraw(r, l, local, still) {
  const m = still ? { dx: 0, dy: 0, s: 1, r: 0, o: 1 } : moveNow(l, local), p = still ? loopOf("", 0) : loopOf(l.fxLoop, local + (l.moveAt || 0)), k = lookOff ? null : shakeAt(l, local);
  let css = "", W = st.doc.w, H = st.doc.h;
  if (!still && moveAny(l) || k) {
    const q = l.m ? rectOf(l) : drawText(l), x = m.dx * W + p.x * q.w + (k ? k.x * H : 0), y = m.dy * H + p.y * q.h + (k ? k.y * H : 0);
    css = `translate(${x * scale}px,${y * scale}px) rotate(${m.r + p.r}deg) scale(${m.s * p.s})`;
    r.wrap.style.transformOrigin = `${(q.x + q.w / 2) * scale}px ${(q.y + q.h / 2) * scale}px`;
  }
  if (r.moved !== css) r.wrap.style.transform = r.moved = css;
  return m.o;
}

// ---------- choosing ----------
function moveBlock(l) {
  const row = (label, list, now, set, len, key) => {
    const e = mk("label", "st-row"), s = mk("select");
    s.add(new Option(T("None"), "", false, !now));
    for (const k in list) s.add(new Option(T(list[k]), k, false, k === now));
    s.onchange = () => { set(s.value); };
    e.append(mk("span", "", label), s); window.enhanceSelect?.(s);
    return [e, len && now ? slider(T("How long"), { min: 4, max: Math.max(4, Math.min(180, l.len)), get: () => val(l, len), set: (x) => { l[len] = x; }, fmt: secsText, key: len + l.id }) : null];
  };
  // Shows what you chose: from just before it, or the last part.
  const play = (a, b) => { stSeek(clamp(a, 0, total() - 1)); st.stopAt = b; stPlay(); };
  const end = (k, len, out) => (v) => {
    stEdit(() => { const n = findItem(l.id); if (!v) { n[len] = 0; delete n[k]; } else { if (v === "fade") delete n[k]; else n[k] = v; if (!(val(n, len) >= 4)) n[len] = 30; } });
    const n = findItem(l.id); if (v) play(out ? n.at + n.len - n[len] - 20 : n.at, out ? n.at + n.len : n.at + n[len] + 30);
  };
  return block(T("Animation"),
    ...row(T("Start"), MOVES, val(l, "fin") > 0 ? l.fxIn || "fade" : "", end("fxIn", "fin"), "fin"),
    ...row(T("During"), LOOPS, l.fxLoop || "", (v) => { stEdit(() => { const n = findItem(l.id); if (v) n.fxLoop = v; else delete n.fxLoop; }); if (v) play(l.at + val(l, "fin"), l.at + Math.min(l.len, val(l, "fin") + 180)); }),
    ...row(T("End"), MOVES_OUT, val(l, "fout") > 0 ? l.fxOut || "fade" : "", end("fxOut", "fout", true), "fout"));
}
/** A text, photo or camera that is selected: the Transitions tab is about that. */
const moveSel = () => { const l = st.doc && !st.cut && only(); return l && !inMain(l.id) && !isSound(l) && !l.hide ? l : null; };

// ---------- the border ----------
const FRAMES = [
  ["", K("None"), null], ["thin", K("Thin line"), { line: .015, color: "#ffffff" }], ["thick", K("Thick line"), { line: .04, color: "#ffffff" }],
  ["round", K("Rounded"), { shape: "round", line: 0 }], ["roundline", K("Rounded with a line"), { shape: "round", line: .02, color: "#ffffff" }],
  ["circle", K("Circle"), { shape: "circle", line: 0 }], ["circleline", K("Circle with a line"), { shape: "circle", line: .025, color: "#ffffff" }],
  ["neon", K("Neon"), { shape: "round", line: .02, color: "#4dabf7", glow: true }], ["black", K("Black line"), { line: .03, color: "#000000" }],
];
const frameRadius = (f, w, h) => (f.shape === "circle" ? .5 : f.shape === "round" ? .12 : 0) * Math.min(w, h);
/** The line itself, as big as the camera is in the video. It lies on the edge of the picture. */
function frameDraw(f, w, h) {
  const c = document.createElement("canvas"), g = c.getContext("2d"), R = frameRadius(f, w, h), t = f.line * Math.min(w, h);
  c.width = Math.max(2, Math.round(w / 2) * 2); c.height = Math.max(2, Math.round(h / 2) * 2);
  if (!t) return c;
  g.scale(c.width / w, c.height / h);
  const path = (d) => { g.beginPath(); g.roundRect(d, d, w - 2 * d, h - 2 * d, Math.max(0, R - d)); };
  g.save(); path(0); g.clip(); g.strokeStyle = f.color || "#fff";
  // canvas shadows don't grow along with g.scale, but that is 1 or very near it here.
  if (f.glow) { g.shadowColor = f.color; for (const b of [6, 3]) { g.shadowBlur = b * t; path(t / 2); g.lineWidth = t; g.stroke(); } g.shadowBlur = 0; }
  path(t / 2); g.lineWidth = t; g.stroke();
  if (f.glow) { g.strokeStyle = "rgb(255 255 255 / .75)"; g.lineWidth = t * .35; g.stroke(); }
  g.restore();
  return c;
}
/** What stays visible: white inside the shape. */
function frameMask(f, w, h) {
  const c = document.createElement("canvas"), g = c.getContext("2d");
  c.width = Math.max(2, Math.round(w / 2) * 2); c.height = Math.max(2, Math.round(h / 2) * 2);
  g.fillRect(0, 0, c.width, c.height); g.fillStyle = "#fff"; g.beginPath(); g.roundRect(0, 0, c.width, c.height, frameRadius(f, w, h)); g.fill();
  return c;
}
const canFrame = (l) => !!l && !inMain(l.id) && stMedia(l)?.kind === "video";
/** The border of a layer; a circle is made out of a square, and the picture gets its own shape back after it. */
function frameSet(l, f) {
  const was = l.frame, m = stMedia(l);
  if (was?.crop) l.crop = was.crop;
  if (!f) { delete l.frame; return; }
  l.frame = { ...f };
  if (f.shape !== "circle") return;
  const crop = l.frame.crop = [...val(l, "crop")], [a, t, b, d] = crop, w = m.w * (1 - a - b), h = m.h * (1 - t - d), n = [...crop];
  if (w > h) { const x = (w - h) / 2 / m.w; n[0] += x; n[2] += x; } else { const y = (h - w) / 2 / m.h; n[1] += y; n[3] += y; }
  l.crop = n;
}
const frameNew = () => JSON.parse(localStorage.getItem("cam-frame") || "null");
/** The border that new cameras get. Before camCorner, for a circle is narrower. */
const frameStart = (l) => { const f = frameNew(); if (f) frameSet(l, f); };
function frameTiles(now, pick) {
  const g = mk("div", "fx-looks fr-tiles");
  const same = (f) => (!f && !now) || !!f && !!now && (f.shape || "") === (now.shape || "") && f.line === now.line && !f.glow === !now.glow && (f.color === "#000000") === (now.color === "#000000");
  g.append(...FRAMES.map(([, name, f]) => {
    const b = mk("button", "fx-look" + (same(f) ? " on" : "")), pic = mk("i", "fr-pic"), show = f && { ...f, color: now && f.color && f.color !== "#000000" && now.color && now.color !== "#000000" ? now.color : f.color };
    const w = f?.shape === "circle" ? 40 : 64, h = 40, c = show ? frameDraw({ ...show, line: show.line * 1.8 }, w * 2, h * 2) : null, u = mk("u");
    u.style.setProperty("--w", w); u.style.aspectRatio = `${w} / ${h}`; if (f) { const r = frameRadius(f, w, h); u.style.borderRadius = `${100 * r / w}% / ${100 * r / h}%`; } if (c) u.append(c);
    pic.append(u); b.append(pic, mk("span", "", T(name))); b.title = T(name); b.setAttribute("aria-pressed", String(same(f)));
    b.onclick = () => pick(show || null);
    return b;
  }));
  return g;
}
function frameBlock(l) {
  if (!canFrame(l)) return null;
  const f = l.frame, set = (x) => stEdit(() => frameSet(findItem(l.id), x)), cams = st.doc.layers.filter((x) => canFrame(x) && (isCam(x) || stMedia(x).cam)), own = () => { const { crop, ...rest } = findItem(l.id).frame || {}; return Object.keys(rest).length ? rest : null; };
  const v = [frameTiles(f, set)];
  if (f?.line) v.push(swatches(T("Color"), f.color, (c) => stEdit(() => { findItem(l.id).frame.color = c; })), slider(T("How thick"), { min: 5, max: 100, get: () => (l.frame?.line || 0) * 1000, set: (x) => { if (l.frame) l.frame.line = x / 1000; }, fmt: (x) => String(Math.round(x / 5) / 2), key: "frl" + l.id }));
  if (cams.length > 1) v.push(btn(T("The same on all cameras"), () => { stEdit(() => cams.forEach((x) => frameSet(findItem(x.id), own()))); moSay(T("Now on all cameras. Ctrl+Z goes back.")); }, "wide"));
  v.push(btn(T("Use this for new cameras"), () => { const x = own(); if (x) localStorage.setItem("cam-frame", JSON.stringify(x)); else localStorage.removeItem("cam-frame"); moSay(T("New cameras get this border from now on.")); }, "wide"));
  return block(T("Border"), ...v);
}
/** In the Camera tab: the border for every new camera. */
function frameSetting() {
  const box = mk("div"), draw = () => box.replaceChildren(block(T("Border for new cameras"), frameTiles(frameNew(), (f) => { if (f) localStorage.setItem("cam-frame", JSON.stringify(f)); else localStorage.removeItem("cam-frame"); draw(); })));
  draw();
  return box;
}
/** For the export: the mask and the line as pictures. */
async function frameExport(l) {
  if (!l.frame) return;
  const q = rectOf(l), save = async (c, x) => invoke("project_text", { id: st.id, layer: l.id + x, png: c.toDataURL("image/png") });
  l.framePng = [await save(frameMask(l.frame, q.w, q.h), "m"), await save(frameDraw(l.frame, q.w, q.h), "f")];
}
