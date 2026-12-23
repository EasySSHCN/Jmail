/**
 * 搜索 Tab / 设置 Tab（docs/10 §2.1 / §4 #13-#14 / §5.4）。
 * M3 W1~W2 搜索接真数据：TextInput 防抖 300ms → searchThreads（核心 FTS5 预分词匹配语法）
 * → 结果会话行（复用 72px 行语义）；返回保持状态（Tab 常驻）。
 * 结果点击 → onOpenThread(threadId) 宿主编排（推阅读页）。
 * 语法提示 chips（§5.4 C9：与 docs/07 核心搜索语法一致性核验后冻结——from:/to:/subject:/has:attachment）。
 */

import { JmailRepository } from '../commons/core/JmailRepository';
import { AppLock } from '../security/AppLock';
import { StatsReport } from '../commons/StatsReport';
import { MailDisplayPrefs } from '../commons/MailDisplayPrefs';
import { LocalePrefs } from '../commons/LocalePrefs';
import { ThemePrefs } from '../commons/ThemePrefs';
import { ThreadDto } from '../commons/core/JmailDtos';
import { EmptyStateColumn } from './ThreadListPane';
import { toast } from '../commons/Toast';
import { hilog } from '@kit.PerformanceAnalysisKit';

const SETTING_ROW_ICON_W: number = 44;
const DEBOUNCE_MS: number = 300;
const SETTINGS_TAB_INDEX: number = 2; // 底部三 Tab：邮箱 0 / 搜索 1 / 设置 2

@ComponentV2
export struct SearchPane {
  @Param onCompose: () => void = () => {
  };
  /** 结果点击 → 宿主切邮箱 Tab 并打开会话（保持搜索状态：Tab 常驻不清空）。 */
  @Param onOpenThread: (threadId: number) => void = (threadId: number) => {
  };
  /** 结果点击（整行 DTO 版，R-20261221-003）：宿主可直接按行打开（平铺行不在当前 rawThreads 也能打开）。 */
  @Param onOpenThreadDto: (t: ThreadDto) => void = (t: ThreadDto) => {
  };
  /** 会话聚合开关回读（R-20261221-003）：false（默认）= 平铺搜索（searchThreadsFlat）。 */
  @Local threadGroupOn: boolean = false;
  @Local query: string = '';
  @Local results: ThreadDto[] = [];
  @Local searching: boolean = false;
  @Local searchedOnce: boolean = false;
  /** 检索失败原文（不吞异常：旧实现空 catch 会让"无结果"与"查询失败"视觉同形）。 */
  @Local searchError: string = '';
  private debounceId: number = -1;

  aboutToAppear(): void {
    // R-20261221-003：会话聚合开关回读（fail-silent 保持默认平铺）
    const ctx = this.getUIContext().getHostContext();
    if (ctx !== undefined) {
      MailDisplayPrefs.getThreadGroup(ctx).then((v: boolean) => {
        this.threadGroupOn = v;
      });
    }
  }

  /** 300ms 防抖（docs/10 §5.4：流式出结果，P95 ≤200ms 核心侧）。 */
  private scheduleSearch(q: string): void {
    if (this.debounceId >= 0) {
      clearTimeout(this.debounceId);
    }
    const trimmed = q.trim();
    if (trimmed === '') {
      this.results = [];
      this.searchedOnce = false;
      this.searching = false;
      return;
    }
    this.searching = true;
    this.debounceId = setTimeout(() => {
      this.runSearch(trimmed);
    }, DEBOUNCE_MS);
  }

  private async runSearch(q: string): Promise<void> {
    this.searchError = '';
    try {
      // R-20261221-003：平铺口径（默认）逐封命中；聚合口径按会话归并
      const rows = this.threadGroupOn
        ? await JmailRepository.searchThreads(q, 0, 50, null)
        : await JmailRepository.searchThreadsFlat(q, 0, 50, null);
      this.results = rows;
      this.searchedOnce = true;
    } catch (e) {
      // 失败原文上浮（§5.7 弱网/失败给提示，不静默）
      this.results = [];
      this.searchedOnce = true;
      this.searchError = (e as Error).message;
    }
    this.searching = false;
  }

