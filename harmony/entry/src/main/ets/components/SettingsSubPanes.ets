/**
 * 设置中心四个子页（开发阶段 真实化：docs/10 §4 #13 设置中心子页推栈 / §4 #22 发件箱子页 设计项）。
 *
 * 背景（项目负责人 鸿蒙 7 真机实测缺陷）：设置页五行里只有「语言」行接了 onSelectRow，
 * 账户管理 / 外观 / 发件箱 / 关于 四行点了毫无反应。本文件即这四行的真实落点：
 *   - AccountsPane    账户管理：listAccounts 真数据 + 进入添加账户（复用 AccountWizardPane）
 *                     + 删除账户（相关改进 实装：行内二次确认 → 核心软删
 *                     purge=false，删账户配置；邮件数据保留可恢复；
 *                     成功 toast+刷新，失败原文上浮）+ 空态。
 *   - AppearancePane  外观：主题三态（跟随系统/浅色/深色）+ 字号档（标准/大）+ 列表密度；
 *                     写 ThemePrefs（jmail_prefs 同池，键名对齐 Android PrefsStore 风格），
 *                     即时作用于应用级 ColorMode 与 Index 壳透传参数。
 *   - OutboxPane      发件箱：listFolders 解析 \Sent / \Drafts 特殊用途文件夹 →
 *                     listThreads 展示；草稿行点进撰写续写；失败队列核心未导出接口 →
 *                     明确显示「暂不可用」（不放假按钮）。
 *   - AboutPane       关于：版本（bundleManager 运行时真值）+ 构建标记 + MIT 许可 + 官网。
 *
 * 纪律：文案四语齐（string.json ×4）；颜色/字号/圆角一律 $r 资源；异常不吞（toast 原文 + 页内错误行）。
 */

import { hilog } from '@kit.PerformanceAnalysisKit';
import { bundleManager, common } from '@kit.AbilityKit';
import { pasteboard } from '@kit.BasicServicesKit';
import { JmailRepository } from '../commons/core/JmailRepository';
import { AccountDto, FolderDto, LicenseVerifyDto, MessageDto, ScheduledDto, ThreadDto } from '../commons/core/JmailDtos';
import { ThemePrefs, ThemeSettings } from '../commons/ThemePrefs';
import { SpecialUse, invalidateFolders, resolveSpecialFolder } from '../commons/MailActions';
import {
  VIP_STATE_ACTIVE, VIP_STATE_EXPIRED, VIP_STATE_LOADING, VIP_STATE_NONE, VIP_STATE_REVOKED,
  VIP_REVOKED_PREFIX, atAccountLimit, formatExpiryDate, vipStateOf
} from '../commons/VipStatus';
import { toast } from '../commons/Toast';
import { formatMailTime } from './ReadPanes';

/** 关于页构建标记（发版流水线可替换为构建时间戳常量；与 AppScope/app.json5 版本号互补）。 */
const BUILD_STAMP: string = '2026-12-11 · 开发阶段';
/** 官网地址（占位域名按 项目工程规范 §1：jmail.cn 主站）。 */
const WEBSITE_URL: string = 'https://jmail.cn';
/** VIP 续费页（方案 §5.2「已于 X 过期 → /renew.html 一键续费」；域名按 项目工程规范 §1 的 jmail.vip）。 */
const RENEW_URL: string = 'https://jmail.vip/renew.html';
/** 子页列表拉取上限（发件箱/草稿箱视窗）。 */
const SUBPAGE_LIMIT: number = 50;

/** 子页统一顶栏（返回 + 标题；56vp = mobile.top_bar_height）。 */
@ComponentV2
export struct SubPageHeader {
  @Param title: ResourceStr = '';
  @Param onBack: () => void = () => {
  };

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
      Row({ space: 4 }) {
        Text('←')
          .fontSize(22)
          .width($r('app.float.mobile_touch_target_min'))
          .height($r('app.float.mobile_touch_target_min'))
          .textAlign(TextAlign.Center)
          .fontColor($r('app.color.c_text'))
          .accessibilityText(this.resStr($r('app.string.common_close')))
          .onClick(() => this.onBack())
        Text(this.title)
          .fontSize(16)
          .fontWeight(600)
          .fontColor($r('app.color.c_text'))
          .layoutWeight(1)
          .maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
      }
      .width('100%')
      .height($r('app.float.mobile_top_bar_height'))
      .padding({ left: 4, right: 16 })
      .backgroundColor($r('app.color.c_surface'))

      Divider()
        .color($r('app.color.c_border'))
        .strokeWidth(1)
    }
    .width('100%')
  }
}

/** 分段/选项 chip（选中 = primary 底白字，未选 = surfaceAlt 底正文色；胶囊圆角走 r_pill）。
 *  compact = 四钮同行档（相关改进）：缩 padding/字号，保证四档一行不换行。 */
@ComponentV2
export struct OptionChip {
  @Param label: ResourceStr = '';
  @Param active: boolean = false;
  @Param compact: boolean = false;
  @Param onTap: () => void = () => {
  };

  build() {
    Text(this.label)
      .fontSize(this.compact ? 12 : 13)
      .maxLines(1)
      .textOverflow({ overflow: TextOverflow.Ellipsis })
      .fontColor(this.active ? $r('app.color.c_on_brand') : $r('app.color.c_text'))
      .backgroundColor(this.active ? $r('app.color.c_primary') : $r('app.color.c_surface_alt'))
      .borderRadius($r('app.float.r_pill'))
      .height($r('app.float.mobile_touch_target_min'))
      .padding({ left: this.compact ? 8 : 14, right: this.compact ? 8 : 14 })
      .textAlign(TextAlign.Center)
      .onClick(() => this.onTap())
  }
}

/** 分组标题（xs 灰，600）。 */
@ComponentV2
export struct GroupTitle {
  @Param label: ResourceStr = '';

  build() {
    Text(this.label)
      .fontSize(13)
      .fontWeight(600)
      .fontColor($r('app.color.c_text_secondary'))
      .width('100%')
      .padding({ left: $r('app.float.mobile_gutter_edge'), top: 14, bottom: 6 })
  }
}

// ─────────────────────────────────────────────────────────────
// 账户管理
// ─────────────────────────────────────────────────────────────

@ComponentV2
export struct AccountsPane {
  @Param onBack: () => void = () => {
  };
  /** 进入添加账户（宿主推 wizard 全屏流，复用 AccountWizardPane）。 */
  @Param onAddAccount: () => void = () => {
  };
  /** 账户增删后通知宿主刷新账户/文件夹分组（Index 重载 accounts + foldersByAccount）。 */
  @Param onAccountsChanged: () => void = () => {
  };
  /** 宿主账户列表变更计数（向导完成后 +1 → 本页重载）。 */
  @Param refreshTick: number = 0;
  /** 有效账户上限（-1 = 不限；VIP 激活后由宿主刷新）。 */
  @Param accountLimit: number = -1;
  @Local accounts: AccountDto[] = [];
  @Local loading: boolean = true;
  @Local errorText: string = '';
  @Local busyId: number = -1;
  /** 待确认删除的账户 id（-1 = 无）；行内二次确认（同 RulesPane 惯例）。 */
  @Local confirmId: number = -1;

