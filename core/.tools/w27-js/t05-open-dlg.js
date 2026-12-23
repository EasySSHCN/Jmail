// t05-open-dlg — 点右键菜单「文件夹映射」并断言对话框
(async () => {
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const item = [...document.querySelectorAll('[role=menuitem]')].find(m => m.textContent.includes('文件夹映射'));
  if (!item) return '{"err":"map item missing"}';
  item.click();
  await sleep(1000);
  const dlg = document.querySelector('.modal');
  return JSON.stringify({
    dlgOpen: !!dlg,
    dlgTitle: dlg ? (dlg.querySelector('.m-head span, h3, h4') || {}).textContent : null,
    dlgText: dlg ? dlg.textContent.trim().slice(0, 500) : null,
    selects: dlg ? dlg.querySelectorAll('select').length : 0,
  });
})()
