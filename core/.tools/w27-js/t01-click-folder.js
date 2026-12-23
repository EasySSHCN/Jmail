// t01-click-folder — 点侧栏文件夹
(() => {
  const name = window.__W27_FOLDER;
  const el = [...document.querySelectorAll('*')].find(e => e.children.length === 0 && e.textContent.trim() === name && e.closest('[class*=sidebar]'));
  if (!el) return '{"err":"folder missing: " + name}';
  el.click();
  return JSON.stringify({ clicked: name });
})()
