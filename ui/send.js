// Clips to the group's editor (0.10): the button on a clip, the queue, and Settings → Editor
// (for a clipper: the link with the editor; for the editor: the code and the friends).
let out = { items: [], editor: null, live: {}, name: "" };
const outBy = new Map();   // path → item
const SEND = '<svg class="ico" viewBox="0 0 24 24"><path d="M20.5 3.5 3.5 10.2l6.8 3.5 3.5 6.8Z"/><path d="m10.3 13.7 4.2-4.2"/></svg>';
const SEND_OK = '<svg class="ico" viewBox="0 0 24 24"><path d="m5 12.5 4.5 4.5L19 7.5"/></svg>';
const SEND_WAIT = '<svg class="ico" viewBox="0 0 24 24"><circle cx="12" cy="12" r="8.5"/><path d="M12 7.5V12l3 2"/></svg>';

let outTimer = 0;
function outLater() { if (!outTimer) outTimer = setTimeout(() => { outTimer = 0; outLoad(); }, 250); }
async function outLoad() {
  try { out = await invoke("outbox_state") || out; } catch (err) { return uiLog("outbox: " + err); }
  outBy.clear();
  for (const i of out.items) outBy.set(i.path, i);
  document.body.classList.toggle("has-editor", !!out.editor);
  for (const el of document.querySelectorAll("#clips > .clip")) sendPaint(el);
  if (ed.info) sendPaint($("view-editor"), ed.info.path);
  outDraw();
}
listen("outbox", outLater);

// ---------- the buttons ----------
function sendPaint(el, path = el.dataset.path) {
  const b = el.querySelector(".send-btn");
  if (!b) return;
  const i = outBy.get(path), st = i?.state || "";
  if (b.dataset.st === st + I18N.lang()) return;
  b.dataset.st = st + I18N.lang();
  b.innerHTML = st === "sent" ? SEND_OK : st === "waiting" ? SEND_WAIT : SEND;
  b.classList.toggle("sent", st === "sent");
  b.title = st === "sent" ? T("The editor has this clip") : st === "waiting" ? T("On its way to the editor. Click to take it back.")
    : st === "failed" ? T("Sending failed. Click to try again.") : T("Send to the editor");
  b.setAttribute("aria-label", b.title);
}
function sendButton(c) {
  const b = document.createElement("button");
  b.className = "iconbtn send-btn";
  b.onclick = (e) => { e.stopPropagation(); sendToggle(c.path); };
  return b;
}
async function sendToggle(path) {
  const i = outBy.get(path);
  if (i?.state === "sent") return say(T("The editor has this clip already."));
  if (i?.state === "waiting") { await invoke("outbox_cancel", { id: i.id }).catch(say); say(T("Taken back: this clip isn't sent.")); return outLoad(); }
  await sendPaths([path]);
}
async function sendPaths(paths) {
  const camera = await camSendAsk(paths);
  if (camera == null) return;
  try {
    const n = await invoke("send_to_editor", { paths, camera });
    await outLoad();
    say(!n ? T("These clips are on their way already.") : out.editor?.gate === "waiting" ? T("Added. It goes as soon as the editor has allowed you.")
      : TP(n, "{n} clip goes to the editor.", "{n} clips go to the editor."));
  } catch (err) { say(err); }
}
$("sel-send").onclick = async () => { const p = selected.filter((x) => !isImage(x)); selected = []; selecting = false; syncSelection(); await sendPaths(p); };
$("ed-send").onclick = () => { if (ed.info) sendToggle(ed.info.path); };

