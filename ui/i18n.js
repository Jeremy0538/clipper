// UI language (0.9.0): English or Dutch. English is the source text and the key;
// the Dutch for every key is in ui/lang/nl.json, which the app hands to the page
// before it loads (window.CLIPPER_I18N, see i18n.rs) and also uses for the tray
// and the pop-ups. A unit test (i18n.rs) fails when a text has no Dutch.
//
//   T("Save clip")                    a fixed text
//   T("Custom", "accent")             the same English with another meaning: key "Custom|accent"
//   TF("Moved {n} to the recycle bin.", { n })   with values filled in
//   TP(n, "{n} clip", "{n} clips")    one or more
//   TH(...)                           like T, escaped for innerHTML and attributes
//   K("Only games")                   marks a text for the test; translated later with T()
//
// The static page (index.html) is translated by trDom: every text node and the
// title / placeholder / aria-label / alt attributes, keyed by their English text
// with the white space collapsed. An element with data-t is one text, its child
// elements standing in as {0}, {1}… (a sentence with a <kbd> in it). Elements with
// data-no-t (and code, kbd, svg) are left alone. Never translated: logs, the
// problem report, folder names on disk and "What's new".
const I18N = (() => {
  const boot = window.CLIPPER_I18N || {};
  const NL = boot.nl || {};
  // Rust is the only source (settings.json, resolved by i18n::init_script); loadSettings
  // syncs it again with language_now, also after a switch and a page reload.
  let lang = boot.lang === "nl" ? "nl" : "en";
  const hooks = [];
  const records = [];   // what trDom changed: { node, attr?, en, kids?, shown }
  const SKIP = new Set(["SCRIPT", "STYLE", "CODE", "KBD", "TEXTAREA", "svg", "SVG"]);
  const ATTRS = ["title", "placeholder", "aria-label", "alt"];
  const norm = (s) => s.replace(/\s+/g, " ").trim();
  const worth = (s) => /[a-z]{2}/.test(s);

  function T(en, ctx) {
    if (ctx == null && boot.linux?.[en]) return boot.linux[en][lang];
    if (lang !== "nl" || en == null) return en;
    const s = String(en);
    return (ctx != null ? NL[`${s}|${ctx}`] : undefined) ?? NL[s] ?? s;
  }
  function fill(s, vars) {
    return vars ? s.replace(/\{(\w+)\}/g, (m, k) => (k in vars ? String(vars[k]) : m)) : s;
  }
  const TF = (en, vars, ctx) => fill(T(en, ctx), vars);
  const TP = (n, one, other, vars = {}) => fill(T(n === 1 ? one : other), { n: NUM(n), ...vars });
  const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const TH = (en, ctx) => esc(T(en, ctx));
  const K = (en) => en;

  // Dates and numbers follow the language: English as en-GB (19 Dec 2026, 14:03), Dutch nl-NL.
  const LOC = () => (lang === "nl" ? "nl-NL" : "en-GB");
  // A day: "30 Dec", or "Dec 30" where the PC's date setting puts the month first.
  const DAY = (d, opts) => d.toLocaleDateString(lang !== "nl" && boot.monthFirst ? "en-US" : LOC(), opts);
  const NUM = (x, opts) => Number(x).toLocaleString(LOC(), opts);

  function apply(rec, text) {
    if (rec.attr) rec.node.setAttribute(rec.attr, text);
    else if (rec.kids) {
      const parts = text.split(/\{(\d+)\}/);
      rec.node.replaceChildren(...parts.map((p, i) => (i % 2 ? rec.kids[+p] : p)).filter((p) => p !== "" && p != null));
    } else rec.node.data = rec.lead + text + rec.trail;
    rec.shown = current(rec);
  }
  function current(rec) {
    // A sentence with elements: only its own text counts. The code may change an
    // element inside (a <kbd> showing the user's key), and it is kept as it is.
    if (rec.kids) return [...rec.node.childNodes].filter((n) => n.nodeType === 3).map((n) => n.data).join("");
    return rec.attr ? rec.node.getAttribute(rec.attr) : rec.node.data;
  }
  // Translate the page's own texts (once at start, again on a language switch).
  // Only what was in the page from the start: texts the code puts in are translated
  // where they are made, and a text the code changed since is left alone.
  function scan(root) {
    const visit = (el) => {
      if (el.hasAttribute?.("data-no-t") || (SKIP.has(el.tagName) && el.tagName !== "TEXTAREA")) return;
      for (const a of ATTRS) {
        const v = el.getAttribute?.(a);
        if (v && worth(v)) records.push({ node: el, attr: a, en: norm(v) });
      }
      if (el.tagName === "TEXTAREA") return;   // its placeholder yes, what the user typed no
      if (el.hasAttribute?.("data-t")) {
        const kids = [];
        const en = norm([...el.childNodes].map((n) => (n.nodeType === 3 ? n.data : n.nodeType === 1 ? `{${kids.push(n) - 1}}` : "")).join(""));
        records.push({ node: el, kids, en });
        for (const k of kids) visit(k);
        return;
      }
      for (const n of el.childNodes) {
        if (n.nodeType === 1) visit(n);
        else if (n.nodeType === 3 && worth(n.data)) records.push({ node: n, en: norm(n.data), lead: n.data.match(/^\s*/)[0], trail: n.data.match(/\s*$/)[0] });
      }
    };
    visit(root);
    for (const r of records) r.shown = current(r);
  }
  function trDom() {
    for (const r of records) {
      if (current(r) !== r.shown) continue;   // the code changed it: not ours any more
      apply(r, T(r.en));
    }
  }
  function setLang(l) {
    l = l === "nl" ? "nl" : "en";
    if (l === lang) return;
    lang = l;
    document.documentElement.lang = l;
    trDom();
    for (const f of hooks) { try { f(l); } catch (e) { console.error(e); } }
  }
  document.documentElement.lang = lang;
  return { T, TF, TP, TH, K, LOC, DAY, NUM, esc, scan, trDom, setLang, lang: () => lang, onLang: (f) => hooks.push(f) };
})();
const { T, TF, TP, TH, K, LOC, DAY, NUM } = I18N;
I18N.scan(document.body);
I18N.trDom();
