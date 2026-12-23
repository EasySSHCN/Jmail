// t07-nav — 展开 w27 账户并点收件箱
(() => {
  const acct = [...document.querySelectorAll('*')].find(e => e.children.length === 0 && e.textContent.trim() === 'w27@mock.local');
  if (!acct) return '{"err":"acct missing"}';
  acct.click();
  setTimeout(() => {
    const inbox = [...document.querySelectorAll('*')].find(e => e.children.length <= 1 && e.textContent.trim().replace(/^\D*/, '') === '收件箱' || e.textContent.trim() === '收件箱');
    if (inbox) inbox.click();
  }, 700);
  return '{"navPending":true}';
})()