  /** 语法 chip 插入（保证合法语法）：与已有查询之间补一个空格，`key:` 后不留空格
   *  （光标停在冒号后等用户填 value）；空查询时直接以 chip 起始。
   *  修复：旧实现直接 `query + tag` 拼接，`from:` 会粘在上一个词尾部成非法语法。 */
  private insertTag(tag: string): void {
    const cur = this.query;
    let next: string = tag;
    if (cur !== '') {
      next = cur.charAt(cur.length - 1) === ' ' ? `${cur}${tag}` : `${cur} ${tag}`;
    }
    this.query = next;
    this.scheduleSearch(next);
  }

  @Builder
  resultRow(t: ThreadDto) {
    Row({ space: 12 }) {
      Text(t.fromText.charAt(0).toUpperCase())
        .width($r('app.float.mobile_avatar_size'))
        .height($r('app.float.mobile_avatar_size'))
        .borderRadius('50%')
        .backgroundColor($r('app.color.c_primary'))
        .fontColor($r('app.color.c_on_brand'))
        .fontSize(16)
        .fontWeight(600)
        .textAlign(TextAlign.Center)
      Column({ space: 2 }) {
        Row({ space: 8 }) {
          Text(t.fromText)
            .fontSize(14)
            .fontWeight(t.unreadCount > 0 ? 700 : 400)
            .fontColor($r('app.color.c_text'))
            .layoutWeight(1)
            .maxLines(1)
            .textOverflow({ overflow: TextOverflow.Ellipsis })
          Text(formatTime(t.lastAt))
            .fontSize(12)
            .fontColor($r('app.color.c_text_secondary'))
        }
        .width('100%')
        Text(t.subject ?? '')
          .fontSize(14)
          .fontWeight(t.unreadCount > 0 ? 600 : 400)
          .fontColor($r('app.color.c_text'))
          .width('100%')
          .maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
        Text(t.snippet)
          .fontSize(12)
          .fontColor($r('app.color.c_text_secondary'))
          .width('100%')
          .maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
      }
      .layoutWeight(1)
      .alignItems(HorizontalAlign.Start)
    }
    .width('100%')
    .height($r('app.float.mobile_thread_row_height'))
    .padding({ left: $r('app.float.mobile_gutter_edge'), right: $r('app.float.mobile_gutter_edge') })
    .alignItems(VerticalAlign.Center)
    .onClick(() => this.onOpenThreadDto(t))
  }

