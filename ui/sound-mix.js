// All sound of one kind at once: the game softer, every voice louder, the music off.
//   doc.au.mix   { game: .7, … }      doc.au.mute  ["discord", …]
// "Only this" is just for listening: it isn't kept and the video doesn't get it.
const AU_KINDS = [["game", K("Game")], ["discord", K("Discord")], ["mic", K("Microphone")], ["other", K("Other apps")], ["clip", K("Clips with one sound")], ["camera", K("Camera")], ["music", K("Music")], ["short", K("Short sounds")]];
const auSolo = new Set();
function auKind(i, k) {
  const m = stMedia(i), n = m.tracks[k] || "";
  if (m.kind === "audio" && !m.of) return m.dur > 15 ? "music" : "short";
  if (m.kind === "video" && !inMain(i.id)) return "camera";
  return k === 0 ? "clip" : /^game$/i.test(n) ? "game" : /discord/i.test(n) ? "discord" : /^mic/i.test(n) ? "mic" : "other";
}
document.addEventListener("DOMContentLoaded", () => {
  I.mute = '<path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5H4Z"/><path class="wave" d="M15 9.2a4 4 0 0 1 0 5.6M17.5 6.8a7.4 7.4 0 0 1 0 10.4"/><path class="cross" d="m15.5 9.5 5 5m0-5-5 5"/>';
  I.ears = '<path d="M4.5 15v-2.5a7.5 7.5 0 0 1 15 0V15"/><rect x="3.5" y="14" width="4" height="6" rx="1.6"/><rect x="16.5" y="14" width="4" height="6" rx="1.6"/>';
  au.part = (i, k, only) => {
    const kind = auKind(i, k), a = auNow();
    if (a.mute?.includes(kind) || only && auSolo.size && !auSolo.has(kind)) return 0;
    return a.mix?.[kind] ?? 1;
  };
  au.tabs.push({ at: 1, make() {
    const here = new Set();
    for (const i of [...st.doc.items, ...st.doc.layers]) { const m = stMedia(i); if (m?.tracks?.length && !m.gone) { const split = m.tracks.length > 1 && /^mix$/i.test(m.tracks[0]); for (let k = split ? 1 : 0; k < (split ? m.tracks.length : 1); k++) here.add(auKind(i, k)); } }
    for (const k of auSolo) if (!here.has(k)) auSolo.delete(k);
    if (here.size < 2) return null;
    return block(T("Volume per kind"), ...AU_KINDS.filter(([k]) => here.has(k)).map(([k, name]) => auRow(k, T(name))), hint(T("The headphones let you hear only that. Your video stays complete.")));
  } });
});
function auRow(k, name) {
  const row = mk("div", "au-row"), off = !!auNow().mute?.includes(k), one = auSolo.has(k);
  const s = slider(name, { min: 0, max: 200, step: 5, tick: 100, get: () => (auNow().mix?.[k] ?? 1) * 100, fmt: pctText, key: "aumix" + k, set: (x) => {
    const mix = { ...auNow().mix }, a = { ...auNow() };
    if (x === 100) delete mix[k]; else mix[k] = x / 100;
    if (Object.keys(mix).length) a.mix = mix; else delete a.mix;
    st.doc.au = Object.keys(a).length ? a : undefined;
  } });
  s.querySelector("input").dataset.k = "s" + k;
  const b = (icon, on, title, click) => { const e = mk("button", "icon-btn au-" + icon + (on ? " on" : "")); e.innerHTML = ico(icon); e.title = title; e.setAttribute("aria-label", `${name}: ${title}`); e.setAttribute("aria-pressed", String(on)); e.dataset.k = icon + k; e.onclick = click; return e; };
  row.classList.toggle("off", off || auSolo.size > 0 && !one);
  row.append(s, b("mute", off, off ? T("Sound on") : T("Sound off"), () => { const v = (auNow().mute || []).filter((x) => x !== k); if (!off) v.push(k); auPut("mute", v.length ? v : null); }),
    b("ears", one, one ? T("Hear everything again") : T("Hear only this"), () => { if (one) auSolo.delete(k); else auSolo.add(k); auFresh(); stDraw(); }));
  return row;
}
