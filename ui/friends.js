// Settings → Editor (5a): clips with friends in two groups that fold in and out. What needs an
// answer (a friend who asks, Windows that stops the clips) shows while a group is folded, too.
// Until you fold one yourself: "Others are the editor" is closed for who is the editor and sends nothing.
const frOpen = JSON.parse(localStorage.getItem("fr-fold") || "{}");
const frIs = (k) => frOpen[k] ?? (k === "me" || !!out.editor || !settings?.receive_clips);
const FR_MANY = 8;
let frAll = false, frAsk = "", frCode = false;
const frFace = (name) => { const e = mk("i", "fr-face", ([...name.trim()][0] || "?").toUpperCase()); e.title = name; return e; };
function frHead(k, sub, names) {
  const b = $("fr-" + k), open = frIs(k), who = b.querySelector(".fr-who");
  b.setAttribute("aria-expanded", String(open));
  $("fr-" + k + "-in").classList.toggle("hidden", !open);
  b.querySelector("small").textContent = sub;
  who.replaceChildren(...(open ? [] : names.slice(0, 5).map(frFace)));
  if (!open && names.length > 5) who.append(mk("i", "fr-face more", "+" + (names.length - 5)));
}
for (const k of ["me", "them"]) $("fr-" + k).onclick = () => { frOpen[k] = !frIs(k); localStorage.setItem("fr-fold", JSON.stringify(frOpen)); frHeads(); };
function frHeads() {
  const ok = (mo.data?.friends || []).filter((f) => f.state === "allowed"), ed = out.editor;
  frHead("me", ok.length ? TP(ok.length, "{n} friend sends you clips", "{n} friends send you clips") : T("Nobody sends you clips yet"), ok.map((f) => f.name));
  frHead("them", ed ? ed.gate === "allowed" ? T("You send clips to your editor") : sendLine() : T("You don't send clips to anybody yet"), []);
}
friendsDraw = function () {
  if (!mo.data) return;
  const code = mo.data.code, is = JSON.stringify([mo.data.friends.map((f) => [f.id, f.name, f.state, f.needs]), I18N.lang(), frAll, frAsk]);
  $("in-code").textContent = frCode ? code : code.slice(0, 4) + "…";
  $("fr-code").classList.toggle("hidden", frCode);
  $("in-dir").textContent = mo.data.dir;
  frHeads();
  if (is === friendsDraw.is) return;   // the editor may be typing in it
  friendsDraw.is = is;
  const by = (s) => mo.data.friends.filter((f) => f.state === s).sort((a, b) => a.name.localeCompare(b.name));
  const allow = (f, on) => async (e) => { e.currentTarget.disabled = true; frAsk = ""; await invoke("inbox_friend", { id: f.id, allow: on }).catch(say); friendsDraw.is = ""; moLoad(); };
  $("fr-asking").replaceChildren(...by("asking").map((f) => {
    const row = mk("div", "set"), text = mk("div", "set-text"), no = mk("button", "", T("Don't allow"));
    text.append(mk("b", "", TF("{name} wants to send you clips", { name: f.name })));
    no.onclick = allow(f, false);
    if (f.needs) { const c = checkField(f); text.append(c.hint); row.append(text, c.box, no, c.yes); }
    else { const yes = mk("button", "primary", T("Allow")); yes.onclick = allow(f, true); row.append(text, no, yes); }
    return row;
  }));
  const list = [...by("allowed"), ...by("refused")], show = frAll ? list : list.slice(0, FR_MANY);
  $("friends-none").classList.toggle("hidden", mo.data.friends.length > 0);
  $("friends").classList.toggle("hidden", !list.length);
  $("friends").replaceChildren(...show.map((f) => {
    const on = f.state === "allowed", box = mk("div", "fr-one" + (on ? "" : " off")), text = mk("span", "fr-name");
    text.append(mk("b", "", f.name), mk("small", "", on ? T("Sends you clips") : T("Can't send you clips")));
    box.append(frFace(f.name), text);
    if (frAsk === f.id) {
      const no = mk("button", "small danger", T("Don't allow any more?"));
      no.onclick = allow(f, false);
      no.onkeydown = (e) => { if (e.key === "Escape") { e.stopPropagation(); frAsk = ""; friendsDraw(); } };
      box.append(no); requestAnimationFrame(() => no.focus());
    } else if (on) {
      const x = mk("button", "iconbtn fr-x");
      x.innerHTML = '<svg class="ico" viewBox="0 0 24 24"><path d="M6 6l12 12M18 6 6 18"/></svg>'; x.title = T("Don't allow any more"); x.setAttribute("aria-label", TF("Don't allow {name} any more", { name: f.name }));
      x.onclick = () => { frAsk = f.id; friendsDraw(); };
      box.append(x);
    } else if (f.needs) { const c = checkField(f); text.lastChild.replaceWith(c.hint); box.classList.add("wide"); box.append(c.box, c.yes); }
    else { const b = mk("button", "small", T("Allow")); b.onclick = allow(f, true); box.append(b); }
    return box;
  }));
  if (list.length > show.length) { const b = mk("button", "fr-more", TF("Show all {n}", { n: list.length })); b.onclick = () => { frAll = true; friendsDraw(); }; $("friends").append(b); }
};
$("fr-code").onclick = () => { frCode = true; friendsDraw(); };
// Windows Firewall only shows when it stops the clips.
const frWall = wallShow;
wallShow = function (ok) { frWall(ok); $("in-wall").textContent = T("Allow…"); $("fr-wall").classList.toggle("hidden", !!ok); };
const frOut = outDraw;
outDraw = function () { frOut(); frHeads(); };
const frPage = editorPage;
editorPage = function () { frPage(); $("ed-send-part").classList.remove("hidden"); $("in-stop-row").classList.remove("hidden"); $("fr-off").classList.toggle("hidden", !!settings.receive_clips); frHeads(); };
I18N.onLang(() => { friendsDraw.is = ""; friendsDraw(); });
