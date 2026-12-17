// ThreadList 空态副文案的键选择（真实状态 = store.accounts，由 api.listAccounts 载入）：
// 无账号 → 引导添加账户（list.emptyHint）；有账号但当前文件夹为空 → list.emptyFolderHint。
import type { AccountIndexEntry } from "../api/types";

export function threadListEmptyHintKey(accounts: AccountIndexEntry[]): string {
  return accounts.length > 0 ? "list.emptyFolderHint" : "list.emptyHint";
}
