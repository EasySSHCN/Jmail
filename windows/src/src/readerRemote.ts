// 阅读器远程图片显示条件（纯函数，无 React/DOM 依赖，便于 verify 脚本单测）。
//
// 净化链事实（core jmail-mail::sanitize_html）：远程图片的 `src="http(s)://…"`
// 会被提升为 `data-jurl="…"`（默认不加载）；纯文本邮件没有 body_html_ref，
// 详情投影 safe_html 为 null，因此不存在任何远程图片标记。
// UI 只在这封邮件确实含被阻断的远程图片（<img> 带 data-jurl）时，才渲染
// 「远程图片已阻断」提示条与「显示图片」按钮；纯文本/无远程图片邮件不显示任何
// 图片相关 UI。

/** 净化 HTML 是否含被阻断的远程图片（仅 <img> 上的 data-jurl 标记）。 */
export function hasBlockedRemoteImages(safeHtml: string | null | undefined): boolean {
  if (!safeHtml) return false;
  for (const m of safeHtml.matchAll(/<img\b[^>]*>/gi)) {
    if (/data-jurl\s*=/i.test(m[0])) return true;
  }
  return false;
}

/** 是否显示远程图片阻断提示条/「显示图片」按钮。 */
export function shouldShowRemoteImageControls(safeHtml: string | null | undefined): boolean {
  return hasBlockedRemoteImages(safeHtml);
}
