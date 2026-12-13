// Corner notification: filled in by the app (notify.rs) through the "toast" event.
// "Game detected" brings buttons ("Not now", "Never for this game"); their
// choice goes back to the app as toast_action.
const card = document.getElementById("card");
const { invoke } = window.__TAURI__.core;
window.__TAURI__.event.listen("toast", ({ payload }) => {
  document.documentElement.dataset.theme = payload.theme || "system";
  document.getElementById("t").textContent = payload.title;
  document.getElementById("d").textContent = payload.detail || "";
  const actions = payload.actions || [];
  document.getElementById("acts").replaceChildren(...actions.map(([id, label]) => {
    const b = document.createElement("button");
    b.textContent = label;
    b.onclick = () => {
      card.classList.remove("show");
      invoke("toast_action", { action: id, game: payload.context || "" }).catch(() => {});
    };
    return b;
  }));
  card.className = "card " + (payload.kind || "info") + (actions.length ? " ask" : "");
  void card.offsetWidth; // restart the animation
  card.classList.add("show");
});
