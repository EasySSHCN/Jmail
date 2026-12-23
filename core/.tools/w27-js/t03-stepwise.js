// t03-stepwise — 步进：选中→读selected→点按钮→回读
(async () => {
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const rows = [...document.querySelectorAll('.thread-row')];
  const row = rows[2];
  if (!row) return '{"err":"row3 missing"}';
  row.click();
  await sleep(1000);
  const selectedAfterClick = row.className.includes('selected');
  const toolbarBtns = [...document.querySelectorAll('button')].filter(b => /标记已读|标记未读/.test(b.textContent)).map(b => ({ t: b.textContent.trim(), disabled: b.disabled }));
  const btn = [...document.querySelectorAll('button')].find(x => x.textContent.includes('标记未读'));
  let btnDisabled = btn ? btn.disabled : null;
  if (btn && !btn.disabled) btn.click();
  await sleep(1500);
  return JSON.stringify({
    selectedAfterClick,
    toolbarBtns,
    btnDisabled,
    after: [...document.querySelectorAll('.thread-row')].map(r => ({ t: r.textContent.trim().slice(0, 20), unread: r.className.includes('unread') })),
  });
})()
