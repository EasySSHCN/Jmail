// t05-open — 设置→账号 Tab→找映射按钮
(async () => {
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const settings = [...document.querySelectorAll('button')].find(b => b.textContent.includes('设置'));
  settings.click();
  await sleep(800);
  const tab = [...document.querySelectorAll('button')].find(b => b.textContent.trim() === '账号');
  if (tab) tab.click();
  await sleep(800);
  const mapBtn = [...document.querySelectorAll('button')].find(b => /映射/.test(b.textContent));
  if (!mapBtn) return JSON.stringify({ err: 'map btn missing', btns: [...document.querySelectorAll('button')].map(b => b.textContent.trim()).filter(t => t.length < 20).slice(0, 30) });
  mapBtn.click();
  await sleep(900);
  const dlg = document.querySelector('.modal');
  return JSON.stringify({ mapBtnText: mapBtn.textContent.trim(), dlgOpen: !!dlg, dlgText: dlg ? dlg.textContent.trim().slice(0, 400) : null });
})()
