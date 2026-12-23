// a3-select-w27 — 选中 w27@mock.local 账户（侧栏账户行）
(() => {
  const rows = [...document.querySelectorAll('*')].filter(e => e.children.length === 0 && e.textContent.trim() === 'w27@mock.local');
  const el = rows.find(e => e.closest('[class*=sidebar]')) || rows[0];
  if (!el) return '{"err":"account row missing"}';
  el.click();
  return '{"accountSelected":true}';
})()