  build() {
    Stack({ alignContent: Alignment.BottomEnd }) {
      Column() {
        Row() {
          Text($r('app.string.search_title'))
            .fontSize(16)
            .fontWeight(600)
            .fontColor($r('app.color.c_text'))
        }
        .width('100%')
        .height($r('app.float.mobile_top_bar_height'))
        .padding({ left: 16, right: 16 })
        .backgroundColor($r('app.color.c_surface'))

        Divider()
          .color($r('app.color.c_border'))
          .strokeWidth(1)

        // 搜索框常驻（§5.4；防抖 300ms 真检索）
        Row() {
          TextInput({ text: this.query, placeholder: $r('app.string.search_placeholder') })
            .width('100%')
            .height($r('app.float.mobile_touch_target_min'))
            .backgroundColor($r('app.color.c_surface_alt'))
            .borderRadius($r('app.float.r_lg'))
            .fontSize(14)
            .onChange((v: string) => {
              this.query = v;
              this.scheduleSearch(v);
            })
        }
        .width('100%')
        .padding({
          left: $r('app.float.mobile_gutter_edge'),
          right: $r('app.float.mobile_gutter_edge'),
          top: 12
        })

        // 语法提示 chips（§5.4）
        Row({ space: 8 }) {
          ForEach(['from:', 'to:', 'subject:', 'has:attachment'], (tag: string) => {
            Text(tag)
              .fontSize(12)
              .fontColor($r('app.color.c_text_secondary'))
              .backgroundColor($r('app.color.c_surface_alt'))
              .borderRadius($r('app.float.r_pill'))
              .height(24)
              .padding({ left: 10, right: 10 })
              .onClick(() => {
                this.insertTag(tag);
              })
          }, (tag: string) => tag)
        }
        .width('100%')
        .padding({
          left: $r('app.float.mobile_gutter_edge'),
          right: $r('app.float.mobile_gutter_edge'),
          top: 8
        })

        // 结果区
        if (this.query.trim() === '') {
          Text($r('app.string.search_empty'))
            .fontSize(12)
            .fontColor($r('app.color.c_text_secondary'))
            .padding({
              left: $r('app.float.mobile_gutter_edge'),
              right: $r('app.float.mobile_gutter_edge'),
              top: 16
            })
            .width('100%')
        } else if (this.searching && this.results.length === 0) {
          LoadingProgress()
            .width(28)
            .height(28)
            .color($r('app.color.c_primary'))
            .margin({ top: 32 })
        } else if (this.searchError !== '') {
          // 检索失败：错误原文 + 重试（不吞异常）
          Column({ space: 10 }) {
            Text(this.searchError)
              .fontSize(12)
              .fontColor($r('app.color.c_danger'))
              .width('100%')
              .textAlign(TextAlign.Center)
            Button($r('app.string.common_retry'))
              .height($r('app.float.mobile_touch_target_min'))
              .backgroundColor($r('app.color.c_surface_alt'))
              .fontColor($r('app.color.c_text'))
              .fontSize(14)
              .onClick(() => {
                this.scheduleSearch(this.query);
              })
          }
          .width('100%')
          .padding({ top: 32 })
        } else if (this.results.length === 0 && this.searchedOnce) {
          EmptyStateColumn({
            title: $r('app.string.empty_search'),
            note: $r('app.string.empty_list_note'),
            actionLabel: '',
            onAction: (): void => {
            }
          })
        } else {
          List({ space: 0 }) {
            ForEach(this.results, (t: ThreadDto) => {
              ListItem() {
                this.resultRow(t)
              }
            }, (t: ThreadDto) => `sr-${t.threadId}`)
          }
          .width('100%')
          .layoutWeight(1)
          .backgroundColor($r('app.color.c_surface'))
          .divider({
            strokeWidth: 1,
            color: $r('app.color.c_border'),
            startMargin: 64,
            endMargin: 24
          })
          .margin({ top: 8 })
        }

        Blank()
      }
      .width('100%')
      .height('100%')
      .backgroundColor($r('app.color.c_bg'))
      .alignItems(HorizontalAlign.Start)

      // 搜索结果页 FAB（docs/10 §2.1）
      Button() {
        Text('✎')
          .fontSize(24)
          .fontColor($r('app.color.c_on_brand'))
      }
      .type(ButtonType.Circle)
      .width($r('app.float.mobile_fab_size'))
      .height($r('app.float.mobile_fab_size'))
      .backgroundColor($r('app.color.c_primary'))
      .margin({
        right: $r('app.float.mobile_gutter_edge'),
        bottom: $r('app.float.mobile_gutter_edge')
      })
      .onClick(() => this.onCompose())
    }
    .width('100%')
    .height('100%')
  }
}

/** 简版时间格式（与 ReadPanes formatMailTime 同口径；搜索行独立避免跨组件依赖环）。 */
function formatTime(epochMs: number): string {
  if (epochMs <= 0) {
    return '';
  }
  const d = new Date(epochMs);
  const now = new Date();
  if (d.getFullYear() === now.getFullYear()) {
    if (d.toDateString() === now.toDateString()) {
      return `${d.getHours().toString().padStart(2, '0')}:${d.getMinutes().toString().padStart(2, '0')}`;
    }
    return `${(d.getMonth() + 1).toString().padStart(2, '0')}-${d.getDate().toString().padStart(2, '0')}`;
  }
  return `${d.getFullYear()}-${(d.getMonth() + 1).toString().padStart(2, '0')}-${d.getDate().toString().padStart(2, '0')}`;
}

@ComponentV2
export struct SettingsPane {
  /** 子页跳转（accounts / appearance / outbox / about → Index 的 NavPathStack 推栈）。
   *  M3-W3 修复：此参数不存在时四行只有语言行有线，其余三行（账户管理/外观/发件箱/关于）
   *  点击完全无反应（项目负责人 真机实测缺陷根因）。 */
  @Param onOpenPage: (name: string) => void = (name: string) => {
  };
  /** 账户数（账户管理行右侧摘要）。 */
  @Param accountCount: number = 0;
  /** VIP 状态摘要（宿主算好的成品文案：未激活 / 已激活（邮箱）/ 已过期；空 = 不渲染摘要）。 */
  @Param vipSummary: ResourceStr | string = '';
  /** 0.8.20 OTA：检查更新摘要（宿主算好的成品文案；空 = 不渲染摘要）。 */
  @Param otaSummary: ResourceStr | string = '';
  /** 是否渲染自带顶栏（lg 三栏无底部 Tab，设置以推栈页出现时由外层 SubPageHeader 提供返回条）。 */
  @Param showHeader: boolean = true;
  @Local langSheetVisible: boolean = false;
  @Local currentLang: string = LocalePrefs.SYSTEM;
  @Local themeLabel: ResourceStr = $r('app.string.appearance_theme_system');
  /** 2026-12-12: app lock switch state (userAuth ATL1) */
  @Local appLockOn: boolean = false;
  /** 匿名使用统计开关（R-20261214-004 · 0.8.22）：Preferences stats_enabled 回读 */
  @Local statsOn: boolean = true;
  /** 邮件聚合显示开关（R-20261221-003 · 0.8.22）：聚合收件箱/各账户独立，Preferences 回读 */
  @Local aggregateOn: boolean = true;
  /** 会话聚合开关（R-20261221-003 · 0.8.22）：false（默认）= 逐封平铺。Preferences 回读 */
  @Local threadGroupOn: boolean = false;

