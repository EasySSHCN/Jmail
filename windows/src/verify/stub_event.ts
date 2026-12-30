// 2026-12-30 R8：listen 桩补泛型签名——store.ts 用 listen<SyncAllStateDto>(...)，
// 旧桩 `async () => () => {}` 无泛型/参数 → stage store tsc TS2558/TS7006。
// 签名对齐 @tauri-apps/api/event 的 listen 用法子集。
export const listen = async <T>(
  _event: string,
  _handler: (e: { payload: T }) => void,
): Promise<() => void> => () => {};
