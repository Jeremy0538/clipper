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