  private resStr(res: Resource, ...args: string[]): string {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return '';
    }
    try {
      return ctx.resourceManager.getStringSync(res.id, ...args);
    } catch (err) {
      // 资源读取失败（resId 非法等）：绝不抛给 UI，留痕后回空串
      hilog.warn(0x0000, 'ResStr', 'getStringSync failed: %{public}s', JSON.stringify(err));
      return '';
    }
  }

  aboutToAppear(): void {
    this.refresh();
  }

  @Monitor('refreshTick')
  onRefreshTick(): void {
    this.refresh();
  }

  private async refresh(): Promise<void> {
    this.loading = true;
    this.errorText = '';
    try {
      this.accounts = await JmailRepository.listAccounts();
    } catch (e) {
      this.accounts = [];
      this.errorText = (e as Error).message;
    }
    this.loading = false;
  }

  /**
   * 删除账户（相关改进 实装）：核心 deleteAccount(accountId, purge=false) 软删——
   * 删本机账户配置；邮件数据保留可恢复，重新添加账户可恢复访问（三端统一口径，对齐 Windows SettingsView）。
   */
  private async removeAccount(a: AccountDto): Promise<void> {
    if (this.busyId !== -1) {
      return;
    }
    this.confirmId = -1;
    this.busyId = a.id;
    try {
      await JmailRepository.deleteAccount(a.id);
      invalidateFolders(a.id); // 删除账户后清除该账户的 folder 缓存
      this.onAccountsChanged(); // 宿主同步移除已删除账户的文件夹分组
      toast(this.resStr($r('app.string.accounts_deleted')));
      await this.refresh();
    } catch (e) {
      const msg = (e as Error).message;
      this.errorText = this.resStr($r('app.string.accounts_delete_failed_fmt'), msg);
      toast(this.resStr($r('app.string.accounts_delete_failed_fmt'), msg));
    } finally {
      this.busyId = -1;
    }
  }

  /** 是否已达账户上限（`accountLimit < 0` = 不限，永不拦截）。 */
  private atLimit(): boolean {
    return atAccountLimit(this.accountLimit, this.accounts.length);
  }

  build() {
    Column() {
      SubPageHeader({ title: $r('app.string.settings_row_account'), onBack: () => this.onBack() })

      if (this.loading) {
        Column({ space: 8 }) {
          LoadingProgress()
            .width(28)
            .height(28)
            .color($r('app.color.c_primary'))
          Text($r('app.string.common_loading'))
            .fontSize(12)
            .fontColor($r('app.color.c_text_secondary'))
        }
        .width('100%')
        .layoutWeight(1)
        .justifyContent(FlexAlign.Center)
        .backgroundColor($r('app.color.c_bg'))
      } else if (this.accounts.length === 0) {
        Column({ space: 10 }) {
          Image($r('app.media.icon'))
            .width(64)
            .height(64)
            .opacity(0.35)
          Text($r('app.string.accounts_empty'))
            .fontSize(16)
            .fontWeight(600)
            .fontColor($r('app.color.c_text_secondary'))
          Text($r('app.string.accounts_empty_note'))
            .fontSize(12)
            .fontColor($r('app.color.c_text_secondary'))
            .textAlign(TextAlign.Center)
          Button($r('app.string.drawer_add_account'))
            .height($r('app.float.mobile_touch_target_min'))
            .backgroundColor($r('app.color.c_primary'))
            .fontColor($r('app.color.c_on_brand'))
            .fontSize(14)
            .onClick(() => this.onAddAccount())
        }
        .width('100%')
        .layoutWeight(1)
        .padding({ left: $r('app.float.mobile_gutter_edge'), right: $r('app.float.mobile_gutter_edge') })
        .justifyContent(FlexAlign.Center)
        .backgroundColor($r('app.color.c_bg'))
      } else {
        List({ space: 0 }) {
          ForEach(this.accounts, (a: AccountDto) => {
            ListItem() {
              Column({ space: 0 }) {
                Row({ space: 10 }) {
                  // 账户色标（AccountDto.color 原值；缺失用 primary 兜底）——8vp 竖条语义（docs/10 §2.2）
                  Divider()
                    .vertical(true)
                    .strokeWidth(8)
                    .height($r('app.float.mobile_avatar_size'))
                    .color(a.color !== null && a.color !== '' ? a.color : $r('app.color.c_primary'))
                  Column({ space: 2 }) {
                    Text(a.displayName !== null && a.displayName !== '' ? a.displayName : a.email)
                      .fontSize(14)
                      .fontWeight(600)
                      .fontColor($r('app.color.c_text'))
                      .maxLines(1)
                      .textOverflow({ overflow: TextOverflow.Ellipsis })
                    Text(a.email)
                      .fontSize(12)
                      .fontColor($r('app.color.c_text_secondary'))
                      .maxLines(1)
                      .textOverflow({ overflow: TextOverflow.Ellipsis })
                  }
                  .layoutWeight(1)
                  .alignItems(HorizontalAlign.Start)
                  // 删除入口：可点容器 + testTag（自动化判据；宽度≥48vp 命中区）
                  Column() {
                    Text($r('app.string.common_delete'))
                      .fontSize(12)
                      .fontColor($r('app.color.c_danger'))
                  }
                  .height($r('app.float.mobile_touch_target_min'))
                  .justifyContent(FlexAlign.Center)
                  .padding({ left: 8, right: 4 })
                  .id('acct_delete_btn')
                  .onClick(() => {
                    if (this.busyId === -1) {
                      this.confirmId = a.id;
                    }
                  })
                  .accessibilityText($r('app.string.common_delete'))
                }
                .width('100%')
                .height($r('app.float.mobile_setting_row_height'))
                .padding({ left: $r('app.float.mobile_gutter_edge'), right: 12 })
                .backgroundColor($r('app.color.c_surface'))

                // 行内二次确认（禁止无确认直接删；后果文案：删本机账户配置，邮件数据保留可恢复）
                if (this.confirmId === a.id) {
                  Row({ space: 8 }) {
                    Text(this.resStr($r('app.string.accounts_delete_confirm_fmt'), a.email))
                      .fontSize(12)
                      .fontColor($r('app.color.c_text'))
                      .layoutWeight(1)
                      .maxLines(3)
                    Button($r('app.string.common_cancel'))
                      .height($r('app.float.mobile_touch_target_min'))
                      .backgroundColor($r('app.color.c_surface_alt'))
                      .fontColor($r('app.color.c_text_secondary'))
                      .fontSize(13)
                      .onClick(() => {
                        this.confirmId = -1;
                      })
                    Button($r('app.string.common_delete'))
                      .height($r('app.float.mobile_touch_target_min'))
                      .backgroundColor($r('app.color.c_danger'))
                      .fontColor($r('app.color.c_on_brand'))
                      .fontSize(13)
                      .enabled(this.busyId !== a.id)
                      .id('acct_delete_confirm')
                      .onClick(() => {
                        this.removeAccount(a);
                      })
                  }
                  .width('100%')
                  .padding({ left: $r('app.float.mobile_gutter_edge'), right: $r('app.float.mobile_gutter_edge'), top: 8, bottom: 8 })
                  .backgroundColor($r('app.color.c_surface'))
                }

                // 行间分隔
                Divider()
                  .color($r('app.color.c_border'))
                  .strokeWidth(1)
              }
              .width('100%')
            }
          }, (a: AccountDto) => `acc-${a.id}`)
        }
        .width('100%')
        .layoutWeight(1)
        .backgroundColor($r('app.color.c_bg'))
        .scrollBar(BarState.Auto)
      }

      if (this.errorText !== '') {
        Text(this.errorText)
          .fontSize(12)
          .fontColor($r('app.color.c_danger'))
          .width('100%')
          .padding({
            left: $r('app.float.mobile_gutter_edge'),
            right: $r('app.float.mobile_gutter_edge'),
            top: 8,
            bottom: 8
          })
          .backgroundColor($r('app.color.c_surface'))
      }

      // 底部添加账户（列表态也常驻，便于加第二账户）
      if (this.accounts.length > 0) {
        // T5：limit >= 0 且已达上限 → 显式说明（含去 VIP 的路径）并停用入口；
        // limit = -1（VIP 不限）→ 本条永不渲染，入口常开。
        if (this.atLimit()) {
          Text(this.resStr($r('app.string.accounts_limit_reached_fmt'), `${this.accountLimit}`))
            .fontSize(12)
            .fontColor($r('app.color.c_warning'))
            .width('100%')
            .padding({
              left: $r('app.float.mobile_gutter_edge'),
              right: $r('app.float.mobile_gutter_edge'),
              top: 8
            })
        }
        Button($r('app.string.drawer_add_account'))
          .width('100%')
          .height($r('app.float.mobile_touch_target_min'))
          .backgroundColor(this.atLimit() ? $r('app.color.c_surface_alt') : $r('app.color.c_primary'))
          .fontColor(this.atLimit() ? $r('app.color.c_text_secondary') : $r('app.color.c_on_brand'))
          .fontSize(14)
          .enabled(!this.atLimit())
          .accessibilityText($r('app.string.drawer_add_account'))
          .margin({
            left: $r('app.float.mobile_gutter_edge'),
            right: $r('app.float.mobile_gutter_edge'),
            top: 8,
            bottom: 8
          })
          .onClick(() => this.onAddAccount())
      }
    }
    .width('100%')
    .height('100%')
    .backgroundColor($r('app.color.c_bg'))
    .alignItems(HorizontalAlign.Start)
  }
}

