/**
 * Jmail Harmony OTA 应用内下载 + 校验核心（0.8.20 开发阶段）。
 *
 * 方案权威：docs/0.8.20-harmony-ota-download-plan.md（§2.2 / §3）。
 *
 * 下载（@ohos.request request.agent，API 10+）：
 *   1. 任务配置：url（已由 OtaLogic.isAllowedHapUrl 校验的清单 URL）、headers（Cache-Control: no-cache）、
 *      saveas = filesDir/ota/<sha256>.hap.seg.<seq>.<ts>（独立分片文件）、overwrite=true、retry=true、
 *      gauge=true、begins=offset、ends=size-1（HTTP Range）。
 *   2. 应用层断点续传：
 *      - `.part` 只保存**已完成**的分片（上一任务 completed 后经应用侧追加）；
 *      - 当前任务写独立 `.seg`；completed 时校验分片字节数 = size - offset 后追加到 `.part`（offset=0 直接改名）；
 *      - 失败/被杀/取消时 `.seg` 不追加（丢弃），重试以 `.part` 当前大小为新 begins 建新任务；
 *      - 最终以整文件 size + SHA-256 校验为准（续传出错/服务端忽略 Range 都会被 size/sha 抓住）。
 *   3. 暂停/恢复：优先同一任务 task.pause()/task.resume()；resume 失败回退「丢弃 .seg + 新任务 Range 续传」。
 *   4. 失败自动重试：最多 OTA_DOWNLOAD_MAX_AUTO_RETRIES(3) 次，退避 1s→2s→4s；用尽后状态 error（可手动重试）。
 *   5. 取消：stop + request.agent.remove，删除 .part/.seg/最终 .hap/校验临时目录。
 *
 * 校验（fail-closed；任一失败删除 .part/.seg/.hap/校验临时目录 → error，不进入 ready）：
 *   size == candidate.size → SHA-256（@ohos.file.hash hash.hash → 小写；不可用则 cryptoFramework 分块回退）
 *   == candidate.sha256 → 复制为 zip → zlib.decompressFile 解包 → 读 module.json →
 *   app.bundleName=com.jmail.app（package）、versionName/versionCode=清单（version）、
 *   buildMode=release 且 debug=false（build_mode）、结构/JSON（meta）、解包失败（zip）。
 *
 * 本类只负责 transport（idle/downloading/paused/verifying/ready/error/cancelled）；
 * 「delivering / awaiting_user_confirm」由 OtaManager 在 ready 后调用 OtaDelivery 时推进。
 */

import { common } from '@kit.AbilityKit';
import { request, zlib } from '@kit.BasicServicesKit';
import { fileIo as fs, hash, statfs } from '@kit.CoreFileKit';
import { cryptoFramework } from '@kit.CryptoArchitectureKit';
import { hilog } from '@kit.PerformanceAnalysisKit';
import { OtaDownloadPhase, OtaDownloadState, OtaError, OtaErrorCode, OtaVariant } from './OtaModels';
import {
  downloadPercent, downloadRetryDelayMs, isAllowedHapUrl, isSha256LowerHex, OTA_DOWNLOAD_MAX_AUTO_RETRIES,
  OTA_HARMONY_APP_ID, receivedBytesOf, resumeOffsetOf, validateHapModuleMeta
} from './OtaLogic';

const HILOG_DOMAIN: number = 0x0000;
const HILOG_TAG: string = 'OtaDownload';
/** 下载目录（应用私有沙箱）：filesDir/ota。 */
const OTA_SUBDIR: string = 'ota';
/** 校验解包临时根目录：cacheDir/ota-verify/<sha>。 */
const VERIFY_SUBDIR: string = 'ota-verify';
/** 存储余量：free 必须 ≥ size + 32 MiB（下载 + zip 副本 + 解包峰值）。 */
const STORAGE_MARGIN_BYTES: number = 32 * 1024 * 1024;
/** 追加分片时的读写块大小。 */
const APPEND_CHUNK_BYTES: number = 256 * 1024;
/** cryptoFramework 回退哈希的分块大小。 */
const HASH_CHUNK_BYTES: number = 512 * 1024;
/** 进度发布节流（ms）。 */
const PROGRESS_PUBLISH_INTERVAL_MS: number = 250;
/** 速度统计窗口（ms）。 */
const SPEED_WINDOW_MS: number = 500;

/** 状态监听器（OtaManager 注册；每次状态变化/进度节流时收到一份拷贝）。 */
export type OtaDownloadStateListener = (state: OtaDownloadState) => void;

export class OtaDownloader {
  static readonly PART_SUFFIX: string = '.hap.part';
  static readonly SEG_SUFFIX: string = '.hap.seg';
  static readonly MAX_AUTO_RETRIES: number = OTA_DOWNLOAD_MAX_AUTO_RETRIES;

  private static listener: OtaDownloadStateListener | null = null;
  private static context: common.UIAbilityContext | null = null;
  private static candidate: OtaVariant | null = null;

  private static phase: string = OtaDownloadPhase.IDLE;
  private static task: request.agent.Task | null = null;
  private static taskId: string = '';
  /** 取消/重试/重新开始时递增；旧任务回调（progress/completed/failed/pause/resume）按 gen 过滤。 */
  private static generation: number = 0;
  private static seq: number = 0;

