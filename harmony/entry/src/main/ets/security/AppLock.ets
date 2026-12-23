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

/**
 * 认证发起延迟（四次修复，窗4）：
 * 旧实现 start() 在 gate 按钮点击事务内同步立即发起——认证 widget 弹出与应用窗口
 * 焦点切换事务重叠，widget 输入框焦点未建立（系统侧证据：PasswordAuthComponent
 * onTextValueChange end length: 0 + clearPassword，项目负责人 输对密码但 widget length=0）。
 * 官方约束（User Authentication Kit「约束与限制」）：认证须在页面可交互、由用户显式触发时发起。
 * 延迟发起让点击事务先结算。
 */
const AUTH_START_DELAY_MS: number = 300;

/**
 * 官方结果码（DevEco SDK `@ohos.userIAM.userAuth.d.ts` 的 `enum UserAuthResultCode`
 * 实核，2026-12-16）——**成功是 12500000，不是 0**：
 *   SUCCESS                  = 12500000
 *   FAIL                     = 12500001
 *   GENERAL_ERROR            = 12500002
 *   CANCELED                 = 12500003
 *   TIMEOUT                  = 12500004
 *   TYPE_NOT_SUPPORT         = 12500005
 *   TRUST_LEVEL_NOT_SUPPORT  = 12500006
 *   BUSY                     = 12500007
 *   INVALID_PARAMETERS       = 12500008（since 20）
 *   LOCKED                   = 12500009
 *   NOT_ENROLLED             = 12500010
 *   CANCELED_FROM_WIDGET     = 12500011
 *   PIN_EXPIRED              = 12500013
 * 官方文档：UserAuthResultCode.SUCCESS = 12500000（认证成功且 token 有效）。
 */
export const USER_AUTH_SUCCESS: number = 12500000;

/**
 * probeEnrolled 错误码分级（R-20261216-002 hotfix；纯函数，单测可直接覆盖）：
 *   - 201（权限拒绝，缺 ohos.permission.ACCESS_BIOMETRIC）→ 'denied'：error 级，
 *     明示缺权限并提示升级/重装（release 也必须落日志，不再静默吞掉）；
 *   - 12500010（无已录入凭据 / 探测目标未录入）→ 'notEnrolled'：正常业务结果，静默返回 false；
 *   - 其余（设备不支持、IPC 异常等）→ 'warn'：warn 级留痕，不影响其它类型探测。
 */
export function classifyProbeError(code: number): string {
  if (code === 201) {
    return 'denied';
  }
  if (code === 12500010) {
    return 'notEnrolled';
  }
  return 'warn';
}

/**
 * 认证结果码分级（按 SDK `@ohos.userIAM.userAuth.d.ts` 的 UserAuthResultCode 完整枚举重映射；
 * 纯函数，单测可直接覆盖）：
 *   12500000 SUCCESS → 'success'
 *   12500001 FAIL → 'fail'
 *   12500002 GENERAL_ERROR → 'general'（唯一触发一次降级重试）
 *   12500003 CANCELED → 'canceled'
 *   12500004 TIMEOUT → 'timeout'
 *   12500005 TYPE_NOT_SUPPORT → 'typeNotSupport'
 *   12500006 TRUST_LEVEL_NOT_SUPPORT → 'trustLevelNotSupport'
 *   12500007 BUSY → 'busy'
 *   12500008 INVALID_PARAMETERS → 'invalidParameters'
 *   12500009 LOCKED → 'locked'
 *   12500010 NOT_ENROLLED → 'notEnrolled'
 *   12500011 CANCELED_FROM_WIDGET → 'canceledFromWidget'
 *   12500013 PIN_EXPIRED → 'pinExpired'
 *   其余 → 'other'
 */
export function classifyAuthResult(code: number): string {
  switch (code) {
    case 12500000:
      return 'success';
    case 12500001:
      return 'fail';
    case 12500002:
      return 'general';
    case 12500003:
      return 'canceled';
    case 12500004:
      return 'timeout';
    case 12500005:
      return 'typeNotSupport';
    case 12500006:
      return 'trustLevelNotSupport';
    case 12500007:
      return 'busy';
    case 12500008:
      return 'invalidParameters';
    case 12500009:
      return 'locked';
    case 12500010:
      return 'notEnrolled';
    case 12500011:
      return 'canceledFromWidget';
    case 12500013:
      return 'pinExpired';
    default:
      return 'other';
  }
}

