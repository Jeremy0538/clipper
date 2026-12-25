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
  toastCard(card, payload, window.__TAURI__.core.convertFileSrc);
  const actions = payload.actions || [];
  card.querySelector(".acts").replaceChildren(...actions.map(([id, label]) => {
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
  card.onclick = opens ? (e) => { if (!e.target.closest("button")) card.querySelector(".acts button").click(); } : null;
  card.dataset.acted = "";
  void card.offsetWidth; // restart the animation
  card.classList.add("enter");
});
// Before the window hides (notify.rs waits for this animation).
window.__TAURI__.event.listen("toast-leave", () => {
  card.classList.remove("enter");
  card.classList.add("leave");
});
