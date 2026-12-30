// 右栏阅读窗（01 §3.1）：会话头 + 正文视图 + 附件区（开发阶段 增强）+ 链接确认框（开发阶段 接管）。
// 相关改进（lead 细化）：HTML 邮件**默认纯文本**——正文区显示 body_text；
// 「显示 HTML 邮件」按钮 → 安全提示对话框 →「仍要显示 HTML」才切换净化 HTML
// （相关改进 返工：壳侧 safe_html 现随 MessageView 透传，按钮在 HTML 邮件默认视图可见；
// core html→text 提取路径已前置剥离 style 块，默认视图零 CSS）。
// 相关改进 返工：iframe sandbox 升 allow-scripts——注入链接点击拦截器
// （preventDefault + postMessage 出确认框）+ 壳侧 on_navigation 兜底；WebView 内
// 永不直接导航外链。相关改进：附件信息打开即自动获取（离线静默降级）。相关改进：附件区
// 纵向滚动 + 底部分页（10/页）+「附件（N个）」。相关改进：总大小两处（原文按钮左侧/
// 附件标题右侧）。
// 记忆粒度 = 按邮件（会话内存级）；原文切换按钮保留。
// 开发阶段：相关改进 Foxmail 式头部信息区（meta-grid 四行）+ 相关改进 附件
// 批量选择/批量下载 + PagerBar 共享分页条。
// 开发阶段：远程图片（默认阻断 + 单封「显示图片」 + 发件域白名单自动加载，jmail-img://
// 代理）；全部 hooks 位于条件 return 之前（React #310 hooks 数量一致性）。
// 【开发阶段 事故恢复注记】本文件曾因 lead 行级脚本锚点误匹配删除主组件段——依
// dist 编译产物（main-BgOocMN3.js）反编译重建 开发阶段 交付态全量逻辑 + lead 安全化
// 块（hooks 前移）合并，经 tsc/npm build 全绿验证。
import React from "react";
import { useT } from "../i18n";
import { api, onExternalNavBlocked } from "../api/client";
import { MsgFlags, RiskFlags, type AttachmentDto, type LinkItem } from "../api/types";
import { useStore } from "../store";
import { tokens } from "../tokens";
import { fmtSize } from "./format";
import { PagerBar } from "./PagerBar";
import { RiskBanner } from "./RiskBanner";
import { toForwardInit, toReplyInit } from "./composeInit";
import { hasBlockedRemoteImages, shouldShowRemoteImageControls } from "../readerRemote";
import { resolveReaderView } from "../readerState";

export { toForwardInit, toReplyInit };

/** 开发阶段 相关改进：完整时间格式（Foxmail 同构）——
 * 「2026年12月4日, 星期五 14:47」（含星期与时钟图标由视图层拼装）。
 * 相关改进⑬：导出供独立阅读子窗复用。 */
export function fullTime(epochMs: number): string {
  const d = new Date(epochMs);
  const wd = ["星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"][d.getDay()];
  const hm = `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
  return `${d.getFullYear()}年${d.getMonth() + 1}月${d.getDate()}日, ${wd} ${hm}`;
}

/** 开发阶段 相关改进：从「名称 <地址>」形态提取地址（无 <> 则全文即地址）。
 * 相关改进⑬：导出供独立阅读子窗复用。 */
export function extractAddress(fromText: string): string {
  const m = fromText.match(/<([^>]+)>/);
  return (m ? m[1] : fromText).trim();
}

/** 相关改进：iframe 文档链接拦截器（纯文本 linkify 视图与净化 HTML 视图共用）——
 * 捕获阶段拦 <a> 点击（含中键），preventDefault 后把真实地址报给父窗确认框。
 * 开发阶段 相关改进 失效层修复：真实地址从 **data-jurl**（无 href 化锚点）读取，
 * href 仅作兜底——拦截器在生产包曾被 srcDoc 继承的主文档 CSP
 * （tauri build 注入 script-src 'self'，dev 不注入）禁掉而静默失效；本轮主 CSP
 * 已放行内联脚本 + 锚点零 href 双保险，任一层单独失效都不再产生直接导航。
 * 前端注入、非邮件内容；依赖 sandbox="allow-scripts" + 壳侧 CSP 放行内联脚本。 */
const LINK_INTERCEPT_SCRIPT =
  "<script>(function(){" +
  'function post(u){try{window.parent.postMessage({type:"jmail-link",url:u},"*")}catch(e){}}' +
  "function h(e){var n=e.target&&e.target.closest?e.target.closest('a'):null;" +
  'if(n){var u=n.getAttribute("data-jurl")||n.getAttribute("href");' +
  'if(u){e.preventDefault();e.stopPropagation();post(u)}}}' +
  'document.addEventListener("click",h,true);' +
  'document.addEventListener("auxclick",function(e){if(e.button===1){h(e)}},true);' +
  "})();<\/script>";

export { LINK_INTERCEPT_SCRIPT };

/** 开发阶段 相关改进：净化 HTML 视图前端去 href 化——`<a href=...>` 改写为
 * `<a data-jurl=...>`（氨化产物形态规整，<a> 是唯一带 href 的标签）。零 href =
 * 零默认导航（拦截器失效也无「已阻止此内容」页）；拦截器读 data-jurl 弹确认框。
 * 相关改进⑬：导出供独立阅读子窗复用。 */
export function rewriteAnchorHref(html: string): string {
  return html.replace(/(<a\s[^>]*?)\shref=/gi, "$1 data-jurl=");
}

/** 开发阶段 相关改进：追踪像素统计（净化 HTML 上静态分析，零执行）——
 * remote = 携带 data-jurl（远程加载）的 <img> 总数；pixel = 具 1x1 尺寸特征的
 * 子集（width/height 属性或内联样式为 0/1px——追踪像素的经典形态）。 */
function countTrackers(html: string): { remote: number; pixel: number } {
  let remote = 0;
  let pixel = 0;
  for (const m of html.matchAll(/<img\b[^>]*>/gi)) {
    const tag = m[0];
    if (!/data-jurl="/i.test(tag)) continue;
    remote++;
    if (
      /(?:\swidth|\sheight)\s*=\s*["']?\s*(?:0|1)\b/i.test(tag) ||
      /(?:width|height)\s*:\s*(?:0|1)(?:px)?/i.test(tag)
    ) {
      pixel++;
    }
  }
  return { remote, pixel };
}

/** 开发阶段：远程图片 URL（jmail-img:// 代理；壳侧按 hash 落地并经本地 scheme 呈现）
 * 相关改进⑬：导出供独立阅读子窗复用。 */
export function jmailImgUrl(hash: string): string {
  return `http://jmail-img.localhost/${hash}`;
}

