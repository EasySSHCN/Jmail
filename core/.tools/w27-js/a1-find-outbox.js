// a1-find-outbox — 找 outbox 入口（侧栏/顶栏）
(() => {
  const txt = document.body.innerText;
  const candidates = [...document.querySelectorAll('button, [class*=sidebar] *, [class*=row]')]
    .filter(e => e.children.length <= 1 && /发件箱|Outbox|outbox|发件队列|排队/.test(e.textContent) && e.textContent.length < 30)
    .map(e => ({ tag: e.tagName, cls: String(e.className).slice(0, 40), text: e.textContent.trim().slice(0, 30) }));
  // 侧栏账户树展开区有没有「发件箱」类节点
  const sidebarText = (document.querySelector('[class*=sidebar]') || {}).textContent || '';
  return JSON.stringify({ candidates: candidates.slice(0, 10), sidebarHasOutbox: /发件箱|Outbox/.test(sidebarText), bodyHas: /发件箱|发件队列/.test(txt) });
})()
