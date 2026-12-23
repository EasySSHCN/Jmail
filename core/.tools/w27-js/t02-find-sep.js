// t02-find-sep — 找列分隔线元素与矩形
(() => {
  const sels = ['[class*=resize]', '[class*=divider]', '[class*=sep]', '[class*=col-line]'];
  const found = [];
  for (const s of sels) {
    for (const e of document.querySelectorAll(s)) {
      const b = e.getBoundingClientRect();
      if (b.width > 0 && b.height > 0 && b.x > 250 && b.x < 660) found.push({ sel: s, cls: String(e.className).slice(0, 40), x: Math.round(b.x), y: Math.round(b.y), w: Math.round(b.width), h: Math.round(b.height) });
    }
  }
  // 列宽现值
  const heads = [...document.querySelectorAll('[class*=thread] [class*=head] *')].filter(e => /^(发件人|主题|时间|大小)/.test(e.textContent.trim())).map(e => ({ t: e.textContent.trim().slice(0, 8), w: Math.round(e.getBoundingClientRect().width), x: Math.round(e.getBoundingClientRect().x) }));
  const cfg = localStorage.getItem('jmail.ui-config');
  return JSON.stringify({ found: found.slice(0, 8), heads, widths: cfg ? JSON.parse(cfg).threadColWidths : null });
})()
