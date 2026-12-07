// open-compose — 点「✚ 写邮件」
(() => {
  const b = [...document.querySelectorAll('button')].find(x => x.textContent.includes('写邮件'));
  if (!b) return '{"err":"compose btn missing"}';
  b.click();
  return '{"composeClicked":true}';
})()
