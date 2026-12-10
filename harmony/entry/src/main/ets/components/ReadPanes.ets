/**
 * 阅读窗格（medium 双栏右窗格 / lg 三栏右列 / compact 推栈阅读页复用，docs/10 §3/§4 #8）。
 * M3 W1~W2 接真数据：listThreadMessages → MessageDto[] 堆叠渲染（最新在下简化为线性卡列）。
 * 正文双通道（docs/10 §7-1 禁用清单全开 + 06 §8）：
 *   - safeHtml 存在 → Web 组件渲染（javaScriptAccess(false)/fileAccess(false)/domStorageAccess(false)/
 *     databaseAccess(false)/onlineImageAccess(false)/mixedMode(None)/onLoadIntercept 拦外链——
 *     原始 HTML 不出 FFI 面（v0.1u 净化语义），远程图片默认不加载（§4-19，"显示图片"随 W3+）。
 *   - 否则 body_text 纯文本渲染（16px/行距 1.6 口径）。
 * 空态：品牌 logo 灰阶 + 「选择一封邮件阅读」。
 */

import { webview } from '@kit.ArkWeb';
import { MessageDto } from '../commons/core/JmailDtos';

const BODY_LINE_HEIGHT: number = 1.6;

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
 */
@ComponentV2
export struct MailBodyView {
  @Param message: MessageDto | null = null;

  private controller: webview.WebviewController = new webview.WebviewController();

  /** safeHtml 包一层极简排版壳（白名单净化后的正文 HTML；无脚本无外联样式）。 */
  private htmlDoc(): string {
    const body = this.message?.safeHtml ?? '';
    return `<!DOCTYPE html><html><head><meta name="viewport" content="width=device-width,initial-scale=1">` +
      `<style>body{margin:0;padding:16px;font-size:16px;line-height:1.6;word-break:break-word;}` +
      `img{max-width:100%}</style></head><body>${body}</body></html>`;
  }

  build() {
    Column() {
      if (this.message !== null && this.message.safeHtml !== null && this.message.safeHtml !== '') {
        // docs/10 §7-1 禁用清单：javaScriptAccess(false) 等属性链 + onLoadIntercept 拦外链（W3+ 升系统浏览器 + 确认框）
        Web({ src: this.htmlDoc(), controller: this.controller })
          .javaScriptAccess(false)
          .fileAccess(false)
          .databaseAccess(false)
          .domStorageAccess(false)
          .onlineImageAccess(false)
          .mixedMode(MixedMode.None)
          .onLoadIntercept((event) => {
            // 外链/子资源全部拦截（净化 HTML 内不应有外联；防御性兜底）
            return true;
          })
          .width('100%')
          .layoutWeight(1)
          .backgroundColor($r('app.color.c_surface'))
      } else if (this.message !== null) {
        Scroll() {
          Text(this.message.pgpBodyText !== null ? this.message.pgpBodyText : this.message.bodyText)
            .fontSize($r('app.float.reader_body_size'))
            .lineHeight(BODY_LINE_HEIGHT)
            .fontColor($r('app.color.c_text'))
            .width('100%')
            .padding({
              left: $r('app.float.mobile_gutter_edge'),
              right: $r('app.float.mobile_gutter_edge'),
              top: 12,
              bottom: 24
            })
        }
        .width('100%')
        .layoutWeight(1)
        .align(Alignment.TopStart)
        .backgroundColor($r('app.color.c_surface'))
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
        .layoutWeight(1)
        .justifyContent(FlexAlign.Center)
        .backgroundColor($r('app.color.c_bg'))
      }
    }
    .width('100%')
    .height('100%')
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

  /** 资源字符串解析（模板串插值专用，防止 [object Object] 直出）。 */
  private resStr(res: Resource): string {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return '';
    }
    return ctx.resourceManager.getStringSync(res.id);
  }

