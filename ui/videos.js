// The finished video (0.10): from the editor to the friend who puts it on YouTube.
// The editor picks a friend after exporting and sees how far it is; the friend gets a card
// above the library with the two things to do.
let vids = { out: { items: [], editor: null, live: {}, name: "" }, got: [], coming: [] };
let vidTimer = 0;
async function vidLoad() {
  try { vids = await invoke("videos_state") || vids; } catch (err) { return uiLog("videos: " + err); }
  vidDraw();
}
listen("videos", () => { if (!vidTimer) vidTimer = setTimeout(() => { vidTimer = 0; vidLoad(); }, 300); });

const vidName = (path) => path.split(/[\\/]/).pop().replace(/\.\w+$/, "");
function vidLine(i) {
  const l = vids.out.live, name = vids.out.name;
  if (i.why === "uploaded") return T("It is on YouTube.");
  if (i.state === "sent") return TF("Arrived at {name}.", { name });
  if (i.state === "failed") return T("It couldn't be sent. Export it again.");
  if (l.sending === i.id) return TF("On its way to {name}: {pct}%", { name, pct: Math.floor(100 * l.sent / Math.max(1, i.size)) });
  if (vids.out.editor?.gate === "closed" || vids.out.editor?.gate === "refused") return TF("{name} has to connect to you again first.", { name });
  if (l.wait === "disk") return TF("{name}'s drive is full. It goes by itself when there is room.", { name });
  if (l.wait === "offline" || l.wait === "network") return TF("{name}'s PC is off. It goes by itself when it is on.", { name });
  return TF("On its way to {name}", { name });
}
// A row is kept while its video is there, so progress never redraws a button under the mouse.
function vidRows(box, list, make, paint) {
  const had = new Map([...box.children].map((e) => [e.dataset.id, e])), rows = list.map((x) => {
    const id = String(x.id) + I18N.lang(), old = had.get(id), el = old || make(x);
    el.dataset.id = id; paint(el, x);
    if (!old && motionOk()) el.classList.add("in");
    return el;
  });
  if (rows.length !== box.children.length || rows.some((e, n) => box.children[n] !== e)) box.replaceChildren(...rows);
  box.classList.toggle("hidden", !rows.length);
}
function vidDraw() {
  for (const t of document.querySelectorAll(".mo-tag[data-video]")) { const v = mo.videos.find((x) => x.id === t.dataset.video); if (v) t.textContent = vidState(v); }
  // The editor: what was sent, until a week after it is on YouTube.
  const recent = vids.out.items.filter((i) => i.why !== "uploaded" || Date.now() / 1000 - i.made < 7 * 86400).slice(-3).reverse();
  vidRows($("mo-sent"), editorOn() ? recent : [], (i) => {
    const el = mk("div", "vid"), text = mk("div"), b = mk("button", "", T("Don't send"));
    text.append(mk("b", "", vidName(i.path)), mk("small"));
    b.onclick = async () => { await invoke("video_cancel", { id: i.id }).catch(say); vidLoad(); };
    el.append(text, b);
    return el;
  }, (el, i) => { el.querySelector("small").textContent = vidLine(i); el.querySelector("button").classList.toggle("hidden", i.state === "sent"); });
  // The clipper: ready for YouTube, or coming in.
  const ready = vids.got.filter((v) => !v.seen).map((v) => ({ ...v, ready: true }));
  const coming = vids.coming.map((c) => ({ id: "coming " + c.game, game: c.game, pct: Math.floor(100 * c.got / Math.max(1, c.size)) }));
  vidRows($("yt-box"), editorOn() ? [] : [...ready, ...coming], (v) => {
    const el = mk("div", "vid"), text = mk("div");
    text.append(mk("b", "", v.game), mk("small"));
    el.append(text);
    if (v.ready) {
      const go = mk("button", "primary", T("Open YouTube")), done = mk("button", "", T("It's on YouTube"));
      go.title = T("Opens YouTube's upload page and the folder with the video. Drag the video into YouTube.");
      go.onclick = () => invoke("video_upload", { id: v.id }).catch(say);
      done.onclick = async () => {
        done.disabled = true;
        await invoke("video_uploaded", { id: v.id }).then(() => say(T("Your editor hears that it is on YouTube.")), say);
        vidLoad();
      };
      el.append(done, go);
    }
    return el;
  }, (el, v) => { el.querySelector("small").textContent = v.ready ? T("Your editor's video, ready for YouTube") : TF("Your editor's video is coming in: {pct}%", { pct: v.pct }); });
  if (!$("st-ex").classList.contains("hidden")) exFriends();
}