  aboutToAppear(): void {
    const ctx = this.getUIContext().getHostContext();
    if (ctx !== undefined) {
      this.currentLang = LocalePrefs.getSync(ctx);
      this.themeLabel = themeLabelOf(ThemePrefs.readSync(ctx).themeMode);
      // R-20261216-002：应用锁开关态重启回读（旧实现 @Local 初值恒 false，
      // 已开启的应用锁在重启后设置页仍显示"关"，与真实状态两层不一致）。
      this.appLockOn = AppLock.isEnabled(ctx);
      // 匿名统计开关回读（StatsReport.isEnabled 异步；fail-silent 保持默认）
      StatsReport.isEnabled(ctx).then((v: boolean) => {
        this.statsOn = v;
      });
      // 邮件聚合显示开关回读（MailDisplayPrefs；fail-silent 默认聚合）
      MailDisplayPrefs.getAggregate(ctx).then((v: boolean) => {
        this.aggregateOn = v;
      });
      // 会话聚合开关回读（R-20261221-003；fail-silent 默认平铺）
      MailDisplayPrefs.getThreadGroup(ctx).then((v: boolean) => {
        this.threadGroupOn = v;
      });
    }
  }

  /** 匿名使用统计开关（R-20261214-004）：关闭 ⇒ core 清空队列且零外发（fail-silent）。 */
  private toggleStats(): void {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    const want = !this.statsOn;
    this.statsOn = want;
    StatsReport.setEnabled(ctx, want);
  }

  /** 邮件聚合显示开关（R-20261221-003）：聚合收件箱 vs 各账户独立视图；生效于下次列表路由。 */
  private toggleAggregate(): void {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    const want = !this.aggregateOn;
    this.aggregateOn = want;
    MailDisplayPrefs.setAggregate(ctx, want);
  }

  /** 会话聚合开关（R-20261221-003）：ON=会话线程聚合；OFF（默认）=逐封平铺；生效于下次列表加载。 */
  private toggleThreadGroup(): void {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    const want = !this.threadGroupOn;
    this.threadGroupOn = want;
    MailDisplayPrefs.setThreadGroup(ctx, want);
  }

