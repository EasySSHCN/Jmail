// Windows 0.8.21（R-20261220-006）：批量移动 store 行为验证用 api 桩。
// ⚠ 形状纪律：每个函数类型均取自真实门面（typeof realApi.*）——moveMessages 的
// 返回 Promise<MoveBatchResult> 与 client.ts/types.ts 逐层一致（camelCase
// moved/failed[{messageId,error}]）；形状不一致时本文件单独 tsc 直接报错。
import type { api as realApi } from "../src/api/client";
import type { FolderDto, MoveBatchResult, ThreadSummaryDto } from "../src/api/types";

export type Call = { fn: string; args: unknown[] };
export const calls: Call[] = [];

export const state: {
  threads: ThreadSummaryDto[];
  folders: FolderDto[];
  listMessages: Array<{ id: number; subject: string | null; flags?: number }>;
  foldersUnread: string;
  moveHandler: ((messageIds: number[], targetFolderId: number) => Promise<MoveBatchResult>) | null;
  uiConfig: string;
} = {
  threads: [],
  folders: [],
  listMessages: [],
  foldersUnread: "[]",
  moveHandler: null,
  uiConfig: "null",
};

const moveMessages: typeof realApi.moveMessages = async (messageIds, targetFolderId) => {
  calls.push({ fn: "moveMessages", args: [messageIds, targetFolderId] });
  if (state.moveHandler) return state.moveHandler(messageIds, targetFolderId);
  // 默认全成（真实 MoveBatchResult 形状：{ moved: number[]; failed: [] }）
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
  moveMessages,
  listMessages,
  listThreads,
  listThreadsCount,
  searchThreads,
  searchThreadsCount,
  folderUnreadCounts,
  listFolders,
  uiConfigGet,
  uiConfigSet,
};

// 形状对齐真实 fmtError：{ user, tech }
export const fmtError = (e: unknown): { user: string; tech: string } => {
  const tech = e instanceof Error ? e.message : String(e);
  return { user: "操作失败，请稍后重试。", tech };
};

export function onSyncEvent(_cb: (ev: unknown) => void): Promise<() => void> {
  return Promise.resolve(() => {});
}
