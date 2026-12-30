/**
 * Jmail Harmony 移动端 OTA 管理器（0.8.20 开发阶段 阶段 A 检查 + 开发阶段 应用内下载/校验/交付）。
 *
 * 开发阶段 链路（docs/0.8.20-harmony-ota-download-plan.md）：
 *   Available/ManualRequired → 用户点「立即更新」→ OtaManager.startDownload(context)
 *   → OtaDownloader（request.agent · 进度/暂停/恢复/取消/重试/Range 续传）→ verifying
 *   → ready（size/sha256/HAP module.json 断言通过，停住等用户）→ 用户点「保存安装包」
 *   → OtaManager.savePackage(context) → OtaDelivery.saveHap（delivering）
 *   → awaiting_user_confirm（savedUri 就绪；自动 best-effort OtaDelivery.openHap + 引导文案）
 *   → 失败则 error + errorCode（save 失败重试保存，其余重试下载）。
 *   普通应用无法代码安装：最终安装由系统文件管理/安装确认完成，openHap 仅 best-effort。
 *
 * 检查链路（docs/ota-mobile-manifest.md §4，协调方 2026-12-19 21:27 裁定②）：
 *   1. 拉 `https://jmail.cn/ota/mobile/manifest.json` + `.sig`
 *      （beta 开关 → `/ota/mobile/beta/manifest.json`；请求头 Cache-Control/Pragma: no-cache）。
 *   2. **先验签后解析**：manifest 精确响应字节 + 64B raw Ed25519 签名 → core NAPI
 *      `JmailRepository.verifyOtaSignature(data, sig)`（pubkey 省略 = core 内置生产公钥
 *      dff324bb…c48a87）；验签失败整对重取一次，仍失败 fail-closed。
 *   3. 解析并校验 schema/purpose/mobile/渠道/appId/URL/sha256/api/versionCode…
 *   4. 选 variant：渠道一致、versionCode 严格大于当前（当前 0.8.19/vc32 → 要求 >32）、
 *      api ≤ 设备 sdkApiVersion → 取最高 versionCode → minVersion（不满足 = ManualRequired 强制）
 *      → rolloutPercent 用本地安装 ID 的 SHA-256 前 4 字节大端 mod 100 取桶（未命中 = Deferred）
 *      → 非强制版本被忽略 = UpToDate → 否则 Available。
 *   5. 状态：Available / Deferred / ManualRequired(forced) / UpToDate / Error；
 *      检查失败一律 Error（带原因），**绝不显示「已是最新」**。
 *
 * 官网下载（`openLink` 打开 https://jmail.cn/download.html）保留为失败/兜底入口，但不再是唯一升级行动。
 * 本文件不调用任何系统安装 API（无 INSTALL_BUNDLE / bundleManager.install）。
 *
 * 阶段 B 预留（不启用）：应用上架华为应用市场后接入 AppGallery Kit `updateManager`
 * （checkAppUpdate / showUpdateDialog）。见文件尾部 `reservedAppGalleryUpdateStageB()`；
 * 阶段 A 不 import、不声明任何 updateManager 相关权限/元数据。
 */

import { bundleManager, common, Want } from '@kit.AbilityKit';
import { deviceInfo, emitter } from '@kit.BasicServicesKit';
import { http } from '@kit.NetworkKit';
import { util } from '@kit.ArkTS';
import { cryptoFramework } from '@kit.CryptoArchitectureKit';
import { hilog } from '@kit.PerformanceAnalysisKit';
import { JmailRepository } from '../core/JmailRepository';
import { PrivacyPrefs } from '../../components/PrivacyGate';
import {
  OtaAutoCheckModes, OtaCheckState, OtaDownloadPhase, OtaDownloadState, OtaError, OtaErrorCode, OtaPhase,
  OtaVariant
} from './OtaModels';
import { OtaPrefs, OtaSettings } from './OtaPrefs';
import { failBackoffMs, OTA_HARMONY_APP_ID, parseManifest, selectionOf } from './OtaLogic';
import { OtaDownloader } from './OtaDownload';
// 开发阶段 交付：保存到用户目录 / best-effort 打开（OtaDelivery.ets 由 m3b-delivery 提供，签名见实现约定）。
import { OtaDelivery } from './OtaDelivery';

const HILOG_DOMAIN: number = 0x0000;
const HILOG_TAG: string = 'OtaManager';

