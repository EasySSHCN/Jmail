/**
 * JmailRepository —— Rust 核心（libjmail_core_ohos.so）ArkTS 封装（M3 W1~W2，单例）。
 *
 * 职责（docs/06 §4.3）：
 * - import so + Promise 直通：全部导出已是 async（Rust 侧自管 tokio + threadsafe function
 *   回投），UI 线程零阻塞（06 §4.4 线程规则）。
 * - 进度回调注册：syncAccount 经 threadsafe function 实时投递 JSON 事件。
 * - 错误映射：so reject 的 Error(message) → JmailError（message 归一化，UI 直接展示）。
 * - 架构红线 2：UI 层唯一数据入口（UI → core 单向；零协议零 SQL）。
 */

import jmailNative from 'libjmail_core_ohos.so';
import { hilog } from '@kit.PerformanceAnalysisKit';
import { http } from '@kit.NetworkKit';
import { util } from '@kit.ArkTS';

import {
  AccountConfigInput, AccountDto, AttachmentPayloadDto, ComposeInput, ConnectionTestDto, ConflictDto, DraftDto,
  FolderDto, IdentityDto, IdentityInput, LabelDto, LicenseVerifyDto, MailAttachmentInput, MarkFolderReadDto,
  MessageDto, RestoreReportDto, RuleDto, RuleInputDto, ScheduledDto, SendReceiptDto, SnoozeDto, SyncEventDto,
  SyncReportDto, ThreadDto
} from './JmailDtos';
import { normalizeLicense } from '../VipStatus';

/**
 * so 模块接口形状（与 src/main/ets/commons/core/libjmail_core_ohos.d.ts 同步）。
 * ArkTS 下 so import 为 ESObject（hvigor API26 暂不 verify .so 类型），
 * 双跳断言 `as Object as JmailNativeApi` 显式定型消除 any。
 */
interface JmailNativeApi {
  init(dataDir: string, masterPassword?: string): Promise<string>;
  keystoreKind(): Promise<string>;
  apiVersion(): Promise<string>;
  freeAccountLimit(): Promise<number>;
  /** VIP：验签（不落盘）→ 扁平对象（见 JmailDtos.LicenseVerifyDto）。 */
  verifyLicense(code: string): Promise<LicenseVerifyDto>;
  /** VIP：激活（验签通过才落 keystore）。 */
  activatePro(code: string): Promise<LicenseVerifyDto>;
  /** VIP：当前状态（无码 → valid=false）。 */
  proStatus(): Promise<LicenseVerifyDto>;
  /** VIP：解除激活（成功 "ok"）。 */
  deactivatePro(): Promise<string>;
  /** 有效账户上限（-1 = 不限）。 */
  effectiveAccountLimit(): Promise<number>;
  /** S11 §11.5④：撤销清单消费（base64 原文交 core 验签合并）。 */
  applyRevokeManifest(bodyB64: string): Promise<RevokeApplyDto>;
  /** 移动端 OTA 清单 raw Ed25519 验签（pubkeyB64 空串 = core 内置生产公钥）。 */
  verifyOtaSignature(dataB64: string, sigB64: string, pubkeyB64: string): Promise<boolean>;
  testConnection(cfgJson: string, secret: string): Promise<string>;
  addAccount(cfgJson: string, secret: string): Promise<number>;
  listAccounts(): Promise<string>;
  /** 删除账户（R-20261214-002；实现在 libjmail_core_ohos.so）。 */
  deleteAccount(accountId: number, purge?: boolean): Promise<string>;
  listFolders(accountId: number): Promise<string>;
  listThreads(accountId: number, folderId?: number, offset?: number, limit?: number): Promise<string>;
  listThreadsCount(accountId: number, folderId?: number): Promise<number>;
  listThreadMessages(threadId: number, offset?: number, limit?: number): Promise<string>;
  getMessage(messageId: number): Promise<string>;
  searchThreads(query: string, offset?: number, limit?: number, accountId?: number): Promise<string>;
  searchThreadsCount(query: string, accountId?: number): Promise<number>;
  /** R-20261221-003「会话聚合开关」off 态：逐封平铺。 */
  listThreadsFlat(accountId: number, folderId?: number, offset?: number, limit?: number): Promise<string>;
  listThreadsFlatCount(accountId: number, folderId?: number): Promise<number>;
  searchThreadsFlat(query: string, offset?: number, limit?: number, accountId?: number): Promise<string>;
  searchThreadsFlatCount(query: string, accountId?: number): Promise<number>;
  saveDraft(composeJson: string): Promise<number>;
  /** 草稿就地更新（同 id 覆盖；草稿不存在 → reject）。 */
  updateDraft(draftId: number, composeJson: string): Promise<number>;
  /** 草稿清单（DraftRecord[] JSON；R-20261211-008）。 */
  listDrafts(accountId: number): Promise<string>;
  /** 删除草稿（幂等）。 */
  deleteDraft(draftId: number): Promise<string>;
  sendMail(composeJson: string, attachmentsJson?: string): Promise<string>;
  processOutbox(accountId: number, maxItems?: number): Promise<number>;
  syncAccount(accountId: number, callback: (progressJson: string) => void): Promise<string>;
  setMessageFlags(messageId: number, flags: number): Promise<string>;
  moveMessage(messageId: number, targetFolderId: number): Promise<string>;
  markFolderRead(folderId: number): Promise<string>;
  cancelSync(accountId: number): Promise<boolean>;
  isSyncing(accountId: number): Promise<boolean>;
  /** IDLE 实时收听（core 已导出：true = 新启动，false = 本已在运行）。 */
  startIdle(accountId: number): Promise<boolean>;
  stopIdle(accountId: number): Promise<boolean>;
  isIdleRunning(accountId: number): Promise<boolean>;
  /** 按需取正文（header_only 补拉；"null" = 邮件不存在）。 */
  getMessageBody(messageId: number): Promise<string>;
  /** 图片代理（http/https ≤10MB/15s，返回 base64 字节）。 */
  fetchRemoteImage(url: string): Promise<string>;
  /** 备份：生成 zip，返回路径。 */
  backup(dir: string): Promise<string>;
  /** 恢复：RestoreReport JSON（失败回滚）。 */
  restore(zipPath: string): Promise<string>;
  /** 导出 EML：返回写出的文件路径 JSON 数组。 */
  exportEml(messageIdsJson: string, dir: string): Promise<string>;
  /** 导出 MBOX：返回条数。 */
  exportMbox(folderId: number, path: string): Promise<number>;
  listLabels(accountId: number): Promise<string>;
  createLabel(accountId: number, name: string, color?: string): Promise<string>;
  deleteLabel(labelId: number): Promise<number>;
  setMessageLabels(messageId: number, labelIdsJson: string): Promise<number>;
  messageLabels(messageId: number): Promise<string>;
  listMessagesByLabel(labelId: number, offset?: number, limit?: number): Promise<string>;
  snoozeThread(threadId: number, until: number): Promise<string>;
  unsnoozeThread(threadId: number): Promise<string>;
  listSnoozed(): Promise<string>;
  listConflicts(offset?: number, limit?: number): Promise<string>;
  resolveConflict(opId: number, keepLocal: boolean): Promise<boolean>;
  listIdentities(accountId: number): Promise<string>;
  upsertIdentity(identityJson: string): Promise<string>;
  deleteIdentity(identityId: number): Promise<string>;
  scheduleSend(composeJson: string, scheduledAt: number): Promise<string>;
  cancelScheduled(draftId: number): Promise<boolean>;
  listScheduled(): Promise<string>;
  /** 附件字节直出（JSON {name,mime,size,base64}）。 */
  getAttachment(messageId: number, attachmentId: number): Promise<string>;
  /** 规则 CRUD（accountId 缺省 = 全局 + 各账号）。 */
  listRules(accountId?: number): Promise<string>;
  createRule(ruleJson: string): Promise<string>;
  updateRule(ruleId: number, ruleJson: string): Promise<string>;
  deleteRule(ruleId: number): Promise<string>;
  /** 启用/停用规则（停用规则在引擎侧永不命中）。 */
  setRuleEnabled(ruleId: number, enabled: boolean): Promise<boolean>;
  /** 项目负责人 探针线：NAPI 符号作用域取证 ROUND2（同步，verdict 代码 0~3）。 */
  jprobeRun(): number;
}

