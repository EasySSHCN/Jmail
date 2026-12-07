// t4-fulltree.mjs — DOM.getDocument depth=-1 pierce 递归找 IFRAME 子树统计 font[color]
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
const doc = await send('DOM.getDocument', { depth: -1, pierce: true });

let iframes = [];
function walk(node, path) {
  if (node.nodeName === 'IFRAME') {
    iframes.push({ path, nodeId: node.nodeId, attrs: (node.attributes || []).join(' ').slice(0, 200), hasContentDoc: !!node.contentDocument, childCount: node.children ? node.children.length : 0 });
    if (node.contentDocument) iframes[iframes.length-1].contentDocRoot = node.contentDocument.nodeId;
  }
  (node.children || []).forEach(c => walk(c, path + '/' + node.nodeName));
}
walk(doc.root, '');

const out = { iframes, fontStats: [] };
// 若拿到 contentDocument 根，在其子树里搜 font[color]
for (const f of iframes) {
  if (!f.contentDocRoot) continue;
  const rootId = f.contentDocRoot;
  try {
    const r = await send('DOM.querySelectorAll', { nodeId: rootId, selector: 'font[color]' });
    const r2 = await send('DOM.querySelectorAll', { nodeId: rootId, selector: '[style*="color"]' });
    out.fontStats.push({ frame: f.path, fontColor: r.nodeIds.length, styleColor: r2.nodeIds.length });
    // 描述每个 font 节点
    for (const id of r.nodeIds.slice(0, 8)) {
      const n = await send('DOM.getOuterHTML', { nodeId: id });
      out.fontStats[0].fonts = out.fontStats[0].fonts || [];
      out.fontStats[0].fonts.push((n.outerHTML || '').slice(0, 120));
    }
  } catch (e) { out.fontStats.push({ err: String(e).slice(0, 80) }); }
}
console.log(JSON.stringify(out, null, 1));
ws.close(); process.exit(0);
