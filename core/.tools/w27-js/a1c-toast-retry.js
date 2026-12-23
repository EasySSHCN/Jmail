// a1c-toast-retry — 再点定时发送并同步抓 toast（同一事件循环后 200ms）
(() => {
  const modal = document.querySelector('.modal');
  if (!modal) return '{"err":"modal gone"}';
  const confirmBtn = [...modal.querySelectorAll('button')].find(b => b.textContent.includes('定时发送'));
  if (!confirmBtn) return '{"err":"confirm missing"}';
  confirmBtn.click();
  // 同步返回后由外部 250ms 后读 toast；此处先记录
  return '{"clicked":true}';
})()
