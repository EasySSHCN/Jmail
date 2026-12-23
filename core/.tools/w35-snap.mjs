// w35-snap.mjs — CDP 截图（Page.captureScreenshot，零依赖）
// 用法: node w35-snap.mjs <out.png> [--port 9222] [--url substr] [--clip x,y,w,h]
import http from 'node:http';
import fs from 'node:fs';

function httpGetJson(url) {
  return new Promise((res, rej) => {
    http.get(url, r => {
      let b = '';
      r.on('data', d => b += d);
      r.on('end', () => { try { res(JSON.parse(b)); } catch (e) { rej(e); } });
    }).on('error', rej);
  });
}

const out = process.argv[2];
const portIdx = process.argv.indexOf('--port');
const PORT = portIdx > 0 ? Number(process.argv[portIdx + 1]) : 9222;
const urlIdx = process.argv.indexOf('--url');
const urlSub = urlIdx > 0 ? process.argv[urlIdx + 1] : null;
const clipIdx = process.argv.indexOf('--clip');
const clip = clipIdx > 0 ? process.argv[clipIdx + 1] : null;

const ts = await httpGetJson(`http://127.0.0.1:${PORT}/json`);
let targets = ts.filter(t => t.type === 'page');
if (urlSub) targets = targets.filter(t => t.url.includes(urlSub) || t.title.includes(urlSub));
if (!targets.length) { console.error('NO_TARGET'); process.exit(2); }
const t = targets[0];
const ws = new WebSocket(t.webSocketDebuggerUrl, { maxPayload: 256 * 1024 * 1024 });
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = () => rej(new Error('WS_ERR')); });
const params = { format: 'png' };
if (clip) { const [x, y, w, h] = clip.split(',').map(Number); params.clip = { x, y, width: w, height: h, scale: 1 }; }
const id = 1;
const result = await new Promise((res, rej) => {
  const timer = setTimeout(() => rej(new Error('SNAP_TIMEOUT')), 20000);
  ws.onmessage = ev => {
    const m = JSON.parse(ev.data);
    if (m.id === id) { clearTimeout(timer); m.error ? rej(new Error(JSON.stringify(m.error))) : res(m.result); }
  };
  ws.send(JSON.stringify({ id, method: 'Page.captureScreenshot', params }));
});
fs.writeFileSync(out, Buffer.from(result.data, 'base64'));
console.log('WROTE ' + out + ' ' + Buffer.from(result.data, 'base64').length + 'B');
ws.close();
process.exit(0);