/**
 * 降级组合选取（三次修复；纯函数，单测可直接覆盖）。
 * 入参 supported 为 getAvailableStatus 预校验通过的类型集合（数值：PIN=1/FACE=2/FINGERPRINT=4，
 * 与 SDK `UserAuthType` 数值一致）。
 * GENERAL_ERROR(12500002) 的降级口径：
 * 只选**单类型**——优先 PIN（锁屏凭据最稳、必录），否则 FACE，否则 FINGERPRINT；无可用返回 []。
 */
export function pickDegradedTypes(supported: number[]): number[] {
  const PIN: number = 1;
  const FACE: number = 2;
  const FINGERPRINT: number = 4;
  if (supported.indexOf(PIN) >= 0) {
    return [PIN];
  }
  if (supported.indexOf(FACE) >= 0) {
    return [FACE];
  }
  if (supported.indexOf(FINGERPRINT) >= 0) {
    return [FINGERPRINT];
  }
  return [];
}

/** 认证器能力探测结果 */
export interface AuthCapability {
  available: boolean;
  message: string;
}

export class AppLock {
  /**
   * AppStorage 键名（二次修复 R-20261216-002）：
   * 存**原始 boolean**。旧实现存 @Observed 对象、setLocked 改内层属性
   * （st.locked），依赖 @StorageLink 对"存入 AppStorage 的同一对象第一层属性"
   * 的观测——属实现细节级脆弱点（系统人脸已过但 gate 不刷新的候选断点②）。
   * 原始类型赋值必然触发 @StorageLink 刷新，无观测不确定性。
   */
  static readonly STATE_KEY: string = 'jmail_app_lock_locked';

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
      // R-20261216-002：错误分级（旧实现一律 hilog.debug → release 静默吞掉 201，
      // 三类全 false → 已录人脸/指纹仍误报"未录入"）。201=缺 ACCESS_BIOMETRIC 权限，
      // error 级明示；12500010=本类型未录入，正常 false；其余 warn。
      const err = e as BusinessError;
      const level: string = classifyProbeError(err.code);
      if (level === 'denied') {
        hilog.error(HILOG_DOMAIN, HILOG_TAG,
          'probe %{public}d failed: code=%{public}d ACCESS_BIOMETRIC denied — ' +
          '请升级/重装含权限声明的版本（R-20261216-002）', type as number, err.code);
      } else if (level === 'notEnrolled') {
        // 正常业务结果：本类型未录入凭证，静默返回 false
      } else {
        hilog.warn(HILOG_DOMAIN, HILOG_TAG,
          'probe %{public}d failed: code=%{public}d %{public}s',
          type as number, err.code, err.message);
      }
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
   * 预校验（三次修复，排查链④）：逐类型 getAvailableStatus(type, ATL1)，
   * 只请求设备真正支持的组合。预检全失败（如缺权限 201）
   * 回退历史三类型全组合，让 auth 自身给结论（不因预检误判而锁死用户）。
   */
  private static supportedTypes(): number[] {
    const FACE: userAuth.UserAuthType = userAuth.UserAuthType.FACE;
    const FINGERPRINT: userAuth.UserAuthType = userAuth.UserAuthType.FINGERPRINT;
    const PIN: userAuth.UserAuthType = userAuth.UserAuthType.PIN;
    const cand: userAuth.UserAuthType[] = [FACE, FINGERPRINT, PIN];
    const out: number[] = [];
    for (const t of cand) {
      try {
        userAuth.getAvailableStatus(t, userAuth.AuthTrustLevel.ATL1);
        out.push(t as number);
      } catch (e) {
        const err = e as BusinessError;
        hilog.info(HILOG_DOMAIN, HILOG_TAG,
          'availability %{public}d code=%{public}d (not supported)', t as number, err.code);
      }
    }
    if (out.length === 0) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'availability precheck empty, fallback to full combo');
      return [FACE as number, FINGERPRINT as number, PIN as number];
    }
    return out;
  }

  /**
   * 跑一次认证会话（三次修复重构）：返回官方 UserAuthResultCode
   * （12500000=SUCCESS 成功；-1=start 同步抛错/内部标记）。
   * 回调/兜底/日志结构与二次修复版一致。
   */
  private static runAuth(types: number[], atl: userAuth.AuthTrustLevel): Promise<number> {
    return new Promise<number>((resolve: (v: number) => void) => {
      let settled: boolean = false;
      let timer: number = -1;
      let startTimer: number = -1;
      const finish = (v: number): void => {
        if (settled) {
          return;
        }
        settled = true;
        if (timer >= 0) {
          clearTimeout(timer); // 成功/失败后清兜底计时器，不留悬空定时器
          timer = -1;
        }
        if (startTimer >= 0) {
          // 四次修复：start 延迟窗口内若已 settle（极端时序），取消待发起，不留悬空 start
          clearTimeout(startTimer);
          startTimer = -1;
        }
        try {
          instance.off('result');
        } catch (e) {
          // off 失败不影响结论
        }
        resolve(v);
      };
      const authParam: userAuth.AuthParam = {
        // 固定挑战串：本场景只证明"是本人"，不派生密钥（排查链③：挑战值恒定合规）
        challenge: new Uint8Array([49, 50, 51]),
        authType: types as ESObject as userAuth.UserAuthType[],
        authTrustLevel: atl,
      };
      const widgetParam: userAuth.WidgetParam = { title: '解锁 Jmail' };
      const instance = userAuth.getUserAuthInstance(authParam, widgetParam);
      const callback: userAuth.IAuthCallback = {
        onResult: (result: userAuth.UserAuthResult): void => {
          if (result.result !== USER_AUTH_SUCCESS) {
            hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'auth result code=%{public}d kind=%{public}s token=%{public}s',
              result.result, classifyAuthResult(result.result), result.token !== undefined ? 'yes' : 'no');
          }
          finish(result.result);
        },
      };
      instance.on('result', callback);
      // 四次修复：订阅认证中间状态（'authTip'，本 SDK d.ts 存在该重载）——
      // WIDGET_LOADED(5)/WIDGET_RELEASED(6) 落日志确认"弹窗完全就绪"时序；
      // 事件对象整体序列化，不做字段假定。旧 SDK 异常不影响认证主链。
      try {
        instance.on('authTip', (tip: userAuth.AuthTipInfo): void => {
          hilog.info(HILOG_DOMAIN, HILOG_TAG, 'auth tip %{public}s', JSON.stringify(tip));
        });
      } catch (e) {
        hilog.debug(HILOG_DOMAIN, HILOG_TAG, 'authTip subscribe unsupported');
      }
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'auth scheduled types=%{public}s atl=%{public}d delay=%{public}d',
        JSON.stringify(types), atl as number, AUTH_START_DELAY_MS);
      // 四次修复：start 延迟发起（AUTH_START_DELAY_MS）——让 gate 点击事务先结算、
      // 窗口焦点稳定后再拉起认证控件，消除"widget 输入框焦点未建立"竞态（窗4 length:0）
      startTimer = setTimeout((): void => {
        startTimer = -1;
        try {
          instance.start();
        } catch (e) {
          const err = e as BusinessError;
          hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'auth start threw: %{public}d %{public}s', err.code, err.message);
          finish(-1);
        }
      }, AUTH_START_DELAY_MS);
      // 兜底：60 秒无结果按 TIMEOUT(12500004) 结束，避免 UI 永卡在锁定态（含延迟窗口，从调度起算）
      timer = setTimeout((): void => finish(12500004), 60_000);
    });
  }

  /**
   * 触发一次认证。成功(12500000) → 解锁并返回 true；取消/失败 → 保持锁定并返回 false。
   *
   * 根因定谳（窗5 现场，2026-12-16 17:29）：系统两次回调 result=12500000、token=yes，
   * 即官方 UserAuthResultCode.SUCCESS；旧实现把 0 当成功、把 12500000 误判为 general，
   * 导致每次真成功都被判失败并误触发降级重试。本版成功判据 = 12500000。
   * 仅真正 GENERAL_ERROR(12500002) 时保留一次降级重试（单类型 + ATL2，pickDegradedTypes）。
   * 首发 = getAvailableStatus 预校验支持集 + ATL1。
   */
  static async authenticate(): Promise<boolean> {
    if (AppLock.authenticating) {
      // 防重入：用户连点会叠出多个 UserAuthInstance。
      // 二次修复：此路径旧实现**静默返回**——上一轮会话未 settle（60s 兜底窗口内）
      // 再点解锁会被无痕吞掉，正是"系统人脸过了但 APP 无反应且应用层 0 日志"
      // （c 窗 13:10 实证）的可观测缺口。现在必须落日志。
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'auth busy, rejected (previous session unsettled)');
      return false;
    }
    AppLock.authenticating = true;
    try {
      const supported: number[] = AppLock.supportedTypes();
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'supported types=%{public}s', JSON.stringify(supported));
      let code: number = await AppLock.runAuth(supported, userAuth.AuthTrustLevel.ATL1);
      if (classifyAuthResult(code) === 'general') {
        // 真正的 GENERAL_ERROR(12500002)：一次降级重试——单类型 + ATL2；只重试一次，避免反复弹认证框
        const degraded: number[] = pickDegradedTypes(supported);
        if (degraded.length > 0) {
          hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'general error, retry degraded single-type ATL2');
          code = await AppLock.runAuth(degraded, userAuth.AuthTrustLevel.ATL2);
        }
      }

      if (code === USER_AUTH_SUCCESS) {
        AppLock.unlockedAt = Date.now();
        AppLock.setLocked(false);
        hilog.info(HILOG_DOMAIN, HILOG_TAG, 'unlocked');
        return true;
      }
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'auth not passed code=%{public}d kind=%{public}s',
        code, classifyAuthResult(code));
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
    const v = AppStorage.get<boolean>(AppLock.STATE_KEY);
    return typeof v === 'boolean' ? v : false;
  }

  /**
   * 二次修复：STATE_KEY 存原始 boolean，AppStorage.setOrCreate 赋值必然
   * 触发 @StorageLink(AppLock.STATE_KEY) 订阅方刷新（gate 解锁/上锁全链）。
   */
  static setLocked(locked: boolean): void {
    AppStorage.setOrCreate<boolean>(AppLock.STATE_KEY, locked);
  }

  static forceUnlock(): void {
    AppLock.unlockedAt = 0;
    AppLock.setLocked(false);
  }
}

