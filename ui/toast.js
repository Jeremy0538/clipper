// Corner notification: filled in by the app (notify.rs) through the "toast" event.
// "Game detected" brings buttons ("Not now", "Never for this game"); their
// choice goes back to the app as toast_action.
const card = document.getElementById("card");
const { invoke } = window.__TAURI__.core;
let seq = 0;   // counts pop-ups: a click's timers leave a newer one alone
window.__TAURI__.event.listen("toast", ({ payload }) => {
  seq++;
  document.documentElement.dataset.theme = payload.theme || "system";
  ACCENT.matugen = payload.matugen || null;
  ACCENT.apply(document.documentElement, payload.accent, payload.accent_color);
  document.getElementById("t").textContent = payload.title;
  document.getElementById("d").textContent = payload.detail || "";
  // The picture: a clip's still or a screenshot (with the length), a game's icon, or the logo.
  const img = document.getElementById("img"), src = payload.pic || payload.icon;
  img.onerror = () => { img.onerror = null; img.src = "logo.png"; card.classList.remove("media"); };
  img.src = src ? window.__TAURI__.core.convertFileSrc(src) : "logo.png";
  const d = Math.round(payload.dur || 0);
  document.getElementById("dur").textContent = payload.pic && d ? `${Math.floor(d / 60)}:${String(d % 60).padStart(2, "0")}` : "";
  const badge = document.getElementById("badge"), b = payload.badge;
  badge.className = "badge" + (b === "warn" ? " warn" : typeof b === "number" ? " count" : "");
  if (b === "ok") badge.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="m5 12.5 4.5 4.5L19 7.5"/></svg>';
  else badge.textContent = b === "warn" ? "!" : b ? String(b) : "";
  const actions = payload.actions || [];
  document.getElementById("acts").replaceChildren(...actions.map(([id, label]) => {
    const b = document.createElement("button");
    b.textContent = label;
    b.onclick = () => {
      if (card.dataset.acted === "1") return;   // one action per pop-up (double click)
      card.dataset.acted = "1";
      b.classList.add("tap");   // seen before the pop-up goes
      const at = seq;
      setTimeout(() => { if (seq === at) { card.classList.remove("enter"); card.classList.add("leave"); } }, 160);
      // After the tap and the fade (toast_action hides the window, unless a
      // newer pop-up came meanwhile).
      setTimeout(() => invoke("toast_action", { action: id, game: payload.context || "", hide: seq === at }).catch(() => {}), 220);
    };
    return b;
  }));
  // The picture and the text of a saved clip open it too, not only the buttons.
  const opens = actions[0]?.[0] === "play";
  card.onclick = opens ? (e) => { if (!e.target.closest("button")) document.querySelector("#acts button").click(); } : null;
  card.dataset.acted = "";
  card.className = "card " + (payload.kind || "info") + (actions.length ? " ask" : "") + (payload.pic ? " media" : "") + (opens ? " opens" : "")
    + (b ? " has-badge" : "") + (payload.stack ? " stack" : "") + (payload.flash ? " flash" : "");
  void card.offsetWidth; // restart the animation
  card.classList.add("enter");
});
// Before the window hides (notify.rs waits for this animation).
window.__TAURI__.event.listen("toast-leave", () => {
  card.classList.remove("enter");
  card.classList.add("leave");
});