  private static otaDir: string = '';
  private static segPath: string = '';
  private static segOffset: number = 0;
  private static partPath: string = '';
  private static finalPath: string = '';

  private static total: number = 0;
  private static received: number = 0;
  private static bytesPerSecond: number = 0;
  private static retryCount: number = 0;
  private static retryTimer: number = -1;
  private static errorCode: string = '';
  private static errorDetail: string = '';

  private static lastPublishAt: number = 0;
  private static speedAt: number = 0;
  private static speedBytes: number = 0;

  private constructor() {
  }

  // ── 对外：监听 / 快照 ───────────────────────────────────────────────

  /** 注册状态监听器（OtaManager 在首次 startDownload 时注册；传 null 解除）。 */
  static setListener(listener: OtaDownloadStateListener | null): void {
    OtaDownloader.listener = listener;
  }

  /** 当前状态拷贝（UI 只读）。 */
  static current(): OtaDownloadState {
    return OtaDownloader.snapshot();
  }

  /** 是否处于活动阶段（下载/暂停/校验）。 */
  static isActive(): boolean {
    return OtaDownloader.phase === OtaDownloadPhase.DOWNLOADING ||
      OtaDownloader.phase === OtaDownloadPhase.PAUSED ||
      OtaDownloader.phase === OtaDownloadPhase.VERIFYING;
  }

  // ── 对外：开始 / 暂停 / 恢复 / 取消 / 重试 ──────────────────────────

  /**
   * 开始下载（仅允许在 idle/cancelled/error 后调用；活动阶段忽略）。
   * 若 filesDir/ota/<sha>.hap.part 已有提交数据（0 < size < candidate.size）→ Range 续传；
   * == candidate.size → 直接进入校验；否则从 0 开始。
   * 永不抛异常：失败收敛为 phase=error + errorCode/errorDetail。
   */
  static async start(context: common.UIAbilityContext, candidate: OtaVariant): Promise<void> {
    if (OtaDownloader.isActive()) {
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'start ignored: already %{public}s', OtaDownloader.phase);
      return;
    }
    OtaDownloader.generation++;
    OtaDownloader.clearRetryTimer();
    await OtaDownloader.discardTask();

    OtaDownloader.context = context;
    OtaDownloader.candidate = candidate;
    OtaDownloader.task = null;
    OtaDownloader.taskId = '';
    OtaDownloader.phase = OtaDownloadPhase.IDLE;
    OtaDownloader.total = candidate.size;
    OtaDownloader.received = 0;
    OtaDownloader.bytesPerSecond = 0;
    OtaDownloader.retryCount = 0;
    OtaDownloader.errorCode = '';
    OtaDownloader.errorDetail = '';
    OtaDownloader.segPath = '';
    OtaDownloader.segOffset = 0;
    OtaDownloader.otaDir = context.filesDir + '/' + OTA_SUBDIR;
    OtaDownloader.partPath = OtaDownloader.otaDir + '/' + candidate.sha256 + OtaDownloader.PART_SUFFIX;
    OtaDownloader.finalPath = OtaDownloader.otaDir + '/' + candidate.sha256 + '.hap';
    OtaDownloader.lastPublishAt = 0;
    OtaDownloader.speedAt = 0;
    OtaDownloader.speedBytes = 0;

    const gen = OtaDownloader.generation;
    try {
      // 候选必须来自已验签清单（parseManifest 已校验）；这里再做一次防御性复查。
      if (!isAllowedHapUrl(candidate.url) || !isSha256LowerHex(candidate.sha256) ||
        candidate.size <= 0 || candidate.versionCode <= 0 || candidate.version === '') {
        throw new OtaError(OtaErrorCode.MANIFEST, 'candidate invalid for download');
      }
      OtaDownloader.ensureDir(OtaDownloader.otaDir);
      OtaDownloader.cleanupOtherVersions(candidate.sha256);
      OtaDownloader.removeSegFiles(candidate.sha256);
      // 重新开始：旧的已校验件作废（最终件只在 ready 后存在）。
      OtaDownloader.removeFile(OtaDownloader.finalPath);

      // 空间检查：free ≥ size + 32 MiB（statvfs 不可用时只告警，不阻断）。
      try {
        const free: number = statfs.getFreeSizeSync(context.filesDir);
        if (free > 0 && free < candidate.size + STORAGE_MARGIN_BYTES) {
          throw new OtaError(OtaErrorCode.STORAGE,
            'free=' + free + ' need=' + (candidate.size + STORAGE_MARGIN_BYTES));
        }
      } catch (e) {
        if (e instanceof OtaError) {
          throw e;
        }
        hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'getFreeSizeSync unavailable: %{public}s', (e as Error).message);
      }

