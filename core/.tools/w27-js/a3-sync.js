// a3-sync — 点「⟳ 全部同步」或收取按钮
(() => {
  const all = [...document.querySelectorAll('button')].find(x => x.textContent.includes('全部同步'));
  if (all) { all.click(); return '{"syncAll":true}'; }
  const recv = [...document.querySelectorAll('button')].find(x => x.textContent.includes('收取'));
  if (recv) { recv.click(); return '{"receive":true}'; }
  return '{"err":"no sync/receive btn"}';
})()
