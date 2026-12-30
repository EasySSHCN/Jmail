// 全局状态（zustand，02 §2.2 选型）；actions 内只经 api/client 调门面，不触碰协议/SQL。
import { create } from "zustand";
import { listen } from "@tauri-apps/api/event";
import { api, fmtError, onMailAlertHidden, onSyncEvent } from "./api/client";
import { DEFAULT_TOOLBAR, MsgFlags, TOOLBAR_POOL } from "./api/types";
import { translate, type Lang } from "./i18n";
import { decodeImapUtf7 } from "./components/format";
import {
  normalizeCloseBehavior,
  readCloseBehaviorFromConfig,
  type CloseBehavior,
} from "./closeBehavior";
import { accountIdFromNotificationAction, MailNotifier } from "./mailNotify";
import {
  buildMailAlertPayload,
  MailAlertQueue,
  newMailIdsForAlert,
  type MailAlertMessage,
  type MailAlertOpenPayload,
} from "./mailAlert";
import {
  findInboxFolder,
  inboxUnreadTotal,
  parseFolderUnreadCounts,
  shouldShowTrayUnread,
  trayTooltip,
} from "./trayUnread";
import { applyArrivalEvent, clearArrivals, consumeArrival } from "./newArrival";
import { isDeviceNotFoundError } from "./deviceErrors";
import {
  clearReaderIfMessageDeleted,
  clearReaderPatch,
  reconcileReaderAfterList,
} from "./readerState";
import { rangeSelection, toggleSelection } from "./threadSelection";
import type {
  AccountIndexEntry,
  AppInfo,
  AttachmentDto,
  ComposeDto,
  DeviceRecord,
  FolderDto,
  MessageView,
  WinMoveAccepted,
  WinMoveAsyncEvent,
  OutboxItemDto,
  PgpKeyRecord,
  RuleInput,
  RuleRecord,
  SendReceiptDto,
  SyncAllStateDto,
  SyncEventDto,
  ThreadSummaryDto,
} from "./api/types";

export const PAGE = 50;
export const FREE_ACCOUNT_LIMIT = 5;
/** VIP 设备绑定上限（与 core VIP_DEVICE_LIMIT 一致的展示口径） */
export const VIP_DEVICE_LIMIT = 5;

export interface OutboxUiItem {
  outboxId: number;
  accountId: number;
  subject: string;
  state: SendReceiptDto["state"];
  detail: string;
  ts: number;
}

interface ErrState {
  user: string;
  tech: string;
}

/** 2026-12-27 相关改进：跨账号复制确认框待确认上下文（Sidebar drop → ConfirmDialog）。 */
export interface CrossCopyAsk {
  messageIds: number[];
  targetFolderId: number;
  sourceAccountId: number;
  targetAccountId: number;
  /** 账号显示名（displayName || email），用于确认正文/结果提示 */
  sourceLabel: string;
  targetLabel: string;
}

export interface ComposeInit {
  accountId: number;
  to: string[];
  subject: string;
  quote: string;
  /** 开发阶段 相关改进③：撰写场景（写邮件 = null；回复/转发 = 场景标记，弹窗据其显示
   *  「带原邮件附件」勾选——默认不带） */
  mode?: "reply" | "replyAll" | "forward" | null;
  /** 开发阶段 相关改进③：原邮件 rowid（带原附件时逐附件取字节用） */
  sourceMessageId?: number | null;
  /** 开发阶段 相关改进③：原邮件附件清单（勾选带入的候选集） */
  sourceAttachments?: AttachmentDto[];
}

interface Store {
  ready: boolean;
  view: "mail" | "settings" | "outbox";
  lang: Lang;
  theme: "light" | "dark";
  sidebarCollapsed: boolean;
  info: {
    dataDir: string;
    portable: boolean;
    dataMode: string;
    migratedFrom: string | null;
    dataNote: string | null;
    keystoreKind: string;
    apiVersion: string;
    schemaVersion: number;
  } | null;
  /** 迁移提示（相关改进）：迁移完成后的会话内提示 */
  migratedNoticeSeen: boolean;

  /** 工具栏可见有序按钮（相关改进；持久化 data\ui-config.json） */
  toolbar: string[];
  /** 列表滚动位置（相关改进：设置页返回保持） */
  listScrollTop: number;
  /** 开发阶段 相关改进：附件分页每页条数（10/20/50；ui-config.json 记忆，缺省 10） */
  attPerPage: number;

  /** 开发阶段 相关改进：左栏宽度（ui-config 记忆，拖拽调宽） */
  sidebarWidth: number;
  /** 开发阶段 相关改进：账号手风琴展开态（null = 全收起；默认首账号）
   *  2026-12-27 相关改进：旧单值字段保留为兼容镜像（最近展开账户），
   *  多账户手风琴真源为 expandedAccountIds。 */
  expandedAccountId: number | null;
  /** 2026-12-27 相关改进：多账户手风琴展开集（可同时展开多个账户；顺序=展开顺序） */
  expandedAccountIds: number[];
  /** 2026-12-27 相关改进：各账户文件夹缓存（侧栏手风琴按账户渲染的数据源；
   *  选中账户的 folders 仍与 accountFolders[selectedAccountId] 同步） */
  accountFolders: Record<number, FolderDto[]>;

  /** 开发阶段 相关改进：界面布局三模式（right 默认 / bottom / list 仅列表；ui-config 记忆） */
  readerLayout: "right" | "bottom" | "list";
  /** 开发阶段 相关改进：内容区收起态（边缘条点击切换；ui-config 记忆） */
  readerCollapsed: boolean;
  /** 开发阶段 相关改进：右侧模式内容区宽度（ui-config 记忆） */
  readerWidth: number;
  /** 开发阶段 相关改进：底部模式内容区高度（ui-config 记忆） */
  readerHeight: number;

  /** 开发阶段 相关改进：邮件列表多选集（threadId 有序数组，Shift 区间锚点用） */
  multiSelectedIds: number[];
  /** 开发阶段 相关改进：批量删除确认框（N 封） */
  batchDeleteAsk: boolean;
  /** 开发阶段 相关改进：标记垃圾转移确认（单封/批量；确认后 flags+MOVE 垃圾夹） */
  junkAsk: boolean;
  /** 开发阶段 相关改进：非垃圾移回收件箱确认 */
  unjunkAsk: boolean;
  /** 开发阶段 相关改进：多选转移确认（MoveDialog 目标选择；mode=move|copy） */
  moveAsk: boolean;
  moveAskMode: "move" | "copy";
  /** P0 2026-12-22：右键「转移到/复制到」所指行 threadId（junkAskThreadId 先例）；
   *  行未打开态 s.message==null 时渲染门与 runMoveAsk 依赖它放行/取目标。 */
  moveAskThreadId: number | null;
  /** 开发阶段 相关改进：拖拽多选到文件夹确认（drop 目标夹） */
  dropAskTarget: number | null;
  /** 2026-12-27 相关改进：跨账号拖拽复制确认框上下文（IMAP 目标；确认后才复制） */
  crossCopyAsk: CrossCopyAsk | null;
  /** 2026-12-27 相关改进：已处理的 win-move-async-result batchId（事件按 batchId 去重） */
  winMoveHandledBatchIds: string[];
  /** 开发阶段 相关改进：列表列宽（from/time/size px；主题列 1fr 不记忆；ui-config 记忆） */
  threadColWidths: { from: number; time: number; size: number };
  /** 开发阶段 相关改进：摘要显示开关（按账号；默认关=不显示列表摘要；ui-config 记忆） */
  summaryOn: Record<number, boolean>;
  setSummaryOn(accountId: number, on: boolean): Promise<void>;
  /** 开发阶段 相关改进：升级复查时长（小时数；默认 24=1 天；ui-config 记忆） */
  updateCheckIntervalHours: number;
  setUpdateCheckIntervalHours(h: number): Promise<void>;
  /** 相关改进⑯：复查时长五字段（时[0/6/12]/天/周/月/年；默认 0/1/0/0/0；
   *  ui-config 记忆；探测周期 = 非零项换算求和小数派生 updateCheckIntervalHours） */
  updateCheckUnits: { hour: number; day: number; week: number; month: number; year: number };
  setUpdateCheckIntervalUnits(u: { hour: number; day: number; week: number; month: number; year: number }): Promise<void>;

  /** VIP：当前生效的账户上限（-1 = 不限）。启动 / 激活 / 解除后刷新；
   *  权威拦截仍在 core `add_account`（effective_account_limit），UI 只做前置提示。 */
  effectiveLimit: number;
  /** VIP：从 core 拉一次许可状态对应的账户上限（失败静默降级为免费档）。 */
  refreshVipState(): Promise<void>;

  accounts: AccountIndexEntry[];
  selectedAccountId: number | null; // null = 聚合收件箱
  folders: FolderDto[];
  selectedFolderId: number | null;

  threads: ThreadSummaryDto[];
  threadsLoading: boolean;
  threadsDone: boolean;
  searchQuery: string;
  searchActive: boolean;
  /** 开发阶段 相关改进：列表分页（0-based 当前页 / 每页条数 20/50/100 / 总数；分页替换触底加载） */
  threadPage: number;
  threadPerPage: number;
  threadsTotal: number;

  selectedThreadId: number | null;
  message: MessageView | null;
  messageLoading: boolean;
  readSet: Record<number, true>;
  /** 开发阶段①：各文件夹未读数投影（folderId → unread；Sidebar 红底白字徽章） */
  folderUnread: Record<number, number>;
  rawView: boolean;
  /** 开发阶段 P1-⑥：「始终以纯文本阅读」（ui-config 持久化；ON = 阅读窗恒纯文本三态首态） */
  plainTextRead: boolean;
  /** 相关改进⑫：「阅读后立即标记为已读」真开关（ui-config 持久化；默认开） */
  markReadOnOpen: boolean;
  setMarkReadOnOpen(v: boolean): Promise<void>;
  /** 相关改进「会话聚合开关」（ui-config 持久化；**默认关=逐封平铺**）：
   *  ON = 会话线程聚合（同主题同人归并一行，现行为）；OFF = 每封邮件独立一行。
   *  区别于「邮件聚合显示」账户层开关（聚合收件箱 vs 逐账户视图，相关改进 原口径独立保留）。 */
  threadGroupOn: boolean;
  setThreadGroupOn(v: boolean): Promise<void>;
  /** 相关改进（评审细化）：按邮件记忆的「显示 HTML」确认态（会话内存级，不全局） */
  htmlAllowedByMsg: Record<number, true>;
  /** 相关改进：下载中附件 id 集合（按钮进度态） */
  downloadingAtts: Record<number, true>;
  /** 相关改进：自动附件获取已尝试集合（防 StrictMode 双挂载重复联网） */
  attAutoTried: Record<number, true>;

  syncActive: boolean;
  syncStatus: string;
  syncEvents: SyncEventDto[];
  offlineHintSeen: boolean;
  /** 开发阶段 相关改进：同步状态人话分层（状态栏渲染；明细进悬停） */
  syncHuman: {
    kind: "idle" | "connecting" | "folder" | "done" | "failed" | "cancelled";
    folder: string | null;
    pulled: number;
    detail: string;
    accountId: number | null;
  };
  /** 2026-12-18：新邮件计数（与气泡同源：MailNotifier.snapshot().total；状态栏消费） */
  newMailCount: number;
  /** 2026-12-26：托盘未读合计（最近一次回读结果；浮动提醒 payload.totalUnread 来源） */
  trayUnreadCount: number;
  /** 2026-12-26：回读全部账号收件箱未读并刷新托盘图标/tooltip（相关改进） */
  refreshTrayUnread(): Promise<void>;
  /** 2026-12-26：主窗收到 `mail-alert-open` 后定位账号/文件夹/会话（或平铺邮件） */
  openMailFromAlert(target: MailAlertOpenPayload): Promise<void>;
  /** 相关改进：本次同步「新到达」message rowid 集合（sync-all-state done
   *  事件 newMailIds 注入；进入阅读单个消退、切换文件夹/账号全部消退；
   *  ThreadList 行判定 lastMessageId ∈ 集合 → new-arrival 标记） */
  newArrivedIds: number[];

  outbox: OutboxUiItem[];
  composeOpen: boolean;
  composeInit: ComposeInit | null;
  wizardOpen: boolean;
  err: ErrState | null;
  toast: string | null;
  /** P0 R2 热修（2026-12-22）：toast 插值变量（i18n translate vars）——
   *  服务器错误文本透传进 folder.movePartialDetail / toast.movePartialDetail。 */
  toastVars: Record<string, string> | null;

  init(): Promise<void>;
  setLang(l: Lang): void;
  setTheme(t: "light" | "dark"): void;
  toggleSidebar(): void;
  setView(v: "mail" | "settings" | "outbox"): void;
  selectAccount(id: number | null): Promise<void>;
  selectFolder(id: number | null): Promise<void>;
  loadThreads(reset: boolean): Promise<void>;
  setSearch(q: string): Promise<void>;
  openThread(t: ThreadSummaryDto): Promise<void>;
  closeMessage(): void;
  setRawView(v: boolean): void;
  /** 开发阶段 P1-⑥：「始终以纯文本阅读」开关（立即生效 + ui-config 记忆） */
  setPlainTextRead(v: boolean): Promise<void>;
  /** 相关改进（评审细化）：确认「仍要显示 HTML」（按邮件记忆） */
  allowHtml(messageId: number): void;
  /** 相关改进：下载附件（对话框 → 门面按需拉取 → toast 完成/报错） */
  downloadAttachment(messageId: number, attachmentId: number, filename: string): Promise<void>;
  /** 相关改进：附件清单获取（silent=true 自动路径：失败静默返回 null，由调用方落离线态） */
  refreshAttachments(messageId: number, silent?: boolean): Promise<AttachmentDto[] | null>;
  /** 相关改进：标记自动获取已尝试（会话内存级，按邮件一次） */
  markAttAutoTried(messageId: number): void;
  syncAccount(id: number): Promise<void>;
  openCompose(init?: ComposeInit): void;
  closeCompose(): void;
  openWizard(): void;
  closeWizard(): void;
  sendMail(dto: ComposeDto, subject: string): Promise<SendReceiptDto | null>;
  retryOutbox(accountId: number): Promise<void>;
  setComposeTo(init: ComposeInit): void;
  /** 2026-12-30 R8：durationMs 可选——移动回滚成功提示用 10s 自动消失，替代常驻模态。 */
  showToast(msg: string, vars?: Record<string, string>, durationMs?: number): void;
  showError(e: unknown): void;
  clearError(): void;
  refreshAccounts(): Promise<void>;
  /** 开发阶段 相关改进：同 specialUse 多夹 UI 归一化（渲染单行单选） */
  normalizeFolders(folders: FolderDto[]): FolderDto[];
  /** 相关改进：应用工具栏配置（立即生效 + 落盘 data\ui-config.json） */
  applyToolbar(buttons: string[]): Promise<void>;
  resetToolbar(): Promise<void>;
  /** 开发阶段 相关改进：设置附件分页每页条数（立即生效 + ui-config.json 记忆） */
  setAttPerPage(n: number): Promise<void>;
  /** 开发阶段 相关改进：ui-config 局部补丁（读-改-写，保留既有字段） */
  saveUiPatch(patch: Record<string, unknown>): Promise<void>;
  /** 开发阶段 相关改进：账号手风琴展开/收起（点击账号行；同时选中该账号） */
  toggleAccountExpanded(id: number): Promise<void>;
  /** 开发阶段 相关改进：列表多选（Ctrl 点选 toggle / Shift 区间 / plain 清除） */
  multiSelect(threadId: number, mode: "toggle" | "range" | "reset"): void;
  /** Windows 0.8.21（相关改进）：多选点击分派兼容包装（供 ThreadList 使用）。
   *  shift → 基于 orderedIds（默认当前可见 threads 顺序）的锚点区间；ctrl/plain → toggle。 */
  toggleMultiSelectAt(
    id: number,
    opts?: { shift?: boolean; ctrl?: boolean; orderedIds?: number[] },
  ): void;
  clearMultiSelect(): void;
  /** 开发阶段 相关改进：Shift 锚点持久化（Ctrl/plain 更新锚点；Shift 区间始终从锚点展开） */
  shiftAnchor: number | null;
  /** 开发阶段 相关改进：转移/复制确认（MoveDialog；mode=move|copy；多选态批量） */
  setMoveAsk(v: boolean, mode?: "move" | "copy", threadId?: number | null): void;
  /** 开发阶段 相关改进：MoveDialog 确认执行（move/copy 按 mode；单封/批量统一） */
  runMoveAsk(targetFolderId: number): Promise<void>;
  /** 开发阶段 相关改进：拖拽多选到文件夹确认开关 */
  setDropAskTarget(folderId: number | null): void;
  /** 2026-12-27 相关改进：侧栏文件夹 drop 统一路由（同账号→移动；跨账号 IMAP→确认复制；POP 拒绝） */
  dropThreadsToFolder(threadIds: number[], targetFolderId: number): Promise<void>;
  /** 取消跨账号复制确认（不执行 copy） */
  cancelCrossCopy(): void;
  /** 确认后执行跨账号复制（copied/skipped/failed 结果处理 + 刷新目标账号） */
  runCrossCopy(): Promise<void>;
  /** 2026-12-27 相关改进：处理后台异步移动失败事件（按 batchId 去重；展示 message + 刷新本地视图） */
  handleWinMoveAsyncResult(ev: WinMoveAsyncEvent): Promise<void>;
  /** 开发阶段 相关改进：垃圾/非垃圾确认开关 + 执行（flags+MOVE；多选批量）。
   *  相关改进⑧：可透传右键所指 threadId——确认框作用于所指行而非当前打开件。 */
  setJunkAsk(v: "junk" | "unjunk" | null, threadId?: number | null): void;
  junkAskKind: "junk" | "unjunk" | null;
  /** 相关改进⑧：右键菜单所指会话（null = 非右键入口） */
  junkAskThreadId: number | null;
  runJunkMove(): Promise<void>;
  moveMessageTo(targetFolderId: number): Promise<void>;  /** 开发阶段 相关改进：批量转移（多选垃圾/非垃圾对称入口；逐封 move_message） */
  moveSelectedTo(targetFolderId: number): Promise<void>;
  /** Windows 0.8.21（相关改进）：多选/拖拽批量移动到文件夹（单次批量 IPC）。
   *  失败项保留选中并 toast；成功项移出列表并刷新；仅当前打开详情在成功集时关闭。 */
  moveThreadsTo(threadIds: number[], targetFolderId: number): Promise<void>;
  /** 开发阶段 相关改进：标记（flags 增删位；set_message_flags sync_op 链） */
  markFlag(messageId: number, bit: number, on: boolean): Promise<void>;
  /** 开发阶段 相关改进：批量标记（多选集逐封） */
  markSelectedFlag(bit: number, on: boolean): Promise<void>;
  /** 开发阶段 相关改进 G5：按邮件记忆的 HTML 许可（allowHtml 置位/disallowHtml 撤销） */
  allowHtml(messageId: number): void;
  disallowHtml(messageId: number): void;
  /** 开发阶段 相关改进：批量软删确认（多选集非空）——循环 set_message_flags 既有口径 */
  batchDeleteSelected(): Promise<void>;
  setBatchDeleteAsk(v: boolean): void;
  /** 开发阶段 相关改进：列表翻页（清空多选集——跨页多选不保留，规范口径） */
  setThreadPage(p: number): Promise<void>;
  /** 开发阶段 相关改进：每页条数（20/50/100 记忆 ui-config + 重置第一页） */
  setThreadPerPage(n: number): Promise<void>;
  /** 相关改进：设置页返回前保存列表滚动位置 */
  saveListScroll(top: number): void;
  /** 相关改进：删除/标记垃圾（开发阶段 set_message_flags 同模式：本地即时 + sync_op 入队；服务端回放 开发阶段） */
  markMessage(messageId: number, addBits: number, toastKey: string): Promise<void>;
  /** 相关改进：任意邮件软删（右键菜单口径：set_message_flags | DELETED，sync_op 入队） */
  deleteMessageById(messageId: number, curFlags: number, toastKey: string): Promise<void>;
  /** 相关改进：收取全部（逐账户顺序同步） */
  syncAllAccounts(): Promise<void>;

