// 空态副文案单测（fix-emptystate-copy）：
//   ThreadList.tsx 空态副文案按 store.accounts（真实状态，api.listAccounts 载入，
//   store.ts:493 / AccountIndexEntry api/types.ts:33）分流：
//   无账号 → list.emptyHint「添加账户后即可在这里看到邮件」
//   有账号 → list.emptyFolderHint「此文件夹暂无邮件」
// 运行（在 Jmail/windows/src 下）：
//   esbuild verify/run_emptystate.ts --bundle --platform=node --format=esm --outfile=<tmp>.mjs --log-level=warning
//   node <tmp>.mjs
// 形状纪律：替身用 satisfies AccountIndexEntry 逐字段约束（与真实门面类型一致）。
import { threadListEmptyHintKey } from "../src/components/threadListEmpty";
import { translate, type Lang } from "../src/i18n";
import type { AccountIndexEntry } from "../src/api/types";

const results: string[] = [];
let pass = 0;
let fail = 0;
const check = (name: string, ok: boolean, extra = "") => {
  results.push(`${ok ? "PASS" : "FAIL"}  ${name}${extra ? "  " + extra : ""}`);
  ok ? pass++ : fail++;
};

// 桩形状 ∶= 真实门面类型 AccountIndexEntry[]（api.listAccounts() 的返回形状，store.accounts）
const acct1 = {
  id: 1,
  email: "user1@example.com",
  displayName: "测试账号一",
  color: "#ef5350",
  provider: "custom",
} satisfies AccountIndexEntry;
const acct2 = {
  id: 2,
  email: "user2@example.com",
  displayName: null,
  color: null,
  provider: "qq",
} satisfies AccountIndexEntry;

const noAccounts: AccountIndexEntry[] = [];
const oneAccount: AccountIndexEntry[] = [acct1];
const twoAccounts: AccountIndexEntry[] = [acct1, acct2];

const langs: Lang[] = ["zh", "zh-TW", "en"];
const expectedNoAccount: Record<Lang, string> = {
  zh: "添加账户后即可在这里看到邮件",
  "zh-TW": "新增帳戶後即可在這裡看到郵件",
  en: "Add an account to see your mail here",
};
const expectedHasAccount: Record<Lang, string> = {
  zh: "此文件夹暂无邮件",
  "zh-TW": "此資料夾暫無郵件",
  en: "No mail in this folder",
};

// ① 键选择：无账号 → 原键；有账号（1 / 2）→ 新键
check("①a 无账号 → 原键 list.emptyHint", threadListEmptyHintKey(noAccounts) === "list.emptyHint");
check(
  "①b 1 个账号 → 新键 list.emptyFolderHint",
  threadListEmptyHintKey(oneAccount) === "list.emptyFolderHint",
);
check(
  "①c 2 个账号 → 新键 list.emptyFolderHint",
  threadListEmptyHintKey(twoAccounts) === "list.emptyFolderHint",
);

// ② 文案：无账号 → 原文案；有账号 → 新文案（全部实际语言集 zh / zh-TW / en）
for (const lang of langs) {
  const noKey = threadListEmptyHintKey(noAccounts);
  const hasKey = threadListEmptyHintKey(oneAccount);
  const noText = translate(lang, noKey);
  const hasText = translate(lang, hasKey);
  check(`②a ${lang} 无账号 → 原文案`, noText === expectedNoAccount[lang], noText);
  check(`②b ${lang} 有账号 → 新文案`, hasText === expectedHasAccount[lang], hasText);
  check(`②c ${lang} 新键已本地化（非回退键名）`, hasText !== hasKey && hasText.length > 0, hasText);
}

console.log(results.join("\n"));
console.log(`VERIFY-RESULT=${fail === 0 ? "PASS" : "FAIL"} pass=${pass} fail=${fail}`);
if (fail > 0) {
  // 非零退出 = node 未捕获异常（与 updateBanner.assert.ts 同口径；不依赖 @types/node）
  throw new Error(`emptystate assert failed: ${fail}`);
}
