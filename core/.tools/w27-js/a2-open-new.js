// a2-open-new — 点「＋ 新建规则」展开表单
(() => {
  const btn = [...document.querySelectorAll('button')].find(b => b.textContent.includes('新建规则'));
  if (!btn) return '{"err":"new rule btn missing"}';
  btn.click();
  return '{"clicked":true}';
})()
