// mock-selftest — 直连 mock 验证 IMAP 序列
import net from 'node:net';
const s = net.connect(1143, '127.0.0.1');
s.on('data', d => console.log('<<', JSON.stringify(d.toString())));
s.on('connect', () => {
  console.log('>> connected');
  setTimeout(() => s.write('a1 CAPABILITY\r\n'), 300);
  setTimeout(() => s.write('a2 LOGIN "w27@mock.local" "w27pass"\r\n'), 600);
  setTimeout(() => s.write('a3 LIST "" "*"\r\n'), 900);
  setTimeout(() => s.write('a4 SELECT INBOX\r\n'), 1200);
  setTimeout(() => { console.log('DONE'); s.end(); }, 1800);
});
