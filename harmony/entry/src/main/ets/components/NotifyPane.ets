/**
 * 通知设置页（M3-W4 后台收信线：docs/06 §5 + docs/10 §5.7/§5.9）。
 *
 * 能力面（全部落 jmail_prefs，四语齐、零字面色值）：
 *   - 新邮件通知总开关
 *   - 隐私：锁屏隐藏内容（通知标题/正文脱敏）
 *   - 免打扰：开关 + 起止时刻（'HH:mm'，支持跨零点）
 *   - 按账户静音（列表来自 listAccounts 真数据）
 *   - 后台收信：实时收信开关（= 同步时挂 DATA_TRANSFER 长时任务）+ 周期兜底间隔（15/30/60 分钟）
 *     + 当前模式显示（IDLE 实时 / 周期模式，取自 JmailRepository.idleMode()）
 *   - 系统权限：申请通知权限（requestEnableNotification），失败原文上浮
 */

import { hilog } from '@kit.PerformanceAnalysisKit';
import { common } from '@kit.AbilityKit';
import { JmailRepository } from '../commons/core/JmailRepository';
import { AccountDto } from '../commons/core/JmailDtos';
import { NotifyPrefs, NotifySettings } from '../commons/NotifyPrefs';
import { Notifier } from '../commons/Notifier';
import { BackgroundSync } from '../commons/BackgroundSync';
import { toast } from '../commons/Toast';
import { SubPageHeader } from './SettingsSubPanes';

