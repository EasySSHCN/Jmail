// t4-computed.mjs — 对 iframe contentDocument 的红字节点取 computed color
const port = Number(process.argv[2]) || 9224;
const ts = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
const t = ts.filter(x => x.type === 'page' && x.title.includes('Jmail') && !x.url.includes('sync-progress'))[0];
const ws = new WebSocket(t.webSocketDebuggerUrl);
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = () => rej(new Error('WS_ERR')); });
let msgId = 0; const pending = new Map();
function send(method, params = {}) {
  const id = ++msgId;
  return new Promise((res, rej) => { pending.set(id, { res, rej }); ws.send(JSON.stringify({ id, method, params })); });
}
ws.onmessage = ev => { const m = JSON.parse(ev.data); if (m.id && pending.has(m.id)) { const p = pending.get(m.id); pending.delete(m.id); m.error ? p.rej(new Error(JSON.stringify(m.error))) : p.res(m.result); } };
await send('DOM.enable');
await send('CSS.enable');
const doc = await send('DOM.getDocument', { depth: -1, pierce: true });
let iframeRoot = null;
function walk(node) {
  if (node.nodeName === 'IFRAME' && node.contentDocument) { iframeRoot = node.contentDocument.nodeId; return true; }
  return (node.children || []).some(c => walk(c));
}
walk(doc.root);
if (!iframeRoot) { console.log(JSON.stringify({err:'no iframe contentDocument'})); process.exit(1); }
const sel = await send('DOM.querySelectorAll', { nodeId: iframeRoot, selector: 'font[color], [style*="color"]' });
const out = [];
for (const id of sel.nodeIds) {
  const cs = await send('CSS.getComputedStyleForNode', { nodeId: id });
  const color = (cs.computedStyle.find(x => x.name === 'color') || {}).value;
  const html = await send('DOM.getOuterHTML', { nodeId: id });
  out.push({ color, html: (html.outerHTML || '').slice(0, 100) });
}
console.log(JSON.stringify(out, null, 1));
ws.close(); process.exit(0);