const jmail = jmailNative as Object as JmailNativeApi;

/** 撤销清单唯一拉取点（S11 §11.3.1：父级站点托管，同 latest.json 目录，HTTPS 裸 GET）。 */
const REVOKE_MANIFEST_URL = 'https://jmail.cn/update/revoke.json';

/** 撤销清单应用结果（脱敏：无清单内容与码本体；形状与 .d.ts applyRevokeManifest 一致）。 */
export interface RevokeApplyDto {
  accepted: boolean;
  generation: number;
  entries: number;
  reasonCode: string;
}

/** IDLE 降级轮询间隔（60s，与 docs/06 §5.3 兜底口径一致）。 */
const IDLE_POLL_INTERVAL_MS: number = 60000;

/**
 * 错误归一：so 侧 reject Error(message) / ArkTS 本地错误统一 JmailError。
 * catch 子句变量为 ESObject（ArkTS 禁标注），体内以 (e as Error) 显式断言取 message。
 */

/** 错误类型（UI 层 instanceof 判别用）。 */
export class JmailError extends Error {
  constructor(message: string) {
    super(message);
  }
}

/** 错误归一（catch 内用）：ESObject → JmailError。 */
function wrapErr(e: Object): JmailError {
  const msg = (e as Error).message;
  const raw: string = msg !== undefined && msg !== null ? msg : JSON.stringify(e);
  return new JmailError(`Jmail 核心：${raw}`);
}

/**
 * VIP 许可类方法的失败收敛：把 NAPI/core 的原文塞进 `message` 返回，**不抛**。
 *
 * 这样「so 里没有该导出（旧包）」「core 未初始化」「keystore 写失败」三种情况在 UI 上都表现为
 * 一行可直接展示的原因，而不是白屏或异常弹层（T3 要求）。
 */
function licenseFail(e: Object): LicenseVerifyDto {
  return {
    valid: false,
    message: wrapErr(e).message,
    expired: false,
    email: null,
    expiresAt: null
  };
}

