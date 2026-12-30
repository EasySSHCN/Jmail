// 验证用 api 桩：记录调用，按场景返回。
// ⚠ 形状必须与真实门面类型逐层一致（AGENTS 案例「验证替身形状失真」）：
//   getMessage 的真实返回是 MessageView（api/types.ts:151）＝ { record: MessageDto, plainHtml, safeHtml, links }
//   flags 在 record.flags（types.ts:135，MessageDto），不是平铺在顶层。
//   桩若平铺成 { flags }，store.ts 的 ?.record?.flags 会恒 undefined ⇒ 验证假绿。
import type { FolderDto, MessageView, ThreadSummaryDto } from "../src/api/types";

export type Call = { fn: string; args: unknown[] };
export const calls: Call[] = [];
export const state = {
  messagesByFolder: {} as Record<number, Array<{ id: number; subject: string | null; flags?: number }>>,
  moveShouldFail: false,
  deletedFlagFor: {} as Record<number, number>,
  // 相关改进：文件夹同步/失败刷新验证场景（形状对齐 FolderDto/ThreadSummaryDto）
  folders: [] as FolderDto[],
  threads: [] as ThreadSummaryDto[],
  syncShouldFail: false,
};
export const api = {
  listMessages: async (folderId: number) => {
    calls.push({ fn: "listMessages", args: [folderId] });
    return state.messagesByFolder[folderId] ?? [];
  },
  moveMessage: async (id: number, target: number) => {
    calls.push({ fn: "moveMessage", args: [id, target] });
    if (state.moveShouldFail) throw new Error("mock move fail");
  },
  moveMessagesLocalFirst: async (input: { messageIds: number[]; targetFolderId: number }) => {
    calls.push({ fn: "moveMessagesLocalFirst", args: [input] });
    if (state.moveShouldFail) throw new Error("mock move fail");
    return { batchId: "local-1", moved: [...input.messageIds], alreadyInTarget: [] };
  },
  setMessageFlags: async (id: number, flags: number) => {
    calls.push({ fn: "setMessageFlags", args: [id, flags] });
  },
  getMessage: async (id: number): Promise<MessageView> => {
    calls.push({ fn: "getMessage", args: [id] });
    return { record: { flags: state.deletedFlagFor[id] ?? 0 } } as unknown as MessageView;
  },
  folderUnreadCounts: async () => "[]",
  // 相关改进 新增场景端点（返回形状对齐真实门面类型）
  listFolders: async (accountId: number): Promise<FolderDto[]> => {
    calls.push({ fn: "listFolders", args: [accountId] });
    return state.folders;
  },
  syncAllSequential: async (accountIds: number[]): Promise<void> => {
    calls.push({ fn: "syncAllSequential", args: [accountIds] });
    if (state.syncShouldFail) throw new Error("mock sync disconnect (EOF)");
  },
  listThreads: async (
    accountId: number,
    folderId: number | null,
    offset: number,
    limit: number,
  ): Promise<ThreadSummaryDto[]> => {
    calls.push({ fn: "listThreads", args: [accountId, folderId, offset, limit] });
    return state.threads;
  },
  listThreadsCount: async (accountId: number, folderId: number | null): Promise<number> => {
    calls.push({ fn: "listThreadsCount", args: [accountId, folderId] });
    return state.threads.length;
  },
  // 相关改进 会话聚合开关 off 态（默认）：逐封平铺端点——形状对齐真实门面
  // client.ts:147-164（ThreadSummaryDto[]/number；行身份 message.id，桩复用 threads 集）。
  // 缺这两个端点时 loadThreads flatMode 分支 TypeError → 既有 C3/设计项 假红（stub 漂移）。
  listThreadsFlat: async (
    accountId: number,
    folderId: number | null,
    offset: number,
    limit: number,
  ): Promise<ThreadSummaryDto[]> => {
    calls.push({ fn: "listThreadsFlat", args: [accountId, folderId, offset, limit] });
    return state.threads;
  },
  listThreadsFlatCount: async (accountId: number, folderId: number | null): Promise<number> => {
    calls.push({ fn: "listThreadsFlatCount", args: [accountId, folderId] });
    return state.threads.length;
  },
} as Record<string, (...a: unknown[]) => Promise<unknown>>;
// 形状对齐真实门面 fmtError：{ user, tech }（store 的 catch 分支读 .tech）
export const fmtError = (e: unknown): { user: string; tech: string } => {
  const tech = e instanceof Error ? e.message : String(e);
  return { user: "操作失败，请稍后重试。", tech };
};
export const onSyncEvent = async () => () => {};
// 2026-12-30 R8：store.ts 新增的 client 事件订阅补桩（F4 / 相关改进）。
export const onMailAlertHidden = async () => () => {};
export const onWinMoveAsyncResult = async () => () => {};