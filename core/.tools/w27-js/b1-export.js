// b1-export — 点第一行的导出按钮
(() => {
  const rows = [...document.querySelectorAll('.rule-row')].filter(r => r.textContent.includes('@'));
  const row = rows.find(r => r.textContent.includes('demo@outlook.com'));
  if (!row) return '{"err":"row gone"}';
  const btn = [...row.querySelectorAll('button')].find(b => b.textContent.includes('导出'));
  if (!btn) return '{"err":"no export btn"}';
  btn.click();
  return '{"exportClicked":true}';
})()
