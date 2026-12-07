// w27f2b-regress.mjs — 修正版：回邮件视图 → seed → 收取 → 规则/已读断言
import http from 'node:http';
function httpGetJson(url) {
  return new Promise((res, rej) => {
    http.get(url, r => { let b = ''; r.on('data', d => b += d); r.on('end', () => { try { res(JSON.parse(b)); } catch (e) { rej(e); } }); }).on('error', rej);
  });
}
const sleep = ms => new Promise(r => setTimeout(r, ms));
const ts = await httpGetJson('http://127.0.0.1:9222/json');
const t = ts.filter(x => x.type === 'page' && x.title === 'Jmail')[0];
const ws = new WebSocket(t.webSocketDebuggerUrl, { maxPayload: 64 * 1024 * 1024 });
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
let id = 1;
const pending = new Map();
ws.onmessage = ev => { const m = JSON.parse(ev.data); if (m.id && pending.has(m.id)) { pending.get(m.id)(m); pending.delete(m.id); } };
const send = (method, params) => new Promise(res => { const i = id++; pending.set(i, res); ws.send(JSON.stringify({ id: i, method, params })); });
const evalJs = async expr => {
  const r = await send('Runtime.evaluate', { expression: expr, returnByValue: true, awaitPromise: true, userGesture: true });
  return r.result && r.result.result ? r.result.result.value : null;
};
const log = o => console.log(JSON.stringify(o));

// 0) 回邮件主视图 + 选 w27 账户 + 收件箱
await evalJs(`(() => { const b=[...document.querySelectorAll('button')].find(x=>x.textContent.includes('返回邮件')); if(b) b.click(); return 1; })()`);
await sleep(1500);
await evalJs(`(() => { const e=[...document.querySelectorAll('*')].find(x=>x.children.length===0&&x.textContent.trim()==='w27@mock.local'&&x.closest('[class*=sidebar]')); if(e) e.click(); return 1; })()`);
await sleep(1500);
await evalJs(`(() => { const els=[...document.querySelectorAll('*')].filter(x=>x.children.length===0&&x.textContent.trim()==='收件箱'&&x.closest('[class*=sidebar]')); const e=els[els.length-1]; if(e) e.click(); return 1; })()`);
await sleep(1500);
const baseRows = await evalJs(`document.querySelectorAll('.thread-row').length`);
log({ step: 'nav-done', baseRows });

// 1) seed 规则命中邮件
await fetch('http://127.0.0.1:19260/messages', {
  method: 'POST',
  headers: { 'content-type': 'application/json' },
  body: JSON.stringify([{ subject: 'W27F2规则回归邮件', from: 'w27boss@corp.example', to: 'w27@mock.local', body: '修复版规则链回归。' }]),
});
await sleep(500);
log({ step: 'seeded' });

// 2) 点收取
await evalJs(`(() => { const b=[...document.querySelectorAll('button')].find(x=>x.textContent.includes('收取（当前账户）')); if(b) b.click(); return 1; })()`);
await sleep(11000);
await evalJs(`(() => { const b=[...document.querySelectorAll('button')].find(x=>x.textContent.trim()==='关闭'); if(b) b.click(); return 1; })()`);
await sleep(1500);

// 3) 规则断言：W27F2 行应已读（无 unread）
const rows = await evalJs(`JSON.stringify([...document.querySelectorAll('.thread-row')].map(r => ({ t: r.textContent.trim().slice(0, 36), unread: r.className.includes('unread') })))`);
log({ step: 'rule-assert', rows: JSON.parse(rows) });

// 4) 标记已读回归：点任一未读行 → 打开后 unread 消失
await evalJs(`(() => { const r=[...document.querySelectorAll('.thread-row')].find(x=>x.className.includes('unread')); if(r) r.click(); return 1; })()`);
await sleep(2200);
const rows2 = await evalJs(`JSON.stringify([...document.querySelectorAll('.thread-row')].map(r => ({ t: r.textContent.trim().slice(0, 36), unread: r.className.includes('unread') })))`);
log({ step: 'read-on-open', rows: JSON.parse(rows2) });
ws.close();