  /**
   * 2026-12-12：应用锁真开关。
   *
   * 打开前必须先探测认证器能力——若设备既没录人脸/指纹、也没设锁屏口令，
   * 打开应用锁等于把自己锁在外面。探测不通过就明确拒绝，不做死锁。
   */
  private toggleAppLock(): void {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      toast('无法获取上下文，请重试');
      return;
    }
    const want = !AppLock.isEnabled(ctx);
    if (!want) {
      AppLock.setEnabled(ctx, false);
      this.appLockOn = false;
      toast(this.resStrOf($r('app.string.applock_turned_off')));
      return;
    }
    // 要打开：先探能力（checkCapability 是同步 API，不返回 Promise）
    const cap = AppLock.checkCapability();
    if (!cap.available) {
      // 明确告知原因，且不打开开关
      this.getUIContext().showAlertDialog({
        title: $r('app.string.settings_row_applock'),
        message: cap.message,
        confirm: {
          value: $r('app.string.common_ok'),
          action: (): void => {
          }
        }
      });
      return;
    }
    AppLock.setEnabled(ctx, true);
    this.appLockOn = true;
    AppLock.lockIfEnabled(ctx);
    toast(this.resStrOf($r('app.string.applock_turned_on')) + ' — ' + cap.message);
  }

  /** 保留：旧挂起说明（不再从 UI 调用，留作回溯上下文） */
  private showAppLockNote(): void {
    try {
      this.getUIContext().showAlertDialog({
        title: $r('app.string.settings_row_applock'),
        message: $r('app.string.applock_suspended_note'),
        confirm: {
          value: $r('app.string.common_ok'),
          action: (): void => {
          }
        }
      });
    } catch (e) {
      // 弹窗 API 不可用：退回 toast（同为显式说明，不静默）
      toast(this.resStrOf($r('app.string.applock_suspended_note')));
      hilog.warn(0x0000, 'SettingsPane', 'showAlertDialog failed: %{public}s', (e as Error).message);
    }
  }

  private resStrOf(res: Resource): string {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return '';
    }
    try {
      return ctx.resourceManager.getStringSync(res.id);
    } catch (err) {
      hilog.warn(0x0000, 'SettingsPane', 'getStringSync failed: %{public}s', JSON.stringify(err));
      return '';
    }
  }

  /** 语言选择半模态（五档自名；当前档 primary 色 + ✓ 徽标，全 token 引用）。 */
  @Builder
  langSheet() {
    Column({ space: 2 }) {
      Text($r('app.string.language_dialog_title'))
        .fontSize(16)
        .fontWeight(600)
        .fontColor($r('app.color.c_text'))
        .width('100%')
        .padding({ left: 16, right: 16, top: 16, bottom: 8 })
      ForEach(LOCALE_OPTIONS, (it: LocaleOption) => {
        Row({ space: 8 }) {
          Text(it.label)
            .fontSize(15)
            .fontColor(this.currentLang === it.tag ? $r('app.color.c_primary') : $r('app.color.c_text'))
            .layoutWeight(1)
            .maxLines(1)
            .textOverflow({ overflow: TextOverflow.Ellipsis })
          if (this.currentLang === it.tag) {
            Text('✓')
              .fontSize(16)
              .fontWeight(700)
              .fontColor($r('app.color.c_primary'))
          }
        }
        .width('100%')
        .height($r('app.float.mobile_touch_target_min'))
        .padding({ left: 16, right: 16 })
        .borderRadius($r('app.float.r_lg'))
        .backgroundColor(this.currentLang === it.tag ? $r('app.color.c_surface_alt') : Color.Transparent)
        .onClick(() => {
          this.langSheetVisible = false;
          this.applyLanguage(it.tag);
        })
      }, (it: LocaleOption) => it.tag)
    }
    .width('100%')
    .padding({ bottom: 16 })
    .backgroundColor($r('app.color.c_surface'))
  }

  /** 应用语言三步：写偏好 → setAppPreferredLanguage → replaceUrl 重建页面（$r 全量重解析）。
   *  首行判重（对齐 Android A3）：选当前档直接收起弹层返回，不做无谓重建。 */
  private applyLanguage(tag: string): void {
    if (tag === this.currentLang) {
      this.langSheetVisible = false;
      return;
    }
    const ctx = this.getUIContext().getHostContext();
    if (ctx !== undefined) {
      LocalePrefs.setSync(ctx, tag);
    }
    LocalePrefs.applyToSystem(tag);
    // 语言切换消费信号：replaceUrl 重建 pages/Index 前，携带「重建后停留的目标 Tab」。
    // 语言选择弹层只在设置页（SETTINGS_TAB_INDEX）出现，故写入该常量；Index.aboutToAppear
    // 读取后立即复位为 0（一次性信号），防止残留值在下次冷启误落非邮箱页。
    AppStorage.setOrCreate('jmailInitialTab', SETTINGS_TAB_INDEX);
    this.getUIContext().getRouter().replaceUrl({ url: 'pages/Index' }).catch((e: Error) => {
      // replaceUrl 失败（页面栈异常）：语言与偏好已生效，冷启后必然呈现目标语言；留痕不静默
      hilog.warn(0x0000, 'SettingsPane', 'replaceUrl failed: %{public}s', e.message);
    });
  }

  /** 分组组头：纯展示 Text，无 onClick（禁可点组头——a11y 命中区重叠前例）；
   *  吸顶效果由 List 的 .sticky(StickyStyle.Header) 提供，本 Builder 不带任何交互。 */
  @Builder
  groupHeader(title: ResourceStr) {
    Text(title)
      .fontSize(13)
      .fontWeight(600)
      .fontColor($r('app.color.c_text_secondary'))
      .width('100%')
      .padding({ left: 16, top: 12, bottom: 4 })
      .backgroundColor($r('app.color.c_bg'))
  }

  build() {
    Column() {
      if (this.showHeader) {
        Row() {
          Text($r('app.string.settings_title'))
            .fontSize(16)
            .fontWeight(600)
            .fontColor($r('app.color.c_text'))
        }
        .width('100%')
        .height($r('app.float.mobile_top_bar_height'))
        .padding({ left: 16, right: 16 })
        .backgroundColor($r('app.color.c_surface'))

        Divider()
          .color($r('app.color.c_border'))
          .strokeWidth(1)
      }

      // 0.8.22 设置分类归类（项目负责人 19:39 指令，参照 移动端联调线 方案 B：卡片分组+吸顶组头）：
      // List + ListItemGroup，组头 sticky(StickyStyle.Header) 吸顶；组头纯展示不承载交互
      // （禁可点组头——a11y 命中区重叠前例）。行组件 SettingsRow 原样复用，持久化键零改动，
      // 行内 accessibilityText 随行迁移（行未改名未改语义，锚点随卡整体平移）。
      List({ space: 0 }) {
        // 通用：语言 / 通知 / 外观 / 匿名统计 / 邮件聚合 / 会话聚合
        ListItemGroup({ header: this.groupHeader($r('app.string.settings_group_general')) }) {
          ListItem() {
            SettingsRow({
              icon: '🌐',
              label: $r('app.string.settings_row_language'),
              summary: localeLabel(this.currentLang), // 当前档自名（system 档=「跟随系统」文案，对齐 Android）
              onSelectRow: (): void => {
                this.langSheetVisible = true;
              }
            })
          }
          ListItem() {
            SettingsRow({
              icon: '🔔',
              label: $r('app.string.settings_row_notify'),
              onSelectRow: (): void => {
                this.onOpenPage('notify');
              }
            })
          }
          ListItem() {
            SettingsRow({
              icon: '🎨',
              label: $r('app.string.settings_row_appearance'),
              summary: this.themeLabel,
              onSelectRow: (): void => {
                this.onOpenPage('appearance');
              }
            })
          }
          // 匿名使用统计开关（R-20261214-004 · 0.8.22）：行点击切换
          // StatsReport.setEnabled（关闭=core 清队列零外发；口径同 Android/Windows）
          ListItem() {
            SettingsRow({
              icon: '📊',
              label: $r('app.string.settings_row_stats'),
              summary: this.statsOn
                ? $r('app.string.settings_stats_summary_on')
                : $r('app.string.settings_stats_summary_off'),
              onSelectRow: (): void => {
                this.toggleStats();
              }
            })
          }
          // 邮件聚合显示开关（R-20261221-003 · 0.8.22）：聚合/独立（默认聚合 = 现行为，待 项目负责人 终裁改默认）
          ListItem() {
            SettingsRow({
              icon: '🗂',
              label: $r('app.string.settings_row_aggregate'),
              summary: this.aggregateOn
                ? $r('app.string.settings_aggregate_summary_on')
                : $r('app.string.settings_aggregate_summary_off'),
              onSelectRow: (): void => {
                this.toggleAggregate();
              }
            })
          }
          // 会话聚合开关（R-20261221-003 · 0.8.22）：默认平铺；生效于下次列表加载/路由
          ListItem() {
            SettingsRow({
              icon: '🧵',
              label: $r('app.string.settings_row_thread_group'),
              summary: this.threadGroupOn
                ? $r('app.string.settings_thread_group_summary_on')
                : $r('app.string.settings_thread_group_summary_off'),
              onSelectRow: (): void => {
                this.toggleThreadGroup();
              }
            })
          }
        }

        // 账户：账户管理 / VIP
        ListItemGroup({ header: this.groupHeader($r('app.string.settings_group_account')) }) {
          // 五行全部接线（M3-W3：账户管理/外观/发件箱/关于 四行此前缺 onSelectRow → 点击无反应）
          ListItem() {
            SettingsRow({
              icon: '👥',
              label: $r('app.string.settings_row_account'),
              summary: this.accountCount > 0 ? `${this.accountCount}` : '',
              onSelectRow: (): void => {
                this.onOpenPage('accounts');
              }
            })
          }
          // VIP 会员（方案 §9.4 鸿蒙 P4②）：设置 → VIP；摘要显示三态（宿主 Index 传入成品文案）
          ListItem() {
            SettingsRow({
              icon: '👑',
              label: $r('app.string.vip_title'),
              summary: this.vipSummary,
              onSelectRow: (): void => {
                this.onOpenPage('vip');
              }
            })
          }
        }

        // 数据：标签 / 规则 / 备份
        ListItemGroup({ header: this.groupHeader($r('app.string.settings_group_data')) }) {
          // R-20261221-006（项目负责人 0.8.22 实测）：设置菜单「发件箱」入口移除
          // （发件箱子页 OutboxPane 保留，收件动线走撰写页，不再从设置进入）
          ListItem() {
            SettingsRow({
              icon: '🏷',
              label: $r('app.string.labels_title'),
              onSelectRow: (): void => {
                this.onOpenPage('labels');
              }
            })
          }
          ListItem() {
            SettingsRow({
              icon: '⚙',
              label: $r('app.string.rules_title'),
              onSelectRow: (): void => {
                this.onOpenPage('rules');
              }
            })
          }
          ListItem() {
            SettingsRow({
              icon: '🗄',
              label: $r('app.string.backup_title'),
              onSelectRow: (): void => {
                this.onOpenPage('backup');
              }
            })
          }
        }

        // 更新与安全：检查更新 / 应用锁
        ListItemGroup({ header: this.groupHeader($r('app.string.settings_group_update_security')) }) {
          // 0.8.20 OTA M3：检查更新入口（设置 → 检查更新；当前/最新/notes/自动检查/beta 在子页）
          ListItem() {
            SettingsRow({
              icon: '⬆',
              label: $r('app.string.settings_row_update'),
              summary: this.otaSummary,
              onSelectRow: (): void => {
                this.onOpenPage('update');
              }
            })
          }
          // 2026-12-12：应用锁从"本期挂起"改为真开关（AppLock.ets，userAuth ATL1）
          ListItem() {
            SettingsRow({
              icon: '🔒',
              label: $r('app.string.settings_row_applock'),
              summary: this.appLockOn
                ? $r('app.string.applock_summary_on')
                : $r('app.string.settings_row_applock_summary'),
              onSelectRow: (): void => {
                this.toggleAppLock();
              }
            })
          }
        }

        // 关于：关于 / 诊断
        ListItemGroup({ header: this.groupHeader($r('app.string.settings_group_about')) }) {
          ListItem() {
            SettingsRow({
              icon: 'ℹ',
              label: $r('app.string.settings_row_about'),
              onSelectRow: (): void => {
                this.onOpenPage('about');
              }
            })
          }
          // H6 / R-20261211-020：诊断包入口（bundle/版本/凭据形态/设备/计数/最近错误 + 打码导出）
          ListItem() {
            SettingsRow({
              icon: '🩺',
              label: $r('app.string.diag_title'),
              onSelectRow: (): void => {
                this.onOpenPage('diag');
              }
            })
          }
        }

        ListItem() {
          Text($r('app.string.appearance_note'))
            .fontSize(12)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
            .padding({
              left: $r('app.float.mobile_gutter_edge'),
              right: $r('app.float.mobile_gutter_edge'),
              top: 16
            })
        }
      }
      .sticky(StickyStyle.Header)
      .width('100%')
      .layoutWeight(1)
    }
    .width('100%')
    .height('100%')
    .backgroundColor($r('app.color.c_bg'))
    .alignItems(HorizontalAlign.Start)
    // F-20261211-37（项目负责人 真机反馈：语言菜单点第二次无效）：原写法是**单向**绑定，
// 用户拖动 dragBar 或点 showClose 关闭弹层时 ArkUI 只改内部状态、不回写
// langSheetVisible，于是它永远停在 true —— 再点语言行 `= true` 无状态变化，
// 弹层不再出现。改为 $$ 双向绑定，关闭时自动复位 false。
.bindSheet($$this.langSheetVisible, this.langSheet(), {
      height: $r('app.float.mobile_lang_sheet_height'),
      dragBar: true,
      showClose: true,
      backgroundColor: $r('app.color.c_surface')
    })
  }
}

