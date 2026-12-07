// w27f1-diag.mjs — 诊断定时发送失败：console 捕获 + 重试一次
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
const consoleLogs = [];
ws.onmessage = ev => {
  const m = JSON.parse(ev.data);
  if (m.id && pending.has(m.id)) { pending.get(m.id)(m); pending.delete(m.id); }
  if (m.method === 'Runtime.consoleAPICalled') {
    const args = (m.params.args || []).map(a => a.value != null ? String(a.value) : (a.description || a.type)).join(' ');
    consoleLogs.push(`[${m.params.type}] ${args}`);
  }
  if (m.method === 'Runtime.exceptionThrown') {
    consoleLogs.push('[exception] ' + JSON.stringify(m.params.exceptionDetails).slice(0, 400));
  }
};
const send = (method, params) => new Promise(res => { const i = id++; pending.set(i, res); ws.send(JSON.stringify({ id: i, method, params })); });
const evalJs = async expr => {
  const r = await send('Runtime.evaluate', { expression: expr, returnByValue: true, awaitPromise: true, userGesture: true });
  return r.result && r.result.result ? r.result.result.value : null;
};

// 关旧窗
await evalJs(`(() => { const m=document.querySelector('.modal'); if(m){ const x=[...m.querySelectorAll('button')].find(b=>b.textContent.trim()==='✕'); if(x) x.click(); } return 1; })()`);
await sleep(800);
// hook console + 重开
await evalJs(`(() => { window.__W27F1_ERRS = []; window.addEventListener('unhandledrejection', e => window.__W27F1_ERRS.push(String(e.reason).slice(0,300))); return 1; })()`);
await evalJs(`(() => { const b=[...document.querySelectorAll('button')].find(x=>x.textContent.includes('写邮件')); if(b) b.click(); return 1; })()`);
await sleep(1500);
await evalJs(`(() => {
  const setVal = (el, v) => { const d = Object.getOwnPropertyDescriptor(el.__proto__, 'value'); d.set.call(el, v); el.dispatchEvent(new Event('input', { bubbles: true })); el.dispatchEvent(new Event('change', { bubbles: true })); };
  const modal = document.querySelector('.modal');
  const inputs = [...modal.querySelectorAll('input')];
  setVal(inputs[0], 'auto@mock.local');
  setVal(inputs[1], 'W27F1重试');
  const schedBtn = [...modal.querySelectorAll('button')].find(b => b.textContent.includes('⏰ 定时'));
  schedBtn.click();
  return 1;
})()`);
await sleep(800);
const r = await evalJs(`(() => {
  const setVal = (el, v) => { const d = Object.getOwnPropertyDescriptor(el.__proto__, 'value'); d.set.call(el, v); el.dispatchEvent(new Event('input', { bubbles: true })); el.dispatchEvent(new Event('change', { bubbles: true })); };
  const modal = document.querySelector('.modal');
  const dt = modal.querySelector('input[type=datetime-local]');
  const t2 = new Date(Date.now() + 120 * 1000);
  const p = n => String(n).padStart(2, '0');
  const v = t2.getFullYear() + '-' + p(t2.getMonth()+1) + '-' + p(t2.getDate()) + 'T' + p(t2.getHours()) + ':' + p(t2.getMinutes());
  setVal(dt, v);
  const btn = [...modal.querySelectorAll('button')].find(b => b.textContent.includes('定时发送'));
  btn.click();
  return v;
})()`);
await sleep(3000);
const errs = await evalJs(`JSON.stringify({asyncErrs: window.__W27F1_ERRS, modalStill: !!document.querySelector('.modal'), toast: (document.querySelector('.toast')||{textContent:''}).textContent})`);
console.log(JSON.stringify({ dt: r, errs: JSON.parse(errs), consoleLogs: consoleLogs.slice(-15) }, null, 1));
ws.close();
