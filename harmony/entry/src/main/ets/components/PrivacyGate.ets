/**
 * 首启隐私同意门（H7 / R-20261211-022）。
 *
 * 时序契约（Index.aboutToAppear 强制执行）：
 *   未同意 → 只渲染本全屏层，**不调 bootstrap()（不 init 核心）、不注册网络监听、不读账户**
 *   → 用户点「同意并开始」→ 落偏好 jmail_privacy_accepted=true → 才走启动链。
 *
 * 存储：与 ThemePrefs/NotifyPrefs 同一 Preferences 文件 'jmail_prefs'（键空间共池，
 * 键名 `jmail_privacy_accepted`，Boolean）。读失败按「未同意」处理（宁可多问一次，
 * 也不能把未同意的启动链放出去）。
 */

import { preferences } from '@kit.ArkData';
import { Context } from '@kit.AbilityKit';
import { hilog } from '@kit.PerformanceAnalysisKit';

const HILOG_DOMAIN: number = 0x0000;
const HILOG_TAG: string = 'PrivacyGate';

const PREFS_NAME: string = 'jmail_prefs';
const KEY_ACCEPTED: string = 'jmail_privacy_accepted';

/** 隐私同意态读写（Index 与隐私层共用；无 UI 依赖，便于在 aboutToAppear 同步判定）。 */
export class PrivacyPrefs {
  /** 是否已同意（context 缺失或读失败 → false，即按未同意处理）。 */
  static isAccepted(context: Context | undefined): boolean {
    if (context === undefined) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'isAccepted: host context unavailable, treat as not accepted');
      return false;
    }
    try {
      const prefs = preferences.getPreferencesSync(context, { name: PREFS_NAME });
      const v = prefs.getSync(KEY_ACCEPTED, false);
      return typeof v === 'boolean' ? v : false;
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'isAccepted read failed: %{public}s', JSON.stringify(e));
      return false;
    }
  }

  /** 记录已同意（写盘失败只留痕：本次进程内仍已同意，冷启会再问一次）。 */
  static accept(context: Context | undefined): void {
    if (context === undefined) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'accept: host context unavailable, not persisted');
      return;
    }
    try {
      const prefs = preferences.getPreferencesSync(context, { name: PREFS_NAME });
      prefs.putSync(KEY_ACCEPTED, true);
      prefs.flushSync();
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'privacy accepted persisted');
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'accept write failed: %{public}s', JSON.stringify(e));
    }
  }
}

/**
 * 全屏隐私同意层（覆盖整个窗口；不透明底色挡住下层空壳）。
 * 品牌区遵守红线 8：logo_plate + 「J」(brand_j) + 「mail」(brand_mail) 双 Text，不整串拼接。
 */
@ComponentV2
export struct PrivacyGate {
  /** 同意回调（@Require 强制父组件传入——漏传即编译失败，不会静默变死按钮）。 */
  @Require
  @Param onAgree: () => void;

  build() {
    Column() {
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
        top: 40,
        bottom: 12
      })
      .alignItems(VerticalAlign.Center)

      Text($r('app.string.privacy_gate_title'))
        .fontSize(20)
        .fontWeight(600)
        .fontColor($r('app.color.c_text'))
        .width('100%')
        .padding({ left: $r('app.float.mobile_gutter_edge'), right: $r('app.float.mobile_gutter_edge'), bottom: 12 })

      Scroll() {
        Column({ space: 10 }) {
          Text($r('app.string.privacy_gate_body'))
            .fontSize(14)
            // ArkUI lineHeight 为 fp 绝对值，禁倍率（同 R-20261221-002）：= 14 × 1.5
            .lineHeight(21)
            .fontColor($r('app.color.c_text'))
            .width('100%')
          Text($r('app.string.privacy_gate_item_1'))
            .fontSize(13)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
          Text($r('app.string.privacy_gate_item_2'))
            .fontSize(13)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
          Text($r('app.string.privacy_gate_item_3'))
            .fontSize(13)
            .fontColor($r('app.color.c_text_secondary'))
            .width('100%')
        }
        .width('100%')
        .alignItems(HorizontalAlign.Start)
        .padding({ left: $r('app.float.mobile_gutter_edge'), right: $r('app.float.mobile_gutter_edge') })
      }
      .width('100%')
      .layoutWeight(1)
      .align(Alignment.TopStart)

      Button($r('app.string.privacy_gate_agree'))
        .width('100%')
        .height($r('app.float.mobile_touch_target_min'))
        .backgroundColor($r('app.color.c_primary'))
        .fontColor($r('app.color.c_on_brand'))
        .fontSize(15)
        .onClick(() => {
          this.onAgree();
        })

      Text($r('app.string.privacy_gate_note'))
        .fontSize(12)
        .fontColor($r('app.color.c_text_secondary'))
        .width('100%')
        .textAlign(TextAlign.Center)
        .padding({ left: $r('app.float.mobile_gutter_edge'), right: $r('app.float.mobile_gutter_edge'), top: 10, bottom: 20 })
    }
    .width('100%')
    .height('100%')
    .backgroundColor($r('app.color.c_bg'))
    .alignItems(HorizontalAlign.Start)
  }
}