export class OtaManager {
  /** 状态变更事件（emitter；监听方收到后调 OtaManager.currentState() 读取快照，含 .download）。 */
  static readonly EVENT_CHANGED: string = 'jmail.ota.changed';
  /** 开发阶段：下载/校验/交付状态变化专用事件（内容与 EVENT_CHANGED 中的 download 同步）。 */
  static readonly EVENT_DOWNLOAD: string = 'jmail.ota.download';
  /** 阶段 A 官网下载页（系统浏览器打开）。 */
  static readonly OFFICIAL_DOWNLOAD_URL: string = 'https://jmail.cn/download.html';
  static readonly STABLE_MANIFEST_URL: string = 'https://jmail.cn/ota/mobile/manifest.json';
  static readonly BETA_MANIFEST_URL: string = 'https://jmail.cn/ota/mobile/beta/manifest.json';
  private static readonly MAX_MANIFEST_BYTES: number = 512 * 1024;
  private static readonly FIRST_CHECK_DELAY_MS: number = 3000;
  private static readonly DAY_MS: number = 24 * 60 * 60 * 1000;
  private static readonly WEEK_MS: number = 7 * 24 * 60 * 60 * 1000;

  private static state: OtaCheckState = new OtaCheckState();
  private static checking: boolean = false;
  private static launchTimer: number = -1;
  private static installedName: string = '';
  private static installedCode: number = 0;
  // 开发阶段：下载/校验/交付状态（UI 唯一读取来源；下载器只通过 listener 上报 transport 状态）。
  private static dlState: OtaDownloadState = new OtaDownloadState();
  private static deliveryContext: common.UIAbilityContext | null = null;
  private static delivering: boolean = false;
  /** 交付世代：取消/重新开始时递增，旧 saveHap/openHap 的迟到结果不得覆盖新状态。 */
  private static deliverySeq: number = 0;

  private constructor() {
  }

  /** 最近一次检查状态快照（拷贝；UI 只读）。 */
  static currentState(): OtaCheckState {
    const s = new OtaCheckState();
    const cur = OtaManager.state;
    s.phase = cur.phase;
    s.candidate = cur.candidate;
    s.errorCode = cur.errorCode;
    s.errorDetail = cur.errorDetail;
    s.currentVersionName = cur.currentVersionName;
    s.currentVersionCode = cur.currentVersionCode;
    s.checkedAt = cur.checkedAt;
    s.download = OtaManager.copyDownload(OtaManager.dlState);
    return s;
  }

  /** 开发阶段：当前下载/校验/交付状态快照（拷贝；UI 只读）。 */
  static currentDownloadState(): OtaDownloadState {
    return OtaManager.copyDownload(OtaManager.dlState);
  }

