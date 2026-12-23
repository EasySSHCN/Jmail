/**
 * Jmail（捷妹儿）外观偏好持久化（M3-W3 设置页「外观」子页真实化）。
 *
 * 选型：
 *   - 存储：与 LocalePrefs 同一个 Preferences 文件 'jmail_prefs'（键空间共池，Android 端
 *     PrefsStore.FILE = "jmail_prefs" 同口径），本类只占外观三个键：
 *       theme_mode          ∈ {'system' | 'light' | 'dark'}   —— 主题三态
 *       font_scale          ∈ {'standard' | 'large'}          —— 字号档（标准/大）
 *       list_density        ∈ {'comfortable' | 'compact'}     —— 列表密度
 *       list_gestures_enabled Boolean                         —— 列表手势开关（键名与 Android
 *                                                               PrefsStore.KEY_LIST_GESTURES 逐字对齐）
 *   - 主题落地：ApplicationContext.setColorMode（COLOR_MODE_DARK / COLOR_MODE_LIGHT /
 *     COLOR_MODE_NOT_SET = 跟随系统），驱动 resources/dark 限定符整体切换（品牌区四色随之自动
 *     切 brand_j / brand_mail，无需 UI 侧判断）。
 *   - 字号/密度落地：写 AppStorage 信号键，Index 壳读取后透传给列表（行高 72/64、字号 14/16）。
 *     仅影响本机显示，不改核心数据。
 *   - 全同步 API（与 LocalePrefs 一致）：一次性轻量读写，失败 warn 留痕且回退默认档。
 */

import { preferences } from '@kit.ArkData';
import { Context, common, ConfigurationConstant } from '@kit.AbilityKit';
import { hilog } from '@kit.PerformanceAnalysisKit';

const PREFS_NAME: string = 'jmail_prefs';
const KEY_THEME_MODE: string = 'theme_mode';
const KEY_FONT_SCALE: string = 'font_scale';
const KEY_LIST_DENSITY: string = 'list_density';
const KEY_LIST_GESTURES: string = 'list_gestures_enabled';
const HILOG_DOMAIN: number = 0x0000;
const HILOG_TAG: string = 'ThemePrefs';

/** AppStorage 信号键（Index 壳订阅；改偏好 → 写这里 → 壳重算透传参数）。 */
export const STORAGE_THEME_MODE: string = 'jmailThemeMode';
export const STORAGE_FONT_SCALE: string = 'jmailFontScale';
export const STORAGE_DENSITY: string = 'jmailDensity';

/** 外观偏好快照（一次读取，UI 直接消费）。 */
export class ThemeSettings {
  themeMode: string = ThemePrefs.SYSTEM;
  fontScale: string = ThemePrefs.FONT_STANDARD;
  density: string = ThemePrefs.DENSITY_COMFORTABLE;
  gesturesEnabled: boolean = true;
}

export class ThemePrefs {
  static readonly SYSTEM: string = 'system';
  static readonly LIGHT: string = 'light';
  static readonly DARK: string = 'dark';
  static readonly ALL_THEME: readonly string[] = [ThemePrefs.SYSTEM, ThemePrefs.LIGHT, ThemePrefs.DARK];

  static readonly FONT_STANDARD: string = 'standard';
  static readonly FONT_LARGE: string = 'large';
  static readonly ALL_FONT: readonly string[] = [ThemePrefs.FONT_STANDARD, ThemePrefs.FONT_LARGE];

  static readonly DENSITY_COMFORTABLE: string = 'comfortable';
  static readonly DENSITY_COMPACT: string = 'compact';
  static readonly ALL_DENSITY: readonly string[] = [ThemePrefs.DENSITY_COMFORTABLE, ThemePrefs.DENSITY_COMPACT];

  /** 读全部外观偏好（存储异常 → 默认档，同时 warn 留痕）。 */
  static readSync(context: Context): ThemeSettings {
    const out = new ThemeSettings();
    try {
      const prefs = preferences.getPreferencesSync(context, { name: PREFS_NAME });
      const theme = prefs.getSync(KEY_THEME_MODE, ThemePrefs.SYSTEM);
      const font = prefs.getSync(KEY_FONT_SCALE, ThemePrefs.FONT_STANDARD);
      const density = prefs.getSync(KEY_LIST_DENSITY, ThemePrefs.DENSITY_COMFORTABLE);
      const gestures = prefs.getSync(KEY_LIST_GESTURES, true);
      out.themeMode = typeof theme === 'string' && theme !== '' ? theme : ThemePrefs.SYSTEM;
      out.fontScale = typeof font === 'string' && font !== '' ? font : ThemePrefs.FONT_STANDARD;
      out.density = typeof density === 'string' && density !== '' ? density : ThemePrefs.DENSITY_COMFORTABLE;
      out.gesturesEnabled = typeof gestures === 'boolean' ? gestures : true;
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'readSync failed: %{public}s', JSON.stringify(e));
    }
    return out;
  }

  /** 写主题三态 + 立即应用（写盘失败不阻断当次生效，冷启回落默认档）。 */
  static setThemeSync(context: Context, mode: string): void {
    ThemePrefs.putString(context, KEY_THEME_MODE, mode);
    ThemePrefs.applyTheme(context, mode);
    AppStorage.setOrCreate(STORAGE_THEME_MODE, mode);
  }

  static setFontScaleSync(context: Context, scale: string): void {
    ThemePrefs.putString(context, KEY_FONT_SCALE, scale);
    AppStorage.setOrCreate(STORAGE_FONT_SCALE, scale);
  }

  static setDensitySync(context: Context, density: string): void {
    ThemePrefs.putString(context, KEY_LIST_DENSITY, density);
    AppStorage.setOrCreate(STORAGE_DENSITY, density);
  }

  static setGesturesSync(context: Context, enabled: boolean): void {
    try {
      const prefs = preferences.getPreferencesSync(context, { name: PREFS_NAME });
      prefs.putSync(KEY_LIST_GESTURES, enabled);
      prefs.flushSync();
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'setGesturesSync failed: %{public}s', JSON.stringify(e));
    }
  }

  /** 启动/切换时应用主题到应用级 ColorMode（跟随系统 = COLOR_MODE_NOT_SET）。 */
  static applyTheme(context: Context, mode: string): void {
    try {
      const app: common.ApplicationContext = context.getApplicationContext();
      if (mode === ThemePrefs.DARK) {
        app.setColorMode(ConfigurationConstant.ColorMode.COLOR_MODE_DARK);
      } else if (mode === ThemePrefs.LIGHT) {
        app.setColorMode(ConfigurationConstant.ColorMode.COLOR_MODE_LIGHT);
      } else {
        app.setColorMode(ConfigurationConstant.ColorMode.COLOR_MODE_NOT_SET);
      }
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'applyTheme failed: %{public}s', JSON.stringify(e));
    }
  }

  /** 读快照并广播到 AppStorage（EntryAbility.onCreate 与设置页切换后各调一次）。 */
  static publishSync(context: Context): ThemeSettings {
    const s = ThemePrefs.readSync(context);
    AppStorage.setOrCreate(STORAGE_THEME_MODE, s.themeMode);
    AppStorage.setOrCreate(STORAGE_FONT_SCALE, s.fontScale);
    AppStorage.setOrCreate(STORAGE_DENSITY, s.density);
    return s;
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
}
