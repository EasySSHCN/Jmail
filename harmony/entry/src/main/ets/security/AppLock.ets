/**
 * 应用锁（鸿蒙侧）—— 2026-12-12
 *
 * 在此之前本能力在 TabPanes.ets 里是「本期显式挂起」的说明弹窗（H7 / R-20261211-022）。
 * 本文件把它做成真能力，口径与 Android 侧 `AppLock.kt` 对齐：
 *
 *   - 闸门时机：冷启动 + 回前台（后台停留超过 GRACE_MS 才重新上锁，
 *     避免权限弹窗 / 系统设置往返被反复拦）
 *   - 认证器：人脸 / 指纹 / 锁屏口令，`ATL1`（"证明是本人"这个强度；ATL4 是支付级，弹窗更重）
 *   - **解锁只解 UI 闸门，不触碰 Keystore 主密码 KEK**——与 Android 同一条纪律：
 *     主密码不绑生物识别，否则后台收信（独立进程）会整体失效
 *   - 无可用认证器时明确告知并提供关闭入口，不做"开了锁却打不开"的死锁
 *
 * 存储：与 LocalePrefs / NotifyPrefs 同一套 `dataPreferences`（文件 `jmail_prefs`，
 * 键 `app_lock_enabled`），全同步 API。
 */

import { preferences } from '@kit.ArkData';
import { Context } from '@kit.AbilityKit';
import { userAuth } from '@kit.UserAuthenticationKit';
import { BusinessError } from '@kit.BasicServicesKit';
import { hilog } from '@kit.PerformanceAnalysisKit';

const PREFS_NAME: string = 'jmail_prefs';
const KEY_ENABLED: string = 'app_lock_enabled';
const HILOG_DOMAIN: number = 0x0000;
const HILOG_TAG: string = 'JmailAppLock';

/** 后台停留宽限：< 30s 回前台不重新上锁（与 Android 的 GRACE_MS 一致） */
const GRACE_MS: number = 30_000;

/** 认证器能力探测结果 */
export interface AuthCapability {
  available: boolean;
  message: string;
}

/**
 * 应用锁状态。放 AppStorage 供各页面 @StorageLink 订阅
 * （鸿蒙侧跨页状态的标准做法，同 NotifyPrefs 的用法）。
 */
@Observed
export class AppLockState {
  locked: boolean = false;
}

export class AppLock {
  /** AppStorage 键名 */
  static readonly STATE_KEY: string = 'jmail_app_lock_state';

  private static backgroundedAt: number = 0;
  private static unlockedAt: number = 0;
  private static authenticating: boolean = false;

  // ------------------------------------------------------------ 开关持久化

