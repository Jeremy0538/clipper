// One pop-up card. Used by the real pop-up (toast.js) and by the examples in Settings → Notifications.
const TOAST_HTML = '<div class="pic"><span class="frame"><img src="logo.png" alt=""><span class="flash-cover"></span></span><span class="dur"></span><i class="badge"></i></div><div class="text"><div class="t"></div><div class="d"></div><div class="acts"></div></div>';
function toastCard(card, p, url) {
  if (!card.firstElementChild) card.innerHTML = TOAST_HTML;
  const q = (s) => card.querySelector(s);
  q(".t").textContent = p.title;
  q(".d").textContent = p.detail || "";
  // The picture: a clip's still or a screenshot (with the length), a game's icon, or the logo.
  const img = q("img"), src = p.pic || p.icon;
  img.onerror = () => { img.onerror = null; img.src = "logo.png"; card.classList.remove("media"); };
  img.src = src ? url(src) : "logo.png";
  const d = Math.round(p.dur || 0);
  q(".dur").textContent = p.pic && d ? `${Math.floor(d / 60)}:${String(d % 60).padStart(2, "0")}` : "";
  const badge = q(".badge"), b = p.badge;
  badge.className = "badge" + (b === "warn" ? " warn" : typeof b === "number" ? " count" : "");
  if (b === "ok") badge.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="m5 12.5 4.5 4.5L19 7.5"/></svg>';
  else badge.textContent = b === "warn" ? "!" : b ? String(b) : "";
  const n = p.actions?.length;
  card.className = "toast-card " + (p.kind || "info") + (n ? " ask" : "") + (p.pic ? " media" : "") + (p.actions?.[0]?.[0] === "play" ? " opens" : "")
    + (b ? " has-badge" : "") + (p.stack ? " stack" : "") + (p.flash ? " flash" : "");
}
