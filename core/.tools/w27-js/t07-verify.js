// t07-verify — 阅读窗正文色值断言（暗色可读）
(() => {
  const reader = document.querySelector('[class*=reader]');
  if (!reader) return '{"err":"reader missing"}';
  const bodyEl = [...reader.querySelectorAll('div, pre, span, p')].find(e => /普通测试邮件/.test(e.textContent) && e.children.length === 0) || reader;
  const cs = getComputedStyle(bodyEl);
  const rootBg = getComputedStyle(document.body).backgroundColor;
  return JSON.stringify({
    darkBodyBg: rootBg,
    readerColor: cs.color,
    readerFontSize: cs.fontSize,
    textFound: document.body.innerText.includes('普通测试邮件 1'),
  });
})()
