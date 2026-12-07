// a2-toggle-temp — 开关关断 + 新建临时规则（用于删除验证）
(() => {
  const setVal = (el, v) => {
    const d = Object.getOwnPropertyDescriptor(el.__proto__, 'value');
    d.set.call(el, v);
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  };
  const row = document.querySelector('.rule-row');
  if (!row) return '{"err":"row missing"}';
  const cb = row.querySelector('input[type=checkbox]');
  cb.click(); // 关断开关
  const toggledOff = !cb.checked;
  return JSON.stringify({ toggledOff });
})()
