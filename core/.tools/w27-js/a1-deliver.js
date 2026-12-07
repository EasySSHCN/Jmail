// a1-deliver — 关撰写窗 → 收取（触发 process_outbox）
(() => {
  const modal = document.querySelector('.modal');
  if (modal) {
    const x = [...modal.querySelectorAll('button')].find(b => b.textContent.trim() === '✕');
    if (x) x.click();
  }
  setTimeout(() => {
    const recv = [...document.querySelectorAll('button')].find(b => b.textContent.includes('收取（当前账户）'));
    if (recv) recv.click();
  }, 600);
  return '{"closingAndReceiving":true}';
})()
