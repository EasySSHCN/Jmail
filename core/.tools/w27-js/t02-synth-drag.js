// t02-synth-drag — 合成事件拖拽第一条 divider +40px
(async () => {
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const d = [...document.querySelectorAll('.col-divider')][0];
  if (!d) return '{"err":"no divider"}';
  const r = d.getBoundingClientRect();
  const x0 = Math.round(r.x + r.width / 2);
  const y0 = Math.round(r.y + r.height / 2);
  d.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true, clientX: x0, clientY: y0, button: 0 }));
  await sleep(120);
  for (const x of [x0 + 10, x0 + 20, x0 + 30, x0 + 40]) {
    window.dispatchEvent(new MouseEvent('mousemove', { bubbles: true, clientX: x, clientY: y0 }));
    await sleep(60);
  }
  window.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, clientX: x0 + 40, clientY: y0 }));
  await sleep(1500);
  const heads = [...document.querySelectorAll('[class*=thread] [class*=head] *')].filter(e => /^(发件人|主题|时间|大小)/.test(e.textContent.trim())).map(e => ({ t: e.textContent.trim().slice(0, 6), w: Math.round(e.getBoundingClientRect().width) }));
  return JSON.stringify({ x0, y0, heads });
})()
