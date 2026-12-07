// c2-verify — 阅读窗追踪像素标注断言
(() => {
  const txt = document.body.innerText;
  const chip = document.querySelector('.tracker-chip');
  return JSON.stringify({
    trackerChip: chip ? chip.textContent.trim() : null,
    trackerChipFound: !!chip,
    htmlOffer: txt.includes('此邮件含 HTML 版式'),
    htmlShown: txt.includes('HTML 视图'),
    readerHead: txt.replace(/\n/g, ' | ').slice(txt.indexOf('tracker@'), txt.indexOf('tracker@') + 500),
  });
})()
