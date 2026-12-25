// Music that is too short or too long: exactly until the end of the clips, with a soft end.
// The pieces after the first one know where they belong (`loop`), so doing it again starts over.
document.addEventListener("DOMContentLoaded", () => au.extras.push({ at: 2, make(v) {
  const i = v[0], m = stMedia(i);
  if (v.length > 1 || m.kind !== "audio" || m.of || m.dur <= 15) return null;
  return btn(T("Until the end of the video"), () => {
    const first = st.doc.layers.find((l) => l.id === i.loop) || i, end = mainLen();
    if (first.at >= end - 60) return moSay(T("The music starts after your last clip. Move it to the left first."));
    stEdit(() => {
      st.doc.layers = st.doc.layers.filter((l) => l.loop !== first.id);
      let l = first, left = end - first.at;
      delete l.loop;
      for (;;) {
        l.len = Math.min(left, room({ ...l, len: 1 })); left -= l.len;
        if (left < 60) { l.len += Math.min(left, room(l) - l.len); l.fout = Math.min(120, l.len); break; }
        l.fout = 20;
        const n = { ...JSON.parse(JSON.stringify(first)), id: stUid(), loop: first.id, at: l.at + l.len, in: 0, fin: 20 };
        delete n.vp;
        st.doc.layers.push(l = n);
      }
      st.sel.clear(); st.sel.add(first.id);
    });
    moSay(T("The music now stops together with your last clip."));
  }, "small");
} }));
