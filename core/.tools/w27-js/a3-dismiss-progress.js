// a3-dismiss-progress — 关闭同步进度框
(() => {
  const x = [...document.querySelectorAll('button')].find(b => b.textContent.trim() === '✕' || b.textContent.trim() === '取消');
  if (x) { x.click(); return '{"dismissed":true}'; }
  return '{"err":"no dismiss btn"}';
})()
