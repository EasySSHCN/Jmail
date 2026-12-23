// t08-search — 切 Demo 账户 → 搜索框输 0630
(() => {
  const setVal = (el, v) => {
    const d = Object.getOwnPropertyDescriptor(el.__proto__, 'value');
    d.set.call(el, v);
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  };
  const demoTab = [...document.querySelectorAll('button')].find(b => b.textContent.includes('⇄ Demo'));
  if (demoTab) demoTab.click();
  setTimeout(() => {
    const search = document.querySelector('input[placeholder*=搜索]');
    if (search) {
      setVal(search, '0630');
      search.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    }
  }, 800);
  return '{"pending":true}';
})()
