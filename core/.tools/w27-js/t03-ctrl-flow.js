// t03-ctrl-flow — ctrl 多选行3 → 标记未读 → 回读（含 selectedN 探针）
(async () => {
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const rows = [...document.querySelectorAll('.thread-row')];
  const row = rows[2];
  row.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, ctrlKey: true }));
  await sleep(1000);
  const selBar = document.body.innerText.match(/已选(\d+)|selected(\d+)/);
  const multiBar = [...document.querySelectorAll('[class*=multiselect],[class*=selection],[class*=bulk]')].map(e => e.textContent.trim().slice(0, 40));
  const btn = [...document.querySelectorAll('button')].find(x => x.textContent.includes('标记未读'));
  if (btn) btn.click();
  await sleep(1500);
  return JSON.stringify({
    selBar,
    multiBar,
    row3Unread: rows[2].className.includes('unread'),
    after: [...document.querySelectorAll('.thread-row')].map(r => ({ t: r.textContent.trim().slice(0, 20), unread: r.className.includes('unread') })),
  });
})()