  /** 读开关（缺省关；存储异常静默回退关）。 */
  static isEnabled(context: Context): boolean {
    try {
      const prefs = preferences.getPreferencesSync(context, { name: PREFS_NAME });
      const v = prefs.getSync(KEY_ENABLED, false);
      return typeof v === 'boolean' ? v : false;
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'isEnabled failed: %{public}s', JSON.stringify(e));
      return false;
    }
  }

  /** 写开关；关闭时立刻解除锁定态。 */
  static setEnabled(context: Context, enabled: boolean): void {
    try {
      const prefs = preferences.getPreferencesSync(context, { name: PREFS_NAME });
      prefs.putSync(KEY_ENABLED, enabled);
      prefs.flushSync();
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'setEnabled failed: %{public}s', JSON.stringify(e));
    }
    if (!enabled) {
      AppLock.forceUnlock();
    }
  }

  // ------------------------------------------------------------ 生命周期闸门

  /** 冷启动判定：开关打开即上锁。 */
  static lockIfEnabled(context: Context): void {
    if (!AppLock.isEnabled(context)) {
      AppLock.forceUnlock();
      return;
    }
    AppLock.setLocked(true);
  }

  /** 后台时间点（配合 onForeground 判断是否超过宽限）。 */
  static onBackground(): void {
    AppLock.backgroundedAt = Date.now();
  }

  /**
   * 回前台：开关开且后台停留超宽限 → 重新上锁。
   * 刚解锁的宽限期内不重复上锁（否则从系统设置返回就被拦一次，体验很差）。
   */
  static onForeground(context: Context): void {
    if (!AppLock.isEnabled(context)) {
      AppLock.forceUnlock();
      return;
    }
    const now = Date.now();
    if (AppLock.unlockedAt !== 0 && now - AppLock.unlockedAt <= GRACE_MS) {
      return;
    }
    const away = AppLock.backgroundedAt === 0 ? Number.MAX_SAFE_INTEGER : now - AppLock.backgroundedAt;
    if (AppLock.isLocked() || away > GRACE_MS) {
      AppLock.setLocked(true);
    }
  }

  // ------------------------------------------------------------ 认证器能力

  /**
   * 探测本机是否有可用认证器。
   *
   * 为什么必须先问这一句：若设备既没录人脸/指纹、也没设锁屏口令，
   * "打开应用锁"就等于"把自己锁在外面"。UI 要在开关前给出结论。
   */
  static async checkCapability(): Promise<AuthCapability> {
    const candidates: userAuth.UserAuthType[] = [
      userAuth.UserAuthType.FACE,
      userAuth.UserAuthType.FINGERPRINT,
      userAuth.UserAuthType.PRIVATE_PIN,
      userAuth.UserAuthType.PRIVATE_PASSWORD,
    ];
    const names: string[] = [];
    for (const t of candidates) {
      try {
        const state: userAuth.EnrolledState = await userAuth.getEnrolledState(t);
        // enrolledAuthType !== 0 表示该类型已录入
        if (state.enrolledAuthType !== 0) {
          if (t === userAuth.UserAuthType.FACE) {
            names.push('人脸');
          } else if (t === userAuth.UserAuthType.FINGERPRINT) {
            names.push('指纹');
          } else {
            names.push('锁屏口令');
          }
        }
      } catch (e) {
        // 单类型探测失败不影响其它类型
        hilog.debug(HILOG_DOMAIN, HILOG_TAG, 'probe type %{public}d failed', t as number);
      }
    }
    if (names.length === 0) {
      return {
        available: false,
        message: '本机尚未录入人脸、指纹或锁屏口令。请先在「设置 → 生物识别和密码」录入后再开启应用锁。',
      };
    }
    return { available: true, message: '可用：' + names.join(' / ') };
  }

  // ------------------------------------------------------------ 解锁

  /**
   * 触发一次认证。成功 → 解锁并返回 true；取消/失败 → 保持锁定并返回 false。
   */
  static async authenticate(): Promise<boolean> {
    if (AppLock.authenticating) {
      // 防重入：用户连点会叠出多个 UserAuthInstance
      return false;
    }
    AppLock.authenticating = true;
    try {
      const authParam: userAuth.AuthParam = {
        // 固定挑战串：本场景只证明"是本人"，不派生密钥
        challenge: new Uint8Array([49, 50, 51]),
        authType: [
          userAuth.UserAuthType.FACE,
          userAuth.UserAuthType.FINGERPRINT,
          userAuth.UserAuthType.PRIVATE_PIN,
          userAuth.UserAuthType.PRIVATE_PASSWORD,
        ],
        authTrustLevel: userAuth.AuthTrustLevel.ATL1,
      };
      const widgetParam: userAuth.WidgetParam = { title: '解锁 Jmail' };
      const instance = userAuth.getUserAuthInstance(authParam, widgetParam);

      const ok = await new Promise<boolean>((resolve) => {
        let settled = false;
        const finish = (v: boolean) => {
          if (settled) {
            return;
          }
          settled = true;
          try {
            instance.off('result');
          } catch (e) {
            // off 失败不影响结论
          }
          resolve(v);
        };
        instance.on('result', {
          onResult: (result: userAuth.UserAuthResult) => {
            // result === 0 表示 SUCCESS
            finish(result.result === 0);
          },
        });
        instance.start().catch((e: BusinessError) => {
          hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'auth start failed: %{public}d %{public}s', e.code, e.message);
          finish(false);
        });
        // 兜底：60 秒无结果视为放弃，避免 UI 永卡在锁定态
        setTimeout(() => finish(false), 60_000);
      });

      if (ok) {
        AppLock.unlockedAt = Date.now();
        AppLock.setLocked(false);
        hilog.info(HILOG_DOMAIN, HILOG_TAG, 'unlocked');
        return true;
      }
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'auth not passed');
      return false;
    } catch (e) {
      const err = e as BusinessError;
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'auth exception: %{public}d %{public}s', err.code, err.message);
      return false;
    } finally {
      AppLock.authenticating = false;
    }
  }

  // ------------------------------------------------------------ 状态读写

  /** 当前是否锁定（供 UI 主动查询；订阅请用 @StorageLink(AppLock.STATE_KEY)）。 */
  static isLocked(): boolean {
    const st = AppStorage.get<AppLockState>(AppLock.STATE_KEY);
    return st ? st.locked : false;
  }

  static setLocked(locked: boolean): void {
    let st = AppStorage.get<AppLockState>(AppLock.STATE_KEY);
    if (!st) {
      st = new AppLockState();
      AppStorage.setOrCreate(AppLock.STATE_KEY, st);
    }
    st.locked = locked;
  }

  static forceUnlock(): void {
    AppLock.unlockedAt = 0;
    AppLock.setLocked(false);
  }
}
