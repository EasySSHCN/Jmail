/**
 * 阅读窗格（medium 双栏右窗格 / lg 三栏右列 / compact 推栈阅读页复用，docs/10 §3/§4 #8）。
 * 开发阶段 开发阶段 接真数据：listThreadMessages → MessageDto[] 堆叠渲染（最新在下简化为线性卡列）。
 * 正文双通道（docs/10 §7-1 禁用清单全开 + 06 §8）：
 *   - safeHtml 存在 → Web 组件经 WebviewController.loadData 注入正文（src 仅初始 about:blank；javaScriptAccess(false)/fileAccess(false)/domStorageAccess(false)/
 *     databaseAccess(false)/onlineImageAccess(false)/mixedMode(None)/onLoadIntercept 拦外链——
 *     原始 HTML 不出 FFI 面（v0.1u 净化语义），远程图片默认不加载（§4-19，"显示图片"随 开发阶段+）。
 *   - 否则 body_text 纯文本渲染（16px/行距 1.6 口径）。
 * 空态：品牌 logo 灰阶 + 「选择一封邮件阅读」。
 */


import { hilog } from '@kit.PerformanceAnalysisKit';
import { webview } from '@kit.ArkWeb';

import { JmailRepository } from '../commons/core/JmailRepository';
import { AttachmentDto, MessageDto } from '../commons/core/JmailDtos';
import { shouldBlockDocNavigation } from '../commons/reader/ReaderHtmlLogic';

// ArkUI `Text.lineHeight()` 参数是 fp 绝对值，禁倍率（相关改进 根因）：
// 0.8.11 Android Compose 修复的 lineHeight=1.6（合法倍率）移植到 ArkTS 后行高仅 1.6fp，
// 多行正文逐行叠画成"乱码块"。修复：按字号 16fp × 1.6 = 26fp 落绝对值常量。
const BODY_FONT_SIZE: number = 16;    // 与 float.json reader_body_size=16.0 对齐
const BODY_LINE_HEIGHT: number = 26;  // ArkUI lineHeight 为 fp 绝对值，禁倍率；= BODY_FONT_SIZE × 1.6

// ── 反钓鱼风险位（H2 / 相关改进）──────────────────────────────────────
// 位定义与 core/crates/jmail-mail/src/lib.rs:16-26 `pub mod risk` 逐位一致：
//   SPOOFED_DISPLAY=1<<0（显示名仿冒/域名仿冒/punycode 域）
//   REPLYTO_MISMATCH=1<<1  AUTH_RESULTS_FAIL=1<<2  LINK_TEXT_MISMATCH=1<<3
//   DANGEROUS_ATTACHMENT=1<<4
const RISK_SPOOFED_DISPLAY: number = 1 << 0;
const RISK_REPLYTO_MISMATCH: number = 1 << 1;
const RISK_AUTH_RESULTS_FAIL: number = 1 << 2;
const RISK_LINK_TEXT_MISMATCH: number = 1 << 3;
const RISK_DANGEROUS_ATTACHMENT: number = 1 << 4;
const RISK_KNOWN_MASK: number = 0x1f;

/** 风险三档（高=危险附件/域名仿冒；中=仿冒提示/认证失败/链接不符；低=仅未知提示位）。 */
const RISK_LEVEL_HIGH: string = 'high';
const RISK_LEVEL_MEDIUM: string = 'medium';
const RISK_LEVEL_LOW: string = 'low';

/** 命中项（位 → 四语文案 key；渲染成横幅内可展开列表）。 */
class RiskHit {
  bit: number = 0;
  label: Resource;

  constructor(bit: number, label: Resource) {
    this.bit = bit;
    this.label = label;
  }
}

/**
 * 反钓鱼横幅（三态 + 可展开命中项）。
 *
 * 聚合口径（需求 H2）：
 *   高：DANGEROUS_ATTACHMENT 或 SPOOFED_DISPLAY → danger 色 +「危险」
 *   中：REPLYTO_MISMATCH / AUTH_RESULTS_FAIL / LINK_TEXT_MISMATCH → warning 色 +「可疑」
 *   低：仅其它（未知）提示位 → 次要色 +「提示」
 *   0：整块不渲染（宿主判断）
 */
