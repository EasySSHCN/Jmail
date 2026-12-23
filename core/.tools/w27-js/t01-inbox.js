// t01-inbox — 点收件箱
(() => {
  const els = [...document.querySelectorAll('*')].filter(e => e.children.length === 0 && e.textContent.trim() === '收件箱' && e.closest('[class*=sidebar]'));
  const el = els[els.length - 1];
  if (!el) return '{"err":"inbox missing"}';
  el.click();
  return '{"inboxClicked":true}';
})()
