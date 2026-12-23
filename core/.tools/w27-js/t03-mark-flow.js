// t03-mark-flow — 选中第3行（普通一）→ 标记未读 → 回读
(() => {
  const rows = [...document.querySelectorAll('.thread-row')];
  const row = rows[2];
  if (!row) return '{"err":"row3 missing"}';
  row.click();
  setTimeout(() => {
    const b = [...document.querySelectorAll('button')].find(x => x.textContent.includes('标记未读'));
    if (b) b.click();
  }, 700);
  return '{"flowStarted":true}';
})()
