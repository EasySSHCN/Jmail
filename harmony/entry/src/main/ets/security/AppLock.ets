/**
 * 应用锁（鸿蒙侧）—— 2026-12-12
 *
 * 在此之前本能力在 TabPanes.ets 里是「本期显式挂起」的说明弹窗（H7 / R-20261211-022）。
 * 本文件把它做成真能力，口径与 Android 侧 `AppLock.kt` 对齐：
 *
 *   - 闸门时机：冷启动 + 回前台（后台停留超过 GRACE_MS 才重新上锁，
 *     避免权限弹窗 / 系统设置往返被反复拦）
 *   - 认证器：人脸 / 指纹 / 锁屏 PIN，`ATL1`（"证明是本人"这个强度；
 *     ATL4 是支付级，弹窗更重、且对设备能力要求更高）
 *   - **解锁只解 UI 闸门，不触碰 Keystore 主密码 KEK**——与 Android 同一条纪律：
 *     主密码不绑生物识别，否则后台收信（独立进程）会整体失效
 *   - 无可用认证器时明确告知并提供关闭入口，不做"开了锁却打不开"的死锁
 *
 * API 依据（SDK `@ohos.userIAM.userAuth.d.ts`，DevEco 默认 SDK）：
 *   enum UserAuthType { PIN = 1, FACE = 2, FINGERPRINT = 4, COMPANION_DEVICE = 64 }
 *   interface EnrolledState { credentialDigest: number; credentialCount: number }
 *   function getEnrolledState(authType: UserAuthType): EnrolledState   // 同步
 *   UserAuthInstance.start(): void                                      // 同步，非 Promise
 *   UserAuthInstance.on('result', IAuthCallback): void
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
 * （鸿蒙侧跨页状态的标准做法）。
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
   * 单类型探测：该认证方式是否已录入凭证。
   * `getEnrolledState` 是同步 API，返回 credentialCount。
   * 单类型失败（旧设备不支持）只记 debug，不影响其它类型。
   */
  private static probeEnrolled(type: userAuth.UserAuthType): boolean {
    try {
      const state: userAuth.EnrolledState = userAuth.getEnrolledState(type);
      return state.credentialCount > 0;
    } catch (e) {
      hilog.debug(HILOG_DOMAIN, HILOG_TAG, 'probe %{public}d failed', type as number);
      return false;
    }
  }

  /**
   * 探测本机是否有可用认证器。
   *
   * 为什么必须先问这一句：若设备既没录人脸/指纹、也没设锁屏 PIN，
   * "打开应用锁"就等于"把自己锁在外面"。
   *
   * `getEnrolledState` 是**同步** API，返回 credentialCount（已录入凭证数）。
   */
  static checkCapability(): AuthCapability {
    // ArkTS 不允许 Array<{...}> 这种内联对象类型，所以逐个探测
    const available: string[] = [];
    if (AppLock.probeEnrolled(userAuth.UserAuthType.FACE)) {
      available.push('人脸');
    }
    if (AppLock.probeEnrolled(userAuth.UserAuthType.FINGERPRINT)) {
      available.push('指纹');
    }
    if (AppLock.probeEnrolled(userAuth.UserAuthType.PIN)) {
      available.push('锁屏 PIN');
    }
    if (available.length === 0) {
      return {
        available: false,
        message: '本机尚未录入人脸、指纹或锁屏 PIN。请先在「设置 → 生物识别和密码」录入后再开启应用锁。',
      };
    }
    return { available: true, message: '可用：' + available.join(' / ') };
  }

  // ------------------------------------------------------------ 解锁

  /**
   * 触发一次认证。成功 → 解锁并返回 true；取消/失败 → 保持锁定并返回 false。
   *
   * 注意 `start()` 返回 void（同步），错误以同步 throw 或通过 result 回调给出，
   * 因此这里用 try/catch 包住 start()，并给一个 60 秒兜底避免 UI 永卡。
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
          userAuth.UserAuthType.PIN,
        ],
        authTrustLevel: userAuth.AuthTrustLevel.ATL1,
      };
      const widgetParam: userAuth.WidgetParam = { title: '解锁 Jmail' };
      const instance = userAuth.getUserAuthInstance(authParam, widgetParam);

      const ok: boolean = await new Promise<boolean>((resolve: (v: boolean) => void) => {
        let settled: boolean = false;
        const finish = (v: boolean): void => {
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
        const callback: userAuth.IAuthCallback = {
          onResult: (result: userAuth.UserAuthResult): void => {
            // result === 0 表示 SUCCESS
            finish(result.result === 0);
          },
        };
        instance.on('result', callback);
        try {
          instance.start();
        } catch (e) {
          const err = e as BusinessError;
          hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'auth start threw: %{public}d %{public}s', err.code, err.message);
          finish(false);
        }
        // 兜底：60 秒无结果视为放弃，避免 UI 永卡在锁定态
        setTimeout((): void => finish(false), 60_000);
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
    return st !== undefined ? st.locked : false;
  }

  static setLocked(locked: boolean): void {
    let st = AppStorage.get<AppLockState>(AppLock.STATE_KEY);
    if (st === undefined) {
      st = new AppLockState();
      AppStorage.setOrCreate<AppLockState>(AppLock.STATE_KEY, st);
    }
    st.locked = locked;
  }

  static forceUnlock(): void {
    AppLock.unlockedAt = 0;
    AppLock.setLocked(false);
  }
}
