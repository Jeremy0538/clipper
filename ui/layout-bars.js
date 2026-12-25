// The bar above the timeline stays one row: when it gets narrow, buttons keep only their
// picture. From the right to the left: the first ones are the most important and keep their text
// longest. Any button with a picture and a <span> joins in by itself.
function stFitTools() {
  const bar = $("view-studio").querySelector(".st-tools"), room = bar.clientWidth;
  if (!room) return;
  const all = [...bar.querySelectorAll(":scope > button, #tm-tools > button")].filter((b) => b.querySelector("svg") && b.querySelector("span"));
  const was = all.map((b) => b.classList.contains("ic")), list = [...all].sort((a, b) => b.getBoundingClientRect().left - a.getBoundingClientRect().left);
  bar.classList.add("nofx");
  for (const b of all) b.classList.remove("ic");
  const fits = () => bar.scrollWidth <= room;
  let n = 0;
  while (n < list.length && !fits()) list[n++].classList.add("ic");
  const now = all.map((b) => b.classList.contains("ic"));
  all.forEach((b, i) => b.classList.toggle("ic", was[i])); void bar.offsetWidth; bar.classList.remove("nofx");
  all.forEach((b, i) => b.classList.toggle("ic", now[i]));
}
addEventListener("DOMContentLoaded", () => {
  $("st-fit").insertAdjacentHTML("afterbegin", '<svg class="ico" viewBox="0 0 24 24" aria-hidden="true"><path d="M4 6v12M20 6v12M7.5 12h9M10 9l-3 3 3 3M14 9l3 3-3 3"/></svg>');
  const bar = $("view-studio").querySelector(".st-tools"), soon = () => requestAnimationFrame(stFitTools);
  new ResizeObserver(stFitTools).observe(bar);
  new MutationObserver(soon).observe(bar, { childList: true, subtree: true, characterData: true });
  document.fonts?.ready.then(soon);
});
