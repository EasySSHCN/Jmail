// w27f2-regress.mjs — 修复版回归三项：规则执行引擎 + 标记已读（打开置已读）+ SMTP 汇总
import http from 'node:http';

function httpGetJson(url) {
  return new Promise((res, rej) => {
    http.get(url, r => { let b = ''; r.on('data', d => b += d); r.on('end', () => { try { res(JSON.parse(b)); } catch (e) { rej(e); } }); }).on('error', rej);
  });
}
const sleep = ms => new Promise(r => setTimeout(r, ms));

const ts = await httpGetJson('http://127.0.0.1:9222/json');
const t = ts.filter(x => x.type === 'page' && x.title === 'Jmail')[0];
if (!t) { console.log(JSON.stringify({ err: 'no main window' })); process.exit(2); }
const ws = new WebSocket(t.webSocketDebuggerUrl, { maxPayload: 64 * 1024 * 1024 });
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
let id = 1;
const pending = new Map();
ws.onmessage = ev => {
  const m = JSON.parse(ev.data);
  if (m.id && pending.has(m.id)) { pending.get(m.id)(m); pending.delete(m.id); }
};
const send = (method, params) => new Promise(res => { const i = id++; pending.set(i, res); ws.send(JSON.stringify({ id: i, method, params })); });
const evalJs = async expr => {
  const r = await send('Runtime.evaluate', { expression: expr, returnByValue: true, awaitPromise: true, userGesture: true });
  return r.result && r.result.result ? r.result.result.value : null;
};
const log = o => console.log(JSON.stringify(o));

// 1) seed 规则命中邮件（w27boss@corp.example → 规则标记已读）
await fetch('http://127.0.0.1:19260/messages', {
  method: 'POST',
  headers: { 'content-type': 'application/json' },
  body: JSON.stringify([{ subject: 'W27F2规则回归邮件', from: 'w27boss@corp.example', to: 'w27@mock.local', body: '修复版规则链回归。' }]),
});
log({ step: 'seeded' });

// 2) 点收取
await evalJs(`(() => { const b=[...document.querySelectorAll('button')].find(x=>x.textContent.includes('收取（当前账户）')); if(b) b.click(); return 1; })()`);
await sleep(10000);
// 关进度窗
await evalJs(`(() => { const b=[...document.querySelectorAll('button')].find(x=>x.textContent.trim()==='关闭'); if(b) b.click(); return 1; })()`);
await sleep(1200);

// 3) 断言：新邮件行已读态（规则 mark_read）
const rows = await evalJs(`JSON.stringify([...document.querySelectorAll('.thread-row')].map(r => ({ t: r.textContent.trim().slice(0, 40), unread: r.className.includes('unread') })))`);
log({ step: 'rule-assert', rows: JSON.parse(rows) });

// 4) 标记已读回归：点普通邮件二（若未读）→ 打开 → unread 消失
await evalJs(`(() => { const r=[...document.querySelectorAll('.thread-row')].find(x=>x.className.includes('unread')); if(r) r.click(); return 1; })()`);
await sleep(2000);
const rows2 = await evalJs(`JSON.stringify([...document.querySelectorAll('.thread-row')].map(r => ({ t: r.textContent.trim().slice(0, 30), unread: r.className.includes('unread') })))`);
log({ step: 'read-on-open', rows: JSON.parse(rows2) });

// 5) SMTP 汇总
const state = await httpGetJson('http://127.0.0.1:19260/state');
log({ step: 'smtp-summary', smtpCount: state.smtp.length, lastCmds: state.commands.slice(-6) });
ws.close();