export type SyncProgressHandler = (ev: SyncEventDto) => void;

export class JmailRepository {
  private static initialized: boolean = false;
  private static initKind: string = '';
  /** 单飞：并发 init 只跑一次 so.init（EntryAbility 与页面 bootstrap 并发兜底）。 */
  private static initPromise: Promise<void> | null = null;
  /** IDLE 实时状态：'idle' = core startIdle 可用；'polling' = 降级为 60s 轮询（设置页据此显示）。 */
  private static idleModeValue: string = 'unknown';
  /** 降级轮询定时器（accountId → intervalId）。 */
  private static idlePolling: Map<number, number> = new Map<number, number>();

  private constructor() {
  }

  /** 初始化核心单例（EntryAbility onCreate 调用；幂等单飞）。 */
  static async init(dataDir: string, masterPassword?: string): Promise<void> {
    if (JmailRepository.initialized) {
      return;
    }
    if (JmailRepository.initPromise !== null) {
      return JmailRepository.initPromise;
    }
    JmailRepository.initPromise = (async (): Promise<void> => {
      JmailRepository.initKind = await jmail.init(dataDir, masterPassword);
      JmailRepository.initialized = true;
    })();
    try {
      await JmailRepository.initPromise;
    } catch (e) {
      JmailRepository.initPromise = null; // 失败可重试
      // 真机取证（2026-12-10）：枚举 so 模块导出键——判定注册方（Rust napi_register_module_v1
      // 挂 init 等 27 个方法 / probe.c 版只挂 jprobeRun）与导出实际形状。
      try {
        const keys: string[] = Object.keys(jmailNative as Object);
        console.info(`jmailNative module keys=${JSON.stringify(keys)}`);
      } catch (e2) {
        console.info(`jmailNative keys 枚举失败: ${(e2 as Error).message}`);
      }
      throw wrapErr(e);
    }
  }

  static isInitialized(): boolean {
    return JmailRepository.initialized;
  }

  /**
   * 项目负责人 探针线：ROUND2 NAPI 符号作用域取证（probe.c T0~T4，onWindowStageCreate
   * 引擎完全初始化后触发）。同步无副作用，verdict 代码 0~3：0 NOT_MAPPED /
   * 1 LOADED_NOT_GLOBAL / 2 NS_BLOCKED / 3 GLOBAL_RESTORED(B0 时序)；
   * 证据全文走 hilog（域 0xC0DE 标签 JPROBE）。探针失败返回 -1 不阻塞业务。
   */
  static jprobeRun(): number {
    try {
      return jmail.jprobeRun();
    } catch (e) {
      return -1;
    }
  }

  /** 凭据库形态（portable-master-password / ephemeral…；v0.1 口径 docs/m1-w15）。 */
  static async keystoreKind(): Promise<string> {
    try {
      return await jmail.keystoreKind();
    } catch (e) {
      throw wrapErr(e);
    }
  }

  static async apiVersion(): Promise<string> {
    try {
      return await jmail.apiVersion();
    } catch (e) {
      throw wrapErr(e);
    }
  }

  static async freeAccountLimit(): Promise<number> {
    try {
      return await jmail.freeAccountLimit();
    } catch (e) {
      throw wrapErr(e);
    }
  }

  // ── VIP 许可（方案 §9.4 鸿蒙 P4③：JmailRepository 加方法）──
  //
  // 错误策略与其余方法**刻意不同**：4 个许可方法**不抛**，失败时返回
  // `{valid:false, message:<core/NAPI 原文>, expired:false, email:null, expiresAt:null}`。
  // 理由：这些结果本身就是「一行给用户看的结论」，抛异常会让调用方要么白屏要么自己编文案；
  // 返回 message 则天然满足「结果直接用 core 返回的 message」。
  // 例外：deactivatePro 是**副作用**操作，失败必须让调用方知道（抛 JmailError，UI 捕获上浮）。

  /** 验签（只验不存；「先验后存」用）。 */
  static async verifyLicense(code: string): Promise<LicenseVerifyDto> {
    try {
      return normalizeLicense(await jmail.verifyLicense(code));
    } catch (e) {
      return licenseFail(e);
    }
  }

  /** 激活 VIP（core 侧验签通过才写 keystore；valid=false 时未写入）。 */
  static async activatePro(code: string): Promise<LicenseVerifyDto> {
    try {
      return normalizeLicense(await jmail.activatePro(code));
    } catch (e) {
      return licenseFail(e);
    }
  }

  /** 当前 VIP 状态（读 keystore + 验签；无码 → 「未激活 VIP」）。 */
  static async proStatus(): Promise<LicenseVerifyDto> {
    try {
      return normalizeLicense(await jmail.proStatus());
    } catch (e) {
      return licenseFail(e);
    }
  }

  /** 解除激活（清 vip:license 与旧 pro:license；失败抛 JmailError）。 */
  static async deactivatePro(): Promise<void> {
    try {
      await jmail.deactivatePro();
    } catch (e) {
      throw wrapErr(e);
    }
  }

