// Own dropdowns instead of Windows' native <select> lists (design pass, 0.6.8).
// Every <select> stays in the page, hidden, as the source of truth: code keeps using
// .value, .options, add() and onchange. A button shows the chosen option and opens a
// menu in the style of the app's other menus; picking sets the value and fires
// "change" like the native list did. Loaded before main.js.
(() => {
  const CARET = '<svg class="ico caret" viewBox="0 0 24 24" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg>';
  let open = null;   // { sel, btn, menu }

  const text = (sel) => sel.options[sel.selectedIndex]?.text ?? "";

  function sync(sel) {
    const b = sel._menuBtn;
    if (!b) return;
    b.querySelector(".sel-text").textContent = text(sel);
    b.disabled = sel.disabled;
    b.title = sel.title;
    b.classList.toggle("hidden", sel.classList.contains("hidden"));
    if (open?.sel === sel) render(open);
  }

  // Setting .value or .selectedIndex from code updates the button too.
  for (const k of ["value", "selectedIndex"]) {
    const d = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, k);
    Object.defineProperty(HTMLSelectElement.prototype, k, { ...d, set(v) { d.set.call(this, v); sync(this); } });
  }

  function close(focusBtn = false) {
    if (!open) return false;
    const { btn, menu } = open;
    open = null;
    // It rolls up again; keys and clicks don't reach it any more.
    if (matchMedia("(prefers-reduced-motion: reduce)").matches || !btn.isConnected) menu.remove();
    else { menu.classList.add("closing"); menu.inert = true; setTimeout(() => menu.remove(), 140); }
    btn.classList.remove("open");
    btn.setAttribute("aria-expanded", "false");
    if (focusBtn) btn.focus();
    return true;
  }

  function pick(sel, i, focusBtn) {
    const changed = sel.selectedIndex !== i;
    close(focusBtn);
    if (!changed) return;
    sel.selectedIndex = i;
    sel.dispatchEvent(new Event("input", { bubbles: true }));
    sel.dispatchEvent(new Event("change", { bubbles: true }));
  }

  function render(o) {
    const { sel, menu } = o;
    menu.replaceChildren(...[...sel.options].map((opt, i) => {
      const it = document.createElement("button");
      it.type = "button";
      it.setAttribute("role", "option");
      it.textContent = opt.text;
      it.disabled = opt.disabled;
      it.classList.toggle("on", i === sel.selectedIndex);
      it.setAttribute("aria-selected", String(i === sel.selectedIndex));
      // A keyboard pick (Enter/Space) gives the focus back to the button; a mouse pick doesn't,
      // so the editor's keys (Space = play) keep working after choosing a speed.
      it.onclick = (e) => pick(sel, i, e.detail === 0);
      return it;
    }));
  }

  function place({ btn, menu }) {
    const r = btn.getBoundingClientRect();
    menu.style.minWidth = `${r.width}px`;
    const m = menu.getBoundingClientRect();
    const below = innerHeight - r.bottom - 8, above = r.top - 8;
    const up = m.height > below && above > below;   // open upwards near the bottom (the clip-length list)
    const room = Math.max(120, up ? above : below);
    menu.style.maxHeight = `${room}px`;
    const h = Math.min(m.height, room);
    menu.style.top = `${up ? r.top - 4 - h : r.bottom + 4}px`;
    menu.style.left = `${Math.max(4, Math.min(r.left, innerWidth - m.width - 4))}px`;
    menu.classList.toggle("up", up);
  }

  function openMenu(sel, btn, viaKey = false) {
    if (close()) return;
    const menu = document.createElement("div");
    menu.className = "games-menu select-menu";
    menu.setAttribute("role", "listbox");
    const o = { sel, btn, menu };
    render(o);
    document.body.append(menu);
    open = o;
    place(o);
    // Keep it at the button while open (the view behind it can still move: a clip loading,
    // the zoom being set).
    const follow = () => {
      if (open !== o) return;
      if (!btn.isConnected || !btn.getClientRects().length) return close();   // its row was hidden
      place(o);
      requestAnimationFrame(follow);
    };
    requestAnimationFrame(follow);
    btn.classList.add("open");
    btn.setAttribute("aria-expanded", "true");
    const on = menu.querySelector(".on") || menu.querySelector("button:not(:disabled)");
    on?.scrollIntoView({ block: "nearest" });
    on?.focus({ preventScroll: true });   // keys go to the menu, not to the view behind it
    if (viaKey) menu.classList.add("kbd");
    menu.addEventListener("keydown", (e) => {
      menu.classList.add("kbd");
      const items = [...menu.querySelectorAll("button:not(:disabled)")];
      const i = items.indexOf(document.activeElement);
      const go = (j) => { e.preventDefault(); items[Math.max(0, Math.min(items.length - 1, j))]?.focus(); };
      if (e.key === "ArrowDown") go(i + 1);
      else if (e.key === "ArrowUp") go(i - 1);
      else if (e.key === "Home" || e.key === "PageUp") go(0);
      else if (e.key === "End" || e.key === "PageDown") go(items.length - 1);
      else if (e.key === "Escape") { e.preventDefault(); close(true); }
      else if (e.key === "Tab") { e.preventDefault(); close(true); }
      else if (e.key.length === 1 && e.key !== " ") {
        // Type a letter: the next option starting with it.
        const k = e.key.toLowerCase(), n = items.length;
        for (let s = 1; s <= n; s++) { const it = items[(i + s) % n]; if (it.textContent.trim().toLowerCase().startsWith(k)) { go((i + s) % n); break; } }
      }
      e.stopPropagation();   // Esc must not also close Settings or the editor
    });
  }

  function enhance(sel) {
    if (sel._menuBtn) return;
    const b = document.createElement("button");
    b.type = "button";
    b.className = "select-btn";
    b.dataset.for = sel.id || "";
    b.setAttribute("aria-haspopup", "listbox");
    b.setAttribute("aria-expanded", "false");
    b.innerHTML = `<span class="sel-text"></span>${CARET}`;
    sel._menuBtn = b;
    sel.classList.add("enhanced");
    sel.tabIndex = -1;
    sel.after(b);
    // The row's label pointed at the list: now it names the button.
    if (sel.id) {
      b.id = `${sel.id}-btn`;
      for (const l of document.querySelectorAll(`label[for="${sel.id}"]`)) l.htmlFor = b.id;
      b.setAttribute("aria-label", sel.getAttribute("aria-label") || sel.title || "");
    }
    b.onclick = (e) => { e.stopPropagation(); openMenu(sel, b); };
    b.addEventListener("keydown", (e) => {
      if (["ArrowDown", "ArrowUp", "Enter", " "].includes(e.key)) { e.preventDefault(); e.stopPropagation(); openMenu(sel, b, true); }
    });
    new MutationObserver(() => sync(sel)).observe(sel, { childList: true, subtree: true, characterData: true, attributes: true, attributeFilter: ["disabled", "title", "class"] });
    sync(sel);
  }

  document.addEventListener("click", (e) => { if (open && !open.menu.contains(e.target)) close(); });
  window.addEventListener("resize", () => close());
  // Scrolling the page behind it (Settings, the clip list) closes it; scrolling the menu doesn't.
  document.addEventListener("scroll", (e) => { if (open && !open.menu.contains(e.target)) close(); }, true);
  window.addEventListener("blur", () => close());

  for (const s of document.querySelectorAll("select")) enhance(s);
  window.enhanceSelect = enhance;   // for a <select> made later
})();
