// b1-verify — 指纹与公钥表断言
(() => {
  const txt = document.body.innerText;
  const fpEl = document.querySelector('.pgp-fingerprint');
  const fpText = fpEl ? fpEl.textContent.trim() : '';
  const rows = [...document.querySelectorAll('.rule-row')].map(r => r.textContent.trim()).filter(t => t.includes('@'));
  return JSON.stringify({
    myFpShown: txt.includes('我的密钥指纹'),
    fpGrouped40: /^[0-9A-F]{4}( [0-9A-F]{4}){9}$/.test(fpText),
    fpText,
    keyRow: rows.filter(t => t.includes('demo@outlook.com')),
    toast: [...document.querySelectorAll('[class*=toast], [class*=Toast]')].map(t => t.textContent.trim()).slice(0, 3),
  });
})()
