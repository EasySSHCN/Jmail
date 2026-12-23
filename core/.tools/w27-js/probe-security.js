// probe-security — 切到安全 Tab 并枚举结构
(() => {
  const tabs = [...document.querySelectorAll('button')].filter(b => /安全/.test(b.textContent) && b.closest('[class*=settings], .modal, body'));
  const tab = tabs.find(b => b.textContent.trim() === '安全' || b.textContent.trim().match(/^安全/));
  if (tab) tab.click();
  return JSON.stringify({
    tabClicked: !!tab,
    tabLabels: [...document.querySelectorAll('[class*=settings] button, .modal button')].map(b => b.textContent.trim()).slice(0, 25),
  });
})()
