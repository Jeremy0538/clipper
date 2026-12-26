// The names left of the timeline (0.10): what lies on each row. Found from what is on it, so a
// name is never wrong. A click selects everything on that row.
const TRACKS = {
  clips: [K("Clips"), '<rect x="3.5" y="5.5" width="17" height="13" rx="2"/><path d="M8 5.500v13M16 5.500v13"/>'],
  camera: [K("Camera"), '<rect x="3" y="6.5" width="12.5" height="11" rx="2.5"/><path d="m15.5 11 5.5-3v8l-5.5-3"/>'],
  text: [K("Text"), '<path d="M5 7V5h14v2M12 5v14M9.5 19h5"/>'],
  photo: [K("Photos"), '<rect x="4" y="5" width="16" height="14" rx="2"/><path d="m5 17 5-5 4 4 2-2 4 4"/><circle cx="15.5" cy="9.5" r="1.2"/>'],
  video: [K("Video"), '<rect x="3.5" y="5.5" width="17" height="13" rx="2"/><path d="m10.5 9.5 4 2.5-4 2.500z"/>'],
  hide: [K("Censored spot"), '<path d="M2.5 12C5 7.8 8.3 5.8 12 5.800s7 2 9.5 6.200c-2.5 4.2-5.8 6.2-9.5 6.200S5 16.2 2.5 12zM4.5 4.500l15 15"/>'],
  music: [K("Music"), '<path d="M9 17.500V6l10-2v11.5"/><circle cx="6.5" cy="17.5" r="2.5"/><circle cx="16.5" cy="15.5" r="2.5"/>'],
  sound: [K("Sound"), '<path d="M4 10v4M8 7v10M12 4v16M16 8v8M20 10.500v3"/>'],
  layer: [K("Layer"), '<path d="m12 4 8.5 4.500L12 13 3.5 8.500zM3.5 13 12 17.5 20.5 13"/>'],
};
function trackKind(l) {
  const m = stMedia(l);
  if (l.hide) return "hide";
  if (!m) return "text";
  if (m.kind === "audio") return tmMusic(l) ? "music" : "sound";
  return m.cam || m.camera_of ? "camera" : m.kind === "image" ? "photo" : "video";
}
const tkBox = mk("div"), tkIn = mk("div");
tkBox.id = "st-tracks"; tkBox.append(tkIn);
tlBox.before(tkBox);
TM.draw.push(() => {
  const r = tlRows(), step = TL.lane + TL.gap, rows = [], main = TL.ruler + r.up * step;
  const lane = (sound, n) => { const v = st.doc.layers.filter((l) => isSound(l) === sound && l.lane === n), kinds = [...new Set(v.map(trackKind))]; return { v, kinds: kinds.length ? kinds : [sound ? "sound" : "layer"] }; };
  for (let n = r.up - 1; n >= 0; n--) rows.push({ ...lane(false, n), top: TL.ruler + (r.up - 1 - n) * step, h: TL.lane });
  rows.push({ v: st.doc.items, kinds: ["clips"], top: main, h: TL.main });
  for (let n = 0; n < r.down; n++) rows.push({ ...lane(true, n), top: main + TL.main + TL.gap + n * step, h: TL.lane });
  // Counted from the clips on: Camera, then Camera 2 further away from them.
  const names = rows.map((x) => x.kinds.map((k) => T(TRACKS[k][0])).join(" + ")), near = [...rows.keys()].sort((a, b) => Math.abs(rows[a].top - main) - Math.abs(rows[b].top - main)), had = {};
  for (const k of near) { const n = had[names[k]] = (had[names[k]] || 0) + 1; if (n > 1) names[k] += " " + n; }
  const key = JSON.stringify([rows.map((x) => [x.kinds, x.top, x.h, x.v.length > 0]), names]);
  if (tkIn.key === key) return;
  tkIn.key = key;
  tkIn.style.height = $("st-tl-in").style.height;
  tkIn.replaceChildren(...rows.map((x, k) => {
    const b = mk("button", "tl-head" + (x.v.length ? "" : " empty"));
    b.style.top = x.top + "px"; b.style.height = x.h + "px";
    b.innerHTML = `<svg class="ico" viewBox="0 0 24 24" aria-hidden="true">${TRACKS[x.kinds.length > 1 ? "layer" : x.kinds[0]][1]}</svg>`;
    b.append(mk("span", "", names[k]));
    b.title = x.v.length ? TF("{name}: click to select everything on this row", { name: names[k] }) : names[k];
    b.setAttribute("aria-label", names[k]); b.disabled = !x.v.length;
    b.onclick = () => trackPick(x.v.map((i) => i.id));
    return b;
  }));
});
function trackPick(ids) {
  const v = ids.filter(findItem);
  if (v.length === 1) return select(v[0]);
  st.sel.clear(); for (const id of v) st.sel.add(id);
  st.cut = null; st.zoom = null;
  tlMarks(); stButtons(); inspect(); stDraw();
}
tlBox.addEventListener("scroll", () => { tkIn.style.transform = `translateY(${-tlBox.scrollTop}px)`; }, { passive: true });
tkBox.addEventListener("wheel", (e) => { tlBox.scrollTop += e.deltaY; }, { passive: true });
