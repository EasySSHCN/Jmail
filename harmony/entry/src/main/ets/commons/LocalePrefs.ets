/**
 * Jmail（捷妹儿）应用语言偏好持久化（开发阶段 开发阶段+ 四语言：简中/繁中/英/韩 + 跟随系统）。
 *
 * 选型（报告口径）：
 *   - 存储：@kit.ArkData dataPreferences（Stage 模型标准 K-V 持久化），文件名 'jmail_prefs'，
 *     键 app_language，值 ∈ {'system' | 'zh-Hans' | 'zh-Hant' | 'en' | 'ko'}。
 *   - API 形态：全同步 API（getPreferencesSync / getSync / putSync / flushSync，API 10+），
 *     低于最低兼容基线 API 12 满足；语言应用点在 UIAbility.onCreate 与设置页点击回调，
 *     均为一次性轻量读写，同步 API 免去 Promise 链，最简可靠。
 *   - 应用语言：@kit.LocalizationKit i18n.System.setAppPreferredLanguage(tag)（API 9+）；
 *     'system' 档传 'default' 恢复跟随系统。资源命中链（base/dark 双主题限定符同构）：
 *     zh-Hans → base（简中兜底）/ zh-Hant → zh_TW / en → en_US / ko → ko_KR，未命中回 base。
 */

import { preferences } from '@kit.ArkData';
import { Context } from '@kit.AbilityKit';
import { i18n } from '@kit.LocalizationKit';
import { hilog } from '@kit.PerformanceAnalysisKit';

const PREFS_NAME: string = 'jmail_prefs';
const KEY_APP_LANGUAGE: string = 'app_language';
const HILOG_DOMAIN: number = 0x0000;
const HILOG_TAG: string = 'LocalePrefs';

/** 语言偏好档位：'system' = 跟随系统；其余为 BCP47 语言标签。 */
export class LocalePrefs {
  static readonly SYSTEM: string = 'system';
  static readonly ZH_HANS: string = 'zh-Hans';
  static readonly ZH_HANT: string = 'zh-Hant';
  static readonly EN: string = 'en';
  static readonly KO: string = 'ko';
  /** 五档单一事实源：UI 侧语言选项（TabPanes.LOCALE_OPTIONS）一律按此组装，档位增删只改本表。 */
  static readonly ALL: readonly string[] = [LocalePrefs.SYSTEM, LocalePrefs.ZH_HANS, LocalePrefs.ZH_HANT, LocalePrefs.EN, LocalePrefs.KO];

  /** 读语言偏好（缺省跟随系统；存储异常静默回退 system）。 */
  static getSync(context: Context): string {
    try {
      const prefs = preferences.getPreferencesSync(context, { name: PREFS_NAME });
      const v = prefs.getSync(KEY_APP_LANGUAGE, LocalePrefs.SYSTEM);
      return typeof v === 'string' && v !== '' ? v : LocalePrefs.SYSTEM;
    } catch (e) {
      // 兜底回退语义不变；warn 留痕定位存储故障
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'getSync failed: %{public}s', JSON.stringify(e));
      return LocalePrefs.SYSTEM;
    }
  }

  /** 写语言偏好并落盘（存储异常静默：语言当次仍会应用，冷启回落 system）。 */
  static setSync(context: Context, tag: string): void {
    try {
      const prefs = preferences.getPreferencesSync(context, { name: PREFS_NAME });
      prefs.putSync(KEY_APP_LANGUAGE, tag);
      prefs.flushSync();
    } catch (e) {
      // 存储失败不阻断语言切换动线（兜底语义不变）；warn 留痕定位存储故障
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'setSync failed: %{public}s', JSON.stringify(e));
    }
  }

  /** 应用语言到系统（'system' 档 → 'default' 跟随系统）。失败静默（EntryAbility 冷启会按偏好重放）。 */
  static applyToSystem(tag: string): void {
    try {
      i18n.System.setAppPreferredLanguage(tag === LocalePrefs.SYSTEM ? 'default' : tag);
    } catch (e) {
      // i18n API 不可用/标签非法时降级：保留偏好，冷启再试；UI 已按当前资源渲染（兜底语义不变）
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'applyToSystem failed: %{public}s', JSON.stringify(e));
    }
  }
}