@ComponentV2
export struct RiskBanner {
  @Param flags: number = 0;
  @Local expanded: boolean = false;

  private resStr(res: Resource): string {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return '';
    }
    try {
      return ctx.resourceManager.getStringSync(res.id);
    } catch (err) {
      hilog.warn(0x0000, 'RiskBanner', 'getStringSync failed: %{public}s', JSON.stringify(err));
      return '';
    }
  }

  private levelOf(): string {
    if ((this.flags & (RISK_DANGEROUS_ATTACHMENT | RISK_SPOOFED_DISPLAY)) !== 0) {
      return RISK_LEVEL_HIGH;
    }
    if ((this.flags & (RISK_REPLYTO_MISMATCH | RISK_AUTH_RESULTS_FAIL
      | RISK_LINK_TEXT_MISMATCH)) !== 0) {
      return RISK_LEVEL_MEDIUM;
    }
    return this.flags !== 0 ? RISK_LEVEL_LOW : '';
  }

  private levelLabel(): ResourceStr {
    const lv = this.levelOf();
    if (lv === RISK_LEVEL_HIGH) {
      return $r('app.string.read_risk_level_high');
    }
    if (lv === RISK_LEVEL_MEDIUM) {
      return $r('app.string.read_risk_level_medium');
    }
    return $r('app.string.read_risk_level_low');
  }

  private levelColor(): ResourceStr {
    const lv = this.levelOf();
    if (lv === RISK_LEVEL_HIGH) {
      return $r('app.color.c_danger');
    }
    if (lv === RISK_LEVEL_MEDIUM) {
      return $r('app.color.c_warning');
    }
    return $r('app.color.c_text_secondary');
  }

  /** 命中项清单（按位展开；未知位归一条「其它提示」）。 */
  private hits(): RiskHit[] {
    const out: RiskHit[] = [];
    if ((this.flags & RISK_SPOOFED_DISPLAY) !== 0) {
      out.push(new RiskHit(RISK_SPOOFED_DISPLAY, $r('app.string.read_risk_item_display')));
    }
    if ((this.flags & RISK_REPLYTO_MISMATCH) !== 0) {
      out.push(new RiskHit(RISK_REPLYTO_MISMATCH, $r('app.string.read_risk_item_replyto')));
    }
    if ((this.flags & RISK_AUTH_RESULTS_FAIL) !== 0) {
      out.push(new RiskHit(RISK_AUTH_RESULTS_FAIL, $r('app.string.read_risk_item_auth')));
    }
    if ((this.flags & RISK_LINK_TEXT_MISMATCH) !== 0) {
      out.push(new RiskHit(RISK_LINK_TEXT_MISMATCH, $r('app.string.read_risk_item_link')));
    }
    if ((this.flags & RISK_DANGEROUS_ATTACHMENT) !== 0) {
      out.push(new RiskHit(RISK_DANGEROUS_ATTACHMENT, $r('app.string.read_risk_item_attach')));
    }
    if ((this.flags & ~RISK_KNOWN_MASK) !== 0) {
      out.push(new RiskHit(-1, $r('app.string.read_risk_item_other')));
    }
    return out;
  }

  build() {
    Column({ space: 4 }) {
      Row({ space: 8 }) {
        Text(this.levelLabel())
          .fontSize(12)
          .fontWeight(600)
          .fontColor(this.levelColor())
          .flexShrink(0)
        Text($r('app.string.read_risk_banner'))
          .fontSize(12)
          .fontColor($r('app.color.c_text'))
          .layoutWeight(1)
          .maxLines(this.expanded ? 3 : 1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
        Text(this.expanded ? '▴' : '▾')
          .fontSize(12)
          .fontColor(this.levelColor())
          .flexShrink(0)
      }
      .width('100%')

      if (this.expanded) {
        ForEach(this.hits(), (hit: RiskHit) => {
          Text(`· ${this.resStr(hit.label)}`)
            .fontSize(12)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
        }, (hit: RiskHit) => `risk-${hit.bit}`)
      }
    }
    .width('100%')
    .padding({ left: 10, right: 10, top: 6, bottom: 6 })
    .borderRadius($r('app.float.r_md'))
    .backgroundColor($r('app.color.c_surface_alt'))
    .border({ width: 1, color: this.levelColor() })
    .onClick(() => {
      this.expanded = !this.expanded;
    })
  }
}

