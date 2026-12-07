// a1-retry — 点 outbox 行「重试」按钮
(() => {
  const btn = [...document.querySelectorAll('button')].find(b => b.textContent.includes('重试'));
  if (!btn) return '{"err":"retry btn missing"}';
  btn.click();
  return '{"retryClicked":true}';
})()
