(() => {
  const setVal = (el, v) => {
    const d = Object.getOwnPropertyDescriptor(el.__proto__, 'value');
    d.set.call(el, v);
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  };
  const conds = [...document.querySelectorAll('.rule-cond')];
  const impEmailC = conds.filter(c => (c.querySelector('.label')||{}).textContent === '邮箱')[1];
  if (!impEmailC) return '{"err":"import email cond missing"}';
  setVal(impEmailC.querySelector('input'), 'test-contact@example.com');
  const ta = document.querySelector('textarea');
  if (!ta) return '{"err":"textarea missing"}';
  setVal(ta, "-----BEGIN PGP PUBLIC KEY BLOCK-----\n\nxiYEaxTpbxswnM/XfRErqMgrLscf2ZlcZVgTlN5LXoRkn6FldgU8/c0VWUcgPGRl\nbW9Ab3V0bG9vay5jb20+wn8EEBsIACsCGQEFAmsU6W8CGwMBCwEVARYBJxYhBIA3\ndpJSERwrHAerxr3BKYrfoRrhAAoJEL3BKYrfoRrht+zrD3gtD1X2jkOitXICjlQa\ndauE4qVAG7gY/gsYLbtBn8ctF2YvyxlCr1KqD7r52mLsrEBxpkdDIWs8Rjay1roH\nziYEaxTpbxmzwrJVrHP5d9pPH58EfacT4X4lFQaonHAySCstdo9+EcJ0BBgbCAAg\nBQJrFOlvAhsMFiEEgDd2klIRHCscB6vGvcEpit+hGuEACgkQvcEpit+hGuGj1nYH\n+exXW2nDqxIN6ZVEvu0odE+eIUBY1m7HyIxb4ZQKpIR63a50G+5hnIxVbHGcrPiP\njMxDZHI31q8zSUXDcAc=\n=3agg\n-----END PGP PUBLIC KEY BLOCK-----\n");
  const btn = [...document.querySelectorAll('button')].find(b => b.textContent.trim() === '导入公钥');
  if (!btn) return '{"err":"import btn missing"}';
  btn.click();
  return JSON.stringify({ importClicked: true, armorLen: ta.value.length });
})()
