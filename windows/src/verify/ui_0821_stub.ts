// 0.8.21 UI verification stub -- shape-aligned with the REAL facade via `typeof import`:
//   api          : typeof real client.api  (complete surface, enforced by tsc)
//   fmtError     : typeof real fmtError    ({ user, tech })
//   onSyncEvent  : typeof real onSyncEvent
//   listen       : typeof @tauri-apps/api/event listen
// Runtime: only methods explicitly overridden by the test have behavior; any other api method
// resolves to undefined (the store paths exercised here do not call them). This avoids the
// "stub shape drift -> false green" failure mode documented in 项目工程规范 (2026-12-13).
type ClientModule = typeof import("../src/api/client");
type EventModule = typeof import("@tauri-apps/api/event");

const target: Record<PropertyKey, unknown> = {};
export const api: ClientModule["api"] = new Proxy(target, {
  get(t, prop) {
    if (typeof prop === "string" && !(prop in t)) {
      t[prop] = async (..._args: unknown[]): Promise<unknown> => undefined;
    }
    return Reflect.get(t, prop);
  },
  set(t, prop, value) {
    return Reflect.set(t, prop, value);
  },
}) as unknown as ClientModule["api"];

export const fmtError: ClientModule["fmtError"] = (e: unknown): { user: string; tech: string } => {
  const tech = e instanceof Error ? e.message : String(e);
  return { user: "操作失败，请稍后重试。", tech };
};

export const onSyncEvent: ClientModule["onSyncEvent"] = async () => () => {};
// 2026-12-30 R8：store.ts 新增的两个 client 事件订阅（F4 mail-alert-hidden 回执 /
// 相关改进 win-move-async-result）补桩——否则 stage store 的 runner tsc 失败。
export const onMailAlertHidden: ClientModule["onMailAlertHidden"] = async () => () => {};
export const onWinMoveAsyncResult: ClientModule["onWinMoveAsyncResult"] = async () => () => {};

// Generic listen<T>(event, handler) -> Promise<UnlistenFn>, same shape as the real Tauri API.
export const listen = (async <T>(_event: string, _handler: (event: { payload: T }) => void) => () => {}) as unknown as EventModule["listen"];
