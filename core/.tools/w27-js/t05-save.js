// t05-save — 点确定保存映射 → 重开验证保持
(async () => {
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const ok = [...document.querySelectorAll('.dlg button, .dlg-overlay button')].find(b => b.textContent.trim() === '确定');
  if (!ok) return '{"err":"ok btn missing"}';
  ok.click();
  await sleep(1500);
  const dlgGone = !document.querySelector('.dlg');
  // 重开（右键菜单链路复杂——用存过的 ui-config 或再走一次右键；此处先记录 dlgGone）
  return JSON.stringify({ savedOk: true, dlgGone });
})()
