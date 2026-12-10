/**
 * 搜索 Tab / 设置 Tab（docs/10 §2.1 / §4 #13-#14 / §5.4）。
 * M3 W1~W2 搜索接真数据：TextInput 防抖 300ms → searchThreads（核心 FTS5 预分词匹配语法）
 * → 结果会话行（复用 72px 行语义）；返回保持状态（Tab 常驻）。
 * 结果点击 → onOpenThread(threadId) 宿主编排（推阅读页）。
 * 语法提示 chips（§5.4 C9：与 docs/07 核心搜索语法一致性核验后冻结——from:/to:/subject:/has:attachment）。
 */

import { JmailRepository } from '../commons/core/JmailRepository';
import { LocalePrefs } from '../commons/LocalePrefs';
import { ThreadDto } from '../commons/core/JmailDtos';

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
  @Local query: string = '';
  @Local results: ThreadDto[] = [];
  @Local searching: boolean = false;
  @Local searchedOnce: boolean = false;
  private debounceId: number = -1;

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
    try {
      const rows = await JmailRepository.searchThreads(q, 0, 50, null);
      this.results = rows;
      this.searchedOnce = true;
    } catch (e) {
      this.results = [];
      this.searchedOnce = true;
    }
    this.searching = false;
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
    .onClick(() => this.onOpenThread(t.threadId))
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
            .borderRadius(10)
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
              .borderRadius(12)
              .height(24)
              .padding({ left: 10, right: 10 })
              .onClick(() => {
                this.query = this.query + tag;
                this.scheduleSearch(this.query);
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
        } else if (this.results.length === 0 && this.searchedOnce) {
          Text($r('app.string.empty_list'))
            .fontSize(14)
            .fontColor($r('app.color.c_text_secondary'))
            .margin({ top: 32 })
            .width('100%')
            .textAlign(TextAlign.Center)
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
  @Local langSheetVisible: boolean = false;
  @Local currentLang: string = LocalePrefs.SYSTEM;

  aboutToAppear(): void {
    const ctx = this.getUIContext().getHostContext();
    if (ctx !== undefined) {
      this.currentLang = LocalePrefs.getSync(ctx);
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
        .borderRadius(10)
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
      // replaceUrl 失败（页面栈异常）：语言与偏好已生效，冷启后必然呈现目标语言
    });
  }

  build() {
    Column() {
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

      Scroll() {
        Column() {
          Text($r('app.string.settings_group_general'))
            .fontSize(13)
            .fontWeight(600)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
            .padding({ left: 16, top: 12, bottom: 4 })

          SettingsRow({ icon: '👥', label: $r('app.string.settings_row_account') })
          SettingsRow({ icon: '🎨', label: $r('app.string.settings_row_appearance') })
          SettingsRow({
            icon: '🌐',
            label: $r('app.string.settings_row_language'),
            summary: localeLabel(this.currentLang), // 当前档自名（system 档=「跟随系统」文案，对齐 Android）
            onSelectRow: (): void => {
              this.langSheetVisible = true;
            }
          })
          SettingsRow({ icon: '📤', label: $r('app.string.settings_row_outbox') })
          SettingsRow({ icon: 'ℹ', label: $r('app.string.settings_row_about') })

          Text($r('app.string.settings_note'))
            .fontSize(12)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
            .padding({
              left: $r('app.float.mobile_gutter_edge'),
              right: $r('app.float.mobile_gutter_edge'),
              top: 16
            })
        }
        .alignItems(HorizontalAlign.Start)
        .width('100%')
      }
      .width('100%')
      .layoutWeight(1)
      .align(Alignment.TopStart)
    }
    .width('100%')
    .height('100%')
    .backgroundColor($r('app.color.c_bg'))
    .alignItems(HorizontalAlign.Start)
    .bindSheet(this.langSheetVisible, this.langSheet(), {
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

/** 五档语言选项：按 LocalePrefs.ALL 单一事实源组装（档位增删只改 LocalePrefs，UI 自动跟随，
 *  消除五常量在 UI 侧的平行重复）。 */
const LOCALE_OPTIONS: LocaleOption[] = LocalePrefs.ALL.map((tag: string): LocaleOption => new LocaleOption(tag, localeLabel(tag)));

/** 设置分组行：行高 56vp（mobile.setting_row_height），触控目标满足 ≥44（UC-3）。
 *  onSelectRow 缺省为空函数：未传的行保持既有静态展示；传入即整行可点（语言行等真实动线）。
 *  summary 缺省空串不渲染（其他行零影响）；渲染时行内 xs 灰摘要（fontSize 12 + c_text_secondary，
 *  maxLines(1)+Ellipsis），flexShrink(0) 保证不被长标签挤压（Android settings summary 同位）。
 *  （命名避开组件基类 onClick 方法，防 @Param 覆盖冲突。） */
@ComponentV2
struct SettingsRow {
  @Param icon: string = '';
  @Param label: ResourceStr = '';
  @Param summary: ResourceStr | string = '';
  @Param onSelectRow: () => void = () => {
  };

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
      if (this.summary !== '') {
        Text(this.summary)
          .fontSize(12)
          .fontColor($r('app.color.c_text_secondary'))
          .maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
          .flexShrink(0)
      }
      Text('›')
        .fontSize(16)
        .fontColor($r('app.color.c_text_secondary'))
    }
    .width('100%')
    .height($r('app.float.mobile_setting_row_height'))
    .padding({ left: 4, right: 16 })
    .backgroundColor($r('app.color.c_surface'))
    .onClick(() => this.onSelectRow())
  }
}
