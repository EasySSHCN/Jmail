/**
 * 通知与后台收信偏好（M3-W4 后台收信线：docs/06 §5 三层调度 + docs/10 §5.7）。
 *
 * 存储：与 LocalePrefs / ThemePrefs 同一 Preferences 池 'jmail_prefs'（键名风格对齐 Android
 * PrefsStore）。本类占用：
 *   notify_new_mail_enabled   Boolean  新邮件通知总开关（默认开）
 *   notify_realtime_enabled   Boolean  「实时收信」开关 = 前台同步挂长时任务（默认开）
 *   notify_lock_hide          Boolean  锁屏隐藏内容（默认关）
 *   notify_dnd_enabled        Boolean  免打扰时段开关（默认关）
 *   notify_dnd_start          String   'HH:mm' 免打扰开始（默认 22:00）
 *   notify_dnd_end            String   'HH:mm' 免打扰结束（默认 08:00）
 *   notify_muted_accounts     String   JSON 数组串 '[1,3]' 按账户静音
 *   notify_sync_interval      Number   周期兜底间隔分钟（15/30/60，默认 30）
 *
 * 全同步 API + 失败回退默认值（与 LocalePrefs 同纪律：写盘失败不阻断 UI，hilog 留痕）。
 */

import { preferences } from '@kit.ArkData';
import { Context } from '@kit.AbilityKit';
import { hilog } from '@kit.PerformanceAnalysisKit';

const PREFS_NAME: string = 'jmail_prefs';
const KEY_NEW_MAIL: string = 'notify_new_mail_enabled';
const KEY_REALTIME: string = 'notify_realtime_enabled';
const KEY_LOCK_HIDE: string = 'notify_lock_hide';
const KEY_DND: string = 'notify_dnd_enabled';
const KEY_DND_START: string = 'notify_dnd_start';
const KEY_DND_END: string = 'notify_dnd_end';
const KEY_MUTED: string = 'notify_muted_accounts';
const KEY_INTERVAL: string = 'notify_sync_interval';
const HILOG_DOMAIN: number = 0x0000;
const HILOG_TAG: string = 'NotifyPrefs';

/** 通知偏好快照。 */
export class NotifySettings {
  newMailEnabled: boolean = true;
  realtimeEnabled: boolean = true;
  lockScreenHide: boolean = false;
  dndEnabled: boolean = false;
  dndStart: string = '22:00';
  dndEnd: string = '08:00';
  mutedAccounts: number[] = [];
  syncIntervalMin: number = 30;
}

export class NotifyPrefs {
  /** 周期兜底可选间隔（分钟）：15/30/60（系统 repeatCycleTime 有下限，启动时由 BackgroundSync 归一）。 */
  static readonly INTERVALS: number[] = [15, 30, 60];