  /** 开发阶段 开发阶段#3：发件箱独立页状态（分页 20/页；相关改进 口径同列表分页） */
  outboxItems: OutboxItemDto[];
  outboxPage: number;
  outboxTotal: number;
  outboxLoading: boolean;
  /** 开发阶段 开发阶段#2：凭据模式（windows-dpapi / portable-master-password / ephemeral） */
  masterMode: string;
  loadOutbox(reset: boolean): Promise<void>;
  setOutboxPage(p: number): Promise<void>;
  retryOutboxItem(outboxId: number): Promise<void>;
  cancelOutboxItem(outboxId: number): Promise<void>;
  /** 开发阶段 开发阶段#2：主密码模式刷新（设置页卡片数据面） */
  refreshMasterMode(): Promise<void>;
  /** 开发阶段 开发阶段#4：远程图片发件域白名单（默认阻断 + 白名单自动加载，07 §13） */
  imgDomains: string[];
  allowSenderDomain(domain: string): Promise<void>;
  senderDomainAllowed(domain: string): boolean;

  /** 开发阶段 接线（相关改进 P1②）：过滤规则（core 门面五用例；rules_* invoke） */
  rules: RuleRecord[];
  rulesLoading: boolean;
  loadRules(): Promise<void>;
  addRule(input: RuleInput): Promise<RuleRecord | null>;
  updateRule(ruleId: number, input: RuleInput): Promise<RuleRecord | null>;
  removeRule(ruleId: number): Promise<void>;
  toggleRule(ruleId: number, enabled: boolean): Promise<void>;
  /** 开发阶段 接线（相关改进 P3⑦）：PGP 管理页数据面 */
  pgpKeys: PgpKeyRecord[];
  loadPgpKeys(): Promise<void>;
  /** 开发阶段 接线（相关改进 P3⑨）：设备管理页数据面 */
  devices: DeviceRecord[];
  devicesLoading: boolean;
  /** P0：设备记录不存在（not found: device ...）时降级为空态+重新登记引导，不弹错误框 */
  devicesUnregistered: boolean;
  loadDevices(accountId: number, register: boolean): Promise<void>;
  deactivateDevice(deviceId: string): Promise<void>;
  /** 开发阶段 相关改进：智能通知开关（默认开；ui-config notifyOn 持久化） */
  notifyOn: boolean;
  setNotifyOn(v: boolean): Promise<void>;
  /** 2026-12-17 项目负责人：关闭主窗口行为三态（ui-config closeBehavior；缺省 ask） */
  closeBehavior: CloseBehavior;
  /** 对话框选择与设置页三态共用：立即生效并写 ui-config 记忆 */
  setCloseBehavior(v: CloseBehavior): Promise<void>;
}

let toastTimer: ReturnType<typeof setTimeout> | null = null;
/** 开发阶段 相关改进：列表加载序列号令牌——新请求令旧响应作废（修
 * threadsLoading 早退竞态：快速切账号/翻页时旧慢响应覆盖新账号数据）。 */
let loadSeq = 0;
/** Windows 阅读区残留修复（2026-12-24）：打开邮件请求令牌——切夹/切户/关闭/删除/
 *  重新点击/列表对账清空时递增，使在途 getMessage 的迟到响应作废，不得回填阅读区。 */
let readerSeq = 0;
/** Windows 0.8.21：批量移动单飞行守卫（同一次拖拽/重复触发不并发发两批）。 */
let moveBatchInFlight = false;

/** P0 R2 热修（2026-12-22）：服务器/core 错误文本透传前的截断（toast 单行限宽；
 *  只保留首个换行前内容，避免多行错误撑爆 toast）。 */
function clipErr(e: string): string {
  const first = String(e).split(/\r?\n/)[0] ?? "";
  return first.length > 160 ? `${first.slice(0, 160)}…` : first;
}

/** 批量移动多选 prune（与 threadSelection.pruneSelection 等价：剔除不可见、按可见顺序去重）。 */
function pruneVisibleSelection(selected: number[], visibleIds: number[]): number[] {
  if (selected.length === 0) return selected;
  const want = new Set(selected);
  const seen = new Set<number>();
  const out: number[] = [];
  for (const id of visibleIds) {
    if (want.has(id) && !seen.has(id)) {
      seen.add(id);
      out.push(id);
    }
  }
  return out;
}
/** F8（相关改进⑫）：本轮收取失败摘要——sync-all-state failed 事件累计（监听即时
 * 浮出状态条原文），收尾消费：有失败则拦截「收取完成」假成功文案并 showError。 */
let pendingSyncFailed = "";

/** 开发阶段 任务2：托盘失败气泡通知（tauri-plugin-notification）——主窗隐藏态
 * （托盘驻留/X 关闭=隐藏）收取失败时系统通知浮出错误摘要（截断 120 字符）。
 * 权限就绪即发（Windows 无预授权流程，requestPermission 仅兜底）；标题静态
 * 中文（三语键后续波次接），失败信息本体仍走应用内链路（状态条 + showError
 * 照常）——通知=系统级增强通道，仅隐藏态发保证可见态不双弹。
 * 可见性判定走壳侧 Window.isVisible()：v3 自测实证（selftest-w41-v3.log）
 * WebView2 的 document.visibilityState 在壳窗隐藏后仍为 "visible"——wry 隐藏
 * 只藏 HWND 不同步 WebView2 Controller.IsVisible，托盘模式 document.hidden
 * 恒 false（通知永不触发的真 bug 面），故必须以壳侧窗口状态为真值。 */
async function notifySyncFailure(msg: string): Promise<void> {
  try {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    if (await getCurrentWindow().isVisible()) return; // 可见态：只走应用内浮出
    const { isPermissionGranted, requestPermission, sendNotification } =
      await import("@tauri-apps/plugin-notification");
    let granted = await isPermissionGranted();
    if (!granted) granted = (await requestPermission()) === "granted";
    if (granted) {
      sendNotification({ title: "Jmail 收取失败", body: msg.slice(0, 120) });
    }
  } catch {
    /* 通知不可用（非 Tauri 环境/权限拒绝）：静默——增强通道不打扰主链路 */
  }
}

// ── 2026-12-26 托盘未读态：回读 core 未读投影 → 图标/tooltip（相关改进）──────
let trayRefreshTimer: ReturnType<typeof setTimeout> | null = null;
let trayRefreshDirty = false;
let trayRefreshRunning: Promise<void> | null = null;
let appVersionCache: string | null = null;

async function appVersionSafe(): Promise<string> {
  if (appVersionCache != null) return appVersionCache;
  try {
    const v = await api.appVersion();
    appVersionCache = typeof v === "string" ? v : "";
  } catch {
    appVersionCache = "";
  }
  return appVersionCache;
}

/** 回读全部账号 folders + folder_unread_counts 本地求和；任一账号读取失败保持现态（不误清零） */
async function applyTrayUnreadFromCore(): Promise<void> {
  const accounts = useStore.getState().accounts;
  const foldersByAccount: Record<number, FolderDto[]> = {};
  const unreadByAccount: Record<number, Record<number, number>> = {};
  for (const acc of accounts) {
    try {
      const [folders, countsJson] = await Promise.all([
        api.listFolders(acc.id),
        api.folderUnreadCounts(acc.id),
      ]);
      if (!Array.isArray(folders) || typeof countsJson !== "string") return;
      foldersByAccount[acc.id] = folders;
      unreadByAccount[acc.id] = parseFolderUnreadCounts(countsJson);
    } catch (e) {
      // 保守失败：任一账号回读失败跳过本次写回（避免把其它账号未读误清零）
      console.error("[jmail] tray unread refresh read failed", acc.id, e);
      return;
    }
  }
  const version = await appVersionSafe();
  const cur = useStore.getState();
  // 期间账号集合发生变化 → 以最新账号重跑一轮（状态类结论必须最终回读）
  if (
    cur.accounts.length !== accounts.length ||
    cur.accounts.some((acc, i) => acc.id !== accounts[i]?.id)
  ) {
    trayRefreshDirty = true;
    return;
  }
  // 重复收件箱口径与 normalizeFolders 对齐：同 specialUse 取首个 / 当前选中优先
  const total = inboxUnreadTotal(accounts, foldersByAccount, unreadByAccount, cur.selectedFolderId);
  const tooltip = trayTooltip(cur.lang, total, version);
  useStore.setState({ trayUnreadCount: total });
  await api.setTrayUnreadState(shouldShowTrayUnread(total), tooltip);
}

async function runTrayUnreadRefresh(): Promise<void> {
  if (trayRefreshRunning) {
    trayRefreshDirty = true;
    return trayRefreshRunning;
  }
  trayRefreshRunning = (async () => {
    try {
      await applyTrayUnreadFromCore();
    } catch (e) {
      console.error("[jmail] tray unread refresh failed", e);
    }
  })().finally(() => {
    trayRefreshRunning = null;
    if (trayRefreshDirty) {
      trayRefreshDirty = false;
      void runTrayUnreadRefresh();
    }
  });
  return trayRefreshRunning;
}

/** 变更后 debounce 刷新（150ms）；真正的状态以回读结果为准 */
function scheduleTrayUnreadRefresh(delayMs = 150): void {
  if (trayRefreshTimer != null) clearTimeout(trayRefreshTimer);
  trayRefreshTimer = setTimeout(() => {
    trayRefreshTimer = null;
    void runTrayUnreadRefresh();
  }, Math.max(0, delayMs));
}

// ── 2026-12-26 新邮件浮动提醒队列（相关改进）─────────────────────────────
/** 为一批 newMailIds 取最新 1–3 封详情，其余只作“另有 N 封”计数；入队由队列做 800ms 合并 */
async function queueNewMailAlerts(
  accountId: number,
  email: string,
  ids: number[],
  arrivedAt?: number,
): Promise<void> {
  if (ids.length === 0) return;
  const accountEmail =
    email || translate(useStore.getState().lang, "mailAlert.fallbackAccount", { id: accountId });
  const messages: MailAlertMessage[] = ids.map((id) => ({
    messageId: id,
    accountId,
    folderId: null,
    threadId: null,
    accountEmail,
    sender: "",
    subject: "",
    receivedAt: 0,
  }));
  const byId = new Map(messages.map((m) => [m.messageId, m]));
  // 壳侧 newMailIds 按到达顺序聚合；取末 3 封读详情（最新 1 封作主题，其余计入“另有”）
  const latest = ids.slice(-3);
  const fetched = await Promise.all(
    latest.map((id) => api.getMessage(id).catch(() => null)),
  );
  for (const mv of fetched) {
    const rec = mv?.record;
    if (!rec) continue;
    const item = byId.get(rec.id);
    if (!item) continue;
    item.accountId = rec.accountId;
    item.folderId = rec.folderId ?? null;
    item.threadId = null;
    item.sender = rec.fromText ?? "";
    item.subject = rec.subject ?? "";
    item.receivedAt = Number.isFinite(rec.receivedAt) ? rec.receivedAt : rec.sentAt ?? 0;
    const acc = useStore.getState().accounts.find((a) => a.id === rec.accountId);
    if (acc?.email) item.accountEmail = acc.email;
  }
  // 通知关：不入队（开关在 await 期间被关掉时也在此拦截）
  if (!useStore.getState().notifyOn) return;
  mailAlertQueue.enqueue(messages, { arrivedAt });
}

const mailAlertQueue = new MailAlertQueue({
  mergeMs: 800,
  maxBatches: 3,
  isEnabled: () => useStore.getState().notifyOn,
  buildPayload: (batch) => {
    const s = useStore.getState();
    return buildMailAlertPayload(batch.display, {
      extraCount: batch.extraCount,
      totalUnread: s.trayUnreadCount,
      lang: s.lang,
      theme: s.theme,
    });
  },
  // 显示阶段只经 Rust show_mail_alert_window（NOACTIVATE，不抢焦点）
  show: async (payload) => {
    await api.showMailAlertWindow(payload);
  },
  // 仅显示失败才回退同一条系统通知（同批只触发一次，避免重复）
  onShowFailed: (payload, batch, error) => {
    console.error("[jmail] mail alert window show failed; fallback to system notification", error);
    const lang = useStore.getState().lang;
    const more =
      batch.extraCount > 0
        ? ` · ${translate(lang, "mailAlert.more", { n: batch.extraCount })}`
        : "";
    const body = `${payload.sender}${payload.subject ? ` · ${payload.subject}` : ""}${more}`;
    showNewMailNotification(
      payload.accountEmail || translate(lang, "mailAlert.title"),
      body.slice(0, 200),
      payload.accountId,
    );
  },
});

// r6i-7 r5 RCA（相关验证记录）：
// 提醒窗 hide 完成（壳侧 mail_alert_hide）→ emit `mail-alert-hidden` → 事件驱动推进
// 队列。原 6300ms 定时推进以「show 命令 resolve」为锚，而提醒窗 hide 以「渲染完成」
// 为锚（+6220ms 链）——设备实测渲染延迟 ~100ms 级 > 80ms 余量，定时器先到时下一批
// show() 会 clearTimers() 取消上一条 hide ⇒ 两条提醒可见期无缝拼接（r5 实测单段
// 12501ms=2×6250，ALERT_COUNT 3≠4）。事件回执后 hide 必然先于下一批 show；6300ms
// 定时器保留为回执丢失时的兜底（completeActive 幂等，双到无害）。
void onMailAlertHidden(() => {
  mailAlertQueue.completeActive();
}).catch(() => {
  /* 非 Tauri 环境（纯浏览器 dev）静默 */
});

/** 开发阶段 附带⑨：ui-config 补丁串行队列——saveUiPatch 为读-改-写整份文件，
 * 并发调用（如列表分隔线拖拽 mouseup 落盘与双击适宽落盘背靠背）以「最后写者
 * 胜」覆盖整份文件，先写补丁被吞（C3 双击适宽值 257 被拖拽值 240 覆盖复现）。
 * 队列化后补丁按调用顺序落盘，竞态根除。 */
let uiPatchQueue: Promise<void> = Promise.resolve();

/** 2026-12-18：新邮件系统通知发射（tauri-plugin-notification）。
 * 根因（0.8.16 Windows 测试机 实测）：window.Notification 已被 tauri-plugin-notification 的注入
 * shim 接管——shim 只把 title/body 转发给 plugin:notification|notify，构造参数里的
 * onclick 不入参、不会被调用；点击事件只能经插件的 actionPerformed（onAction）取回。
 * 故这里显式 sendNotification({ id: accountId, ... })，点击由
 * bindNewMailNotificationActions 按通知 id 回定位账号。 */
function showNewMailNotification(title: string, body: string, accountId: number): void {
  void (async () => {
    try {
      const { isPermissionGranted, requestPermission, sendNotification } =
        await import("@tauri-apps/plugin-notification");
      let granted = await isPermissionGranted();
      if (!granted) granted = (await requestPermission()) === "granted";
      if (!granted) return;
      // 通知 id = 账号 id（ActionPerformed.notification.id 回传，点击定位的映射键）
      sendNotification({ id: accountId, title, body });
    } catch {
      /* 通知不可用（非 Tauri 环境/权限拒绝）：静默——增强通道不打扰主链路 */
    }
  })();
}

/** 2026-12-18：系统通知点击 → 定位该账号收件箱。
 * 必须先于任何通知注册：插件 show 时按 has_listeners() 决定是否跟踪点击响应，
 * 无监听者时 Windows 不回报 actionPerformed（0.8.16 点击无反应的直接原因）。 */
let notifyActionBound = false;
async function bindNewMailNotificationActions(): Promise<void> {
  if (notifyActionBound) return;
  notifyActionBound = true;
  try {
    const { onAction } = await import("@tauri-apps/plugin-notification");
    await onAction((ev) => {
      const accountId = accountIdFromNotificationAction(ev);
      if (accountId != null) activateAccountInbox(accountId);
    });
  } catch {
    notifyActionBound = false; // 非 Tauri 环境/失败：允许下次 init 重试
  }
}

