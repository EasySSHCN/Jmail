// w27f1-diag5.mjs — 读 ErrorDialog 技术详情（真实错误文本）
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

// 展开技术详情
const expand = await evalJs(`(() => {
  const btns = [...document.querySelectorAll('button')].filter(b => b.textContent.includes('技术详情'));
  if (!btns.length) return 'no-detail-btn';
  btns[0].click();
  return 'expanded';
})()`);
await sleep(600);
const detail = await evalJs(`JSON.stringify({
  dlgText: (document.querySelector('[class*=err], [class*=dialog]') || {textContent:''}).textContent.slice(0, 600),
  preText: [...document.querySelectorAll('pre, code, [class*=detail]')].map(e => e.textContent.trim().slice(0, 400)).filter(Boolean).slice(0, 3),
})`);
console.log(JSON.stringify({ expand, detail: JSON.parse(detail) }, null, 1));
ws.close();
