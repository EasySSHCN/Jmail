// wizard-preset — 点「自定义」预设
(() => {
  const wizard = document.querySelector('.modal.wizard');
  if (!wizard) return '{"err":"wizard not open"}';
  const custom = [...wizard.querySelectorAll('button')].find(b => b.textContent.trim() === '自定义');
  if (!custom) return JSON.stringify({ err: 'custom preset missing', presets: [...wizard.querySelectorAll('button')].map(b => b.textContent.trim()).slice(0, 10) });
  custom.click();
  return '{"customSelected":true}';
})()