/** 附件大小格式化（B/KB/MB）。 */
export function formatBytes(n: number): string {
  if (n <= 0) {
    return '0 B';
  }
  if (n < 1024) {
    return `${n} B`;
  }
  if (n < 1024 * 1024) {
    return `${(n / 1024).toFixed(1)} KB`;
  }
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}

/** 时间格式化：HH:mm（今天）/ MM-dd（今年）/ yyyy-MM-dd。 */
export function formatMailTime(epochMs: number): string {
  if (epochMs <= 0) {
    return '';
  }
  const d = new Date(epochMs);
  const now = new Date();
  const hm = `${d.getHours().toString().padStart(2, '0')}:${d.getMinutes().toString().padStart(2, '0')}`;
  if (d.getFullYear() === now.getFullYear()) {
    if (d.toDateString() === now.toDateString()) {
      return hm;
    }
    return `${(d.getMonth() + 1).toString().padStart(2, '0')}-${d.getDate().toString().padStart(2, '0')}`;
  }
  return `${d.getFullYear()}-${(d.getMonth() + 1).toString().padStart(2, '0')}-${d.getDate().toString().padStart(2, '0')}`;
}

/**
 * 邮件正文渲染器（禁 JS Web / 纯文本双通道）。
 * 单封渲染；堆叠列表由 MailThreadView 编排。
 *
 * 远程图片（docs/10 §4 #19 / §7-1）：
 *   - 默认**全部拦截**：Web 组件 onlineImageAccess(false) + HTML 里 http(s) 图片改写成
 *     `jmail-blocked://` 占位（不出网、不渲染）；
 *   - 用户点「显示图片」后（会话内记忆）：逐张经核心代理 `fetchRemoteImage(url)` 取字节
 *     （core 侧限 http/https、≤10MB、15s），内联成 `data:` URI 后重建文档。
 *   - 说明：ArkUI 的 onInterceptRequest 必须**同步**返回响应，无法 await NAPI Promise，
 *     因此不用拦截回调而是「重写 HTML + data: 内联」——效果等价于本地响应，且同样只在
 *     放行后取图。
 */
@ComponentV2
export struct MailBodyView {
  @Param message: MessageDto | null = null;
  /** 会话级「显示图片」开关（宿主记住，默认 false = 全拦）。 */
  @Param allowImages: boolean = false;
  @Local docHtml: string = '';
  private controller: webview.WebviewController = new webview.WebviewController();
  /** Web 控制器已绑定（只有 onControllerAttached 之后才允许调用 loadData）。 */
  private controllerAttached: boolean = false;
  /** 初始 about:blank 已结束：等首帧 onPageEnd 后再 loadData，避免被初始导航覆盖。 */
  private initialPageReady: boolean = false;
  /** 主文档加载失败回落纯文本（子资源错误不触发）。 */
  @Local fallbackToText: boolean = false;
  @Local imagesBusy: boolean = false;
  @Local imageError: string = '';

  /** 图片加载世代：切换邮件/关闭图片后丢弃在途 loadImages 的收尾重载。 */
  private loadGen: number = 0;

  /** url → data: URI（放行后经核心代理填充）。 */
  private imageCache: Map<string, string> = new Map<string, string>();

  aboutToAppear(): void {
    this.applyDoc(this.composeDoc(false));
    if (this.allowImages) {
      this.loadImages();
    }
  }