  /**
   * 有效账户上限（-1 = 不限；否则为免费档上限）。
   *
   * 读失败时**回退到免费档上限**（再失败才 -1）：core 的 `add_account` 自身按同一上限
   * fail-closed 拦截并给原文，所以这里回退只影响「是否提前弹提示」，不会放开真实限制。
   */
  static async effectiveAccountLimit(): Promise<number> {
    try {
      return await jmail.effectiveAccountLimit();
    } catch (e) {
      hilog.warn(0x0000, 'JmailRepository', 'effectiveAccountLimit failed: %{public}s', (e as Error).message);
      try {
        return await jmail.freeAccountLimit();
      } catch (e2) {
        hilog.warn(0x0000, 'JmailRepository', 'freeAccountLimit failed: %{public}s', (e2 as Error).message);
        return -1;
      }
    }
  }

  /**
   * 撤销清单同步（S11 §11.5④）：GET `https://jmail.cn/update/revoke.json` 原文 →
   * 标准 base64 → `applyRevokeManifest`（解析/验签/合并全在 core）。
   * 判据（接口标准 §11.3）：200 → 合并；**404 / 网络失败 / 超 5s → 返回 null，保留旧表**
   * （撤销是最终一致，非 fail-closed）。返回值脱敏：只有 accepted/generation/entries/reasonCode。
   */
  static async syncRevokeManifest(): Promise<RevokeApplyDto | null> {
    const client = http.createHttp();
    try {
      const resp = await client.request(REVOKE_MANIFEST_URL, {
        method: http.RequestMethod.GET,
        connectTimeout: 5000,
        readTimeout: 5000,
        // 裸 GET：不带设备/账号/码标识（§11.3.3 隐私红线）
        header: { 'Accept': 'application/json' },
      });
      if (resp.responseCode !== 200) {
        // 404 / 非 200 → 保留旧表，不判无效
        hilog.info(0x0000, 'JmailRepository', 'revoke.json http %{public}d (kept old table)', resp.responseCode);
        return null;
      }
      const body = typeof resp.result === 'string' ? resp.result : '';
      if (body.length === 0) {
        return null;
      }
      const b64 = new util.Base64Helper().encodeToStringSync(new util.TextEncoder().encodeInto(body));
      const r: RevokeApplyDto = await jmail.applyRevokeManifest(b64);
      hilog.info(0x0000, 'JmailRepository', 'revoke.json accepted=%{public}s gen=%{public}d reason=%{public}s',
        String(r.accepted), r.generation, r.reasonCode);
      return r;
    } catch (e) {
      hilog.warn(0x0000, 'JmailRepository', 'revoke.json fetch failed (kept old table): %{public}s', (e as Error).message);
      return null;
    } finally {
      client.destroy();
    }
  }

  /**
   * 移动端 OTA 清单 raw Ed25519 验签（Jmail/docs/ota-mobile-manifest.md）。
   * data = manifest.json **精确响应字节**；sig = 64 字节 raw 签名（.sig 原文）；
   * pubkey 省略 = core 内置生产公钥（32B raw）。长度不符/验签失败 → false（不抛）；
   * 仅 base64/NAPI 层异常上抛（调用方按验签失败 fail-closed 处理即可）。
   */
  static async verifyOtaSignature(data: Uint8Array, sig: Uint8Array, pubkey?: Uint8Array): Promise<boolean> {
    const b64 = new util.Base64Helper();
    const dataB64 = b64.encodeToStringSync(data);
    const sigB64 = b64.encodeToStringSync(sig);
    const pubkeyB64 = pubkey ? b64.encodeToStringSync(pubkey) : '';
    return await jmail.verifyOtaSignature(dataB64, sigB64, pubkeyB64);
  }

  // ── 账户 ──

  /** 连接测试（IMAP/SMTP 分探 20s；向导在账户入库前调用）。 */
  static async testConnection(cfg: AccountConfigInput, secret: string): Promise<ConnectionTestDto> {
    try {
      const json = await jmail.testConnection(JSON.stringify(cfg), secret);
      return JSON.parse(json) as object as ConnectionTestDto;
    } catch (e) {
      throw wrapErr(e);
    }
  }

  /** 添加账户 → 返回 accountId。 */
  static async addAccount(cfg: AccountConfigInput, secret: string): Promise<number> {
    try {
      return await jmail.addAccount(JSON.stringify(cfg), secret);
    } catch (e) {
      throw wrapErr(e);
    }
  }

  static async listAccounts(): Promise<AccountDto[]> {
    try {
      const json = await jmail.listAccounts();
      return JSON.parse(json) as object as AccountDto[];
    } catch (e) {
      throw wrapErr(e);
    }
  }

  /**
   * 删除账户（R-20261214-002 已实装：核心 NAPI deleteAccount(accountId, purge)）。
   *
   * 口径：purge=false 软删（删本机账户配置；邮件数据保留可恢复，重新添加账户可恢复访问）
   * ——与 Windows SettingsView 三端统一。核心返回 AccountDeleteReport JSON（mode/blobFilesRemoved）。
   */
  static async deleteAccount(accountId?: number): Promise<void> {
    if (accountId === undefined) {
      throw new JmailError('删除账户需要 accountId 参数');
    }
    try {
      await jmail.deleteAccount(accountId, false);
    } catch (e) {
      throw wrapErr(e);
    }
  }