  /**
   * 应用启动（隐私已同意后）调用：延迟 3s 自动检查一次（按频率档 + 失败退避决定是否真正拉取）。
   * 幂等：同一进程内重复调用只保留一个延迟任务（页面重建时如已触发则按 due 逻辑判定）。
   */
  static onAppLaunch(context: common.UIAbilityContext): void {
    OtaManager.refreshInstalled();
    if (OtaManager.launchTimer >= 0) {
      return;
    }
    OtaManager.launchTimer = setTimeout(() => {
      OtaManager.launchTimer = -1;
      OtaManager.autoCheckIfDue(context).catch((e: Error) => {
        hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'auto check unexpected error: %{public}s', e.message);
      });
    }, OtaManager.FIRST_CHECK_DELAY_MS);
    hilog.info(HILOG_DOMAIN, HILOG_TAG, 'auto check scheduled in %{public}d ms', OtaManager.FIRST_CHECK_DELAY_MS);
  }

  /** 自动检查是否到期（四档 + 失败退避）；到期才发起 checkForUpdate(manual=false)。 */
  static async autoCheckIfDue(context: common.UIAbilityContext): Promise<void> {
    if (!PrivacyPrefs.isAccepted(context)) {
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'auto check skipped: privacy not accepted');
      return;
    }
    const settings: OtaSettings = OtaPrefs.readSync(context);
    if (settings.autoMode === OtaAutoCheckModes.OFF) {
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'auto check skipped: mode=off');
      return;
    }
    const now = Date.now();
    const nextAllowed = OtaPrefs.nextAllowedAtSync(context);
    if (nextAllowed > now) {
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'auto check skipped: backoff until %{public}d', nextAllowed);
      return;
    }
    const last = OtaPrefs.lastSuccessAtSync(context);
    let interval = 0;
    if (settings.autoMode === OtaAutoCheckModes.DAILY) {
      interval = OtaManager.DAY_MS;
    } else if (settings.autoMode === OtaAutoCheckModes.WEEKLY) {
      interval = OtaManager.WEEK_MS;
    }
    const due = settings.autoMode === OtaAutoCheckModes.LAUNCH || last === 0 || now - last >= interval;
    if (!due) {
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'auto check skipped: not due (mode=%{public}s)', settings.autoMode);
      return;
    }
    hilog.info(HILOG_DOMAIN, HILOG_TAG, 'auto check due (mode=%{public}s, manual=false)', settings.autoMode);
    await OtaManager.checkForUpdate(context, false);
  }

  /**
   * 检查更新（手动/自动共用；并发保护：进行中直接返回当前状态）。
   * 永不抛异常：所有失败都收敛为 phase=ERROR + errorCode/errorDetail，并记录退避。
   */
  static async checkForUpdate(context: common.UIAbilityContext, manual: boolean): Promise<OtaCheckState> {
    if (OtaManager.checking) {
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'check ignored: already checking');
      return OtaManager.currentState();
    }
    if (!PrivacyPrefs.isAccepted(context)) {
      // 隐私未同意前零联网（自动/手动同门禁）。
      return OtaManager.failAndPublish(context, new OtaError(OtaErrorCode.PRIVACY, 'privacy not accepted'));
    }
    OtaManager.checking = true;
    OtaManager.refreshInstalled();
    const currentName = OtaManager.installedName;
    const currentCode = OtaManager.installedCode;
    try {
      // 当前安装版本身份不可读时 fail-closed（避免把 currentCode=0 当成可升级基线）。
      if (currentCode <= 0 || currentName === '') {
        throw new OtaError(OtaErrorCode.INTERNAL, 'installed version unavailable');
      }
      const settings: OtaSettings = OtaPrefs.readSync(context);
      const channel = settings.betaChannel ? 'beta' : 'stable';
      const url = channel === 'beta' ? OtaManager.BETA_MANIFEST_URL : OtaManager.STABLE_MANIFEST_URL;

      const checkingState = new OtaCheckState();
      checkingState.phase = OtaPhase.CHECKING;
      checkingState.currentVersionName = currentName;
      checkingState.currentVersionCode = currentCode;
      OtaManager.publish(checkingState);
      hilog.info(HILOG_DOMAIN, HILOG_TAG,
        'check start manual=%{public}s channel=%{public}s current=%{public}s/%{public}d',
        String(manual), channel, currentName, currentCode);

      // 1) 拉 manifest + .sig（no-cache；轮转窗口验签失败整对重取一次）。
      let manifestBytes: Uint8Array | null = null;
      let lastSigError = '';
      for (let attempt = 1; attempt <= 2; attempt++) {
        const data: Uint8Array = await OtaManager.fetchBytes(url, 'application/json');
        if (data.length === 0 || data.length > OtaManager.MAX_MANIFEST_BYTES) {
          throw new OtaError(OtaErrorCode.MANIFEST, 'manifest size=' + data.length);
        }
        const sig: Uint8Array = await OtaManager.fetchBytes(url + '.sig', 'application/octet-stream');
        if (sig.length !== 64) {
          lastSigError = 'sig length=' + sig.length;
          hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'manifest sig bad length attempt=%{public}d (%{public}s)',
            attempt, lastSigError);
          if (attempt === 2) {
            throw new OtaError(OtaErrorCode.SIGNATURE, lastSigError);
          }
          continue;
        }
        let ok = false;
        try {
          // 2) 先验签（核心 raw Ed25519，内置生产公钥）；**.so 未导出该符号 → 抛异常 → fail-closed**。
          ok = await JmailRepository.verifyOtaSignature(data, sig);
        } catch (e) {
          throw new OtaError(OtaErrorCode.SIGNATURE_UNAVAILABLE, (e as Error).message);
        }
        if (ok) {
          manifestBytes = data;
          break;
        }
        lastSigError = 'ed25519 verify failed';
        hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'manifest signature verify failed attempt=%{public}d', attempt);
        if (attempt === 2) {
          throw new OtaError(OtaErrorCode.SIGNATURE, lastSigError);
        }
      }
      if (manifestBytes === null) {
        throw new OtaError(OtaErrorCode.SIGNATURE, lastSigError);
      }
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'manifest signature ok bytes=%{public}d', manifestBytes.length);

      // 3) 解析 + 严格校验（schema/purpose/mobile/渠道/appId/URL/sha256/api/versionCode）。
      const text: string = util.TextDecoder.create('utf-8').decodeToString(manifestBytes);
      const variants: OtaVariant[] = parseManifest(text, channel, OTA_HARMONY_APP_ID);

      // 4) 选择 variant：渠道一致、versionCode 严格大于当前、api ≤ 设备 API；取最高 versionCode。
      const state = new OtaCheckState();
      state.currentVersionName = currentName;
      state.currentVersionCode = currentCode;
      state.checkedAt = Date.now();
      let eligible: OtaVariant[] = [];
      const deviceApi: number = deviceInfo.sdkApiVersion;
      for (let i = 0; i < variants.length; i++) {
        const v = variants[i];
        if (v.channel !== channel) {
          continue;
        }
        if (v.versionCode <= currentCode) {
          continue;
        }
        if (v.api > deviceApi) {
          continue;
        }
        eligible.push(v);
      }
      if (eligible.length === 0) {
        // harmony 平台缺省 / 无更高 versionCode / api 不满足 → 无更新。
        state.phase = OtaPhase.UP_TO_DATE;
      } else {
        let top: OtaVariant = eligible[0];
        for (let i = 1; i < eligible.length; i++) {
          if (eligible[i].versionCode > top.versionCode) {
            top = eligible[i];
          }
        }
        let bucket = -1;
        if (top.rolloutPercent < 100) {
          const installId = OtaPrefs.installIdSync(context);
          bucket = await OtaManager.rolloutBucket(installId);
        }
        const ignored = OtaPrefs.ignoredVersionCodeSync(context);
        const phase = selectionOf(top.versionCode, currentCode, currentName, top.minVersion, bucket,
          top.rolloutPercent, top.forced, ignored);
        state.phase = phase;
        state.candidate = phase === OtaPhase.UP_TO_DATE ? null : top;
        if (phase === OtaPhase.DEFERRED) {
          hilog.info(HILOG_DOMAIN, HILOG_TAG,
            'candidate %{public}s/%{public}d deferred (bucket=%{public}d rollout=%{public}d)',
            top.version, top.versionCode, bucket, top.rolloutPercent);
        }
      }

      // 成功：记录最近成功时间、清零失败退避。
      OtaPrefs.setLastSuccessAt(context, state.checkedAt);
      OtaPrefs.setFailCount(context, 0);
      OtaPrefs.setNextAllowedAt(context, 0);
      OtaManager.publish(state);
      hilog.info(HILOG_DOMAIN, HILOG_TAG,
        'check done phase=%{public}s candidate=%{public}s/%{public}d',
        state.phase, state.candidate !== null ? state.candidate.version : '-',
        state.candidate !== null ? state.candidate.versionCode : 0);
      return state;
    } catch (e) {
      return OtaManager.failAndPublish(context, e as OtaError);
    } finally {
      OtaManager.checking = false;
    }
  }

  /** 忽略当前非强制版本（仅 Available 且 candidate.forced=false；ManualRequired 无忽略入口）。 */
  static ignoreCurrent(context: common.UIAbilityContext): void {
    const cur = OtaManager.state;
    if (cur.phase !== OtaPhase.AVAILABLE || cur.candidate === null || cur.candidate.forced) {
      return;
    }
    OtaPrefs.setIgnoredVersionCode(context, cur.candidate.versionCode);
    const next = new OtaCheckState();
    next.phase = OtaPhase.UP_TO_DATE;
    next.currentVersionName = cur.currentVersionName;
    next.currentVersionCode = cur.currentVersionCode;
    next.checkedAt = Date.now();
    OtaManager.publish(next);
    hilog.info(HILOG_DOMAIN, HILOG_TAG, 'ignored version %{public}s/%{public}d',
      cur.candidate.version, cur.candidate.versionCode);
  }

  /**
   * 阶段 A 官网下载页：优先 `UIAbilityContext.openLink`（需 ability 可跳转，已在关于页/VIP 续费页使用）；
   * 失败回退隐式 Want（ohos.want.action.viewData + browsable → 系统浏览器）。
   */
  static async openOfficialDownload(context: common.UIAbilityContext): Promise<void> {
    try {
      await context.openLink(OtaManager.OFFICIAL_DOWNLOAD_URL);
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'openLink official download ok');
      return;
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'openLink failed: %{public}s; fallback startAbility',
        (e as Error).message);
    }
    const want: Want = {
      action: 'ohos.want.action.viewData',
      entities: ['entity.system.browsable'],
      uri: OtaManager.OFFICIAL_DOWNLOAD_URL
    };
    await context.startAbility(want);
  }

  // ── 开发阶段：应用内下载 / 校验 / 交付 ────────────────────────────────────

  /**
   * 开始应用内下载（用户点「立即更新」/ 强制提示里的应用内下载）。
   * 仅当检查状态为 Available/ManualRequired 且下载阶段为 idle/cancelled/error（非 save 错误）时生效；
   * 下载中/暂停/校验/就绪/交付/待确认阶段重复调用忽略。
   */
  static async startDownload(context: common.UIAbilityContext): Promise<void> {
    const cur = OtaManager.state;
    if (cur.phase !== OtaPhase.AVAILABLE && cur.phase !== OtaPhase.MANUAL_REQUIRED) {
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'startDownload ignored: check phase=%{public}s', cur.phase);
      return;
    }
    if (cur.candidate === null) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'startDownload ignored: no candidate');
      return;
    }
    const p: string = OtaManager.dlState.phase;
    if (p !== OtaDownloadPhase.IDLE && p !== OtaDownloadPhase.CANCELLED && p !== OtaDownloadPhase.ERROR) {
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'startDownload ignored: download phase=%{public}s', p);
      return;
    }
    if (p === OtaDownloadPhase.ERROR && OtaManager.dlState.errorCode === OtaErrorCode.SAVE) {
      // 已校验文件仍在：这是保存失败，应走 retryDownload（重试保存），不重新下载。
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'startDownload ignored: save error, use retryDownload');
      return;
    }
    OtaManager.deliveryContext = context;
    OtaManager.deliverySeq++;
    OtaManager.delivering = false;
    OtaDownloader.setListener((s: OtaDownloadState): void => {
      OtaManager.onDownloaderState(s);
    });
    hilog.info(HILOG_DOMAIN, HILOG_TAG, 'startDownload version=%{public}s code=%{public}d',
      cur.candidate.version, cur.candidate.versionCode);
    await OtaDownloader.start(context, cur.candidate);
  }

  /** 暂停下载（仅 downloading 生效）。 */
  static async pauseDownload(): Promise<void> {
    if (OtaManager.dlState.phase !== OtaDownloadPhase.DOWNLOADING) {
      return;
    }
    await OtaDownloader.pause();
  }

  /** 恢复下载（仅 paused 生效）：同任务 resume，失败回退 Range 分片续传。 */
  static async resumeDownload(): Promise<void> {
    if (OtaManager.dlState.phase !== OtaDownloadPhase.PAUSED) {
      return;
    }
    await OtaDownloader.resume();
  }

  /**
   * 取消：停止任务并删除沙箱临时件（.part/.seg/最终 .hap/校验临时目录）→ cancelled；
   * 若已保存到用户目录（delivering/awaiting_user_confirm），只结束本次交付状态并清理沙箱件，回到 idle，
   * 用户目录里的已保存文件保留。
   */
  static async cancelDownload(): Promise<void> {
    const prior: string = OtaManager.dlState.phase;
    if (prior === OtaDownloadPhase.IDLE) {
      return;
    }
    OtaManager.deliverySeq++;
    OtaManager.delivering = false;
    OtaDownloader.setListener((s: OtaDownloadState): void => {
      OtaManager.onDownloaderState(s);
    });
    await OtaDownloader.cancel();
    if (prior === OtaDownloadPhase.AWAITING_USER_CONFIRM || prior === OtaDownloadPhase.DELIVERING) {
      // 已保存的用户目录文件不删；本次交付状态收尾为 idle。
      OtaManager.applyDownloadState(new OtaDownloadState());
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'delivery state cleared after cancel (saved file kept)');
    }
    hilog.info(HILOG_DOMAIN, HILOG_TAG, 'cancelDownload done (prior=%{public}s)', prior);
  }

  /**
   * 失败重试：
   *   - errorCode === 'save'：重试 OtaDelivery.saveHap（已校验文件仍在），不再下载；
   *   - 其他 error：OtaDownloader.retry() 从已提交 .part 续传（校验失败已删文件则从 0 重下）。
   */
  static async retryDownload(context: common.UIAbilityContext): Promise<void> {
    if (OtaManager.dlState.phase !== OtaDownloadPhase.ERROR) {
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'retryDownload ignored: phase=%{public}s',
        OtaManager.dlState.phase);
      return;
    }
    OtaManager.deliveryContext = context;
    if (OtaManager.dlState.errorCode === OtaErrorCode.SAVE) {
      if (OtaManager.dlState.filePath === '') {
        hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'retryDownload(save): verified file missing');
        return;
      }
      await OtaManager.deliverVerifiedPackage(OtaManager.dlState);
      return;
    }
    OtaDownloader.setListener((s: OtaDownloadState): void => {
      OtaManager.onDownloaderState(s);
    });
    hilog.info(HILOG_DOMAIN, HILOG_TAG, 'retryDownload code=%{public}s',
      OtaManager.dlState.errorCode);
    await OtaDownloader.retry();
  }

  /**
   * 保存安装包到用户目录（ready 后由「保存安装包」按钮调用）：
   * delivering → OtaDelivery.saveHap(context, filePath, Jmail-<version>-harmony-signed.hap)
   *   → 成功 awaiting_user_confirm（savedUri）并自动 best-effort openHap；
   *   → 失败 error + errorCode='save' + errorDetail（可 retryDownload 重试保存）。
   */
  static async savePackage(context: common.UIAbilityContext): Promise<void> {
    if (OtaManager.dlState.phase !== OtaDownloadPhase.READY) {
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'savePackage ignored: phase=%{public}s',
        OtaManager.dlState.phase);
      return;
    }
    OtaManager.deliveryContext = context;
    await OtaManager.deliverVerifiedPackage(OtaManager.dlState);
  }

  /**
   * 用户点「去安装 / 打开安装包」：对已保存 URI 尝试 OtaDelivery.openHap（best-effort）。
   * 普通应用无法代码安装——返回 false 只表示系统未接受该意图，UI 显示文件管理手动引导，不伪称安装成功。
   */
  static async openSavedPackage(context: common.UIAbilityContext): Promise<void> {
    const cur = OtaManager.dlState;
    if (cur.savedUri === '' || cur.phase !== OtaDownloadPhase.AWAITING_USER_CONFIRM) {
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'openSavedPackage ignored: phase=%{public}s uri=%{public}s',
        cur.phase, cur.savedUri !== '' ? 'set' : 'empty');
      return;
    }
    const seq: number = OtaManager.deliverySeq;
    let opened = false;
    try {
      opened = await OtaDelivery.openHap(context, cur.savedUri);
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'openHap threw: %{public}s', (e as Error).message);
    }
    if (seq !== OtaManager.deliverySeq || OtaManager.dlState.phase !== OtaDownloadPhase.AWAITING_USER_CONFIRM) {
      return;
    }
    const next = OtaManager.copyDownload(OtaManager.dlState);
    next.openAttempted = true;
    next.openLaunched = opened === true;
    OtaManager.applyDownloadState(next);
    hilog.info(HILOG_DOMAIN, HILOG_TAG, 'openSavedPackage launched=%{public}s', String(next.openLaunched));
  }

  /**
   * 阶段 B 预留（**不启用**）：应用上架华为应用市场、AGC release 签名/profile 就绪后接入
   * AppGallery Kit `updateManager`：
   *   import { updateManager } from '@kit.AppGalleryKit';
   *   const info = await updateManager.checkAppUpdate(context);
   *   if (info.updateAvailable) { await updateManager.showUpdateDialog(context, info); }
   * 阶段 A 固定返回 false；上架前不得 import / 声明相关权限或元数据（避免未上架调用失败）。
   */
  static reservedAppGalleryUpdateStageB(): boolean {
    return false;
  }

  // ── 内部 ──────────────────────────────────────────────────────────────

  private static refreshInstalled(): void {
    try {
      const info = bundleManager.getBundleInfoForSelfSync(bundleManager.BundleFlag.GET_BUNDLE_INFO_DEFAULT);
      OtaManager.installedName = info.versionName;
      OtaManager.installedCode = info.versionCode;
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'read bundle info failed: %{public}s', (e as Error).message);
    }
  }

  private static publish(state: OtaCheckState): void {
    state.download = OtaManager.copyDownload(OtaManager.dlState);
    OtaManager.state = state;
    const payload: Record<string, Object> = { 'phase': state.phase };
    try {
      emitter.emit(OtaManager.EVENT_CHANGED, { data: payload });
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'emit state failed: %{public}s', JSON.stringify(e));
    }
  }

  // ── 开发阶段 内部：下载状态镜像 / 交付 ────────────────────────────────────

  private static copyDownload(src: OtaDownloadState): OtaDownloadState {
    const d = new OtaDownloadState();
    d.phase = src.phase;
    d.version = src.version;
    d.versionCode = src.versionCode;
    d.sha256 = src.sha256;
    d.total = src.total;
    d.received = src.received;
    d.percent = src.percent;
    d.bytesPerSecond = src.bytesPerSecond;
    d.filePath = src.filePath;
    d.savedUri = src.savedUri;
    d.suggestedName = src.suggestedName;
    d.openAttempted = src.openAttempted;
    d.openLaunched = src.openLaunched;
    d.deliveryMessage = src.deliveryMessage;
    d.errorCode = src.errorCode;
    d.errorDetail = src.errorDetail;
    d.retryCount = src.retryCount;
    return d;
  }

  /** 下载器状态回调：只更新并发布（ready 停住等用户点保存；交付由 savePackage/retryDownload 触发）。 */
  private static onDownloaderState(s: OtaDownloadState): void {
    OtaManager.applyDownloadState(s);
  }

  private static applyDownloadState(s: OtaDownloadState): void {
    OtaManager.dlState = OtaManager.copyDownload(s);
    OtaManager.state.download = OtaManager.copyDownload(s);
    const payload: Record<string, Object> = { 'phase': s.phase };
    try {
      emitter.emit(OtaManager.EVENT_DOWNLOAD, { data: payload });
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'emit download failed: %{public}s', JSON.stringify(e));
    }
    try {
      // 复用既有事件：Index 订阅它重读 currentState()（含 .download），B 的 UI 两事件任选其一。
      emitter.emit(OtaManager.EVENT_CHANGED, { data: payload });
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'emit changed(download) failed: %{public}s', JSON.stringify(e));
    }
  }

  /**
   * 交付：ready → delivering → OtaDelivery.saveHap → awaiting_user_confirm（+ best-effort openHap）或 error(save)。
   * deliverySeq 防迟到回调：取消/重新开始后旧 saveHap/openHap 结果不覆盖新状态。
   */
  private static async deliverVerifiedPackage(s: OtaDownloadState): Promise<void> {
    if (OtaManager.delivering) {
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'deliver ignored: already delivering');
      return;
    }
    const ctx = OtaManager.deliveryContext;
    if (ctx === null) {
      OtaManager.failDelivery(s, 'no delivery context');
      return;
    }
    if (s.filePath === '') {
      OtaManager.failDelivery(s, 'verified file path missing');
      return;
    }
    OtaManager.delivering = true;
    const seq: number = ++OtaManager.deliverySeq;
    const suggested: string = 'Jmail-' + s.version + '-harmony-signed.hap';
    const delivering = OtaManager.copyDownload(s);
    delivering.phase = OtaDownloadPhase.DELIVERING;
    delivering.suggestedName = suggested;
    delivering.errorCode = '';
    delivering.errorDetail = '';
    delivering.deliveryMessage = '';
    OtaManager.applyDownloadState(delivering);
    hilog.info(HILOG_DOMAIN, HILOG_TAG, 'save start version=%{public}s file=%{public}s',
      s.version, s.filePath);
    try {
      const res = await OtaDelivery.saveHap(ctx, s.filePath, suggested);
      if (seq !== OtaManager.deliverySeq) {
        hilog.info(HILOG_DOMAIN, HILOG_TAG, 'save result superseded by newer action');
        return;
      }
      if (!res.ok) {
        const msg: string = typeof res.message === 'string' && res.message !== '' ? res.message : 'save failed';
        OtaManager.failDelivery(delivering, msg);
        return;
      }
      const awaiting = OtaManager.copyDownload(delivering);
      awaiting.phase = OtaDownloadPhase.AWAITING_USER_CONFIRM;
      awaiting.savedUri = typeof res.uri === 'string' ? res.uri : '';
      awaiting.deliveryMessage = 'saved';
      awaiting.errorCode = '';
      awaiting.errorDetail = '';
      OtaManager.applyDownloadState(awaiting);
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'save ok uri=%{public}s',
        awaiting.savedUri !== '' ? 'set' : 'empty');
      // best-effort 打开：失败不改变 awaiting_user_confirm / 不影响保存结果，UI 显示文件管理引导。
      if (awaiting.savedUri !== '') {
        let opened = false;
        try {
          opened = await OtaDelivery.openHap(ctx, awaiting.savedUri);
        } catch (e) {
          hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'openHap threw: %{public}s', (e as Error).message);
        }
        if (seq === OtaManager.deliverySeq) {
          const after = OtaManager.copyDownload(awaiting);
          after.openAttempted = true;
          after.openLaunched = opened === true;
          OtaManager.applyDownloadState(after);
          hilog.info(HILOG_DOMAIN, HILOG_TAG, 'openHap best-effort launched=%{public}s',
            String(after.openLaunched));
        }
      }
    } catch (e) {
      if (seq === OtaManager.deliverySeq) {
        OtaManager.failDelivery(delivering, (e as Error).message);
      }
    } finally {
      if (seq === OtaManager.deliverySeq) {
        OtaManager.delivering = false;
      }
    }
  }

  /** 保存失败：error + errorCode=save（保留 filePath，可 retryDownload 重试保存；不伪称已保存）。 */
  private static failDelivery(s: OtaDownloadState, detail: string): void {
    const err = OtaManager.copyDownload(s);
    err.phase = OtaDownloadPhase.ERROR;
    err.errorCode = OtaErrorCode.SAVE;
    err.errorDetail = detail;
    err.bytesPerSecond = 0;
    OtaManager.applyDownloadState(err);
    hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'save failed detail=%{public}s', detail);
  }

  /** 失败收敛：phase=ERROR（绝不 UpToDate）+ 退避（1h→6h→24h）。 */
  private static failAndPublish(context: common.UIAbilityContext, err: OtaError): OtaCheckState {
    let code: string = OtaErrorCode.INTERNAL;
    let detail = '';
    const errCode: string | undefined = err.code;
    const errMsg: string = err.message !== undefined ? err.message : '';
    if (typeof errCode === 'string' && errCode !== '') {
      code = errCode;
      detail = errMsg;
    } else {
      detail = errMsg;
    }
    const now = Date.now();
    const fails = OtaPrefs.failCountSync(context) + 1;
    OtaPrefs.setFailCount(context, fails);
    const nextAllowed = now + failBackoffMs(fails);
    OtaPrefs.setNextAllowedAt(context, nextAllowed);
    const state = new OtaCheckState();
    state.phase = OtaPhase.ERROR;
    state.errorCode = code;
    state.errorDetail = detail;
    state.currentVersionName = OtaManager.installedName;
    state.currentVersionCode = OtaManager.installedCode;
    state.checkedAt = now;
    OtaManager.publish(state);
    hilog.warn(HILOG_DOMAIN, HILOG_TAG,
      'check failed code=%{public}s fails=%{public}d nextAllowed=%{public}d detail=%{public}s',
      code, fails, nextAllowed, detail);
    return state;
  }

  private static async fetchBytes(url: string, accept: string): Promise<Uint8Array> {
    const client = http.createHttp();
    try {
      const resp = await client.request(url, {
        method: http.RequestMethod.GET,
        connectTimeout: 8000,
        readTimeout: 8000,
        usingCache: false,
        expectDataType: http.HttpDataType.ARRAY_BUFFER,
        header: {
          'Accept': accept,
          'Cache-Control': 'no-cache',
          'Pragma': 'no-cache'
        }
      });
      if (resp.responseCode !== 200) {
        throw new OtaError(OtaErrorCode.HTTP, 'HTTP ' + resp.responseCode);
      }
      const raw = resp.result;
      if (raw instanceof ArrayBuffer) {
        return new Uint8Array(raw);
      }
      if (typeof raw === 'string') {
        return new util.TextEncoder().encodeInto(raw);
      }
      throw new OtaError(OtaErrorCode.MANIFEST, 'unexpected response type');
    } catch (e) {
      if (e instanceof OtaError) {
        throw e;
      }
      throw new OtaError(OtaErrorCode.NETWORK, (e as Error).message);
    } finally {
      client.destroy();
    }
  }

  /** 安装 ID 哈希取桶：SHA-256(installId) 前 4 字节大端 mod 100 → [0,99]（与 Android 开发阶段 同口径）。 */
  private static async rolloutBucket(installId: string): Promise<number> {
    const md = cryptoFramework.createMd('SHA256');
    const input: cryptoFramework.DataBlob = { data: new util.TextEncoder().encodeInto(installId) };
    await md.update(input);
    const out: cryptoFramework.DataBlob = await md.digest();
    const d = out.data;
    if (d.length < 4) {
      throw new OtaError(OtaErrorCode.INTERNAL, 'digest too short');
    }
    const v = (d[0] & 0xff) * 16777216 + (d[1] & 0xff) * 65536 + (d[2] & 0xff) * 256 + (d[3] & 0xff);
    return v % 100;
  }
}
