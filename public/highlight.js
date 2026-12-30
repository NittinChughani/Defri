// This window has no desktop capability. Labels are rendered as text.
function render() {
  const data = window.defriMark;
  if (!data) return;
  const tag = document.getElementById("label");
  const scale = window.devicePixelRatio || 1;
  const [left, top, right, bottom] = data.insets;
  for (const [side, value] of Object.entries({ left, top, right, bottom })) {
    document.body.style.setProperty("--" + side, value / scale + "px");
  }
  tag.textContent = data.name;
  tag.hidden = Math.max(top, bottom) / scale < 34;
  tag.style.top = top > bottom ? "1px" : "auto";
  tag.style.bottom = top > bottom ? "auto" : "1px";
}
window.addEventListener("resize", render);
window.addEventListener("mark", render);
render();
