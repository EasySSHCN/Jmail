// t09-verify — 命令面板开/关断言
(() => {
  const pal = document.querySelector('[class*=palette], [class*=command]');
  const open = !!pal && pal.offsetParent !== null;
  const txt = pal ? pal.textContent.slice(0, 80) : '';
  return JSON.stringify({ paletteOpen: open, sample: txt, cancelBtn: !!([...document.querySelectorAll('button')].find(b => b.getAttribute('aria-label') === '取消' && b.closest('[class*=palette],[class*=command]'))) });
})()
