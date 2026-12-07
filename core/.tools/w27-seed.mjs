// w27-seed.mjs — 向 mock 注入测试邮件集（4 封）
const B = 'B27';
const htmlBody = [
  `--${B}`,
  'Content-Type: text/plain; charset=utf-8',
  '',
  'W27 tracker test plain part',
  `--${B}`,
  'Content-Type: text/html; charset=utf-8',
  '',
  '<html><body><p>W27 tracker test</p><img src="http://track.example/p1.gif" width="1" height="1"><img src="http://track.example/p2.gif" width="1" height="1"></body></html>',
  `--${B}--`,
  '',
].join('\r\n');

const msgs = [
  {
    uid: 1,
    subject: 'W27规则命中邮件',
    from: 'w27boss@corp.example',
    to: 'w27@mock.local',
    body: '这封邮件应被规则「发件人包含 w27boss → 标记已读」命中。',
  },
  { uid: 2, subject: 'W27普通邮件一', from: 'friend@corp.example', to: 'w27@mock.local', body: '普通测试邮件 1。' },
  { uid: 3, subject: 'W27普通邮件二', from: 'friend@corp.example', to: 'w27@mock.local', body: '普通测试邮件 2。' },
  {
    uid: 4,
    subject: 'W27追踪像素HTML邮件',
    from: 'tracker@corp.example',
    to: 'w27@mock.local',
    body: htmlBody,
  },
];

const r = await fetch('http://127.0.0.1:19260/messages', {
  method: 'POST',
  headers: { 'content-type': 'application/json' },
  body: JSON.stringify(msgs),
});
console.log('SEED:', await r.text());