// ---------- a video in the list: how far it is, and what you can do with it ----------
function vidState(v) {
  const i = v.file && vids.out.items.filter((x) => x.path === v.file).pop(), l = vids.out.live;
  if (!v.file) return T("Not exported yet");
  if (!v.fresh) return T("Changed after exporting");
  if (!i) return T("Exported");
  if (i.why === "uploaded") return T("On YouTube");
  if (i.state === "sent") return T("Sent");
  if (i.state === "failed") return T("Not sent");
  return l.sending === i.id ? TF("Sending {pct}%", { pct: Math.floor(100 * l.sent / Math.max(1, i.size)) }) : T("Waiting to be sent");
}
function vidTag(v) { const t = mk("span", "mo-tag", vidState(v)); t.dataset.video = v.id; return t; }
function vidMenu(e, v, at) {
  e.preventDefault(); e.stopPropagation();
  const r = (at || e.currentTarget).getBoundingClientRect(), byKey = at || (!e.clientX && !e.clientY), x = byKey ? r.right : e.clientX, y = byKey ? r.bottom + 4 : e.clientY;
  const friends = (mo.data?.friends || []).filter((f) => f.state === "allowed"), run = (f) => async () => { try { await f(); } catch (err) { say(err); } };
  const send = !friends.length ? [] : !v.file ? [{ label: T("Send"), sub: T("Export it first."), off: true }]
    : friends.map((f) => ({ label: TF("Send to {name}", { name: f.name }), sub: v.fresh ? "" : T("Without your latest changes."), click: run(async () => { await invoke("video_send", { path: v.file, to: f.id }); await vidLoad(); }) }));
  tmMenu(x, y, [
    { label: T("Edit"), click: () => studioOpen(v.id, v.month) },
    { label: T("Rename"), click: () => vidRename(v, x, y) },
    { label: T("Make a copy"), click: run(async () => { await invoke("project_copy", { id: v.id, name: TF("{name} (copy)", { name: v.name }) }); }) },
    null, ...send,
    { label: T("Show the exported video"), off: !v.file, click: run(() => invoke("project_reveal", { path: v.file })) },
    { label: T("Save as one file"), sub: T("With all clips in it, for another PC or to keep."), click: run(async () => { if (await invoke("project_pack", { id: v.id })) moSay(T("The project file is ready.")); }) },
    null, { label: T("Delete this video"), sub: T("Your clips stay. Only the timeline goes."), danger: true, click: () => tmMenu(x, y, [
      { label: T("Yes, delete this video"), danger: true, click: run(() => invoke("project_delete", { id: v.id })) },
      { label: T("No, keep it"), click: () => {} }], v.name) },
  ], v.name);
}
const vidRename = (v, x, y) => nameBox(T("Name of the video"), v.name, 80, x, y, (name) => { if (name) invoke("project_rename", { id: v.id, name }).catch(say); });
/** A small window with one name in it. */
function nameBox(title, was, max, x, y, save) {
  const inp = mk("input"), ok = mk("button", "primary", T("Save")), foot = mk("div", "tm-foot");
  inp.type = "text"; inp.maxLength = max; inp.value = was; inp.spellcheck = false; inp.setAttribute("aria-label", title);
  const go = () => { closeShare(); const name = inp.value.trim(); if (name !== was) save(name); };
  ok.onclick = go; inp.onkeydown = (e) => { if (e.key === "Enter") { e.preventDefault(); go(); } };
  foot.append(ok);
  tmBox(x, y, "vm-name", mk("h3", "", title), inp, foot);
  inp.focus(); inp.select();
}
// The arrow keys in a menu outside the editor (inside it, tools.js does this).
addEventListener("keydown", (e) => {
  const m = !st.doc && tmOpen();
  if (!m || !["ArrowDown", "ArrowUp"].includes(e.key) || m.classList.contains("tm-box")) return;
  e.preventDefault();
  const v = [...m.querySelectorAll("button:not(:disabled)")], n = v.indexOf(document.activeElement);
  v[e.key === "ArrowDown" ? (n + 1) % v.length : (n <= 0 ? v.length : n) - 1]?.focus();
});

// Under the finished video in the editor: who puts it on YouTube?
function exFriends() {
  const box = $("ex-friends"), friends = (mo.data?.friends || []).filter((f) => f.state === "allowed"), last = vids.out.editor?.id;
  const sent = exFile && vids.out.items.find((i) => i.path === exFile);
  $("ex-show").classList.toggle("primary", !friends.length);
  if (sent) {
    if (!box.querySelector(".vid")) { const el = mk("div", "vid"), t = mk("div"); t.append(mk("b"), mk("small")); el.append(t); box.replaceChildren(el); }
    box.querySelector("b").textContent = vidLine(sent);
    box.querySelector("small").textContent = sent.state === "waiting" ? T("You can close this. Leave Clipper running.") : "";
    return;
  }
  if (!friends.length) return box.replaceChildren();
  friends.sort((a, b) => (b.id === last) - (a.id === last) || a.name.localeCompare(b.name));
  const row = mk("div", "ex-who");
  row.append(...friends.map((f, n) => {
    const b = mk("button", n === 0 && (f.id === last || friends.length === 1) ? "primary" : "", f.name);
    b.onclick = async () => {
      for (const x of row.children) x.disabled = true;
      await invoke("video_send", { path: exFile, to: f.id }).catch(say);
      await vidLoad();
      exFriends();
    };
    return b;
  }));
  box.replaceChildren(mk("b", "", T("Everything right? Send it to the friend who puts it on YouTube:")), row);
}
I18N.onLang(vidDraw);
vidLoad();