// ─────────────────────────────────────────────────────────────
// 外观（主题三态 / 字号档 / 列表密度）
// ─────────────────────────────────────────────────────────────

@ComponentV2
export struct AppearancePane {
  @Param onBack: () => void = () => {
  };
  /** 偏好变更回调（宿主 Index 壳据此更新字号/密度透传参数）。 */
  @Param onChanged: (settings: ThemeSettings) => void = (settings: ThemeSettings) => {
  };
  @Local themeMode: string = ThemePrefs.SYSTEM;
  @Local fontScale: string = ThemePrefs.FONT_STANDARD;
  @Local density: string = ThemePrefs.DENSITY_COMFORTABLE;

  @Local gesturesEnabled: boolean = true;

  aboutToAppear(): void {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    const s = ThemePrefs.readSync(ctx);
    this.themeMode = s.themeMode;
    this.fontScale = s.fontScale;
    this.density = s.density;
    this.gesturesEnabled = s.gesturesEnabled;
  }

  private notify(): void {
    const s = new ThemeSettings();
    s.themeMode = this.themeMode;
    s.fontScale = this.fontScale;
    s.density = this.density;
    s.gesturesEnabled = this.gesturesEnabled;
    this.onChanged(s);
  }

  private pickTheme(mode: string): void {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    this.themeMode = mode;
    ThemePrefs.setThemeSync(ctx, mode); // 写盘 + setColorMode（resources/dark 整体切换）
    this.notify();
  }

  private pickFont(scale: string): void {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    this.fontScale = scale;
    ThemePrefs.setFontScaleSync(ctx, scale);
    this.notify();
  }

  private pickDensity(density: string): void {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    this.density = density;
    ThemePrefs.setDensitySync(ctx, density);
    this.notify();
  }

  /** 列表手势开关（docs/10 §5.1：可关；关后行不响应左右滑，动作仍可从长按菜单完成）。 */
  private pickGestures(enabled: boolean): void {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    this.gesturesEnabled = enabled;
    ThemePrefs.setGesturesSync(ctx, enabled);
    this.notify();
  }

  build() {
    Column() {
      SubPageHeader({ title: $r('app.string.settings_row_appearance'), onBack: () => this.onBack() })

      Scroll() {
        Column({ space: 4 }) {
          GroupTitle({ label: $r('app.string.appearance_theme_group') })
          Row({ space: 8 }) {
            OptionChip({
              label: $r('app.string.appearance_theme_system'),
              active: this.themeMode === ThemePrefs.SYSTEM,
              onTap: (): void => this.pickTheme(ThemePrefs.SYSTEM)
            })
            OptionChip({
              label: $r('app.string.appearance_theme_light'),
              active: this.themeMode === ThemePrefs.LIGHT,
              onTap: (): void => this.pickTheme(ThemePrefs.LIGHT)
            })
            OptionChip({
              label: $r('app.string.appearance_theme_dark'),
              active: this.themeMode === ThemePrefs.DARK,
              onTap: (): void => this.pickTheme(ThemePrefs.DARK)
            })
          }
          .width('100%')
          .padding({ left: $r('app.float.mobile_gutter_edge'), right: $r('app.float.mobile_gutter_edge') })

          GroupTitle({ label: $r('app.string.appearance_font_group') })
          Row({ space: 8 }) {
            OptionChip({
              label: $r('app.string.appearance_font_standard'),
              active: this.fontScale === ThemePrefs.FONT_STANDARD,
              onTap: (): void => this.pickFont(ThemePrefs.FONT_STANDARD)
            })
            OptionChip({
              label: $r('app.string.appearance_font_large'),
              active: this.fontScale === ThemePrefs.FONT_LARGE,
              onTap: (): void => this.pickFont(ThemePrefs.FONT_LARGE)
            })
          }
          .width('100%')
          .padding({ left: $r('app.float.mobile_gutter_edge'), right: $r('app.float.mobile_gutter_edge') })

          GroupTitle({ label: $r('app.string.appearance_density_group') })
          Row({ space: 8 }) {
            OptionChip({
              label: $r('app.string.appearance_density_comfortable'),
              active: this.density === ThemePrefs.DENSITY_COMFORTABLE,
              onTap: (): void => this.pickDensity(ThemePrefs.DENSITY_COMFORTABLE)
            })
            OptionChip({
              label: $r('app.string.appearance_density_compact'),
              active: this.density === ThemePrefs.DENSITY_COMPACT,
              onTap: (): void => this.pickDensity(ThemePrefs.DENSITY_COMPACT)
            })
          }
          .width('100%')
          .padding({ left: $r('app.float.mobile_gutter_edge'), right: $r('app.float.mobile_gutter_edge') })

          Text($r('app.string.appearance_note'))
            .fontSize(12)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
            .padding({
              left: $r('app.float.mobile_gutter_edge'),
              right: $r('app.float.mobile_gutter_edge'),
              top: 16
            })

          // 列表手势开关（长按多选/⋯ 菜单为无障碍冗余入口，关手势不影响功能可达）
          GroupTitle({ label: $r('app.string.appearance_gesture_group') })
          Row({ space: 12 }) {
            Text($r('app.string.appearance_gesture_note'))
              .fontSize(12)
              .fontColor($r('app.color.c_text_secondary'))
              .layoutWeight(1)
            Toggle({ type: ToggleType.Switch, isOn: this.gesturesEnabled })
              .selectedColor($r('app.color.c_primary'))
              .switchPointColor($r('app.color.c_on_brand'))
              .width(40)
              .height(22)
              .onChange((isOn: boolean) => {
                this.pickGestures(isOn);
              })
          }
          .width('100%')
          .padding({
            left: $r('app.float.mobile_gutter_edge'),
            right: $r('app.float.mobile_gutter_edge'),
            top: 4,
            bottom: 8
          })
        }
        .width('100%')
        .alignItems(HorizontalAlign.Start)
        .padding({ bottom: 24 })
      }
      .width('100%')
      .layoutWeight(1)
      .align(Alignment.TopStart)
    }
    .width('100%')
    .height('100%')
    .backgroundColor($r('app.color.c_bg'))
    .alignItems(HorizontalAlign.Start)
  }
}

