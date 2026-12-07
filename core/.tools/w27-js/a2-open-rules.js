// a2-open-rules v2 — 幂等导航：已在设置页则直接切 Tab，否则先开设置
(() => {
  const inSettings = [...document.querySelectorAll('button')].some(b => b.textContent.includes('返回邮件'));
  const doTab = () => {
    const tab = [...document.querySelectorAll('button')].find(b => b.textContent.trim() === '过滤规则');
    if (tab) tab.click();
    return !!tab;
  };
  if (inSettings) {
    const ok = doTab();
    return JSON.stringify({ opened: true, tabClicked: ok });
  }
  const btn = [...document.querySelectorAll('button')].find(b => b.textContent.includes('设置'));
  if (!btn) return '{"err":"settings btn missing"}';
  btn.click();
  setTimeout(doTab, 700);
  return JSON.stringify({ opened: false, tabPending: true });
})()
