// Accent colour (0.9.0): "blue" (the theme's own), "neutral" (CSS: grey/white) or
// "custom". A custom colour keeps its hue and chroma and is made lighter (dark
// themes) or darker (light) in OKLCH until it reads on every background of the
// theme: contrast 4.5, or 3.5 in the Clipper theme. Text on it is white when that
// reaches 4.5, else near black. Shared by the window and the pop-up (toast.html).
const ACCENT = (() => {
  const lin = (x) => { x /= 255; return x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4; };
  const lum = (c) => { const [r, g, b] = c.map(lin); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
  const ratio = (a, b) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
  const hex = (c) => "#" + c.map((x) => Math.round(x).toString(16).padStart(2, "0")).join("");
  function rgb(s) {
    s = String(s || "").trim();
    let m = s.match(/^#([\da-f]{3})$/i);
    if (m) return [...m[1]].map((x) => parseInt(x + x, 16));
    m = s.match(/^#([\da-f]{6})$/i);
    if (m) return [0, 2, 4].map((i) => parseInt(m[1].slice(i, i + 2), 16));
    m = s.match(/^rgba?\(\s*([\d.]+)[ ,]+([\d.]+)[ ,]+([\d.]+)/i);
    return m ? [+m[1], +m[2], +m[3]] : null;
  }
  function toLch(c) {
    const [r, g, b] = c.map(lin);
    const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
    const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
    const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
    const A = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s, B = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
    return [0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s, Math.hypot(A, B), (Math.atan2(B, A) * 180 / Math.PI + 360) % 360];
  }
  // OKLCH → sRGB; the chroma shrinks until the colour fits in sRGB.
  function fromLch(L, C, H) {
    for (;; C = Math.max(0, C - 0.004)) {
      const A = C * Math.cos(H * Math.PI / 180), B = C * Math.sin(H * Math.PI / 180);
      const l = (L + 0.3963377774 * A + 0.2158037573 * B) ** 3, m = (L - 0.1055613458 * A - 0.0638541728 * B) ** 3, s = (L - 0.0894841775 * A - 1.291485548 * B) ** 3;
      const c = [4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s, -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s];
      if (!C || c.every((x) => x > -0.001 && x < 1.001))
        return c.map((x) => { x = Math.min(1, Math.max(0, x)); return Math.round(255 * (x <= 0.0031308 ? 12.92 * x : 1.055 * x ** (1 / 2.4) - 0.055)); });
    }
  }
  // grounds: the theme's background colours ([r,g,b] each); need: the contrast to reach.
  function fit(grounds, own, need) {
    let [L, C, H] = toLch(rgb(own) || [255, 95, 162]);
    const light = grounds.length && grounds.reduce((a, g) => a + lum(g), 0) / grounds.length > 0.5;
    const step = light ? -0.005 : 0.005;
    let c = fromLch(L, C, H);
    while ((step < 0 ? L > 0 : L < 1) && Math.min(...grounds.map((g) => ratio(c, g))) < need) {
      L = Math.min(1, Math.max(0, L + step));
      c = fromLch(L, C, H);
    }
    const on = ratio(c, [255, 255, 255]) >= 4.5 ? "#ffffff" : "#0a0c12";
    return { accent: hex(c), on };
  }
  const GROUNDS = ["--bg", "--bg2", "--surface", "--surface-2", "--ctl", "--ctl-hover", "--chrome", "--chrome2", "--card"];
  const grounds = (el) => { const cs = getComputedStyle(el); return GROUNDS.map((n) => rgb(cs.getPropertyValue(n))).filter(Boolean); };
  const need = (el) => (el.dataset.theme === "clipper" ? 3.5 : 4.5);
  // The Matugen theme (Linux): every colour of the window made from the wallpaper's (matugen.rs: bg, fg, accent …).
  // Steps from background to text, like the other themes; dim text and signal colours stay readable.
  const mix = (a, b, t) => a.map((x, i) => x + (b[i] - x) * t);
  function palette(m) {
    const bg = rgb(m.bg), fg = rgb(m.fg), light = lum(bg) > lum(fg), at = (t) => hex(mix(bg, fg, t));
    const p = { "--bg": hex(bg), "--bg2": hex(bg), "--fg": hex(fg), "--surface": at(0.045), "--surface-2": at(0.02), "--ctl": at(0.09), "--ctl-hover": at(0.14),
      "--line": at(0.12), "--ctl-border": at(0.24), "--track": at(0.17), "--chrome": hex(mix(bg, light ? [255, 255, 255] : [0, 0, 0], 0.18)), "--card": at(0.045), "color-scheme": light ? "light" : "dark" };
    p["--chrome2"] = p["--chrome"];
    const on = ["--bg", "--surface", "--ctl", "--ctl-hover", "--chrome"].map((n) => rgb(p[n]));
    const read = (t, need) => { while (t < 1 && Math.min(...on.map((g) => ratio(mix(bg, fg, t), g))) < need) t += 0.02; return at(Math.min(1, t)); };
    p["--dim"] = read(0.68, 4.5);
    p["--faint"] = read(0.5, 3);
    for (const [n, c] of [["ok", m.success], ["danger", m.error], ["warn", m.warning]]) if (c) {
      const f = fit(on, c, 4.5);
      p["--" + n] = f.accent;
      if (n !== "warn") p["--on-" + n] = f.on;
    }
    return p;
  }
  const PAINTED = ["--bg", "--bg2", "--fg", "--surface", "--surface-2", "--ctl", "--ctl-hover", "--line", "--ctl-border", "--track", "--chrome", "--chrome2", "--card",
    "--dim", "--faint", "--ok", "--on-ok", "--danger", "--on-danger", "--warn", "color-scheme"];
  // Sets the accent on an element that carries data-theme (the page's root, a
  // theme preview, the pop-up). Read the grounds after data-theme is set.
  function apply(el, accent, own) {
    const mode = ["neutral", "custom"].includes(accent) ? accent : "blue";
    el.dataset.accent = mode;
    for (const n of ["--accent", "--accent2", "--on-accent"]) el.style.removeProperty(n);
    const m = el.dataset.theme === "matugen" ? api.matugen : null, p = m ? palette(m) : {};
    for (const n of PAINTED) if (p[n]) el.style.setProperty(n, p[n]); else el.style.removeProperty(n);
    if (mode !== "custom" && !m) return null;
    const f = fit(grounds(el), mode === "custom" ? own : mode === "neutral" ? m.fg : m.accent, need(el));
    el.style.setProperty("--accent", f.accent);
    el.style.setProperty("--accent2", f.accent);
    el.style.setProperty("--on-accent", f.on);
    return f;
  }
  // The hue slider's colours: one bright colour per hue, fitted to the theme like a pick.
  const VIVID = [0.7, 0.19];
  const vivid = (h) => hex(fromLch(VIVID[0], VIVID[1], h));
  // matugen: the wallpaper's colours, or null.
  const api = { matugen: null, apply, fit, grounds, need, rgb, hex, toLch, fromLch, vivid };
  return api;
})();
