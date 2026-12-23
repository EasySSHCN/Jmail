// w27f1-diag4.mjs — 修正 React 批处理：每步 sleep + hook 全记录抓 send_mail 真实错误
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

const hook = await evalJs(`(() => {
  if (window.__W27_HOOKED) return 'already';
  const internals = window.__TAURI_INTERNALS__;
  if (!internals) return 'no-internals';
  const orig = internals.invoke;
  window.__W27_INVOKES = [];
  internals.invoke = function (cmd, args, opts) {
    const entry = { cmd, args: JSON.stringify(args).slice(0, 200), settle: 'pending' };
    window.__W27_INVOKES.push(entry);
    const p = orig.call(this, cmd, args, opts);
    p.then(r => { entry.settle = 'ok'; entry.r = typeof r === 'object' ? JSON.stringify(r).slice(0, 200) : String(r).slice(0, 200); })
     .catch(e => { entry.settle = 'err'; entry.e = String(e).slice(0, 400); });
    return p;
  };
  window.__W27_HOOKED = true;
  return 'hooked';
})()`);

await evalJs(`(() => { const m=document.querySelector('.modal'); if(m){ const x=[...m.querySelectorAll('button')].find(b=>b.textContent.trim()==='✕'); if(x) x.click(); } return 1; })()`);
await sleep(1000);
await evalJs(`(() => { const b=[...document.querySelectorAll('button')].find(x=>x.textContent.includes('写邮件')); if(b) b.click(); return 1; })()`);
await sleep(1800);
await evalJs(`(() => {
  const setVal = (el, v) => { const d = Object.getOwnPropertyDescriptor(el.__proto__, 'value'); d.set.call(el, v); el.dispatchEvent(new Event('input', { bubbles: true })); el.dispatchEvent(new Event('change', { bubbles: true })); };
  const modal = document.querySelector('.modal');
  const inputs = [...modal.querySelectorAll('input')];
  setVal(inputs[0], 'auto@mock.local');
  setVal(inputs[1], 'W27F1抓错B');
  return 1;
})()`);
await sleep(800);
await evalJs(`(() => { const b=[...document.querySelector('.modal').querySelectorAll('button')].find(b => b.textContent.includes('⏰ 定时')); b.click(); return 1; })()`);
await sleep(800);
await evalJs(`(() => {
  const setVal = (el, v) => { const d = Object.getOwnPropertyDescriptor(el.__proto__, 'value'); d.set.call(el, v); el.dispatchEvent(new Event('input', { bubbles: true })); el.dispatchEvent(new Event('change', { bubbles: true })); };
  const modal = document.querySelector('.modal');
  const dt = modal.querySelector('input[type=datetime-local]');
  const t2 = new Date(Date.now() + 120 * 1000);
  const p = n => String(n).padStart(2, '0');
  setVal(dt, t2.getFullYear() + '-' + p(t2.getMonth()+1) + '-' + p(t2.getDate()) + 'T' + p(t2.getHours()) + ':' + p(t2.getMinutes()));
  return 1;
})()`);
await sleep(800);
await evalJs(`(() => { const b=[...document.querySelector('.modal').querySelectorAll('button')].find(b => b.textContent.includes('定时发送')); b.click(); return 1; })()`);
await sleep(6000);
const res = await evalJs(`JSON.stringify({
  invokes: (window.__W27_INVOKES || []).filter(i => i.cmd.includes('send') || i.cmd.includes('schedule') || i.settle === 'err' || i.settle === 'pending'),
  total: (window.__W27_INVOKES || []).length,
  errDialog: (document.querySelector('[class*=err]') || {textContent:''}).textContent.slice(0,120),
  modalStill: !!document.querySelector('.modal'),
})`);
console.log(JSON.stringify({ hook, res: JSON.parse(res) }, null, 1));
ws.close();