      const partSize: number = OtaDownloader.fileSize(OtaDownloader.partPath);
      const offset: number = resumeOffsetOf(partSize, candidate.size);
      if (partSize > 0 && offset !== partSize) {
        // 越界（> size）不可信：丢弃，从头再下。
        hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'part size %{public}d invalid, restart from 0', partSize);
        OtaDownloader.removeFile(OtaDownloader.partPath);
      }
      OtaDownloader.received = offset > 0 ? offset : 0;
      hilog.info(HILOG_DOMAIN, HILOG_TAG,
        'dl start version=%{public}s code=%{public}d size=%{public}d offset=%{public}d',
        candidate.version, candidate.versionCode, candidate.size, offset);
      if (offset >= candidate.size) {
        // .part 已完整（例如上次已完成下载但校验前进程被杀）：直接校验。
        OtaDownloader.phase = OtaDownloadPhase.VERIFYING;
        OtaDownloader.received = candidate.size;
        OtaDownloader.publish();
        await OtaDownloader.verifyFile(gen);
        return;
      }
      OtaDownloader.phase = OtaDownloadPhase.DOWNLOADING;
      OtaDownloader.publish();
      await OtaDownloader.startSegment(offset);
    } catch (e) {
      if (gen !== OtaDownloader.generation) {
        return;
      }
      const code = e instanceof OtaError ? (e as OtaError).code : OtaErrorCode.DOWNLOAD;
      OtaDownloader.setError(code, (e as Error).message);
    }
  }

  /** 暂停：task.pause()；处于自动重试等待（无 task）时直接进入 paused。 */
  static async pause(): Promise<void> {
    if (OtaDownloader.phase !== OtaDownloadPhase.DOWNLOADING) {
      return;
    }
    const gen = OtaDownloader.generation;
    const t = OtaDownloader.task;
    if (t === null) {
      OtaDownloader.clearRetryTimer();
      OtaDownloader.phase = OtaDownloadPhase.PAUSED;
      OtaDownloader.syncReceived();
      OtaDownloader.publish();
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'dl paused (retry wait) received=%{public}d', OtaDownloader.received);
      return;
    }
    try {
      await t.pause();
      if (gen === OtaDownloader.generation && OtaDownloader.phase === OtaDownloadPhase.DOWNLOADING) {
        OtaDownloader.clearRetryTimer();
        OtaDownloader.phase = OtaDownloadPhase.PAUSED;
        OtaDownloader.syncReceived();
        OtaDownloader.bytesPerSecond = 0;
        OtaDownloader.publish();
        hilog.info(HILOG_DOMAIN, HILOG_TAG, 'dl paused received=%{public}d/%{public}d',
          OtaDownloader.received, OtaDownloader.total);
      }
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'pause failed: %{public}s', (e as Error).message);
    }
  }

  /**
   * 恢复：优先同一任务 task.resume()；失败/无 task 时回退为
   * 「移除旧任务 → 丢弃未提交 .seg → 以 .part 大小为新 begins 新建 Range 任务」。
   */
  static async resume(): Promise<void> {
    if (OtaDownloader.phase !== OtaDownloadPhase.PAUSED) {
      return;
    }
    const gen = OtaDownloader.generation;
    OtaDownloader.phase = OtaDownloadPhase.DOWNLOADING;
    OtaDownloader.speedAt = 0;
    OtaDownloader.speedBytes = OtaDownloader.received;
    OtaDownloader.publish();
    const t = OtaDownloader.task;
    if (t === null) {
      await OtaDownloader.startSegmentSafe(gen, OtaDownloader.committedOffset());
      return;
    }
    try {
      await t.resume();
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'dl resumed task=%{public}s', OtaDownloader.taskId);
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'resume failed (%{public}s), fallback Range restart',
        (e as Error).message);
      if (gen !== OtaDownloader.generation) {
        return;
      }
      await OtaDownloader.discardTask();
      OtaDownloader.removeSegFiles(OtaDownloader.shaOf());
      OtaDownloader.syncReceived();
      if (gen !== OtaDownloader.generation) {
        return;
      }
      await OtaDownloader.startSegmentSafe(gen, OtaDownloader.committedOffset());
    }
  }

  /** 取消：停止并移除任务，删除 .part/.seg/.hap/校验临时目录 → phase=cancelled。 */
  static async cancel(): Promise<void> {
    OtaDownloader.generation++;
    OtaDownloader.clearRetryTimer();
    OtaDownloader.phase = OtaDownloadPhase.CANCELLED;
    OtaDownloader.errorCode = '';
    OtaDownloader.errorDetail = '';
    OtaDownloader.bytesPerSecond = 0;
    OtaDownloader.received = 0;
    OtaDownloader.speedAt = 0;
    OtaDownloader.speedBytes = 0;
    await OtaDownloader.discardTask();
    OtaDownloader.cleanupAllTemp();
    OtaDownloader.publish();
    hilog.info(HILOG_DOMAIN, HILOG_TAG, 'dl cancelled; temp files removed');
  }

  /** 手动重试（仅 phase=error）：从已提交的 .part 续传；校验失败已删文件则从 0 重下。 */
  static async retry(): Promise<void> {
    if (OtaDownloader.phase !== OtaDownloadPhase.ERROR) {
      return;
    }
    const ctx = OtaDownloader.context;
    const cand = OtaDownloader.candidate;
    if (ctx === null || cand === null) {
      return;
    }
    OtaDownloader.generation++;
    const gen = OtaDownloader.generation;
    OtaDownloader.clearRetryTimer();
    await OtaDownloader.discardTask();
    OtaDownloader.retryCount = 0;
    OtaDownloader.errorCode = '';
    OtaDownloader.errorDetail = '';
    OtaDownloader.bytesPerSecond = 0;
    OtaDownloader.removeSegFiles(cand.sha256);
    const offset = OtaDownloader.committedOffset();
    OtaDownloader.received = offset;
    hilog.info(HILOG_DOMAIN, HILOG_TAG, 'dl retry offset=%{public}d', offset);
    if (offset >= cand.size) {
      OtaDownloader.phase = OtaDownloadPhase.VERIFYING;
      OtaDownloader.publish();
      await OtaDownloader.verifyFile(gen);
      return;
    }
    OtaDownloader.phase = OtaDownloadPhase.DOWNLOADING;
    OtaDownloader.publish();
    await OtaDownloader.startSegmentSafe(gen, offset);
  }

  // ── 任务创建与事件 ──────────────────────────────────────────────────

  private static async startSegmentSafe(gen: number, offset: number): Promise<void> {
    try {
      await OtaDownloader.startSegment(offset);
    } catch (e) {
      if (gen !== OtaDownloader.generation) {
        return;
      }
      OtaDownloader.onSegmentFailure(gen, 'start task failed: ' + (e as Error).message);
    }
  }

  /** 新建一个 Range 分片任务：begins=offset、ends=size-1、saveas=<sha>.hap.seg.<seq>.<ts>。 */
  private static async startSegment(offset: number): Promise<void> {
    const ctx = OtaDownloader.context;
    const cand = OtaDownloader.candidate;
    if (ctx === null || cand === null) {
      throw new OtaError(OtaErrorCode.INTERNAL, 'downloader not initialized');
    }
    const gen = OtaDownloader.generation;
    OtaDownloader.removeSegFiles(cand.sha256);
    const seg: string = OtaDownloader.otaDir + '/' + cand.sha256 + OtaDownloader.SEG_SUFFIX + '.' +
      (++OtaDownloader.seq) + '.' + Date.now();
    OtaDownloader.segPath = seg;
    OtaDownloader.segOffset = offset;
    OtaDownloader.speedAt = 0;
    OtaDownloader.speedBytes = OtaDownloader.received;
    OtaDownloader.lastPublishAt = 0;

    const headers: Record<string, string> = {
      'Cache-Control': 'no-cache',
      'Accept': 'application/octet-stream'
    };
    const cfg: request.agent.Config = {
      action: request.agent.Action.DOWNLOAD,
      url: cand.url,
      mode: request.agent.Mode.BACKGROUND,
      headers: headers,
      saveas: seg,
      overwrite: true,
      retry: true,
      gauge: true,
      network: request.agent.Network.ANY,
      index: 0,
      begins: offset,
      ends: cand.size - 1
    };
    hilog.info(HILOG_DOMAIN, HILOG_TAG, 'create task begins=%{public}d ends=%{public}d',
      offset, cand.size - 1);
    const t: request.agent.Task = await request.agent.create(ctx, cfg);
    // create 期间状态可能已变化（取消/暂停/错误）：移除刚创建的任务，不启动。
    if (gen !== OtaDownloader.generation || OtaDownloader.phase !== OtaDownloadPhase.DOWNLOADING) {
      try {
        await request.agent.remove(t.tid);
      } catch (e) {
        hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'remove stale task failed: %{public}s', (e as Error).message);
      }
      return;
    }
    OtaDownloader.task = t;
    OtaDownloader.taskId = t.tid;
    OtaDownloader.registerTaskEvents(t, gen);
    try {
      await t.start();
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'task started id=%{public}s offset=%{public}d', t.tid, offset);
    } catch (e) {
      if (gen === OtaDownloader.generation) {
        OtaDownloader.onSegmentFailure(gen, 'task start failed: ' + (e as Error).message);
      }
    }
  }

  private static registerTaskEvents(t: request.agent.Task, gen: number): void {
    t.on('progress', (p: request.agent.Progress): void => {
      OtaDownloader.onProgress(gen, p);
    });
    t.on('completed', (p: request.agent.Progress): void => {
      OtaDownloader.onCompleted(gen, p);
    });
    t.on('failed', (p: request.agent.Progress): void => {
      OtaDownloader.onFailed(gen, p);
    });
    t.on('pause', (p: request.agent.Progress): void => {
      if (gen !== OtaDownloader.generation) {
        return;
      }
      if (OtaDownloader.phase === OtaDownloadPhase.DOWNLOADING) {
        OtaDownloader.clearRetryTimer();
        OtaDownloader.phase = OtaDownloadPhase.PAUSED;
        OtaDownloader.syncReceived();
        OtaDownloader.bytesPerSecond = 0;
        OtaDownloader.publish();
        hilog.info(HILOG_DOMAIN, HILOG_TAG, 'task pause event received=%{public}d', OtaDownloader.received);
      }
    });
    t.on('resume', (p: request.agent.Progress): void => {
      if (gen !== OtaDownloader.generation) {
        return;
      }
      if (OtaDownloader.phase === OtaDownloadPhase.PAUSED) {
        OtaDownloader.phase = OtaDownloadPhase.DOWNLOADING;
        OtaDownloader.publish();
        hilog.info(HILOG_DOMAIN, HILOG_TAG, 'task resume event');
      }
    });
  }

  private static onProgress(gen: number, p: request.agent.Progress): void {
    if (gen !== OtaDownloader.generation || OtaDownloader.phase !== OtaDownloadPhase.DOWNLOADING) {
      return;
    }
    // 以分片落盘字节为准（相对 offset），避免对不同实现中 processed 是「段内」还是「全文件」的歧义。
    let segBytes: number = OtaDownloader.fileSize(OtaDownloader.segPath);
    if (segBytes < 0) {
      segBytes = p.processed > 0 ? p.processed : 0;
    }
    const next: number = receivedBytesOf(OtaDownloader.segOffset, segBytes, OtaDownloader.total);
    const now: number = Date.now();
    if (OtaDownloader.speedAt === 0) {
      OtaDownloader.speedAt = now;
      OtaDownloader.speedBytes = next;
    } else if (now - OtaDownloader.speedAt >= SPEED_WINDOW_MS) {
      const dt: number = now - OtaDownloader.speedAt;
      let bps: number = Math.floor((next - OtaDownloader.speedBytes) * 1000 / dt);
      if (bps < 0) {
        bps = 0;
      }
      OtaDownloader.bytesPerSecond = bps;
      OtaDownloader.speedAt = now;
      OtaDownloader.speedBytes = next;
    }
    OtaDownloader.received = next;
    if (now - OtaDownloader.lastPublishAt >= PROGRESS_PUBLISH_INTERVAL_MS) {
      OtaDownloader.publish();
    }
  }

  private static onCompleted(gen: number, p: request.agent.Progress): void {
    if (gen !== OtaDownloader.generation) {
      return;
    }
    OtaDownloader.releaseCompletedTask();
    hilog.info(HILOG_DOMAIN, HILOG_TAG, 'task completed processed=%{public}d segOffset=%{public}d',
      p.processed, OtaDownloader.segOffset);
    OtaDownloader.finishSegment(gen).catch((e: Error): void => {
      if (gen !== OtaDownloader.generation) {
        return;
      }
      OtaDownloader.onSegmentFailure(gen, 'finish segment failed: ' + e.message);
    });
  }

  private static onFailed(gen: number, p: request.agent.Progress): void {
    if (gen !== OtaDownloader.generation) {
      return;
    }
    const tid: string = OtaDownloader.taskId;
    OtaDownloader.task = null;
    OtaDownloader.taskId = '';
    if (tid !== '') {
      request.agent.remove(tid).catch((e: Error): void => {
        hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'remove failed task error: %{public}s', e.message);
      });
    }
    OtaDownloader.onSegmentFailure(gen, 'task failed state=' + p.state + ' processed=' + p.processed);
  }

  /** 分片完成：校验分片字节数 → 追加/改名到 .part → 整文件大小 == candidate.size → verifying。 */
  private static async finishSegment(gen: number): Promise<void> {
    const segPath: string = OtaDownloader.segPath;
    const actual: number = OtaDownloader.fileSize(segPath);
    const expected: number = OtaDownloader.total - OtaDownloader.segOffset;
    if (actual < 0) {
      OtaDownloader.onSegmentFailure(gen, 'segment missing');
      return;
    }
    if (OtaDownloader.segOffset > 0 && actual === OtaDownloader.total) {
      // 服务端忽略 Range 返回 200 全量：整文件替换 .part（最终仍以 size+sha 校验兜底）。
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'server ignored Range (full file in segment), replace part');
      OtaDownloader.removeFile(OtaDownloader.partPath);
      fs.renameSync(segPath, OtaDownloader.partPath);
      OtaDownloader.segPath = '';
    } else if (actual === expected) {
      if (OtaDownloader.segOffset === 0) {
        OtaDownloader.removeFile(OtaDownloader.partPath);
        fs.renameSync(segPath, OtaDownloader.partPath);
        OtaDownloader.segPath = '';
      } else {
        OtaDownloader.appendFile(segPath, OtaDownloader.partPath);
        OtaDownloader.removeFile(segPath);
        OtaDownloader.segPath = '';
      }
    } else {
      OtaDownloader.onSegmentFailure(gen,
        'segment size actual=' + actual + ' expected=' + expected + ' offset=' + OtaDownloader.segOffset);
      return;
    }
    if (gen !== OtaDownloader.generation) {
      return;
    }
    const partSize: number = OtaDownloader.fileSize(OtaDownloader.partPath);
    if (partSize !== OtaDownloader.total) {
      OtaDownloader.onSegmentFailure(gen,
        'part size actual=' + partSize + ' expected=' + OtaDownloader.total);
      return;
    }
    OtaDownloader.received = OtaDownloader.total;
    OtaDownloader.bytesPerSecond = 0;
    OtaDownloader.phase = OtaDownloadPhase.VERIFYING;
    OtaDownloader.publish();
    hilog.info(HILOG_DOMAIN, HILOG_TAG, 'download complete bytes=%{public}d -> verifying',
      OtaDownloader.total);
    await OtaDownloader.verifyFile(gen);
  }

  /** 分片失败：丢弃未提交 .seg；未超上限则退避后从 .part 大小新开 Range 任务；用尽 → error(download)。 */
  private static onSegmentFailure(gen: number, detail: string): void {
    if (gen !== OtaDownloader.generation) {
      return;
    }
    const tid: string = OtaDownloader.taskId;
    OtaDownloader.task = null;
    OtaDownloader.taskId = '';
    if (tid !== '') {
      request.agent.remove(tid).catch((e: Error): void => {
        hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'remove failed task error: %{public}s', e.message);
      });
    }
    OtaDownloader.removeSegFiles(OtaDownloader.shaOf());
    OtaDownloader.segPath = '';
    OtaDownloader.bytesPerSecond = 0;
    OtaDownloader.retryCount++;
    if (OtaDownloader.retryCount <= OtaDownloader.MAX_AUTO_RETRIES) {
      const delay: number = downloadRetryDelayMs(OtaDownloader.retryCount);
      const partSize: number = OtaDownloader.committedOffset();
      OtaDownloader.received = partSize;
      OtaDownloader.phase = OtaDownloadPhase.DOWNLOADING;
      OtaDownloader.publish();
      hilog.warn(HILOG_DOMAIN, HILOG_TAG,
        'segment failed (%{public}s); auto retry %{public}d/%{public}d in %{public}d ms from offset=%{public}d',
        detail, OtaDownloader.retryCount, OtaDownloader.MAX_AUTO_RETRIES, delay, partSize);
      OtaDownloader.retryTimer = setTimeout((): void => {
        OtaDownloader.retryTimer = -1;
        if (gen !== OtaDownloader.generation || OtaDownloader.phase !== OtaDownloadPhase.DOWNLOADING) {
          return;
        }
        OtaDownloader.startSegmentSafe(gen, OtaDownloader.committedOffset());
      }, delay);
      return;
    }
    OtaDownloader.setError(OtaErrorCode.DOWNLOAD,
      'download failed after ' + (OtaDownloader.retryCount - 1) + ' retries: ' + detail);
  }

  // ── 校验（fail-closed）──────────────────────────────────────────────

  private static async verifyFile(gen: number): Promise<void> {
    const ctx = OtaDownloader.context;
    const cand = OtaDownloader.candidate;
    if (gen !== OtaDownloader.generation || ctx === null || cand === null) {
      return;
    }
    const part: string = OtaDownloader.partPath;
    const finalPath: string = OtaDownloader.finalPath;
    const vdir: string = ctx.cacheDir + '/' + VERIFY_SUBDIR + '/' + cand.sha256;
    const zipPath: string = vdir + '/pkg.zip';
    const outDir: string = vdir + '/out';
    const modulePath: string = outDir + '/module.json';
    const fail = (code: string, detail: string): void => {
      OtaDownloader.failVerify(code, detail, vdir);
    };
    try {
      // 1) 大小
      const st = fs.statSync(part);
      if (st.size !== cand.size) {
        fail(OtaErrorCode.SIZE, 'size=' + st.size + ' expected=' + cand.size);
        return;
      }
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'size ok bytes=%{public}d', st.size);
      // 2) 整文件 SHA-256
      const digest: string = await OtaDownloader.sha256Hex(part);
      if (gen !== OtaDownloader.generation) {
        return;
      }
      if (digest !== cand.sha256) {
        fail(OtaErrorCode.SHA, 'sha256=' + digest + ' expected=' + cand.sha256);
        return;
      }
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'sha ok sha256=%{public}s', digest);
      // 3) HAP zip 解包（zlib 需要 .zip 后缀）
      OtaDownloader.removeDir(vdir);
      OtaDownloader.ensureDir(outDir);
      fs.copyFileSync(part, zipPath);
      try {
        await zlib.decompressFile(zipPath, outDir);
      } catch (e) {
        fail(OtaErrorCode.ZIP, 'decompress failed: ' + (e as Error).message);
        return;
      }
      if (gen !== OtaDownloader.generation) {
        return;
      }
      if (!fs.accessSync(modulePath)) {
        fail(OtaErrorCode.META, 'module.json missing');
        return;
      }
      let text: string = '';
      try {
        text = fs.readTextSync(modulePath);
      } catch (e) {
        fail(OtaErrorCode.META, 'module.json unreadable: ' + (e as Error).message);
        return;
      }
      // 4) module.json 断言：bundleName / versionName / versionCode / buildMode=release / debug=false
      const bad: string = validateHapModuleMeta(text, OTA_HARMONY_APP_ID, cand.version, cand.versionCode);
      if (bad !== '') {
        fail(bad, 'module.json check failed: ' + bad);
        return;
      }
      hilog.info(HILOG_DOMAIN, HILOG_TAG,
        'hap meta ok bundle=%{public}s version=%{public}s code=%{public}d buildMode=release debug=false',
        OTA_HARMONY_APP_ID, cand.version, cand.versionCode);
      // 5) 全部通过：.part → <sha>.hap，清理临时件，进入 ready。
      OtaDownloader.removeFile(finalPath);
      fs.renameSync(part, finalPath);
      OtaDownloader.removeDir(vdir);
      OtaDownloader.removeSegFiles(cand.sha256);
      OtaDownloader.segPath = '';
      OtaDownloader.received = OtaDownloader.total;
      OtaDownloader.bytesPerSecond = 0;
      OtaDownloader.errorCode = '';
      OtaDownloader.errorDetail = '';
      OtaDownloader.phase = OtaDownloadPhase.READY;
      OtaDownloader.publish();
      hilog.info(HILOG_DOMAIN, HILOG_TAG, 'verify ok -> ready path=%{public}s', finalPath);
    } catch (e) {
      if (gen !== OtaDownloader.generation) {
        return;
      }
      const code = e instanceof OtaError ? (e as OtaError).code : OtaErrorCode.INTERNAL;
      fail(code, (e as Error).message);
    }
  }

  /** 校验失败 fail-closed：删除 .part/.seg/.hap + 校验临时目录，phase=error，绝不 ready。 */
  private static failVerify(code: string, detail: string, vdir: string): void {
    OtaDownloader.removeFile(OtaDownloader.partPath);
    OtaDownloader.removeFile(OtaDownloader.finalPath);
    const sha: string = OtaDownloader.shaOf();
    if (sha !== '') {
      OtaDownloader.removeSegFiles(sha);
    }
    OtaDownloader.segPath = '';
    if (vdir !== '') {
      OtaDownloader.removeDir(vdir);
    }
    OtaDownloader.received = 0;
    OtaDownloader.bytesPerSecond = 0;
    OtaDownloader.setError(code, detail);
  }

  /** SHA-256：优先 @ohos.file.hash hash.hash(path,'sha256')（大写转小写）；不可用回退 cryptoFramework 分块。 */
  private static async sha256Hex(path: string): Promise<string> {
    try {
      const h: string = await hash.hash(path, 'sha256');
      if (typeof h === 'string' && h.length === 64) {
        return h.toLowerCase();
      }
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'hash.hash unexpected length=%{public}d, fallback',
        typeof h === 'string' ? h.length : -1);
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'hash.hash failed (%{public}s), fallback cryptoFramework',
        (e as Error).message);
    }
    return await OtaDownloader.sha256HexFallback(path);
  }

  private static async sha256HexFallback(path: string): Promise<string> {
    const md = cryptoFramework.createMd('SHA256');
    const file = fs.openSync(path, fs.OpenMode.READ_ONLY);
    try {
      const buf = new ArrayBuffer(HASH_CHUNK_BYTES);
      while (true) {
        const n: number = fs.readSync(file.fd, buf);
        if (n <= 0) {
          break;
        }
        const chunk = new Uint8Array(n);
        chunk.set(new Uint8Array(buf, 0, n));
        const blob: cryptoFramework.DataBlob = { data: chunk };
        await md.update(blob);
      }
      const out: cryptoFramework.DataBlob = await md.digest();
      return OtaDownloader.toHex(out.data);
    } finally {
      try {
        fs.closeSync(file);
      } catch (e) {
        hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'close hash file failed: %{public}s', (e as Error).message);
      }
    }
  }

  private static toHex(bytes: Uint8Array): string {
    let out: string = '';
    for (let i = 0; i < bytes.length; i++) {
      const h: string = bytes[i].toString(16);
      out += h.length === 1 ? '0' + h : h;
    }
    return out.toLowerCase();
  }

  // ── 文件工具 ────────────────────────────────────────────────────────

  /** 把 src 的字节追加到 dest 末尾（分块读 + 追加写；调用方保证 dest 已存在）。 */
  private static appendFile(src: string, dest: string): void {
    const srcFile = fs.openSync(src, fs.OpenMode.READ_ONLY);
    const destFile = fs.openSync(dest, fs.OpenMode.WRITE_ONLY | fs.OpenMode.CREATE | fs.OpenMode.APPEND);
    try {
      const buf = new ArrayBuffer(APPEND_CHUNK_BYTES);
      while (true) {
        const n: number = fs.readSync(srcFile.fd, buf);
        if (n <= 0) {
          break;
        }
        const written: number = fs.writeSync(destFile.fd, buf, { length: n });
        if (written !== n) {
          throw new OtaError(OtaErrorCode.STORAGE, 'append short write ' + written + '/' + n);
        }
      }
    } finally {
      try {
        fs.closeSync(destFile);
      } catch (e) {
        hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'close dest failed: %{public}s', (e as Error).message);
      }
      try {
        fs.closeSync(srcFile);
      } catch (e) {
        hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'close src failed: %{public}s', (e as Error).message);
      }
    }
  }

  /** 文件大小；不存在/失败返回 -1。 */
  private static fileSize(path: string): number {
    if (path === '') {
      return -1;
    }
    try {
      return fs.statSync(path).size;
    } catch (e) {
      return -1;
    }
  }

  private static ensureDir(path: string): void {
    try {
      if (!fs.accessSync(path)) {
        fs.mkdirSync(path, true);
      }
    } catch (e) {
      throw new OtaError(OtaErrorCode.STORAGE, 'mkdir failed: ' + (e as Error).message);
    }
  }

  private static removeFile(path: string): void {
    if (path === '') {
      return;
    }
    try {
      if (fs.accessSync(path)) {
        fs.unlinkSync(path);
      }
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'remove file failed %{public}s: %{public}s', path,
        (e as Error).message);
    }
  }

  private static removeDir(path: string): void {
    if (path === '') {
      return;
    }
    try {
      if (fs.accessSync(path)) {
        fs.rmdirSync(path);
      }
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'remove dir failed %{public}s: %{public}s', path,
        (e as Error).message);
    }
  }

  private static shaOf(): string {
    return OtaDownloader.candidate !== null ? OtaDownloader.candidate.sha256 : '';
  }

  /** 已提交偏移 = .part 大小，夹取到 [0, total]（越界返回 0 由调用方重新开始）。 */
  private static committedOffset(): number {
    const size: number = OtaDownloader.fileSize(OtaDownloader.partPath);
    return resumeOffsetOf(size, OtaDownloader.total);
  }

  /** 用分片落盘字节刷新 received（暂停/事件时）。 */
  private static syncReceived(): void {
    const segBytes: number = OtaDownloader.fileSize(OtaDownloader.segPath);
    OtaDownloader.received = receivedBytesOf(OtaDownloader.segOffset, segBytes > 0 ? segBytes : 0,
      OtaDownloader.total);
  }

  /** 删除当前版本所有 `.hap.seg*` 分片文件。 */
  private static removeSegFiles(sha: string): void {
    if (sha === '' || OtaDownloader.otaDir === '') {
      return;
    }
    const prefix: string = sha + OtaDownloader.SEG_SUFFIX;
    try {
      const names: string[] = fs.listFileSync(OtaDownloader.otaDir);
      for (let i = 0; i < names.length; i++) {
        if (names[i].startsWith(prefix)) {
          OtaDownloader.removeFile(OtaDownloader.otaDir + '/' + names[i]);
        }
      }
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'list seg files failed: %{public}s', (e as Error).message);
    }
  }

  /** 启动新下载时清理其他版本的 .hap/.hap.part/.hap.seg*（只动 filesDir/ota）。 */
  private static cleanupOtherVersions(sha: string): void {
    try {
      const names: string[] = fs.listFileSync(OtaDownloader.otaDir);
      for (let i = 0; i < names.length; i++) {
        const n: string = names[i];
        if (n.startsWith(sha)) {
          continue;
        }
        if (n.endsWith('.hap') || n.endsWith(OtaDownloader.PART_SUFFIX) ||
          n.indexOf(OtaDownloader.SEG_SUFFIX) >= 0) {
          OtaDownloader.removeFile(OtaDownloader.otaDir + '/' + n);
        }
      }
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'cleanup old versions failed: %{public}s', (e as Error).message);
    }
  }

  /** 取消/校验失败时的全量清理：.part、.seg*、最终 .hap、校验临时目录。 */
  private static cleanupAllTemp(): void {
    OtaDownloader.removeFile(OtaDownloader.partPath);
    OtaDownloader.removeFile(OtaDownloader.finalPath);
    const sha: string = OtaDownloader.shaOf();
    if (sha !== '') {
      OtaDownloader.removeSegFiles(sha);
    }
    const ctx = OtaDownloader.context;
    if (ctx !== null && sha !== '') {
      OtaDownloader.removeDir(ctx.cacheDir + '/' + VERIFY_SUBDIR + '/' + sha);
    }
    OtaDownloader.segPath = '';
  }

  // ── 任务/计时器/状态 ────────────────────────────────────────────────

  private static clearRetryTimer(): void {
    if (OtaDownloader.retryTimer >= 0) {
      clearTimeout(OtaDownloader.retryTimer);
      OtaDownloader.retryTimer = -1;
    }
  }

  /** 停止并移除当前任务（取消/重试/重新开始时）。 */
  private static async discardTask(): Promise<void> {
    const t = OtaDownloader.task;
    const tid: string = OtaDownloader.taskId;
    OtaDownloader.task = null;
    OtaDownloader.taskId = '';
    if (t !== null) {
      try {
        await t.stop();
      } catch (e) {
        hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'task stop failed: %{public}s', (e as Error).message);
      }
    }
    if (tid !== '') {
      try {
        await request.agent.remove(tid);
      } catch (e) {
        hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'task remove failed: %{public}s', (e as Error).message);
      }
    }
  }

  /** completed 后从任务队列移除任务对象（不 stop）。 */
  private static releaseCompletedTask(): void {
    const tid: string = OtaDownloader.taskId;
    OtaDownloader.task = null;
    OtaDownloader.taskId = '';
    if (tid !== '') {
      request.agent.remove(tid).catch((e: Error): void => {
        hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'remove completed task error: %{public}s', e.message);
      });
    }
  }

  /** 收敛到 error（清理计时器；需删除的文件由调用方先删：校验失败走 failVerify，下载失败保留 .part）。 */
  private static setError(code: string, detail: string): void {
    OtaDownloader.clearRetryTimer();
    OtaDownloader.phase = OtaDownloadPhase.ERROR;
    OtaDownloader.errorCode = code;
    OtaDownloader.errorDetail = detail;
    OtaDownloader.bytesPerSecond = 0;
    OtaDownloader.publish();
    hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'download/verify error code=%{public}s detail=%{public}s',
      code, detail);
  }

  private static percentSafe(): number {
    return downloadPercent(OtaDownloader.received, OtaDownloader.total);
  }

  private static snapshot(): OtaDownloadState {
    const s = new OtaDownloadState();
    s.phase = OtaDownloader.phase;
    if (OtaDownloader.candidate !== null) {
      s.version = OtaDownloader.candidate.version;
      s.versionCode = OtaDownloader.candidate.versionCode;
      s.sha256 = OtaDownloader.candidate.sha256;
    }
    s.total = OtaDownloader.total;
    s.received = OtaDownloader.received;
    s.percent = OtaDownloader.percentSafe();
    s.bytesPerSecond = OtaDownloader.bytesPerSecond;
    s.filePath = OtaDownloader.phase === OtaDownloadPhase.READY ? OtaDownloader.finalPath : '';
    s.errorCode = OtaDownloader.errorCode;
    s.errorDetail = OtaDownloader.errorDetail;
    s.retryCount = OtaDownloader.retryCount;
    return s;
  }

  private static publish(): void {
    OtaDownloader.lastPublishAt = Date.now();
    const l = OtaDownloader.listener;
    if (l !== null) {
      try {
        l(OtaDownloader.snapshot());
      } catch (e) {
        hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'listener error: %{public}s', (e as Error).message);
      }
    }
  }
}
