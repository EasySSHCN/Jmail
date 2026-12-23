// t01-filter — 清搜索 → 草稿箱 → 读计数 → 收件箱 → 读计数
(() => {
  const setVal = (el, v) => {
    const d = Object.getOwnPropertyDescriptor(el.__proto__, 'value');
    d.set.call(el, v);
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  };
  const search = document.querySelector('input[placeholder*=搜索]');
  if (search && search.value) setVal(search, '');
  return '{"searchCleared":true}';
})()
