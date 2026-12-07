// a1c-step3 — 填表+定时按钮（窗口已开）
(() => {
  const setVal = (el, v) => {
    const d = Object.getOwnPropertyDescriptor(el.__proto__, 'value');
    d.set.call(el, v);
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  };
  const modal = document.querySelector('.modal');
  if (!modal) return '{"err":"modal missing"}';
  const inputs = [...modal.querySelectorAll('input')];
  setVal(inputs[0], 'expired@mock.local');
  setVal(inputs[1], 'W27过期拦截测试');
  const schedBtn = [...modal.querySelectorAll('button')].find(b => b.textContent.includes('⏰ 定时'));
  if (!schedBtn) return '{"err":"sched btn missing"}';
  schedBtn.click();
  return '{"schedRowOpen":true}';
})()
