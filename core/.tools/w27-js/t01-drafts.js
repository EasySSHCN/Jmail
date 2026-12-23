// t01-drafts — 点草稿箱
(() => {
  const el = [...document.querySelectorAll('*')].find(e => e.children.length === 0 && e.textContent.trim() === '草稿箱' && e.closest('[class*=sidebar]'));
  if (!el) return '{"err":"drafts missing"}';
  el.click();
  return '{"draftsClicked":true}';
})()
