// Windows 0.8.21（相关改进）：批量移动 store 行为验证用 api 桩。
// ⚠ 形状纪律：每个函数类型均取自真实门面（typeof realApi.*）——moveMessages 的
// 返回 Promise<MoveBatchResult> 与 client.ts/types.ts 逐层一致（camelCase
// moved/failed[{messageId,error}]）；形状不一致时本文件单独 tsc 直接报错。
import type { api as realApi } from "../src/api/client";
import type { FolderDto, WinMoveAccepted, ThreadSummaryDto } from "../src/api/types";

export type Call = { fn: string; args: unknown[] };
export const calls: Call[] = [];

export const state: {
  threads: ThreadSummaryDto[];
  folders: FolderDto[];
  listMessages: Array<{ id: number; subject: string | null; flags?: number }>;
  foldersUnread: string;
  /** 2026-12-27 相关改进：本地先行移动受理桩（返回 WinMoveAccepted；拒绝抛错） */
  moveHandler: ((input: {
    messageIds: number[];
    targetFolderId: number;
    requestId?: string;
  }) => Promise<WinMoveAccepted>) | null;
  uiConfig: string;
} = {
  threads: [],
  folders: [],
  listMessages: [],
  foldersUnread: "[]",
  moveHandler: null,
  uiConfig: "null",
};

const moveMessagesLocalFirst: typeof realApi.moveMessagesLocalFirst = async (input) => {
  calls.push({ fn: "moveMessagesLocalFirst", args: [input] });
  if (state.moveHandler) return state.moveHandler(input);
  // 默认全成（真实 WinMoveAccepted 形状：{ batchId, moved, alreadyInTarget }）
  return { batchId: "batch-1", moved: [...input.messageIds], alreadyInTarget: [] };
};

// 旧命令保留在门面上（前端同账号移动已不使用）；保持形状对齐供静态断言区分。
const moveMessages: typeof realApi.moveMessages = async (messageIds, targetFolderId) => {
  calls.push({ fn: "moveMessages", args: [messageIds, targetFolderId] });
  return { moved: [...messageIds], failed: [] };
};

const listMessages: typeof realApi.listMessages = async (folderId, offset, limit) => {
  calls.push({ fn: "listMessages", args: [folderId, offset, limit] });
  return state.listMessages;
};

const listThreads: typeof realApi.listThreads = async (accountId, folderId, offset, limit) => {
  calls.push({ fn: "listThreads", args: [accountId, folderId, offset, limit] });
  return state.threads;
};

const listThreadsCount: typeof realApi.listThreadsCount = async (accountId, folderId) => {
  calls.push({ fn: "listThreadsCount", args: [accountId, folderId] });
  return state.threads.length;
};

// 2026-12-27 测试同步（相关改进 会话聚合开关）：threadGroupOn 默认 false ⇒ loadThreads 走平铺门面
// listThreadsFlat/listThreadsFlatCount（搜索态走 searchThreadsFlat/searchThreadsFlatCount）。旧桩缺这四个
// 方法 → loadThreads 在 Promise.all 内抛 TypeError → 列表刷新/prune 断言全部失真（假 FAIL）。按真实
// client.ts 签名补齐（typeof realApi.* 逐函数对齐 + 下方 api satisfies Pick 锁定门面面）。
const listThreadsFlat: typeof realApi.listThreadsFlat = async (accountId, folderId, offset, limit) => {
  calls.push({ fn: "listThreadsFlat", args: [accountId, folderId, offset, limit] });
  return state.threads;
};

const listThreadsFlatCount: typeof realApi.listThreadsFlatCount = async (accountId, folderId) => {
  calls.push({ fn: "listThreadsFlatCount", args: [accountId, folderId] });
  return state.threads.length;
};

const searchThreads: typeof realApi.searchThreads = async (query, accountId, offset, limit) => {
  calls.push({ fn: "searchThreads", args: [query, accountId, offset, limit] });
  return state.threads;
};

const searchThreadsCount: typeof realApi.searchThreadsCount = async (query, accountId) => {
  calls.push({ fn: "searchThreadsCount", args: [query, accountId] });
  return state.threads.length;
};

const searchThreadsFlat: typeof realApi.searchThreadsFlat = async (query, accountId, offset, limit) => {
  calls.push({ fn: "searchThreadsFlat", args: [query, accountId, offset, limit] });
  return state.threads;
};

const searchThreadsFlatCount: typeof realApi.searchThreadsFlatCount = async (query, accountId) => {
  calls.push({ fn: "searchThreadsFlatCount", args: [query, accountId] });
  return state.threads.length;
};

const folderUnreadCounts: typeof realApi.folderUnreadCounts = async (accountId) => {
  calls.push({ fn: "folderUnreadCounts", args: [accountId] });
  return state.foldersUnread;
};

const listFolders: typeof realApi.listFolders = async (accountId) => {
  calls.push({ fn: "listFolders", args: [accountId] });
  return state.folders;
};

const uiConfigGet: typeof realApi.uiConfigGet = async () => state.uiConfig;
const uiConfigSet: typeof realApi.uiConfigSet = async (json) => {
  calls.push({ fn: "uiConfigSet", args: [json] });
  state.uiConfig = json;
};

const apiStub = {
  moveMessages,
  moveMessagesLocalFirst,
  listMessages,
  listThreads,
  listThreadsCount,
  listThreadsFlat,
  listThreadsFlatCount,
  searchThreads,
  searchThreadsCount,
  searchThreadsFlat,
  searchThreadsFlatCount,
  folderUnreadCounts,
  listFolders,
  uiConfigGet,
  uiConfigSet,
  // 2026-12-30 R8：store.ts 后续波次新增的 api 面（rules*/pgp*/devices/mailAlertHide）
  // 不再逐一补桩——本脚本行为断言只触达上方列出的调用；api 整体断言为真实门面类型，
  // 缺失成员由 cast 兜底（保留上方显式函数的类型检查价值）。
} satisfies Partial<typeof realApi> & Record<string, unknown>;

// 2026-12-30 R8：导出类型断言为真实门面全型——store.ts 后续波次新增成员（rules*、
// pgp*、devices*、mailAlertHide 等）不再逐一补桩（本脚本断言不触达），cast 兜底。
export const api = apiStub as unknown as typeof realApi;

// 形状对齐真实 fmtError：{ user, tech }
export const fmtError = (e: unknown): { user: string; tech: string } => {
  const tech = e instanceof Error ? e.message : String(e);
  return { user: "操作失败，请稍后重试。", tech };
};

export function onSyncEvent(cb: (ev: import("../src/api/types").SyncEventDto) => void): Promise<() => void> {
  void cb;
  return Promise.resolve(() => {});
}

// 2026-12-30 R8：store.ts 新增的 client 事件订阅补桩（F4 mail-alert-hidden /
// 相关改进 win-move-async-result），否则 stage store esbuild 失败。
// 签名对齐真实 client（cb 参数类型与 store 用法一致，避免 ev 推断 unknown）。
export function onMailAlertHidden(_cb: () => void): Promise<() => void> {
  return Promise.resolve(() => {});
}
export function onWinMoveAsyncResult(cb: (ev: import("../src/api/types").WinMoveAsyncEvent) => void): Promise<() => void> {
  void cb;
  return Promise.resolve(() => {});
}