// ─────────────────────────────────────────────────────────────
// 发件箱 / 草稿箱（设计项）
// ─────────────────────────────────────────────────────────────

@ComponentV2
export struct OutboxPane {
  @Param onBack: () => void = () => {
  };
  /** 草稿行点击 → 撰写页续写（携带原草稿内容）。 */
  @Param onOpenDraft: (message: MessageDto) => void = (message: MessageDto) => {
  };
  @Local accounts: AccountDto[] = [];
  @Local accountId: number = -1;
  /** 段：sent | drafts | scheduled（定时发送清单来自 listScheduled）。 */
  @Local segment: string = SpecialUse.SENT;
  @Local rows: ThreadDto[] = [];
  @Local scheduled: ScheduledDto[] = [];
  @Local loading: boolean = false;
  @Local errorText: string = '';
  @Local noFolder: boolean = false;
  @Local folderName: string = '';

  private resStr(res: Resource, ...args: string[]): string {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return '';
    }
    try {
      return ctx.resourceManager.getStringSync(res.id, ...args);
    } catch (err) {
      // 资源读取失败（resId 非法等）：绝不抛给 UI，留痕后回空串
      hilog.warn(0x0000, 'ResStr', 'getStringSync failed: %{public}s', JSON.stringify(err));
      return '';
    }
  }

  aboutToAppear(): void {
    this.loadAccounts();
  }

  private async loadAccounts(): Promise<void> {
    try {
      this.accounts = await JmailRepository.listAccounts();
      if (this.accounts.length > 0) {
        this.accountId = this.accounts[0].id;
        await this.loadFolder();
      }
    } catch (e) {
      this.errorText = (e as Error).message;
    }
  }

  private async loadFolder(): Promise<void> {
    if (this.accountId < 0) {
      return;
    }
    this.loading = true;
    this.errorText = '';
    this.noFolder = false;
    this.rows = [];
    this.scheduled = [];
    try {
      if (this.segment === 'scheduled') {
        // 定时发送清单（跨账户，核心 listScheduled 不带账户过滤 → 本地按当前账户筛）
        const all = await JmailRepository.listScheduled();
        const mine: ScheduledDto[] = [];
        for (const s of all) {
          if (s.accountId === this.accountId) {
            mine.push(s);
          }
        }
        this.scheduled = mine;
        this.loading = false;
        return;
      }
      const folder: FolderDto | null = await resolveSpecialFolder(this.accountId, this.segment);
      if (folder === null) {
        this.noFolder = true;
        this.folderName = this.resStr(this.segment === SpecialUse.DRAFTS
          ? $r('app.string.drawer_folder_drafts') : $r('app.string.drawer_folder_sent'));
      } else {
        this.rows = await JmailRepository.listThreads(this.accountId, folder.id, 0, SUBPAGE_LIMIT);
      }
    } catch (e) {
      this.errorText = (e as Error).message;
    }
    this.loading = false;
  }

  /** 撤销定时发送（outbox id 为键）。 */
  private async cancelScheduledItem(item: ScheduledDto): Promise<void> {
    try {
      await JmailRepository.cancelScheduled(item.outboxId);
      toast(this.resStr($r('app.string.scheduled_cancelled')));
      await this.loadFolder();
    } catch (e) {
      toast(this.resStr($r('app.string.action_failed_fmt'), (e as Error).message));
    }
  }

  /**
   * 草稿续写：listThreads 的会话行 → 取该会话最后一封（getMessage 拿全文，含 recipients），
   * 交给宿主预填撰写页（宿主记 draftMessageId 以便保存替换 / 删除草稿）。
   */
  private async openDraft(t: ThreadDto): Promise<void> {
    try {
      const msg = await JmailRepository.getMessage(t.lastMessageId);
      this.onOpenDraft(msg);
    } catch (e) {
      toast(this.resStr($r('app.string.action_failed_fmt'), (e as Error).message));
    }
  }

  build() {
    Column() {
      SubPageHeader({ title: $r('app.string.settings_row_outbox'), onBack: () => this.onBack() })

      if (this.accounts.length === 0) {
        // 无账户空态（§4 #21 四类空态之一）
        Column({ space: 10 }) {
          Image($r('app.media.icon'))
            .width(64)
            .height(64)
            .opacity(0.35)
          Text($r('app.string.outbox_no_account'))
            .fontSize(16)
            .fontWeight(600)
            .fontColor($r('app.color.c_text_secondary'))
        }
        .width('100%')
        .layoutWeight(1)
        .justifyContent(FlexAlign.Center)
        .backgroundColor($r('app.color.c_bg'))
      } else {
        // 账户切换（多账户时出现）
        if (this.accounts.length > 1) {
          Row({ space: 8 }) {
            ForEach(this.accounts, (a: AccountDto) => {
              OptionChip({
                label: a.displayName !== null && a.displayName !== '' ? a.displayName : a.email,
                active: this.accountId === a.id,
                onTap: (): void => {
                  this.accountId = a.id;
                  this.loadFolder();
                }
              })
            }, (a: AccountDto) => `outbox-acc-${a.id}`)
          }
          .width('100%')
          .padding({
            left: $r('app.float.mobile_gutter_edge'),
            right: $r('app.float.mobile_gutter_edge'),
            top: 8
          })
        }

        // 段切换：已发送 / 草稿箱（special-use \Sent / \Drafts）
        Row({ space: 8 }) {
          OptionChip({
            label: $r('app.string.drawer_folder_sent'),
            active: this.segment === SpecialUse.SENT,
            onTap: (): void => {
              this.segment = SpecialUse.SENT;
              this.loadFolder();
            }
          })
          OptionChip({
            label: $r('app.string.drawer_folder_drafts'),
            active: this.segment === SpecialUse.DRAFTS,
            onTap: (): void => {
              this.segment = SpecialUse.DRAFTS;
              this.loadFolder();
            }
          })
          OptionChip({
            label: $r('app.string.outbox_segment_scheduled'),
            active: this.segment === 'scheduled',
            onTap: (): void => {
              this.segment = 'scheduled';
              this.loadFolder();
            }
          })
        }
        .width('100%')
        .padding({
          left: $r('app.float.mobile_gutter_edge'),
          right: $r('app.float.mobile_gutter_edge'),
          top: 8,
          bottom: 8
        })

        Divider()
          .color($r('app.color.c_border'))
          .strokeWidth(1)

        if (this.loading) {
          Column({ space: 8 }) {
            LoadingProgress()
              .width(28)
              .height(28)
              .color($r('app.color.c_primary'))
            Text($r('app.string.common_loading'))
              .fontSize(12)
              .fontColor($r('app.color.c_text_secondary'))
          }
          .width('100%')
          .layoutWeight(1)
          .justifyContent(FlexAlign.Center)
        } else if (this.segment === 'scheduled') {
          if (this.scheduled.length === 0) {
            Text($r('app.string.scheduled_empty'))
              .fontSize(14)
              .fontColor($r('app.color.c_text_secondary'))
              .width('100%')
              .textAlign(TextAlign.Center)
              .layoutWeight(1)
          } else {
            List({ space: 0 }) {
              ForEach(this.scheduled, (s: ScheduledDto) => {
                ListItem() {
                  Row({ space: 8 }) {
                    Column({ space: 2 }) {
                      Text(s.subject !== null && s.subject !== '' ? s.subject : this.resStr($r('app.string.read_no_subject')))
                        .fontSize(14)
                        .fontWeight(600)
                        .fontColor($r('app.color.c_text'))
                        .maxLines(1)
                        .textOverflow({ overflow: TextOverflow.Ellipsis })
                      Text(`${this.resStr($r('app.string.scheduled_at_fmt'), formatMailTime(s.scheduledAt))} · ${s.state}`)
                        .fontSize(12)
                        .fontColor($r('app.color.c_text_secondary'))
                        .maxLines(1)
                    }
                    .layoutWeight(1)
                    .alignItems(HorizontalAlign.Start)
                    Text($r('app.string.scheduled_cancel'))
                      .fontSize(13)
                      .fontColor($r('app.color.c_danger'))
                      .height($r('app.float.mobile_touch_target_min'))
                      .padding({ left: 8, right: 8 })
                      .textAlign(TextAlign.Center)
                      .onClick(() => {
                        this.cancelScheduledItem(s);
                      })
                  }
                  .width('100%')
                  .height($r('app.float.mobile_thread_row_height'))
                  .padding({ left: $r('app.float.mobile_gutter_edge'), right: 12 })
                  .backgroundColor($r('app.color.c_surface'))
                }
              }, (s: ScheduledDto) => `sched-${s.outboxId}`)
            }
            .width('100%')
            .layoutWeight(1)
            .divider({ strokeWidth: 1, color: $r('app.color.c_border'), startMargin: 24 })
          }
        } else if (this.errorText !== '') {
          Column({ space: 10 }) {
            Text(this.errorText)
              .fontSize(12)
              .fontColor($r('app.color.c_danger'))
              .textAlign(TextAlign.Center)
            Button($r('app.string.common_retry'))
              .height($r('app.float.mobile_touch_target_min'))
              .backgroundColor($r('app.color.c_surface_alt'))
              .fontColor($r('app.color.c_text'))
              .fontSize(14)
              .onClick(() => {
                this.loadFolder();
              })
          }
          .width('100%')
          .layoutWeight(1)
          .justifyContent(FlexAlign.Center)
        } else if (this.noFolder) {
          Text(this.resStr($r('app.string.outbox_no_folder_fmt'), this.folderName))
            .fontSize(14)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
            .textAlign(TextAlign.Center)
            .layoutWeight(1)
        } else if (this.rows.length === 0) {
          Text($r('app.string.outbox_empty'))
            .fontSize(14)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
            .textAlign(TextAlign.Center)
            .layoutWeight(1)
        } else {
          List({ space: 0 }) {
            ForEach(this.rows, (t: ThreadDto) => {
              ListItem() {
                Row({ space: 12 }) {
                  Text(t.fromText.trim().charAt(0).toUpperCase())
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
                      Text(t.subject ?? this.resStr($r('app.string.read_no_subject')))
                        .fontSize(14)
                        .fontWeight(600)
                        .fontColor($r('app.color.c_text'))
                        .layoutWeight(1)
                        .maxLines(1)
                        .textOverflow({ overflow: TextOverflow.Ellipsis })
                      Text(formatMailTime(t.lastAt))
                        .fontSize(12)
                        .fontColor($r('app.color.c_text_secondary'))
                    }
                    .width('100%')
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
                // 草稿：点行进撰写续写；已发送：只读展示（点击无撰写语义）
                .onClick(() => {
                  if (this.segment === SpecialUse.DRAFTS) {
                    this.openDraft(t);
                  }
                })
              }
            }, (t: ThreadDto) => `outbox-th-${t.threadId}`)
          }
          .width('100%')
          .layoutWeight(1)
          .divider({
            strokeWidth: 1,
            color: $r('app.color.c_border'),
            startMargin: 64,
            endMargin: 24
          })
        }

        // 失败队列：核心未导出 outbox 队列查询/重试接口 → 明确标注「暂不可用」，
        // 不做假重试按钮（docs/10 §5.6 前置核对：能力缺失则降级，不阻断其余）。
        Column({ space: 6 }) {
          Row({ space: 8 }) {
            Text($r('app.string.outbox_failed_group'))
              .fontSize(13)
              .fontWeight(600)
              .fontColor($r('app.color.c_text'))
              .layoutWeight(1)
            Text($r('app.string.outbox_unavailable'))
              .fontSize(12)
              .fontColor($r('app.color.c_warning'))
          }
          .width('100%')
          Text($r('app.string.outbox_failed_note'))
            .fontSize(12)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
        }
        .width('100%')
        .padding({
          left: $r('app.float.mobile_gutter_edge'),
          right: $r('app.float.mobile_gutter_edge'),
          top: 10,
          bottom: 12
        })
        .backgroundColor($r('app.color.c_surface'))
        .border({ width: { top: 1 }, color: { top: $r('app.color.c_border') } })
      }
    }
    .width('100%')
    .height('100%')
    .backgroundColor($r('app.color.c_bg'))
    .alignItems(HorizontalAlign.Start)
  }
}

