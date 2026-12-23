// t03-rect3 — 行3 坐标
(() => {
  const row = [...document.querySelectorAll('.thread-row')][2];
  if (!row) return '{"err":"no row"}';
  const b = row.getBoundingClientRect();
  return JSON.stringify({ x: Math.round(b.x + b.width / 2), y: Math.round(b.y + b.height / 2) });
})()