  @Monitor('allowImages')
  onAllowImagesChanged(): void {
    if (this.allowImages) {
      this.loadImages();
    } else {
      this.loadGen++;
      this.imagesBusy = false;
      this.imageCache.clear();
      this.applyDoc(this.composeDoc(false));
    }
  }

  @Monitor('message')
  onMessageChanged(): void {
    this.loadGen++;
    this.imagesBusy = false;
    this.imageCache.clear();
    this.imageError = '';
    this.applyDoc(this.composeDoc(this.allowImages));
    if (this.allowImages) {
      this.loadImages();
    }
  }

  /** 统一文档入口：更新 docHtml（并清回落标志），控制器绑定后立即重载。 */
  private applyDoc(html: string): void {
    this.docHtml = html;
    this.fallbackToText = false;
    this.loadDoc();
  }

  /**
   * 通过 WebviewController.loadData 注入 HTML 原文。
   * Web({ src }) 只接受资源地址（URL），直接把 HTML 原文塞进 src 会加载不到文档。
   * baseUrl 用 'data'，使主文档 URL 落在 onLoadIntercept 放行的 data: 协议内。
   */
  private loadDoc(): void {
    if (!this.controllerAttached || this.docHtml === '') {
      return;
    }
    try {
      this.controller.loadData(this.docHtml, 'text/html', 'UTF-8', 'data');
    } catch (e) {
      hilog.warn(0x0000, 'MailBodyView', 'loadData failed: %{public}s', (e as Error).message);
      this.fallbackToText = true;
      this.controllerAttached = false;
      this.initialPageReady = false;
    }
  }

  /** 从 safeHtml 抽出远程图片 URL（src / data-jurl 两种来源）。 */
  private imageUrls(): string[] {
    const html = this.message?.safeHtml ?? '';
    const out: string[] = [];
    const patterns: RegExp[] = [/src="(https?:\/\/[^"]+)"/g, /data-jurl="(https?:\/\/[^"]+)"/g];
    for (const re of patterns) {
      let m: RegExpExecArray | null = re.exec(html);
      while (m !== null) {
        if (out.indexOf(m[1]) < 0) {
          out.push(m[1]);
        }
        m = re.exec(html);
      }
    }
    return out;
  }

  /** 组文档：withImages=false 时把所有远程图片替换为阻断占位；true 时用已缓存 data: 内联。 */
  private composeDoc(withImages: boolean): string {
    let body = this.message?.safeHtml ?? '';
    const urls = this.imageUrls();
    for (const url of urls) {
      const cached = this.imageCache.get(url);
      let replacement = 'jmail-blocked://image';
      if (withImages && cached !== undefined) {
        replacement = cached;
      }
      body = body.split(`src="${url}"`).join(`src="${replacement}"`);
      body = body.split(`data-jurl="${url}"`).join(`data-jurl="${replacement}"`);
    }
    return `<!DOCTYPE html><html><head><meta name="viewport" content="width=device-width,initial-scale=1">` +
      `<style>body{margin:0;padding:16px;font-size:16px;line-height:1.6;word-break:break-word;}` +
      `img{max-width:100%}</style></head><body>${body}</body></html>`;
  }

  /** 逐张经核心代理取图（失败只留痕 + 页内提示，不阻塞正文）。 */
  private async loadImages(): Promise<void> {
    const gen = ++this.loadGen;
    const urls = this.imageUrls();
    if (urls.length === 0) {
      this.imagesBusy = false;
      this.applyDoc(this.composeDoc(false));
      return;
    }
    this.imagesBusy = true;
    this.imageError = '';
    let failed = 0;
    for (const url of urls) {
      if (this.imageCache.has(url)) {
        continue;
      }
      try {
        const b64 = await JmailRepository.fetchRemoteImage(url);
        if (gen !== this.loadGen) {
          return;
        }
        if (b64 !== '') {
          this.imageCache.set(url, `data:image/*;base64,${b64}`);
        }
      } catch (e) {
        if (gen !== this.loadGen) {
          return;
        }
        failed++;
        hilog.warn(0x0000, 'MailBodyView', 'fetchRemoteImage failed: %{public}s', (e as Error).message);
      }
    }
    if (gen !== this.loadGen) {
      return;
    }
    this.imagesBusy = false;
    if (failed > 0) {
      this.imageError = `${failed}`;
    }
    this.applyDoc(this.composeDoc(true));
  }

