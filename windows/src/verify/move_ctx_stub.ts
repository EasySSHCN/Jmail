// P0 2026-12-22（相关改进 移动链回归修复）：三路径转移验证用 api 桩。
// ⚠ 形状纪律（评审 2026-12-13 铁律）：每个函数类型均取自真实门面
// （typeof realApi.*）——moveMessage/copyMessage 返回 Promise<void>、
// moveMessages 返回 Promise<MoveBatchResult>，与 client.ts 逐层一致；
// 形状不一致时本文件单独 tsc 直接报错。
import type { api as realApi } from "../src/api/client";
import type { FolderDto, MoveBatchResult, ThreadSummaryDto } from "../src/api/types";

export type Call = { fn: string; args: unknown[] };
export const calls: Call[] = [];
export const failures: Record<number, Error> = {};

export const state: {
  threads: ThreadSummaryDto[];
  folders: FolderDto[];
  listMessages: Array<{ id: number; subject: string | null; flags?: number }>;
  foldersUnread: string;
  uiConfig: string;
} = {
  threads: [],
  folders: [],
  listMessages: [],
  foldersUnread: "[]",
  uiConfig: "null",
};

const moveMessage: typeof realApi.moveMessage = async (messageId, targetFolderId) => {
  calls.push({ fn: "moveMessage", args: [messageId, targetFolderId] });
  if (failures[messageId]) throw failures[messageId];
};

const copyMessage: typeof realApi.copyMessage = async (messageId, targetFolderId) => {
  calls.push({ fn: "copyMessage", args: [messageId, targetFolderId] });
  if (failures[messageId]) throw failures[messageId];
};

const moveMessages: typeof realApi.moveMessages = async (messageIds, targetFolderId) => {
  calls.push({ fn: "moveMessages", args: [messageIds, targetFolderId] });
  const moved = messageIds.filter((id) => !failures[id]);
  const failed = messageIds
    .filter((id) => failures[id])
    .map((id) => ({ messageId: id, error: failures[id].message }));
  return { moved, failed };
};

// 2026-12-27 相关改进：同账号移动前端改走本地先行；任一失败 id 模拟受理期 reject
// （契约：全有或全无；后台失败走 win-move-async-result 事件）。
const moveMessagesLocalFirst: typeof realApi.moveMessagesLocalFirst = async (input) => {
  calls.push({ fn: "moveMessagesLocalFirst", args: [input] });
  const bad = input.messageIds.find((id) => failures[id]);
  if (bad != null) throw failures[bad];
  return { batchId: "local-batch-1", moved: [...input.messageIds], alreadyInTarget: [] };
};

const listMessages: typeof realApi.listMessages = async (folderId, offset, limit) => {
  calls.push({ fn: "listMessages", args: [folderId, offset, limit] });
  return state.listMessages;
};

const listThreads: typeof realApi.listThreads = async (accountId, folderId, offset, limit) => {
  calls.push({ fn: "listThreads", args: [accountId, folderId, offset, limit] });
  return state.threads;
};

// 相关改进 平铺门面（threadGroupOn=false 默认路径走这里）
const listThreadsFlat: typeof realApi.listThreadsFlat = async (accountId, folderId, offset, limit) => {
  calls.push({ fn: "listThreadsFlat", args: [accountId, folderId, offset, limit] });
  return state.threads;
};

const listThreadsFlatCount: typeof realApi.listThreadsFlatCount = async (accountId, folderId) => {
  calls.push({ fn: "listThreadsFlatCount", args: [accountId, folderId] });
  return state.threads.length;
};

const listThreadsCount: typeof realApi.listThreadsCount = async (accountId, folderId) => {
  calls.push({ fn: "listThreadsCount", args: [accountId, folderId] });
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

export const api = {
  moveMessage,
  copyMessage,
  moveMessages,
  moveMessagesLocalFirst,
  listMessages,
  listThreads,
  listThreadsFlat,
  listThreadsFlatCount,
  listThreadsCount,
  searchThreads,
  searchThreadsCount,
  folderUnreadCounts,
  listFolders,
  uiConfigGet,
  uiConfigSet,
} as unknown as typeof realApi;

// 形状对齐真实 fmtError：{ user, tech }
export const fmtError = (e: unknown): { user: string; tech: string } => {
  const tech = e instanceof Error ? e.message : String(e);
  return { user: "操作失败，请稍后重试。", tech };
};

// 2026-12-30 R8：签名对齐真实 client（ev 类型推断）+ 新增事件订阅补桩。
export function onSyncEvent(cb: (ev: import("../src/api/types").SyncEventDto) => void): Promise<() => void> {
  void cb;
  return Promise.resolve(() => {});
}
export function onMailAlertHidden(_cb: () => void): Promise<() => void> {
  return Promise.resolve(() => {});
}
export function onWinMoveAsyncResult(cb: (ev: import("../src/api/types").WinMoveAsyncEvent) => void): Promise<() => void> {
  void cb;
  return Promise.resolve(() => {});
}
