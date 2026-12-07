// t4-frame.mjs — Page 域 frameTree + isolatedWorld 穿 iframe 统计红色三形态（零依赖）
const port = Number(process.argv[2]) || 9224;
const ts = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
const t = ts.filter(x => x.type === 'page' && x.title.includes('Jmail') && !x.url.includes('sync-progress'))[0];
if (!t) { console.error('NO_TARGET'); process.exit(2); }
const ws = new WebSocket(t.webSocketDebuggerUrl);
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = () => rej(new Error('WS_ERR')); });
let msgId = 0; const pending = new Map();
function send(method, params = {}) {
  const id = ++msgId;
  return new Promise((res, rej) => { pending.set(id, { res, rej }); ws.send(JSON.stringify({ id, method, params })); });
}
ws.onmessage = ev => { const m = JSON.parse(ev.data); if (m.id && pending.has(m.id)) { const p = pending.get(m.id); pending.delete(m.id); m.error ? p.rej(new Error(JSON.stringify(m.error))) : p.res(m.result); } };

await send('Page.enable');
const ft = await send('Page.getFrameTree');
const frames = [];
function collect(n) {
  frames.push({ frameId: n.frame.id, url: (n.frame.url || '').slice(0, 80), parentId: n.frame.parentId || null });
  (n.childs || n.children || []).forEach(collect);
}
collect(ft.frameTree);

const expr = `(() => {
  const doc = document;
  const out = { href: location.href.slice(0,60) };
  out.fontColorCount = doc.querySelectorAll('font[color]').length;
  const fontColors = Array.from(doc.querySelectorAll('font[color]')).map(f => ({color: f.getAttribute('color'), computed: getComputedStyle(f).color, text: f.textContent.trim().slice(0,30)}));
  const styled = Array.from(doc.querySelectorAll('[style*="color"]')).map(el => ({tag: el.tagName, style: (el.getAttribute('style')||'').slice(0,50), computed: getComputedStyle(el).color, text: el.textContent.trim().slice(0,30)}));
  const isRed = c => { const m = /rgba?\\((\\d+),\\s*(\\d+),\\s*(\\d+)/.exec(c); if (!m) return /red/i.test(c); const r=+m[1],g=+m[2],b=+m[3]; return r >= 120 && g < 100 && b < 100; };
  out.fontColorRedCount = fontColors.filter(x => isRed(x.computed)).length;
  out.styleColorRedCount = styled.filter(x => isRed(x.computed)).length;
  out.fontColors = fontColors;
  out.styleReds = styled.filter(x => isRed(x.computed));
  out.bodyText = doc.body ? doc.body.innerText.slice(0,400) : null;
  out.totalEls = doc.querySelectorAll('*').length;
  return JSON.stringify(out);
})()`;

const results = [];
for (const f of frames) {
  try {
    const w = await send('Page.createIsolatedWorld', { frameId: f.frameId, worldName: 'w35-t4' });
    const r = await send('Runtime.evaluate', { expression: expr, contextId: w.executionContextId, returnByValue: true });
    results.push({ frame: f, value: r.result.value });
  } catch (e) { results.push({ frame: f, err: String(e).slice(0, 80) }); }
}
console.log(JSON.stringify(results, null, 1));
ws.close(); process.exit(0);
