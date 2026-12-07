// a2-del-temp1 — 点最后一行的删除
(() => {
  const rows = [...document.querySelectorAll('.rule-row')];
  const last = rows[rows.length - 1];
  if (!last) return '{"err":"no rows"}';
  const del = [...last.querySelectorAll('button')].find(b => b.textContent.trim() === '删除');
  if (!del) return '{"err":"del missing"}';
  del.click();
  return JSON.stringify({ firstClick: true, rowsBefore: rows.length });
})()
