// w27-cdp.mjs — Jmail WebView2 CDP 驱动（node 内置 WebSocket，零依赖）
// 用法:
//   node w27-cdp.mjs targets
//   node w27-cdp.mjs eval "<js>" [--out f] [--url substr] [--port 9222] [--await] [--all]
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

async function getTargets(port) {
  for (let i = 0; i < 30; i++) {
    try { return await httpGetJson(`http://127.0.0.1:${port}/json`); }
    catch { await new Promise(r => setTimeout(r, 500)); }
  }
  throw new Error('CDP endpoint not reachable on port ' + port);
}

const mode = process.argv[2];
const portIdx = process.argv.indexOf('--port');
const PORT = portIdx > 0 ? Number(process.argv[portIdx + 1]) : 9222;

if (mode === 'targets') {
  const ts = await getTargets(PORT);
  console.log(JSON.stringify(ts.map(t => ({ type: t.type, title: t.title, url: t.url, ws: !!t.webSocketDebuggerUrl, id: t.id })), null, 1));
  process.exit(0);
}

if (mode === 'key' || mode === 'mouse') {
  // trusted 输入：JSON 走内联或 --file <path>
  const a3 = process.argv[3];
  const params = a3 === '--file' ? JSON.parse(fs.readFileSync(process.argv[4], 'utf8')) : JSON.parse(a3);
  const urlIdx = process.argv.indexOf('--url');
  const urlSub = urlIdx > 0 ? process.argv[urlIdx + 1] : 'Jmail';
  const ts = await getTargets(PORT);
  let targets = ts.filter(t => t.type === 'page' && (t.title.includes(urlSub) || t.url.includes(urlSub)));
  if (!targets.length) { console.error('NO_TARGET'); process.exit(2); }
  const t = targets[0];
  const ws = new WebSocket(t.webSocketDebuggerUrl, { maxPayload: 64 * 1024 * 1024 });
  await new Promise((res, rej) => { ws.onopen = res; ws.onerror = () => rej(new Error('WS_ERR')); });
  const seq = params.events || [params];
  for (let i = 0; i < seq.length; i++) {
    ws.send(JSON.stringify({ id: i + 1, method: 'Input.dispatchKeyEvent', params: seq[i] }));
    await new Promise(r => setTimeout(r, 80));
  }
  await new Promise(r => setTimeout(r, 400));
  ws.close();
  console.log(JSON.stringify({ dispatched: seq.length }));
  process.exit(0);
}

if (mode === 'click') {
  // trusted 鼠标：JSON 走内联或 --file <path>
  const a3 = process.argv[3];
  const o = a3 === '--file' ? JSON.parse(fs.readFileSync(process.argv[4], 'utf8')) : JSON.parse(a3);
  const urlIdx = process.argv.indexOf('--url');
  const urlSub = urlIdx > 0 ? process.argv[urlIdx + 1] : 'Jmail';
  const ts = await getTargets(PORT);
  let targets = ts.filter(t => t.type === 'page' && (t.title.includes(urlSub) || t.url.includes(urlSub)));
  if (!targets.length) { console.error('NO_TARGET'); process.exit(2); }
  const t = targets[0];
  const ws = new WebSocket(t.webSocketDebuggerUrl, { maxPayload: 64 * 1024 * 1024 });
  await new Promise((res, rej) => { ws.onopen = res; ws.onerror = () => rej(new Error('WS_ERR')); });
  const send = (id, method, params) => ws.send(JSON.stringify({ id, method, params }));
  let id = 1;
  const move = async (x, y) => { send(id++, 'Input.dispatchMouseEvent', { type: 'mouseMoved', x, y, buttons: 0 }); await new Promise(r => setTimeout(r, 120)); };
  if (o.toX != null) {
    // 拖拽：move 按下 → 分步移动 → 释放
    await move(o.x, o.y);
    send(id++, 'Input.dispatchMouseEvent', { type: 'mousePressed', x: o.x, y: o.y, button: 'left', buttons: 1, clickCount: 1 });
    await new Promise(r => setTimeout(r, 200));
    const steps = 12;
    for (let s = 1; s <= steps; s++) {
      const nx = o.x + ((o.toX - o.x) * s) / steps;
      const ny = o.y + ((o.toY - o.y) * s) / steps;
      send(id++, 'Input.dispatchMouseEvent', { type: 'mouseMoved', x: nx, y: ny, buttons: 1 });
      await new Promise(r => setTimeout(r, 40));
    }
    send(id++, 'Input.dispatchMouseEvent', { type: 'mouseReleased', x: o.toX, y: o.toY, button: 'left', buttons: 0, clickCount: 1 });
    await new Promise(r => setTimeout(r, 300));
  } else {
    const mods = o.modifiers || 0;
    await move(o.x, o.y);
    const type2 = o.button === 'right' ? 'mousePressed' : 'mousePressed';
    send(id++, 'Input.dispatchMouseEvent', { type: type2, x: o.x, y: o.y, button: o.button || 'left', buttons: 1, clickCount: 1, modifiers: mods });
    await new Promise(r => setTimeout(r, 120));
    send(id++, 'Input.dispatchMouseEvent', { type: 'mouseReleased', x: o.x, y: o.y, button: o.button || 'left', buttons: 0, clickCount: 1, modifiers: mods });
    await new Promise(r => setTimeout(r, 300));
  }
  ws.close();
  console.log(JSON.stringify({ clicked: true, at: o }));
  process.exit(0);
}

