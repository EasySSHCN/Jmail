// d10 — 启动全空口径断言
(() => {
  const txt = document.body.innerText;
  return JSON.stringify({
    emptyList: txt.includes('暂无邮件'),
    emptyListHint: txt.includes('添加账户后即可在这里看到邮件'),
    readerEmpty: txt.includes('选择一封邮件阅读'),
    ver: (txt.match(/v0\.\d+\.\d+/) || [''])[0],
    listRows: document.querySelectorAll('[class*=thread] [class*=row], [class*=thread-list] [class*=row]').length,
    sidebarAccounts: [...document.querySelectorAll('[class*=sidebar] *')].filter(e => e.textContent.trim() === 'Demo').length,
  });
})()
