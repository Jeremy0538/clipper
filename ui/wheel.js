// Linux: the mouse wheel. WebKitGTK starts its scroll animation again at every notch, so the page
// almost stood still for a frame each time (steps of 63, 58, 7, 70 px): it stuttered at 165 fps too.
// Here the page follows the wheel like a damped spring: the speed never jumps. Touchpads, Ctrl
// (zoom) and boxes with a wheel of their own (preventDefault) are left alone.
(() => {
  if (!window.CLIPPER_MEDIA) return;   // only Linux has it
  const STIFF = 24;   // per second: higher follows the wheel closer
  const still = matchMedia("(prefers-reduced-motion: reduce)");
  let run = null;   // { el, pos, to, v, set, at }
  const roomIn = (el, d) => (d < 0 ? el.scrollTop > 0 : el.scrollTop + el.clientHeight < el.scrollHeight - 1);
  function boxAt(e, d) {
    for (let el = e.target; el instanceof Element; el = el.parentElement) {
      if (el.scrollHeight <= el.clientHeight + 1) continue;
      const c = getComputedStyle(el);
      if (!/auto|scroll/.test(c.overflowY)) continue;
      // The box that is moving keeps the wheel at its end: the page behind it mustn't start.
      if (run?.el === el || roomIn(el, d)) return el;
      if (/contain|none/.test(c.overscrollBehaviorY)) return null;
    }
    return null;
  }
  function step(now) {
    const r = run;
    if (!r) return;
    // Moved by something else (the scrollbar, a key, another list): that wins.
    if (!r.el.isConnected || Math.abs(r.el.scrollTop - r.set) > 1.5) { run = null; return; }
    const dt = Math.min(.05, Math.max(0, (now - r.at) / 1000)); r.at = now;
    r.to = Math.max(0, Math.min(r.el.scrollHeight - r.el.clientHeight, r.to));
    // A critically damped spring, exact for any frame length.
    const off = r.pos - r.to, k = (r.v + STIFF * off) * dt, f = Math.exp(-STIFF * dt);
    r.pos = r.to + (off + k) * f;
    r.v = (r.v - STIFF * k) * f;
    const done = Math.abs(r.pos - r.to) < .4 && Math.abs(r.v) < 12;
    r.el.scrollTo({ top: done ? r.to : r.pos, behavior: "instant" });
    r.set = r.el.scrollTop;
    if (done) run = null; else requestAnimationFrame(step);
  }
  addEventListener("wheel", (e) => {
    // One notch is 120 or 180 (it differs per compositor); a touchpad sends its own smooth little steps.
    if (e.defaultPrevented || e.ctrlKey || e.shiftKey || still.matches || !e.deltaY || e.deltaX || Math.abs(e.wheelDeltaY) < 60) return;
    const el = boxAt(e, e.deltaY);
    if (!el) return;
    e.preventDefault();
    const px = e.deltaMode === 1 ? e.deltaY * 40 : e.deltaMode === 2 ? e.deltaY * el.clientHeight * .9 : e.deltaY;
    if (run?.el !== el || Math.abs(el.scrollTop - run.set) > 1.5) {
      const go = !run;
      run = { el, pos: el.scrollTop, to: el.scrollTop, v: 0, set: el.scrollTop, at: performance.now() };
      if (go) requestAnimationFrame(step);
    }
    run.to += px;
  }, { passive: false });
})();
