/**
 * Jmail Harmony OTA 提示层（0.8.20 开发阶段）：新版提示（可稍后/忽略/官网下载）与 minVersion
 * 不满足的强制提示（不可关闭，无忽略/稍后，官网下载为兜底）。
 *
 * 开发阶段 新增：应用内下载 → 暂停/继续/取消/重试 → 校验中 → 校验通过后「保存安装包」（系统保存器）
 * → 保存成功显示路径与「去安装」（viewData best-effort）→ 明确引导（文件管理点击安装、系统确认；
 * 普通应用无法直接安装）。失败给原因 + 重试 + 官网兜底；绝不夸大为可直接完成安装。
 *
 * 由 Index 根 Stack 在最上层条件渲染；下载/交付状态直接向 OtaManager 读取（事件 jmail.ota.changed）。
 */

import { common } from '@kit.AbilityKit';
import { emitter } from '@kit.BasicServicesKit';
import { hilog } from '@kit.PerformanceAnalysisKit';
import { OtaManager } from '../commons/ota/OtaManager';
import {
  OtaDownloadPhase,
  OtaDownloadState,
  OtaErrorCode,
  OtaPhase
} from '../commons/ota/OtaModels';

const HILOG_DOMAIN: number = 0x0000;
const HILOG_TAG: string = 'OtaUpdatePrompt';

@ComponentV2
export struct OtaUpdatePrompt {
  @Param phase: string = OtaPhase.IDLE;
  @Param currentVersion: string = '';
  @Param version: string = '';
  @Param minVersion: string = '';
  @Param notes: string = '';
  /** 仅非强制（minVersion 满足且 variant.forced=false）允许「忽略此版本」。 */
  @Param canIgnore: boolean = true;
  @Param onOpenOfficial: () => void = () => {
  };
  @Param onIgnore: () => void = () => {
  };
  @Param onLater: () => void = () => {
  };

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
  @Local dlVersion: string = '';
  private otaCb: ((data: emitter.EventData) => void) | null = null;

  aboutToAppear(): void {
    this.applyDownload(OtaManager.currentDownloadState());
    this.otaCb = (data: emitter.EventData): void => {
      this.applyDownload(OtaManager.currentDownloadState());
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
    this.dlVersion = d.version;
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

  private isForced(): boolean {
    return this.phase === OtaPhase.MANUAL_REQUIRED;
  }

  private message(): string {
    if (this.isForced()) {
      return this.resStr($r('app.string.ota_forced_message_fmt'), this.currentVersion, this.minVersion);
    }
    return this.resStr($r('app.string.ota_available_message_fmt'), this.currentVersion, this.version);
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

  private errorRes(code: string): Resource {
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

  /** 失败分类：保存 / 校验（size..build_mode）/ 下载。 */
  private errorText(): string {
    const reason = this.resStr(this.errorRes(this.dlErrorCode));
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

  private async startDownload(): Promise<void> {
    const ctx = this.getUIContext().getHostContext();
    if (ctx === undefined) {
      return;
    }
    try {
      await OtaManager.startDownload(ctx as common.UIAbilityContext);
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'startDownload failed: %{public}s', (e as Error).message);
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
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'retryDownload failed: %{public}s', (e as Error).message);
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
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'savePackage failed: %{public}s', (e as Error).message);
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
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'openSavedPackage failed: %{public}s', (e as Error).message);
    }
  }

  private async pauseDownload(): Promise<void> {
    try {
      await OtaManager.pauseDownload();
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'pauseDownload failed: %{public}s', (e as Error).message);
    }
  }