  // ── 文件夹/会话/邮件 ──

  static async listFolders(accountId: number): Promise<FolderDto[]> {
    try {
      const json = await jmail.listFolders(accountId);
      return JSON.parse(json) as object as FolderDto[];
    } catch (e) {
      throw wrapErr(e);
    }
  }

  static async listThreads(accountId: number, folderId: number | null, offset: number,
    limit: number): Promise<ThreadDto[]> {
    try {
      const json = await jmail.listThreads(accountId, folderId ?? undefined, offset, limit);
      return JSON.parse(json) as object as ThreadDto[];
    } catch (e) {
      throw wrapErr(e);
    }
  }

  static async listThreadsCount(accountId: number, folderId: number | null): Promise<number> {
    try {
      return await jmail.listThreadsCount(accountId, folderId ?? undefined);
    } catch (e) {
      throw wrapErr(e);
    }
  }

  static async listThreadMessages(threadId: number, offset: number, limit: number): Promise<MessageDto[]> {
    try {
      const json = await jmail.listThreadMessages(threadId, offset, limit);
      return JSON.parse(json) as object as MessageDto[];
    } catch (e) {
      throw wrapErr(e);
    }
  }

  static async getMessage(messageId: number): Promise<MessageDto> {
    try {
      const json = await jmail.getMessage(messageId);
      return JSON.parse(json) as object as MessageDto;
    } catch (e) {
      throw wrapErr(e);
    }
  }

  /** 搜索（FTS5 预分词匹配语法 from:/to:/subject:/has:attachment；防抖在 UI 层做）。 */
  static async searchThreads(query: string, offset: number, limit: number,
    accountId: number | null): Promise<ThreadDto[]> {
    try {
      const json = await jmail.searchThreads(query, offset, limit, accountId ?? undefined);
      return JSON.parse(json) as object as ThreadDto[];
    } catch (e) {
      throw wrapErr(e);
    }
  }

  static async searchThreadsCount(query: string, accountId: number | null): Promise<number> {
    try {
      return await jmail.searchThreadsCount(query, accountId ?? undefined);
    } catch (e) {
      throw wrapErr(e);
    }
  }

  // ── 逐封平铺（R-20261221-003「会话聚合开关」off 态；行身份 = message.id）──

  static async listThreadsFlat(accountId: number, folderId: number | null, offset: number,
    limit: number): Promise<ThreadDto[]> {
    try {
      const json = await jmail.listThreadsFlat(accountId, folderId ?? undefined, offset, limit);
      return JSON.parse(json) as object as ThreadDto[];
    } catch (e) {
      throw wrapErr(e);
    }
  }

  static async listThreadsFlatCount(accountId: number, folderId: number | null): Promise<number> {
    try {
      return await jmail.listThreadsFlatCount(accountId, folderId ?? undefined);
    } catch (e) {
      throw wrapErr(e);
    }
  }

  static async searchThreadsFlat(query: string, offset: number, limit: number,
    accountId: number | null): Promise<ThreadDto[]> {
    try {
      const json = await jmail.searchThreadsFlat(query, offset, limit, accountId ?? undefined);
      return JSON.parse(json) as object as ThreadDto[];
    } catch (e) {
      throw wrapErr(e);
    }
  }

  static async searchThreadsFlatCount(query: string, accountId: number | null): Promise<number> {
    try {
      return await jmail.searchThreadsFlatCount(query, accountId ?? undefined);
    } catch (e) {
      throw wrapErr(e);
    }
  }

  // ── 撰写/发送 ──

  static async saveDraft(compose: ComposeInput): Promise<number> {
    try {
      return await jmail.saveDraft(JSON.stringify(compose));
    } catch (e) {
      throw wrapErr(e);
    }
  }

  /** 草稿就地更新（同 id 覆盖；防抖保存用它，别用 saveDraft 堆快照）。 */
  static async updateDraft(draftId: number, compose: ComposeInput): Promise<number> {
    try {
      return await jmail.updateDraft(draftId, JSON.stringify(compose));
    } catch (e) {
      throw wrapErr(e);
    }
  }

  /**
   * 草稿箱清单（R-20261211-008）。正文（bodyText）与 to/cc/bcc 已由核心组装完毕，
   * UI 直接渲染，不再二次读 blob/JSON。
   */
  static async listDrafts(accountId: number): Promise<DraftDto[]> {
    try {
      const json = await jmail.listDrafts(accountId);
      return JSON.parse(json) as object as DraftDto[];
    } catch (e) {
      throw wrapErr(e);
    }
  }

  /** 删除草稿（幂等：已不存在也视为成功）。 */
  static async deleteDraft(draftId: number): Promise<void> {
    try {
      await jmail.deleteDraft(draftId);
    } catch (e) {
      throw wrapErr(e);
    }
  }

  /** 发送（attachments 为空走纯文本/HTML 通道；非空 multipart/mixed，R-085）。 */
  static async sendMail(compose: ComposeInput,
    attachments: MailAttachmentInput[] = []): Promise<SendReceiptDto> {
    try {
      // 外发附件载荷 = filename/mimeType/dataB64（base64 字节），读文件 + b64 随 W3+ picker 波次
      const json = await jmail.sendMail(JSON.stringify(compose), JSON.stringify(attachments));
      return JSON.parse(json) as object as SendReceiptDto;
    } catch (e) {
      throw wrapErr(e);
    }
  }

