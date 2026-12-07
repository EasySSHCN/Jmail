// probe-settings — 打开设置并探查 Tab 与安全卡结构
(() => {
  // 点设置按钮
  const btn = [...document.querySelectorAll('button')].find(b => b.textContent.includes('设置'));
  btn.click();
  return 'clicked';
})()