// ---------- how it is going, in one line ----------
function sendLine() {
  const l = out.live, n = out.items.filter((i) => i.state === "waiting").length;
  const gate = out.editor?.gate;
  if (gate === "waiting" && l.wait === "offline") return T("Your editor hasn't got your request yet: their PC can't be reached. Their Clipper must be open. Yours keeps trying.");
  if (gate === "waiting" && l.wait === "network") return T("No connection. Check your internet, or whether a virus scanner's firewall blocks Clipper.");
  if (gate === "waiting" && l.wait === "connecting") return T("Looking for the editor's PC…");
  if (gate === "waiting") return T("Waiting until the editor allows you. That is only needed once.");
  if (gate === "refused") return T("The editor doesn't accept clips from you. Ask them about it, then connect again.");
  if (!n) return T("Everything has arrived.");
  if (gate === "closed") return T("Your editor isn't receiving clips at the moment. They wait here.");
  if (l.sending != null) {
    const i = out.items.find((x) => x.id === l.sending), pct = i ? Math.floor(100 * l.sent / Math.max(1, i.size)) : 0;
    return l.route === "relay" ? TF("Sending {pct}%, but slowly: no direct connection. A virus scanner's firewall may block Clipper here or at the editor.", { pct })
      : TF("Sending {pct}% ({speed}/s)", { pct, speed: fmtSize(l.speed) });
  }
  return { game: T("Paused while you play, so your game doesn't lag."), offline: T("The editor's PC is off. Your clips go by themselves when it is on."),
    disk: T("The editor's drive is full. Your clips wait until there is room."), network: T("No connection. Check your internet, or whether a virus scanner's firewall blocks Clipper."),
    busy: T("A friend is sending the same clip. Yours waits for a moment."), connecting: T("Looking for the editor's PC…") }[l.wait] || T("Your clips go in a moment.");
}

function outDraw() {
  const q = $("send-queue"), waiting = out.items.filter((i) => i.state === "waiting"), failed = out.items.filter((i) => i.state === "failed");
  const alert = out.editor?.gate === "refused" || failed.length > 0;
  q.classList.toggle("hidden", !out.editor || (!waiting.length && !alert && out.editor.gate !== "waiting"));
  q.classList.toggle("alert", alert);
  q.innerHTML = SEND;
  q.append(alert && !waiting.length ? T("Editor") : waiting.length ? TF("{n} to the editor", { n: waiting.length }) : T("Waiting for the editor"));
  q.title = sendLine();
  if (!settingsOpen()) return;
  $("pair-ask").classList.toggle("hidden", !!out.editor);
  $("pair-on").classList.toggle("hidden", !out.editor);
  if (!out.editor) return;
  $("pair-state").textContent = sendLine();
  const digits = out.editor.gate === "waiting" ? out.editor.check || "" : "";
  $("pair-check-row").classList.toggle("hidden", !digits);
  $("pair-check").textContent = digits.slice(0, 3) + " " + digits.slice(3);
  if (document.activeElement !== $("pair-name")) $("pair-name").value = out.name;
  const list = [...waiting, ...failed];
  $("queue-title").classList.toggle("hidden", !list.length);
  $("queue").replaceChildren(...list.slice(0, 50).map((i) => {
    const row = mk("div", "set"), text = mk("div", "set-text"), b = mk("button", "", i.state === "failed" ? T("Remove") : T("Don't send"));
    const now = out.live.sending === i.id;
    const file = i.path.split(/[\\/]/).pop().replace(/\.\w+$/, "");
    text.append(mk("b", "", file), mk("small", "", i.why === "gone" ? T("The clip isn't there any more.") : i.why === "damaged" ? T("The clip couldn't be sent whole.")
      : now ? TF("Sending: {done} of {size}", { done: fmtSize(out.live.sent), size: fmtSize(i.size) }) : TF("Waiting, {size}", { size: fmtSize(i.size) })));
    b.onclick = async () => { b.disabled = true; await invoke("outbox_cancel", { id: i.id }).catch(say); outLoad(); };
    row.append(text, b);
    return row;
  }));
}
$("send-queue").onclick = () => openEditorSettings();
async function openEditorSettings() {
  await openSettings();
  if (setViewNow === "simple") $("ed-box").scrollIntoView({ block: "center" });
  else showSection("editor");
}

// ---------- Settings → Editor ----------
function pairOpen(on) {
  $("pair-form").classList.toggle("hidden", !on);
  $("pair-open").setAttribute("aria-expanded", String(on));
  if (on) $("pair-code").focus();
}
$("pair-open").onclick = () => pairOpen($("pair-form").classList.contains("hidden"));
$("pair-name").onchange = async (e) => {
  await invoke("editor_name", { name: e.target.value }).then(() => say(T("Saved.")), say);
  e.target.blur();
  outLoad();
};
$("pair-name").onkeydown = (e) => { if (e.key === "Enter") e.target.blur(); };
$("pair-go").onclick = async () => {
  const b = $("pair-go");
  b.disabled = true;
  try {
    await invoke("editor_pair", { code: $("pair-code").value, name: $("pair-me").value });
    $("pair-code").value = "";
    pairOpen(false);
    $("pair-err").textContent = "";
    await outLoad();
  } catch (err) { $("pair-err").textContent = String(err); }
  $("pair-err").classList.toggle("hidden", !$("pair-err").textContent);
  b.disabled = false;
};
for (const id of ["pair-code", "pair-me"]) $(id).onkeydown = (e) => { if (e.key === "Enter") $("pair-go").click(); };
$("pair-off").onclick = async () => { await invoke("editor_unpair").catch(say); outLoad(); };
$("pair-retry").onclick = () => invoke("outbox_retry").catch(say);

