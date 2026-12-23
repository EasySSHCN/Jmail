// b2-deactivate2 — 点旧设备行的「确认删除」
(() => {
  const rows = [...document.querySelectorAll('.rule-row')].filter(r => /Jmail Win/.test(r.textContent));
  const old = rows.find(r => !r.textContent.includes('当前设备'));
  if (!old) return '{"err":"old row missing"}';
  const conf = [...old.querySelectorAll('button')].find(b => b.textContent.trim() === '确认删除');
  if (!conf) return JSON.stringify({ err: 'confirm missing', btns: [...old.querySelectorAll('button')].map(b => b.textContent.trim()) });
  conf.click();
  return '{"confirmClicked":true}';
})()