/** 开发阶段：把净化 HTML 中的 data-jurl 锚点替换为已代理图片（逐个经 fetchHash 拉
 * 取落地，失败保持阻断形态）；返回替换后的 HTML。
 * 相关改进⑬：导出供独立阅读子窗复用。 */
export async function materializeRemoteImages(
  html: string,
  fetchHash: (url: string) => Promise<string | null>,
): Promise<string> {
  const urls = [...html.matchAll(/data-jurl="([^"]+)"/gi)].map((m) => m[1]);
  let out = html;
  for (const u of urls) {
    try {
      const hash = await fetchHash(u);
      if (hash) {
        out = out.replace(`data-jurl="${u}"`, `src="${jmailImgUrl(hash)}"`);
        continue;
      }
    } catch {
      /* 单图失败保持阻断形态 */
    }
  }
  return out;
}

/** 相关改进：净化 HTML 视图文档前缀——CSP（脚本仅放行拦截器内联；远程加载仅放行
 * jmail-img 本地代理 scheme）+ 主题文字色/背景（相关改进）+ 链接可点样式 + 图片
 * 占位样式（阻断形态 🖼 虚线框）+ 拦截器。色值 = tokens，随主题构建期取值。
 * 相关改进⑬：导出供独立阅读子窗复用。 */
export function safeDocPrefix(theme: "light" | "dark"): string {
  const c = tokens.color[theme];
  return (
    `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data: http://jmail-img.localhost jmail-img:; style-src 'unsafe-inline'; script-src 'unsafe-inline'">` +
    themeStyleFor(theme) +
    `<style>a{color:${c.primary};text-decoration:underline;text-underline-offset:2px}` +
    `a:hover{color:${c.primaryHover};text-decoration:none}a:active{opacity:.8}` +
    `img{max-width:100%;height:auto}` +
    `img.jmail-img-blocked{display:inline-block;min-width:64px;min-height:24px;border:1px dashed ${c.border ?? "#9aa1ad"};}img.jmail-img-blocked::after{content:"🖼";opacity:.5}</style>` +
    LINK_INTERCEPT_SCRIPT
  );
}

/** 开发阶段 相关改进：主题文字色/背景色注入（早于文档自身样式解析的同特异性
 * 后者胜出策略；开发阶段 文档前缀版本 = 纯样式段供 withLinkIntercept/safeDocPrefix 复用）。 */
function themeStyleFor(theme: "light" | "dark"): string {
  return `<style>html,body{color:${tokens.color[theme].text};background:transparent}</style>`;
}

/** 相关改进：纯文本视图（壳侧完整文档）头部注入主题样式 + 拦截器——插在首个 <head>
 * 之后（doc 由壳侧 text_to_safe_html 生成，格式确定且恰一个 <head>，零误伤）。
 * 相关改进⑬：导出供独立阅读子窗复用。 */
export function withLinkIntercept(doc: string, theme: "light" | "dark"): string {
  const inject = themeStyleFor(theme) + LINK_INTERCEPT_SCRIPT;
  if (!doc.includes("<head>")) return inject + doc;
  return doc.replace("<head>", `<head>${inject}`);
}

