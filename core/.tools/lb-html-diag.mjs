// lb-html-diag.mjs - CDP 连接 9223 抓取 HTML 视图 DOM 实际渲染内容
import WebSocket from 'ws';
const list = await fetch('http://127.0.0.1:9223/json/list').then(r => r.json());
const page = list.find(t => t.type === 'page');
const ws = new WebSocket(page.webSocketDebuggerUrl);
let id = 0; const pending = new Map();
ws.onmessage = e => { const m = JSON.parse(e.data); if (m.id && pending.has(m.id)) { pending.get(m.id)(m.result); pending.delete(m.id); } };
const send = (method, params) => new Promise(res => { id++; pending.set(id, res); ws.send(JSON.stringify({ id, method, params })); });
await new Promise(r => ws.onopen = r);
await send('Runtime.enable');
// 查找当前阅读窗的正文 iframe 或 HTML 视图容器
const evalJs = async expr => (await send('Runtime.evaluate', { expression: expr, returnByValue: true })).result?.result?.value;
// 1. 找 iframe（净化 HTML 在 iframe srcDoc 里）
const iframeInfo = await evalJs(`JSON.stringify((() => { const f = document.querySelector('iframe'); return f ? { srcdoc: f.srcdoc ? f.srcdoc.substring(0, 3000) : '(empty)' } : { srcdoc: '(no iframe)' }; })())`);
console.log('IFRAME srcdoc 前 3000 字符:', iframeInfo);
// 2. 查红色相关标记
const redCheck = await evalJs(`JSON.stringify((() => { const f = document.querySelector('iframe'); if (!f || !f.srcdoc) return '(no iframe)'; const d = f.srcdoc; return { hasFontTag: /<font/i.test(d), hasStyleColor: /color\s*:/i.test(d), hasRed: /red|#f|#F/i.test(d), snippet: d.substring(0, 1500) }; })())`);
console.log('红色标记检测:', redCheck);
ws.close();