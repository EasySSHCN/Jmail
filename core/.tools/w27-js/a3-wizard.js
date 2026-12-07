// a3-wizard — 添加 mock 账户（w27@mock.local → 127.0.0.1:1143/1025 明文）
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
  const wizard = document.querySelector('.modal.wizard');
  if (!wizard) return '{"err":"wizard not open"}';
  const fields = [...wizard.querySelectorAll('.field')];
  const byLabel = t => fields.find(f => (f.querySelector('label') || {}).textContent && f.querySelector('label').textContent.includes(t));
  const emailF = byLabel('邮箱');
  const secretF = byLabel('密码');
  const imapF = byLabel('IMAP');
  const smtpF = byLabel('SMTP');
  const secF = byLabel('加密');
  if (!emailF || !secretF || !imapF || !smtpF || !secF) {
    return JSON.stringify({ err: 'fields missing', labels: fields.map(f => (f.querySelector('label') || {}).textContent) });
  }
  setVal(emailF.querySelector('input'), 'w27@mock.local');
  setVal(secretF.querySelector('input'), 'w27pass');
  setVal(imapF.querySelector('input'), '127.0.0.1');
  setVal(smtpF.querySelector('input'), '127.0.0.1');
  setSel(secF.querySelector('select'), 'none');
  // 两个 Port 字段：label 是 'Port'
  const portFs = fields.filter(f => ((f.querySelector('label') || {}).textContent) === 'Port');
  if (portFs.length >= 2) {
    setVal(portFs[0].querySelector('input'), '1143');
    setVal(portFs[1].querySelector('input'), '1025');
  }
  const add = wizard.querySelector('.m-foot button.primary');
  if (!add) return '{"err":"add btn missing"}';
  add.click();
  return JSON.stringify({ submitted: true, email: 'w27@mock.local', imap: '127.0.0.1:1143', smtp: '127.0.0.1:1025', security: 'none' });
})()
