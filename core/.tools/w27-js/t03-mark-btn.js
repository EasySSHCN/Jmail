// t03-mark-btn — 点工具栏标记按钮（参数化：标记未读/标记已读/星标）
(() => {
  const label = window.__W27_BTN || '标记未读';
  const b = [...document.querySelectorAll('button')].find(x => x.textContent.includes(label));
  if (!b) return '{"err":"btn missing: " + label}';
  b.click();
  return JSON.stringify({ clicked: label });
})()
