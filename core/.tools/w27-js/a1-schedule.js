// a1-schedule v2 — 按 inputs 序号定位
(() => {
  const setVal = (el, v) => {
    const d = Object.getOwnPropertyDescriptor(el.__proto__, 'value');
    d.set.call(el, v);
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  };
  const modal = document.querySelector('.modal');
  if (!modal) return '{"err":"compose modal missing"}';
  const inputs = [...modal.querySelectorAll('input')];
  const toInput = inputs[0];
  const subjInput = inputs[1];
  setVal(toInput, 'pin@mock.local');
  setVal(subjInput, 'W27定时发送测试');
  const body = modal.querySelector('textarea');
  if (body) setVal(body, '这封邮件应在 2 分钟后定时投递。');
  const schedBtn = [...modal.querySelectorAll('button')].find(b => b.textContent.includes('⏰ 定时'));
  if (!schedBtn) return '{"err":"schedule btn missing"}';
  schedBtn.click();
  return '{"filled":true,"schedClicked":true}';
})()
