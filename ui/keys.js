// The lists of keyboard shortcuts: what it does on the left, the keys on the right.
// A group: [title, rows, picture]. A row: [text, key, key…]; "|" between two keys that each do something of their own.
const KEY_ICO = {
  play: '<path fill="currentColor" d="M8 5.8v12.4L18.3 12z"/>',
  cut: '<circle cx="6" cy="6.5" r="2.8"/><circle cx="6" cy="17.5" r="2.8"/><path d="M8.3 8.2 20 18M8.3 15.8 20 6"/>',
  edit: '<path d="M4 20l1-4.5L16 4.5 19.5 8 8.5 19z"/>',
  more: '<path stroke-width="3" d="M6 12h.01M12 12h.01M18 12h.01"/>',
};
const KEYS = {
  studio: [
    [K("Play"), [[K("Play / pause"), "Space"], [K("One frame"), "←", "|", "→"], [K("One second"), "Shift", "←", "|", "→"], [K("Start / end"), "Home", "|", "End"], [K("Screenshot"), "P"]], KEY_ICO.play],
    [K("Cut"), [[K("Split at the playhead"), "S"], [K("Cut before playhead"), "Q"], [K("Cut after playhead"), "W"], [K("Delete"), "Del"]], KEY_ICO.cut],
    [K("Edit"), [[K("Undo"), "Ctrl", "Z"], [K("Redo"), "Ctrl", "Y"], [K("Copy / paste"), "Ctrl", "C", "|", "V"], [K("Zoom"), "+", "|", "−"]], KEY_ICO.edit],
  ],
  quick: [
    [K("Play"), [[K("Play / pause"), "Space"], [K("One frame"), ",", "|", "."], [K("One second"), "←", "|", "→"], [K("Five seconds"), "Shift", "←", "|", "→"]], KEY_ICO.play],
    [K("Cut"), [[K("Start / end here"), "I", "|", "O"], [K("Split"), "S"], [K("Remove part"), "Del"]], KEY_ICO.cut],
    [K("Other"), [[K("Other clip"), "Ctrl", "←", "|", "→"], [K("Screenshot"), "P"], [K("Zoom"), "+", "|", "−", "|", "0"]], KEY_ICO.more],
  ],
};
const ARROW = { "←": "M19 12H5M11 6l-6 6 6 6", "→": "M5 12h14M13 6l6 6-6 6", "↑": "M12 19V5M6 11l6-6 6 6", "↓": "M12 5v14M6 13l6 6 6-6" };
function keyCap(k) {
  const e = document.createElement("kbd");
  if (ARROW[k]) { e.innerHTML = `<svg class="ico" viewBox="0 0 24 24" aria-hidden="true"><path d="${ARROW[k]}"/></svg>`; e.setAttribute("aria-label", k); } else e.textContent = k === "Space" ? T("Space") : k;
  return e;
}
function keyTable(groups) {
  return groups.map(([title, rows, pic]) => {
    const s = document.createElement("section"), h = document.createElement("h3"), d = document.createElement("dl");
    s.className = "keys"; h.textContent = T(title);
    if (pic) h.insertAdjacentHTML("afterbegin", `<svg class="ico" viewBox="0 0 24 24" aria-hidden="true">${pic}</svg>`);
    d.append(...rows.map(([text, ...keys]) => {
      const r = document.createElement("div"), a = document.createElement("dt"), b = document.createElement("dd");
      a.textContent = T(text);
      // "+" between keys held together, "/" where "|" stands.
      keys.forEach((k, n) => {
        if (k === "|" || (n && keys[n - 1] !== "|")) { const i = document.createElement("i"); i.textContent = k === "|" ? "/" : "+"; b.append(i); }
        if (k !== "|") b.append(keyCap(k));
      });
      r.append(a, b);
      return r;
    }));
    s.append(h, d);
    return s;
  });
}
// In the editor, while nothing is selected.
function keysList() {
  const d = document.createElement("div");
  d.className = "keys-all"; d.append(...keyTable(KEYS.studio));
  return d;
}
addEventListener("DOMContentLoaded", () => {
  const box = document.getElementById("ed-keys"), draw = () => box.replaceChildren(...keyTable(KEYS.quick));
  draw(); I18N.onLang(draw);
});
