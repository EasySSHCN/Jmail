// t4-iframe.mjs — 穿透 iframe 执行上下文统计 W35 红色三形态（node 内置 WebSocket，零依赖）
// 用法: node t4-iframe.mjs <port> <urlSub>
const port = Number(process.argv[2]) || 9224;
const urlSub = process.argv[3] || 'Jmail';

const ts = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
const t = ts.filter(x => x.type === 'page' && (x.url.includes(urlSub) || x.title.includes(urlSub)) && !x.url.includes('sync-progress'))[0];
if (!t) { console.error('NO_TARGET'); process.exit(2); }

const ws = new WebSocket(t.webSocketDebuggerUrl);
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = (e) => rej(new Error('WS_ERR')); });

let msgId = 100;
const pending = new Map();
const contexts = [];
function send(method, params = {}) {
  const id = ++msgId;
  return new Promise((res, rej) => {
    pending.set(id, { res, rej });
    ws.send(JSON.stringify({ id, method, params }));
  });
}
ws.onmessage = ev => {
  const m = JSON.parse(ev.data);
  if (m.id && pending.has(m.id)) { const p = pending.get(m.id); pending.delete(m.id); m.error ? p.rej(new Error(JSON.stringify(m.error))) : p.res(m.result); return; }
  if (m.method === 'Runtime.executionContextCreated') contexts.push(m.params.context);
};

send('Runtime.enable');
await new Promise(r => setTimeout(r, 2000));

const evalExpr = `(() => {
  const doc = document;
  const out = { href: location.href.slice(0,60) };
  out.fontColorCount = doc.querySelectorAll('font[color]').length;
  const fontColors = Array.from(doc.querySelectorAll('font[color]')).map(f => ({color: f.getAttribute('color'), computed: getComputedStyle(f).color, text: f.textContent.trim().slice(0,30)}));
  const styled = Array.from(doc.querySelectorAll('span[style*="color"], *[style*="color"]')).map(el => ({tag: el.tagName, style: (el.getAttribute('style')||'').slice(0,40), computed: getComputedStyle(el).color, text: el.textContent.trim().slice(0,30)}));
  const isRed = c => { const m = /rgba?\\((\\d+),\\s*(\\d+),\\s*(\\d+)/.exec(c); if (!m) return /red/i.test(c); const r=+m[1],g=+m[2],b=+m[3]; return r >= 120 && g < 100 && b < 100; };
  out.styleColorRedCount = styled.filter(x => isRed(x.computed)).length;
  out.fontColorRedCount = fontColors.filter(x => isRed(x.computed)).length;
  out.fontColors = fontColors;
  out.styleReds = styled.filter(x => isRed(x.computed));
  out.bodyText = doc.body ? doc.body.innerText.slice(0,500) : null;
  out.totalEls = doc.querySelectorAll('*').length;
  return JSON.stringify(out);
})()`;

const results = [];
for (const c of contexts) {
  try {
    const r = await send('Runtime.evaluate', { expression: evalExpr, contextId: c.executionContextId, returnByValue: true });
    results.push({ ctx: { id: c.executionContextId, origin: (c.origin||'').slice(0,40), name: c.name || '' }, value: r.result.value });
  } catch (e) { results.push({ ctx: { id: c.executionContextId, origin: (c.origin||'').slice(0,40) }, err: String(e).slice(0,80) }); }
}
console.log(JSON.stringify({ contextsFound: contexts.map(c => ({id: c.executionContextId, origin: (c.origin||'').slice(0,40), name: c.name})), results }, null, 1));
ws.close();
process.exit(0);