  build() {
    Column() {
      if (this.message !== null && this.message.safeHtml !== null && this.message.safeHtml !== ''
        && !this.fallbackToText) {
        if (this.imagesBusy) {
          Row({ space: 6 }) {
            LoadingProgress()
              .width(14)
              .height(14)
              .color($r('app.color.c_primary'))
            Text($r('app.string.read_images_loading'))
              .fontSize(12)
              .fontColor($r('app.color.c_text_secondary'))
          }
          .width('100%')
          .padding({ left: $r('app.float.mobile_gutter_edge'), top: 4, bottom: 4 })
        } else if (this.imageError !== '') {
          Text(`${this.imageError} ${this.resStr($r('app.string.read_images_partial'))}`)
            .fontSize(12)
            .fontColor($r('app.color.c_warning'))
            .width('100%')
            .padding({ left: $r('app.float.mobile_gutter_edge'), top: 4, bottom: 4 })
        }
        // docs/10 §7-1 禁用清单：javaScriptAccess(false) 等属性链 + onLoadIntercept 拦外链
        // 相关改进（项目负责人 0.8.22 实测「聚合展开内嵌小页、正文不完整」）：Web 改
        // SYNC_RENDER + FIT_CONTENT 自适应内容高度——去掉固定视口高度，正文完整展开、
        // 由外层 List 统一滚动，不再是内嵌小页（华为官方口径：FIT_CONTENT 需配 SYNC_RENDER
        // 规避 ASYNC_RENDER 7680px 视口上限）。
        Web({ src: 'about:blank', controller: this.controller, renderMode: RenderMode.SYNC_RENDER })
          .javaScriptAccess(false)
          .fileAccess(false)
          .databaseAccess(false)
          .domStorageAccess(false)
          .onlineImageAccess(false)
          .mixedMode(MixedMode.None)
          .onControllerAttached(() => {
            // 控制器绑定成功后才允许调用 Web API；初始文档等 about:blank 首帧结束再加载
            this.controllerAttached = true;
          })
          .onPageEnd(() => {
            // 初始 about:blank 加载完成后注入正文；后续切邮件/图片重载走 applyDoc→loadDoc
            if (!this.initialPageReady) {
              this.initialPageReady = true;
              this.loadDoc();
            }
          })
          .onLoadIntercept((event) => {
            // 仅放行本文档（about:blank 占位 / data: 内联文档）；外链等一律拦截
            return shouldBlockDocNavigation(event.data.getRequestUrl());
          })
          .onErrorReceive((event) => {
            // 仅主文档加载失败回落纯文本；图片等子资源错误不触发，避免正文被误伤
            if (!event.request.isMainFrame()) {
              return;
            }
            hilog.warn(0x0000, 'MailBodyView', 'html main frame load failed: %{public}s',
              event.error.getErrorInfo());
            this.fallbackToText = true;
            this.controllerAttached = false;
            this.initialPageReady = false;
          })
          .width('100%')
          .layoutMode(WebLayoutMode.FIT_CONTENT)
          .backgroundColor($r('app.color.c_surface'))
      } else if (this.message !== null) {
        // 相关改进：纯文本正文去掉内嵌 Scroll 固定高容器，直接自适应高度展开，
        // 完整渲染（外层 List 统一滚动）；行高口径不变（BODY_LINE_HEIGHT fp 绝对值）。
        Text(this.message.pgpBodyText !== null ? this.message.pgpBodyText : this.message.bodyText)
          .fontSize($r('app.float.reader_body_size'))
          .lineHeight(BODY_LINE_HEIGHT) // fp 绝对值（=字号×1.6），禁倍率字面量
          .fontColor($r('app.color.c_text'))
          .width('100%')
          .padding({
            left: $r('app.float.mobile_gutter_edge'),
            right: $r('app.float.mobile_gutter_edge'),
            top: 12,
            bottom: 24
          })
      } else {
        Column({ space: 12 }) {
          Image($r('app.media.icon'))
            .width(72)
            .height(72)
            .opacity(0.35)
          Text($r('app.string.read_pane_empty'))
            .fontSize(14)
            .fontColor($r('app.color.c_text_secondary'))
        }
        .width('100%')
        .justifyContent(FlexAlign.Center)
        .backgroundColor($r('app.color.c_bg'))
      }
    }
    .width('100%')
  }