  static async processOutbox(accountId: number, maxItems: number): Promise<number> {
    try {
      return await jmail.processOutbox(accountId, maxItems);
    } catch (e) {
      throw wrapErr(e);
    }
  }

  // ── 同步（进度经 threadsafe function 实时投递）──

  /**
   * 全量首同步。onProgress 每事件回调（Started/FolderSynced/MessageFetched/Completed/Failed），
   * 事件合并由核心层负责（06 §4.4）。返回最终 SyncReport。
   */
  static async syncAccount(accountId: number, onProgress: SyncProgressHandler): Promise<SyncReportDto> {
    try {
      const json = await jmail.syncAccount(accountId, (progressJson: string): void => {
        try {
          const ev = JSON.parse(progressJson) as SyncEventDto;
          onProgress(ev);
        } catch (e) {
          // 进度事件解析失败不阻断同步主流程，但必须留痕（不静默吞异常）
          hilog.warn(0x0000, 'JmailRepository', 'sync progress parse failed: %{public}s',
            JSON.stringify(e));
        }
      });
      return JSON.parse(json) as object as SyncReportDto;
    } catch (e) {
      throw wrapErr(e);
    }
  }

  static async cancelSync(accountId: number): Promise<boolean> {
    try {
      return await jmail.cancelSync(accountId);
    } catch (e) {
      throw wrapErr(e);
    }
  }

  static async isSyncing(accountId: number): Promise<boolean> {
    try {
      return await jmail.isSyncing(accountId);
    } catch (e) {
      throw wrapErr(e);
    }
  }

  // ── IDLE 实时收听（M3-W4 后台收信线）──

  /** 当前 IDLE 模式：'idle'（core 原生 IDLE）/ 'polling'（降级 60s 轮询）/ 'unknown'（未启动）。 */
  static idleMode(): string {
    return JmailRepository.idleModeValue;
  }

  /**
   * 启动实时收听（IDLE）。core 已导出 startIdle/isIdleRunning：
   *   正常 → 模式 'idle'（AppStorage['jmailIdleMode'] 同步给 UI）；
   *   调用失败/运行时缺符号 → 降级 60s 轮询 syncAccount（hilog 留痕 + 模式 'polling'）。
   * 返回实际模式（'idle' | 'polling'）。
   */
  static async startIdle(accountId: number, onProgress: SyncProgressHandler): Promise<string> {
    try {
      const started = await jmail.startIdle(accountId);
      JmailRepository.idleModeValue = 'idle';
      AppStorage.setOrCreate('jmailIdleMode', 'idle');
      hilog.info(0x0000, 'JmailRepository', 'startIdle ok accountId=%{public}d new=%{public}s',
        accountId, started ? 'true' : 'false');
      return 'idle';
    } catch (e) {
      hilog.warn(0x0000, 'JmailRepository', 'startIdle failed, fallback to polling: %{public}s',
        JSON.stringify(e));
    }
    JmailRepository.startPolling(accountId, onProgress);
    JmailRepository.idleModeValue = 'polling';
    AppStorage.setOrCreate('jmailIdleMode', 'polling');
    return 'polling';
  }

  /** 停止实时收听（stopIdle 真调用；无论成败都清掉降级轮询）。 */
  static async stopIdle(accountId: number): Promise<void> {
    try {
      await jmail.stopIdle(accountId);
    } catch (e) {
      hilog.warn(0x0000, 'JmailRepository', 'stopIdle failed: %{public}s', JSON.stringify(e));
    }
    JmailRepository.stopPolling(accountId);
  }

  /** IDLE 通道是否仍在运行（状态展示用；自然退出会返回 false）。 */
  static async isIdleRunning(accountId: number): Promise<boolean> {
    try {
      return await jmail.isIdleRunning(accountId);
    } catch (e) {
      hilog.warn(0x0000, 'JmailRepository', 'isIdleRunning failed: %{public}s', JSON.stringify(e));
      return false;
    }
  }

  /** 降级轮询（60s 一次全量增量同步；失败只留痕，不弹错）。 */
  private static startPolling(accountId: number, onProgress: SyncProgressHandler): void {
    JmailRepository.stopPolling(accountId);
    const timer = setInterval(() => {
      JmailRepository.syncAccount(accountId, onProgress).catch((err: Error) => {
        hilog.warn(0x0000, 'JmailRepository', 'idle polling sync failed: %{public}s', err.message);
      });
    }, IDLE_POLL_INTERVAL_MS);
    JmailRepository.idlePolling.set(accountId, timer);
  }

  private static stopPolling(accountId: number): void {
    const timer = JmailRepository.idlePolling.get(accountId);
    if (timer !== undefined) {
      clearInterval(timer);
      JmailRepository.idlePolling.delete(accountId);
    }
  }

  // ── 邮件操作 ──

