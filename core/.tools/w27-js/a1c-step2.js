// a1c-step2 — 开撰写→填→⏰定时→过去时刻→定时发送→断言
(() => {
  const setVal = (el, v) => {
    const d = Object.getOwnPropertyDescriptor(el.__proto__, 'value');
    d.set.call(el, v);
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  };
  const compose = [...document.querySelectorAll('button')].find(b => b.textContent.includes('写邮件'));
  if (!compose) return '{"err":"compose btn missing"}';
  compose.click();
  return '{"composeOpened":true}';
})()