// ─────────────────────────────────────────────────────────────
// 关于
// ─────────────────────────────────────────────────────────────

@ComponentV2
export struct AboutPane {
  @Param onBack: () => void = () => {
  };
  /** 0.8.20 OTA：跳「检查更新」子页（宿主 Index 推栈 update）。 */
  @Param onOpenUpdate: () => void = () => {
  };
  @Local version: string = '-';
  @Local buildStamp: string = BUILD_STAMP;
  @Local openError: string = '';
  /** 凭据库形态真实值（H1 / 相关改进：core keystoreKind() 实值，不再隐藏）。 */
  @Local keystoreKind: string = '-';

  aboutToAppear(): void {
    try {
      // 版本号运行时真值（AppScope/app.json5 versionName 编进 bundle，与 项目工程规范 规范 5 同源）
      const info = bundleManager.getBundleInfoForSelfSync(bundleManager.BundleFlag.GET_BUNDLE_INFO_DEFAULT);
      this.version = info.versionName;
    } catch (e) {
      this.openError = (e as Error).message;
    }
    this.loadKeystoreKind();
  }

  /** keystoreKind 如实展示：portable-master-password = 持久库；ephemeral = 内存档（会丢数据）。 */
  private async loadKeystoreKind(): Promise<void> {
    try {
      const kind = await JmailRepository.keystoreKind();
      this.keystoreKind = kind !== '' ? kind : '-';
    } catch (e) {
      this.keystoreKind = `-（${(e as Error).message}）`;
    }
  }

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

  /** 官网：系统浏览器打开（docs/10 §4 #18 外链走系统浏览器口径）。 */
  private openSite(): void {
    this.openError = '';
    try {
      const ctx = this.getUIContext().getHostContext();
      if (ctx === undefined) {
        return;
      }
      const abilityCtx = ctx as common.UIAbilityContext;
      abilityCtx.openLink(WEBSITE_URL).catch((e: Error) => {
        this.openError = e.message;
        toast(e.message);
      });
    } catch (e) {
      this.openError = (e as Error).message;
      toast((e as Error).message);
    }
  }

