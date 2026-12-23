// a1-confirm — 设 datetime-local(+2min) 并点「定时发送」
(() => {
  const setVal = (el, v) => {
    const d = Object.getOwnPropertyDescriptor(el.__proto__, 'value');
    d.set.call(el, v);
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  };
  const modal = document.querySelector('.modal');
  if (!modal) return '{"err":"modal missing"}';
  const dt = modal.querySelector('input[type=datetime-local]');
  if (!dt) return '{"err":"datetime-local missing"}';
  const t = new Date(Date.now() + 2 * 60 * 1000);
  const p = n => String(n).padStart(2, '0');
  const v = `${t.getFullYear()}-${p(t.getMonth() + 1)}-${p(t.getDate())}T${p(t.getHours())}:${p(t.getMinutes())}`;
  setVal(dt, v);
  const readBack = dt.value;
  const confirmBtn = [...modal.querySelectorAll('button')].find(b => b.textContent.includes('定时发送'));
  if (!confirmBtn) return JSON.stringify({ err: 'confirm btn missing', dtValue: readBack, btns: [...modal.querySelectorAll('button')].map(b => b.textContent.trim()) });
  confirmBtn.click();
  return JSON.stringify({ dtSet: v, dtReadBack: readBack, confirmed: true });
})()