/**
 * 应用锁屏 gate（R-20261216-002）：全屏覆盖层，锁定态拦截主界面。
 * 订阅机制（二次修复）：@StorageLink(AppLock.STATE_KEY) 绑**原始 boolean**——
 * AppStorage.setOrCreate 赋值必然触发本层刷新（旧实现绑 @Observed 对象内层属性，
 * 观测依赖实现细节，属"系统人脸过但 gate 不刷新"的候选断点②，已消除）。
 * 由 EntryAbility.lockIfEnabled/onForeground 驱动上锁；解锁按钮调 authenticate()
 * （人脸/指纹/锁屏 PIN，ATL1 三类 OR）；失败/取消如实保持锁定并可重试（不卡死）。
 */
@Component
export struct AppLockGate {
  @StorageLink(AppLock.STATE_KEY) locked: boolean = false;
  /** 失败/取消如实呈现（二次修复）：上一次尝试未通过时提示可重试，不静默。（V1 组件用 @State） */
  @State authFailed: boolean = false;

  private unlock(): void {
    this.authFailed = false;
    AppLock.authenticate().then((ok: boolean): void => {
      if (!ok) {
        this.authFailed = true; // 失败/取消如实更新 UI（保持锁定，可重试，不卡死）
        hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'gate unlock not passed');
      }
    }).catch((e: Error): void => {
      this.authFailed = true;
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'gate unlock failed: %{public}s', e.message);
    });
  }

  build() {
    if (this.locked) {
      Stack() {
        Column({ space: 16 }) {
          Text('🔒')
            .fontSize(48)
          Text($r('app.string.settings_row_applock'))
            .fontSize(18)
            .fontWeight(600)
            .fontColor($r('app.color.c_text'))
          Text($r('app.string.applock_gate_hint'))
            .fontSize(14)
            .fontColor($r('app.color.c_text_secondary'))
            .textAlign(TextAlign.Center)
          if (this.authFailed) {
            Text($r('app.string.applock_gate_retry_hint'))
              .fontSize(14)
              .fontColor($r('app.color.c_danger'))
              .textAlign(TextAlign.Center)
          }
          Button($r('app.string.applock_gate_unlock'))
            .onClick((): void => {
              this.unlock();
            })
            .margin({ top: 8 })
        }
        .width('100%')
        .alignItems(HorizontalAlign.Center)
      }
      .width('100%')
      .height('100%')
      .backgroundColor($r('app.color.c_bg'))
      .alignContent(Alignment.Center)
    }
  }
}
