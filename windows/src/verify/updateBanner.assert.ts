// LB 2026-12-14：更新横幅行为断言（验收判据③）。
// 跑法（在 Jmail/windows/src 下）：
//   npx tsc src/updateLogic.ts verify/updateBanner.assert.ts --outDir verify/out
//     --module es2020 --target es2021 --moduleResolution bundler --strict
//   node verify/out/verify/updateBanner.assert.js
// 形状纪律（工作区规则「验证替身返回形状必须与真实门面一致」）：替身对象用
// satisfies UpdateInfo 逐字段类型约束；UpdateInfo 与真实门面 api.checkUpdate
// 返回形状（client.ts L166-168：{version, notes, url, forced, minVersion} | null）
// 逐层一致——本 brief 原假设 {version, notes?, forced?, url?, sha256?} 与真实
// 代码不符（无 sha256，notes/url/minVersion 为必填），以真实代码为准。
import { decideBanner, truncateNotes, type UpdateInfo } from "../src/updateLogic.js";

let failCount = 0;
function check(name: string, cond: boolean): void {
  console.log(`${cond ? "PASS" : "FAIL"} ${name}`);
  if (!cond) failCount++;
}

// 替身（satisfies 约束，形状失真会直接编译失败）
const fakeAvail = {
  version: "0.8.6",
  notes: "修复若干问题，优化同步性能；新增更多功能说明文本用于测试横幅 notes 截断逻辑是否生效。",
  url: "https://jmail.cn/download.html",
  forced: false,
  minVersion: "0.8.0",
} satisfies UpdateInfo;
const fakeForced = { ...fakeAvail, version: "0.9.0", forced: true } satisfies UpdateInfo;
const IGNORED_OLD = "0.8.5";

// 分支①：有新版且未被忽略 → 横幅显示、可关闭
const b1 = decideBanner(fakeAvail, IGNORED_OLD);
check("① 新版未忽略 → show=true", b1.show === true);
check("① 新版未忽略 → closable=true", b1.closable === true);

// 分支②：已忽略该版本 → 横幅不显示（且普通版 closable 仍 true，仅用于展示层）
const b2 = decideBanner(fakeAvail, fakeAvail.version);
check("② 已忽略该版本 → show=false", b2.show === false);

// 分支③：forced（即便版本 == ignored）→ 横幅显示且不可关闭
const b3 = decideBanner(fakeForced, fakeForced.version);
check("③ forced 且已忽略 → show=true", b3.show === true);
check("③ forced → closable=false", b3.closable === false);

// 边界：无新版 → 不显示、不可关
const b4 = decideBanner(null, "");
check("④ 无新版 → show=false && closable=false", b4.show === false && b4.closable === false);

// notes 截断
check("⑤ 短 notes 原样", truncateNotes("abc") === "abc");
check("⑤ 长 notes 截 80+…", (() => {
  const out = truncateNotes("x".repeat(100));
  return out.length === 81 && out.endsWith("…");
})());
check("⑤ trim", truncateNotes("  hi  ") === "hi");

if (failCount > 0) {
  console.log(`VERIFY-RESULT=FAIL fail=${failCount}`);
  throw new Error(`updateBanner assert failed: ${failCount}`); // 非零退出 = node 未捕获异常
}
console.log("VERIFY-RESULT=PASS");
