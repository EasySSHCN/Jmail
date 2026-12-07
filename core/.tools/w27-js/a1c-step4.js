// a1c-step4 — 过去时刻确认断言（toast+窗未关）
(() => {
  const setVal = (el, v) => {
    const d = Object.getOwnPropertyDescriptor(el.__proto__, 'value');
    d.set.call(el, v);
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  };
  const modal = document.querySelector('.modal');
  if (!modal) return '{"err":"modal missing(已关?不应发生)"}';
  const dt = modal.querySelector('input[type=datetime-local]');
  if (!dt) return '{"err":"dt missing"}';
  const p = n => String(n).padStart(2, '0');
  const past = new Date(Date.now() - 60 * 60 * 1000);
  const v = `${past.getFullYear()}-${p(past.getMonth() + 1)}-${p(past.getDate())}T${p(past.getHours())}:${p(past.getMinutes())}`;
  setVal(dt, v);
  const confirmBtn = [...modal.querySelectorAll('button')].find(b => b.textContent.includes('定时发送'));
  confirmBtn.click();
  return JSON.stringify({ pastSet: v, confirmClicked: true });
})()
