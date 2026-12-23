// t09-x-close — 点面板 ✕（aria-label=取消）
(() => {
  const b = [...document.querySelectorAll('button')].find(x => x.getAttribute('aria-label') === '取消' && (x.closest('[class*=palette]') || x.closest('[class*=command]')));
  if (!b) return '{"err":"x btn missing"}';
  b.click();
  return '{"xClicked":true}';
})()
