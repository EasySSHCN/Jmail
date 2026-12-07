// w32-dblclick.mjs — CDP 双击（clickCount=2 合成 dblclick）
// 用法: node w32-dblclick.mjs <port> <x> <y>
import http from 'node:http';
function httpGetJson(url) {
  return new Promise((res, rej) => {
    http.get(url, r => { let b = ''; r.on('data', d => b += d); r.on('end', () => { try { res(JSON.parse(b)); } catch (e) { rej(e); } }); }).on('error', rej);
  });
}
const [,, portArg, xArg, yArg] = process.argv;
const PORT = Number(portArg);
const X = Number(xArg), Y = Number(yArg);
const ts = await httpGetJson(`http://127.0.0.1:${PORT}/json`);
const t = ts.find(x => x.type === 'page' && x.url === 'http://tauri.localhost/')
  ?? ts.find(x => x.type === 'page' && (x.title.includes('Jmail') || x.url === 'http://tauri.localhost/'));
if (!t) { console.error('NO_TARGET'); process.exit(2); }
const ws = new WebSocket(t.webSocketDebuggerUrl, { maxPayload: 16 * 1024 * 1024 });
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = () => rej(new Error('WS_ERR')); });
let id = 1;
const send = (method, params) => ws.send(JSON.stringify({ id: id++, method, params }));
await new Promise(r => setTimeout(r, 150));
send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: X, y: Y, buttons: 0 });
await new Promise(r => setTimeout(r, 120));
send('Input.dispatchMouseEvent', { type: 'mousePressed', x: X, y: Y, button: 'left', buttons: 1, clickCount: 1 });
await new Promise(r => setTimeout(r, 60));
send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: X, y: Y, button: 'left', buttons: 0, clickCount: 1 });
await new Promise(r => setTimeout(r, 60));
send('Input.dispatchMouseEvent', { type: 'mousePressed', x: X, y: Y, button: 'left', buttons: 1, clickCount: 2 });
await new Promise(r => setTimeout(r, 60));
send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: X, y: Y, button: 'left', buttons: 0, clickCount: 2 });
await new Promise(r => setTimeout(r, 600));
ws.close();
console.log(JSON.stringify({ dblclicked: true, at: { x: X, y: Y } }));
