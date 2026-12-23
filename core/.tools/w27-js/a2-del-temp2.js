// a2-del-temp2 — 点最后一行的确认删除
(() => {
  const rows = [...document.querySelectorAll('.rule-row')];
  const last = rows[rows.length - 1];
  if (!last) return '{"err":"no rows"}';
  const conf = [...last.querySelectorAll('button')].find(b => b.textContent.trim() === '确认删除');
  if (!conf) return JSON.stringify({ err: 'confirm missing', btns: [...last.querySelectorAll('button')].map(b => b.textContent.trim()) });
  conf.click();
  return '{"confirmClicked":true}';
})()
