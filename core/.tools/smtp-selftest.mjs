// smtp-selftest — 直连 mock SMTP 验证 AUTH PLAIN 序列
import net from 'node:net';
const s = net.connect(1025, '127.0.0.1');
s.on('data', d => console.log('<<', JSON.stringify(d.toString())));
s.on('connect', () => {
  console.log('>> connected');
  const b64 = Buffer.from('\x00w27@mock.local\x00w27pass').toString('base64');
  setTimeout(() => s.write('EHLO test\r\n'), 300);
  setTimeout(() => s.write('AUTH PLAIN ' + b64 + '\r\n'), 700);
  setTimeout(() => { console.log('DONE'); s.end(); }, 1200);
});
