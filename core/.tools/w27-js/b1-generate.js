// b1-generate v2 — .rule-cond 结构定位
(() => {
  const setVal = (el, v) => {
    const d = Object.getOwnPropertyDescriptor(el.__proto__, 'value');
    d.set.call(el, v);
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  };
  const conds = [...document.querySelectorAll('.rule-cond')];
  const labels = conds.map(c => (c.querySelector('.label') || {}).textContent);
  // 邮箱已预填（acc.email）；填姓名与口令（同名 label 取生成区第一个）
  const findIn = t => conds.filter(c => (c.querySelector('.label') || {}).textContent === t);
  const nameC = findIn('姓名')[0];
  const passC = findIn('保护口令')[0];
  const emailC = findIn('邮箱')[0];
  const emailInput = emailC && emailC.querySelector('input');
  const gen = [...document.querySelectorAll('button')].find(b => b.textContent.includes('生成并备份私钥'));
  if (!nameC || !passC || !gen) return JSON.stringify({ err: 'missing', labels });
  setVal(nameC.querySelector('input'), 'YG');
  setVal(passC.querySelector('input'), 'w27-pgp-passphrase-1');
  const before = emailInput ? emailInput.value : '';
  gen.click();
  return JSON.stringify({ ok: true, prefillEmail: before, clicked: true });
})()
