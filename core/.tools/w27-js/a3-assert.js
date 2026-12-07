// a3-assert — 收取后综合断言（列表行/已读态/通知/状态栏）
(() => {
  const txt = document.body.innerText;
  const rows = [...document.querySelectorAll('[class*=thread] > *, [class*=list] [class*=row]')].filter(e => /W27/.test(e.textContent)).slice(0, 6);
  const listRows = [...document.querySelectorAll('[class*=row]')].filter(e => /W27/.test(e.textContent)).map(r => ({
    text: r.textContent.trim().slice(0, 60),
    cls: String(r.className).slice(0, 80),
  }));
  return JSON.stringify({
    notes: window.__W27_NOTES || 'no-hook',
    w27Rows: (listRows.length ? listRows : rows.map(r => ({ text: r.textContent.trim().slice(0, 60), cls: String(r.className).slice(0, 80) }))),
    bodyHead: txt.replace(/\n/g, ' | ').slice(0, 700),
  });
})()
