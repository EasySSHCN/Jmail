// w27f1-flow.mjs — W27-1 修复验证：定时入队(+90s)→等过期→点收取→断言自动投递（零手动重试）
// 单 CDP 连接全程驱动 + mock SMTP 断言
import http from 'node:http';

function httpGetJson(url) {
  return new Promise((res, rej) => {
    http.get(url, r => { let b = ''; r.on('data', d => b += d); r.on('end', () => { try { res(JSON.parse(b)); } catch (e) { rej(e); } }); }).on('error', rej);
  });
}
const sleep = ms => new Promise(r => setTimeout(r, ms));

const ts = await httpGetJson('http://127.0.0.1:9222/json');
const t = ts.filter(x => x.type === 'page' && x.title === 'Jmail')[0];
if (!t) { console.log(JSON.stringify({ err: 'main window not found' })); process.exit(2); }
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
  if (r.result && r.result.exceptionDetails) return { __err: r.result.exceptionDetails.map ? JSON.stringify(r.result.exceptionDetails[0]) : 'exc' };
  return r.result && r.result.result ? r.result.result.value : null;
};
const log = o => console.log(JSON.stringify(o));

// 0) 回邮件主视图（若在设置/outbox）
await evalJs(`(() => { const b=[...document.querySelectorAll('button')].find(x=>x.textContent.includes('返回邮件')); if(b) b.click(); return 1; })()`);
await sleep(1000);

// 1) 打开撰写窗
await evalJs(`(() => { const b=[...document.querySelectorAll('button')].find(x=>x.textContent.includes('写邮件')); if(b) b.click(); return 1; })()`);
await sleep(1500);
let probe = await evalJs(`document.querySelector('.modal') ? 'open' : 'closed'`);
if (probe !== 'open') { log({ err: 'compose modal not open', probe }); process.exit(1); }

// 2) 填表 + 点 ⏰ 定时
await evalJs(`(() => {
  const setVal = (el, v) => { const d = Object.getOwnPropertyDescriptor(el.__proto__, 'value'); d.set.call(el, v); el.dispatchEvent(new Event('input', { bubbles: true })); el.dispatchEvent(new Event('change', { bubbles: true })); };
  const modal = document.querySelector('.modal');
  const inputs = [...modal.querySelectorAll('input')];
  setVal(inputs[0], 'auto@mock.local');
  setVal(inputs[1], 'W27F1自动投递验证');
  const body = modal.querySelector('textarea'); if (body) setVal(body, 'scheduled_at 到点自动投递（sync 收尾触发链）验证邮件。');
  const schedBtn = [...modal.querySelectorAll('button')].find(b => b.textContent.includes('⏰ 定时'));
  schedBtn.click();
  return 1;
})()`);
await sleep(800);

// 3) datetime-local 设 +90s → 定时发送
const setResult = await evalJs(`(() => {
  const setVal = (el, v) => { const d = Object.getOwnPropertyDescriptor(el.__proto__, 'value'); d.set.call(el, v); el.dispatchEvent(new Event('input', { bubbles: true })); el.dispatchEvent(new Event('change', { bubbles: true })); };
  const modal = document.querySelector('.modal');
  const dt = modal.querySelector('input[type=datetime-local]');
  if (!dt) return 'no-dt';
  const t = new Date(Date.now() + 90 * 1000);
  const p = n => String(n).padStart(2, '0');
  const v = t.getFullYear() + '-' + p(t.getMonth()+1) + '-' + p(t.getDate()) + 'T' + p(t.getHours()) + ':' + p(t.getMinutes());
  setVal(dt, v);
  const btn = [...modal.querySelectorAll('button')].find(b => b.textContent.includes('定时发送'));
  btn.click();
  return v;
})()`);
log({ step: 'scheduled', dt: setResult });
await sleep(2000);

// 4) 队列计数基线
const obLabel = await evalJs(`(() => { const b=[...document.querySelectorAll('button')].find(x=>x.textContent.includes('发件队列')); return b ? b.textContent.trim() : 'no-btn'; })()`);
log({ step: 'queued', outboxLabel: obLabel });

// 5) 等到点（90s + 5s 余量）
log({ step: 'waiting-due', ms: 98000 });
await sleep(98000);

// 6) 点收取（当前账户）——sync 收尾应自动投递
await evalJs(`(() => { const b=[...document.querySelectorAll('button')].find(x=>x.textContent.includes('收取（当前账户）')); if(b) b.click(); return 1; })()`);
log({ step: 'receive-clicked' });
await sleep(12000);

// 7) 断言：outbox 状态已发送（无手动重试）+ SMTP DATA
const state = await httpGetJson('http://127.0.0.1:19260/state');
const outboxText = await evalJs(`document.body.innerText.replace(/\\n/g,' | ').slice(0, 500)`);
log({
  step: 'assert',
  smtpCount: state.smtp.length,
  smtpItems: state.smtp.map(s => ({ from: s.from, rcpts: s.rcpts, subjectHead: s.data.slice(0, 120) })),
  outboxText,
});
ws.close();