/** 语言档位（tag = 偏好存储值；label = 弹层自名文案资源）。 */
class LocaleOption {
  tag: string = '';
  label: ResourceStr = '';

  constructor(tag: string, label: ResourceStr) {
    this.tag = tag;
    this.label = label;
  }
}

/** tag → 弹层自名文案资源（module 级 $r 与 Index.ets AVATAR_COLORS 同先例）。 */
function localeLabel(tag: string): ResourceStr {
  if (tag === LocalePrefs.ZH_HANS) {
    return $r('app.string.language_zh_hans');
  }
  if (tag === LocalePrefs.ZH_HANT) {
    return $r('app.string.language_zh_hant');
  }
  if (tag === LocalePrefs.EN) {
    return $r('app.string.language_en');
  }
  if (tag === LocalePrefs.KO) {
    return $r('app.string.language_ko');
  }
  return $r('app.string.language_system'); // SYSTEM 及未知档兜底
}

/** 主题档 → 设置行摘要资源（跟随系统/浅色/深色）。 */
function themeLabelOf(mode: string): ResourceStr {
  if (mode === ThemePrefs.LIGHT) {
    return $r('app.string.appearance_theme_light');
  }
  if (mode === ThemePrefs.DARK) {
    return $r('app.string.appearance_theme_dark');
  }
  return $r('app.string.appearance_theme_system');
}

