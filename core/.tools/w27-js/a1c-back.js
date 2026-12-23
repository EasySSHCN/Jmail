// a1c-expired — 过期时刻拦截：新撰写→定时→过去时刻→确认→断言 toast+窗未关
(() => {
  const setVal = (el, v) => {
    const d = Object.getOwnPropertyDescriptor(el.__proto__, 'value');
    d.set.call(el, v);
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  };
  // 已在 outbox 视图——先回邮件再开撰写
  const back = [...document.querySelectorAll('button')].find(b => b.textContent.includes('返回邮件'));
  if (back) back.click();
  return '{"backClicked":true}';
})()
