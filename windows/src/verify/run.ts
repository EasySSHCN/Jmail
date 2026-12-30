// 行为验证：已删除视图点「标记垃圾」（DELETED 位会话）→ 不报错、移动 + 清 DELETED 位
import { useStore } from "../src/_store.verify";
import { calls, state } from "./stub";

const TRASH = 10, JUNK = 11, INBOX = 12, ACCT = 1;
state.deletedFlagFor = { 9001: 1 << 3, 9100: 0 }; // 9001 带 DELETED 位且物理在收件箱
const results: string[] = [];
let pass = 0, fail = 0;
const check = (name: string, ok: boolean, extra = "") => {
  results.push(`${ok ? "PASS" : "FAIL"}  ${name}${extra ? "  " + extra : ""}`);
  ok ? pass++ : fail++;
};
const reset = () => { calls.length = 0; state.moveShouldFail = false; };

// 场景 1：已删除视图，thread 的 lastMessageId 指向「仍在收件箱 + 带 DELETED 位」的消息
reset();
state.messagesByFolder = {
  [TRASH]: [], // 物理 trash 夹为空 —— 旧代码必报「该会话在已删除夹中没有邮件」
};
useStore.setState({
  folders: [
    { id: 1, accountId: ACCT, name: "INBOX", specialUse: "inbox" },
    { id: TRASH, accountId: ACCT, name: "Trash", specialUse: "trash" },
    { id: JUNK, accountId: ACCT, name: "Junk", specialUse: "junk" },
  ] as never[],
  selectedFolderId: TRASH,
  selectedAccountId: ACCT,
  threads: [
    { threadId: 501, subject: "王(先生/女士)，有人看上了您的域名 jmail", lastMessageId: 9001, flags: 1 << 3 } as never,
  ],
  multiSelectedIds: [],
  junkAskThreadId: 501,
  junkAskKind: "junk",
  message: null,
  // 关键：DELETED 位版本的消息物理在收件箱（curMsgs 空，走 lastMessageId 回落）
  showError: ((e: Error) => { (globalThis as any).__lastErr = e.message; }) as never,
  showToast: (() => {}) as never,
  loadThreads: (async () => {}) as never,
});
useStore.setState({ junkAskKind: "junk" } as never);
await useStore.getState().runJunkMove();
const err1 = (globalThis as any).__lastErr;

const moved = calls.filter((c) => c.fn === "moveMessagesLocalFirst");
const flagCleared = calls.filter((c) => c.fn === "setMessageFlags");
check("①a 已删除视图点标记垃圾：不报错", err1 == null, err1 ? `err=${err1}` : "");
check(
  "①b 确实移动到垃圾夹",
  moved.length === 1 && (moved[0].args[0] as { targetFolderId?: number }).targetFolderId === JUNK,
  JSON.stringify(moved),
);
check("①c 清除了 DELETED 位（flags & ~DELETED）", flagCleared.length === 1 && (Number(flagCleared[0].args[1]) & (1 << 3)) === 0, JSON.stringify(flagCleared));

// 场景 2（回归）：收件箱里点标记垃圾仍成功
reset();
(globalThis as any).__lastErr = undefined;
state.messagesByFolder = { [INBOX]: [{ id: 9100, subject: "普通邮件" }] };
useStore.setState({
  selectedFolderId: INBOX,
  threads: [{ threadId: 601, subject: "普通邮件", lastMessageId: 9100, flags: 0 } as never],
  junkAskThreadId: 601,
});
useStore.setState({ junkAskKind: "junk" } as never);
await useStore.getState().runJunkMove();
const moved2 = calls.filter((c) => c.fn === "moveMessagesLocalFirst");
check("② 收件箱标记垃圾仍成功（回归）", (globalThis as any).__lastErr == null && moved2.length === 1, JSON.stringify(moved2));

// 场景 3（边界）：trash 夹 0 命中 且 lastMessageId 也为空 ⇒ 必须仍计失败
reset();
(globalThis as any).__lastErr = undefined;
state.messagesByFolder = { [TRASH]: [] };
useStore.setState({
  selectedFolderId: TRASH,
  threads: [{ threadId: 701, subject: "", lastMessageId: undefined as unknown as number, flags: 8 } as never],
  junkAskThreadId: 701,
});
useStore.setState({ junkAskKind: "junk" } as never);
await useStore.getState().runJunkMove();
check("③ 无可移邮件时仍报错（未吞成成功）", (globalThis as any).__lastErr != null, String((globalThis as any).__lastErr));

console.log(results.join("\n"));
console.log(`VERIFY-RESULT=${fail === 0 ? "PASS" : "FAIL"} pass=${pass} fail=${fail}`);
process.exit(fail === 0 ? 0 : 1);