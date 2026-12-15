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
import {
  decideBanner,
  truncateNotes,
  upgradeFromProgress,
  upgradeFromResult,
  upgradeRunning,
  UPGRADE_IDLE,
  type UpdateInfo,
  type UpdateProgressPayload,
  type UpdateResultPayload,
} from "../src/updateLogic.js";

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

// ── R-20261214-008：横幅升级进度四态映射（桩形状 satisfies 真实事件 payload）──
// 桩形状纪律：UpdateProgressPayload / UpdateResultPayload 与壳侧 update-progress /
// update-result 事件（api/client.ts，单一定义 updateLogic.ts）逐字段一致。
const pCheck = { phase: "CHECK", percent: null, message: "checking" } satisfies UpdateProgressPayload;
const pDl1 = { phase: "download", percent: 0, message: "" } satisfies UpdateProgressPayload;
const pDl2 = { phase: "download", percent: 55, message: "" } satisfies UpdateProgressPayload;
const pDlUnknown = { phase: "download", percent: null, message: "" } satisfies UpdateProgressPayload;
const pSwap = { phase: "SWAP", percent: 100, message: "" } satisfies UpdateProgressPayload;
const rOk = { ok: true, phase: "swap", message: "done", manualFallback: false } satisfies UpdateResultPayload;
const rFail = { ok: false, phase: "download", message: "网络中断", manualFallback: true } satisfies UpdateResultPayload;
const rFailNoFlag = { ok: false, phase: "verify_file", message: "sha mismatch", manualFallback: false } satisfies UpdateResultPayload;

// ⑥ 确定进度态：percent 有值 → running + percent 透传（0→55 推进）
let u = upgradeFromProgress(UPGRADE_IDLE, pDl1);
check("⑥ download 0% → running percent=0", u.status === "running" && u.percent === 0);
u = upgradeFromProgress(u, pDl2);
check("⑥ download 55% → percent=55", u.status === "running" && u.percent === 55);
check("⑥ running=true", upgradeRunning(u) === true);

// ⑦ 不定态：percent=null → percent 保持 null（UI 渲染不定态滚动条）
const uIndet = upgradeFromProgress(UPGRADE_IDLE, pCheck);
check("⑦ check percent=null → 不定态", uIndet.status === "running" && uIndet.percent === null);
const uIndet2 = upgradeFromProgress(uIndet, pDlUnknown);
check("⑦ download percent=null 仍不定态", uIndet2.percent === null);

// ⑧ 完成态：result ok → done、percent=100；迟到 progress 不打回 running
const uDone = upgradeFromResult(u, rOk);
check("⑧ result ok → done percent=100", uDone.status === "done" && uDone.percent === 100);
check("⑧ done 后迟到 progress 不回 running", upgradeFromProgress(uDone, pSwap).status === "done");

// ⑨ 失败态：result !ok → failed + manualFallback=true（含 manualFallback=false 也兜底）
const uFail = upgradeFromResult(u, rFail);
check("⑨ result fail → failed", uFail.status === "failed");
check("⑨ failed → manualFallback=true（官网降级链接）", uFail.manualFallback === true);
check("⑨ failed 后迟到 progress 不回 running", upgradeFromProgress(uFail, pDl2).status === "failed");
const uFail2 = upgradeFromResult(u, rFailNoFlag);
check("⑨ manualFallback=false 也强制兜底", uFail2.manualFallback === true);

// ⑩ 未知 phase 归一：保留小写（组件映射未知 → 通用「升级进行中」文案）
const uOdd = upgradeFromProgress(UPGRADE_IDLE, { phase: "Weird_Phase", percent: 10, message: "" });
check("⑩ 未知 phase 归一小写", uOdd.phase === "weird_phase");

if (failCount > 0) {
  console.log(`VERIFY-RESULT=FAIL fail=${failCount}`);
  throw new Error(`updateBanner assert failed: ${failCount}`); // 非零退出 = node 未捕获异常
}
console.log("VERIFY-RESULT=PASS");
