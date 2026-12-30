/**
 * 阅读页 HTML 正文加载的纯判定逻辑（不依赖 ArkUI，供 Node 静态/纯逻辑测试抽取）。
 *
 * 背景：Web({ src: ... }) 的 src 是资源地址（URL），不是 HTML 原文；正文经
 * WebviewController.loadData(html, 'text/html', 'UTF-8', 'data') 注入，
 * 主文档 URL 归入 about:blank（初始占位）或 data:（内联文档）。
 */

/**
 * 主文档导航是否允许（onLoadIntercept 放行判定）。
 * 仅允许 about:blank（初始占位）与 data:（loadData 以 data 为 baseUrl 的正文文档）；
 * 其余 http/https/file/jmail-blocked:// 等外链导航一律不进入主文档。
 */
export function isAllowedDocUrl(url: string): boolean {
  const u = url.trim().toLowerCase();
  if (u === 'about:blank' || u === 'about:blank#' || u === 'about:blank?') {
    return true;
  }
  if (u.startsWith('about:blank#') || u.startsWith('about:blank?')) {
    return true;
  }
  if (u === 'data' || u.startsWith('data:')) {
    return true;
  }
  return false;
}

/** onLoadIntercept 返回值：true = 拦截，false = 放行。 */
export function shouldBlockDocNavigation(url: string): boolean {
  return !isAllowedDocUrl(url);
}
