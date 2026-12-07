// t4-tree.mjs — dump pierce 树里 iframe 节点子树概况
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
const doc = await send('DOM.getDocument', { depth: 3, pierce: true });
function walk(node, depth, path) {
  const name = node.nodeName;
  if (name === 'IFRAME') {
    console.log(JSON.stringify({ found: 'IFRAME', path, attrs: (node.attributes||[]).join(' ').slice(0,120), childCount: node.children ? node.children.length : 0, frameId: node.frameId || null, contentDoc: !!node.contentDocument }));
    if (node.children) node.children.forEach(c => walk(c, depth+1, path + '/'));
    return true;
  }
  let hit = false;
  if (node.children) for (const c of node.children) { if (walk(c, depth+1, path + '/' + name)) hit = true; }
  return hit;
}
const found = walk(doc.root, 0, '');
if (!found) {
  // 无 iframe 在前 3 层；列出 body 下主要节点
  function summarize(node, depth, acc) {
    if (!node.children || depth > 6) return;
    for (const c of node.children) {
      if (c.nodeName === 'IFRAME') acc.push({hit:true, attrs:(c.attributes||[]).join(' ').slice(0,100)});
      acc.push({n: c.nodeName, cls: ((c.attributes||[]).find(a=>a==='class') ? c.attributes[(c.attributes||[]).indexOf('class')+1] : '').slice(0,40)});
      summarize(c, depth+1, acc);
    }
  }
  const acc = [];
  summarize(doc.root, 0, acc);
  console.log(JSON.stringify({iframeInTop3: false, treeSample: acc.slice(0,40)}, null, 1));
}
ws.close(); process.exit(0);
