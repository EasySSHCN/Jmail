/**
 * Jmail Harmony 移动端 OTA 数据模型（0.8.20 开发阶段 · 协调方 裁定② 阶段 A 精简）。
 *
 * 阶段 A 范围：应用内检查**已签名**的移动清单 → raw Ed25519 验签 → 版本/平台/渠道/灰度比较
 * → 提示新版本 → `openLink` 官网下载页（https://jmail.cn/download.html）。
 * 不做应用内 HAP 下载 / 导出 / 调起系统安装器；`updateManager` 仅预留（见 OtaManager 注释）。
 *
 * 规范：Jmail/docs/ota-mobile-manifest.md（schema=jmail.ota.mobile/1、purpose=ota-mobile-manifest、
 * .sig=64B raw Ed25519 over manifest.json 精确响应字节、公钥 32B raw dff324bb…c48a87 由 core 内置）。
 */

/** 检查状态（与 UI 一一对应；失败/灰度未命中不得显示成「已是最新」）。 */
export class OtaPhase {
  /** 尚未检查。 */
  static readonly IDLE: string = 'idle';
  /** 检查中（并发保护：进行中再次触发直接返回当前状态）。 */
  static readonly CHECKING: string = 'checking';
  /** 有可用新版本（非强制，可忽略/稍后）。 */
  static readonly AVAILABLE: string = 'available';
  /** 新版本存在但 rolloutPercent 未命中（分批推送）；显示「暂无可用更新」而非「已是最新」。 */
  static readonly DEFERRED: string = 'deferred';
  /** minVersion 不满足（强制）：不可关闭提示 + 官网下载。 */
  static readonly MANUAL_REQUIRED: string = 'manual_required';
  /** 无更高版本（或当前版本被用户忽略）。 */
  static readonly UP_TO_DATE: string = 'up_to_date';
  /** 拉取/验签/解析/校验任一步失败（fail-closed），带错误码与原因。 */
  static readonly ERROR: string = 'error';
}

/** 自动检查频率（设置四档；默认 DAILY）。 */
export class OtaAutoCheckModes {
  static readonly LAUNCH: string = 'launch';
  static readonly DAILY: string = 'daily';
  static readonly WEEKLY: string = 'weekly';
  static readonly OFF: string = 'off';
}

/** 失败码（UI 按码映射四语文案，不把技术细节当唯一提示）。 */
export class OtaErrorCode {
  static readonly NETWORK: string = 'network';
  static readonly HTTP: string = 'http';
  static readonly SIGNATURE: string = 'signature';
  static readonly SIGNATURE_UNAVAILABLE: string = 'signature_unavailable';
  static readonly MANIFEST: string = 'manifest';
  static readonly DOMAIN: string = 'domain';
  static readonly APP_ID: string = 'app_id';
  static readonly URL: string = 'url';
  static readonly PRIVACY: string = 'privacy';
  static readonly INTERNAL: string = 'internal';

  // ── 开发阶段：应用内下载 / 校验 / 交付 ──────────────────────────────────
  /** request.agent 任务失败、自动重试用尽、或分片大小不符合预期。 */
  static readonly DOWNLOAD: string = 'download';
  /** 存储空间不足（free < size + 32 MiB 余量）或落盘失败。 */
  static readonly STORAGE: string = 'storage';
  /** 落盘大小 != 清单 size。 */
  static readonly SIZE: string = 'size';
  /** 整文件 SHA-256 != 清单 sha256。 */
  static readonly SHA: string = 'sha';
  /** HAP 解包（zlib.decompressFile）失败。 */
  static readonly ZIP: string = 'zip';
  /** module.json 缺失/不可读/JSON 非法/字段缺失。 */
  static readonly META: string = 'meta';
  /** module.json app.bundleName != com.jmail.app。 */
  static readonly PACKAGE: string = 'package';
  /** module.json versionName/versionCode != 清单 variant。 */
  static readonly VERSION: string = 'version';
  /** module.json buildMode != 'release' 或 debug != false。 */
  static readonly BUILD_MODE: string = 'build_mode';
  /** OtaDelivery.saveHap 保存到用户目录失败。 */
  static readonly SAVE: string = 'save';
}

/** 错误类型（code 供 UI 分类；message 为可展示细节）。 */
export class OtaError extends Error {
  code: string = OtaErrorCode.INTERNAL;

  constructor(code: string, detail: string) {
    super(detail !== '' ? detail : code);
    this.code = code;
  }
}

