// t4-dom.mjs — 用 CDP DOM+CSS 域 pierce 穿 iframe 统计红色三形态（零依赖）
// 用法: node t4-dom.mjs <port> <urlSub>
const port = Number(process.argv[2]) || 9224;
const urlSub = process.argv[3] || 'Jmail';

const ts = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
const t = ts.filter(x => x.type === 'page' && (x.url.includes(urlSub) || x.title.includes(urlSub)) && !x.url.includes('sync-progress'))[0];
if (!t) { console.error('NO_TARGET'); process.exit(2); }

const ws = new WebSocket(t.webSocketDebuggerUrl);
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = () => rej(new Error('WS_ERR')); });

let msgId = 0;
const pending = new Map();
function send(method, params = {}) {
  const id = ++msgId;
  return new Promise((res, rej) => {
    pending.set(id, { res, rej });
    ws.send(JSON.stringify({ id, method, params }));
  });
}
ws.onmessage = ev => {
  const m = JSON.parse(ev.data);
  if (m.id && pending.has(m.id)) { const p = pending.get(m.id); pending.delete(m.id); m.error ? p.rej(new Error(JSON.stringify(m.error))) : p.res(m.result); }
};

await send('DOM.enable');
await send('CSS.enable');
const doc = await send('DOM.getDocument', { depth: -1, pierce: true });

// 在穿透过的大树里找所有 font[color] 与带 style*color 的节点
async function qsel(expr) {
  const r = await send('DOM.performSearch', { query: expr, nodeIds: [doc.root.nodeId] }).catch(() => null);
  if (r && r.nodeIds && r.resultCount !== undefined) {
    const ids = r.nodeIds || [];
    return ids;
  }
  return [];
}

// performSearch 需要先 DOM.getDocument 返回的 root；用选择器搜索
const fontIds = (await send('DOM.performSearch', { query: 'font[color]' })).nodeIds || [];
const styleSpanIds = (await send('DOM.performSearch', { query: '[style*="color"]' })).nodeIds || [];

const out = { fontColorCount: fontIds.length, styleColorCount: styleSpanIds.length, fonts: [], styles: [] };
async function describe(id, kind) {
  try {
    const n = await send('DOM.describeNode', { nodeId: id, depth: 0 });
    const outer = (n.node.outerHTML || '').slice(0, 120);
    let computed = null;
    try {
      const cs = await send('CSS.getComputedStyleForNode', { nodeId: id });
      const colorEntry = cs.computedStyle.find(x => x.name === 'color');
      computed = colorEntry ? colorEntry.value : null;
    } catch {}
    const text = (outer.replace(/<[^>]*>/g, ' ').trim()).slice(0, 30);
    out[kind].push({ outer, computed, text });
  } catch (e) { out[kind].push({ err: String(e).slice(0,60) }); }
}
for (const id of fontIds.slice(0, 10)) await describe(id, 'fonts');
for (const id of styleSpanIds.slice(0, 10)) await describe(id, 'styles');

console.log(JSON.stringify(out, null, 1));
ws.close();
process.exit(0);
