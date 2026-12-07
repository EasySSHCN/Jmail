// a1c-verify2 — 全文搜过期提示 + outbox 队列计数复核
(() => {
  const txt = document.body.innerText;
  const m = txt.match(/定时[^\n]{0,30}|过期[^\n]{0,30}|已过期[^\n]{0,30}/g);
  const outboxBtn = [...document.querySelectorAll('button')].find(b => b.textContent.includes('发件队列'));
  return JSON.stringify({
    toastMatches: m,
    modalStillOpen: !!document.querySelector('.modal'),
    outboxLabel: outboxBtn ? outboxBtn.textContent.trim() : null,
  });
})()
