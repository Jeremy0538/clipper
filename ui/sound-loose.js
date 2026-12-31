// The sound of a clip loose under it, to let it begin earlier or go on longer than the picture.
//   media.of   this is the sound of that clip's file      layer.of   the clip it came from
const looseCan = (i) => inMain(i.id) && !!val(i, "vol") && !!stMedia(i)?.tracks?.length && !st.doc.layers.some((l) => l.of === i.id);
function looseSound(i) {
  const m = stMedia(i);
  let k = Object.keys(st.doc.media).find((x) => st.doc.media[x].of === i.m);
  const l = { id: stUid(), m: k || stUid(), of: i.id, at: starts()[st.doc.items.indexOf(i)], lane: 0, in: val(i, "in"), len: i.len, sync: { m: i.m, d: 0 } };
  for (const x of ["speed", "vol", "tv", "vp", "even", "fin", "fout"]) if (i[x] != null) l[x] = JSON.parse(JSON.stringify(i[x]));
  st.doc.media[l.m] ||= { ...m, kind: "audio", of: i.m };
  stEdit(() => { i.vol = 0; delete i.tv; delete i.vp; trackPlace(l); st.doc.layers.push(l); st.sel.clear(); st.sel.add(l.id); });
  moSay(T("The sound is now under the clip. Drag its edges to let it start earlier or go on longer."));
}
document.addEventListener("DOMContentLoaded", () => au.extras.push({ at: 3, make(v) {
  const i = v[0], m = stMedia(i);
  if (v.length > 1) return null;
  const loose = m.of ? i : st.doc.layers.find((l) => l.of === i.id), clip = m.of ? st.doc.items.find((x) => x.id === i.of) : i;
  if (loose && clip) return btn(T("Put the sound back in the clip"), () => {
    stEdit(() => {
      st.doc.layers = st.doc.layers.filter((l) => l.of !== clip.id);
      for (const k of ["vol", "tv", "vp", "even"]) if (loose[k] == null) delete clip[k]; else clip[k] = loose[k];
      st.sel.clear(); st.sel.add(clip.id);
    });
  }, "small");
  if (!inMain(i.id) || !val(i, "vol")) return null;
  return btn(T("Loosen the sound from the clip"), () => looseSound(i), "small");
} }));
