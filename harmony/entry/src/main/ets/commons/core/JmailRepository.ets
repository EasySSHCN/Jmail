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

import {
  AccountConfigInput, AccountDto, AttachmentDto, ComposeInput, ConnectionTestDto, FolderDto,
  MarkFolderReadDto, MessageDto, SendReceiptDto, SyncEventDto, SyncReportDto, ThreadDto
} from './JmailDtos';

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
  testConnection(cfgJson: string, secret: string): Promise<string>;
  addAccount(cfgJson: string, secret: string): Promise<number>;
  listAccounts(): Promise<string>;
  listFolders(accountId: number): Promise<string>;
  listThreads(accountId: number, folderId?: number, offset?: number, limit?: number): Promise<string>;
  listThreadsCount(accountId: number, folderId?: number): Promise<number>;
  listThreadMessages(threadId: number, offset?: number, limit?: number): Promise<string>;
  getMessage(messageId: number): Promise<string>;
  searchThreads(query: string, offset?: number, limit?: number, accountId?: number): Promise<string>;
  searchThreadsCount(query: string, accountId?: number): Promise<number>;
  saveDraft(composeJson: string): Promise<number>;
  sendMail(composeJson: string, attachmentsJson?: string): Promise<string>;
  processOutbox(accountId: number, maxItems?: number): Promise<number>;
  syncAccount(accountId: number, callback: (progressJson: string) => void): Promise<string>;
  setMessageFlags(messageId: number, flags: number): Promise<string>;
  moveMessage(messageId: number, targetFolderId: number): Promise<string>;
  markFolderRead(folderId: number): Promise<string>;
  cancelSync(accountId: number): Promise<boolean>;
  isSyncing(accountId: number): Promise<boolean>;
  /** LB 探针线：NAPI 符号作用域取证 ROUND2（同步，verdict 代码 0~3）。 */
  jprobeRun(): number;
}

const jmail = jmailNative as Object as JmailNativeApi;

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

export type SyncProgressHandler = (ev: SyncEventDto) => void;

export class JmailRepository {
  private static initialized: boolean = false;
  private static initKind: string = '';
  /** 单飞：并发 init 只跑一次 so.init（EntryAbility 与页面 bootstrap 并发兜底）。 */
  private static initPromise: Promise<void> | null = null;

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
   * LB 探针线：ROUND2 NAPI 符号作用域取证（probe.c T0~T4，onWindowStageCreate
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

  static async deleteAccount(): Promise<void> {
    // 占位：删除通道 W3+（AccountDeleteReport 模式），内测四页不含
    throw new JmailError('删除账户通道随 W3+ 波次开放');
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

  // ── 撰写/发送 ──

  static async saveDraft(compose: ComposeInput): Promise<number> {
    try {
      return await jmail.saveDraft(JSON.stringify(compose));
    } catch (e) {
      throw wrapErr(e);
    }
  }

  /** 发送（attachments 为空走纯文本/HTML 通道；非空 multipart/mixed，R-085）。 */
  static async sendMail(compose: ComposeInput,
    attachments: AttachmentDto[] = []): Promise<SendReceiptDto> {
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
          // 进度事件解析失败不阻断同步主流程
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
