// 验证用 api 桩：记录调用，按场景返回。
// ⚠ 形状必须与真实门面类型逐层一致（AGENTS 案例「验证替身形状失真」）：
//   getMessage 的真实返回是 MessageView（api/types.ts:151）＝ { record: MessageDto, plainHtml, safeHtml, links }
//   flags 在 record.flags（types.ts:135，MessageDto），不是平铺在顶层。
//   桩若平铺成 { flags }，store.ts 的 ?.record?.flags 会恒 undefined ⇒ 验证假绿。
import type { MessageView } from "../src/api/types";

export type Call = { fn: string; args: unknown[] };
export const calls: Call[] = [];
export const state = {
  messagesByFolder: {} as Record<number, Array<{ id: number; subject: string | null; flags?: number }>>,
  moveShouldFail: false,
  deletedFlagFor: {} as Record<number, number>,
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
  setMessageFlags: async (id: number, flags: number) => {
    calls.push({ fn: "setMessageFlags", args: [id, flags] });
  },
  getMessage: async (id: number): Promise<MessageView> => {
    calls.push({ fn: "getMessage", args: [id] });
    return { record: { flags: state.deletedFlagFor[id] ?? 0 } } as unknown as MessageView;
  },
  folderUnreadCounts: async () => "[]",
} as Record<string, (...a: unknown[]) => Promise<unknown>>;
export const fmtError = (e: unknown) => (e instanceof Error ? e.message : String(e));
export const onSyncEvent = async () => () => {};