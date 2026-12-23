// a1-outbox-row — 读 outbox 行完整状态
(() => {
  const txt = document.body.innerText;
  const ob = [...document.querySelectorAll('button')].find(b => b.textContent.includes('发件队列'));
  if (ob && !/发件管|待发/.test(txt.slice(0, 300))) { ob.click(); return '{"navigating":true}'; }
  return JSON.stringify({ head: txt.replace(/\n/g, ' | ').slice(0, 450) });
})()
