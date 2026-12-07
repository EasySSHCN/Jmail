// a4-toggle — Hello 开关切换（进安全 Tab 后）
(() => {
  const sec = [...document.querySelectorAll('.card')].find(c => c.textContent.includes('Windows Hello'));
  if (!sec) return '{"err":"hello card missing"}';
  const availText = sec.textContent.includes('已检测到平台认证器');
  const btn = [...sec.querySelectorAll('button')].find(b => b.textContent.trim() === '关' || b.textContent.trim() === '开');
  if (!btn) return '{"err":"toggle btn missing"}';
  const before = btn.textContent.trim();
  btn.click();
  return JSON.stringify({ availDetected: availText, before });
})()
