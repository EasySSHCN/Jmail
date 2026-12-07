// a1c-toast-read — 读 toast 元素
(() => {
  const els = [...document.querySelectorAll('[class*=toast], [class*=Toast], [class*=snack], [class*=notice]')].map(e => ({ cls: String(e.className).slice(0, 40), text: e.textContent.trim().slice(0, 60) }));
  return JSON.stringify({ toasts: els });
})()