/** 相关改进：iframe 统一属性（allow-scripts = 拦截器执行所需；无 allow-same-origin
 * → 不透明源，邮件无法触碰父窗 DOM/存储；无 top-navigation/popups/forms）。
 * 相关改进⑬：导出供独立阅读子窗复用（同一净化/拦截链零分叉）。 */
export const SANDBOX_ATTR = "allow-scripts";

/** 开发阶段 相关改进：收件人多收件人折叠——>2 显示前 2 + 「更多 (n)」展开。 */
function RecipientList({ recipients }: { recipients: string }) {
  const t = useT();
  const [open, setOpen] = React.useState(false);
  const list = recipients
    .split(/[,，;；]/)
    .map((x) => x.trim())
    .filter(Boolean);
  if (list.length === 0) return <span>—</span>;
  if (list.length <= 2 || open) {
    return (
      <>
        {list.join(", ")}
        {open && list.length > 2 && (
          <button className="meta-more" onClick={() => setOpen(false)}>
            {t("reader.metaLess")}
          </button>
        )}
      </>
    );
  }
  return (
    <>
      {list.slice(0, 2).join(", ")}
      <button className="meta-more" onClick={() => setOpen(true)}>
        {t("reader.metaMore", { n: list.length - 2 })}
      </button>
    </>
  );
}

/** 开发阶段：链接确认框（完整真实 URL + 打开/复制/取消；默认焦点 = 取消，防 Enter 误开）
 * 相关改进⑬：导出供独立阅读子窗复用。 */
export function LinkConfirmDialog({
  link,
  anyRisky,
  onCancel,
  onOpen,
}: {
  link: LinkItem;
  anyRisky: boolean;
  onCancel: () => void;
  onOpen: () => void;
}) {
  const t = useT();
  const cancelRef = React.useRef<HTMLButtonElement>(null);
  // lead 细化：默认焦点 = 取消按钮（Enter 直接落取消，防顺手打开）
  React.useEffect(() => {
    cancelRef.current?.focus();
  }, []);
  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onCancel();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onCancel]);
  const risky = link.risky || anyRisky;
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(link.url);
      onCancel();
    } catch {
      // 剪贴板不可用（非安全上下文）：退化选中文本
      onCancel();
    }
  };
  return (
    <div className="dlg-overlay" role="dialog" aria-modal="true">
      <div className="dlg linkdlg">
        <h3>{t("reader.linkConfirmTitle")}</h3>
        {risky && <div className="riskbar">⚠ {t("reader.linkRiskyWarn")}</div>}
        <div className="dlg-row">
          <span className="muted">{t("reader.linkRealUrl")}</span>
        </div>
        <div className="linkurl" title={link.url}>
          {link.url}
        </div>
        {link.text && (
          <div className="dlg-row">
            <span className="muted">{link.text}</span>
          </div>
        )}
        <div className="dlg-actions">
          <button className="primary" onClick={onOpen}>
            {t("reader.linkOpen")}
          </button>
          <button onClick={() => void copy()}>{t("reader.linkCopy")}</button>
          <button ref={cancelRef} className="ghost cancel-btn" onClick={onCancel}>
            {t("reader.linkCancel")}
          </button>
        </div>
      </div>
    </div>
  );
}

/** 相关改进：显示 HTML 前的安全提示对话框（默认焦点 = 保持纯文本）
 * 相关改进⑬：导出供独立阅读子窗复用。 */
export function HtmlWarnDialog({ onKeepPlain, onShowHtml }: { onKeepPlain: () => void; onShowHtml: () => void }) {
  const t = useT();
  const keepRef = React.useRef<HTMLButtonElement>(null);
  React.useEffect(() => {
    keepRef.current?.focus();
  }, []);
  return (
    <div className="dlg-overlay" role="dialog" aria-modal="true">
      <div className="dlg">
        <h3>{t("reader.htmlWarnTitle")}</h3>
        <p className="warnbody">{t("reader.htmlWarnBody")}</p>
        <div className="dlg-actions">
          <button className="primary" onClick={onShowHtml}>
            {t("reader.htmlConfirm")}
          </button>
          <button ref={keepRef} className="ghost cancel-btn" onClick={onKeepPlain}>
            {t("reader.htmlKeepPlain")}
          </button>
        </div>
      </div>
    </div>
  );
}