// The editor's half: code, folder, friends, firewall.
function friendsDraw() {
  $("in-code").textContent = mo.data.code;
  $("in-dir").textContent = mo.data.dir;
  const is = JSON.stringify([mo.data.friends.map((f) => [f.id, f.name, f.state, f.needs]), I18N.lang()]);
  if (is === friendsDraw.is) return;   // the editor may be typing in it
  friendsDraw.is = is;
  const order = { asking: 0, allowed: 1, refused: 2 };
  const list = [...mo.data.friends].sort((a, b) => order[a.state] - order[b.state] || a.name.localeCompare(b.name));
  $("friends-none").classList.toggle("hidden", list.length > 0);
  $("friends").replaceChildren(...list.map((f) => {
    const row = mk("div", "set"), text = mk("div", "set-text"), ok = f.state === "allowed";
    text.append(mk("b", "", f.name), mk("small", "", ok ? T("Sends you clips") : f.state === "asking" ? T("Wants to send you clips") : T("Can't send you clips")));
    if (f.needs) {
      const c = checkField(f);
      text.lastChild.replaceWith(c.hint);
      row.append(text, c.box, c.yes);
      return row;
    }
    const b = mk("button", f.state === "asking" ? "primary" : "", ok ? T("Stop") : T("Allow"));
    b.onclick = async () => { b.disabled = true; await invoke("inbox_friend", { id: f.id, allow: !ok }).catch(say); moLoad(); };
    row.append(text, b);
    return row;
  }));
}
$("in-copy").onclick = () => copyCode($("in-copy"));
$("in-open").onclick = () => invoke("inbox_open", { month: null }).catch(say);
$("in-stop").onclick = () => setEditorMode(false, false);
let wallKnown = null, wallLater = false;   // null: not looked yet
async function wallAsk() {
  $("in-wall").disabled = $("mo-wall-ok").disabled = true;
  const ok = await invoke("editor_firewall", { ask: true }).catch(() => false);
  wallShow(ok);
  say(ok ? T("Windows Firewall lets clips in now.") : T("Windows Firewall wasn't changed. Click Allow and then Yes."));
}
$("in-wall").onclick = $("mo-wall-ok").onclick = wallAsk;
$("mo-wall-later").onclick = () => { wallLater = true; wallShow(wallKnown); };
function wallShow(ok) {
  wallKnown = ok;
  $("mo-wall").classList.toggle("hidden", ok || wallLater);
  $("mo-wall-ok").disabled = false;
  $("in-wall").disabled = ok;
  $("in-wall").textContent = ok ? T("Allowed") : T("Allow…");
}

// Called when settings load and when the page opens.
function editorPage() {
  const possible = !!settings.editor_possible, on = editorOn(), receive = !!settings.receive_clips;
  $("row-editor").classList.toggle("hidden", !possible);
  $("editor-switch").textContent = on ? T("Turn off…") : T("Turn on…");
  $("ed-receive").classList.toggle("hidden", !receive);
  $("ed-send-part").classList.toggle("hidden", on);
  $("in-stop-row").classList.toggle("hidden", on);
  // The notice above the months stays until it is allowed; "Not now" is until the next start.
  if (receive && wallKnown === null) { wallKnown = false; invoke("editor_firewall", { ask: false }).then(wallShow).catch(() => {}); }
}
let edSeen = false;
new MutationObserver(() => {
  const open = settingsOpen();
  if (open === edSeen) return;
  edSeen = open;
  if (!open) return;
  pairOpen(false);
  outDraw();
  if (settings?.receive_clips) invoke("editor_firewall", { ask: false }).then(wallShow).catch(() => {});
}).observe($("view-settings"), { attributes: true, attributeFilter: ["class"] });
I18N.onLang(() => { outLoad(); if (settings) editorPage(); });
// (The first outLoad is at the end of months.js, when everything is there.)
