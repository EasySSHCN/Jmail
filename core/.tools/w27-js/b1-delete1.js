// b1-delete — 两击删除 test-contact 行
(() => {
  const findRow = () => [...document.querySelectorAll('.rule-row')].find(r => r.textContent.includes('test-contact@example.com'));
  const row = findRow();
  if (!row) return '{"err":"row not found"}';
  const del = [...row.querySelectorAll('button')].find(b => b.textContent.trim() === '删除');
  if (!del) return '{"err":"del btn missing"}';
  del.click();
  return '{"firstClick":true}';
})()