  /** 位定义 jmail_model::msg_flags：SEEN=1（0x1）等；本地即时生效 + 服务端 STORE 回放。 */
  static async setMessageFlags(messageId: number, flags: number): Promise<void> {
    try {
      await jmail.setMessageFlags(messageId, flags);
    } catch (e) {
      throw wrapErr(e);
    }
  }

  static async moveMessage(messageId: number, targetFolderId: number): Promise<void> {
    try {
      await jmail.moveMessage(messageId, targetFolderId);
    } catch (e) {
      throw wrapErr(e);
    }
  }

  static async markFolderRead(folderId: number): Promise<MarkFolderReadDto> {
    try {
      const json = await jmail.markFolderRead(folderId);
      return JSON.parse(json) as object as MarkFolderReadDto;
    } catch (e) {
      throw wrapErr(e);
    }
  }

  // ── core-cap 26 项（M3-W4：按需正文 / 图片代理 / 备份恢复 / 导出 / 标签 / 稍后 / 冲突 / 身份 / 定时）──

  /** 按需取正文（header_only 补拉一次并落库）；返回 null = 邮件不存在。 */
  static async getMessageBody(messageId: number): Promise<MessageDto | null> {
    try {
      const json = await jmail.getMessageBody(messageId);
      const parsed: object = JSON.parse(json);
      if (parsed === null) {
        return null;
      }
      return parsed as MessageDto;
    } catch (e) {
      throw wrapErr(e);
    }
  }

  /** 图片代理（仅 http/https；≤10MB/15s）；返回 base64 字节串（不含 data: 前缀）。 */
  static async fetchRemoteImage(url: string): Promise<string> {
    try {
      return await jmail.fetchRemoteImage(url);
    } catch (e) {
      throw wrapErr(e);
    }
  }

  /** 备份到目录（生成 jmail-*.zip：db + blobs + manifest）；返回备份包路径。 */
  static async backup(dir: string): Promise<string> {
    try {
      return await jmail.backup(dir);
    } catch (e) {
      throw wrapErr(e);
    }
  }

  /** 从备份包恢复（同 schema 校验，失败自动回滚）；返回回执（rolledBack=true 即已回滚）。 */
  static async restore(zipPath: string): Promise<RestoreReportDto> {
    try {
      const json = await jmail.restore(zipPath);
      return JSON.parse(json) as object as RestoreReportDto;
    } catch (e) {
      throw wrapErr(e);
    }
  }

  /** 导出选中邮件为 EML（写到 dir）；返回写出的文件路径数组。 */
  static async exportEml(messageIds: number[], dir: string): Promise<string[]> {
    try {
      const json = await jmail.exportEml(JSON.stringify(messageIds), dir);
      return JSON.parse(json) as object as string[];
    } catch (e) {
      throw wrapErr(e);
    }
  }

  /** 导出文件夹为 MBOX；返回写出条数。 */
  static async exportMbox(folderId: number, path: string): Promise<number> {
    try {
      return await jmail.exportMbox(folderId, path);
    } catch (e) {
      throw wrapErr(e);
    }
  }

  // ── 标签 ──

  static async listLabels(accountId: number): Promise<LabelDto[]> {
    try {
      const json = await jmail.listLabels(accountId);
      return JSON.parse(json) as object as LabelDto[];
    } catch (e) {
      throw wrapErr(e);
    }
  }

  /** 新建标签（同名幂等）。 */
  static async createLabel(accountId: number, name: string, color?: string): Promise<LabelDto> {
    try {
      const json = await jmail.createLabel(accountId, name, color);
      return JSON.parse(json) as object as LabelDto;
    } catch (e) {
      throw wrapErr(e);
    }
  }

  /** 删除标签；返回清除的关联数。 */
  static async deleteLabel(labelId: number): Promise<number> {
    try {
      return await jmail.deleteLabel(labelId);
    } catch (e) {
      throw wrapErr(e);
    }
  }

  /** 整封覆写标签集（空数组 = 清空）；返回受影响行数。 */
  static async setMessageLabels(messageId: number, labelIds: number[]): Promise<number> {
    try {
      return await jmail.setMessageLabels(messageId, JSON.stringify(labelIds));
    } catch (e) {
      throw wrapErr(e);
    }
  }

  /** 某封邮件已挂的标签 id 列表。 */
  static async messageLabels(messageId: number): Promise<number[]> {
    try {
      const json = await jmail.messageLabels(messageId);
      return JSON.parse(json) as object as number[];
    } catch (e) {
      throw wrapErr(e);
    }
  }

  /** 按标签列邮件（MessageRecord[]）。 */
  static async listMessagesByLabel(labelId: number, offset: number, limit: number): Promise<MessageDto[]> {
    try {
      const json = await jmail.listMessagesByLabel(labelId, offset, limit);
      return JSON.parse(json) as object as MessageDto[];
    } catch (e) {
      throw wrapErr(e);
    }
  }

  // ── 稍后处理 ──

  /** 稍后处理（until = UTC epoch ms；到期前会话从列表隐藏）。 */
  static async snoozeThread(threadId: number, until: number): Promise<void> {
    try {
      await jmail.snoozeThread(threadId, until);
    } catch (e) {
      throw wrapErr(e);
    }
  }