  @Builder
  infoLine(label: ResourceStr, value: string) {
    Row({ space: 8 }) {
      Text(label)
        .fontSize(14)
        .fontColor($r('app.color.c_text'))
        .constraintSize({ minWidth: 96 })
      Text(value)
        .fontSize(14)
        .fontColor($r('app.color.c_text_secondary'))
        .layoutWeight(1)
        .maxLines(2)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
    }
    .width('100%')
    .height($r('app.float.mobile_setting_row_height'))
    .padding({ left: $r('app.float.mobile_gutter_edge'), right: $r('app.float.mobile_gutter_edge') })
    .backgroundColor($r('app.color.c_surface'))
  }

  build() {
    Column() {
      SubPageHeader({ title: $r('app.string.settings_row_about'), onBack: () => this.onBack() })

      Scroll() {
        Column() {
          // 品牌区（规范 8：LOGO 图 + 「J」红 + 「mail」正文色双 Text，不得整串拼接）
          Row({ space: 6 }) {
            Image($r('app.media.logo_plate'))
              .width(40)
              .height(40)
              .alt($r('app.media.logo_plate'))
            Text('J')
              .fontSize(24)
              .fontWeight(600)
              .fontColor($r('app.color.brand_j'))
            Text($r('app.string.brand_word_mail'))
              .fontSize(24)
              .fontWeight(600)
              .fontColor($r('app.color.brand_mail'))
          }
          .width('100%')
          .padding({
            left: $r('app.float.mobile_gutter_edge'),
            right: $r('app.float.mobile_gutter_edge'),
            top: 20,
            bottom: 12
          })
          .alignItems(VerticalAlign.Center)

          Text($r('app.string.tagline'))
            .fontSize(12)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
            .padding({ left: $r('app.float.mobile_gutter_edge'), right: $r('app.float.mobile_gutter_edge'), bottom: 12 })

          this.infoLine($r('app.string.about_version'), this.version)
          Divider()
            .color($r('app.color.c_border'))
            .strokeWidth(1)
          this.infoLine($r('app.string.about_build'), this.buildStamp)
          Divider()
            .color($r('app.color.c_border'))
            .strokeWidth(1)
          // H1：凭据库形态实值（portable-master-password = 持久 SQLCipher；ephemeral = 内存档）
          this.infoLine($r('app.string.about_keystore'), this.keystoreKind)
          Divider()
            .color($r('app.color.c_border'))
            .strokeWidth(1)
          this.infoLine($r('app.string.about_license'), this.resStr($r('app.string.about_license_value')))

          // 0.8.20 OTA 开发阶段：检查更新入口（设置 → 关于 → 检查更新；独立子页含当前/最新/notes/自动检查/beta）
          Row({ space: 8 }) {
            Text($r('app.string.settings_row_update'))
              .fontSize(14)
              .fontColor($r('app.color.c_text'))
              .constraintSize({ minWidth: 96 })
            Blank()
            Text('›')
              .fontSize(16)
              .fontColor($r('app.color.c_text_secondary'))
          }
          .width('100%')
          .height($r('app.float.mobile_setting_row_height'))
          .padding({ left: $r('app.float.mobile_gutter_edge'), right: 16 })
          .backgroundColor($r('app.color.c_surface'))
          .accessibilityText($r('app.string.settings_row_update'))
          .onClick(() => this.onOpenUpdate())

          // 官网（真实外链，失败原文上浮）
          Row({ space: 8 }) {
            Text($r('app.string.about_website'))
              .fontSize(14)
              .fontColor($r('app.color.c_text'))
              .constraintSize({ minWidth: 96 })
            Text(WEBSITE_URL)
              .fontSize(14)
              .fontColor($r('app.color.c_primary'))
              .layoutWeight(1)
              .maxLines(1)
              .textOverflow({ overflow: TextOverflow.Ellipsis })
            Text('›')
              .fontSize(16)
              .fontColor($r('app.color.c_text_secondary'))
          }
          .width('100%')
          .height($r('app.float.mobile_setting_row_height'))
          .padding({ left: $r('app.float.mobile_gutter_edge'), right: 16 })
          .backgroundColor($r('app.color.c_surface'))
          .onClick(() => this.openSite())

          if (this.openError !== '') {
            Text(this.openError)
              .fontSize(12)
              .fontColor($r('app.color.c_danger'))
              .width('100%')
              .padding({
                left: $r('app.float.mobile_gutter_edge'),
                right: $r('app.float.mobile_gutter_edge'),
                top: 8
              })
          }

          Text($r('app.string.about_copyright'))
            .fontSize(12)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
            .textAlign(TextAlign.Center)
            .padding({ top: 24, bottom: 24 })
        }
        .width('100%')
        .alignItems(HorizontalAlign.Start)
      }
      .width('100%')
      .layoutWeight(1)
      .align(Alignment.TopStart)
    }
    .width('100%')
    .height('100%')
    .backgroundColor($r('app.color.c_bg'))
    .alignItems(HorizontalAlign.Start)
  }
}

// ─────────────────────────────────────────────────────────────
// VIP 会员（方案 §9.4 鸿蒙 P4②：设置 → VIP 三态 / 激活 / 解除 / 到期续费）
// ─────────────────────────────────────────────────────────────

/**
 * VIP 页（设置 → VIP）。
 *
 * 三态判据见 `commons/VipStatus.vipStateOf`（只看 core 的 valid/expired，**不看 message 文本**）：
 * - `none`    未激活 → 输入框 + 「粘贴」+「激活」
 * - `active`  已激活 → 邮箱 + 到期日（永久显示「永久」）+「解除激活」（二次确认）
 * - `expired` 已过期 → 保留激活入口 +「续费」（/renew.html）+ 软降级说明（不删账户，只是不能新增）
 *
 * 纪律：
 * 1. 结果文案**一律用 core 返回的 message**（`coreMsg`），本页不自造「激活成功/失败」措辞——
 *    码格式错 / 签名失败 / 占位公钥 / 已过期 / 永久 的区分全在 core 文案里（方案 §5.2）。
 * 2. 状态变更后回调 `onVipChanged`，宿主重读 `effectiveAccountLimit`（T5：激活/解除各刷新一次）。
 * 3. 可点击节点必须自带 `accessibilityText`：只挂在图标/文本上时语义节点 bounds 为 0，
 *    读屏与自动化都点不到（Jmail 真机实测教训）。
 */
@ComponentV2
export struct VipPane {
  @Param onBack: () => void = () => {
  };
  /** 激活/解除成功 → 宿主刷新账户上限（-1 = 不限）。 */
  @Param onVipChanged: () => void = () => {
  };
  /**
   * 当前**生效**的账户上限（宿主从 `effectiveAccountLimit` 取；-1 = 不限）。
   *
   * 为什么要这个参数：本页原先只有"账户数量不限"这类**条件式**说明，**没有常驻数值行**，
   * 导致"VIP 生效 = 上限变为不限"这条判据在 UI 上**无法被观测**（真机验收时 P2 只能记弱证据）。
   * 现在把上限做成常驻行：未激活显示 `5`、已激活显示「不限」、解除后回到 `5`——任何时刻都可读数。
   */
  @Param accountLimit: number = -1;
  @Local state: string = VIP_STATE_LOADING;
  @Local email: string = '';
  /** 到期时间（unix 秒；-1 = 无 payload 或永久）。 */
  @Local expiresAt: number = -1;
  /** core 原文（状态 / 激活结果 / 过期原因），原样展示。 */
  @Local coreMsg: string = '';
  @Local codeInput: string = '';
  @Local busy: boolean = false;
  /** 解除激活的二次确认（破坏性操作不一步到位）。 */
  @Local confirmDeactivate: boolean = false;
  @Local linkError: string = '';

