// Settings → Notifications (6): the real pop-up as an example with every kind, filled in like notify.rs does.
{
  // A drawn picture: never a clip of the user, that could show on a stream.
  const PIC = "data:image/svg+xml," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 214 120"><defs><linearGradient id="g" x2="0" y2="1"><stop stop-color="#143a5c"/><stop offset="1" stop-color="#3ea7c4"/></linearGradient></defs><path fill="url(#g)" d="M0 0h214v120H0z"/><circle cx="160" cy="32" r="13" fill="#f3dfb6"/><path fill="#1a4d68" d="M0 94 34 52l28 34 30-46 40 54 26-30 56 32v24H0z"/><path fill="#123247" d="M0 92h214v28H0z"/></svg>');
  const DATA = {
    saved: () => ({ kind: "saved", title: T("Clip saved"), detail: "Minecraft", pic: PIC, dur: 30, badge: "ok" }),
    game: () => ({ kind: "info", title: TF("Clipping {game}", { game: "Minecraft" }), detail: "" }),
    clipping: () => ({ kind: "info", title: T("Clipper on") }),
    problems: () => ({ kind: "error", title: T("Microphone not found"), badge: "warn" }),
    other: () => ({ kind: "info", title: T("Old clips deleted"), detail: TF("{n} · storage limit reached", { n: 3 }) }),
  };
  const draw = () => { for (const e of document.querySelectorAll("#toast-kinds [data-pop]")) toastCard(e, DATA[e.dataset.pop](), (s) => s); };
  I18N.onLang(draw);
  draw();
}
