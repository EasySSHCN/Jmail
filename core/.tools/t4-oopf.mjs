// t4-oopf.mjs — autoAttach 相关 target 找 iframe 独立 session 统计红字
const port = Number(process.argv[2]) || 9224;
const ts = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
const t = ts.filter(x => x.type === 'page' && x.title.includes('Jmail') && !x.url.includes('sync-progress'))[0];
const ws = new WebSocket(t.webSocketDebuggerUrl);
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = () => rej(new Error('WS_ERR')); });
let msgId = 0; const pending = new Map();
const sessions = [];
let frameEvents = [];
function send(method, params = {}, sessionId) {
  const id = ++msgId;
  return new Promise((res, rej) => { pending.set(id, { res, rej }); ws.send(JSON.stringify({ id, method, params, sessionId })); });
}
ws.onmessage = ev => {
  const m = JSON.parse(ev.data);
  if (m.id && pending.has(m.id)) { const p = pending.get(m.id); pending.delete(m.id); m.error ? p.rej(new Error(JSON.stringify(m.error))) : p.res(m.result); return; }
  if (m.method === 'Target.attachedToTarget') sessions.push(m.params);
  if (m.method === 'Page.frameAttached') frameEvents.push(m.params);
};
await send('Target.setAutoAttach', { autoAttach: true, waitForDebuggerOnStart: false, flatten: true });
await send('Target.setAutoAttach', { autoAttach: true, waitForDebuggerOnStart: false, flatten: true, targetId: t.id });
await new Promise(r => setTimeout(r, 3000));

const expr = `(() => {
  const doc = document;
  const isRed = c => { const m = /rgba?\\((\\d+),\\s*(\\d+),\\s*(\\d+)/.exec(c); if (!m) return /red/i.test(c); const r=+m[1],g=+m[2],b=+m[3]; return r >= 120 && g < 100 && b < 100; };
  const fonts = Array.from(doc.querySelectorAll('font[color]')).map(f => ({color: f.getAttribute('color'), computed: getComputedStyle(f).color, text: f.textContent.trim().slice(0,30)}));
  const styled = Array.from(doc.querySelectorAll('[style*="color"]')).map(el => ({tag: el.tagName, style: (el.getAttribute('style')||'').slice(0,50), computed: getComputedStyle(el).color, text: el.textContent.trim().slice(0,30)}));
  return JSON.stringify({
    href: location.href.slice(0,60),
    fontColorCount: fonts.length, fontColorRedCount: fonts.filter(x=>isRed(x.computed)).length,
    styleColorCount: styled.length, styleColorRedCount: styled.filter(x=>isRed(x.computed)).length,
    fonts, styleReds: styled.filter(x=>isRed(x.computed)),
    bodyText: doc.body ? doc.body.innerText.slice(0,300) : null
  });
})()`;

const out = { attached: sessions.map(s => ({type: s.targetInfo.type, url: (s.targetInfo.url||'').slice(0,60), sessionId: s.sessionId})), frameEvents, results: [] };
for (const s of sessions) {
  try {
    const r = await send('Runtime.evaluate', { expression: expr, returnByValue: true }, s.sessionId);
    out.results.push({ sessionId: s.sessionId, value: r.result.value });
  } catch (e) { out.results.push({ sessionId: s.sessionId, err: String(e).slice(0,60) }); }
}
console.log(JSON.stringify(out, null, 1));
ws.close(); process.exit(0);
