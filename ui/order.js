// Clips stand in the order they were made. Whoever moves one away from that gets a question first.
// It hangs around stEdit of studio.js, so it sees every way: dragging, the menu, keys, pasting, adding.
const orList = () => st.doc.items.map((i) => `${i.id} ${i.m}`);
// How many pairs stand the wrong way round. Photos have no time and don't count; pieces of one clip that
// follow each other are one, so splitting changes nothing.
function orWrong() {
  const v = [];
  for (const i of st.doc.items) {
    const m = madeOf(i), a = val(i, "in"), was = v.at(-1);
    if (m == null) continue;
    if (was && was.k === i.m && a >= was.a) was.a = a; else v.push({ i, k: i.m, m, a });
  }
  let n = 0, pair = null;
  v.forEach((x, k) => { for (const y of v.slice(k + 1)) if (x.m > y.m || (x.k === y.k && x.a > y.a)) n++; });
  v.forEach((x, k) => { const y = v[k + 1]; if (!pair && y && (x.m > y.m || (x.k === y.k && x.a > y.a))) pair = [x.i, y.i]; });
  return { n, pair };
}
{
  const edit = stEdit;
  window.stEdit = (fn, opts) => {
    if (!st.doc) return edit(fn, opts);
    const was = orList(), n = orWrong().n, had = new Set(was), aside = JSON.stringify(st.doc.aside || 0);
    edit(fn, opts);
    const now = orList();
    if (now.length === was.length && now.every((x, k) => x === was[k])) return;
    const { n: more, pair } = orWrong();
    if (!more) return void delete st.doc.anyOrder;
    if (more <= n || st.doc.anyOrder) return;
    const fresh = st.doc.items.filter((i) => !had.has(`${i.id} ${i.m}`));
    // A clip that was switched off for a moment only comes back to where it was.
    if (fresh.length && fresh.every((i) => aside.includes(`"${i.id}"`))) return;
    orAsk(pair, fresh);
  };
}
const orBox = mk("div", "st-dialog or-box hidden"), orAgain = mk("input");
orBox.dataset.step = "order"; orBox.setAttribute("role", "alertdialog"); orBox.setAttribute("aria-labelledby", "or-h");
orAgain.type = "checkbox";
$("st-ex").append(orBox);
let orBack = null;
/** `pair`: two clips that stand the wrong way round. `fresh`: clips that were not there before. */
function orAsk([a, b], fresh) {
  stPause();
  const h = mk("h2", "", T("Careful: this is not the right order")), foot = mk("div", "st-dfoot"), l = mk("label", "st-choice"), s = mk("span"), row = mk("div", "or-pair"), id = st.id;
  h.id = "or-h"; h.insertAdjacentHTML("afterbegin", '<svg class="ico" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 4 2.8 19.5h18.4zM12 10v4.5M12 17.2h.01"/></svg>');
  for (const i of [a, b]) { const e = mk("div"); e.append(mk("b", "", tlLabel(i)), mk("small", "", fmtWhen(madeOf(i)))); row.append(e); }
  row.firstChild.insertAdjacentHTML("afterend", '<svg class="ico" viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12h14M13 6l6 6-6 6"/></svg>');
  orAgain.checked = false;
  s.append(mk("b", "", T("Don't ask again for this video")), mk("small", "", T("Until everything is in the right order again.")));
  l.append(orAgain, s);
  const keep = btn(T("Leave it like this"), () => { orBack = null; if (orAgain.checked && st.doc && st.id === id) { st.doc.anyOrder = true; stSave(); } exHide(); });
  const back = btn(fresh.length ? T("Put it in the right place") : T("Back to its place"), () => orBack?.(), "primary");
  orBack = () => {
    orBack = null; exHide();
    if (!st.doc || st.id !== id) return;
    if (!fresh.length) { stUndo(); st.redo = []; return stButtons(); }
    // What is new stays, but moves to its own moment. One step of Undo together with the adding.
    lastKey = "order"; lastAt = Date.now();
    const ids = new Set(fresh.map((i) => i.id));
    stEdit(() => {
      const v = st.doc.items.filter((i) => !ids.has(i.id));
      for (const f of st.doc.items.filter((i) => ids.has(i.id))) {
        const m = madeOf(f), k = m == null ? -1 : v.findIndex((i) => madeOf(i) > m || (i.m === f.m && val(i, "in") > val(f, "in")));
        v.splice(k < 0 ? v.length : k, 0, f);
      }
      st.doc.items = v;
    }, { ripple: true, key: "order" });
    stSeek(starts()[st.doc.items.findIndex((i) => ids.has(i.id))]); tlShow(st.t);
  };
  foot.append(keep, back);
  orBox.replaceChildren(h, mk("p", "lead", T("Clips normally stand in the order they were made. Now this comes first, while it was made later:")), row, l, foot);
  exShow("order"); back.focus();
}
addEventListener("keydown", (e) => { if (orBack && e.key === "Escape") { e.preventDefault(); e.stopImmediatePropagation(); orBack(); } }, true);