  aboutToAppear(): void {
    this.loadStatus();
  }

  private resStr(res: Resource, ...args: string[]): string {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return '';
    }
    try {
      return ctx.resourceManager.getStringSync(res.id, ...args);
    } catch (err) {
      // 资源读取失败（resId 非法等）：绝不抛给 UI，留痕后回空串
      hilog.warn(0x0000, 'ResStr', 'getStringSync failed: %{public}s', JSON.stringify(err));
      return '';
    }
  }

  private async loadStatus(): Promise<void> {
    // proStatus 失败也返回可展示 message（JmailRepository 内部不抛），故此处无 try
    const r: LicenseVerifyDto = await JmailRepository.proStatus();
    this.applyResult(r);
  }

  private applyResult(r: LicenseVerifyDto): void {
    this.state = vipStateOf(r);
    this.email = r.email !== null ? r.email : '';
    this.expiresAt = r.expiresAt !== null ? r.expiresAt : -1;
    this.coreMsg = r.message;
  }

  /** 四态标题（文案走资源，不拼字符串）。 */
  private stateLabel(): ResourceStr {
    if (this.state === VIP_STATE_ACTIVE) {
      return $r('app.string.vip_state_active');
    }
    if (this.state === VIP_STATE_EXPIRED) {
      return $r('app.string.vip_state_expired');
    }
    if (this.state === VIP_STATE_REVOKED) {
      return $r('app.string.vip_state_revoked');
    }
    if (this.state === VIP_STATE_LOADING) {
      return $r('app.string.vip_state_loading');
    }
    return $r('app.string.vip_state_none');
  }

  /** 四态色：已激活=成功绿 / 已过期=警示橙 / **已吊销=警示红** / 未激活=次级灰（全部 token）。 */
  private stateColor(): Resource {
    if (this.state === VIP_STATE_ACTIVE) {
      return $r('app.color.c_success');
    }
    if (this.state === VIP_STATE_EXPIRED) {
      return $r('app.color.c_warning');
    }
    if (this.state === VIP_STATE_REVOKED) {
      return $r('app.color.c_danger');
    }
    return $r('app.color.c_text_secondary');
  }

  /** 吊销明细（core 已 sanitize 截断；去掉 REVOKED: 前缀后的原文；仅吊销态返回非空）。 */
  private revokedDetail(): string {
    if (this.state === VIP_STATE_REVOKED && this.coreMsg.startsWith(VIP_REVOKED_PREFIX)) {
      return this.coreMsg.substring(VIP_REVOKED_PREFIX.length).trim();
    }
    return '';
  }

  /** 到期行：有到期时间 → 人话日期；永久 → 「永久」；无 payload → 空（不渲染）。 */
  private expiryLabel(): string {
    if (this.expiresAt > 0) {
      return this.resStr($r('app.string.vip_expiry_fmt'), formatExpiryDate(this.expiresAt));
    }
    if (this.state === VIP_STATE_ACTIVE) {
      return this.resStr($r('app.string.vip_expiry_permanent'));
    }
    return '';
  }

  /**
   * 账户上限行文案：常驻可读数（不限 / 具体数字）。
   * `-1`（或任何负数）= 不限，与 core `effectiveAccountLimit` 的语义一致。
   */
  private limitLabel(): string {
    if (this.accountLimit < 0) {
      return this.resStr($r('app.string.vip_limit_unlimited'));
    }
    return this.resStr($r('app.string.vip_limit_fmt'), `${this.accountLimit}`);
  }

  /** 粘贴：读系统剪贴板；受限（授权/空板）不静默，给可执行替代（长按输入框粘贴）。 */
  private async pasteCode(): Promise<void> {
    try {
      const data = await pasteboard.getSystemPasteboard().getData();
      const text: string = data.getPrimaryText();
      if (text === null || text === undefined || text.trim() === '') {
        toast(this.resStr($r('app.string.vip_paste_empty')));
        return;
      }
      this.codeInput = text.trim();
    } catch (e) {
      toast(this.resStr($r('app.string.vip_paste_failed_fmt'), (e as Error).message));
    }
  }

  /**
   * 激活：码**不在 UI 侧预校验**（空码/格式错都交给 core 的 parse 给统一文案），
   * 结果与文案全部取 core 返回值（方案 §5.2：码错与码过期的区分在 core）。
   */
  private async activate(): Promise<void> {
    if (this.busy) {
      return;
    }
    this.busy = true;
    const r: LicenseVerifyDto = await JmailRepository.activatePro(this.codeInput.trim());
    this.applyResult(r);
    this.busy = false;
    if (r.valid) {
      this.codeInput = '';
      this.confirmDeactivate = false;
      toast(r.message); // core 原文：「VIP 已激活（…，到期 …）」
      this.onVipChanged();
    }
  }

  /** 解除激活：失败必须上浮（解除失败却显示未激活 = 状态撒谎）。 */
  private async deactivate(): Promise<void> {
    if (this.busy) {
      return;
    }
    this.busy = true;
    try {
      await JmailRepository.deactivatePro();
      await this.loadStatus(); // 用 core 的「未激活 VIP」原文回填
      this.confirmDeactivate = false;
      toast(this.coreMsg);
      this.onVipChanged();
    } catch (e) {
      this.coreMsg = (e as Error).message;
      toast(this.coreMsg);
    }
    this.busy = false;
  }

  /** 续费：系统浏览器打开 /renew.html（docs/10 §4 #18 外链走系统浏览器口径）。 */
  private openRenew(): void {
    this.linkError = '';
    try {
      const ctx = this.getUIContext().getHostContext();
      if (ctx === undefined) {
        return;
      }
      const abilityCtx = ctx as common.UIAbilityContext;
      abilityCtx.openLink(RENEW_URL).catch((e: Error) => {
        this.linkError = e.message;
        toast(this.resStr($r('app.string.vip_renew_failed_fmt'), e.message));
      });
    } catch (e) {
      this.linkError = (e as Error).message;
      toast(this.resStr($r('app.string.vip_renew_failed_fmt'), (e as Error).message));
    }
  }

  build() {
    Column() {
      SubPageHeader({ title: $r('app.string.vip_title'), onBack: () => this.onBack() })

      Scroll() {
        Column() {
          // ── 状态卡：三态标题 + 邮箱 + 到期日 ──
          Column({ space: 6 }) {
            Row({ space: 8 }) {
              Text('👑')
                .fontSize(18)
              Text(this.stateLabel())
                .fontSize(16)
                .fontWeight(600)
                .fontColor(this.stateColor())
                .layoutWeight(1)
            }
            .width('100%')

            if (this.email !== '') {
              Text(this.resStr($r('app.string.vip_email_fmt'), this.email))
                .fontSize(13)
                .fontColor($r('app.color.c_text'))
                .width('100%')
                .maxLines(1)
                .textOverflow({ overflow: TextOverflow.Ellipsis })
            }
            if (this.expiryLabel() !== '') {
              Text(this.expiryLabel())
                .fontSize(13)
                .fontColor($r('app.color.c_text_secondary'))
                .width('100%')
            }
            // ── S11 §11.5⑤：吊销明细（core 已 sanitize；仅吊销态渲染，可区分于过期）──
            if (this.revokedDetail() !== '') {
              Text(this.revokedDetail())
                .fontSize(13)
                .fontColor($r('app.color.c_danger'))
                .width('100%')
            }
            // ── 账户上限（常驻读数）：不限 / 具体数字 ──
            // 判据价值：VIP 生效的唯一"可读数"证据是这一行从 `5` 变成「不限」；
            // 解除后必须回到 `5`。此前本页只有条件式说明，真机验收无法比对，故补成常驻行。
            Row({ space: 8 }) {
              Text(this.resStr($r('app.string.vip_limit_label')))
                .fontSize(13)
                .fontColor($r('app.color.c_text_secondary'))
              Text(this.limitLabel())
                .fontSize(13)
                .fontWeight(600)
                .fontColor($r('app.color.c_text'))
                .id('vip_account_limit_value')
            }
            .width('100%')
            .accessibilityGroup(true)
            .accessibilityText(this.resStr($r('app.string.vip_limit_label')) + ':' + this.limitLabel())
            // core 原文（状态/激活结果/过期原因）——不经本页改写
            if (this.coreMsg !== '') {
              Text(this.coreMsg)
                .fontSize(13)
                .fontColor($r('app.color.c_text'))
                .width('100%')
            }
          }
          .width('100%')
          .padding({
            left: $r('app.float.mobile_gutter_edge'),
            right: $r('app.float.mobile_gutter_edge'),
            top: 16,
            bottom: 16
          })
          .backgroundColor($r('app.color.c_surface'))
          .alignItems(HorizontalAlign.Start)

          // ── 未激活 / 已过期：输入 + 粘贴 + 激活 ──
          if (this.state === VIP_STATE_NONE || this.state === VIP_STATE_EXPIRED || this.state === VIP_STATE_REVOKED) {
            Column({ space: 10 }) {
              TextInput({ text: this.codeInput, placeholder: $r('app.string.vip_input_placeholder') })
                .width('100%')
                .height($r('app.float.mobile_touch_target_min'))
                .fontSize(14)
                .backgroundColor($r('app.color.c_surface'))
                .fontColor($r('app.color.c_text'))
                .placeholderColor($r('app.color.c_text_secondary'))
                .borderRadius($r('app.float.r_md'))
                .padding({ left: 12, right: 12 })
                .enabled(!this.busy)
                .onChange((v: string) => {
                  this.codeInput = v;
                })
                .accessibilityText(this.resStr($r('app.string.vip_input_placeholder')))

              Row({ space: 8 }) {
                Button($r('app.string.vip_paste'))
                  .height($r('app.float.mobile_touch_target_min'))
                  .layoutWeight(1)
                  .backgroundColor($r('app.color.c_surface_alt'))
                  .fontColor($r('app.color.c_text'))
                  .fontSize(14)
                  .enabled(!this.busy)
                  .accessibilityText($r('app.string.vip_paste'))
                  .onClick(() => {
                    this.pasteCode();
                  })
                Button($r('app.string.vip_activate'))
                  .height($r('app.float.mobile_touch_target_min'))
                  .layoutWeight(2)
                  .backgroundColor($r('app.color.c_primary'))
                  .fontColor($r('app.color.c_on_brand'))
                  .fontSize(14)
                  .enabled(!this.busy)
                  .accessibilityText($r('app.string.vip_activate'))
                  .onClick(() => {
                    this.activate();
                  })
              }
              .width('100%')
            }
            .width('100%')
            .padding({
              left: $r('app.float.mobile_gutter_edge'),
              right: $r('app.float.mobile_gutter_edge'),
              top: 12,
              bottom: 12
            })
            .backgroundColor($r('app.color.c_bg'))
          }

          // ── 已过期：续费入口（方案 §5.2 → /renew.html） ──
          if (this.state === VIP_STATE_EXPIRED) {
            Column({ space: 0 }) {
              Divider()
                .color($r('app.color.c_border'))
                .strokeWidth(1)
              Row({ space: 8 }) {
                Text($r('app.string.vip_renew'))
                  .fontSize(14)
                  .fontColor($r('app.color.c_primary'))
                  .layoutWeight(1)
                Text('›')
                  .fontSize(16)
                  .fontColor($r('app.color.c_text_secondary'))
              }
              .width('100%')
              .height($r('app.float.mobile_setting_row_height'))
              .padding({ left: $r('app.float.mobile_gutter_edge'), right: 16 })
              .backgroundColor($r('app.color.c_surface'))
              .accessibilityText($r('app.string.vip_renew'))
              .onClick(() => {
                this.openRenew();
              })
            }
            .width('100%')
          }

          // ── 已激活：解除激活 + 二次确认 ──
          if (this.state === VIP_STATE_ACTIVE) {
            Column({ space: 8 }) {
              if (!this.confirmDeactivate) {
                Button($r('app.string.vip_deactivate'))
                  .width('100%')
                  .height($r('app.float.mobile_touch_target_min'))
                  .backgroundColor($r('app.color.c_surface_alt'))
                  .fontColor($r('app.color.c_danger'))
                  .fontSize(14)
                  .enabled(!this.busy)
                  .accessibilityText($r('app.string.vip_deactivate'))
                  .onClick(() => {
                    this.confirmDeactivate = true;
                  })
              } else {
                Text($r('app.string.vip_deactivate_confirm'))
                  .fontSize(13)
                  .fontColor($r('app.color.c_text'))
                  .width('100%')
                Row({ space: 8 }) {
                  Button($r('app.string.vip_cancel'))
                    .height($r('app.float.mobile_touch_target_min'))
                    .layoutWeight(1)
                    .backgroundColor($r('app.color.c_surface_alt'))
                    .fontColor($r('app.color.c_text'))
                    .fontSize(14)
                    .enabled(!this.busy)
                    .accessibilityText($r('app.string.vip_cancel'))
                    .onClick(() => {
                      this.confirmDeactivate = false;
                    })
                  Button($r('app.string.vip_deactivate_yes'))
                    .height($r('app.float.mobile_touch_target_min'))
                    .layoutWeight(1)
                    .backgroundColor($r('app.color.c_danger'))
                    .fontColor($r('app.color.c_on_brand'))
                    .fontSize(14)
                    .enabled(!this.busy)
                    .accessibilityText($r('app.string.vip_deactivate_yes'))
                    .onClick(() => {
                      this.deactivate();
                    })
                }
                .width('100%')
              }
            }
            .width('100%')
            .padding({
              left: $r('app.float.mobile_gutter_edge'),
              right: $r('app.float.mobile_gutter_edge'),
              top: 12,
              bottom: 12
            })
            .backgroundColor($r('app.color.c_bg'))
            .alignItems(HorizontalAlign.Start)
          }

          // ── 权益 / 软降级说明（方案 §3.6：到期不删账户，只是不能新增） ──
          Text($r('app.string.vip_note'))
            .fontSize(12)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
            .padding({
              left: $r('app.float.mobile_gutter_edge'),
              right: $r('app.float.mobile_gutter_edge'),
              top: 16,
              bottom: 24
            })

          if (this.linkError !== '') {
            Text(this.linkError)
              .fontSize(12)
              .fontColor($r('app.color.c_danger'))
              .width('100%')
              .padding({ left: $r('app.float.mobile_gutter_edge'), right: $r('app.float.mobile_gutter_edge') })
          }
        }
        .width('100%')
        .alignItems(HorizontalAlign.Start)
      }
      .width('100%')
      .layoutWeight(1)
      .align(Alignment.TopStart)
    }
    .width('100%')
    .height('100%')
    .backgroundColor($r('app.color.c_bg'))
    .alignItems(HorizontalAlign.Start)
  }
}