  private async resumeDownload(): Promise<void> {
    try {
      await OtaManager.resumeDownload();
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'resumeDownload failed: %{public}s', (e as Error).message);
    }
  }

  private async cancelDownload(): Promise<void> {
    try {
      await OtaManager.cancelDownload();
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'cancelDownload failed: %{public}s', (e as Error).message);
    }
  }

  @Builder
  deliverySection() {
    Column({ space: 8 }) {
      if (this.dlPhase === OtaDownloadPhase.IDLE || this.dlPhase === '') {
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
      } else if (this.dlPhase === OtaDownloadPhase.DOWNLOADING) {
        Text($r('app.string.ota_downloading'))
          .fontSize(13)
          .fontColor($r('app.color.c_text'))
          .width('100%')
        Progress({ value: this.dlPercent, total: 100, type: ProgressType.Linear })
          .width('100%')
          .color($r('app.color.c_primary'))
        Text(this.progressText())
          .id('ota_prompt_progress')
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
        Text($r('app.string.ota_save_package'))
          .fontSize(12)
          .fontColor($r('app.color.c_text_secondary'))
          .width('100%')
        Button($r('app.string.ota_save_package'))
          .id('ota_prompt_save')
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
            .id('ota_prompt_saved_guide')
            .fontSize(12)
            .fontColor($r('app.color.c_text'))
            .width('100%')
      } else {
          Text($r('app.string.ota_cannot_install_directly'))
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
          .width('100%')
          .height($r('app.float.mobile_touch_target_min'))
          .backgroundColor($r('app.color.c_primary'))
          .fontColor($r('app.color.c_on_brand'))
          .fontSize(14)
          .accessibilityText($r('app.string.ota_open_install'))
          .onClick(() => {
            this.openSavedPackage();
          })
        Column({ space: 3 }) {
          Text($r('app.string.ota_guide_title'))
            .fontSize(12)
            .fontWeight(600)
            .fontColor($r('app.color.c_text'))
            .width('100%')
          Text($r('app.string.ota_guide_step1'))
            .fontSize(11)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
          Text($r('app.string.ota_guide_step2'))
            .fontSize(11)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
          Text($r('app.string.ota_guide_step3'))
            .fontSize(11)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
          Text($r('app.string.ota_guide_step4'))
            .fontSize(11)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
          Text($r('app.string.ota_guide_step5'))
            .fontSize(11)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
        }
        .width('100%')
      } else if (this.dlPhase === OtaDownloadPhase.ERROR) {
        Text(this.errorText())
          .id('ota_prompt_download_error')
          .fontSize(12)
          .fontColor($r('app.color.c_danger'))
          .width('100%')
        Row({ space: 8 }) {
          Button($r('app.string.ota_retry'))
            .layoutWeight(1)
            .height($r('app.float.mobile_touch_target_min'))
            .backgroundColor($r('app.color.c_primary'))
            .fontColor($r('app.color.c_on_brand'))
            .fontSize(13)
            .accessibilityText($r('app.string.ota_retry'))
            .onClick(() => {
              this.retryDownload();
            })
          Button($r('app.string.ota_open_download'))
            .layoutWeight(1)
            .height($r('app.float.mobile_touch_target_min'))
            .backgroundColor($r('app.color.c_surface_alt'))
            .fontColor($r('app.color.c_text'))
            .fontSize(13)
            .accessibilityText($r('app.string.ota_open_download'))
            .onClick(() => {
              this.onOpenOfficial();
            })
        }
        .width('100%')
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
  }

  build() {
    Stack({ alignContent: Alignment.Center }) {
      // 遮罩：全屏拦截下层背景点击；卡片在其上层，卡片内按钮仍可命中。
      Column()
        .width('100%')
        .height('100%')
        .backgroundColor($r('app.color.c_text'))
        .opacity(0.45)
        .onClick(() => {
        })

      Scroll() {
        Column({ space: 12 }) {
          Text(this.isForced() ? $r('app.string.ota_forced_title') : $r('app.string.ota_new_version_title'))
            .fontSize(18)
            .fontWeight(600)
            .fontColor($r('app.color.c_text'))
            .width('100%')
          Text(this.message())
            .fontSize(14)
            .fontColor($r('app.color.c_text'))
            .width('100%')
          if (this.notes !== '') {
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
                .maxLines(8)
                .textOverflow({ overflow: TextOverflow.Ellipsis })
            }
            .width('100%')
          }
          if (this.isForced()) {
            // 强制：无关闭/稍后/忽略；官网下载保留为兜底，主行动是应用内下载。
            Button($r('app.string.ota_open_download'))
              .width('100%')
              .height($r('app.float.mobile_touch_target_min'))
              .backgroundColor($r('app.color.c_surface_alt'))
              .fontColor($r('app.color.c_text'))
              .fontSize(14)
              .accessibilityText($r('app.string.ota_open_download'))
              .onClick(() => {
                this.onOpenOfficial();
              })
            this.deliverySection()
        } else {
            Row({ space: 8 }) {
              if (this.canIgnore) {
                Button($r('app.string.ota_ignore_version'))
                  .layoutWeight(1)
                  .height($r('app.float.mobile_touch_target_min'))
                  .backgroundColor($r('app.color.c_surface_alt'))
                  .fontColor($r('app.color.c_text'))
                  .fontSize(13)
                  .accessibilityText($r('app.string.ota_ignore_version'))
                  .onClick(() => {
                    this.onIgnore();
                  })
              }
              Button($r('app.string.ota_later'))
                .layoutWeight(1)
                .height($r('app.float.mobile_touch_target_min'))
                .backgroundColor($r('app.color.c_surface_alt'))
                .fontColor($r('app.color.c_text'))
                .fontSize(13)
                .accessibilityText($r('app.string.ota_later'))
                .onClick(() => {
                  this.onLater();
                })
              Button($r('app.string.ota_open_download'))
                .layoutWeight(1)
                .height($r('app.float.mobile_touch_target_min'))
                .backgroundColor($r('app.color.c_primary'))
                .fontColor($r('app.color.c_on_brand'))
                .fontSize(13)
                .accessibilityText($r('app.string.ota_open_download'))
                .onClick(() => {
                  this.onOpenOfficial();
                })
            }
            .width('100%')
            this.deliverySection()
          }
        }
        .width('88%')
        .constraintSize({ maxWidth: 420 })
        .padding(20)
        .backgroundColor($r('app.color.c_surface'))
        .borderRadius($r('app.float.r_lg'))
        .alignItems(HorizontalAlign.Start)
      }
      .width('100%')
      .align(Alignment.Center)
      .scrollBar(BarState.Auto)
    }
    .width('100%')
    .height('100%')
    // 根 Stack 必须放行子节点触摸测试（Block 会阻断卡片/按钮命中）；
    // 下层内容由全屏遮罩拦截，背景点击不关闭提示，强制态仍无忽略/稍后出口。
    .hitTestBehavior(HitTestMode.Default)
  }
}
