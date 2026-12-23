// t02-hover-check — hover 分隔线断言高亮
(() => {
  const divs = [...document.querySelectorAll('.col-divider')];
  const d = divs[0];
  if (!d) return '{"err":"no divider"}';
  const cs = getComputedStyle(d);
  const before = cs.backgroundColor;
  const r = d.getBoundingClientRect();
  return JSON.stringify({ bgBefore: before, x: Math.round(r.x + r.width / 2), y: Math.round(r.y + r.height / 2), cls: d.className });
})()
