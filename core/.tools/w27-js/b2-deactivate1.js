// b2-deactivate1 — 点旧设备行（无当前设备徽章的行）的下线按钮
(() => {
  const rows = [...document.querySelectorAll('.rule-row')].filter(r => /Jmail Win/.test(r.textContent));
  const old = rows.find(r => !r.textContent.includes('当前设备'));
  if (!old) return '{"err":"old row missing"}';
  const btn = [...old.querySelectorAll('button')].find(b => b.textContent.trim() === '下线');
  if (!btn) return '{"err":"deactivate btn missing"}';
  btn.click();
  return '{"firstClick":true}';
})()
