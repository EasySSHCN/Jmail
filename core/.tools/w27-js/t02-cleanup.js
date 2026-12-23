// t02-cleanup — 释放拖拽监听+读列宽真值
(async () => {
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  window.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, clientX: 400, clientY: 400 }));
  await sleep(1500);
  const cfgRaw = localStorage.getItem('jmail.ui-config');
  let ui = null;
  try { ui = cfgRaw ? JSON.parse(cfgRaw) : null; } catch {}
  // 从 ui-config.json 文件读不到（壳侧）——用 store 现值：divider x 反推
  const divs = [...document.querySelectorAll('.col-divider')].map(d => Math.round(d.getBoundingClientRect().x));
  const grid = getComputedStyle(document.querySelector('[class*=thead], [class*=head]'));
  return JSON.stringify({
    uiConfigWidths: ui && ui.threadColWidths ? ui.threadColWidths : null,
    dividers: divs,
    gridCols: grid.gridTemplateColumns || null,
  });
})()
