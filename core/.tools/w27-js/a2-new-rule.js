// a2-new-rule v2 — 点新建规则并填表（含等待）
(() => {
  const setVal = (el, v) => {
    const d = Object.getOwnPropertyDescriptor(el.__proto__, 'value');
    d.set.call(el, v);
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  };
  const setSel = (el, v) => {
    setVal(el, v);
    el.dispatchEvent(new Event('change', { bubbles: true }));
  };
  const form = document.querySelector('.rule-form');
  if (!form) return '{"err":"form not open"}';
  const conds = [...form.querySelectorAll('.rule-cond')];
  const nameInput = conds[0] && conds[0].querySelector('input');
  if (!nameInput) return '{"err":"name input missing"}';
  setVal(nameInput, 'W27自动化规则');
  const condSel = conds[1] && conds[1].querySelector('select');
  const condInput = conds[1] && conds[1].querySelector('input');
  if (!condSel || !condInput) return '{"err":"cond missing"}';
  setSel(condSel, 'from');
  setVal(condInput, 'w27boss');
  const actSel = conds[conds.length - 1].querySelector('select');
  if (!actSel) return '{"err":"action select missing"}';
  setSel(actSel, 'mark_read');
  const save = [...form.querySelectorAll('button')].find(b => b.textContent.trim() === '保存');
  if (!save) return '{"err":"save btn missing"}';
  save.click();
  return JSON.stringify({ saved: true, name: 'W27自动化规则', cond: 'from contains w27boss', action: 'mark_read' });
})()
