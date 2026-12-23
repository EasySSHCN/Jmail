// t03-select-first — 点第一行选中
(() => {
  const row = document.querySelector('.thread-row');
  if (!row) return '{"err":"no rows"}';
  const before = row.className;
  row.click();
  return JSON.stringify({ clicked: true, clsBefore: before.slice(0, 50) });
})()
