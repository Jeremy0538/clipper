// Loaded before all other scripts, so Help hears F1 and Esc first: Esc then goes back in Help instead of closing the editor.
addEventListener("keydown", (e) => { if (typeof hpKey === "function") hpKey(e); }, true);
