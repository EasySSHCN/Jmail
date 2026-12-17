// 关闭行为验证用 api 桩（只覆盖 store.saveUiPatch 路径；签名对齐真实门面）。
// ⚠ 形状纪律：uiConfigSet 的类型直接取自真实 api（typeof realApi.uiConfigSet），
// 返回 Promise<void>，与真实 client.ts 一致；不得用平铺假形状替代。
import type { api as realApi } from "../src/api/client";

export type Call = { fn: string; args: unknown[] };
export const calls: Call[] = [];

type UiConfigSet = typeof realApi.uiConfigSet;

export const api: { uiConfigSet: UiConfigSet } = {
  uiConfigSet: async (json: string): Promise<void> => {
    calls.push({ fn: "uiConfigSet", args: [json] });
  },
};

// 形状对齐真实 fmtError：{ user, tech }
export const fmtError = (e: unknown): { user: string; tech: string } => {
  const tech = e instanceof Error ? e.message : String(e);
  return { user: "操作失败，请稍后重试。", tech };
};

export function onSyncEvent(_cb: (ev: unknown) => void): Promise<() => void> {
  return Promise.resolve(() => {});
}
