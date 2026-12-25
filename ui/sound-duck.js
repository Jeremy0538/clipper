// Music softer while somebody talks. Clipper listens to the voices' own tracks (Discord and the
// microphone) and works out beforehand where the music goes down, so the export and the preview
// have the same line.   doc.au.duck  "little" | "normal" | "strong"
const AU_DUCK = { little: .5, normal: .25, strong: .08 };   // what is left of the music
// Where somebody talks, in seconds of the video.
function auTalk() {
  if (auTalk.at === auKnown) return auTalk.v;   // worked out again after every change
  const v = [], s = starts();
  for (const [i, at] of [...st.doc.items.map((i, k) => [i, s[k]]), ...st.doc.layers.map((l) => [l, l.at])]) {
    const m = stMedia(i), main = inMain(i.id);
    if (!m?.tracks?.length || m.gone || m.kind === "audio" && !m.of) continue;
    const { vol, tv } = auMix(i);
    m.tracks.forEach((name, k) => {
      if (main || m.of ? k === 0 || !/discord|^mic/i.test(name) : k > 0) return;
      if (vol * (tv ? tv[k] ?? 0 : 1) < .05) return;   // a voice you don't hear
      const l = auLoud(m.path, k);
      if (!l) return;
      const over = Math.max(-45, auGated(l) - 14), from = val(i, "in"), to = srcTime(i, i.len), sec = (x) => at / FPS + auTime(i, clamp(x, from, to));
      // A value says how loud the 0.4 s before it were: talking began and ended a little earlier.
      l.forEach((x, n) => { const b = n / 10 + .1; if (x > over && b > from + .1 && b - .3 < to) v.push([sec(b - .3), sec(b - .1)]); });
    });
  }
  v.sort((a, b) => a[0] - b[0]);
  const out = [];
  for (const [a, b] of v) { const p = out[out.length - 1]; if (p && a - p[1] < 1.2) p[1] = Math.max(p[1], b); else out.push([a, b]); }
  auTalk.at = auKnown; auTalk.v = out;
  return out;
}
document.addEventListener("DOMContentLoaded", () => {
  const music = (i) => { const m = stMedia(i); return m?.kind === "audio" && !m.of && m.dur > 15; };
  au.curves.push((i) => {
    const deep = AU_DUCK[auNow().duck];
    if (!deep || !music(i)) return null;
    const q = Math.sqrt(deep), t0 = i.at / FPS, end = i.len / FPS, c = [];
    // Down just before the first word, and slowly up again after the last.
    for (const [a, b] of auTalk()) if (b - t0 > -.7 && a - t0 < end + .3) c.push([a - t0 - .25, 1], [a - t0, q], [b - t0, q], [b - t0 + .6, 1]);
    return c;
  });
  au.tabs.push({ at: 2, make() {
    const m = st.doc.layers.filter(music);
    if (!m.length) return null;
    const now = auNow().duck || "", n = now ? auTalk().length : 0, name = T("Music softer while you talk");
    const say = !now ? T("The music goes down by itself when somebody talks, and up again after that.") : [...auHeard.values()].some((a) => !a.v && !a.bad) ? T("Clipper is listening where somebody talks…") : n ? TP(n, "The music goes down {n} time.", "The music goes down {n} times.") : T("Clipper hears no voices. It needs clips with Discord or your microphone as their own sound.");
    return block(name, auChips(name, [["", T("Off")], ["little", T("A little")], ["normal", T("Normal")], ["strong", T("A lot")]], now, (v) => auPut("duck", v || null)), mk("p", "hint au-say", say));
  } });
});