@ComponentV2
export struct NotifyPane {
  @Param onBack: () => void = () => {
  };
  /** 设置变更回调（宿主据此启停长时任务 / 重排周期任务）。 */
  @Param onSettingsChanged: (settings: NotifySettings) => void = (settings: NotifySettings) => {
  };
  @Local newMailEnabled: boolean = true;
  @Local lockHide: boolean = false;
  @Local dndEnabled: boolean = false;
  @Local dndStart: string = '22:00';
  @Local dndEnd: string = '08:00';
  @Local realtimeEnabled: boolean = true;
  @Local intervalMin: number = 30;
  @Local muted: number[] = [];
  @Local accounts: AccountDto[] = [];
  @Local permText: string = '';
  @Local modeText: string = '';
  @Local busy: boolean = false;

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
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    const s = NotifyPrefs.readSync(ctx);
    this.newMailEnabled = s.newMailEnabled;
    this.lockHide = s.lockScreenHide;
    this.dndEnabled = s.dndEnabled;
    this.dndStart = s.dndStart;
    this.dndEnd = s.dndEnd;
    this.realtimeEnabled = s.realtimeEnabled;
    this.intervalMin = s.syncIntervalMin;
    this.muted = s.mutedAccounts;
    this.loadAccounts();
    this.refreshPerm();
    this.refreshMode();
  }

  private async loadAccounts(): Promise<void> {
    try {
      this.accounts = await JmailRepository.listAccounts();
    } catch (e) {
      this.accounts = [];
      toast(this.resStr($r('app.string.action_failed_fmt'), (e as Error).message));
    }
  }

  private async refreshPerm(): Promise<void> {
    const ok = await Notifier.isEnabled();
    this.permText = ok ? this.resStr($r('app.string.notify_perm_ok')) : '';
  }

  private refreshMode(): void {
    const mode = JmailRepository.idleMode();
    if (mode === 'idle') {
      this.modeText = this.resStr($r('app.string.notify_mode_idle'));
    } else if (mode === 'polling') {
      this.modeText = this.resStr($r('app.string.notify_mode_polling'));
    } else {
      this.modeText = '';
    }
  }

  private emit(): void {
    const s = new NotifySettings();
    s.newMailEnabled = this.newMailEnabled;
    s.lockScreenHide = this.lockHide;
    s.dndEnabled = this.dndEnabled;
    s.dndStart = this.dndStart;
    s.dndEnd = this.dndEnd;
    s.realtimeEnabled = this.realtimeEnabled;
    s.syncIntervalMin = this.intervalMin;
    s.mutedAccounts = this.muted;
    this.onSettingsChanged(s);
  }

  private toggleNewMail(v: boolean): void {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    this.newMailEnabled = v;
    NotifyPrefs.setNewMailSync(ctx, v);
    this.emit();
  }

  private toggleLockHide(v: boolean): void {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    this.lockHide = v;
    NotifyPrefs.setLockHideSync(ctx, v);
    this.emit();
  }

  private toggleDnd(v: boolean): void {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    this.dndEnabled = v;
    NotifyPrefs.setDndEnabledSync(ctx, v);
    this.emit();
  }

  /** 时间输入：合法 'H:mm'/'HH:mm' 立即归一落盘，非法保留原文不落盘（避免脏值）。 */
  private applyTimeInput(start: string, end: string): void {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    this.dndStart = start;
    this.dndEnd = end;
    const ok = /^\d{1,2}:\d{2}$/.test(start.trim()) && /^\d{1,2}:\d{2}$/.test(end.trim());
    if (!ok) {
      return;
    }
    this.dndStart = NotifyPrefs.normalizeTime(start.trim());
    this.dndEnd = NotifyPrefs.normalizeTime(end.trim());
    NotifyPrefs.setDndRangeSync(ctx, this.dndStart, this.dndEnd);
    this.emit();
  }

  private async toggleRealtime(v: boolean): Promise<void> {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    this.realtimeEnabled = v;
    NotifyPrefs.setRealtimeSync(ctx, v);
    this.busy = true;
    try {
      if (v) {
        // 打开：排周期兜底（真实生效间隔按系统 20 分钟下限归一）
        const ok = await BackgroundSync.schedulePeriodic(this.intervalMin);
        if (!ok) {
          toast(this.resStr($r('app.string.action_failed_fmt'),
            this.resStr($r('app.string.notify_interval_group'))));
        }
      } else {
        await BackgroundSync.cancelPeriodic();
        const abilityCtx = ctx as common.UIAbilityContext;
        await BackgroundSync.stopLongTask(abilityCtx);
        // H4 ①（R-20261211-010）：关闭实时收信必须逐账户真停 IDLE——
        // 旧实现只停长时任务/周期任务，core 侧 startIdle 连接的 IMAP IDLE 仍在跑，
        // 关掉开关照样后台收信（通道未收口）。
        await this.stopIdleForAll();
      }
    } finally {
      this.busy = false;
    }
    this.emit();
  }

  /**
   * H4 ①：逐账户停 IDLE（listAccounts 真数据；单账户失败只留痕，不阻断其余账户）。
   * JmailRepository.stopIdle 内部同时清掉降级 60s 轮询定时器。
   */
  private async stopIdleForAll(): Promise<void> {
    let ids: number[] = [];
    try {
      const list = await JmailRepository.listAccounts();
      ids = list.map((a: AccountDto): number => a.id);
    } catch (e) {
      // 账户列表读失败：退回本页已加载的账户快照（绝不静默跳过收口）
      ids = this.accounts.map((a: AccountDto): number => a.id);
      hilog.warn(0x0000, 'NotifyPane', 'listAccounts for stopIdle failed: %{public}s',
        (e as Error).message);
    }
    for (const id of ids) {
      await JmailRepository.stopIdle(id);
    }
    this.modeText = '';
  }

  private async pickInterval(minutes: number): Promise<void> {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    this.intervalMin = minutes;
    NotifyPrefs.setIntervalSync(ctx, minutes);
    if (this.realtimeEnabled) {
      await BackgroundSync.schedulePeriodic(minutes);
    }
    this.emit();
  }

  private toggleMute(accountId: number): void {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    const pos = this.muted.indexOf(accountId);
    if (pos >= 0) {
      this.muted.splice(pos, 1);
    } else {
      this.muted.push(accountId);
    }
    this.muted = this.muted.slice(0);
    NotifyPrefs.setMutedSync(ctx, this.muted);
    this.emit();
  }

  private async requestPermission(): Promise<void> {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    const err = await Notifier.requestEnable(ctx as common.UIAbilityContext);
    if (err === '') {
      this.permText = this.resStr($r('app.string.notify_perm_ok'));
      return;
    }
    // 失败原文上浮（不吞异常）：权限未开时通知一律不弹，必须让用户看见原因
    this.permText = this.resStr($r('app.string.notify_perm_denied_fmt'), err);
    toast(this.permText);
  }

  @Builder
  groupTitle(label: ResourceStr) {
    Text(label)
      .fontSize(13)
      .fontWeight(600)
      .fontColor($r('app.color.c_text_secondary'))
      .width('100%')
      .padding({ left: $r('app.float.mobile_gutter_edge'), top: 14, bottom: 6 })
  }

  /**
   * 开关行（@Builder 只收值参数，不收函数参数——ArkTS 转译 `bind(this)(closure)` 会生成非法语句）。
   * 行内以 action 字符串回派到 onSwitch。
   */
  @Builder
  switchRow(label: ResourceStr, note: ResourceStr, value: boolean, action: string) {
    Column({ space: 4 }) {
      Row({ space: 12 }) {
        Text(label)
          .fontSize(14)
          .fontColor($r('app.color.c_text'))
          .layoutWeight(1)
          .maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
        Toggle({ type: ToggleType.Switch, isOn: value })
          .selectedColor($r('app.color.c_primary'))
          .switchPointColor($r('app.color.c_on_brand'))
          .height($r('app.float.mobile_touch_target_min'))
          .onChange((isOn: boolean) => {
            this.onSwitch(action, isOn);
          })
      }
      .width('100%')

      if (note !== '') {
        Text(note)
          .fontSize(12)
          .fontColor($r('app.color.c_text_secondary'))
          .width('100%')
      }
    }
    .width('100%')
    .padding({
      left: $r('app.float.mobile_gutter_edge'),
      right: $r('app.float.mobile_gutter_edge'),
      top: 8,
      bottom: 8
    })
    .backgroundColor($r('app.color.c_surface'))
  }

  /** 开关动作分发（action 约定：newMail | lockHide | dnd | realtime | mute:<accountId>）。 */
  private onSwitch(action: string, value: boolean): void {
    if (action === 'newMail') {
      this.toggleNewMail(value);
      return;
    }
    if (action === 'lockHide') {
      this.toggleLockHide(value);
      return;
    }
    if (action === 'dnd') {
      this.toggleDnd(value);
      return;
    }
    if (action === 'realtime') {
      this.toggleRealtime(value);
      return;
    }
    if (action.startsWith('mute:')) {
      // 开关语义务必反直觉核对：开 = 不静音；拨动后目标静音态 = !value
      const accountId = Number(action.substring('mute:'.length));
      const mutedNow = this.muted.indexOf(accountId) >= 0;
      if ((!value) !== mutedNow) {
        this.toggleMute(accountId);
      }
    }
  }

  build() {
    Column() {
      SubPageHeader({ title: $r('app.string.settings_row_notify'), onBack: () => this.onBack() })

      Scroll() {
        Column({ space: 2 }) {
          this.groupTitle($r('app.string.notify_group_new'))
          this.switchRow($r('app.string.notify_new_mail'), '', this.newMailEnabled, 'newMail')

          this.groupTitle($r('app.string.notify_lock_group'))
          this.switchRow($r('app.string.notify_lock_hide'), $r('app.string.notify_lock_hide_note'),
            this.lockHide, 'lockHide')

          this.groupTitle($r('app.string.notify_dnd_group'))
          this.switchRow($r('app.string.notify_dnd_enabled'), $r('app.string.notify_dnd_note'),
            this.dndEnabled, 'dnd')
          if (this.dndEnabled) {
            Row({ space: 8 }) {
              Text($r('app.string.notify_dnd_start'))
                .fontSize(13)
                .fontColor($r('app.color.c_text'))
              TextInput({ text: this.dndStart, placeholder: $r('app.string.notify_time_hint') })
                .fontSize(14)
                .height($r('app.float.mobile_touch_target_min'))
                .layoutWeight(1)
                .backgroundColor($r('app.color.c_surface_alt'))
                .borderRadius($r('app.float.r_lg'))
                .onChange((v: string) => {
                  this.applyTimeInput(v, this.dndEnd);
                })
              Text($r('app.string.notify_dnd_end'))
                .fontSize(13)
                .fontColor($r('app.color.c_text'))
              TextInput({ text: this.dndEnd, placeholder: $r('app.string.notify_time_hint') })
                .fontSize(14)
                .height($r('app.float.mobile_touch_target_min'))
                .layoutWeight(1)
                .backgroundColor($r('app.color.c_surface_alt'))
                .borderRadius($r('app.float.r_lg'))
                .onChange((v: string) => {
                  this.applyTimeInput(this.dndStart, v);
                })
            }
            .width('100%')
            .padding({
              left: $r('app.float.mobile_gutter_edge'),
              right: $r('app.float.mobile_gutter_edge'),
              top: 4,
              bottom: 8
            })
            .backgroundColor($r('app.color.c_surface'))
          }

          this.groupTitle($r('app.string.notify_mute_group'))
          Text($r('app.string.notify_mute_note'))
            .fontSize(12)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
            .padding({ left: $r('app.float.mobile_gutter_edge'), right: $r('app.float.mobile_gutter_edge'), bottom: 4 })
          if (this.accounts.length === 0) {
            Text($r('app.string.accounts_empty'))
              .fontSize(12)
              .fontColor($r('app.color.c_text_secondary'))
              .width('100%')
              .padding({
                left: $r('app.float.mobile_gutter_edge'),
                right: $r('app.float.mobile_gutter_edge'),
                bottom: 8
              })
          } else {
            ForEach(this.accounts, (a: AccountDto) => {
              // 开关语义：开 = 不静音（isOn = 未静音）；action 里带账户 id，回派到 onSwitch
              this.switchRow(
                a.displayName !== null && a.displayName !== '' ? a.displayName : a.email,
                '',
                this.muted.indexOf(a.id) < 0,
                `mute:${a.id}`)
            }, (a: AccountDto) => `mute-${a.id}`)
          }

          this.groupTitle($r('app.string.notify_realtime_group'))
          this.switchRow($r('app.string.notify_realtime'), $r('app.string.notify_realtime_note'),
            this.realtimeEnabled, 'realtime')
          Row({ space: 8 }) {
            ForEach(NotifyPrefs.INTERVALS, (m: number) => {
              Text(this.resStr($r('app.string.notify_interval_fmt'), `${m}`))
                .fontSize(13)
                .fontColor(this.intervalMin === m ? $r('app.color.c_on_brand') : $r('app.color.c_text'))
                .backgroundColor(this.intervalMin === m ? $r('app.color.c_primary') : $r('app.color.c_surface_alt'))
                .borderRadius($r('app.float.r_pill'))
                .height($r('app.float.mobile_touch_target_min'))
                .padding({ left: 14, right: 14 })
                .textAlign(TextAlign.Center)
                .onClick(() => {
                  this.pickInterval(m);
                })
            }, (m: number) => `iv-${m}`)
          }
          .width('100%')
          .padding({ left: $r('app.float.mobile_gutter_edge'), right: $r('app.float.mobile_gutter_edge') })
          .backgroundColor($r('app.color.c_surface'))

          Text($r('app.string.notify_interval_note'))
            .fontSize(12)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
            .padding({
              left: $r('app.float.mobile_gutter_edge'),
              right: $r('app.float.mobile_gutter_edge'),
              top: 4,
              bottom: 8
            })
            .backgroundColor($r('app.color.c_surface'))

          // 当前后台收信模式（IDLE 实时 / 周期降级；core startIdle 是否可用由 JmailRepository 判定）
          if (this.modeText !== '') {
            Text(this.modeText)
              .fontSize(12)
              .fontColor(this.modeText === this.resStr($r('app.string.notify_mode_idle'))
                ? $r('app.color.c_success') : $r('app.color.c_warning'))
              .width('100%')
              .padding({
                left: $r('app.float.mobile_gutter_edge'),
                right: $r('app.float.mobile_gutter_edge'),
                top: 8,
                bottom: 8
              })
              .backgroundColor($r('app.color.c_surface'))
          }

          this.groupTitle($r('app.string.notify_perm_group'))
          Row({ space: 8 }) {
            Button($r('app.string.notify_perm_enable'))
              .height($r('app.float.mobile_touch_target_min'))
              .backgroundColor($r('app.color.c_primary'))
              .fontColor($r('app.color.c_on_brand'))
              .fontSize(14)
              .enabled(!this.busy)
              .onClick(() => {
                this.requestPermission();
              })
            if (this.permText !== '') {
              Text(this.permText)
                .fontSize(12)
                .fontColor($r('app.color.c_text_secondary'))
                .layoutWeight(1)
                .maxLines(2)
                .textOverflow({ overflow: TextOverflow.Ellipsis })
            }
          }
          .width('100%')
          .padding({
            left: $r('app.float.mobile_gutter_edge'),
            right: $r('app.float.mobile_gutter_edge'),
            top: 8,
            bottom: 16
          })
          .backgroundColor($r('app.color.c_surface'))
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
