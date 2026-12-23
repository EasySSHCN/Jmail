// t08-switch-demo — 侧栏点 Demo 账户 + 展开收件箱 + 搜 0630
(() => {
  const setVal = (el, v) => {
    const d = Object.getOwnPropertyDescriptor(el.__proto__, 'value');
    d.set.call(el, v);
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  };
  const demo = [...document.querySelectorAll('*')].find(e => e.children.length === 0 && e.textContent.trim() === 'Demo' && e.closest('[class*=sidebar]'));
  if (!demo) return '{"err":"demo acct missing"}';
  demo.click();
  setTimeout(() => {
    const search = document.querySelector('input[placeholder*=搜索]');
    if (search) setVal(search, '0630');
  }, 900);
  return '{"pending":true}';
})()
