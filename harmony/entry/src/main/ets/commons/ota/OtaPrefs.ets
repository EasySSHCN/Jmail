/**
 * Jmail Harmony OTA 偏好持久化（0.8.20 开发阶段）。
 *
 * 存储：与 ThemePrefs/NotifyPrefs/PrivacyGate 同一 Preferences 文件 `jmail_prefs`（键空间共池），
 * 本类只占 OTA 专用键：
 *   ota_auto_check_mode         'launch' | 'daily'（默认） | 'weekly' | 'off'
 *   ota_beta_channel            boolean（默认 false = stable）
 *   ota_install_id              本地随机 UUID（仅用于 rolloutPercent 哈希取桶，不上传、不采集设备号）
 *   ota_last_success_at         最近一次检查成功时间（ms）
 *   ota_fail_count              连续失败次数（退避 1h→6h→24h）
 *   ota_next_allowed_at         失败退避截止时间（ms）
 *   ota_ignored_version_code    用户忽略的非强制版本 versionCode
 *
 * 失败回退：读失败用默认档并 warn（不阻塞启动）；写失败只留痕。
 */

import { preferences } from '@kit.ArkData';
import { Context } from '@kit.AbilityKit';
import { util } from '@kit.ArkTS';
import { hilog } from '@kit.PerformanceAnalysisKit';
import { OtaAutoCheckModes } from './OtaModels';

const PREFS_NAME: string = 'jmail_prefs';
const KEY_AUTO_MODE: string = 'ota_auto_check_mode';
const KEY_BETA_CHANNEL: string = 'ota_beta_channel';
const KEY_INSTALL_ID: string = 'ota_install_id';
const KEY_LAST_SUCCESS_AT: string = 'ota_last_success_at';
const KEY_FAIL_COUNT: string = 'ota_fail_count';
const KEY_NEXT_ALLOWED_AT: string = 'ota_next_allowed_at';
const KEY_IGNORED_VERSION_CODE: string = 'ota_ignored_version_code';
const HILOG_DOMAIN: number = 0x0000;
const HILOG_TAG: string = 'OtaPrefs';

/** OTA 偏好快照（设置页直接消费）。 */
export class OtaSettings {
  autoMode: string = OtaAutoCheckModes.DAILY;
  betaChannel: boolean = false;
}

export class OtaPrefs {
  static readSync(context: Context): OtaSettings {
    const out = new OtaSettings();
    try {
      const prefs = preferences.getPreferencesSync(context, { name: PREFS_NAME });
      const m = prefs.getSync(KEY_AUTO_MODE, OtaAutoCheckModes.DAILY);
      if (typeof m === 'string' && (m === OtaAutoCheckModes.LAUNCH || m === OtaAutoCheckModes.DAILY ||
        m === OtaAutoCheckModes.WEEKLY || m === OtaAutoCheckModes.OFF)) {
        out.autoMode = m;
      }
      const b = prefs.getSync(KEY_BETA_CHANNEL, false);
      out.betaChannel = typeof b === 'boolean' ? b : false;
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'readSync failed: %{public}s', JSON.stringify(e));
    }
    return out;
  }

  static setAutoModeSync(context: Context, mode: string): void {
    if (mode !== OtaAutoCheckModes.LAUNCH && mode !== OtaAutoCheckModes.DAILY &&
      mode !== OtaAutoCheckModes.WEEKLY && mode !== OtaAutoCheckModes.OFF) {
      return;
    }
    OtaPrefs.putString(context, KEY_AUTO_MODE, mode);
  }

  static setBetaChannelSync(context: Context, beta: boolean): void {
    OtaPrefs.putBoolean(context, KEY_BETA_CHANNEL, beta);
  }

  /** 本地安装 ID（首次生成 UUID 并落盘；仅用于灰度取桶）。 */
  static installIdSync(context: Context): string {
    try {
      const prefs = preferences.getPreferencesSync(context, { name: PREFS_NAME });
      const v = prefs.getSync(KEY_INSTALL_ID, '');
      if (typeof v === 'string' && v.length >= 16) {
        return v;
      }
      const id = util.generateRandomUUID(false);
      prefs.putSync(KEY_INSTALL_ID, id);
      prefs.flushSync();
      return id;
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'installIdSync failed: %{public}s', JSON.stringify(e));
      return 'jmail-harmony-install-fallback';
    }
  }

  static lastSuccessAtSync(context: Context): number {
    return OtaPrefs.getNumber(context, KEY_LAST_SUCCESS_AT);
  }

  static setLastSuccessAt(context: Context, at: number): void {
    OtaPrefs.putNumber(context, KEY_LAST_SUCCESS_AT, at);
  }

  static failCountSync(context: Context): number {
    return OtaPrefs.getNumber(context, KEY_FAIL_COUNT);
  }

  static setFailCount(context: Context, count: number): void {
    OtaPrefs.putNumber(context, KEY_FAIL_COUNT, count);
  }

  static nextAllowedAtSync(context: Context): number {
    return OtaPrefs.getNumber(context, KEY_NEXT_ALLOWED_AT);
  }

  static setNextAllowedAt(context: Context, at: number): void {
    OtaPrefs.putNumber(context, KEY_NEXT_ALLOWED_AT, at);
  }

  static ignoredVersionCodeSync(context: Context): number {
    return OtaPrefs.getNumber(context, KEY_IGNORED_VERSION_CODE);
  }

  static setIgnoredVersionCode(context: Context, code: number): void {
    OtaPrefs.putNumber(context, KEY_IGNORED_VERSION_CODE, code);
  }

  private static getNumber(context: Context, key: string): number {
    try {
      const prefs = preferences.getPreferencesSync(context, { name: PREFS_NAME });
      const v = prefs.getSync(key, 0);
      return typeof v === 'number' && v > 0 ? v : 0;
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'getNumber(%{public}s) failed: %{public}s', key, JSON.stringify(e));
      return 0;
    }
  }

  private static putNumber(context: Context, key: string, value: number): void {
    try {
      const prefs = preferences.getPreferencesSync(context, { name: PREFS_NAME });
      prefs.putSync(key, value);
      prefs.flushSync();
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'putNumber(%{public}s) failed: %{public}s', key, JSON.stringify(e));
    }
  }

  private static putString(context: Context, key: string, value: string): void {
    try {
      const prefs = preferences.getPreferencesSync(context, { name: PREFS_NAME });
      prefs.putSync(key, value);
      prefs.flushSync();
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'putString(%{public}s) failed: %{public}s', key, JSON.stringify(e));
    }
  }

  private static putBoolean(context: Context, key: string, value: boolean): void {
    try {
      const prefs = preferences.getPreferencesSync(context, { name: PREFS_NAME });
      prefs.putSync(key, value);
      prefs.flushSync();
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'putBoolean(%{public}s) failed: %{public}s', key, JSON.stringify(e));
    }
  }
}