/** 五档语言选项：按 LocalePrefs.ALL 单一事实源组装（档位增删只改 LocalePrefs，UI 自动跟随，
 *  消除五常量在 UI 侧的平行重复）。 */
const LOCALE_OPTIONS: LocaleOption[] = LocalePrefs.ALL.map((tag: string): LocaleOption => new LocaleOption(tag, localeLabel(tag)));

/** 设置分组行：行高 56vp（mobile.setting_row_height），触控目标满足 ≥44（UC-3）。
 *  onSelectRow 用 @Require @Param 强制父组件传入（M3-W3 修复：默认空函数会让"忘了传"静默
 *  退化成死行——账户管理/外观/发件箱/关于四行就是这么失灵的；现在漏传直接编译报错）。
 *  summary 缺省空串不渲染（其他行零影响）；渲染时行内 xs 灰摘要（fontSize 12 + c_text_secondary，
 *  maxLines(1)+Ellipsis），flexShrink(0) 保证不被长标签挤压（Android settings summary 同位）。
 *  （命名避开组件基类 onClick 方法，防 @Param 覆盖冲突。） */
@ComponentV2
struct SettingsRow {
  @Param icon: string = '';
  @Param label: ResourceStr = '';
  @Param summary: ResourceStr | string = '';
  @Require
  @Param onSelectRow: () => void;