  static readSync(context: Context): NotifySettings {
    const out = new NotifySettings();
    try {
      const prefs = preferences.getPreferencesSync(context, { name: PREFS_NAME });
      const nm = prefs.getSync(KEY_NEW_MAIL, true);
      const rt = prefs.getSync(KEY_REALTIME, true);
      const hide = prefs.getSync(KEY_LOCK_HIDE, false);
      const dnd = prefs.getSync(KEY_DND, false);
      const ds = prefs.getSync(KEY_DND_START, '22:00');
      const de = prefs.getSync(KEY_DND_END, '08:00');
      const muted = prefs.getSync(KEY_MUTED, '[]');
      const iv = prefs.getSync(KEY_INTERVAL, 30);
      out.newMailEnabled = typeof nm === 'boolean' ? nm : true;
      out.realtimeEnabled = typeof rt === 'boolean' ? rt : true;
      out.lockScreenHide = typeof hide === 'boolean' ? hide : false;
      out.dndEnabled = typeof dnd === 'boolean' ? dnd : false;
      out.dndStart = typeof ds === 'string' && ds !== '' ? ds : '22:00';
      out.dndEnd = typeof de === 'string' && de !== '' ? de : '08:00';
      out.mutedAccounts = NotifyPrefs.parseMuted(typeof muted === 'string' ? muted : '[]');
      out.syncIntervalMin = typeof iv === 'number' && iv > 0 ? iv : 30;
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'readSync failed: %{public}s', JSON.stringify(e));
    }
    return out;
  }

  static setNewMailSync(context: Context, enabled: boolean): void {
    NotifyPrefs.putBool(context, KEY_NEW_MAIL, enabled);
  }

  static setRealtimeSync(context: Context, enabled: boolean): void {
    NotifyPrefs.putBool(context, KEY_REALTIME, enabled);
  }

  static setLockHideSync(context: Context, enabled: boolean): void {
    NotifyPrefs.putBool(context, KEY_LOCK_HIDE, enabled);
  }

  static setDndEnabledSync(context: Context, enabled: boolean): void {
    NotifyPrefs.putBool(context, KEY_DND, enabled);
  }

  static setDndRangeSync(context: Context, start: string, end: string): void {
    NotifyPrefs.putString(context, KEY_DND_START, NotifyPrefs.normalizeTime(start));
    NotifyPrefs.putString(context, KEY_DND_END, NotifyPrefs.normalizeTime(end));
  }

  static setMutedSync(context: Context, accountIds: number[]): void {
    NotifyPrefs.putString(context, KEY_MUTED, JSON.stringify(accountIds));
  }

  static setIntervalSync(context: Context, minutes: number): void {
    try {
      const prefs = preferences.getPreferencesSync(context, { name: PREFS_NAME });
      prefs.putSync(KEY_INTERVAL, minutes);
      prefs.flushSync();
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'setInterval failed: %{public}s', JSON.stringify(e));
    }
  }

  /** 免打扰判定（支持跨零点区间，如 22:00–08:00）。 */
  static isInDnd(s: NotifySettings, now: Date): boolean {
    if (!s.dndEnabled) {
      return false;
    }
    const cur = now.getHours() * 60 + now.getMinutes();
    const from = NotifyPrefs.toMinutes(s.dndStart);
    const to = NotifyPrefs.toMinutes(s.dndEnd);
    if (from === to) {
      return false; // 起止相同视为未设置，避免"整天静音"的意外
    }
    if (from < to) {
      return cur >= from && cur < to;
    }
    return cur >= from || cur < to; // 跨零点
  }

  /** 'HH:mm' → 当日分钟数（非法输入回退 0）。 */
  static toMinutes(hhmm: string): number {
    const parts = hhmm.split(':');
    if (parts.length !== 2) {
      return 0;
    }
    const h = Number(parts[0]);
    const m = Number(parts[1]);
    if (isNaN(h) || isNaN(m)) {
      return 0;
    }
    return Math.max(0, Math.min(23, h)) * 60 + Math.max(0, Math.min(59, m));
  }

  /** 归一到 'HH:mm'（越界钳制，非法回退 00:00）。 */
  static normalizeTime(input: string): string {
    const mins = NotifyPrefs.toMinutes(input);
    const h = Math.floor(mins / 60);
    const m = mins % 60;
    return `${h.toString().padStart(2, '0')}:${m.toString().padStart(2, '0')}`;
  }

  private static parseMuted(json: string): number[] {
    const out: number[] = [];
    try {
      const arr = JSON.parse(json) as number[];
      if (Array.isArray(arr)) {
        for (const v of arr) {
          if (typeof v === 'number') {
            out.push(v);
          }
        }
      }
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'parseMuted failed: %{public}s', JSON.stringify(e));
    }
    return out;
  }

  private static putBool(context: Context, key: string, value: boolean): void {
    try {
      const prefs = preferences.getPreferencesSync(context, { name: PREFS_NAME });
      prefs.putSync(key, value);
      prefs.flushSync();
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'putBool(%{public}s) failed: %{public}s', key, JSON.stringify(e));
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
}