/** 相关改进：附件行（选择框[开发阶段 相关改进] + 文件图标 + 文件名 + 大小 + 下载按钮） */
function AttachmentRow({
  att,
  checked,
  multiMode,
  onToggle,
}: {
  att: AttachmentDto;
  checked: boolean;
  multiMode: boolean;
  onToggle: (id: number) => void;
}) {
  const t = useT();
  const s = useStore();
  const m = s.message;
  const downloading = !!s.downloadingAtts[att.id];
  return (
    <div
      className={`att-row ${checked ? "att-row-checked" : ""}`}
      // 开发阶段 追加18：附件行整行点击勾选/取消（多选态；不用精确点中复选框）——
      // 行内下载按钮/复选框自身事件 stopPropagation 避免双触发
      onClick={multiMode ? () => onToggle(att.id) : undefined}
      style={multiMode ? { cursor: "pointer" } : undefined}
    >
      {multiMode && (
        <input
          type="checkbox"
          className="att-check"
          checked={checked}
          onChange={() => onToggle(att.id)}
          onClick={(e) => e.stopPropagation()}
          aria-label={att.filename}
        />
      )}
      <svg className="att-icon" viewBox="0 0 24 24" width="16" height="16" aria-hidden>
        <path
          d="M21.44 11.05l-9.19 9.19a6 6 0 0 1-8.49-8.49l9.19-9.19a4 4 0 0 1 5.66 5.66l-9.2 9.19a2 2 0 0 1-2.83-2.83l8.49-8.48"
          fill="none"
          stroke="currentColor"
          strokeWidth="2"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      </svg>
      <span className="att-name" title={`${att.filename} · ${att.mimeType}`}>
        {att.filename || "(未命名附件)"}
      </span>
      <span className="att-size">{fmtSize(att.size)}</span>
      <button
        className="att-dl"
        disabled={downloading}
        onClick={(e) => {
          e.stopPropagation();
          m && void s.downloadAttachment(m.record.id, att.id, att.filename);
        }}
      >
        {downloading ? <span className="spin spin-inline" /> : null}
        {downloading ? t("reader.attDownloading") : t("reader.attDownload")}
      </button>
    </div>
  );
}

/** 开发阶段 相关改进：批量下载——选目录一次 → 逐个 resolveUniquePath + download
 * （重名加序号）→ 整体进度 x/N；完成后 toast + 清除选择。zip 打包备选未采用
 * （逐个落盘保留原始文件名/可单独打开，且复用既有 download_attachment 链零新 core 面）。 */
async function batchDownload(
  messageId: number,
  atts: AttachmentDto[],
  sel: Set<number>,
  setProgress: (p: { done: number; total: number } | null) => void,
  done: () => void,
  showErr: (e: unknown) => void,
) {
  const picked = await api.pickDirectory();
  if (!picked) return;
  const list = atts.filter((a) => sel.has(a.id));
  setProgress({ done: 0, total: list.length });
  for (let i = 0; i < list.length; i++) {
    const a = list[i];
    try {
      const path = await api.resolveUniquePath(picked, a.filename || "attachment");
      await api.downloadAttachment(messageId, a.id, path);
    } catch (e) {
      showErr(e);
      setProgress(null);
      return;
    }
    setProgress({ done: i + 1, total: list.length });
  }
  setProgress(null);
  done();
}

/** 开发阶段 相关改进：附件分页每页条数可选集（默认 10，记忆 ui-config.json） */
const ATT_PER_PAGE_OPTIONS = [10, 20, 50];