/** 清单 variant（Harmony 平台；字段与 docs/ota-mobile-manifest.md §3.3 一一对应）。 */
export class OtaVariant {
  version: string = '';
  versionCode: number = 0;
  url: string = '';
  sha256: string = '';
  size: number = 0;
  api: number = 0;
  channel: string = '';
  /** 允许直接升级的最低当前版本；清单缺省时取 variant.version。 */
  minVersion: string = '';
  notes: string = '';
  publishedAt: string = '';
  rolloutPercent: number = 100;
  /** 清单可选字段（m1 脚本不产出）；为 true 时不可忽略。minVersion 不满足另走 MANUAL_REQUIRED。 */
  forced: boolean = false;
}

/**
 * 应用内下载/校验/交付阶段（0.8.20 开发阶段）。
 *
 *   idle → downloading → paused ↔ downloading → verifying → ready
 *   ready → delivering → awaiting_user_confirm
 *   downloading/verifying/delivering → error
 *   downloading/paused/verifying/ready/error → cancelled（取消：删临时件）
 *
 * ready/error 由 OtaDownloader 发布；delivering/awaiting_user_confirm 由 OtaManager
 * 在 ready 后调用 OtaDelivery.saveHap/openHap 时推进；cancelled 后再次开始回到 downloading。
 */
export class OtaDownloadPhase {
  static readonly IDLE: string = 'idle';
  static readonly DOWNLOADING: string = 'downloading';
  static readonly PAUSED: string = 'paused';
  static readonly VERIFYING: string = 'verifying';
  /** 已下载且 size/sha256/HAP module.json 全部校验通过（沙箱内 .hap 就绪）。 */
  static readonly READY: string = 'ready';
  /** 正在调用 OtaDelivery.saveHap 保存到用户目录。 */
  static readonly DELIVERING: string = 'delivering';
  /** 已保存到用户目录；已 best-effort 调 openHap，等待用户在系统界面确认。 */
  static readonly AWAITING_USER_CONFIRM: string = 'awaiting_user_confirm';
  static readonly ERROR: string = 'error';
  static readonly CANCELLED: string = 'cancelled';
}

/** 下载/校验/交付状态快照（OtaManager 持有并发布；UI 只读）。 */
export class OtaDownloadState {
  phase: string = OtaDownloadPhase.IDLE;
  /** 本次下载对应的已验签 variant 身份。 */
  version: string = '';
  versionCode: number = 0;
  sha256: string = '';
  /** 总大小以已验签清单 candidate.size 为准。 */
  total: number = 0;
  received: number = 0;
  /** 0–100 整数。 */
  percent: number = 0;
  /** 可选速度（B/s，粗略滑动窗口）。 */
  bytesPerSecond: number = 0;
  /** 校验通过后的沙箱文件路径（filesDir/ota/<sha>.hap）；仅 ready 起非空。 */
  filePath: string = '';
  /** OtaDelivery.saveHap 返回的用户目录 URI。 */
  savedUri: string = '';
  /** 保存到用户目录时建议的文件名（Jmail-<version>-harmony-signed.hap）。 */
  suggestedName: string = '';
  /** 是否已尝试 openHap（best-effort）。 */
  openAttempted: boolean = false;
  /** openHap 是否报告拉起成功（false 只表示未拉起/被系统拒绝，不等于保存失败）。 */
  openLaunched: boolean = false;
  /** 保存/打开的技术性结果细节（UI 按 phase/errorCode 映射四语文案，不直接展示原文）。 */
  deliveryMessage: string = '';
  errorCode: string = '';
  errorDetail: string = '';
  /** 下载任务已进行的自动重试次数。 */
  retryCount: number = 0;
}

/** 一次检查的完整结果/状态快照（OtaManager 持有，UI 通过事件读取）。 */
export class OtaCheckState {
  phase: string = OtaPhase.IDLE;
  /** 选中/命中的 variant（AVAILABLE / MANUAL_REQUIRED / DEFERRED 时非空）。 */
  candidate: OtaVariant | null = null;
  errorCode: string = '';
  errorDetail: string = '';
  currentVersionName: string = '';
  currentVersionCode: number = 0;
  checkedAt: number = 0;
  /** 开发阶段：当前下载/校验/交付状态（始终非空；空闲时 phase=idle）。 */
  download: OtaDownloadState = new OtaDownloadState();
}