  build() {
    Row({ space: 12 }) {
      Text(this.icon)
        .fontSize(16)
        .width(SETTING_ROW_ICON_W)
        .height($r('app.float.mobile_touch_target_min'))
        .textAlign(TextAlign.Center)
        .fontColor($r('app.color.c_text'))
      Text(this.label)
        .fontSize(14)
        .fontColor($r('app.color.c_text'))
        .layoutWeight(1)
        .maxLines(1)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
        // R-20261221-005（项目负责人 0.8.22 实测「label 缺失」根因）：有 summary 时 label 不再
        // layoutWeight(1)——旧布局下长状态文案 summary flexShrink(0) 把 label 挤到 0 宽，
        // 行内只剩状态文案（应用锁/匿名统计两行复现）。改为 label 定宽不收缩、summary 收缩截断。
        .flexShrink(this.summary === '' ? 1 : 0)
      if (this.summary !== '') {
        Text(this.summary)
          .fontSize(12)
          .fontColor($r('app.color.c_text_secondary'))
          .maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
          .layoutWeight(1)
      }
      Text('›')
        .fontSize(16)
        .fontColor($r('app.color.c_text_secondary'))
    }
    .width('100%')
    .height($r('app.float.mobile_setting_row_height'))
    .padding({ left: 4, right: 16 })
    .backgroundColor($r('app.color.c_surface'))
    .accessibilityText(this.a11yText())
    .onClick(() => this.onSelectRow())
  }

  /** 读屏文本：标签（有摘要则「标签 · 摘要」）。摘要常带状态（如 VIP 三态），读屏也应听到。 */
  private a11yText(): string {
    const label = this.resOf(this.label);
    const summary = this.resOf(this.summary);
    return summary === '' ? label : `${label} · ${summary}`;
  }

  /** ResourceStr → string（accessibilityText 拼串用；$r 走 resourceManager 同步解析）。 */
  private resOf(v: ResourceStr | string): string {
    if (typeof v === 'string') {
      return v;
    }
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return '';
    }
    try {
      return ctx.resourceManager.getStringSync((v as Resource).id);
    } catch (err) {
      hilog.warn(0x0000, 'SettingsRow', 'getStringSync failed: %{public}s', JSON.stringify(err));
      return '';
    }
  }
}
