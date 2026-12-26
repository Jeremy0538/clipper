// Fading in and out by hand: a grip in both top corners of everything on the timeline. It sets
// the same `fin` and `fout` as Fade on the right.
document.addEventListener("DOMContentLoaded", () => au.marks.push((e, i) => {
  let a = e.querySelector(".au-grip");
  if (!a) {
    for (const k of ["fin", "fout"]) {
      const g = mk("i", `au-grip ${k}`), id = i.id;
      g.append(mk("output"));
      g.addEventListener("pointerdown", (ev) => {
        const from = val(findItem(id), k), side = k === "fin" ? 1 : -1;
        auHold(ev, g, id, (v) => {
          const x = findItem(id), other = val(x, k === "fin" ? "fout" : "fin"), n = clamp(Math.round(from + side * (v.clientX - ev.clientX) / st.pps), 0, Math.min(180, x.len - other));
          if (n < 3) delete x[k]; else x[k] = n;
        });
      });
      e.append(mk("i", `au-slope ${k}`), g);
    }
  }
  const key = [val(i, "fin"), val(i, "fout"), st.pps, i.len, I18N.lang()].join();
  if (e.fades === key) return;
  e.fades = key;
  e.classList.toggle("au-tight", i.len * st.pps < 70);
  for (const k of ["fin", "fout"]) {
    const n = Math.min(val(i, k), i.len), g = e.querySelector(`.au-grip.${k}`), side = k === "fin" ? "left" : "right";
    g.style[side] = Math.max(9, n * st.pps - 7) + "px";
    g.title = k === "fin" ? T("Drag inwards: it fades in") : T("Drag inwards: it fades out");
    g.lastChild.textContent = n ? secsText(n) : T("Off");
    e.querySelector(`.au-slope.${k}`).style.width = n * st.pps + "px";
  }
}));
