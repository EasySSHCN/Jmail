// b1-delete2 — 点确认删除
(() => {
  const findRow = () => [...document.querySelectorAll('.rule-row')].find(r => r.textContent.includes('test-contact@example.com'));
  const row = findRow();
  if (!row) return JSON.stringify({ rowGone: true });
  const conf = [...row.querySelectorAll('button')].find(b => b.textContent.trim() === '确认删除');
  if (!conf) return JSON.stringify({ err: 'confirm btn missing', btns: [...row.querySelectorAll('button')].map(b => b.textContent.trim()) });
  conf.click();
  return '{"confirmClicked":true}';
})()
