// a3-close-progress — 点关闭按钮
(() => {
  const b = [...document.querySelectorAll('button')].find(x => x.textContent.trim() === '关闭');
  if (b) { b.click(); return '{"closed":true}'; }
  return '{"err":"no close btn"}';
})()
