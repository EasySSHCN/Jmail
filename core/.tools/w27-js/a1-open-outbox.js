// a1-open-outbox — 点「✉ 发件队列」并读 outbox 列表
(() => {
  const b = [...document.querySelectorAll('button')].find(x => x.textContent.includes('发件队列'));
  if (!b) return '{"err":"outbox btn missing"}';
  b.click();
  return JSON.stringify({ clicked: true, label: b.textContent.trim() });
})()
