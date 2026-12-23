// t05-click-map — 菜单在场时点映射并断言对话框
(async () => {
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  let item = [...document.querySelectorAll('[role=menuitem]')].find(m => m.textContent.includes('文件夹映射'));
  if (!item) {
    // 菜单已关——重新右键不可行（DOM 造不出 trusted），报状态
    const anyMenu = [...document.querySelectorAll('[role=menuitem]')].map(m => m.textContent.trim());
    return JSON.stringify({ err: 'menu closed', anyMenu });
  }
  item.click();
  await sleep(1200);
  const dlg = document.querySelector('.modal');
  return JSON.stringify({
    dlgOpen: !!dlg,
    dlgText: dlg ? dlg.textContent.trim().slice(0, 600) : null,
    selects: dlg ? dlg.querySelectorAll('select').length : 0,
  });
})()