/** 2026-12-17 项目负责人：通知点击定位——聚焦主窗（壳侧 focus_main_window 命令：show +
 * unminimize + set_focus + Windows 前台加固；core:window:default 不含这些权限，
 * 必须走壳命令）+ 切回邮件页 + selectAccount（既有能力：选中账号并锚定收件箱 INBOX）。 */
function activateAccountInbox(accountId: number): void {
  const s = useStore.getState();
  s.setView("mail");
  void api.focusMainWindow().catch(() => {
    /* 非 Tauri 环境 */
  });
  void s.selectAccount(accountId);
}

/** 2026-12-17 项目负责人：新邮件通知聚合器（按账号+同轮合并+冷却控频+智能通知开关）。
 * 事件源仍是壳侧 sync-all-state 的 done.pulledNew（权威值）；开关/语言实时读 store。
 * 2026-12-18：onChange 把同一套聚合快照写进 store.newMailCount → 状态栏与气泡同源。 */
const mailNotifier = new MailNotifier({
  isEnabled: () => useStore.getState().notifyOn,
  format: (email, count) => ({
    title: email,
    body: translate(useStore.getState().lang, "notify.newMail", { n: count }),
  }),
  // 2026-12-26：新邮件不再走系统通知（仅浮动提醒）；此处只保留状态栏计数。
  // 系统通知仅用于收取失败，或提醒窗显示失败时由 mailAlertQueue.onShowFailed 回退同一条。
  show: () => {
    /* 计数通道：不发射系统通知 */
  },
  onChange: (snap) => {
    useStore.setState({ newMailCount: snap.total });
  },
});

/** 2026-12-27 相关改进：多账户手风琴展开集补丁。
 *  保留展开顺序（末尾=最近展开）；expandedAccountId 为最近展开账户的兼容镜像。 */
function expandedAccountsPatch(ids: number[]): {
  expandedAccountIds: number[];
  expandedAccountId: number | null;
} {
  const uniq: number[] = [];
  for (const id of ids) {
    if (Number.isFinite(id) && !uniq.includes(id)) uniq.push(id);
  }
  return {
    expandedAccountIds: uniq,
    expandedAccountId: uniq.length > 0 ? uniq[uniq.length - 1] : null,
  };
}

/** 2026-12-27 相关改进：按 id 查文件夹——先当前选中账户 folders，
 *  再查各账户展开缓存（手风琴多账户：点其它账户的文件夹也必须能定位归属账号）。 */
function findFolderInState(
  st: { folders: FolderDto[]; accountFolders: Record<number, FolderDto[]> },
  id: number,
): FolderDto | undefined {
  const direct = st.folders.find((f) => f.id === id);
  if (direct) return direct;
  for (const list of Object.values(st.accountFolders)) {
    const f = list.find((x) => x.id === id);
    if (f) return f;
  }
  return undefined;
}

/** 2026-12-27 相关改进：文件夹未读投影按账户合并（不再整表覆盖），
 *  多账户同时展开时各账户徽章互不清零。 */
function mergeFolderUnread(
  prev: Record<number, number>,
  rows: Array<{ folderId: number; unread: number }>,
): Record<number, number> {
  const out: Record<number, number> = { ...prev };
  for (const r of rows) out[r.folderId] = r.unread;
  return out;
}

/** 2026-12-27 相关改进：一次用户移动操作一个幂等 requestId。 */
function newWinMoveRequestId(): string {
  const rand = Math.random().toString(36).slice(2, 10);
  return `winmove-${Date.now()}-${rand}`;
}

/** 错误对象/后端 String reject → 原文文本（用于事件/复制失败透传，不吞服务器原文）。 */
function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return String(e);
}

/** 2026-12-27：所见即所移——把可见 threadId 解析为当前夹 message id 列表。
 *  当前夹按 subject 等值命中（可一封 thread 对应多封同主题邮件）；无命中回落
 *  thread.lastMessageId；搜索态跳过 subject 映射。移动/跨账号复制共用。 */
async function resolveThreadMessagePairs(
  threads: ThreadSummaryDto[],
  curFid: number | null,
  searchActive: boolean,
  uniqTids: number[],
): Promise<{ pairs: Array<{ tid: number; mid: number }>; missing: Set<number> }> {
  const missing = new Set<number>();
  const pairs: Array<{ tid: number; mid: number }> = [];
  let curMsgs: Array<{ id: number; subject: string | null }> | null = null;
  for (const tid of uniqTids) {
    const th = threads.find((x) => x.threadId === tid);
    if (!th) {
      missing.add(tid);
      continue;
    }
    let mids: number[] = [];
    if (curFid != null && !searchActive) {
      if (curMsgs == null) {
        try {
          curMsgs = (await api.listMessages(curFid, 0, 10_000)) as Array<{
            id: number;
            subject: string | null;
          }>;
        } catch {
          curMsgs = [];
        }
      }
      const subj = th.subject ?? "";
      if (subj.length > 0) {
        const hit = curMsgs
          .filter((m) => m.subject != null && m.subject === subj)
          .map((m) => m.id);
        if (hit.length > 0) mids = hit;
      }
    }
    if (mids.length === 0) mids = [th.lastMessageId];
    for (const mid of mids) pairs.push({ tid, mid });
  }
  return { pairs, missing };
}

/** 2026-12-27 相关改进：同账号本地先行移动（本地事务受理即返回；不等 IMAP）。 */
async function localFirstMove(messageIds: number[], targetFolderId: number): Promise<WinMoveAccepted> {
  return api.moveMessagesLocalFirst({
    messageIds,
    targetFolderId,
    requestId: newWinMoveRequestId(),
  });
}

