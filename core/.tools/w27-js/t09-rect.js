// t09-rect — 读面板矩形
(() => {
  const pal = document.querySelector('[class*=palette], [class*=command]');
  if (!pal || pal.offsetParent === null) return '{"open":false}';
  const r = pal.getBoundingClientRect();
  return JSON.stringify({ open: true, x: Math.round(r.x), y: Math.round(r.y), w: Math.round(r.width), h: Math.round(r.height) });
})()