if (mode === 'eval' || mode === 'evalfile') {
  const expr = mode === 'evalfile' ? fs.readFileSync(process.argv[3], 'utf8') : process.argv[3];
  const outIdx = process.argv.indexOf('--out');
  const outPath = outIdx > 0 ? process.argv[outIdx + 1] : null;
  const urlIdx = process.argv.indexOf('--url');
  const urlSub = urlIdx > 0 ? process.argv[urlIdx + 1] : null;
  const tgtIdx = process.argv.indexOf('--target');
  const tgtId = tgtIdx > 0 ? process.argv[tgtIdx + 1] : null;
  const awaitP = process.argv.includes('--await');
  const allT = process.argv.includes('--all');

  const ts = await getTargets(PORT);
  let targets = ts.filter(t => t.type === 'page');
  if (tgtId) targets = targets.filter(t => t.id === tgtId);
  if (urlSub) targets = targets.filter(t => t.url.includes(urlSub) || t.title.includes(urlSub));
  if (!targets.length) { console.error('NO_TARGET'); process.exit(2); }
  const list = allT ? targets : [targets[0]];

  const results = [];
  for (const t of list) {
    const ws = new WebSocket(t.webSocketDebuggerUrl, { maxPayload: 256 * 1024 * 1024 });
    await new Promise((res, rej) => { ws.onopen = res; ws.onerror = () => rej(new Error('WS_ERR')); });
    const id = 1;
    const result = await new Promise((res, rej) => {
      const timer = setTimeout(() => rej(new Error('EVAL_TIMEOUT_60s')), 60000);
      ws.onmessage = ev => {
        const m = JSON.parse(ev.data);
        if (m.id === id) {
          clearTimeout(timer);
          if (m.error) rej(new Error('CDP_ERR: ' + JSON.stringify(m.error)));
          else res(m.result);
        }
      };
      // 连接已在上一 Promise 中 open，直接发送
      ws.send(JSON.stringify({ id: 0, method: 'Runtime.enable', params: {} }));
      ws.send(JSON.stringify({ id, method: 'Runtime.evaluate', params: { expression: expr, returnByValue: true, awaitPromise: awaitP, userGesture: true } }));
    });
    try { ws.close(); } catch {}
    results.push({ target: { title: t.title, url: t.url }, result });
  }
  const text = JSON.stringify(allT ? results : results[0].result, null, 1);
  if (outPath) { fs.writeFileSync(outPath, text, 'utf8'); console.log('WROTE ' + outPath); }
  else console.log(text);
  process.exit(0);
}
console.error('unknown mode');
process.exit(1);
