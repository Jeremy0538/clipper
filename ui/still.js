// A frozen picture (0.10): a piece of the main track that shows one moment of its clip.
//   { m, in, len, still: true, speed: .1, vol: 0 }: `in` is the moment. The speed is only for a
//   Clipper that doesn't know `still` yet: it then plays very slowly instead of at full speed.
function stillAdd() {
  const m = itemAt(Math.floor(st.t)), md = m && stMedia(m.i);
  if (!m || md.kind !== "video" || m.i.still) return moSay(T("Put the playhead on a clip first."));
  const n = Math.floor(st.t) - m.at, zoom = zoomAt(m.i, n), keep = JSON.parse(JSON.stringify(m.i)), id = stUid();
  for (const k of ["trans", "zooms", "fin", "fout", "tv", "slow", "vp"]) delete keep[k];
  if (keep.fx) { delete keep.fx.shakes; if (!Object.keys(keep.fx).length) delete keep.fx; }
  Object.assign(keep, { id, in: srcTime(m.i, n), len: 90, still: true, speed: .1, vol: 0 });
  if (zoom) keep.zooms = [{ at: 0, len: 90, s: zoom.s, x: zoom.x, y: zoom.y, ease: 1 }];
  // In the middle the clip goes on after it; near an end it stands before or after it. First the cut,
  // then the rest moves up: the camera's second half has to be there for that. One step of Undo.
  const key = "still" + id;
  if (n >= 6 && m.i.len - n >= 6) stEdit(() => cutItem(m.i, n), { ripple: true, key, anim: false });
  stEdit(() => { st.doc.items.splice(m.k + (n >= 6 ? 1 : 0), 0, keep); }, { ripple: true, key });
  select(id); stSeek(starts()[st.doc.items.findIndex((i) => i.id === id)]); tlShow(st.t);
}
function stillBlock(i) {
  if (!inMain(i.id) || stMedia(i).kind !== "video") return null;
  if (!i.still) return btn(T("Freeze frame here"), stillAdd, "wide");
  return block(T("Freeze frame"), slider(T("How long"), { min: 6, max: 600, step: 6, get: () => i.len, set: (x) => { i.len = x; for (const z of i.zooms || []) if (z.at === 0 && z.ease === 1) z.len = x; }, fmt: secsText, key: "still" + i.id }));
}
