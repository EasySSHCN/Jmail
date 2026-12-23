// open-wizard — 回主界面并点「✚ 添加账户」
(() => {
  const back = [...document.querySelectorAll('button')].find(b => b.textContent.includes('返回邮件'));
  if (back) back.click();
  setTimeout(() => {
    const add = [...document.querySelectorAll('button')].find(b => b.textContent.includes('添加账户'));
    if (add) add.click();
  }, 700);
  return '{"pending":true}';
})()