  build() {
    Column() {
      if (this.subject !== '') {
        Text(this.subject)
          .fontSize(18)
          .fontWeight(600)
          .fontColor($r('app.color.c_text'))
          .width('100%')
          .maxLines(2)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
          .padding({
            left: $r('app.float.mobile_gutter_edge'),
            right: $r('app.float.mobile_gutter_edge'),
            top: 12
          })
        Divider()
          .color($r('app.color.c_border'))
          .strokeWidth(1)
          .margin({ top: 8 })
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
              Column({ space: 8 }) {
                mailCardHeader(m)
                if (m.riskFlags !== 0) {
                  // 反钓鱼横幅（§5.3：危险特征 warning 横幅）
                  Text($r('app.string.read_risk_banner'))
                    .fontSize(12)
                    .fontColor($r('app.color.c_text'))
                    .backgroundColor($r('app.color.c_warning'))
                    .borderRadius(6)
                    .width('100%')
                    .padding({ left: 10, right: 10, top: 6, bottom: 6 })
                }
                if (m.attachments.length > 0) {
                  // [object Object] 修复：$r 资源直接插值模板串会渲染 "[object Object]"，
                  // 须经 resourceManager.getStringSync 解析为实际文案再拼接
                  Text(`${this.resStr($r('app.string.read_attachments_prefix'))} ${m.attachments.length}`)
                    .fontSize(12)
                    .fontColor($r('app.color.c_text_secondary'))
                }
                MailBodyView({ message: m })
                  .height(this.messageBodyHeight(m))
              }
              .width('100%')
              .backgroundColor($r('app.color.c_surface'))
              .borderRadius($r('app.float.r_lg'))
              .padding({
                left: $r('app.float.mobile_gutter_edge'),
                right: $r('app.float.mobile_gutter_edge'),
                top: 10,
                bottom: 10
              })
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

  /** 正文高度：纯文本按内容自适应（Scroll 内嵌不可定高 → 给出固定区间高度）。 */
  private messageBodyHeight(m: MessageDto): Length {
    const len = (m.pgpBodyText ?? m.bodyText ?? '').length;
    if (m.safeHtml !== null && m.safeHtml !== '') {
      return 320;
    }
    const h = Math.min(600, 120 + Math.floor(len / 40) * 22);
    return Math.max(120, h);
  }
}

/** 保留占位组件（medium/lg 未选中空态 + 旧布局兼容）。 */
@ComponentV2
export struct ReadPanePlaceholder {
  @Param hasSelection: boolean = false;
  @Param title: string = '';
  @Param fromName: string = '';

  build() {
    Column() {
      if (this.hasSelection) {
        Row({ space: 8 }) {
          Text(this.fromName)
            .fontSize(16)
            .fontWeight(600)
            .fontColor($r('app.color.c_text'))
            .layoutWeight(1)
            .maxLines(1)
            .textOverflow({ overflow: TextOverflow.Ellipsis })
          Text('↩')
            .fontSize(18)
            .width($r('app.float.mobile_touch_target_min'))
            .height($r('app.float.mobile_touch_target_min'))
            .textAlign(TextAlign.Center)
            .fontColor($r('app.color.c_text'))
        }
        .width('100%')
        .height($r('app.float.mobile_top_bar_height'))
        .padding({ left: $r('app.float.mobile_gutter_edge'), right: 8 })
        .backgroundColor($r('app.color.c_surface'))

        Divider()
          .color($r('app.color.c_border'))
          .strokeWidth(1)

        Column({ space: 12 }) {
          Text(this.title)
            .fontSize(18)
            .fontWeight(600)
            .fontColor($r('app.color.c_text'))
            .width('100%')
          Text($r('app.string.read_body_placeholder'))
            .fontSize($r('app.float.reader_body_size'))
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
        }
        .padding({ left: $r('app.float.mobile_gutter_edge'), right: $r('app.float.mobile_gutter_edge'), top: 16 })
        .alignItems(HorizontalAlign.Start)
        .layoutWeight(1)
        .backgroundColor($r('app.color.c_bg'))
      } else {
        // 空态：未选中时显示品牌 logo 灰阶 + 引导（docs/10 §3）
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
      }
    }
    .width('100%')
    .height('100%')
    .alignItems(HorizontalAlign.Start)
  }
}
