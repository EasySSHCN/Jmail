// t09-open — 点 ⌘ Ctrl+K 按钮开命令面板
(() => {
  const b = [...document.querySelectorAll('button')].find(x => x.textContent.includes('Ctrl+K'));
  if (!b) return '{"err":"palette btn missing"}';
  b.click();
  return '{"paletteOpened":true}';
})()
