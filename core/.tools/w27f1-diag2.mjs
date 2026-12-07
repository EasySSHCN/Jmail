// w27f1-diag2.mjs — 对照：普通发送 vs 定时发送
import http from 'node:http';
function httpGetJson(url) {
  return new Promise((res, rej) => {
    http.get(url, r => { let b = ''; r.on('data', d => b += d); r.on('end', () => res(JSON.parse(b))); }).on('error', rej);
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

// 关旧窗重开
await evalJs(`(() => { const m=document.querySelector('.modal'); if(m){ const x=[...m.querySelectorAll('button')].find(b=>b.textContent.trim()==='✕'); if(x) x.click(); } return 1; })()`);
await sleep(800);
await evalJs(`(() => { const b=[...document.querySelectorAll('button')].find(x=>x.textContent.includes('写邮件')); if(b) b.click(); return 1; })()`);
await sleep(1500);
// 普通发送（不发定时——直接 ➤ 发送）
await evalJs(`(() => {
  const setVal = (el, v) => { const d = Object.getOwnPropertyDescriptor(el.__proto__, 'value'); d.set.call(el, v); el.dispatchEvent(new Event('input', { bubbles: true })); el.dispatchEvent(new Event('change', { bubbles: true })); };
  const modal = document.querySelector('.modal');
  const inputs = [...modal.querySelectorAll('input')];
  setVal(inputs[0], 'direct@mock.local');
  setVal(inputs[1], 'W27F1普通发送对照');
  const btn = [...modal.querySelectorAll('button')].find(b => b.textContent.includes('➤ 发送'));
  btn.click();
  return 1;
})()`);
await sleep(8000);
const state = await httpGetJson('http://127.0.0.1:19260/state');
const ui = await evalJs(`JSON.stringify({modalStill: !!document.querySelector('.modal'), toast: (document.querySelector('.toast')||{textContent:''}).textContent, body: document.body.innerText.replace(/\\n/g,' | ').slice(0,250)})`);
console.log(JSON.stringify({ normalSend: { smtpCount: state.smtp.length, smtp: state.smtp.map(s => s.rcpts) }, ui: JSON.parse(ui) }, null, 1));
ws.close();
