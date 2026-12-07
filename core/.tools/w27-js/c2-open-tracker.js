// c2-open-tracker — 打开追踪像素邮件并读阅读窗
(() => {
  const row = [...document.querySelectorAll('.thread-row')].find(r => r.textContent.includes('tracker@corp.example'));
  if (!row) return '{"err":"tracker row missing"}';
  row.click();
  return JSON.stringify({ clicked: true });
})()
