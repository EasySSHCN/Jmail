/**
 * Jmail Harmony 「检查更新」设置子页（0.8.20 M3 阶段 A）。
 *
 * 内容：当前版本 / 最新版本 / 更新说明 / 检查按钮 / 检查状态与失败原因 / 官网下载
 *      / 忽略此版本（仅非强制）/ 自动检查四档（每次启动·每天默认·每周·关闭）
 *      / Beta 渠道开关 / 阶段 A 说明。
 *
 * 状态源：OtaManager（emitter 事件 jmail.ota.changed → 本页重读 currentState()）。
 * 隐私门禁：本页只在隐私已同意后的应用内可达；OtaManager 内另有同样门禁。
 */

import { bundleManager, common } from '@kit.AbilityKit';
import { emitter } from '@kit.BasicServicesKit';
import { hilog } from '@kit.PerformanceAnalysisKit';
import { GroupTitle, OptionChip, SubPageHeader } from './SettingsSubPanes';
import { OtaManager } from '../commons/ota/OtaManager';
import {
  OtaAutoCheckModes,
  OtaCheckState,
  OtaDownloadPhase,
  OtaDownloadState,
  OtaErrorCode,
  OtaPhase
} from '../commons/ota/OtaModels';
import { OtaPrefs, OtaSettings } from '../commons/ota/OtaPrefs';
import { toast } from '../commons/Toast';

const HILOG_DOMAIN: number = 0x0000;
const HILOG_TAG: string = 'OtaUpdatePane';

@ComponentV2
export struct OtaUpdatePane {
  @Param onBack: () => void = () => {
  };
  @Local versionName: string = '-';
  @Local versionCode: number = 0;
  @Local phase: string = OtaPhase.IDLE;
  @Local latestVersion: string = '';
  @Local notes: string = '';
  @Local errorCode: string = '';
  @Local errorDetail: string = '';
  @Local forcedFlag: boolean = false;
  @Local autoMode: string = OtaAutoCheckModes.DAILY;
  @Local betaChannel: boolean = false;
  @Local openError: string = '';
  @Local dlPhase: string = OtaDownloadPhase.IDLE;
  @Local dlPercent: number = 0;
  @Local dlReceived: number = 0;
  @Local dlTotal: number = 0;
  @Local dlErrorCode: string = '';
  @Local dlErrorDetail: string = '';
  @Local dlSavedUri: string = '';
  @Local dlSuggestedName: string = '';
  @Local dlOpenAttempted: boolean = false;
  @Local dlOpenLaunched: boolean = false;
  private otaCb: ((data: emitter.EventData) => void) | null = null;