export function ReaderPane() {
  const t = useT();
  const s = useStore();
  // 开发阶段 相关改进：附件批量选择/批量下载（组件态；切换邮件重置）
  const [attSel, setAttSel] = React.useState<Set<number>>(new Set());
  const [batchDl, setBatchDl] = React.useState<{ done: number; total: number } | null>(null);
  const [linkDlg, setLinkDlg] = React.useState<LinkItem | null>(null);
  const [htmlWarn, setHtmlWarn] = React.useState(false);
  const [linksOpen, setLinksOpen] = React.useState(false);
  const [attPage, setAttPage] = React.useState(0);
  const [attOffline, setAttOffline] = React.useState(false);
  const [attFetching, setAttFetching] = React.useState(false);
  /** 开发阶段：远程图片物化结果（null = 未物化，渲染 safeHtml 原文/data-jurl 阻断形态） */
  const [htmlImgs, setHtmlImgs] = React.useState<string | null>(null);
  /** 开发阶段：远程图片物化进行中（「显示图片」按钮进度态） */
  const [imgBusy, setImgBusy] = React.useState(false);

  const mv = s.message;
  React.useEffect(() => {
    setLinkDlg(null);
    setHtmlWarn(false);
    setLinksOpen(false);
    setAttPage(0);
    setAttOffline(false);
    setAttFetching(false);
    setAttSel(new Set());
    setBatchDl(null);
    setHtmlImgs(null);
    setImgBusy(false);
  }, [mv?.record.id]);
  // 开发阶段 相关改进：每页条数切换 → 回到第一页（页数与区间同步重算）
  React.useEffect(() => {
    setAttPage(0);
  }, [s.attPerPage]);

  // 相关改进：iframe 内链接点击（postMessage）+ 壳侧 on_navigation 兜底事件 → 确认框
  React.useEffect(() => {
    const onMsg = (e: MessageEvent) => {
      const d = e.data as { type?: string; url?: string } | null;
      if (d && d.type === "jmail-link" && typeof d.url === "string" && /^https?:\/\//i.test(d.url)) {
        setLinkDlg({ url: d.url, text: "", risky: false });
      }
    };
    window.addEventListener("message", onMsg);
    let unlisten: (() => void) | undefined;
    void onExternalNavBlocked((url) => {
      if (/^https?:\/\//i.test(url)) setLinkDlg({ url, text: "", risky: false });
    }).then((u) => {
      unlisten = u;
    });
    return () => {
      window.removeEventListener("message", onMsg);
      unlisten?.();
    };
  }, []);

  // 相关改进：打开邮件自动触发附件信息获取（联网；离线静默降级，不弹错）。
  // 已提取（表非空）或无附件标记不触发；按邮件一次（store 记忆防重复）。
  const autoAttId = mv?.record.id ?? null;
  const autoAttReady =
    autoAttId != null &&
    mv != null &&
    !s.messageLoading &&
    mv.record.hasAttachments &&
    mv.record.attachments.length === 0 &&
    !s.attAutoTried[autoAttId];
  React.useEffect(() => {
    if (!autoAttReady || autoAttId == null) return;
    s.markAttAutoTried(autoAttId);
    setAttFetching(true);
    void s.refreshAttachments(autoAttId, true).then((r) => {
      setAttFetching(false);
      if (r == null) setAttOffline(true);
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [autoAttReady, autoAttId]);

  // ── 开发阶段：远程图片（全部 hooks 位于条件 return 之前——React #310 hooks 数量
  // 一致性；mv 可空安全化，早 return 分支与有邮件分支 hooks 数相同）─────────
  const senderDomain = (extractAddress(mv?.record.fromText ?? "").split("@")[1] ?? "").toLowerCase();
  const safeHtmlCur = mv?.safeHtml ?? "";
  // 项目负责人 0.8.18 反馈：纯文本/无远程图片邮件不显示「显示图片」按钮与阻断提示条。
  const hasRemoteImg = shouldShowRemoteImageControls(safeHtmlCur);
  const domainAllowed = !!senderDomain && s.senderDomainAllowed(senderDomain);
  // 开发阶段 相关改进：追踪像素统计（hooks 前移区——条件 return 之前，React #310 纪律）
  const trackers = React.useMemo(() => countTrackers(safeHtmlCur), [safeHtmlCur]);
  const loadImages = React.useCallback(async () => {
    const cur = mv?.safeHtml ?? "";
    // 无被阻断的远程图片（纯文本 / 无图 HTML）：直接返回，不渲染任何“无图片”说明。
    if (!hasBlockedRemoteImages(cur)) return;
    setImgBusy(true);
    const html = await materializeRemoteImages(cur, async (u) => {
      try {
        const r = await api.fetchRemoteImage(u);
        return r.hash;
      } catch {
        return null;
      }
    });
    setHtmlImgs(html);
    setImgBusy(false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mv?.safeHtml]);
  // 白名单域自动加载（07 §13：按发件域 opt-in）
  React.useEffect(() => {
    if (hasRemoteImg && domainAllowed) void loadImages();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [hasRemoteImg, domainAllowed]);
  const whitelistDomain = async () => {
    if (!senderDomain) return;
    await s.allowSenderDomain(senderDomain);
    await loadImages();
  };

  // 2026-12-24：联合视图态判定（选择 + 当前可见列表 + 详情）——无有效选择/会话不在
  // 当前列表/详情不匹配时一律空态，不把旧详情当缓存命中继续展示。
  const readerView = resolveReaderView({
    selectedThreadId: s.selectedThreadId,
    message: mv,
    messageLoading: s.messageLoading,
    threads: s.threads,
  });
  if (readerView === "loading") {
    return (
      <article className="reader">
        <div className="empty-pane">
          <span className="spin" />
        </div>
      </article>
    );
  }
  if (readerView === "empty" || !mv) {
    return (
      <article className="reader">
        <div className="empty-pane">
          <div className="big">{t("reader.empty")}</div>
          <div>{t("reader.emptyHint")}</div>
          <div>
            <kbd>J</kbd>/<kbd>K</kbd> <kbd>Enter</kbd> <kbd>R</kbd> <kbd>Esc</kbd>
          </div>
        </div>
      </article>
    );
  }

  const m = mv.record;
  const seen = (m.flags & MsgFlags.SEEN) !== 0;
  const answered = (m.flags & MsgFlags.ANSWERED) !== 0;
  const thread = s.threads.find((x) => x.threadId === s.selectedThreadId);
  const htmlAllowed = !!s.htmlAllowedByMsg[m.id];
  // 开发阶段 P1-⑥：「始终以纯文本阅读」ON = 恒纯文本视图（HTML 确认/视图两态整体隐藏）
  const showHtml = htmlAllowed && mv.safeHtml != null && !s.plainTextRead;
  // 远程图片条仅在邮件确有被阻断远程图片时渲染；纯文本/无远程图片邮件整体不渲染
  //（HTML 版式槽仍按原逻辑保留，两者都无时连 .banner 容器也不占位）。
  const showHtmlSlot = showHtml || (mv.safeHtml != null && !s.plainTextRead);
  const showBanner = hasRemoteImg || showHtmlSlot;

  const openLink = async (url: string) => {
    // 07 §13：展示真实 URL → 用户确认 → 系统浏览器（壳侧仅放行 https）
    setLinkDlg(null);
    try {
      await api.openExternal(url);
    } catch (e) {
      s.showError(e);
    }
  };

  const anyRisky = (m.riskFlags & RiskFlags.LINK_TEXT_MISMATCH) !== 0 || mv.links.some((l) => l.risky);
  // 开发阶段 相关改进③：PGP 阅读编排——core 自动解密/签名核验投影（isEncrypted/pgpLocked/
  // pgpSignatureState）。locked = 口令保护私钥未解锁（密文不可读卡片 + 指引去
  // 设置→安全 PGP 管理卡解锁/导入）；签名徽章 valid/invalid/unknown 三态。
  const pgpLocked = m.pgpLocked === true;
  const sigState = m.pgpSignatureState ?? null;
  const atts = m.attachments;
  // 相关改进：附件总大小（各附件 size 之和，标题右侧展示）
  const attTotal = atts.reduce((acc, a) => acc + a.size, 0);
  // 开发阶段 相关改进：完整分页（每页条数 10/20/50 记忆 ui-config.json）
  const attPer = s.attPerPage;
  const attPages = Math.max(1, Math.ceil(atts.length / attPer));
  const pageClamped = Math.min(attPage, attPages - 1);
  const fromIdx = atts.length === 0 ? 0 : pageClamped * attPer + 1;
  const toIdx = Math.min(atts.length, (pageClamped + 1) * attPer);
  const pageAtts = atts.slice(pageClamped * attPer, (pageClamped + 1) * attPer);
  // 开发阶段 相关改进：批量选择/下载
  const multiMode = atts.length >= 2;
  const selN = atts.filter((a) => attSel.has(a.id)).length;
  const allSel = multiMode && selN === atts.length;
  const toggleSel = (id: number) => {
    const next = new Set(attSel);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    setAttSel(next);
  };
  const toggleAll = () => {
    setAttSel(allSel ? new Set() : new Set(atts.map((a) => a.id)));
  };
  // 相关改进：存量待补提取（有标记无行）+ 自动获取中/离线降级态
  const attPending = atts.length === 0 && m.hasAttachments;

  return (
    <article className="reader">
      <div className="head">
        <h2 className="subject">{m.subject || "(无主题)"}</h2>
        {/* §2.1-安全-反钓鱼：全部 risk_flags 位横幅 + 明细（与独立阅读窗 ReaderWindow 同源组件） */}
        <RiskBanner flags={m.riskFlags} variant="pane" />
        {/* 开发阶段 相关改进：Foxmail 式多行结构化信息区（标签列对齐）——
            发件人:（点击复制地址）/ 收件人:（>2 折叠+更多）/ 时间:（完整格式
            含星期与时钟图标）/ 大小:（与 total_size 同源）；tokens 变量驱动，
            暗色适配自动（相关改进 同机制）。 */}
        <div className="meta-grid">
          <div className="meta-row">
            <span className="meta-label">{t("reader.metaFrom")}</span>
            <span
              className="meta-value meta-copy"
              title={t("reader.copied")}
              onClick={() => {
                const addr = extractAddress(m.fromText);
                void navigator.clipboard
                  .writeText(addr)
                  .then(() => s.showToast("reader.copied"))
                  .catch(() => s.showToast("reader.copied"));
              }}
            >
              {m.fromText || "—"}
            </span>
          </div>
          <div className="meta-row">
            <span className="meta-label">{t("reader.metaTo")}</span>
            <span className="meta-value">
              <RecipientList recipients={m.recipients} />
            </span>
          </div>
          <div className="meta-row">
            <span className="meta-label">{t("reader.metaTime")}</span>
            <span className="meta-value">
              <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden style={{ verticalAlign: -1, marginRight: 4 }}>
                <circle cx="8" cy="8" r="6.2" fill="none" stroke="currentColor" strokeWidth="1.2" />
                <path d="M8 4.5V8l2.4 1.6" fill="none" stroke="currentColor" strokeWidth="1.2" strokeLinecap="round" />
              </svg>
              {fullTime(m.receivedAt)}
            </span>
          </div>
          <div className="meta-row">
            <span className="meta-label">{t("reader.metaSize")}</span>
            <span className="meta-value">{fmtSize(m.totalSize)}</span>
          </div>
          {(seen || answered || m.orphaned || (thread && thread.messageCount > 1)) && (
            <div className="meta-row meta-flags">
              <span className="meta-label" />
              <span className="meta-value">
                {seen ? "" : "🔵 未读 · "}
                {answered ? "↩ 已回复 · " : ""}
                {m.orphaned ? "历史版本 · " : ""}
                {thread && thread.messageCount > 1
                  ? t("reader.conversation", { n: thread.messageCount })
                  : ""}
              </span>
            </div>
          )}
        </div>
      </div>
      <div className="actions">
        <button onClick={() => s.setComposeTo(toReplyInit(m))}>↩ {t("reader.reply")}</button>
        <button onClick={() => s.setComposeTo(toForwardInit(m))}>➦ {t("reader.forward")}</button>
        {/* 相关改进⑦：HTML 版式条改入「远程内容已阻断」行内右侧
            （原 actions 行内位移除；省一行高度）——渲染见下方 .banner 内 */}
        {/* 开发阶段 相关改进：追踪像素标注（1x1 特征计数 > 0 时显示；最小版 = 阅读窗标注，
            独立统计入口列入报告遗留） */}
        {trackers.pixel > 0 && (
          <span className="chip tracker-chip" title={t("reader.trackersTip")}>
            ⚠ {t("reader.trackers", { n: trackers.pixel })}
          </span>
        )}
        {atts.length > 0 && (
          <span className="chip" title={atts.map((a) => `${a.filename} (${fmtSize(a.size)})`).join("\n")}>
            📎 {t("reader.attachments", { n: atts.length })}
          </span>
        )}
        {/* 相关改进：邮件总大小（原文按钮左侧；解码后总字节 = 正文 + 附件） */}
        <span className="msgsize" title={t("reader.msgSizeTip")}>
          {fmtSize(m.totalSize)}
        </span>
        <button className={s.rawView ? "" : "ghost"} onClick={() => s.setRawView(!s.rawView)}>
          {s.rawView ? t("reader.safeView") : t("reader.rawView")}
        </button>
      </div>
      {showBanner && (
        <div className="banner">
          {hasRemoteImg && (
            <>
              <span>🔒 {t("reader.imagesBlocked")}</span>
              <button disabled={imgBusy} onClick={() => void loadImages()}>
                {imgBusy ? <span className="spin spin-inline" /> : null}
                {t("reader.showImages")}
              </button>
              {senderDomain && !domainAllowed && (
                <button onClick={() => void whitelistDomain()}>{t("reader.imgWhitelist")}</button>
              )}
              {domainAllowed && <span className="muted">· {t("reader.imgAutoOn")}</span>}
            </>
          )}
          {/* 相关改进⑦：HTML 版式条行内右侧（此邮件含 HTML 版式 + 显示按钮；
              已显示态 = 🛡 提示 + 返回纯文本；始终纯文本态/纯文本邮件 = 不渲染） */}
          {showHtmlSlot && (
            <span className="banner-html-slot">
              {showHtml ? (
                <>
                  <span className="html-inline-note">🛡 {t("reader.htmlOnNote")}</span>
                  <button className="ghost" onClick={() => s.disallowHtml(m.id)}>
                    {t("reader.backToPlain")}
                  </button>
                </>
              ) : (
                <>
                  <span className="muted html-inline-text">{t("reader.htmlOffer")}</span>
                  <button onClick={() => setHtmlWarn(true)}>{t("reader.showHtml")}</button>
                </>
              )}
            </span>
          )}
        </div>
      )}
      {s.rawView ? (
        <pre className="rawpre">{m.bodyText}</pre>
      ) : pgpLocked ? (
        <>
          {/* 开发阶段 相关改进③：口令保护私钥未解锁——密文卡片 + 指引（不渲染正文） */}
          <div className="pgp-locked" role="status">
            <div className="pgp-locked-icon">🔐</div>
            <div className="pgp-locked-title">{t("pgp.lockedTitle")}</div>
            <div className="muted">{t("pgp.lockedBody")}</div>
            <button className="primary" style={{ marginTop: 10 }} onClick={() => s.setView("settings")}>
              {t("pgp.lockedGoSettings")}
            </button>
          </div>
          {sigState && (
            <div className="pgp-badge">
              ⚑ {t(`pgp.sig.${sigState}`)}
            </div>
          )}
        </>
      ) : (
        <>
          {/* 开发阶段 相关改进③：签名徽章（解密成功/明文签名核验后 core 投影） */}
          {sigState && (
            <div className={`pgp-badge pgp-${sigState}`}>
              ⚑ {t(`pgp.sig.${sigState}`)}
              {m.isEncrypted ? ` · 🔐 ${t("pgp.encryptedBadge")}` : ""}
            </div>
          )}
          {/* 相关改进（lead 细化）：HTML 邮件默认纯文本 + 「显示 HTML」确认切换；
              相关改进⑨：版式条已移至按钮行（此处只保留视图本体） */}
          {showHtml ? (
            <>
              <div className="iframe-wrap">
                <iframe
                  className="sandbox"
                  sandbox={SANDBOX_ATTR}
                  title="mail body"
                  srcDoc={safeDocPrefix(s.theme) + rewriteAnchorHref(htmlImgs ?? mv.safeHtml ?? "")}
                  referrerPolicy="no-referrer"
                />
              </div>
            </>
          ) : (
            <>
              <div className="iframe-wrap">
                <iframe
                  className="sandbox"
                  sandbox={SANDBOX_ATTR}
                  title="mail body"
                  srcDoc={withLinkIntercept(mv.plainHtml, s.theme)}
                  referrerPolicy="no-referrer"
                />
              </div>
            </>
          )}
          {/* 相关改进：附件行内链接与清单链接共用确认框；清单折叠为小字入口 */}
          {mv.links.length > 0 && (
            <div className="links links-collapsed">
              <button className="links-toggle" onClick={() => setLinksOpen(!linksOpen)}>
                {linksOpen ? "▾" : "▸"} {t("reader.linkCount", { n: mv.links.length })}
                {anyRisky ? " ⚠" : ""}
              </button>
              {linksOpen && (
                <div className="linkrows">
                  {mv.links.map((l) => (
                    <div key={l.url} className="linkrow">
                      <span className={l.risky ? "url url-risky" : "url"} title={l.url}>
                        {l.risky ? "⚠ " : ""}
                        {l.text ? `${l.text} → ` : ""}
                        {l.url}
                      </span>
                      <button onClick={() => setLinkDlg(l)}>{t("reader.open")}</button>
                    </div>
                  ))}
                  <div className="muted links-note">{t("reader.linksFooterNote")}</div>
                </div>
              )}
            </div>
          )}
        </>
      )}
      {/* 开发阶段：附件区（正文下方；可滚动 + 分页 + 总数标题） */}
      {atts.length > 0 && (
        <div className="att-section">
          <div className="att-title-row">
            {/* 开发阶段 相关改进：全选框（附件 ≥2 时）+ 批量下载 + 整体进度 */}
            {multiMode && (
              <>
                <input
                  type="checkbox"
                  className="att-check"
                  checked={allSel}
                  ref={(el) => {
                    if (el) el.indeterminate = selN > 0 && selN < atts.length;
                  }}
                  onChange={toggleAll}
                  title={t("reader.attSelectAll")}
                />
                <button
                  className="att-dl att-batch"
                  disabled={selN === 0 || batchDl != null}
                  onClick={() =>
                    void batchDownload(
                      m.id,
                      atts,
                      attSel,
                      setBatchDl,
                      () => {
                        setAttSel(new Set());
                        s.showToast("reader.attBatchDone");
                      },
                      (e) => s.showError(e),
                    )
                  }
                >
                  {batchDl
                    ? t("reader.attBatchProgress", { done: batchDl.done, total: batchDl.total })
                    : t("reader.attBatchDownload", { n: selN })}
                </button>
              </>
            )}
            <span className="att-title">{t("reader.attTitle", { n: atts.length })}</span>
            <span className="flex1" />
            {/* 相关改进：附件总大小（标题右侧） */}
            <span className="att-title att-total">{fmtSize(attTotal)}</span>
          </div>
          <div className="att-list">
            {pageAtts.map((a) => (
              <AttachmentRow
                key={a.id}
                att={a}
                checked={attSel.has(a.id)}
                multiMode={multiMode}
                onToggle={toggleSel}
              />
            ))}
          </div>
          {/* 开发阶段 相关改进 → 开发阶段 共享 PagerBar（统一三要素；有附件即显示） */}
          <PagerBar
            pageZeroBased={pageClamped}
            pages={attPages}
            total={atts.length}
            from={fromIdx}
            to={toIdx}
            onPage={(p) => setAttPage(p)}
            perPage={attPer}
            perOptions={ATT_PER_PAGE_OPTIONS}
            onPerPage={(n) => void s.setAttPerPage(n)}
            showingKey="reader.attShowing"
            perLabelKey="reader.attPerPageLabel"
            perUnitKey="reader.attPerPageUnit"
          />
        </div>
      )}
      {/* 相关改进：存量邮件附件自动获取（打开即触发；离线降级 + 手动「刷新」） */}
      {attPending && (
        <div className="att-section att-pending">
          {attFetching ? (
            <>
              <span className="spin spin-inline" />
              <span className="muted">{t("reader.attAutoFetching")}</span>
            </>
          ) : attOffline ? (
            <>
              <span className="muted">📴 {t("reader.attOfflineFlag")}</span>
              <button className="att-dl" onClick={() => {
                setAttFetching(true);
                void s.refreshAttachments(m.id, true).then((r) => {
                  setAttFetching(false);
                  if (r == null) setAttOffline(true);
                });
              }}>
                {t("reader.attRefresh")}
              </button>
            </>
          ) : (
            <span className="muted">{t("reader.attFetchInfo")}</span>
          )}
        </div>
      )}
      <div className="statusbar" style={{ borderTop: "none" }}>
        <span className="grow">{t("reader.shortcutHint")}</span>
      </div>
      {linkDlg && (
        <LinkConfirmDialog
          link={linkDlg}
          anyRisky={anyRisky}
          onCancel={() => setLinkDlg(null)}
          onOpen={() => void openLink(linkDlg.url)}
        />
      )}
      {htmlWarn && (
        <HtmlWarnDialog
          onKeepPlain={() => setHtmlWarn(false)}
          onShowHtml={() => {
            s.allowHtml(m.id);
            setHtmlWarn(false);
          }}
        />
      )}
    </article>
  );
}
