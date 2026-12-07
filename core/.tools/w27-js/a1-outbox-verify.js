// a1-outbox-verify — outbox 行断言（⏰ 徽标 + 排队中 + 时间）
(() => {
  const txt = document.body.innerText;
  const rows = [...document.querySelectorAll('[class*=outbox] [class*=row], [class*=row]')].filter(r => /W27定时/.test(r.textContent)).map(r => ({
    text: r.textContent.trim().slice(0, 90),
    hasClock: r.textContent.includes('⏰'),
    cls: String(r.className).slice(0, 60),
  }));
  return JSON.stringify({ rows, bodyHead: txt.replace(/\n/g, ' | ').slice(0, 500) });
})()