  static async unsnoozeThread(threadId: number): Promise<void> {
    try {
      await jmail.unsnoozeThread(threadId);
    } catch (e) {
      throw wrapErr(e);
    }
  }

  static async listSnoozed(): Promise<SnoozeDto[]> {
    try {
      const json = await jmail.listSnoozed();
      return JSON.parse(json) as object as SnoozeDto[];
    } catch (e) {
      throw wrapErr(e);
    }
  }

  // ── 同步冲突 ──

  static async listConflicts(offset: number, limit: number): Promise<ConflictDto[]> {
    try {
      const json = await jmail.listConflicts(offset, limit);
      return JSON.parse(json) as object as ConflictDto[];
    } catch (e) {
      throw wrapErr(e);
    }
  }

  /** 冲突裁决：keepLocal=true 保本地（重推），false 保远端（丢弃本地意图）。 */
  static async resolveConflict(opId: number, keepLocal: boolean): Promise<boolean> {
    try {
      return await jmail.resolveConflict(opId, keepLocal);
    } catch (e) {
      throw wrapErr(e);
    }
  }

  // ── 发件身份 ──

  static async listIdentities(accountId: number): Promise<IdentityDto[]> {
    try {
      const json = await jmail.listIdentities(accountId);
      return JSON.parse(json) as object as IdentityDto[];
    } catch (e) {
      throw wrapErr(e);
    }
  }

  static async upsertIdentity(input: IdentityInput): Promise<IdentityDto> {
    try {
      const json = await jmail.upsertIdentity(JSON.stringify(input));
      return JSON.parse(json) as object as IdentityDto;
    } catch (e) {
      throw wrapErr(e);
    }
  }

  static async deleteIdentity(identityId: number): Promise<void> {
    try {
      await jmail.deleteIdentity(identityId);
    } catch (e) {
      throw wrapErr(e);
    }
  }

  // ── 定时发送 ──

  /** 定时发送（scheduledAt = UTC epoch ms）。 */
  static async scheduleSend(compose: ComposeInput, scheduledAt: number): Promise<SendReceiptDto> {
    try {
      const json = await jmail.scheduleSend(JSON.stringify(compose), scheduledAt);
      return JSON.parse(json) as object as SendReceiptDto;
    } catch (e) {
      throw wrapErr(e);
    }
  }

  /** 撤销定时（outbox id 优先，回退草稿 id）。 */
  static async cancelScheduled(draftId: number): Promise<boolean> {
    try {
      return await jmail.cancelScheduled(draftId);
    } catch (e) {
      throw wrapErr(e);
    }
  }

  static async listScheduled(): Promise<ScheduledDto[]> {
    try {
      const json = await jmail.listScheduled();
      return JSON.parse(json) as object as ScheduledDto[];
    } catch (e) {
      throw wrapErr(e);
    }
  }

  // ── 附件字节（阅读页下载/预览）──

  /** 附件字节直出（core 读 blob → base64；messageId 与 attachmentId 必须匹配）。 */
  static async getAttachment(messageId: number, attachmentId: number): Promise<AttachmentPayloadDto> {
    try {
      const json = await jmail.getAttachment(messageId, attachmentId);
      return JSON.parse(json) as object as AttachmentPayloadDto;
    } catch (e) {
      throw wrapErr(e);
    }
  }

  // ── 过滤规则 CRUD ──

  /** 规则清单（accountId 缺省 = 全局 + 各账号）。 */
  static async listRules(accountId: number | null): Promise<RuleDto[]> {
    try {
      const json = await jmail.listRules(accountId ?? undefined);
      return JSON.parse(json) as object as RuleDto[];
    } catch (e) {
      throw wrapErr(e);
    }
  }

  static async createRule(input: RuleInputDto): Promise<RuleDto> {
    try {
      const json = await jmail.createRule(JSON.stringify(input));
      return JSON.parse(json) as object as RuleDto;
    } catch (e) {
      throw wrapErr(e);
    }
  }

  static async updateRule(ruleId: number, input: RuleInputDto): Promise<RuleDto> {
    try {
      const json = await jmail.updateRule(ruleId, JSON.stringify(input));
      return JSON.parse(json) as object as RuleDto;
    } catch (e) {
      throw wrapErr(e);
    }
  }

  static async deleteRule(ruleId: number): Promise<void> {
    try {
      await jmail.deleteRule(ruleId);
    } catch (e) {
      throw wrapErr(e);
    }
  }

  /** 启用/停用规则（RuleInput 不含 enabled，启停只能走本接口）。 */
  static async setRuleEnabled(ruleId: number, enabled: boolean): Promise<boolean> {
    try {
      return await jmail.setRuleEnabled(ruleId, enabled);
    } catch (e) {
      throw wrapErr(e);
    }
  }
}

/** msg_flags 位常量（jmail_model::msg_flags 镜像；绑定面只传数值）。 */
export class MsgFlags {
  static readonly SEEN: number = 0x1;
  static readonly ANSWERED: number = 0x2;
  static readonly FLAGGED: number = 0x4;
  static readonly DELETED: number = 0x8;
  static readonly DRAFT: number = 0x10;
  static readonly RECENT: number = 0x20;
}