  aboutToAppear(): void {
    try {
      const info = bundleManager.getBundleInfoForSelfSync(bundleManager.BundleFlag.GET_BUNDLE_INFO_DEFAULT);
      this.versionName = info.versionName;
      this.versionCode = info.versionCode;
    } catch (e) {
      this.openError = (e as Error).message;
    }
    const ctx = this.getUIContext().getHostContext();
    if (ctx !== undefined) {
      const s: OtaSettings = OtaPrefs.readSync(ctx);
      this.autoMode = s.autoMode;
      this.betaChannel = s.betaChannel;
    }
    this.applyState(OtaManager.currentState());
    this.otaCb = (data: emitter.EventData): void => {
      this.applyState(OtaManager.currentState());
    };
    try {
      emitter.on(OtaManager.EVENT_CHANGED, this.otaCb);
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'emitter.on failed: %{public}s', (e as Error).message);
    }
  }

  aboutToDisappear(): void {
    if (this.otaCb !== null) {
      try {
        emitter.off(OtaManager.EVENT_CHANGED, this.otaCb);
      } catch (e) {
        hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'emitter.off failed: %{public}s', (e as Error).message);
      }
      this.otaCb = null;
    }
  }

  private applyState(s: OtaCheckState): void {
    this.phase = s.phase;
    this.latestVersion = s.candidate !== null ? s.candidate.version : '';
    this.notes = s.candidate !== null ? s.candidate.notes : '';
    this.forcedFlag = s.candidate !== null && s.candidate.forced;
    this.errorCode = s.errorCode;
    this.errorDetail = s.errorDetail;
    this.applyDownload(s.download);
    if (s.currentVersionName !== '' && this.versionName === '-') {
      this.versionName = s.currentVersionName;
      this.versionCode = s.currentVersionCode;
    }
  }

  private applyDownload(d: OtaDownloadState): void {
    this.dlPhase = d.phase;
    this.dlPercent = d.percent;
    this.dlReceived = d.received;
    this.dlTotal = d.total;
    this.dlErrorCode = d.errorCode;
    this.dlErrorDetail = d.errorDetail;
    this.dlSavedUri = d.savedUri;
    this.dlSuggestedName = d.suggestedName;
    this.dlOpenAttempted = d.openAttempted;
    this.dlOpenLaunched = d.openLaunched;
  }

  /** MB 保留 1 位（22,103,787 B → 21.1）。 */
  private mb(bytes: number): string {
    const v = bytes > 0 ? bytes / 1048576 : 0;
    return v.toFixed(1);
  }

  private progressText(): string {
    return this.resStr($r('app.string.ota_download_progress_fmt'), this.mb(this.dlReceived),
      this.mb(this.dlTotal), String(this.dlPercent));
  }

  private downloadErrorRes(code: string): Resource {
    if (code === OtaErrorCode.DOWNLOAD) {
      return $r('app.string.ota_err_download');
    }
    if (code === OtaErrorCode.STORAGE) {
      return $r('app.string.ota_err_storage');
    }
    if (code === OtaErrorCode.SIZE) {
      return $r('app.string.ota_err_size');
    }
    if (code === OtaErrorCode.SHA) {
      return $r('app.string.ota_err_sha');
    }
    if (code === OtaErrorCode.ZIP) {
      return $r('app.string.ota_err_zip');
    }
    if (code === OtaErrorCode.META) {
      return $r('app.string.ota_err_meta');
    }
    if (code === OtaErrorCode.PACKAGE) {
      return $r('app.string.ota_err_package');
    }
    if (code === OtaErrorCode.VERSION) {
      return $r('app.string.ota_err_version');
    }
    if (code === OtaErrorCode.BUILD_MODE) {
      return $r('app.string.ota_err_build_mode');
    }
    if (code === OtaErrorCode.SAVE) {
      return $r('app.string.ota_err_save');
    }
    if (code === OtaErrorCode.INTERNAL) {
      return $r('app.string.ota_err_internal');
    }
    return $r('app.string.ota_err_download');
  }

  private downloadErrorText(): string {
    const reason = this.resStr(this.downloadErrorRes(this.dlErrorCode));
    if (this.dlErrorCode === OtaErrorCode.SAVE) {
      return this.resStr($r('app.string.ota_save_failed_fmt'), reason);
    }
    if (this.dlErrorCode === OtaErrorCode.SIZE || this.dlErrorCode === OtaErrorCode.SHA ||
      this.dlErrorCode === OtaErrorCode.ZIP || this.dlErrorCode === OtaErrorCode.META ||
      this.dlErrorCode === OtaErrorCode.PACKAGE || this.dlErrorCode === OtaErrorCode.VERSION ||
      this.dlErrorCode === OtaErrorCode.BUILD_MODE) {
      return this.resStr($r('app.string.ota_verify_failed_fmt'), reason);
    }
    return this.resStr($r('app.string.ota_download_failed_fmt'), reason);
  }

  private hasCandidate(): boolean {
    return this.phase === OtaPhase.AVAILABLE || this.phase === OtaPhase.MANUAL_REQUIRED;
  }

  private showDelivery(): boolean {
    return this.hasCandidate() || this.dlPhase !== OtaDownloadPhase.IDLE;
  }

  private async startDownload(): Promise<void> {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    try {
      await OtaManager.startDownload(ctx as common.UIAbilityContext);
    } catch (e) {
      this.openError = (e as Error).message;
    }
  }

  private async retryDownload(): Promise<void> {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    try {
      await OtaManager.retryDownload(ctx as common.UIAbilityContext);
    } catch (e) {
      this.openError = (e as Error).message;
    }
  }

  private async savePackage(): Promise<void> {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    try {
      await OtaManager.savePackage(ctx as common.UIAbilityContext);
    } catch (e) {
      this.openError = (e as Error).message;
    }
  }

  private async openSavedPackage(): Promise<void> {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    try {
      await OtaManager.openSavedPackage(ctx as common.UIAbilityContext);
    } catch (e) {
      this.openError = (e as Error).message;
    }
  }

  private async pauseDownload(): Promise<void> {
    try {
      await OtaManager.pauseDownload();
    } catch (e) {
      this.openError = (e as Error).message;
    }
  }

  private async resumeDownload(): Promise<void> {
    try {
      await OtaManager.resumeDownload();
    } catch (e) {
      this.openError = (e as Error).message;
    }
  }

  private async cancelDownload(): Promise<void> {
    try {
      await OtaManager.cancelDownload();
    } catch (e) {
      this.openError = (e as Error).message;
    }
  }

  private resStr(res: Resource, ...args: string[]): string {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return '';
    }
    try {
      return ctx.resourceManager.getStringSync(res.id, ...args);
    } catch (err) {
      hilog.warn(0x0000, 'ResStr', 'getStringSync failed: %{public}s', JSON.stringify(err));
      return '';
    }
  }

  private errorText(): string {
    let res: Resource = $r('app.string.ota_err_internal');
    if (this.errorCode === OtaErrorCode.NETWORK) {
      res = $r('app.string.ota_err_network');
    } else if (this.errorCode === OtaErrorCode.HTTP) {
      res = $r('app.string.ota_err_http');
    } else if (this.errorCode === OtaErrorCode.SIGNATURE) {
      res = $r('app.string.ota_err_signature');
    } else if (this.errorCode === OtaErrorCode.SIGNATURE_UNAVAILABLE) {
      res = $r('app.string.ota_err_signature_unavailable');
    } else if (this.errorCode === OtaErrorCode.MANIFEST) {
      res = $r('app.string.ota_err_manifest');
    } else if (this.errorCode === OtaErrorCode.DOMAIN) {
      res = $r('app.string.ota_err_domain');
    } else if (this.errorCode === OtaErrorCode.APP_ID) {
      res = $r('app.string.ota_err_app_id');
    } else if (this.errorCode === OtaErrorCode.URL) {
      res = $r('app.string.ota_err_url');
    } else if (this.errorCode === OtaErrorCode.PRIVACY) {
      res = $r('app.string.ota_err_privacy');
    }
    const base = this.resStr(res);
    return this.errorDetail !== '' ? `${base} (${this.errorDetail})` : base;
  }

  private statusText(): string {
    if (this.phase === OtaPhase.CHECKING) {
      return this.resStr($r('app.string.ota_checking'));
    }
    if (this.phase === OtaPhase.AVAILABLE) {
      return this.resStr($r('app.string.ota_status_available_fmt'), this.latestVersion);
    }
    if (this.phase === OtaPhase.MANUAL_REQUIRED) {
      return this.resStr($r('app.string.ota_status_manual_fmt'), this.latestVersion);
    }
    if (this.phase === OtaPhase.DEFERRED) {
      return this.resStr($r('app.string.ota_status_deferred'));
    }
    if (this.phase === OtaPhase.UP_TO_DATE) {
      return this.resStr($r('app.string.ota_status_up_to_date'));
    }
    if (this.phase === OtaPhase.ERROR) {
      return this.resStr($r('app.string.ota_status_error_fmt'), this.errorText());
    }
    if (this.phase === OtaPhase.IDLE) {
      return this.resStr($r('app.string.ota_status_idle'));
    }
    return '';
  }

  private statusColor(): Resource {
    if (this.phase === OtaPhase.ERROR) {
      return $r('app.color.c_danger');
    }
    if (this.phase === OtaPhase.AVAILABLE || this.phase === OtaPhase.MANUAL_REQUIRED) {
      return $r('app.color.c_primary');
    }
    if (this.phase === OtaPhase.UP_TO_DATE) {
      return $r('app.color.c_success');
    }
    return $r('app.color.c_text_secondary');
  }

  private latestText(): string {
    if (this.latestVersion !== '') {
      return this.latestVersion;
    }
    if (this.phase === OtaPhase.UP_TO_DATE) {
      return this.versionName;
    }
    return '-';
  }

  private showNotes(): boolean {
    return this.notes !== '' && (this.phase === OtaPhase.AVAILABLE || this.phase === OtaPhase.MANUAL_REQUIRED ||
      this.phase === OtaPhase.DEFERRED);
  }

  private async checkNow(): Promise<void> {
    if (this.phase === OtaPhase.CHECKING) {
      return;
    }
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    this.openError = '';
    await OtaManager.checkForUpdate(ctx as common.UIAbilityContext, true);
  }

  private async openDownload(): Promise<void> {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    this.openError = '';
    try {
      await OtaManager.openOfficialDownload(ctx as common.UIAbilityContext);
    } catch (e) {
      this.openError = (e as Error).message;
      toast(this.resStr($r('app.string.ota_open_failed_fmt'), (e as Error).message));
    }
  }

  private ignoreCurrent(): void {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    OtaManager.ignoreCurrent(ctx as common.UIAbilityContext);
    toast(this.resStr($r('app.string.ota_ignored_toast_fmt'), this.latestVersion));
  }

  private pickAutoMode(mode: string): void {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    OtaPrefs.setAutoModeSync(ctx, mode);
    this.autoMode = mode;
  }

  private setBeta(isOn: boolean): void {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    OtaPrefs.setBetaChannelSync(ctx, isOn);
    this.betaChannel = isOn;
  }

  @Builder
  deliveryCard() {
    Column({ space: 8 }) {
      if (this.dlPhase === OtaDownloadPhase.IDLE || this.dlPhase === '') {
        Button($r('app.string.ota_download_start'))
          .id('ota_download_start')
          .width('100%')
          .height($r('app.float.mobile_touch_target_min'))
          .backgroundColor($r('app.color.c_primary'))
          .fontColor($r('app.color.c_on_brand'))
          .fontSize(14)
          .accessibilityText($r('app.string.ota_download_start'))
          .onClick(() => {
            this.startDownload();
          })
      } else if (this.dlPhase === OtaDownloadPhase.DOWNLOADING) {
        Text($r('app.string.ota_downloading'))
          .fontSize(13)
          .fontColor($r('app.color.c_text'))
          .width('100%')
        Progress({ value: this.dlPercent, total: 100, type: ProgressType.Linear })
          .width('100%')
          .color($r('app.color.c_primary'))
        Text(this.progressText())
          .id('ota_pane_progress')
          .fontSize(12)
          .fontColor($r('app.color.c_text_secondary'))
          .width('100%')
        Row({ space: 8 }) {
          Button($r('app.string.ota_download_pause'))
            .layoutWeight(1)
            .height($r('app.float.mobile_touch_target_min'))
            .backgroundColor($r('app.color.c_surface_alt'))
            .fontColor($r('app.color.c_text'))
            .fontSize(13)
            .accessibilityText($r('app.string.ota_download_pause'))
            .onClick(() => {
              this.pauseDownload();
            })
          Button($r('app.string.ota_download_cancel'))
            .layoutWeight(1)
            .height($r('app.float.mobile_touch_target_min'))
            .backgroundColor($r('app.color.c_surface_alt'))
            .fontColor($r('app.color.c_text'))
            .fontSize(13)
            .accessibilityText($r('app.string.ota_download_cancel'))
            .onClick(() => {
              this.cancelDownload();
            })
        }
        .width('100%')
      } else if (this.dlPhase === OtaDownloadPhase.PAUSED) {
        Text($r('app.string.ota_download_paused'))
          .fontSize(13)
          .fontColor($r('app.color.c_text'))
          .width('100%')
        Text(this.progressText())
          .fontSize(12)
          .fontColor($r('app.color.c_text_secondary'))
          .width('100%')
        Row({ space: 8 }) {
          Button($r('app.string.ota_download_resume'))
            .layoutWeight(1)
            .height($r('app.float.mobile_touch_target_min'))
            .backgroundColor($r('app.color.c_primary'))
            .fontColor($r('app.color.c_on_brand'))
            .fontSize(13)
            .accessibilityText($r('app.string.ota_download_resume'))
            .onClick(() => {
              this.resumeDownload();
            })
          Button($r('app.string.ota_download_cancel'))
            .layoutWeight(1)
            .height($r('app.float.mobile_touch_target_min'))
            .backgroundColor($r('app.color.c_surface_alt'))
            .fontColor($r('app.color.c_text'))
            .fontSize(13)
            .accessibilityText($r('app.string.ota_download_cancel'))
            .onClick(() => {
              this.cancelDownload();
            })
        }
        .width('100%')
      } else if (this.dlPhase === OtaDownloadPhase.VERIFYING) {
        Text($r('app.string.ota_verifying'))
          .fontSize(13)
          .fontColor($r('app.color.c_text'))
          .width('100%')
        Button($r('app.string.ota_download_cancel'))
          .width('100%')
          .height($r('app.float.mobile_touch_target_min'))
          .backgroundColor($r('app.color.c_surface_alt'))
          .fontColor($r('app.color.c_text'))
          .fontSize(13)
          .accessibilityText($r('app.string.ota_download_cancel'))
          .onClick(() => {
            this.cancelDownload();
          })
      } else if (this.dlPhase === OtaDownloadPhase.READY) {
        Text($r('app.string.ota_verify_ok'))
          .fontSize(13)
          .fontColor($r('app.color.c_success'))
          .width('100%')
        Button($r('app.string.ota_save_package'))
          .id('ota_pane_save')
          .width('100%')
          .height($r('app.float.mobile_touch_target_min'))
          .backgroundColor($r('app.color.c_primary'))
          .fontColor($r('app.color.c_on_brand'))
          .fontSize(14)
          .accessibilityText($r('app.string.ota_save_package'))
          .onClick(() => {
            this.savePackage();
          })
      } else if (this.dlPhase === OtaDownloadPhase.DELIVERING) {
        Text($r('app.string.ota_delivering'))
          .fontSize(13)
          .fontColor($r('app.color.c_text'))
          .width('100%')
      } else if (this.dlPhase === OtaDownloadPhase.AWAITING_USER_CONFIRM) {
        Text($r('app.string.ota_save_ok'))
          .fontSize(13)
          .fontColor($r('app.color.c_success'))
          .width('100%')
        if (this.dlSavedUri !== '') {
          Text(this.resStr($r('app.string.ota_guide_saved_fmt'), this.dlSavedUri))
            .id('ota_pane_saved_guide')
            .fontSize(12)
            .fontColor($r('app.color.c_text'))
            .width('100%')
        }
        if (this.dlOpenAttempted) {
          Text(this.dlOpenLaunched ? $r('app.string.ota_open_ok') : $r('app.string.ota_open_failed'))
            .fontSize(12)
            .fontColor(this.dlOpenLaunched ? $r('app.color.c_success') : $r('app.color.c_text_secondary'))
            .width('100%')
        }
        Text($r('app.string.ota_awaiting_confirm'))
          .fontSize(12)
          .fontColor($r('app.color.c_text_secondary'))
          .width('100%')
        Button($r('app.string.ota_open_install'))
          .id('ota_pane_open')
          .width('100%')
          .height($r('app.float.mobile_touch_target_min'))
          .backgroundColor($r('app.color.c_primary'))
          .fontColor($r('app.color.c_on_brand'))
          .fontSize(14)
          .accessibilityText($r('app.string.ota_open_install'))
          .onClick(() => {
            this.openSavedPackage();
          })
        Text($r('app.string.ota_cannot_install_directly'))
          .fontSize(12)
          .fontColor($r('app.color.c_text_secondary'))
          .width('100%')
        Column({ space: 4 }) {
          Text($r('app.string.ota_guide_title'))
            .fontSize(13)
            .fontWeight(600)
            .fontColor($r('app.color.c_text'))
            .width('100%')
          Text($r('app.string.ota_guide_step1'))
            .fontSize(12)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
          Text($r('app.string.ota_guide_step2'))
            .fontSize(12)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
          Text($r('app.string.ota_guide_step3'))
            .fontSize(12)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
          Text($r('app.string.ota_guide_step4'))
            .fontSize(12)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
          Text($r('app.string.ota_guide_step5'))
            .fontSize(12)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
        }
        .width('100%')
      } else if (this.dlPhase === OtaDownloadPhase.ERROR) {
        Text(this.downloadErrorText())
          .id('ota_pane_download_error')
          .fontSize(12)
          .fontColor($r('app.color.c_danger'))
          .width('100%')
        Button($r('app.string.ota_retry'))
          .id('ota_pane_retry')
          .width('100%')
          .height($r('app.float.mobile_touch_target_min'))
          .backgroundColor($r('app.color.c_primary'))
          .fontColor($r('app.color.c_on_brand'))
          .fontSize(14)
          .accessibilityText($r('app.string.ota_retry'))
          .onClick(() => {
            this.retryDownload();
          })
      } else if (this.dlPhase === OtaDownloadPhase.CANCELLED) {
        Text($r('app.string.ota_download_cancelled'))
          .fontSize(13)
          .fontColor($r('app.color.c_text_secondary'))
          .width('100%')
        Button($r('app.string.ota_download_start'))
          .width('100%')
          .height($r('app.float.mobile_touch_target_min'))
          .backgroundColor($r('app.color.c_primary'))
          .fontColor($r('app.color.c_on_brand'))
          .fontSize(14)
          .accessibilityText($r('app.string.ota_download_start'))
          .onClick(() => {
            this.startDownload();
          })
      }
    }
    .width('100%')
    .padding({
      left: $r('app.float.mobile_gutter_edge'),
      right: $r('app.float.mobile_gutter_edge'),
      top: 8,
      bottom: 12
    })
    .backgroundColor($r('app.color.c_surface'))
    .alignItems(HorizontalAlign.Start)
  }

  @Builder
  infoRow(label: ResourceStr, value: string) {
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
      SubPageHeader({ title: $r('app.string.ota_title'), onBack: () => this.onBack() })

      Scroll() {
        Column() {
          GroupTitle({ label: $r('app.string.ota_version_group') })
          this.infoRow($r('app.string.ota_current_version'), `${this.versionName} (${this.versionCode})`)
          Divider()
            .color($r('app.color.c_border'))
            .strokeWidth(1)
          this.infoRow($r('app.string.ota_latest_version'), this.latestText())

          Column({ space: 8 }) {
            Text(this.statusText())
              .id('ota_status_text')
              .fontSize(13)
              .fontColor(this.statusColor())
              .width('100%')
            if (this.showNotes()) {
              Column({ space: 4 }) {
                Text($r('app.string.ota_notes_title'))
                  .fontSize(13)
                  .fontWeight(600)
                  .fontColor($r('app.color.c_text_secondary'))
                  .width('100%')
                Text(this.notes)
                  .fontSize(13)
                  .fontColor($r('app.color.c_text'))
                  .width('100%')
                  .maxLines(12)
                  .textOverflow({ overflow: TextOverflow.Ellipsis })
              }
              .width('100%')
              .padding({ top: 4 })
            }
            Row({ space: 8 }) {
              Button(this.phase === OtaPhase.CHECKING ? $r('app.string.ota_checking') :
                $r('app.string.ota_check_button'))
                .layoutWeight(1)
                .height($r('app.float.mobile_touch_target_min'))
                .backgroundColor($r('app.color.c_primary'))
                .fontColor($r('app.color.c_on_brand'))
                .fontSize(14)
                .enabled(this.phase !== OtaPhase.CHECKING)
                .accessibilityText($r('app.string.ota_check_button'))
                .onClick(() => {
                  this.checkNow();
                })
              if (this.phase !== OtaPhase.IDLE && this.phase !== OtaPhase.CHECKING) {
                Button($r('app.string.ota_open_download'))
                  .layoutWeight(1)
                  .height($r('app.float.mobile_touch_target_min'))
                  .backgroundColor($r('app.color.c_surface_alt'))
                  .fontColor($r('app.color.c_text'))
                  .fontSize(14)
                  .accessibilityText($r('app.string.ota_open_download'))
                  .onClick(() => {
                    this.openDownload();
                  })
              }
            }
            .width('100%')
            if (this.phase === OtaPhase.AVAILABLE && !this.forcedFlag) {
              Button($r('app.string.ota_ignore_version'))
                .width('100%')
                .height($r('app.float.mobile_touch_target_min'))
                .backgroundColor($r('app.color.c_surface_alt'))
                .fontColor($r('app.color.c_text'))
                .fontSize(14)
                .accessibilityText($r('app.string.ota_ignore_version'))
                .onClick(() => {
                  this.ignoreCurrent();
                })
            }
            if (this.openError !== '') {
              Text(this.openError)
                .fontSize(12)
                .fontColor($r('app.color.c_danger'))
                .width('100%')
            }
          }
          .width('100%')
          .padding({
            left: $r('app.float.mobile_gutter_edge'),
            right: $r('app.float.mobile_gutter_edge'),
            top: 10,
            bottom: 12
          })
          .backgroundColor($r('app.color.c_surface'))
          .alignItems(HorizontalAlign.Start)

          if (this.showDelivery()) {
            this.deliveryCard()
          }

          GroupTitle({ label: $r('app.string.ota_auto_check_title') })
          // R-20261221-007（项目负责人 0.8.22 实测）：自动检查四档改单行排布（旧两行两档）；
          // 每档 layoutWeight(1) + compact 缩 padding，窄屏自适应不换行。
          Row({ space: 6 }) {
            OptionChip({
              label: $r('app.string.ota_auto_launch'),
              active: this.autoMode === OtaAutoCheckModes.LAUNCH,
              compact: true,
              onTap: (): void => {
                this.pickAutoMode(OtaAutoCheckModes.LAUNCH);
              }
            })
              .layoutWeight(1)
            OptionChip({
              label: $r('app.string.ota_auto_daily'),
              active: this.autoMode === OtaAutoCheckModes.DAILY,
              compact: true,
              onTap: (): void => {
                this.pickAutoMode(OtaAutoCheckModes.DAILY);
              }
            })
              .layoutWeight(1)
            OptionChip({
              label: $r('app.string.ota_auto_weekly'),
              active: this.autoMode === OtaAutoCheckModes.WEEKLY,
              compact: true,
              onTap: (): void => {
                this.pickAutoMode(OtaAutoCheckModes.WEEKLY);
              }
            })
              .layoutWeight(1)
            OptionChip({
              label: $r('app.string.ota_auto_off'),
              active: this.autoMode === OtaAutoCheckModes.OFF,
              compact: true,
              onTap: (): void => {
                this.pickAutoMode(OtaAutoCheckModes.OFF);
              }
            })
              .layoutWeight(1)
          }
          .width('100%')
          .padding({
            left: $r('app.float.mobile_gutter_edge'),
            right: $r('app.float.mobile_gutter_edge'),
            top: 4
          })

          GroupTitle({ label: $r('app.string.ota_beta_title') })
          Row({ space: 12 }) {
            Text($r('app.string.ota_beta_note'))
              .fontSize(12)
              .fontColor($r('app.color.c_text_secondary'))
              .layoutWeight(1)
            Toggle({ type: ToggleType.Switch, isOn: this.betaChannel })
              .selectedColor($r('app.color.c_primary'))
              .switchPointColor($r('app.color.c_on_brand'))
              .width(40)
              .height(22)
              .onChange((isOn: boolean) => {
                this.setBeta(isOn);
              })
          }
          .width('100%')
          .padding({
            left: $r('app.float.mobile_gutter_edge'),
            right: $r('app.float.mobile_gutter_edge'),
            top: 4,
            bottom: 8
          })

          Text($r('app.string.ota_stage_a_note'))
            .fontSize(12)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
            .padding({
              left: $r('app.float.mobile_gutter_edge'),
              right: $r('app.float.mobile_gutter_edge'),
              top: 12
            })
          Text($r('app.string.ota_stage_b_note'))
            .fontSize(12)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
            .padding({
              left: $r('app.float.mobile_gutter_edge'),
              right: $r('app.float.mobile_gutter_edge'),
              top: 6,
              bottom: 24
            })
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
