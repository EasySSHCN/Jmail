// t05-verify — 映射对话框完整断言 + 保存
(async () => {
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const dlg = document.querySelector('.dlg');
  if (!dlg) return '{"err":"dlg gone"}';
  const selects = [...dlg.querySelectorAll('select')];
  const rows = [...dlg.querySelectorAll('.rowline')].map(r => ({
    label: (r.querySelector('.label') || {}).textContent,
    value: (r.querySelector('select') || {}).value,
    selectedText: r.querySelector('select') ? r.querySelector('select').selectedOptions[0] && r.querySelector('select').selectedOptions[0].textContent.trim() : null,
  }));
  const saveBtn = [...dlg.querySelectorAll('button')].find(b => /保存/.test(b.textContent));
  if (saveBtn) { saveBtn.click(); await sleep(1200); }
  return JSON.stringify({ selectCount: selects.length, rows, saved: !!saveBtn, dlgAfter: !!document.querySelector('.dlg') });
})()
