// t03-readstate v2 — 行未读标识多维判据
(() => {
  const row = document.querySelector('.thread-row');
  if (!row) return '{"err":"no rows"}';
  const dot = row.querySelector('[class*=unread], [class*=dot], [class*=badge]');
  const bold = getComputedStyle(row.querySelector('b') || row).fontWeight;
  return JSON.stringify({
    rowCls: row.className.slice(0, 60),
    unreadEls: [...row.querySelectorAll('[class*=unread],[class*=dot],[class*=badge]')].map(e => String(e.className).slice(0, 40)),
    dotExists: !!dot,
    subjectWeight: bold,
    text: row.textContent.trim().slice(0, 40),
  });
})()
