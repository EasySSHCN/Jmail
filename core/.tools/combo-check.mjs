// combo-check.mjs — 单 CDP 连接：右键→点菜单映射→断言对话框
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
ws.onmessage = ev => {
  const m = JSON.parse(ev.data);
  if (m.id && pending.has(m.id)) { pending.get(m.id)(m); pending.delete(m.id); }
};
const send = (method, params) => new Promise(res => { const i = id++; pending.set(i, res); ws.send(JSON.stringify({ id: i, method, params })); });
const evalJs = async expr => {
  const r = await send('Runtime.evaluate', { expression: expr, returnByValue: true, awaitPromise: true, userGesture: true });
  return r.result && r.result.result ? r.result.result.value : null;
};
const mouse = (type, x, y, extra = {}) => send('Input.dispatchMouseEvent', { type, x, y, button: 'left', buttons: type === 'mousePressed' ? 1 : 0, clickCount: 1, ...extra });

// 0) 实时读账户行坐标（w27@mock.local）
const rectStr = await evalJs(`(() => { const e = [...document.querySelectorAll('*')].find(x => x.children.length === 0 && x.textContent.trim() === 'w27@mock.local' && x.closest('[class*=sidebar]')); if (!e) return 'null'; const b = e.getBoundingClientRect(); return JSON.stringify({ x: Math.round(b.x + 20), y: Math.round(b.y + b.height / 2) }); })()`);
const rc = JSON.parse(rectStr);
if (!rc) { console.log(JSON.stringify({ err: 'acct row not found' })); ws.close(); process.exit(1); }

// 1) 右键账户行
await mouse('mouseMoved', rc.x, rc.y);
await send('Input.dispatchMouseEvent', { type: 'mousePressed', x: rc.x, y: rc.y, button: 'right', buttons: 1, clickCount: 1 });
await send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: rc.x, y: rc.y, button: 'right', buttons: 0, clickCount: 1 });
await sleep(500);

// 2) 读菜单并点「文件夹映射」
const menuJs = `JSON.stringify([...document.querySelectorAll('[role=menuitem]')].map(m=>m.textContent.trim()))`;
const menuStr = await evalJs(menuJs);
let menu = [];
try { menu = JSON.parse(menuStr); } catch {}
if (!menu.length) { console.log(JSON.stringify({ err: 'menu not open', menu })); ws.close(); process.exit(1); }

const clickJs = `(async () => {
  const item = [...document.querySelectorAll('[role=menuitem]')].find(m => m.textContent.includes('文件夹映射'));
  if (!item) return 'no-item';
  item.click();
  await new Promise(r => setTimeout(r, 1200));
  const dlg = document.querySelector('.modal');
  return JSON.stringify({ dlgOpen: !!dlg, dlgText: dlg ? dlg.textContent.trim().slice(0, 700) : null, selects: dlg ? dlg.querySelectorAll('select').length : 0 });
})()`;
const dlgStr = await evalJs(clickJs);
console.log(JSON.stringify({ menu, dlg: JSON.parse(dlgStr) }));
ws.close();