export const useStore = create<Store>((set, get) => ({
  ready: false,
  view: "mail",
  lang: "zh",
  theme: "light",
  sidebarCollapsed: false,
  info: null,
  migratedNoticeSeen: false,
  toolbar: [...DEFAULT_TOOLBAR],
  listScrollTop: 0,
  attPerPage: 10,
  sidebarWidth: 232,
  expandedAccountId: null,
  expandedAccountIds: [],
  accountFolders: {},
  readerLayout: "right",
  readerCollapsed: false,
  readerWidth: 460,
  readerHeight: 300,
  multiSelectedIds: [],
  batchDeleteAsk: false,
  moveAsk: false,
  junkAskKind: null,
  junkAskThreadId: null,
  junkAsk: false,
  unjunkAsk: false,
  moveAskMode: "move",
  moveAskThreadId: null,
  dropAskTarget: null,
  crossCopyAsk: null,
  winMoveHandledBatchIds: [],
  shiftAnchor: null,
  threadColWidths: { from: 170, time: 110, size: 84 },
  summaryOn: {},
  updateCheckIntervalHours: 24,
  updateCheckUnits: { hour: 0, day: 1, week: 0, month: 0, year: 0 },

  accounts: [],
  selectedAccountId: null,
  folders: [],
  selectedFolderId: null,

  threads: [],
  threadsLoading: false,
  threadsDone: true,
  searchQuery: "",
  searchActive: false,
  threadPage: 0,
  threadPerPage: 20,
  threadsTotal: 0,

  selectedThreadId: null,
  message: null,
  messageLoading: false,
  readSet: {},
  folderUnread: {},
  rawView: false,
  plainTextRead: false,
  markReadOnOpen: true,
  // 相关改进：会话聚合开关——项目负责人 终裁默认=关（逐封平铺，不聚合）
  threadGroupOn: false,
  htmlAllowedByMsg: {},
  downloadingAtts: {},
  attAutoTried: {},

  syncActive: false,
  syncStatus: "",
  syncEvents: [],
  offlineHintSeen: false,
  syncHuman: { kind: "idle", folder: null, pulled: 0, detail: "", accountId: null },
  newMailCount: 0,
  trayUnreadCount: 0,
  newArrivedIds: [],

  outbox: [],
  composeOpen: false,
  composeInit: null,
  wizardOpen: false,
  err: null,
  toast: null,
  toastVars: null,

  // 开发阶段：outbox 页 / 主密码模式 / 图片域白名单
  outboxItems: [],
  outboxPage: 0,
  outboxTotal: 0,
  outboxLoading: false,
  masterMode: "",
  imgDomains: [],

  // 开发阶段 相关改进：智能通知（默认开）；开发阶段：规则/PGP/设备（门面接线）
  rules: [],
  rulesLoading: false,
  pgpKeys: [],
  devices: [],
  devicesLoading: false,
  devicesUnregistered: false,
  notifyOn: true,
  // 2026-12-17 项目负责人：关闭行为缺省 = 每次询问（旧配置无此字段迁移亦为 ask）
  closeBehavior: "ask",
  // VIP 账户上限（-1 = 不限）；启动后由 refreshVipState() 用 core 真值覆盖
  effectiveLimit: FREE_ACCOUNT_LIMIT,

  async init() {
    try {
      // 2026-12-12 修：原来 appInfo() 与 listAccounts() 串在同一个 try 里，
      // appInfo 一失败（例如 DB 文件锁、core 未就绪）就整块跳过，
      // 连带 accounts 不设置 → 左栏「账户管理」空、列表恒空，而且没有任何提示。
      // 现在两者各自独立获取，互不牵连；失败要能被看见。
      let info: AppInfo | null = null;
      try {
        info = await api.appInfo();
      } catch (e) {
        console.error("[init] appInfo 失败", e);
      }
      let accounts: AccountIndexEntry[] = [];
      try {
        accounts = await api.listAccounts();
      } catch (e) {
        console.error("[init] listAccounts 失败", e);
        // 账号拿不到是用户可见的严重问题，必须浮出而不是静默空列表
        get().showError(`读取账户失败：${(e as Error)?.message ?? String(e)}`);
      }
      set({ ...(info ? { info } : {}), accounts, ready: true });
      // VIP 账户上限：core 是唯一权威（-1 = 不限）；UI 的 overLimit 只做前置提示。
      // 必须在此拉一次，否则已激活 VIP 的用户重启后仍按免费档 5 拦人。
      void get().refreshVipState();
      // 2026-12-18：通知点击监听必须先于任何通知注册（插件 actionPerformed 依赖监听者存在）
      await bindNewMailNotificationActions();
      // 2026-12-26：启动即回读全部账号收件箱未读并刷新托盘图标/tooltip（相关改进）
      void get().refreshTrayUnread();
      // 相关改进：工具栏配置载入（data\ui-config.json；null → 默认集）
      try {
        const raw = await api.uiConfigGet();
        if (raw && raw !== "null") {
          const cfg = JSON.parse(raw) as Record<string, unknown>;
          const patch: Partial<Store> = {};
          if (cfg && Array.isArray(cfg.buttons)) {
            patch.toolbar = (cfg.buttons as unknown[]).filter((b): b is string => typeof b === "string");
          }
          // 开发阶段 相关改进：附件分页每页条数记忆（合法值域 10/20/50，缺省 10）
          if ([10, 20, 50].includes(cfg.attPerPage as number)) {
            patch.attPerPage = cfg.attPerPage as number;
          }
          // 开发阶段 相关改进：列表分页每页条数记忆（合法值域 20/50/100，缺省 20）
          if ([20, 50, 100].includes(cfg.threadPerPage as number)) {
            patch.threadPerPage = cfg.threadPerPage as number;
          }
          // 开发阶段 相关改进：布局偏好记忆（合法值域校验，缺省安全值）
          if (typeof cfg.sidebarWidth === "number" && cfg.sidebarWidth >= 160 && cfg.sidebarWidth <= 480) {
            patch.sidebarWidth = cfg.sidebarWidth;
          }
          if (typeof cfg.sidebarCollapsed === "boolean") patch.sidebarCollapsed = cfg.sidebarCollapsed;
          if (cfg.readerLayout === "right" || cfg.readerLayout === "bottom" || cfg.readerLayout === "list") {
            patch.readerLayout = cfg.readerLayout;
          }
          if (typeof cfg.readerCollapsed === "boolean") patch.readerCollapsed = cfg.readerCollapsed;
          if (typeof cfg.readerWidth === "number" && cfg.readerWidth >= 320 && cfg.readerWidth <= 900) {
            patch.readerWidth = cfg.readerWidth;
          }
          if (typeof cfg.readerHeight === "number" && cfg.readerHeight >= 240 && cfg.readerHeight <= 720) {
            patch.readerHeight = cfg.readerHeight;
          }
          // 开发阶段 开发阶段#4：远程图片发件域白名单（数组；非法值丢弃）
          if (Array.isArray(cfg.imgDomains)) {
            patch.imgDomains = (cfg.imgDomains as unknown[]).filter(
              (d): d is string => typeof d === "string" && d.length > 0,
            );
          }
          // 开发阶段 P1-⑥：「始终以纯文本阅读」记忆（布尔；缺省 false）
          if (typeof cfg.plainTextRead === "boolean") {
            patch.plainTextRead = cfg.plainTextRead;
          }
          // 相关改进⑫：阅读后立即标记为已读（真开关；缺省=开=既有行为）
          if (typeof cfg.markReadOnOpen === "boolean") {
            patch.markReadOnOpen = cfg.markReadOnOpen;
          }
          // 相关改进：会话聚合开关（布尔；**缺省 false=逐封平铺**，项目负责人 终裁口径）
          if (typeof cfg.threadGroupOn === "boolean") {
            patch.threadGroupOn = cfg.threadGroupOn;
          }
          // 开发阶段 相关改进：智能通知开关（布尔；缺省 true=开）
          if (typeof cfg.notifyOn === "boolean") {
            patch.notifyOn = cfg.notifyOn;
          }
          // 2026-12-17 项目负责人：关闭行为三态（缺失/非法/旧配置 → ask 每次询问）
          patch.closeBehavior = readCloseBehaviorFromConfig(raw);
          // 开发阶段 注记：开发阶段 的 ui-config「rules」mock 字段退役（数据面 = core 规则表，
          // rules_* 门面用例）；旧 mock 条目不再解析迁移（开发阶段 管理面为演示口径）。
          // 开发阶段 相关改进：列表列宽记忆（下限=最小可读宽度；相关改进①上限放宽
          // 到窗口宽度级——原 480/320/240 硬上限把拖宽结果在重启后钳回旧域。
          // 相关改进②：上限钳制整体移除（拖拽无上限；仅校验有限数+下限））
          const cw = cfg.threadColWidths as Record<string, unknown> | undefined;
          if (cw && typeof cw === "object") {
            const f = Number(cw.from);
            const tm = Number(cw.time);
            const sz = Number(cw.size);
            if (
              Number.isFinite(f) && f >= 140 &&
              Number.isFinite(tm) && tm >= 72 &&
              Number.isFinite(sz) && sz >= 56
            ) {
              patch.threadColWidths = { from: f, time: tm, size: sz };
            }
          }
          // 开发阶段 相关改进：升级复查时长（1~8760 小时域钳制；默认 24）
          if (typeof cfg.updateCheckIntervalHours === "number" && Number.isFinite(cfg.updateCheckIntervalHours)) {
            const h = Math.round(cfg.updateCheckIntervalHours);
            if (h >= 1 && h <= 8760) patch.updateCheckIntervalHours = h;
          }
          // 相关改进⑯：复查时长五字段（时[0/6/12]/天/周/月/年；非负整数域）
          const uc = cfg.updateCheckUnits as Record<string, unknown> | undefined;
          if (uc && typeof uc === "object") {
            const num = (v: unknown) => {
              const n = Math.round(Number(v));
              return Number.isFinite(n) && n >= 0 ? n : null;
            };
            const h = num(uc.hour), d = num(uc.day), w = num(uc.week), m = num(uc.month), y = num(uc.year);
            if (h != null && d != null && w != null && m != null && y != null) {
              patch.updateCheckUnits = {
                hour: h === 6 || h === 12 ? h : 0,
                day: d, week: w, month: m, year: y,
              };
            }
          }
          // 开发阶段 相关改进：摘要显示开关（按账号 Map；仅收布尔值条目）
          if (cfg.summaryOn && typeof cfg.summaryOn === "object") {
            const so: Record<number, boolean> = {};
            for (const [k, v] of Object.entries(cfg.summaryOn as Record<string, unknown>)) {
              const id = Number(k);
              if (Number.isFinite(id) && typeof v === "boolean") so[id] = v;
            }
            patch.summaryOn = so;
          }
          if (Object.keys(patch).length > 0) set(patch);
          // 开发阶段 相关改进：手风琴默认展开首账号（accounts 载入后）
        }
      } catch {
        /* 配置损坏 → 默认集 */
      }
      // 开发阶段 相关改进（口径第三次定稿）：启动=**不选任何账号与文件夹**（列表+阅读全
      // 空，点账号/文件夹后才加载）——撤销 相关改进 的启动选中首账号收件箱分支。
      // 该分支同时是「首载过滤未生效」根因（init 首载链不带 folder 过滤，列全量
      // 16 封、刷新后才空）——分支整体移除，首载链与点击链合并为同一 loadThreads
      // 参数化路径，一致性天然成立。
      const accs = get().accounts;
      if (accs.length > 0) {
        const first = accs[0].id;
        if (get().expandedAccountIds.length === 0 && get().expandedAccountId === null) {
          // 2026-12-27 相关改进：默认仍展开首账号（多账户手风琴展开集 [first]）。
          set(expandedAccountsPatch([first]));
          // 开发阶段-F5 附带项（相关改进① 冷启动树「展开但空」根修）：init 置手风琴展开态
          // 却从不加载 folders（相关改进 启动不选中任何账号，listFolders 仅挂在
          // selectAccount/toggle 链上）→ 侧栏 ▾ 无子项、徽章恒 0，手动折叠再展开
          // 才补载。展开即异步补载该账户 folders 到 accountFolders 与未读投影
          // （两条独立链——其一失败不拖垮另一；不选中账号、不拉列表——相关改进 口径
          // 保持；期间用户已点其他账号时放弃落位；点账号走既有加载链兜底）。
          const stillFirst = () =>
            get().expandedAccountIds.includes(first) && get().selectedAccountId == null;
          void api
            .listFolders(first)
            .then((fs) => {
              const folders = get().normalizeFolders(fs);
              const st = get();
              set({
                accountFolders: { ...st.accountFolders, [first]: folders },
                ...(stillFirst() ? { folders } : {}),
              });
            })
            .catch(() => {
              /* 冷启动补载失败 → 保留空树 */
            });
          void api
            .folderUnreadCounts(first)
            .then((json) => {
              if (!stillFirst()) return;
              const rows = JSON.parse(json) as Array<{ folderId: number; unread: number }>;
              set({ folderUnread: mergeFolderUnread(get().folderUnread, rows) });
            })
            .catch(() => {
              /* 徽章补载失败 → loadThreads 汇聚点刷新兜底 */
            });
        }
      }
      // 订阅同步事件流（壳侧 EventBridge 转发）
      void onSyncEvent((ev) => {
        const s = get();
        // 相关改进：事件里的 folder 是 wire remote_name（mUTF-7），进显示层
        // （syncStatus 悬停、syncHuman.folder 状态条）前统一解码为可读名。
        const folderLabel = ev.folder ? decodeImapUtf7(ev.folder) : ev.folder;
        const text = `${ev.kind}${folderLabel ? ` · ${folderLabel}` : ""} ${ev.detail}`.trim();
        // 开发阶段 相关改进：人话分层（明细不再裸显变量名；进状态栏分层 + 悬停）
        const human = { ...s.syncHuman, accountId: ev.accountId, detail: ev.detail };
        if (ev.kind === "Started") {
          human.kind = "connecting";
          human.folder = null;
        } else if (ev.kind === "FolderSynced") {
          human.kind = "folder";
          human.folder = folderLabel ?? null;
        } else if (ev.kind === "MessageFetched") {
          human.kind = "folder";
          if (folderLabel) human.folder = folderLabel;
        } else if (ev.kind === "Cancelled") {
          human.kind = "cancelled";
        }
        set({ syncEvents: [...s.syncEvents.slice(-199), ev], syncStatus: text, syncHuman: human });
      });
      // 2026-12-17 项目负责人：sync-all-state done.pulledNew（壳侧权威值）→ 按账号聚合；
      // 同轮合并/冷却控频/开关判定在 MailNotifier 内（见 mailNotify.ts）。
      void listen<SyncAllStateDto>("sync-all-state", (e) => {
        const st = e.payload;
        mailNotifier.record(st);
        // 2026-12-26：新邮件浮动提醒（相关改进）——仅 done 且 newMailIds 非空；
        // failed/cancelled 不入队，notifyOn=false 不入队；同 messageId 去重由队列保证。
        if (st.state === "done") {
          const alertIds = newMailIdsForAlert(st, get().notifyOn);
          if (alertIds.length > 0) {
            // r6i-7 FAIL①：合并窗锚定 done 事件到达时刻（而非 getMessage 后的入队时刻），
            // 防 IPC 拖延把两批独立到达的邮件错误合并进同一 800ms 窗
            const arrivedAt = Date.now();
            void queueNewMailAlerts(st.accountId, st.email, alertIds, arrivedAt);
          }
        }
        // 相关改进：新邮件到达（done 且 newMailIds 非空）→ 清除托盘「已查看」确认并按需起闪；
        // 不受 notifyOn 影响（通知开关只控浮动提醒，不控托盘闪烁）。
        if (st.state === "done" && (st.newMailIds?.length ?? 0) > 0) {
          // 壳侧 unread>0 时起闪；命令失败静默（不抛用户可见异常）
          void api.trayNotifyNewMail().catch(() => {});
        }
        // 同步终态（任一账号收完）即回读托盘未读（debounce；最终以 core 投影为准）
        if (st.state === "done" || st.state === "all_done") scheduleTrayUnreadRefresh();
        // 相关改进：done 事件携带本次到达 message id 集合 → 记录新到达集合
        //（failed/cancelled 清空，与「有失败不触发」同口径；纯函数见 newArrival.ts）
        if (st.state === "done" || st.state === "failed" || st.state === "cancelled") {
          const next = applyArrivalEvent(get().newArrivedIds, st);
          const cur = get().newArrivedIds;
          if (next.length !== cur.length || next.some((v, i) => v !== cur[i])) {
            set({ newArrivedIds: next });
          }
        }
        if (st.state === "cancelled") mailNotifier.discardRound();
        // F8（相关改进⑫）：failed 态不再丢弃——错误原文立即落状态条（终态即停，
        // 不等编排收尾；原文如「拒绝，无法连接。 (os error 10061)」），摘要累计
        // 供收尾拦截假「收取完成」。此前该分支只处理 done/cancelled，failed 的
        // detail 被整段丢弃，进度窗 failed 展示又被 all_done「任务成功完成」
        // 覆盖，死代理收取全程零反馈（C2 线实证）。
        if (st.state === "failed") {
          const msg = `${st.email || `账号 ${st.accountId}`}：${st.detail}`;
          pendingSyncFailed = pendingSyncFailed ? `${pendingSyncFailed}\n${msg}` : msg;
          set({
            syncStatus: `收取失败：${msg}`,
            syncHuman: {
              ...get().syncHuman,
              kind: "failed",
              folder: null,
              detail: msg,
              accountId: st.accountId,
            },
          });
          // 开发阶段 任务2：托盘模式失败可见性——隐藏态（壳侧 isVisible 真值，
          // 判定在 notifySyncFailure 内聚）发系统通知（摘要 120 字符）；
          // 可见态只走应用内浮出（状态条+showError），不双弹。
          void notifySyncFailure(msg);
        }
      }).catch(() => {
        /* 非 Tauri 环境 */
      });
      // 开发阶段 接线：规则清单（core 规则表；失败静默 = 未解锁阶段）
      void get().loadRules().catch(() => {});
      // 开发阶段 相关改进②：首屏数据面就绪——threads 异步加载（不阻塞主窗 show；
      // 文件夹树/列表就绪由既有 reactive 态渲染，加载中显示 spinner）
      void get().loadThreads(true);
      // 开发阶段 开发阶段#2：主密码模式（设置页卡片；失败静默 = 解锁前窗口阶段）
      try {
        const mode = await api.masterPasswordMode();
        set({ masterMode: mode });
      } catch {
        /* 未解锁/非 Tauri 环境 → 空态 */
      }
    } catch (e) {
      get().showError(e);
      set({ ready: true });
    }
  },

  setLang(l) {
    set({ lang: l });
    localStorage.setItem("jmail.lang", l);
    // 托盘未读 tooltip 跟随语言（相关改进）：立即回读重发
    scheduleTrayUnreadRefresh(0);
  },
  setTheme(t) {
    set({ theme: t });
    localStorage.setItem("jmail.theme", t);
    // 开发阶段 相关改进④：子窗主题联动（storage 事件同源共享 + 显式事件兜底）
    void import("@tauri-apps/api/event").then(({ emit }) => emit("sync-theme", t)).catch(() => {});
  },
  toggleSidebar() {
    set({ sidebarCollapsed: !get().sidebarCollapsed });
  },
  setView(v) {
    set({ view: v });
  },

  async selectAccount(id) {
    // 开发阶段 相关改进（口径修正）：账号行点击 = 选中该账号 + 默认收件箱（folders 载入
    // 后锚 INBOX；点具体文件夹才显示该夹）——列表加载链经 loadThreads(true)。
    // 0.8.21：切换账号清空多选与锚点（陈旧选中不得跨账号残留）
    // 相关改进：切换账号 → 新到达标记全部消退
    // 2026-12-24：切换账号立即清空阅读区并使在途打开请求作废（不得保留上一账号详情）
    // 2026-12-25：程序性/向导/热键 selectAccount 同步侧栏展开行（expandedAccountId），
    // 避免选中账户的文件夹仍渲染在上一个展开账户行下；id=null 时同步收起。
    // 2026-12-27 相关改进：多账户手风琴——selectAccount(id) 只把该账户加入
    // expandedAccountIds（保留其它已展开账户）；id=null（聚合）沿用收起全部。
    readerSeq++;
    const expIds = id != null ? [...get().expandedAccountIds.filter((x) => x !== id), id] : [];
    set({
      selectedAccountId: id,
      ...expandedAccountsPatch(expIds),
      selectedFolderId: null,
      folders: [],
      multiSelectedIds: [],
      shiftAnchor: null,
      batchDeleteAsk: false,
      dropAskTarget: null,
      newArrivedIds: clearArrivals(),
      ...clearReaderPatch(),
    });
    if (id != null) {
      try {
        const folders0 = await api.listFolders(id);
        const folders = get().normalizeFolders(folders0);
        // 相关改进：无 \Inbox 属性时回退 remoteName 精确 INBOX（ASCII 大小写
        // 不敏感），不再落到 folders[0]（任意首个可能是空的 INBOX.* 自定义夹）；
        // INBOX.* 前缀不参与匹配。
        const inbox =
          folders.find((f) => f.specialUse === "inbox" && f.isSelectable !== false) ??
          folders.find(
            (f) =>
              f.isSelectable !== false &&
              f.remoteName.trim().toLowerCase() === "inbox",
          ) ??
          null;
        const st = get();
        set({
          accountFolders: { ...st.accountFolders, [id]: folders },
          // 迟到响应只更新该账户缓存，不覆盖已切走的当前选中账户
          ...(st.selectedAccountId === id
            ? { folders, selectedFolderId: inbox ? inbox.id : null }
            : {}),
        });
      } catch (e) {
        get().showError(e);
      }
    }
    await get().loadThreads(true);
  },

  async selectFolder(id) {
    // 相关改进：\Noselect/虚拟容器只作树容器，不可被选中加载。
    // 2026-12-27 相关改进：手风琴多账户——按 id 同时查当前 folders 与各账户
    // accountFolders 缓存，定位文件夹真实归属账号（避免点其它展开账户的文件夹时
    // 误用当前选中账户 folders 导致串号/找不到）。
    const target = id != null ? findFolderInState(get(), id) : undefined;
    if (id != null && target && target.isSelectable === false) return;
    // 0.8.21：切夹清空多选与锚点（陈旧选中不得跨夹残留）
    // 相关改进：切换文件夹 → 新到达标记全部消退
    // 2026-12-24：切夹（含空夹/有邮件夹）立即清空阅读区并使在途打开请求作废；
    // 不自动选中新夹任何邮件（空夹不得残留旧详情，有邮件夹也保持未选中空 pane）。
    readerSeq++;
    set({
      multiSelectedIds: [],
      shiftAnchor: null,
      dropAskTarget: null,
      newArrivedIds: clearArrivals(),
      ...clearReaderPatch(),
    });
    // 2026-12-12 修（真机复现：点任何文件夹列表都空）：点文件夹必须补上所属账号；
    // 现在归属账号优先取文件夹自身的 accountId（多账户手风琴下不能靠 selectedAccountId）。
    const aid = target?.accountId ?? get().selectedAccountId;
    if (aid == null) {
      set({ selectedFolderId: id });
      await get().loadThreads(true);
      return;
    }
    const expIds =
      id != null
        ? [...get().expandedAccountIds.filter((x) => x !== aid), aid]
        : get().expandedAccountIds;
    if (get().selectedAccountId !== aid) {
      set({
        selectedAccountId: aid,
        ...(id != null ? expandedAccountsPatch(expIds) : {}),
        selectedFolderId: id,
        folders: get().accountFolders[aid] ?? [],
      });
      try {
        const folders0 = await api.listFolders(aid);
        const folders = get().normalizeFolders(folders0);
        const st = get();
        set({
          accountFolders: { ...st.accountFolders, [aid]: folders },
          ...(st.selectedAccountId === aid ? { folders } : {}),
        });
      } catch (e) {
        get().showError(e);
      }
    } else {
      set({
        selectedFolderId: id,
        ...(id != null ? expandedAccountsPatch(expIds) : {}),
        folders: get().accountFolders[aid] ?? get().folders,
      });
    }
    await get().loadThreads(true);
  },

  async loadThreads(reset) {
    // 开发阶段 相关改进：分页语义替换触底增量加载——当前页(offset=page*per, limit=per)
    // + 总数（count 用例）；reset = 回第一页。搜索走 search_threads 同构分页。
    // 开发阶段 相关改进：序列号令牌替代 threadsLoading 早退——慢旧响应作废，
    // 快新请求不被吞（切账号/翻页连点竞态根除）；同响应原子写 threads+total
    // （统计一致性：分页条「共 Z 条」与行集永远同源）。
    // 开发阶段 相关改进：启动空态守卫——未选任何账号时列表恒空（不拉聚合全量；
    // 「启动列 16 封全量、刷新后才空」的首载过滤根因与此同源，一并消除）。
    if (get().selectedAccountId == null || get().selectedFolderId == null) {
      // 2026-12-24：列表清空同步清空阅读区并使在途打开请求作废
      readerSeq++;
      set({
        threads: [],
        threadsTotal: 0,
        threadsLoading: false,
        threadPage: 0,
        multiSelectedIds: [],
        shiftAnchor: null,
        ...clearReaderPatch(),
      });
      // 2026-12-26 复核修订：无账号/无文件夹早退分支同样触发托盘未读回读——
      // 覆盖「未选中收件箱/账号时发生的标记、全部已读、删除」后托盘不刷新的边界。
      scheduleTrayUnreadRefresh();
      return;
    }
    const seq = ++loadSeq;
    const s = get();
    const page = reset ? 0 : s.threadPage;
    const per = s.threadPerPage;
    const offset = page * per;
    set({ threadsLoading: true, ...(reset ? { threadPage: 0 } : {}) });
    // 开发阶段①：文件夹未读徽章投影刷新——loadThreads 是全部变更（已读/标记/转移/
    // 删除/规则）与同步事件后的汇聚点，此处 fire-and-forget 刷新即「实时未读数」。
    {
      const aid = get().selectedAccountId;
      if (aid != null) {
        void api
          .folderUnreadCounts(aid)
          .then((json) => {
            try {
              const rows = JSON.parse(json) as Array<{ folderId: number; unread: number }>;
              // 2026-12-27 相关改进：按文件夹 id 合并，避免另一展开账户徽章被清零
              set({ folderUnread: mergeFolderUnread(get().folderUnread, rows) });
            } catch {
              /* 投影解析失败静默 */
            }
          })
          .catch(() => {
            /* 徽章刷新失败静默（不影响列表加载） */
          });
      }
    }
    try {
      let rows: ThreadSummaryDto[] = [];
      let total = 0;
      // 相关改进：会话聚合开关——OFF（默认）= 逐封平铺（list/search _flat 门面，
      // 每封邮件独立一行）；ON = 会话线程聚合（现行为，thread 归并）。
      const flatMode = !s.threadGroupOn;
      if (s.searchActive && s.searchQuery.trim()) {
        const q = s.searchQuery.trim();
        const [r, c] = flatMode
          ? await Promise.all([
              api.searchThreadsFlat(q, s.selectedAccountId, offset, per),
              api.searchThreadsFlatCount(q, s.selectedAccountId),
            ])
          : await Promise.all([
              api.searchThreads(q, s.selectedAccountId, offset, per),
              api.searchThreadsCount(q, s.selectedAccountId),
            ]);
        rows = r;
        total = c;
      } else {
        // 开发阶段 相关改进：folder 过滤——selectedFolderId Some = 仅该文件夹会话；
        // 账号行点击 = 账号全量（selectedFolderId=null，任务书口径）
        const target = s.selectedAccountId;
        if (target != null) {
          const folder = s.selectedFolderId;
          // 开发阶段 P0-③（相关改进 语义补全）：删除视图 = 原夹过滤 + 已删除夹归类。
          // 写侧（batchDeleteSelected/deleteMessageById）= set_message_flags 打
          // DELETED 位（本地即时 + sync_op），store 层 list_threads 无 flags 过滤
          // → 视图层补全：①已删除夹视图 = 账号全量查询 ∪ DELETED 位过滤 ∪ 物理
          // 在废纸夹（moveMessage 路径不打位）并集；②其余视图隐藏 DELETED 位会话
          // （删除后原夹立即消失，重启保持——位已落库）。
          const trashFid = s.folders.find((f) => f.specialUse === "trash")?.id ?? null;
          const delView = folder != null && folder === trashFid;
          if (delView && flatMode) {
            // 平铺口径的已删除视图 = trash 夹平铺 ∪ 账号全量平铺中带 DELETED 位的邮件；
            // 平铺行身份 = message.id（天然唯一），行 flags 即该封自身标记。
            const [inTrash, all] = await Promise.all([
              api.listThreadsFlat(target, folder, 0, 2000),
              api.listThreadsFlat(target, null, 0, 2000),
            ]);
            const trashIds = new Set(inTrash.map((t) => t.threadId));
            const merged = all.filter(
              (t) => trashIds.has(t.threadId) || (t.flags & MsgFlags.DELETED) !== 0,
            );
            merged.sort((a, b) => b.lastAt - a.lastAt);
            rows = merged.slice(offset, offset + per);
            total = merged.length;
          } else if (delView) {
            const [inTrash, all] = await Promise.all([
              api.listThreads(target, folder, 0, 200),
              api.listThreads(target, null, 0, 200),
            ]);
            const seen = new Set<number>();
            const merged: ThreadSummaryDto[] = [];
            for (const t of [...inTrash, ...all]) {
              if (seen.has(t.threadId)) continue;
              if ((t.flags & MsgFlags.DELETED) === 0 && !inTrash.some((x) => x.threadId === t.threadId))
                continue;
              seen.add(t.threadId);
              merged.push(t);
            }
            merged.sort((a, b) => b.lastAt - a.lastAt);
            rows = merged.slice(offset, offset + per);
            total = merged.length;
          } else {
            const [r, c] = flatMode
              ? await Promise.all([
                  api.listThreadsFlat(target, folder, offset, per),
                  api.listThreadsFlatCount(target, folder),
                ])
              : await Promise.all([
                  api.listThreads(target, folder, offset, per),
                  api.listThreadsCount(target, folder),
                ]);
            rows = r;
            total = c;
            const deletedN = r.filter((t) => (t.flags & MsgFlags.DELETED) !== 0).length;
            if (deletedN > 0) {
              rows = r.filter((t) => (t.flags & MsgFlags.DELETED) === 0);
              total = Math.max(0, c - deletedN);
            }
          }
        }
      }
      if (seq !== loadSeq) return; // 过期响应（期间有新请求）→ 丢弃
      // 0.8.21：刷新后 prune 多选（不可见 id 剔除、按可见顺序去重）；锚点不可见则清空
      const visibleIds = rows.map((t) => t.threadId);
      const prunedSel = pruneVisibleSelection(get().multiSelectedIds, visibleIds);
      const curAnchor = get().shiftAnchor;
      const nextAnchor = curAnchor != null && visibleIds.includes(curAnchor) ? curAnchor : null;
      // 2026-12-24：刷新/切换列表后对账阅读选择——选中会话不在新列表（含空列表）、
      // 详情与当前行不匹配或有残留时清空；清空即令在途打开请求作废。
      const readerPatch = reconcileReaderAfterList(get(), rows);
      if (readerPatch.selectedThreadId === null) readerSeq++;
      set({
        threads: rows,
        threadsTotal: total,
        threadsLoading: false,
        threadsDone: true,
        multiSelectedIds: prunedSel,
        shiftAnchor: nextAnchor,
        ...readerPatch,
      });
      // 2026-12-26：loadThreads 是已读/全部已读/标记未读/删除/转移等变更的汇聚点——
      // 统一 debounce 回读托盘未读（相关改进），状态以 core 投影为准。
      scheduleTrayUnreadRefresh();
    } catch (e) {
      if (seq !== loadSeq) return;
      set({ threadsLoading: false });
      get().showError(e);
    }
  },

  async setThreadPage(p) {
    // 开发阶段 相关改进：翻页 = 清空多选集（相关改进 协同，跨页多选不保留）+ 换页
    const clamped = Math.max(0, p);
    set({ multiSelectedIds: [], shiftAnchor: null });
    if (clamped === get().threadPage) return;
    set({ threadPage: clamped });
    await get().loadThreads(false);
  },

  async setThreadPerPage(n) {
    // 开发阶段 相关改进：每页条数记忆（合法值域 20/50/100）+ 重置第一页
    const per = [20, 50, 100].includes(n) ? n : 20;
    set({ threadPerPage: per, multiSelectedIds: [], shiftAnchor: null, threadPage: 0 });
    await get().saveUiPatch({ threadPerPage: per });
    await get().loadThreads(true);
  },

  async setSearch(q) {
    const active = q.trim().length > 0;
    // 0.8.21：换搜索条件清空多选与锚点（搜索结果集变化，旧选中无意义）
    set({ searchQuery: q, searchActive: active, multiSelectedIds: [], shiftAnchor: null });
    await get().loadThreads(true);
  },

  async openThread(t) {
    // 2026-12-24：每次点击分配新令牌；点击即清空旧详情（不把旧详情保留在加载态下）
    // 2026-12-27 相关改进：无修饰左键单选/打开即记录“待用锚点”（随后 Ctrl/Shift
    // 点另一封时以本封为锚点/多选第一项）；普通左键重置多选与锚点。
    const seq = ++readerSeq;
    set({
      selectedThreadId: t.threadId,
      shiftAnchor: t.threadId,
      message: null,
      messageLoading: true,
      rawView: false,
    });
    // 相关改进：进入阅读 → 该邮件的新到达标记消退（单个移除）
    const arrived = get().newArrivedIds;
    if (arrived.includes(t.lastMessageId)) {
      set({ newArrivedIds: consumeArrival(arrived, t.lastMessageId) });
    }
    try {
      const mv = await api.getMessage(t.lastMessageId);
      // 2026-12-24：迟到响应校验——令牌失效、选择已变、或会话已不在当前列表 → 丢弃
      const cur = get();
      if (
        seq !== readerSeq ||
        cur.selectedThreadId !== t.threadId ||
        !cur.threads.some((x) => x.threadId === t.threadId)
      ) {
        return;
      }
      // 相关改进⑫：「阅读后立即标记为已读」真开关——OFF = 打开阅读不置已读
      //（readSet 不清除 + SEEN 位不落库；「标记未读/已读」入口仍可手工操作）。
      const markOnOpen = cur.markReadOnOpen;
      set({
        message: mv,
        messageLoading: false,
        ...(markOnOpen ? { readSet: { ...get().readSet, [t.threadId]: true } } : {}),
      });
      // 相关改进：打开会话成功 = 已查看 → 停止托盘闪烁（静态普通图标）
      void api.trayBlinkAck().catch(() => {});
      if (markOnOpen) {
        // 开发阶段 相关改进（P0）：已读落库——openThread 原实现只写内存 readSet 从未调
        // set_message_flags（重启已读丢失根因）；补 SEEN 位落库（sync_op 链回放）。
        // 开发阶段-F5（相关改进① Bug B）：静默吞错改 console.error——readSet 内存态会掩盖
        // 落库失败（重启未读复现才暴露），失败必须留痕可查。
        const wasUnread = (t.flags & 1) === 0;
        try {
          await api.setMessageFlags(t.lastMessageId, t.flags | 1);
          // 相关改进：已读落库成功 → 停止托盘闪烁（静态普通图标）
          void api.trayBlinkAck().catch(() => {});
          // 2026-12-26：已读落库后回读托盘未读（4s 对账后再回读一次，收敛异步投影）
          scheduleTrayUnreadRefresh();
          // 开发阶段-F9（相关改进① 卡点 A）：侧栏徽章投影即时刷新——落库成功即本地增量
          // -1（仅真实未读才减；folderId 取自已取回的 message 行，不依赖列表视图
          // 口径）。后端 folder_unread_counts 约 3.5s 内异步重算，4s 后对账一次
          // 纠正漂移。两条链都失败静默、不阻塞点开（loadThreads 汇聚点兜底）。
          if (wasUnread && mv.record.folderId != null) {
            const fid = mv.record.folderId;
            const cur = get().folderUnread[fid] ?? 0;
            if (cur > 0) {
              set({ folderUnread: { ...get().folderUnread, [fid]: cur - 1 } });
            }
            const aid = get().selectedAccountId;
            if (aid != null) {
              setTimeout(() => {
                if (get().selectedAccountId !== aid) return; // 期间已切账号 → 放弃对账
                void api
                  .folderUnreadCounts(aid)
                  .then((json) => {
                    const rows = JSON.parse(json) as Array<{ folderId: number; unread: number }>;
                    set({ folderUnread: mergeFolderUnread(get().folderUnread, rows) });
                    scheduleTrayUnreadRefresh();
                  })
                  .catch(() => {
                    /* 对账失败静默 */
                  });
              }, 4000);
            }
          }
        } catch (e) {
          console.error("[jmail] openThread 已读落库失败 setMessageFlags", t.lastMessageId, e);
        }
      }
    } catch (e) {
      // 2026-12-24：失败且仍是当前请求 → 清空选择/详情（不残留旧详情或高亮空行）；
      // 已作废的旧请求失败不再打扰当前选择。
      if (seq !== readerSeq || get().selectedThreadId !== t.threadId) return;
      readerSeq++;
      set(clearReaderPatch());
      get().showError(e);
    }
  },

  /** 2026-12-26：提醒框点击后的主窗定位（`mail-alert-open`）——切回邮件页 → 账号 →
   * 文件夹 → 线程（会话模式）/该封邮件（平铺模式）；找不到时落该账号收件箱并保留选中态。 */
  async openMailFromAlert(target) {
    const aid = target?.accountId;
    if (typeof aid !== "number" || !Number.isFinite(aid)) return;
    set({ view: "mail" });
    try {
      // 1) 先选账号（同步展开侧栏、载入 folders 并锚定收件箱）
      await get().selectAccount(aid);
      // 2) 目标文件夹有效且属该账号才切换；无效/不可选 → 保持收件箱
      if (target.folderId != null) {
        const f = get().folders.find((x) => x.id === target.folderId);
        if (f && f.accountId === aid && f.isSelectable !== false) {
          if (get().selectedFolderId !== f.id) await get().selectFolder(f.id);
        }
      }
      // 线程模式按 threadId / 线程末条 messageId；平铺模式行身份 = message.id
      const tryFind = async (): Promise<ThreadSummaryDto | null> => {
        const group = get().threadGroupOn;
        const match = (t: ThreadSummaryDto): boolean => {
          if (target.threadId != null && t.threadId === target.threadId) return true;
          if (target.messageId == null) return false;
          if (t.lastMessageId === target.messageId) return true;
          return !group && t.threadId === target.messageId;
        };
        const inList = get().threads.find(match);
        if (inList) return inList;
        const fid = get().selectedFolderId;
        const rows = group
          ? await api.listThreads(aid, fid, 0, 200).catch(() => [] as ThreadSummaryDto[])
          : await api.listThreadsFlat(aid, fid, 0, 200).catch(() => [] as ThreadSummaryDto[]);
        const row = rows.find(match) ?? null;
        if (row) {
          // 行不在当前页（每页 20/50/100）：临时置顶插入，openThread 的列表成员校验才能通过
          set({
            threads: [row, ...get().threads.filter((x) => x.threadId !== row.threadId)],
            threadsTotal: Math.max(get().threadsTotal, 1),
          });
        }
        return row;
      };
      let row = await tryFind();
      if (!row && target.messageId != null) {
        // 3) 目标邮件可能已转移他夹：按 getMessage 的实际 folder 再定位一次
        let actualFolder: number | null = null;
        try {
          const mv = await api.getMessage(target.messageId);
          if (mv?.record?.accountId === aid) actualFolder = mv.record.folderId ?? null;
        } catch {
          /* 读不到 → 继续回退收件箱 */
        }
        if (actualFolder != null && actualFolder !== get().selectedFolderId) {
          const f = get().folders.find((x) => x.id === actualFolder);
          if (f && f.accountId === aid && f.isSelectable !== false) {
            await get().selectFolder(f.id);
            row = await tryFind();
          }
        }
        if (!row) {
          // 4) 仍找不到 → 落到该账号收件箱（保留正确选中态）
          const inbox = findInboxFolder(get().folders);
          if (inbox && get().selectedFolderId !== inbox.id) {
            await get().selectFolder(inbox.id);
            row = await tryFind();
          } else if (inbox) {
            row = await tryFind();
          }
        }
      }
      if (row) await get().openThread(row);
    } catch (e) {
      get().showError(e);
    }
  },

  closeMessage() {
    // 2026-12-24：返回列表/未选中 → 清空并令在途打开请求作废
    readerSeq++;
    set(clearReaderPatch());
  },

  setRawView(v) {
    set({ rawView: v });
  },

  /** 开发阶段 相关改进：摘要显示开关（按账号；ui-config 持久化；默认关） */
  /** 开发阶段 相关改进：升级复查时长（小时；ui-config 持久化；默认 1 天） */
  async setUpdateCheckIntervalHours(h) {
    const v = Math.min(8760, Math.max(1, Math.round(h)));
    set({ updateCheckIntervalHours: v });
    await get().saveUiPatch({ updateCheckIntervalHours: v });
  },

  /** 相关改进⑯：五字段保存——探测周期 = 非零项换算求和（时=1h/天=24h/
   *  周=168h/月=720h/年=8760h）；派生 updateCheckIntervalHours 落盘保持既有
   *  探测链兼容；全零兜底 24h；时字段仅 0/6/12 合法（其余钳 0）。 */
  async setUpdateCheckIntervalUnits(u) {
    const clampHour = (n: number) => (n === 6 || n === 12 ? n : 0);
    const units = {
      hour: clampHour(Math.max(0, Math.round(Number(u.hour) || 0))),
      day: Math.max(0, Math.round(Number(u.day) || 0)),
      week: Math.max(0, Math.round(Number(u.week) || 0)),
      month: Math.max(0, Math.round(Number(u.month) || 0)),
      year: Math.max(0, Math.round(Number(u.year) || 0)),
    };
    const hours =
      units.hour * 1 + units.day * 24 + units.week * 168 + units.month * 720 + units.year * 8760;
    const derived = Math.min(8760, Math.max(1, hours || 24));
    set({ updateCheckUnits: units, updateCheckIntervalHours: derived });
    await get().saveUiPatch({ updateCheckUnits: { ...units }, updateCheckIntervalHours: derived });
  },

  async setSummaryOn(accountId, on) {
    set({ summaryOn: { ...get().summaryOn, [accountId]: on } });
    await get().saveUiPatch({ summaryOn: { ...get().summaryOn } });
  },

  async setPlainTextRead(v) {    // 开发阶段 P1-⑥（相关改进 三态收口）：「始终以纯文本阅读」真开关——
    // 会话态 + ui-config 持久化；ON 时阅读窗恒纯文本视图（htmlOffer/HTML 视图隐藏）。
    set({ plainTextRead: v });
    await get().saveUiPatch({ plainTextRead: v });
  },

  /** 相关改进⑫：「阅读后立即标记为已读」真开关——OFF 时打开邮件阅读不再
   *  自动置 SEEN（openThread 跳过落库与未读投影清除）；ui-config 持久化。 */
  async setMarkReadOnOpen(v) {
    set({ markReadOnOpen: v });
    await get().saveUiPatch({ markReadOnOpen: v });
  },

  /** 相关改进「会话聚合开关」——ON=会话线程聚合（现行为）；OFF（默认）=
   *  逐封平铺（每封邮件独立一行，同主题同人也分列）。切换后立即刷新列表并重置第一页。 */
  async setThreadGroupOn(v) {
    set({ threadGroupOn: v, threadPage: 0, multiSelectedIds: [], shiftAnchor: null });
    await get().saveUiPatch({ threadGroupOn: v });
    await get().loadThreads(true);
  },

  allowHtml(messageId) {
    set({ htmlAllowedByMsg: { ...get().htmlAllowedByMsg, [messageId]: true } });
  },

  /** 开发阶段 相关改进 G5：返回纯文本——清除该邮件的 HTML 许可（三态接线闭环：
   * 默认纯文本 → 确认进 HTML → 随时返回纯文本） */
  disallowHtml(messageId) {
    const next = { ...get().htmlAllowedByMsg };
    delete next[messageId];
    set({ htmlAllowedByMsg: next });
  },

  async downloadAttachment(messageId, attachmentId, filename) {
    if (get().downloadingAtts[attachmentId]) return;
    set({ downloadingAtts: { ...get().downloadingAtts, [attachmentId]: true } });
    try {
      const savePath = await api.attachmentSavePath(filename);
      if (!savePath) return; // 用户取消
      const r = await api.downloadAttachment(messageId, attachmentId, savePath);
      get().showToast("attachment.saved");
      void r;
    } catch (e) {
      get().showError(e);
    } finally {
      const rest = { ...get().downloadingAtts };
      delete rest[attachmentId];
      set({ downloadingAtts: rest });
    }
  },

  async refreshAttachments(messageId, silent = false) {
    try {
      const atts = await api.refreshAttachments(messageId);
      const mv = get().message;
      if (mv && mv.record.id === messageId) {
        // 开发阶段 相关改进：附件行落库后**立即重算 totalSize**（正文 UTF-8 字节 +
        // 附件解码字节和，与 core 投影同口径）——否则阅读窗残留提取前的旧值
        // （用户实测 219B 形态：附件 3.23MB 不计入）。投影层每次读取实时计算 +
        // 本处主动刷新，双路径保证无旧值。
        const bodyBytes = new TextEncoder().encode(mv.record.bodyText).length;
        const totalSize = bodyBytes + atts.reduce((acc, a) => acc + a.size, 0);
        set({
          message: {
            ...mv,
            record: {
              ...mv.record,
              attachments: atts,
              hasAttachments: atts.length > 0 || mv.record.hasAttachments,
              totalSize,
            },
          },
        });
      }
      if (!silent) get().showToast("attachment.refreshed");
      return atts;
    } catch (e) {
      // 相关改进：自动路径静默降级（不弹错）；手动刷新仍走既有错误弹窗
      if (!silent) get().showError(e);
      return null;
    }
  },

  markAttAutoTried(messageId) {
    set({ attAutoTried: { ...get().attAutoTried, [messageId]: true } });
  },

  async syncAccount(id) {
    const s = get();
    if (s.syncActive) return;
    // 2026-12-17 项目负责人：新一轮同步开始（按账号聚合的计数清零）
    mailNotifier.beginRound();
    pendingSyncFailed = "";
    set({ syncActive: true, syncStatus: "", view: "mail" });
    try {
      // 开发阶段 相关改进：单账号收取也走进度小窗编排（单账号模式）
      await api.syncAllSequential([id]);
      // F8（相关改进⑫）：本轮有失败（failed 事件已累计摘要）→ 错误浮出（状态条
      // + showError 同款），不再写「收取完成」假成功；有失败不触发新邮件通知。
      const failedMsg = pendingSyncFailed;
      pendingSyncFailed = "";
      // 2026-12-17 项目负责人：本轮收尾 → 按账号一条通知（开关/冷却/内容格式在 notifier 内）
      if (failedMsg) mailNotifier.discardRound();
      else mailNotifier.finishRound();
      if (failedMsg) {
        set({
          syncActive: false,
          syncStatus: `收取失败：${failedMsg}`,
          syncHuman: { kind: "failed", folder: null, pulled: get().syncHuman.pulled, detail: failedMsg, accountId: id },
        });
        get().showError(`收取失败：${failedMsg}`);
      } else {
        set({
          syncActive: false,
          syncStatus: "收取完成",
          syncHuman: { kind: "done", folder: null, pulled: get().syncHuman.pulled, detail: "", accountId: id },
        });
      }
    } catch (e) {
      // F8：编排命令聚合失败上抛（Err）——同款浮出，状态条同步错误文案。
      pendingSyncFailed = "";
      mailNotifier.discardRound();
      const msg = fmtError(e).tech;
      set({
        syncActive: false,
        syncStatus: `收取失败：${msg}`,
        syncHuman: { kind: "failed", folder: null, pulled: 0, detail: msg, accountId: id },
      });
      get().showError(e);
    } finally {
      // 相关改进：成功/失败（含编排 Err 上抛）都在 finally 刷新 folders+threads，
      // 不再让失败分支停在旧文件夹前缀（两阶段同步已把全量夹落库，UI 必须拉新）。
      try {
        await get().loadThreads(true);
        const sel = get().selectedAccountId;
        if (sel === id || sel == null) {
          const folders = get().normalizeFolders(await api.listFolders(id).catch(() => []));
          const st = get();
          set({
            accountFolders: { ...st.accountFolders, [id]: folders },
            ...(st.selectedAccountId === id ? { folders } : {}),
          });
        }
      } catch {
        /* 刷新失败不掩盖本轮同步错误 */
      }
    }
  },

  openCompose(init) {
    set({ composeOpen: true, composeInit: init ?? null });
  },
  setComposeTo(init) {
    set({ composeInit: init, composeOpen: true });
  },
  closeCompose() {
    set({ composeOpen: false, composeInit: null });
  },
  openWizard() {
    set({ wizardOpen: true });
  },
  closeWizard() {
    set({ wizardOpen: false });
  },

  async sendMail(dto, subject) {
    try {
      const receipt = await api.sendMail(dto);
      const s = get();
      set({
        outbox: [
          {
            outboxId: receipt.outboxId,
            accountId: dto.accountId,
            subject,
            state: receipt.state,
            detail: receipt.detail,
            ts: Date.now(),
          },
          ...s.outbox.slice(0, 49),
        ],
      });
      return receipt;
    } catch (e) {
      get().showError(e);
      return null;
    }
  },

  async retryOutbox(accountId) {
    try {
      await api.processOutbox(accountId, 10);
      get().showToast("outbox.retried");
      await get().loadThreads(true);
    } catch (e) {
      get().showError(e);
    }
  },

  showToast(msg, vars?, durationMs?) {
    if (toastTimer) clearTimeout(toastTimer);
    // P0 R2 热修：支持插值变量（App.tsx 渲染 t(s.toast, s.toastVars)）——
    // 服务器错误文本透传（folder.movePartialDetail {err}）。
    // 2026-12-30 R8：durationMs 可选（默认 2200）；移动回滚成功提示用 10000。
    set({ toast: msg, toastVars: vars ?? null });
    toastTimer = setTimeout(() => set({ toast: null, toastVars: null }), durationMs ?? 2200);
  },

  showError(e) {
    set({ err: fmtError(e) });
  },
  clearError() {
    set({ err: null });
  },

  /** 开发阶段 相关改进：folders 归一化——同 specialUse 多夹（映射/同步竞态产生的重复归档
   * 等）仅保留一个（优先当前选中者，否则首个），其余从 UI 状态移除（不落库）。
   * 渲染层单行 + 选中态单值，「点击联动选中」根除；数据层由 MappingDialog 二次
   * 收敛（开发阶段 相关改进）与 core 相关改进 分组修复兜底。 */
  normalizeFolders(folders: FolderDto[]): FolderDto[] {
    const seen = new Set<string>();
    const kept = new Set<number>();
    for (const f of folders) {
      if (!f.specialUse) continue;
      if (seen.has(f.specialUse)) continue;
      seen.add(f.specialUse);
      kept.add(f.id);
    }
    // 当前选中的重复夹优先保留
    const sel = get().selectedFolderId;
    if (sel != null && folders.some((f) => f.id === sel && f.specialUse)) {
      const sf = folders.find((f) => f.id === sel);
      if (sf?.specialUse && seen.has(sf.specialUse)) {
        const other = folders.find((f) => f.specialUse === sf.specialUse && f.id !== sel);
        if (other) kept.delete(other.id);
        kept.add(sel);
      }
    }
    return folders.filter((f) => !f.specialUse || kept.has(f.id));
  },

  async refreshAccounts() {
    try {
      const accounts = await api.listAccounts();
      set({ accounts });
    } catch (e) {
      get().showError(e);
    }
  },

  async refreshVipState() {
    // core 的 effective_account_limit：VIP 已激活且未过期 → -1（不限），否则免费档上限。
    // 失败不打扰用户（读不到上限时保守按免费档处理，权威拦截仍在 add_account）。
    try {
      const limit = await api.effectiveAccountLimit();
      set({ effectiveLimit: Number.isFinite(limit) ? limit : FREE_ACCOUNT_LIMIT });
    } catch (e) {
      console.error("[vip] effectiveAccountLimit 失败，按免费档处理", e);
      set({ effectiveLimit: FREE_ACCOUNT_LIMIT });
    }
  },

  async applyToolbar(buttons) {
    // 只保留池内 id，去重
    const pool = new Set<string>(TOOLBAR_POOL);
    const cleaned = buttons.filter((b, i) => pool.has(b) && buttons.indexOf(b) === i);
    set({ toolbar: cleaned });
    await get().saveUiPatch({ version: 1, buttons: cleaned });
  },

  async resetToolbar() {
    set({ toolbar: [...DEFAULT_TOOLBAR] });
    await get().saveUiPatch({ version: 1, buttons: DEFAULT_TOOLBAR });
  },

  async setAttPerPage(n) {
    // 开发阶段 相关改进：每页条数记忆——读-改-写整份 ui-config.json（保留工具栏字段）
    const per = [10, 20, 50].includes(n) ? n : 10;
    set({ attPerPage: per });
    await get().saveUiPatch({ attPerPage: per });
  },

  async saveUiPatch(patch) {
    // 开发阶段 相关改进：ui-config 局部补丁。
    // 开发阶段 附带⑨（相关改进）：改写为**以 store 内存态全量组装写盘**——原「读盘-合并-写」
    // 在高频路径（拖拽 up / 双击适宽 / 拖拽中 onMove）存在读改写竞态（晚到的旧
    // patch 覆盖新值 = 双击适宽 146 重启漂移 162 的根因）。ui-config 全部业务
    // 字段均存于 store 内存（toolbar/attPerPage/threadPerPage/sidebar*/reader*/
    // threadColWidths/imgDomains/plainTextRead），patch 参数覆盖后整份落盘，
    // 串行队列保持（写-写交叉根除）。
    const run = async () => {
      try {
        const st = get();
        const cfg: Record<string, unknown> = {
          version: 1,
          buttons: st.toolbar,
          attPerPage: st.attPerPage,
          threadPerPage: st.threadPerPage,
          sidebarWidth: st.sidebarWidth,
          sidebarCollapsed: st.sidebarCollapsed,
          readerLayout: st.readerLayout,
          readerCollapsed: st.readerCollapsed,
          readerWidth: st.readerWidth,
          readerHeight: st.readerHeight,
          threadColWidths: { ...st.threadColWidths },
          summaryOn: { ...st.summaryOn },
          updateCheckIntervalHours: st.updateCheckIntervalHours,
          updateCheckUnits: { ...st.updateCheckUnits },
          imgDomains: st.imgDomains,
          plainTextRead: st.plainTextRead,
          markReadOnOpen: st.markReadOnOpen,
          threadGroupOn: st.threadGroupOn,
          notifyOn: st.notifyOn,
          closeBehavior: st.closeBehavior,
          ...patch,
        };
        await api.uiConfigSet(JSON.stringify(cfg));
      } catch (e) {
        get().showError(e);
      }
    };
    uiPatchQueue = uiPatchQueue.then(run, run);
    await uiPatchQueue;
  },

  async toggleAccountExpanded(id) {
    // 开发阶段 相关改进：账号行手风琴——展开/收起该账号的文件夹树（同时选中账号）。
    // 2026-12-27 相关改进：改为多账户手风琴——expandedAccountIds 集合，
    // 允许多个账户同时展开；再点已展开账户仅收起该账户（不改当前选中账户/文件夹，
    // 其它展开账户保持）；展开未选中账户沿用既有“进入该账号（选收件箱）”行为。
    const cur = get().expandedAccountIds;
    if (cur.includes(id)) {
      set(expandedAccountsPatch(cur.filter((x) => x !== id)));
      return;
    }
    set(expandedAccountsPatch([...cur, id]));
    if (get().selectedAccountId !== id) {
      // selectAccount 会保留其它展开账户并把该账户追加为最近展开（镜像=id）
      await get().selectAccount(id);
    } else {
      // 已选中但文件夹树被折叠后重开：补载该账户 folders 到缓存/选中账户
      try {
        const folders = get().normalizeFolders(await api.listFolders(id));
        const st = get();
        set({
          accountFolders: { ...st.accountFolders, [id]: folders },
          ...(st.selectedAccountId === id ? { folders } : {}),
        });
      } catch (e) {
        get().showError(e);
      }
    }
  },

  multiSelect(threadId, mode) {
    // 开发阶段 开发阶段 相关改进 / 2026-12-27 相关改进：列表多选——
    // Ctrl toggle / Shift 区间 / plain 重置。
    // 相关改进：无修饰左键选中/打开过的邮件（openThread 写入 selectedThreadId 与
    // shiftAnchor）作为“待用锚点”；之后 Shift/Ctrl 点另一封时，先前那封成为锚点/多选
    // 第一项：
    // - Shift：以锚点到当前点击做连续范围（含两端，锚点保持，可连续扩展/收缩）；
    // - Ctrl：先前那封为已选第一项、当前点击追加为第二项；继续 Ctrl 追加/取消，
    //   锚点保持（取消锚点时迁移到剩余选集第一项）；
    // - 原有“先按 Shift/Ctrl 再点第一封”顺序保留（无待用锚点时首击即锚点）。
    // 进入多选只清空阅读区内容（clearReaderPatch），布局/分栏/宽度不变（App.tsx
    // readerLayoutVisibility 不再用 multiMode 隐藏阅读区）。
    const cur = get().multiSelectedIds;
    const ids = get().threads.map((t) => t.threadId);
    // 令牌递增使已发出的 openThread 响应失效，避免迟到详情回填。
    const clearReader = () => {
      readerSeq++;
      return clearReaderPatch();
    };
    if (mode === "reset") {
      set({ ...clearReader(), multiSelectedIds: [threadId], shiftAnchor: threadId });
      return;
    }
    if (mode === "toggle") {
      const prev = get().selectedThreadId;
      const seed =
        cur.length === 0 && prev != null && prev !== threadId && ids.includes(prev) ? prev : null;
      const out = toggleSelection(cur, threadId, get().shiftAnchor, ids, seed);
      set({ ...clearReader(), multiSelectedIds: out.selected, shiftAnchor: out.anchor });
      return;
    }
    // range
    const out = rangeSelection(cur, get().shiftAnchor, threadId, ids);
    set({ ...clearReader(), multiSelectedIds: out.selected, shiftAnchor: out.anchor });
  },

  toggleMultiSelectAt(id, opts) {
    // 0.8.21：多选点击分派兼容包装（与 multiSelect 同语义；支持显式 orderedIds）。
    // 2026-12-27 相关改进：Ctrl/Shift 统一走 threadSelection 新锚点语义
    // （先前选中/打开的那封为锚点/多选第一项；Ctrl 追加/取消保序、锚点保持）。
    const cur = get().multiSelectedIds;
    const orderedIds = opts?.orderedIds ?? get().threads.map((t) => t.threadId);
    readerSeq++;
    if (opts?.shift) {
      const out = rangeSelection(cur, get().shiftAnchor, id, orderedIds);
      set({ ...clearReaderPatch(), multiSelectedIds: out.selected, shiftAnchor: out.anchor });
      return;
    }
    const prev = get().selectedThreadId;
    const seed =
      cur.length === 0 && prev != null && prev !== id && orderedIds.includes(prev) ? prev : null;
    const out = toggleSelection(cur, id, get().shiftAnchor, orderedIds, seed);
    set({ ...clearReaderPatch(), multiSelectedIds: out.selected, shiftAnchor: out.anchor });
  },

  clearMultiSelect() {
    set({ multiSelectedIds: [], batchDeleteAsk: false, shiftAnchor: null });
  },

  setBatchDeleteAsk(v) {
    set({ batchDeleteAsk: v });
  },

  setMoveAsk(v, mode, threadId = null) {
    // 开发阶段 相关改进：转移/复制确认开关（mode=move|copy；多选态 MoveDialog 批量执行）
    // P0 2026-12-22：透传右键所指行 threadId（null=Toolbar/multibar/hotkey 触发）
    set({ moveAsk: v, moveAskMode: mode ?? "move", moveAskThreadId: threadId });
  },

  async runMoveAsk(targetFolderId) {
    // 开发阶段 相关改进：MoveDialog 确认执行——move/copy 按 moveAskMode；单封/批量统一
    //（多选集逐封 move_message/copy_message；单封用当前打开邮件）。
    // P0 2026-12-22：右键所指行优先（未打开态 s.message==null 也可转移）——
    // P0 v5 修订：优先级 = 多选集(>1) > 右键所指行 > 多选集(=1) > 当前打开件。
    const mode = get().moveAskMode;
    const ctxTid = get().moveAskThreadId;
    const ctxTarget =
      ctxTid != null
        ? (() => {
          const th = get().threads.find((x) => x.threadId === ctxTid);
          return th ? { tid: th.threadId, mid: th.lastMessageId } : null;
        })()
        : null;
    // P0 v5 修复（项目负责人 v4-r2 实测「多选 4 封右键转移只移 1 封」根因）：
    // 旧优先级 = 右键所指行 > 多选集 —— 多选 4 封后右键任一行，moveAskThreadId
    // 把集合收窄成单条。新优先级 = **多选集 >1 时集合优先**，右键所指行仅在
    // 单封态（无多选/单选）生效（所指定语义保留：未打开态右键单封）。
    const selTids = get().multiSelectedIds.length > 0 ? [...get().multiSelectedIds] : [];
    const mapSel = () =>
      selTids
        .map((tid) => ({
          tid,
          mid: get().threads.find((x) => x.threadId === tid)?.lastMessageId,
        }))
        .filter((x): x is { tid: number; mid: number } => typeof x.mid === "number");
    const targets: Array<{ tid: number | null; mid: number }> =
      selTids.length > 1
        ? mapSel()
        : ctxTarget
        ? [ctxTarget]
        : selTids.length > 0
        ? mapSel()
        : get().message
          ? [{ tid: get().selectedThreadId, mid: get().message!.record.id }]
          : [];
    if (targets.length === 0) {
      // P0 R2 热修（吞错点 A）：不再静默 return——显式提示「未选中可移动邮件」。
      set({ moveAsk: false, moveAskThreadId: null });
      get().showToast("folder.moveNoTarget");
      return;
    }
    let failed = 0;
    let lastErr = "";
    const okMids = new Set<number>();
    const failMids = new Set<number>();
    if (mode === "copy") {
      // 同账号复制保持既有 copy_message 路径（相关改进 跨账号复制走 copyMessagesToAccount）
      for (const { mid } of targets) {
        try {
          await api.copyMessage(mid, targetFolderId);
          okMids.add(mid);
        } catch (e) {
          failed++;
          lastErr = errorText(e);
          failMids.add(mid);
        }
      }
    } else {
      // 2026-12-27 相关改进：同账号移动改本地先行——一次批量 IPC，本地已迁移即返回；
      // 不等 IMAP（后台失败通过 win-move-async-result 事件 + 本地回滚处理）。
      try {
        const accepted = await localFirstMove(targets.map((x) => x.mid), targetFolderId);
        for (const id of accepted.moved) okMids.add(id);
        for (const id of accepted.alreadyInTarget) okMids.add(id);
        for (const { mid } of targets) {
          if (!okMids.has(mid)) {
            failed++;
            failMids.add(mid);
          }
        }
      } catch (e) {
        failed = targets.length;
        lastErr = errorText(e);
        for (const { mid } of targets) failMids.add(mid);
      }
    }
    // 0.8.21：仅当当前打开详情 message 在成功移动集合时关闭（copy 保持旧行为）；
    // 多选转移失败项保留选中（重试/提示），成功项移出选中。
    const curMsg = get().message;
    const selTid = get().selectedThreadId;
    const closeDetail =
      mode === "copy" ||
      (curMsg != null && okMids.has(curMsg.record.id)) ||
      (selTid != null && targets.some((x) => x.tid === selTid && okMids.has(x.mid)));
    if (closeDetail) readerSeq++;
    const nextSel = mode === "move" && selTids.length > 0
      ? selTids.filter((tid) => {
        const lm = get().threads.find((x) => x.threadId === tid)?.lastMessageId;
        // 找不到行（已不可见）→ 交给 loadThreads prune；失败项保留
        return lm == null || !okMids.has(lm) || failMids.has(lm);
      })
      : [];
    set({
      moveAsk: false,
      moveAskThreadId: null,
      multiSelectedIds: nextSel,
      shiftAnchor: nextSel.length > 0 ? get().shiftAnchor : null,
      ...(closeDetail ? clearReaderPatch() : {}),
      dropAskTarget: null,
    });
    if (failed > 0) {
      // P0 R2 热修：失败 toast 携带最后一条服务器错误文本（截断 160 字符）。
      get().showToast("folder.movePartialDetail", { err: clipErr(lastErr) });
    }
    else get().showToast(mode === "copy" ? "folder.copied" : "folder.moved");
    await get().loadThreads(true);
  },

  setDropAskTarget(folderId: number | null) {
    // 开发阶段 相关改进：拖拽多选到文件夹确认（Sidebar onDrop → ConfirmDialog）
    set({ dropAskTarget: folderId });
  },

  async dropThreadsToFolder(threadIds, targetFolderId) {
    // 2026-12-27 相关改进：侧栏 drop 统一路由。
    // 同账号 → 既有移动（现走 local-first 批量）；跨账号 → 目标必须 IMAP（POP3/Gmail/JMAP
    // 直接拒绝提示），IMAP 则先弹确认框（ConfirmDialog），确认后调用 copy_messages_to_account；
    // 取消不执行；源账号零改动。
    const tids = Array.from(new Set(threadIds));
    if (tids.length === 0) return;
    const st = get();
    const target = findFolderInState(st, targetFolderId);
    if (!target) {
      get().showToast("folder.dropForbiddenNotFound");
      return;
    }
    if (target.isSelectable === false) {
      get().showToast("folder.dropForbiddenContainer");
      return;
    }
    if (!(target.remoteName ?? "").trim()) {
      get().showToast("folder.dropForbiddenNoRemote");
      return;
    }
    const rows = tids
      .map((tid) => st.threads.find((x) => x.threadId === tid))
      .filter((x): x is NonNullable<typeof x> => !!x);
    const srcAids = Array.from(new Set(rows.map((r) => r.accountId)));
    if (srcAids.length > 1) {
      get().showToast("folder.dropForbiddenCrossAccount");
      return;
    }
    const sourceAid = srcAids[0] ?? st.selectedAccountId;
    if (sourceAid == null) {
      get().showToast("toast.moveFailed");
      return;
    }
    if (sourceAid === target.accountId) {
      // 同账号仍走移动（move_messages_local_first：本地先行，后台 IMAP 失败回滚）
      await get().moveThreadsTo(tids, targetFolderId);
      return;
    }
    const targetAcc = st.accounts.find((a) => a.id === target.accountId) ?? null;
    if (!targetAcc || (targetAcc.provider ?? "").toLowerCase() !== "imap") {
      // target account 非 IMAP：前端直接拒绝（后端 copy 命令仍会拒绝兜底）
      get().showToast("folder.dropForbiddenNotImap", {
        account: targetAcc?.displayName || targetAcc?.email || String(target.accountId),
      });
      return;
    }
    const { pairs } = await resolveThreadMessagePairs(
      get().threads,
      get().selectedFolderId,
      get().searchActive,
      tids,
    );
    const messageIds = Array.from(new Set(pairs.map((p) => p.mid)));
    if (messageIds.length === 0) {
      get().showToast("toast.moveFailed");
      return;
    }
    const sourceAcc = st.accounts.find((a) => a.id === sourceAid) ?? null;
    set({
      dropAskTarget: null,
      crossCopyAsk: {
        messageIds,
        targetFolderId,
        sourceAccountId: sourceAid,
        targetAccountId: target.accountId,
        sourceLabel: sourceAcc?.displayName || sourceAcc?.email || String(sourceAid),
        targetLabel: targetAcc.displayName || targetAcc.email,
      },
    });
  },

  cancelCrossCopy() {
    // 取消确认框：不调用 copy、源/目标均不改动
    set({ crossCopyAsk: null });
  },

  async runCrossCopy() {
    // 2026-12-27 相关改进：确认后跨账号复制（仅 IMAP APPEND；源保留）。
    const ask = get().crossCopyAsk;
    if (!ask) return;
    set({ crossCopyAsk: null });
    try {
      const res = await api.copyMessagesToAccount({
        messageIds: ask.messageIds,
        targetFolderId: ask.targetFolderId,
      });
      // 刷新目标账号未读投影；若当前正查看目标账号/目标夹则立即按本地库刷新列表
      try {
        const json = await api.folderUnreadCounts(ask.targetAccountId);
        const rows = JSON.parse(json) as Array<{ folderId: number; unread: number }>;
        set({ folderUnread: mergeFolderUnread(get().folderUnread, rows) });
      } catch {
        /* 未读刷新失败不影响复制结果 */
      }
      const st = get();
      if (
        st.selectedAccountId === ask.targetAccountId &&
        (st.selectedFolderId === res.targetFolderId || st.selectedFolderId == null)
      ) {
        await st.loadThreads(true);
      }
      if (res.failed.length > 0) {
        const lang = get().lang;
        const errors = res.failed
          .map((f) => translate(lang, "folder.crossCopyFailedItem", { id: f.messageId, err: f.error }))
          .join("; ");
        const user = translate(lang, "folder.crossCopyPartial", {
          copied: res.copied.length,
          skipped: res.skipped.length,
          failed: res.failed.length,
          errors,
        });
        set({
          err: {
            user,
            tech: res.failed.map((f) => `${f.messageId}: ${f.error}`).join("\n"),
          },
        });
      } else {
        get().showToast("folder.crossCopyDone", {
          copied: String(res.copied.length),
          skipped: String(res.skipped.length),
        });
      }
    } catch (e) {
      // 调用级拒绝（目标非 IMAP/OAuth2/缺凭据等）：后端原文直接呈现
      const err = errorText(e);
      set({ err: { user: err, tech: err } });
    }
  },

  async handleWinMoveAsyncResult(ev) {
    // 2026-12-27 相关改进：后台异步移动失败事件（成功静默不发事件）。
    // 1) 按 batchId 去重（Tauri 事件可能 replay）；2) 用后端 message 展示具体报错与
    // 「已移回」提示（rollback_partial 追加 rollbackFailed 明细）；3) 按本地库刷新当前
    // 账号列表/未读（源/目标同账号；已回滚的邮件回到源夹）。
    if (!ev || !ev.batchId) return;
    if (get().winMoveHandledBatchIds.includes(ev.batchId)) return;
    set({
      winMoveHandledBatchIds: [...get().winMoveHandledBatchIds, ev.batchId].slice(-200),
    });
    const rb = ev.rollbackFailed ?? [];
    const lang = get().lang;
    const message = String(ev.message ?? "");
    const extra = rb
      .filter((f) => !message.includes(f.error))
      .map((f) => translate(lang, "folder.moveFailedItem", { id: f.messageId, err: f.error }))
      .join("; ");
    const tech = [
      ...(ev.failed ?? []).map((f) => `${f.messageId}: ${f.error}`),
      ...rb.map((f) => `${f.messageId}: ${f.error}`),
      ...(ev.cleanupErrors ?? []),
    ].join("\n");
    // 2026-12-30 R8 修复①：全部已自动移回（rollback_failed 为空）＝信息性通知 →
    // 非阻塞 toast（10s 自动消失），替代常驻模态（r8 实测 errPresent 恒 21.2s、
    // 「确定」按钮 UIA 未命中——模态主按钮文案是「关闭」非「确定」）；
    // 仅仍有未移回项（rollback_partial）才走常驻模态（需用户手动核对）。
    if (rb.length === 0) {
      get().showToast("folder.moveRolledBack", { message }, 10000);
    } else {
      set({ err: { user: extra ? `${message} ${extra}` : message, tech: tech || message } });
    }
    // 2026-12-30 R8 修复②：提示与刷新解耦——旧实现徽章查询与列表 reload 同在一个
    // try 内，folderUnreadCounts 一旦拒绝（catch 直接 return 语义）loadThreads 被整体
    // 跳过 ⇒ 列表残留不自愈（r8「徽章已归零但 Notes 列表 21.2s 残留」的代码级缺口）。
    // 现两步各自独立，列表刷新不再被徽章失败吞掉。
    try {
      if (ev.accountId != null) {
        const json = await api.folderUnreadCounts(ev.accountId);
        const rows = JSON.parse(json) as Array<{ folderId: number; unread: number }>;
        set({ folderUnread: mergeFolderUnread(get().folderUnread, rows) });
      }
    } catch {
      /* 徽章刷新失败静默（列表刷新在下方独立执行） */
    }
    if (ev.accountId != null && get().selectedAccountId === ev.accountId) {
      try {
        await get().loadThreads(true);
      } catch {
        /* 刷新失败不覆盖已展示的失败提示 */
      }
    }
  },

  setJunkAsk(v, threadId = null) {
    // 开发阶段 相关改进：垃圾/非垃圾确认（Toolbar junk 按钮触发；kind 定文案与目标）
    // 相关改进⑧：透传右键所指 threadId（确认框作用于所指行）
    set({ junkAskKind: v, junkAsk: v != null, unjunkAsk: v === "unjunk", junkAskThreadId: threadId });
  },

  async runJunkMove() {
    // 开发阶段 相关改进：标记垃圾/非垃圾执行——定位 special_use 目标（junk↔inbox）→
    // flags（Junk 文案走 DELETED+junk 现状位）+ 逐封 move_message（远端先行）
    // → 清多选 → 刷新。单封/批量统一（多选集优先）。
    const kind = get().junkAskKind;
    if (kind == null) return;
    const folders = get().folders;
    const findSpecial = (su: "junk" | "inbox") =>
      folders.find((f) => f.specialUse === su)?.id ?? null;
    const targetId = kind === "junk" ? findSpecial("junk") : findSpecial("inbox");
    if (targetId == null) {
      get().showToast("folder.junkMissing");
      set({ junkAskKind: null, junkAsk: false, unjunkAsk: false, junkAskThreadId: null });
      return;
    }
    // 相关改进⑧：右键所指行优先（确认框语义 = 作用于所指邮件）；
    // 其次多选批量；再次当前打开件（工具栏入口）。
    const askTid = get().junkAskThreadId;
    const targets = get().multiSelectedIds.length > 0
      ? [...get().multiSelectedIds]
      : askTid != null
        ? [askTid]
        : get().message
          ? [get().selectedThreadId]
          : [];
    let failed = 0;
    let fallback = 0;
    let lastErr = "";
    // 开发阶段 追加20：源夹语义——已删除夹内标记垃圾时，move 失败**不得降级软删**
    //（软删到已删 = 验收方实测「毫无变化」根因），改为明确错误透出。
    // 相关改进⑦：取消垃圾（unjunk）方向同口径——DELETED 软删降级会把
    // 邮件从垃圾夹隐藏又不入收件箱（跨夹移动不可降级），失败按「具体失败点」
    // 明确报错。
    const srcFolder = get().folders.find((f) => f.id === get().selectedFolderId);
    const noFallback = srcFolder?.specialUse === "trash" || kind === "unjunk";
    // trash 源夹分支仅由真实 trash 夹触发（unjunk 只禁用降级，不走 trash 定位）
    const trashFid = srcFolder?.specialUse === "trash"
      ? folders.find((f) => f.specialUse === "trash")?.id ?? null
      : null;
    // 相关改进⑩（真根因）：已删除夹视图行是 thread 聚合——
    // th.lastMessageId 可能指向**其他夹**（如 INBOX）的版本：验收方实测点了
    // 「标记垃圾」后视图那封纹丝不动（实际移动了 INBOX 副本到垃圾夹）=
    // 「无反应」真根因。修复：trash 源夹场景改为**定位源夹内该 thread 的
    // 消息逐封移动**——视图所见即所移。（MessageDto 无 threadId 字段——
    // 按 subject 等值定位：thread 归并键 = norm_subject，同夹内可靠。）
    // 相关改进⑦：推广到**全部夹**（开发阶段 仅 trash 生效）——验收方实测
    // 收件箱内右键标记垃圾同样错移跨夹副本（thread「来自qq.com的退信」
    // 收件箱/垃圾夹双副本，lastMessageId 指向垃圾夹版本 → COPY junk→junk
    // 被拒）。口径：当前夹内按 subject 等值定位该 thread 的消息；无命中
    // 再回落 lastMessageId（兼容空夹/虚拟行）。
    let trashMsgs: Array<{ id: number; subject: string | null; flags?: number }> | null = null;
    // ⑦通用源夹清单（当前选中夹；单次拉取缓存）
    const curFid = get().selectedFolderId;
    let curMsgs: Array<{ id: number; subject: string | null }> | null = null;
    for (const tid of targets) {
      if (tid == null) continue;
      const th = get().threads.find((x) => x.threadId === tid);
      let msgIds: number[] = [];
      if (trashFid != null) {
        if (trashMsgs == null) {
          trashMsgs = (await api.listMessages(trashFid, 0, 10_000)) as Array<{
            id: number;
            subject: string | null;
            flags?: number;
          }>;
        }
        const subj = th?.subject ?? "";
        msgIds = trashMsgs
          .filter((m) => subj.length > 0 && m.subject != null && m.subject === subj)
          .map((m) => m.id);
        // 2026-12-13（验收方实测 v0.8.4）：已删除视图是「trash 夹 ∪ DELETED 位」并集
        //（见 loadThreads delView 合并），DELETED 位会话的消息物理上仍在原夹
        //（如收件箱）——trash 夹里查不到属正常，此前直接判失败即「标记垃圾
        // 必报『该会话在已删除夹中没有邮件』」。改为与非 trash 分支同口径：
        // 无 subject 命中则回落 lastMessageId（视图所见那封），仍无可移才计失败。
        if (msgIds.length === 0 && th?.lastMessageId != null) {
          msgIds = [th.lastMessageId];
        }
        if (msgIds.length === 0) {
          failed++;
          lastErr = "该会话在已删除夹中没有可移动的邮件";
          continue;
        }
      } else {
        if (!th) {
          failed++;
          continue;
        }
        // ⑦通用「所见即所移」：当前夹内 subject 等值定位（含单封夹直命中）
        if (curFid != null) {
          if (curMsgs == null) {
            curMsgs = (await api.listMessages(curFid, 0, 10_000)) as Array<{
              id: number;
              subject: string | null;
            }>;
          }
          const subj = th.subject ?? "";
          if (subj.length > 0) {
            const hit = curMsgs.filter((m) => m.subject != null && m.subject === subj).map((m) => m.id);
            if (hit.length > 0) msgIds = hit;
          }
        }
        if (msgIds.length === 0) msgIds = [th.lastMessageId];
      }
      for (const mid of msgIds) {
        try {
          // 2026-12-27 相关改进：标记垃圾的移动也走本地先行（本地受理即返回）
          const accepted = await localFirstMove([mid], targetId);
          // 与旧 move_message 一样把已被本地受理的 id 视为成功（含已在目标夹）
          if (!accepted.moved.includes(mid) && !accepted.alreadyInTarget.includes(mid)) {
            throw new Error("移动未受理");
          }
          // 2026-12-13（验收方实测 v0.8.4）：已删除视图 = trash 夹 ∪ DELETED 位。
          // 从该视图标记垃圾时，消息物理上在原夹（如收件箱）且带 DELETED 位——
          // 只做 MOVE 会「移走了但仍在已删除视图里」，用户感知为「点了没反应」。
          // 故移动成功后同步清 DELETED 位（清除失败不影响移动结果，下次同步收敛）。
          // flags 来源两段：①trash 夹清单里同 id 的行；②回落 lastMessageId 时该封
          // 不在 trash 清单中，需向门面补读（get_message）——否则「带 DELETED 位
          // 但物理在收件箱」这一支永远拿不到 flags，位就清不掉（视图仍可见）。
          let fOld = trashMsgs?.find((m) => m.id === mid)?.flags;
          if (fOld == null) {
            try {
              fOld = (await api.getMessage(mid))?.record?.flags;
            } catch {
              fOld = undefined;
            }
          }
          if (fOld != null && (fOld & MsgFlags.DELETED) !== 0) {
            try {
              await api.setMessageFlags(mid, fOld & ~MsgFlags.DELETED);
            } catch {
              /* 静默：移动已生效，位清除失败由下次同步收敛 */
            }
          }
        } catch (e) {
          if (noFallback) {
            failed++;
            lastErr = e instanceof Error ? e.message : String(e);
          } else {
            // 开发阶段：远端不可达（离线/demo 账户）→ 降级既有软删口径（DELETED 位，
            // set_message_flags 本地即时 + sync_op；已删除夹视图可见，联网后可回放）
            try {
              await api.setMessageFlags(mid, MsgFlags.DELETED);
              fallback++;
            } catch {
              failed++;
            }
          }
        }
      }
    }
    set({ junkAskKind: null, junkAsk: false, unjunkAsk: false, junkAskThreadId: null, multiSelectedIds: [], shiftAnchor: null });
    if (get().message) {
      readerSeq++;
      set(clearReaderPatch());
    }
    if (failed > 0) {
      // 开发阶段 追加20：明确错误而非静默（含已删除夹场景的直接移动失败明细）
      get().showError(new Error(lastErr || "移动到垃圾邮件夹失败（远端不可达或服务器拒绝）"));
    } else if (fallback > 0) get().showToast("toolbar.junkMarkedOffline");
    else get().showToast("folder.junkMoved");
    await get().loadThreads(true);
  },

  async moveMessageTo(targetFolderId) {
    // 2026-12-27 相关改进：单封移动 = 本地先行（本地迁移提交即返回，不等 IMAP；
    // 后台失败由 win-move-async-result 事件回滚+提示）。UI 收到回执后立即刷新列表/未读。
    const mv = get().message;
    if (!mv) return;
    try {
      await localFirstMove([mv.record.id], targetFolderId);
      readerSeq++;
      set({ moveAsk: false, moveAskThreadId: null, ...clearReaderPatch() });
      get().showToast("folder.moved");
      await get().loadThreads(true);
    } catch (e) {
      get().showError(e);
    }
  },

  async moveSelectedTo(targetFolderId) {
    // 2026-12-27 相关改进：多选批量转移 = 单次 local-first 批量 IPC（本地先行）。
    const ids = [...get().multiSelectedIds];
    if (ids.length === 0) return;
    const mids = ids
      .map((tid) => get().threads.find((x) => x.threadId === tid)?.lastMessageId)
      .filter((x): x is number => typeof x === "number");
    if (mids.length === 0) {
      get().showToast("toast.moveFailed");
      return;
    }
    try {
      await localFirstMove(mids, targetFolderId);
      set({ multiSelectedIds: [], shiftAnchor: null });
      get().showToast("folder.moved");
    } catch (e) {
      get().showToast("folder.movePartialDetail", { err: clipErr(errorText(e)) });
    }
    await get().loadThreads(true);
  },

  async moveThreadsTo(threadIds, targetFolderId) {
    // Windows 0.8.21（相关改进）：多选/拖拽批量移动到文件夹——单次批量 IPC。
    // 1) 所见即所移：当前夹内按 subject 等值定位消息（同 runJunkMove 口径），
    //    无命中回落 thread.lastMessageId（搜索/聚合视图直接走 lastMessageId）；
    // 2) 单次 api.moveMessagesLocalFirst（本地先行、非逐条 loop）→ 本地迁移提交即返回，
    //    后台 IMAP 失败由 win-move-async-result 事件回滚并提示（成功静默）；
    // 3) 受理回执 moved/alreadyInTarget 视为成功；缺失/未受理项保留选中并 toast；
    // 4) 仅当前打开详情 message 在成功移动集合时关闭（避免详情悬挂）。
    if (moveBatchInFlight) {
      return;
    }
    const uniqTids = Array.from(new Set(threadIds));
    if (uniqTids.length === 0) {
      return;
    }
    moveBatchInFlight = true;
    try {
      const st = get();
      const { pairs, missing } = await resolveThreadMessagePairs(
        st.threads,
        st.selectedFolderId,
        st.searchActive,
        uniqTids,
      );
      if (pairs.length === 0) {
        set({ dropAskTarget: null, moveAsk: false, moveAskThreadId: null });
        get().showToast("toast.moveFailed");
        return;
      }
      let accepted: WinMoveAccepted;
      try {
        accepted = await localFirstMove(pairs.map((p) => p.mid), targetFolderId);
      } catch (e) {
        // 受理期 reject（校验/本地事务失败）：零本地改动，错误原文透传。
        set({ dropAskTarget: null, moveAsk: false, moveAskThreadId: null });
        get().showToast("toast.movePartialDetail", { err: clipErr(errorText(e)) });
        return;
      }
      const movedSet = new Set<number>([
        ...(accepted.moved ?? []),
        ...(accepted.alreadyInTarget ?? []),
      ]);
      const failedTids = new Set<number>(missing);
      for (const p of pairs) {
        if (!movedSet.has(p.mid)) failedTids.add(p.tid);
      }
      const now = get();
      const prevSel = now.multiSelectedIds;
      const failedCount = failedTids.size;
      const batchSet = new Set(uniqTids);
      // 选中保留：本批次失败项留在选中；成功项移除；非本批次选中不动
      const nextSel = prevSel.filter((tid) => !batchSet.has(tid) || failedTids.has(tid));
      // 仅当当前打开详情 message 在成功移动集合时关闭
      const curMsg = now.message;
      const closeDetail =
        (curMsg != null && movedSet.has(curMsg.record.id)) ||
        (now.selectedThreadId != null &&
          batchSet.has(now.selectedThreadId) &&
          pairs.some((p) => p.tid === now.selectedThreadId && movedSet.has(p.mid)));
      if (closeDetail) readerSeq++;
      const anchor = now.shiftAnchor;
      const nextAnchor =
        anchor == null
          ? null
          : nextSel.includes(anchor) || !batchSet.has(anchor)
            ? anchor
            : null;
      set({
        multiSelectedIds: nextSel,
        shiftAnchor: nextAnchor,
        moveAsk: false,
        moveAskThreadId: null,
        dropAskTarget: null,
        ...(closeDetail ? clearReaderPatch() : {}),
      });
      if (failedCount > 0) {
        // 受理回执未覆盖的项（缺失 thread/未受理）保留选中；后台失败走异步事件。
        get().showToast("toast.movePartialDetail", { err: "" });
      } else {
        get().showToast("toast.moveDone");
      }
      await get().loadThreads(true);
    } finally {
      moveBatchInFlight = false;
    }
  },

  async markFlag(messageId, bit, on) {
    // 开发阶段 相关改进：单封标记（既有 set_message_flags sync_op 链；STORE 回放 开发阶段 已上线）
    try {
      let tid: number | null = null;
      let base: number | null = null;
      for (const t of get().threads) {
        if (t.lastMessageId === messageId) {
          tid = t.threadId;
          base = t.flags;
          break;
        }
      }
      if (base == null || tid == null) return;
      const next = on ? base | bit : base & ~bit;
      await api.setMessageFlags(messageId, next);
      // 相关改进：标记已读成功 → 停止托盘闪烁（静态普通图标）
      if (bit === 1 && on) void api.trayBlinkAck().catch(() => {});
      // 开发阶段 追加19：标记未读生效修复——「打开过」的 readSet 内存残留压过
      // unreadCount 投影（未读徽章永不复现 = 验收方实测多次点击无效根因）；
      // 标记未读时清该会话 readSet，渲染恢复未读。
      if (bit === 1 && !on) {
        const rs = { ...get().readSet };
        delete rs[tid];
        set({ readSet: rs });
      }
      await get().loadThreads(true);
    } catch (e) {
      get().showError(e);
    }
  },

  async markSelectedFlag(bit, on) {
    // 开发阶段 相关改进：批量标记（多选集逐封；与批量删除同模式）
    const ids = [...get().multiSelectedIds];
    if (ids.length === 0) return;
    let failed = 0;
    let succeeded = 0;
    for (const tid of ids) {
      const th = get().threads.find((x) => x.threadId === tid);
      if (!th) {
        failed++;
        continue;
      }
      try {
        const next = on ? th.flags | bit : th.flags & ~bit;
        await api.setMessageFlags(th.lastMessageId, next);
        succeeded++;
      } catch {
        failed++;
      }
    }
    // 相关改进：批量标记已读仅在至少一封成功时 → 停止托盘闪烁（静态普通图标）；
    // 全部失败不得 ack（否则“标记已读失败却停止闪烁”）。
    if (bit === 1 && on && succeeded > 0) void api.trayBlinkAck().catch(() => {});
    set({ multiSelectedIds: [], shiftAnchor: null });
    // 开发阶段 追加19：批量标记未读同步清 readSet（同单封口径）
    if (bit === 1 && !on) {
      const rs = { ...get().readSet };
      for (const tid of ids) delete rs[tid];
      set({ readSet: rs });
    }
    if (failed > 0) get().showToast("folder.movePartial");
    await get().loadThreads(true);
  },

  async batchDeleteSelected() {
    // 开发阶段 相关改进：批量软删——循环既有 set_message_flags（单封口径，
    // 本地即时 + sync_op 入队；列表规模（单文件夹 < 数百封）性能足够，
    // core 批量用例不作本轮引入，报告说明选择）。
    const s = get();
    const ids = s.multiSelectedIds;
    if (ids.length === 0) return;
    let failed = 0;
    const deletedMids: number[] = [];
    for (const threadId of ids) {
      const th = s.threads.find((t) => t.threadId === threadId);
      if (!th) {
        failed++;
        continue;
      }
      try {
        await api.setMessageFlags(th.lastMessageId, th.flags | MsgFlags.DELETED);
        deletedMids.push(th.lastMessageId);
      } catch {
        failed++;
      }
    }
    const okN = ids.length - failed;
    set({ multiSelectedIds: [], batchDeleteAsk: false });
    // 2026-12-24：成功删除的邮件命中当前详情 → 立即清空并作废在途打开请求
    const delPatch = clearReaderIfMessageDeleted(get(), deletedMids);
    if (Object.keys(delPatch).length > 0) {
      readerSeq++;
      set(delPatch);
    }
    await get().loadThreads(true);
    if (failed > 0) {
      get().showToast("toolbar.batchDeletedPartial");
    } else {
      get().showToast("toolbar.batchDeleted");
    }
    void okN;
  },

  saveListScroll(top) {
    set({ listScrollTop: top });
  },

  async markMessage(messageId, addBits, toastKey) {
    const s = get();
    const m = s.message;
    try {
      const next = (m && m.record.id === messageId ? m.record.flags : 0) | addBits;
      await api.setMessageFlags(messageId, next);
      // 相关改进：标记已读（SEEN 位）成功 → 停止托盘闪烁（静态普通图标）
      if ((addBits & 1) !== 0) void api.trayBlinkAck().catch(() => {});
      get().showToast(toastKey);
      // 2026-12-24：命中当前详情即清空并作废在途打开请求（本地即时生效）
      const delPatch = clearReaderIfMessageDeleted(get(), [messageId]);
      if (Object.keys(delPatch).length > 0) {
        readerSeq++;
        set(delPatch);
      }
      await get().loadThreads(true);
    } catch (e) {
      get().showError(e);
    }
  },

  async deleteMessageById(messageId, curFlags, toastKey) {
    // 相关改进：右键菜单删除 = 既有 set_message_flags 软删口径（sync_op 入队，
    // 服务端 STORE 回放 开发阶段）；阅读窗正开着这封则一并关闭。
    try {
      await api.setMessageFlags(messageId, curFlags | MsgFlags.DELETED);
      get().showToast(toastKey);
      // 2026-12-24：命中当前详情即清空并作废在途打开请求
      const delPatch = clearReaderIfMessageDeleted(get(), [messageId]);
      if (Object.keys(delPatch).length > 0) {
        readerSeq++;
        set(delPatch);
      }
      await get().loadThreads(true);
    } catch (e) {
      get().showError(e);
    }
  },

  async syncAllAccounts() {
    const s = get();
    if (s.syncActive) return;
    // 2026-12-17 项目负责人：新一轮同步开始（按账号聚合的计数清零）
    mailNotifier.beginRound();
    pendingSyncFailed = "";
    set({ syncActive: true, syncStatus: "", view: "mail" });
    try {
      // 开发阶段 相关改进：逐账号顺序编排（进度子窗；前一完成再下一个）
      await api.syncAllSequential(s.accounts.map((a) => a.id));
      // F8（相关改进⑫）：本轮有失败 → 错误浮出（状态条 + showError 同款），
      // 不再写「全部收取完成」假成功；有失败不触发新邮件通知。
      const failedMsg = pendingSyncFailed;
      pendingSyncFailed = "";
      // 2026-12-17 项目负责人：本轮收尾 → 每账号一条通知（开关/冷却/内容格式在 notifier 内）
      if (failedMsg) mailNotifier.discardRound();
      else mailNotifier.finishRound();
      if (failedMsg) {
        set({
          syncActive: false,
          syncStatus: `收取失败：${failedMsg}`,
          syncHuman: { kind: "failed", folder: null, pulled: get().syncHuman.pulled, detail: failedMsg, accountId: null },
        });
        get().showError(`收取失败：${failedMsg}`);
      } else {
        set({
          syncActive: false,
          syncStatus: "全部收取完成",
          syncHuman: { kind: "done", folder: null, pulled: get().syncHuman.pulled, detail: "", accountId: null },
        });
      }
    } catch (e) {
      // F8：编排命令聚合失败上抛（Err）——同款浮出，状态条同步错误文案。
      pendingSyncFailed = "";
      mailNotifier.discardRound();
      const msg = fmtError(e).tech;
      set({
        syncActive: false,
        syncStatus: `收取失败：${msg}`,
        syncHuman: { kind: "failed", folder: null, pulled: 0, detail: msg, accountId: null },
      });
      get().showError(e);
    } finally {
      // 相关改进：失败也在 finally 刷新 folders+threads（选中账号的文件夹
      // 列表 + 当前线程列表），避免 UI 停在旧前缀。
      try {
        await get().loadThreads(true);
        const sel = get().selectedAccountId;
        if (sel != null) {
          const folders = get().normalizeFolders(await api.listFolders(sel).catch(() => []));
          const st = get();
          set({
            accountFolders: { ...st.accountFolders, [sel]: folders },
            ...(st.selectedAccountId === sel ? { folders } : {}),
          });
        }
      } catch {
        /* 刷新失败不掩盖本轮同步错误 */
      }
    }
  },

  // ── 开发阶段 开发阶段#3：发件箱独立页（相关改进 多选口径一致：状态列 + 重试/取消 + 分页）──

  async loadOutbox(reset) {
    const s = get();
    const target = s.selectedAccountId ?? s.accounts[0]?.id ?? null;
    if (target == null) {
      set({ outboxItems: [], outboxTotal: 0, outboxLoading: false });
      return;
    }
    const page = reset ? 0 : s.outboxPage;
    const per = 20;
    set({ outboxLoading: true, ...(reset ? { outboxPage: 0 } : {}) });
    try {
      const [items, total] = await Promise.all([
        api.listOutbox(target, page * per, per),
        api.listOutboxCount(target),
      ]);
      set({ outboxItems: items, outboxTotal: total, outboxLoading: false });
    } catch (e) {
      set({ outboxLoading: false });
      get().showError(e);
    }
  },

  async setOutboxPage(p) {
    const clamped = Math.max(0, p);
    if (clamped === get().outboxPage) return;
    set({ outboxPage: clamped });
    await get().loadOutbox(false);
  },

  async retryOutboxItem(outboxId) {
    try {
      const r = await api.retryOutboxItem(outboxId);
      get().showToast(r.state === "sent" ? "outbox.retried" : "outbox.retryFail");
    } catch (e) {
      get().showError(e);
    }
    await get().loadOutbox(false);
  },

  async cancelOutboxItem(outboxId) {
    try {
      await api.cancelOutboxItem(outboxId);
      get().showToast("outbox.cancelled");
    } catch (e) {
      get().showError(e);
    }
    await get().loadOutbox(false);
  },

  async refreshMasterMode() {
    try {
      const mode = await api.masterPasswordMode();
      set({ masterMode: mode });
    } catch {
      /* 未解锁静默 */
    }
  },

  // ── 开发阶段 开发阶段#4：远程图片发件域白名单（默认阻断 + 白名单自动加载）────────

  async allowSenderDomain(domain) {
    const d = domain.trim().toLowerCase();
    if (!d || get().imgDomains.includes(d)) return;
    const next = [...get().imgDomains, d];
    set({ imgDomains: next });
    await get().saveUiPatch({ imgDomains: next });
  },

  senderDomainAllowed(domain) {
    const d = domain.trim().toLowerCase();
    if (!d) return false;
    return get().imgDomains.some((w) => d === w || d.endsWith(`.${w}`));
  },

  // ── 开发阶段 接线（相关改进 P1②）：过滤规则 CRUD（core 规则表；rules_* 门面五用例）──

  async loadRules() {
    set({ rulesLoading: true });
    try {
      const rules = await api.rulesList(null);
      set({ rules, rulesLoading: false });
    } catch (e) {
      set({ rulesLoading: false });
      get().showError(e);
    }
  },

  async addRule(input) {
    try {
      const created = await api.rulesCreate(input);
      set({ rules: [...get().rules, created] });
      get().showToast("rules.savedToast");
      return created;
    } catch (e) {
      get().showError(e);
      return null;
    }
  },

  async updateRule(ruleId, input) {
    try {
      const updated = await api.rulesUpdate(ruleId, input);
      set({ rules: get().rules.map((x) => (x.id === ruleId ? updated : x)) });
      get().showToast("rules.savedToast");
      return updated;
    } catch (e) {
      get().showError(e);
      return null;
    }
  },

  async removeRule(ruleId) {
    try {
      await api.rulesDelete(ruleId);
      set({ rules: get().rules.filter((x) => x.id !== ruleId) });
    } catch (e) {
      get().showError(e);
    }
  },

  async toggleRule(ruleId, enabled) {
    // 乐观置位 + 回滚（开关即时反馈；失败回列表权威态）
    const prev = get().rules;
    set({ rules: prev.map((x) => (x.id === ruleId ? { ...x, enabled } : x)) });
    try {
      await api.rulesToggle(ruleId, enabled);
    } catch (e) {
      set({ rules: prev });
      get().showError(e);
    }
  },

  // ── 开发阶段 接线（相关改进 P3⑦）：PGP 管理页数据面 ─────────────────────────────

  async loadPgpKeys() {
    try {
      const keys = await api.pgpListKeys();
      set({ pgpKeys: keys });
    } catch (e) {
      get().showError(e);
    }
  },

  // ── 开发阶段 接线（相关改进 P3⑨）：设备管理页数据面 ─────────────────────────────

  async loadDevices(accountId, register) {
    set({ devicesLoading: true });
    try {
      if (register) {
        // 注册/心跳（upsert 语义：刷 last_seen + 复激活；超限挤最旧 → revokedAny 提示）
        const report = await api.registerDevice(accountId, getDeviceId(), getDeviceName());
        if (report.revokedAny && report.revokedDeviceId === getDeviceId()) {
          get().showToast("devices.selfRevoked");
        } else if (report.revokedAny) {
          get().showToast("devices.revokedToast");
        }
      }
      const devices = await api.listDevices(accountId);
      set({ devices, devicesLoading: false, devicesUnregistered: false });
    } catch (e) {
      if (isDeviceNotFoundError(e)) {
        // P0：设备记录缺失（记录被清 / 跨账号残留）→ 降级为空态 + 重新登记引导，不弹错误框。
        // 其它真实存储错误（sql/io/锁等）仍走下面 showError，不吞错。
        set({ devices: [], devicesLoading: false, devicesUnregistered: true });
        return;
      }
      set({ devicesLoading: false });
      get().showError(e);
    }
  },

  async deactivateDevice(deviceId) {
    try {
      await api.deactivateDevice(deviceId);
      const acc = get().selectedAccountId ?? get().accounts[0]?.id ?? null;
      if (acc != null) await get().loadDevices(acc, false);
    } catch (e) {
      if (isDeviceNotFoundError(e)) {
        // 目标设备已不存在：视同已下线，刷新列表；不弹“目标不存在”错误框。
        const acc = get().selectedAccountId ?? get().accounts[0]?.id ?? null;
        if (acc != null) await get().loadDevices(acc, false);
        return;
      }
      get().showError(e);
    }
  },

  async refreshTrayUnread() {
    // 2026-12-26：立即回读（初始化/外部调用）；常规变更走 scheduleTrayUnreadRefresh debounce
    await runTrayUnreadRefresh();
  },

  async setNotifyOn(v) {
    // 开发阶段 相关改进：智能通知开关（ui-config 持久化）
    set({ notifyOn: v });
    if (!v) {
      // 2026-12-26：关通知 → 丢弃待合并/排队/当前批，并隐藏当前提醒窗
      mailAlertQueue.clear();
      try {
        await api.mailAlertHide();
      } catch {
        /* 非 Tauri/提醒窗尚未创建：静默 */
      }
    }
    await get().saveUiPatch({ notifyOn: v });
  },

  async setCloseBehavior(v) {
    // 2026-12-17 项目负责人：关闭行为三态（对话框选择 / 设置页共用口径）：
    // 立即更新 store（设置页显示同步）并整份 ui-config 落盘（壳侧 CloseRequested 读取）。
    const behavior = normalizeCloseBehavior(v);
    set({ closeBehavior: behavior });
    await get().saveUiPatch({ closeBehavior: behavior });
  },
}));

// ── 开发阶段：客户端设备标识（ULID 形态 26 位 Crockford base32；localStorage 持久化，
// core register_device 的 deviceId 权威来源）─────────────────────────────────

const CROCKFORD = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

function genUlidLike(): string {
  const bytes = new Uint8Array(16);
  crypto.getRandomValues(bytes);
  let out = "";
  for (let i = 0; i < 26; i++) {
    out += CROCKFORD[bytes[i % 16] % 32];
  }
  // 时间前缀 10 字符（可辨识生成序，非严格 ULID——设备本地标识够用）
  return out;
}

export function getDeviceId(): string {
  let id = localStorage.getItem("jmail.deviceId");
  if (!id) {
    id = genUlidLike();
    localStorage.setItem("jmail.deviceId", id);
  }
  return id;
}

export function getDeviceName(): string {
  const platform = navigator.platform || "Windows";
  return `Jmail Win · ${platform}`.slice(0, 64);
}

export { fmtError };
