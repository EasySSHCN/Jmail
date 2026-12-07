// w27f1-final.mjs — W27-1 最终验证：From=w27 账户 → 定时(+90s) → 到点 → 收取 → 自动投递断言
import http from 'node:http';
function httpGetJson(url) {
  return new Promise((res, rej) => {
    http.get(url, r => { let b = ''; r.on('data', d => b += d); r.on('end', () => { try { res(JSON.parse(b)); } catch (e) { rej(e); } }); }).on('error', rej);
  });
}
const sleep = ms => new Promise(r => setTimeout(r, ms));

const state0 = await httpGetJson('http://127.0.0.1:19260/state');
const smtpBefore = state0.smtp.length;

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

// 0) 清残留 err dialog + 回主视图
await evalJs(`(() => { const b=[...document.querySelectorAll('button')].find(x=>x.textContent.trim()==='关闭' && x.closest('[class*=err],[class*=dialog],[class*=overlay]')); if(b) b.click(); const m=document.querySelector('.modal'); if(m){ const x=[...m.querySelectorAll('button')].find(bb=>bb.textContent.trim()==='✕'); if(x) x.click(); } return 1; })()`);
await sleep(1000);

// 1) 开撰写 + From 切 w27 + 填表
await evalJs(`(() => { const b=[...document.querySelectorAll('button')].find(x=>x.textContent.includes('写邮件')); if(b) b.click(); return 1; })()`);
await sleep(1800);
const fromSel = await evalJs(`(() => {
  const modal = document.querySelector('.modal');
  const sel = [...modal.querySelectorAll('select')].find(s => [...s.options].some(o => o.textContent.includes('w27@mock.local')));
  if (!sel) return 'no-from-select';
  const opt = [...sel.options].find(o => o.textContent.includes('w27@mock.local'));
  const d = Object.getOwnPropertyDescriptor(sel.__proto__, 'value');
  d.set.call(sel, opt.value);
  sel.dispatchEvent(new Event('change', { bubbles: true }));
  return 'switched:' + opt.textContent.trim();
})()`);
await sleep(600);
log({ step: 'from-switch', fromSel });

// 2) 填表
await evalJs(`(() => {
  const setVal = (el, v) => { const d = Object.getOwnPropertyDescriptor(el.__proto__, 'value'); d.set.call(el, v); el.dispatchEvent(new Event('input', { bubbles: true })); el.dispatchEvent(new Event('change', { bubbles: true })); };
  const modal = document.querySelector('.modal');
  const inputs = [...modal.querySelectorAll('input')];
  setVal(inputs[0], 'auto@mock.local');
  setVal(inputs[1], 'W27F1到点自动投递');
  const body = modal.querySelector('textarea');
  if (body) setVal(body, 'W27-1 修复验证：scheduled_at 到点后 sync 收尾自动投递。');
  return 1;
})()`);
await sleep(600);

// 3) ⏰ 定时 → datetime +90s → 定时发送（每步间隔防 React 批处理空窗）
await evalJs(`(() => { const b=[...document.querySelector('.modal').querySelectorAll('button')].find(b => b.textContent.includes('⏰ 定时')); b.click(); return 1; })()`);
await sleep(900);
const dtSet = await evalJs(`(() => {
  const setVal = (el, v) => { const d = Object.getOwnPropertyDescriptor(el.__proto__, 'value'); d.set.call(el, v); el.dispatchEvent(new Event('input', { bubbles: true })); el.dispatchEvent(new Event('change', { bubbles: true })); };
  const modal = document.querySelector('.modal');
  const dt = modal.querySelector('input[type=datetime-local]');
  const t2 = new Date(Date.now() + 90 * 1000);
  const p = n => String(n).padStart(2, '0');
  const v = t2.getFullYear() + '-' + p(t2.getMonth()+1) + '-' + p(t2.getDate()) + 'T' + p(t2.getHours()) + ':' + p(t2.getMinutes());
  setVal(dt, v);
  return v;
})()`);
await sleep(700);
await evalJs(`(() => { const b=[...document.querySelector('.modal').querySelectorAll('button')].find(b => b.textContent.includes('定时发送')); b.click(); return 1; })()`);
await sleep(2500);
log({ step: 'scheduled', dt: dtSet });

// 4) 入队断言
const ob = await evalJs(`(() => { const b=[...document.querySelectorAll('button')].find(x=>x.textContent.includes('发件队列')); return b ? b.textContent.trim() : 'no-btn'; })()`);
log({ step: 'queued', outboxLabel: ob });
if (ob === 'no-btn') { log({ verdict: 'QUEUE_FAILED' }); ws.close(); process.exit(1); }

// 5) 等到点（90s+8s 余量）
log({ step: 'waiting-due', ms: 98000 });
await sleep(98000);

// 6) 点收取（sync 收尾自动投递——零手动重试）
await evalJs(`(() => { const b=[...document.querySelectorAll('button')].find(x=>x.textContent.includes('收取（当前账户）')); if(b) b.click(); return 1; })()`);
log({ step: 'receive-clicked' });
await sleep(14000);
// 关进度框（若在）
await evalJs(`(() => { const b=[...document.querySelectorAll('button')].find(x=>x.textContent.trim()==='关闭'); if(b && x => x) b.click(); return 1; })()`);
await sleep(1500);

// 7) 断言
const state1 = await httpGetJson('http://127.0.0.1:19260/state');
const outboxState = await evalJs(`(() => {
  const b=[...document.querySelectorAll('button')].find(x=>x.textContent.includes('发件队列'));
  if (b) b.click();
  return 1;
})()`);
await sleep(1200);
const outboxText = await evalJs(`document.body.innerText.replace(/\\n/g,' | ').slice(0, 320)`);
log({
  step: 'assert',
  smtpBefore,
  smtpAfter: state1.smtp.length,
  smtpItems: state1.smtp.map(s => ({ from: s.from, rcpts: s.rcpts, dataHead: s.data.slice(0, 100) })),
  outboxText,
});
ws.close();
