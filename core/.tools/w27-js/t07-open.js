// t07-open — 点开「W27普通邮件一」
(() => {
  const row = [...document.querySelectorAll('.thread-row')].find(r => r.textContent.includes('W27普通邮件一'));
  if (!row) return '{"err":"row missing"}';
  row.click();
  return '{"opened":true}';
})()