  private resStr(res: Resource): string {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return '';
    }
    try {
      return ctx.resourceManager.getStringSync(res.id);
    } catch (err) {
      hilog.warn(0x0000, 'ResStr', 'getStringSync failed: %{public}s', JSON.stringify(err));
      return '';
    }
  }
}

/** 邮件卡头 Builder（发件人 600 + 时间 xs 灰 + 附件标记；@Builder 内联零组件机制）。 */
@Builder
function mailCardHeader(m: MessageDto) {
  Row({ space: 8 }) {
    Text(m.fromText)
      .fontSize(14)
      .fontWeight(600)
      .fontColor($r('app.color.c_text'))
      .layoutWeight(1)
      .maxLines(1)
      .textOverflow({ overflow: TextOverflow.Ellipsis })
    if (m.hasAttachments) {
      Text('📎')
        .fontSize(12)
    }
    Text(formatMailTime(m.sentAt ?? m.receivedAt))
      .fontSize(12)
      .fontColor($r('app.color.c_text_secondary'))
  }
  .width('100%')
}
/** 会话阅读视图：邮件卡堆叠（时间正序，最新在下——01 §3.2 口径）+ 每卡正文。 */
@ComponentV2
export struct MailThreadView {
  @Param messages: MessageDto[] = [];
  @Param subject: string = '';
  /** 会话级「显示图片」记忆（宿主维护；默认 false = 全部拦截）。 */
  @Param allowImages: boolean = false;
  /** 附件点击（宿主负责下载/打开或给出不可用提示）。 */
  @Param onAttachmentTap: (m: MessageDto, a: AttachmentDto) => void =
    (m: MessageDto, a: AttachmentDto) => {
    };

