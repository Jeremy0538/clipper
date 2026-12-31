// How loud it is while it plays, next to the camera button: in the green part is right. The last 0.4
// seconds, measured like the clips themselves (BS.1770), after the limiter: what you hear.
document.addEventListener("DOMContentLoaded", () => {
  const LOW = -40, HIGH = -4, shot = $("st-shot"), box = mk("div", ""), bar = mk("i"), good = mk("u"), pos = (l) => clamp((l - LOW) / (HIGH - LOW), 0, 1);
  let ears = null, shown = 0, red = 0, raf = 0, next = 0;
  box.id = "au-meter"; box.setAttribute("role", "meter"); box.setAttribute("aria-valuemin", LOW); box.setAttribute("aria-valuemax", HIGH);
  box.append(good, bar);
  shot.previousElementSibling.append(box);
  const zone = () => {
    const to = AU_LUFS[auNow().level] ?? AU_LUFS.normal;
    good.style.left = pos(to - 9) * 100 + "%"; good.style.width = (pos(to + 4) - pos(to - 9)) * 100 + "%";
    box.title = T("How loud it is now. Green is right, orange is soft, red is too loud."); box.setAttribute("aria-label", T("Loudness"));
    return to;
  };
  zone();
  au.ends.push((ctx, node) => {
    const a = ctx.createIIRFilter([1.53512485958697, -2.69169618940638, 1.19839281085285], [1, -1.69065929318241, .73248077421585]), b = ctx.createIIRFilter([1, -2, 1], [1, -1.99004745483398, .99007225036621]), s = ctx.createChannelSplitter(2);
    node.connect(a).connect(b).connect(s);
    ears = [0, 1].map((k) => { const n = ctx.createAnalyser(); n.fftSize = 32768; s.connect(n, k); return n; });
  });
  const data = new Float32Array(32768);
  const loud = () => {
    const n = Math.round(actx.sampleRate * .4);
    let p = 0;
    for (const e of ears) { e.getFloatTimeDomainData(data); for (let k = data.length - n; k < data.length; k++) p += data[k] * data[k]; }
    return -.691 + 10 * Math.log10(p / n + 1e-12);
  };
  const step = (t) => {
    raf = 0;
    if (t >= next) {
      next = t + 50;
      const to = zone(), l = st.playing && ears ? loud() : -99, x = pos(l);
      shown = x > shown ? x : Math.max(x, shown - .04);
      if (l > to + 4) red = t + 700;   // long enough to be seen
      bar.style.width = shown * 100 + "%";
      box.className = t < red ? "loud" : l > to - 9 ? "good" : "";
      box.setAttribute("aria-valuenow", Math.round(clamp(l, LOW, HIGH)));
    }
    if (st.playing || shown > 0) raf = requestAnimationFrame(step); else box.className = "";
  };
  au.beat = () => { if (!raf) raf = requestAnimationFrame(step); };
});
