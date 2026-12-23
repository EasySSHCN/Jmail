// t03-unread-count — 侧栏收件箱行未读计数
(() => {
  const els = [...document.querySelectorAll('*')].filter(e => e.children.length === 0 && e.textContent.trim() === '收件箱' && e.closest('[class*=sidebar]'));
  const inboxEl = els[els.length - 1];
  if (!inboxEl) return '{"err":"inbox row missing"}';
  const rowEl = inboxEl.closest('[class*=row], [class*=folder], li, div');
  const scope = rowEl && rowEl.parentElement ? rowEl.parentElement : inboxEl.parentElement;
  const txt = scope.textContent.trim().slice(0, 40);
  const m = txt.match(/(\d+)\s*$/);
  return JSON.stringify({ inboxRowText: txt, unreadCount: m ? Number(m[1]) : null });
})()