  /** 资源字符串解析（模板串插值专用，防止 [object Object] 直出）。 */
  private resStr(res: Resource): string {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return '';
    }
    try {
      return ctx.resourceManager.getStringSync(res.id);
    } catch (err) {
      // 资源读取失败（resId 非法等）：绝不抛给 UI，留痕后回空串
      hilog.warn(0x0000, 'ResStr', 'getStringSync failed: %{public}s', JSON.stringify(err));
      return '';
    }
  }

  build() {
    Column() {
      if (this.subject !== '') {
        // 相关改进：标题区（主题）底色 = c_surface_alt，与正文区（c_surface / c_bg）
        // 区分；色值全部取 design/tokens.json 既有层级 token，零新色值。
        Column() {
          Text(this.subject)
            .fontSize(18)
            .fontWeight(600)
            .fontColor($r('app.color.c_text'))
            .width('100%')
            .maxLines(2)
            .textOverflow({ overflow: TextOverflow.Ellipsis })
        }
        .width('100%')
        .backgroundColor($r('app.color.c_surface_alt'))
        .padding({
          left: $r('app.float.mobile_gutter_edge'),
          right: $r('app.float.mobile_gutter_edge'),
          top: 12,
          bottom: 12
        })
        Divider()
          .color($r('app.color.c_border'))
          .strokeWidth(1)
          .margin({ top: 0 })
      }
      if (this.messages.length === 0) {
        Column({ space: 12 }) {
          Image($r('app.media.icon'))
            .width(72)
            .height(72)
            .opacity(0.35)
          Text($r('app.string.read_pane_empty'))
            .fontSize(14)
            .fontColor($r('app.color.c_text_secondary'))
        }
        .width('100%')
        .layoutWeight(1)
        .justifyContent(FlexAlign.Center)
        .backgroundColor($r('app.color.c_bg'))
      } else {
        List({ space: 8 }) {
          ForEach(this.messages, (m: MessageDto) => {
            ListItem() {
              Column() {
                // 相关改进：来信人/时间头部块底色 = c_surface_alt（与正文区 c_surface 区分）
                Column({ space: 8 }) {
                  mailCardHeader(m)
                  if (m.riskFlags !== 0) {
                    // 反钓鱼横幅三态（H2 / 相关改进）：按 riskFlags 位聚合 高/中/低，
                    // 横幅内可点开展开具体命中项列表（旧实现二态单横幅、无级别、无明细）
                    RiskBanner({ flags: m.riskFlags })
                  }
                }
                .width('100%')
                .backgroundColor($r('app.color.c_surface_alt'))
                .padding({
                  left: $r('app.float.mobile_gutter_edge'),
                  right: $r('app.float.mobile_gutter_edge'),
                  top: 10,
                  bottom: 10
                })
                if (m.attachments.length > 0) {
                  // 附件条（docs/10 §4 #15）：文件名 + 大小，点击走宿主下载/打开动线
                  Text(`${this.resStr($r('app.string.read_attachments_prefix'))} ${m.attachments.length}`)
                    .fontSize(12)
                    .fontColor($r('app.color.c_text_secondary'))
                    .padding({ left: $r('app.float.mobile_gutter_edge'), top: 6 })
                  // 附件条（docs/10 §4 #15）：文件名 + 大小，横向滑动，点击走宿主下载/打开动线
                  Scroll() {
                    Row({ space: 6 }) {
                      ForEach(m.attachments, (a: AttachmentDto) => {
                        Text(`${a.filename} · ${formatBytes(a.size)}`)
                          .fontSize(12)
                          .fontColor($r('app.color.c_primary'))
                          .backgroundColor($r('app.color.c_surface_alt'))
                          .borderRadius($r('app.float.r_pill'))
                          .height(24)
                          .padding({ left: 8, right: 8 })
                          .maxLines(1)
                          .onClick(() => this.onAttachmentTap(m, a))
                      }, (a: AttachmentDto) => `att-${m.id}-${a.id}`)
                    }
                  }
                  .scrollable(ScrollDirection.Horizontal)
                  .scrollBar(BarState.Off)
                  .width('100%')
                }
                // 相关改进：正文不再固定高度（estimateBodyHeight 钳 120~600/320 造成
                // 内嵌小页截断），MailBodyView 自适应内容高度完整展开，外层 List 统一滚动。
                MailBodyView({ message: m, allowImages: this.allowImages })
              }
              .width('100%')
              .backgroundColor($r('app.color.c_surface'))
              .borderRadius($r('app.float.r_lg'))
            }
          }, (m: MessageDto) => `msg-${m.id}`)
        }
        .width('100%')
        .layoutWeight(1)
        .backgroundColor($r('app.color.c_bg'))
      }
    }
    .width('100%')
    .height('100%')
    .backgroundColor($r('app.color.c_bg'))
  }
}

/**
 * 纯文本/HTML 正文卡片估高（纯函数，供单测；相关改进 联动）。
 * 纯文本行距与渲染常量 BODY_LINE_HEIGHT=26fp（=字号16fp×1.6）一致：
 *   每行约 40 字 → 行数 = floor(len/40)，行高 26，基础高度 120，区间钳 120~600。
 */
export function estimateBodyHeight(len: number, isHtml: boolean): number {
  if (isHtml) {
    return 320;
  }
  const h = Math.min(600, 120 + Math.floor(len / 40) * 26);
  return Math.max(120, h);
}

