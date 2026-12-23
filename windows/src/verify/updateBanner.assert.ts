// 项目负责人 2026-12-14：更新横幅行为断言（验收判据③）。
// 跑法（在 Jmail/windows/src 下）：
//   npx tsc src/updateLogic.ts verify/updateBanner.assert.ts --outDir verify/out
//     --module es2020 --target es2021 --moduleResolution bundler --strict
//   node verify/out/verify/updateBanner.assert.js
// 0.8.15 增补：自动检查调度边界（fake timers：3s 首检/重排第 2/3 次/失败不写
// lastCheckAt+退避/auto=false 不排/手动绕过守卫）、CSS display:block 回归、
// upgradeFromProgress 0→55→95→96→99→100 序列、共享 store=running+55% 时
// SettingsView 进度条视图（纯视图函数 + 源码接线断言）。
// 形状纪律（工作区规则「验证替身返回形状必须与真实门面一致」）：替身对象用
// satisfies UpdateInfo 逐字段类型约束；UpdateInfo 与真实门面 api.checkUpdate
// 返回形状（client.ts L166-168：{version, notes, url, forced, minVersion} | null）
// 逐层一致。调度器/执行器的时钟、定时器、存储、网络全部可注入（与 updateBanner.ts
// 接线同一套纯函数）；源码/CSS 断言用 node:fs 读真实文件（不依赖 @types/node）。
import {
  createAutoUpdateRuntime,
  createUpdateCheckRunner,
  decideBanner,
  nextAutoCheckDelay,
  nextAutoCheckRetryDelay,
  normalizeCheckIntervalMs,
  startAutoCheckScheduler,
  truncateNotes,
  upgradeFromProgress,
  upgradeFromResult,
  upgradeProgressView,
  upgradeRunning,
  UPGRADE_IDLE,
  type UpdateInfo,
  type UpdateProgressPayload,
  type UpdateResultPayload,
  type UpgradeUiState,
} from "../src/updateLogic.js";

declare const process: { cwd(): string };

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

// ⑪ 0.8.15：upgradeFromProgress 全序列 0→55→95→96→99→100（真实阶段序列）
let seq = UPGRADE_IDLE;
const seqPercents = [0, 55, 95, 96, 99, 100];
const seqPhases = ["DOWNLOAD", "DOWNLOAD", "DOWNLOAD", "VERIFY_FILE", "SWAP", "DONE"];
const seqOk = seqPercents.every((p, i) => {
  const ev = { phase: seqPhases[i], percent: p, message: "m" + p } satisfies UpdateProgressPayload;
  seq = upgradeFromProgress(seq, ev);
  return seq.status === "running" && seq.percent === p && seq.phase === seqPhases[i].toLowerCase();
});
check("⑪ upgradeFromProgress 0→55→95→96→99→100 逐级推进", seqOk);

// ── 0.8.15：调度纯函数边界 ──
const H = 3_600_000;
const NOW = 100_000_000; // 足够大，使 NOW-25h 仍为正的 lastCheckAt（过期分支）
check("⑫a nextAutoCheckDelay last=0 → 3s 首检", nextAutoCheckDelay(0, NOW, 24) === 3_000);
check("⑫b nextAutoCheckDelay last 非法 → 3s", nextAutoCheckDelay(Number.NaN, NOW, 24) === 3_000);
check(
  "⑫c nextAutoCheckDelay 1h 前查过，24h 间隔 → 还剩 23h",
  nextAutoCheckDelay(NOW - H, NOW, 24) === 23 * H,
);
check(
  "⑫d nextAutoCheckDelay 已过期 → 最小 1s（不立即同步狂刷）",
  nextAutoCheckDelay(NOW - 25 * H, NOW, 24) === 1_000,
);
check(
  "⑫e nextAutoCheckDelay interval 钳制（0/0.2/NaN → 1h）",
  nextAutoCheckDelay(NOW, NOW, 0) === H &&
    nextAutoCheckDelay(NOW, NOW, 0.2) === H &&
    nextAutoCheckDelay(NOW, NOW, Number.NaN) === H &&
    normalizeCheckIntervalMs(24) === 24 * H,
);
check(
  "⑫f 失败退避：60s→120s→240s→480s→封顶 15min",
  nextAutoCheckRetryDelay(1, 24) === 60_000 &&
    nextAutoCheckRetryDelay(2, 24) === 120_000 &&
    nextAutoCheckRetryDelay(3, 24) === 240_000 &&
    nextAutoCheckRetryDelay(4, 24) === 480_000 &&
    nextAutoCheckRetryDelay(5, 24) === 900_000 &&
    nextAutoCheckRetryDelay(50, 24) === 900_000,
);

// ⑲ 共享升级状态视图（SettingsView 进度条读共享 useUpgradeState 后使用同一函数）：
// 共享 store=running+55% 时设置页也必须渲染进度条与 55%（旧实现只看本地 upgrading → 不渲染）
const sharedRunning55: UpgradeUiState = {
  status: "running",
  percent: 55,
  phase: "download",
  message: "正在下载更新包…",
  manualFallback: false,
};
const pv55 = upgradeProgressView(sharedRunning55);
check("⑲a 共享 store=running+55% → 渲染进度条", pv55.showBar === true);
check("⑲b 共享 store=running+55% → 宽度/百分比 55", pv55.percent === 55 && pv55.widthPercent === 55);
const pvIdle = upgradeProgressView(UPGRADE_IDLE);
check("⑲c idle → 不渲染进度条/状态行", pvIdle.showBar === false && pvIdle.showStatus === false);
const pvDone = upgradeProgressView(uDone);
check(
  "⑲d done → 进度条 100%",
  pvDone.showBar === true && pvDone.percent === 100 && pvDone.widthPercent === 100,
);
const pvFail = upgradeProgressView(uFail);
check(
  "⑲e failed → 失败态 + 官网手动兜底",
  pvFail.showBar === false && pvFail.failed === true && pvFail.manualFallback === true,
);
const pvIndet = upgradeProgressView(uIndet);
check("⑲f percent=null → 不定态最小宽度 3%", pvIndet.showBar === true && pvIndet.percent === null && pvIndet.widthPercent === 3);

// ── fake timers（不依赖 node:test / vitest；时钟、定时器全注入） ──
class FakeTimers {
  now = 0;
  private seq = 1;
  private timers = new Map<number, { at: number; fn: () => void }>();
  setTimeout = (fn: () => void, ms: number): number => {
    const id = this.seq++;
    this.timers.set(id, { at: this.now + ms, fn });
    return id;
  };
  clearTimeout = (id: unknown): void => {
    this.timers.delete(id as number);
  };
  get pending(): number {
    return this.timers.size;
  }
  nextDelay(): number | null {
    if (this.timers.size === 0) return null;
    let min = Infinity;
    for (const t of this.timers.values()) if (t.at < min) min = t.at;
    return min - this.now;
  }
  async advance(ms: number): Promise<void> {
    const target = this.now + ms;
    for (;;) {
      let dueId = -1;
      let dueAt = Infinity;
      for (const [id, t] of this.timers) {
        if (t.at <= target && t.at < dueAt) {
          dueAt = t.at;
          dueId = id;
        }
      }
      if (dueId === -1) break;
      const timer = this.timers.get(dueId)!;
      this.timers.delete(dueId);
      this.now = timer.at;
      timer.fn();
      for (let i = 0; i < 8; i++) await Promise.resolve();
    }
    this.now = target;
  }
}

async function testScheduler(): Promise<void> {
  // ⑮ 启动 3s 首检（历史 lastCheckAt 未过期不压制）+ 每次 fire 后重排第 2/3 次
  const timers = new FakeTimers();
  timers.now = 1_000_000;
  let lastCheckAt = timers.now - H; // 1 小时前成功过（24h 间隔未到期）
  let calls = 0;
  const logs: unknown[] = [];
  const sched = startAutoCheckScheduler(
    {
      now: () => timers.now,
      setTimeout: (fn, ms) => timers.setTimeout(fn, ms),
      clearTimeout: (h) => timers.clearTimeout(h),
      getLastCheckAt: () => lastCheckAt,
      check: async () => {
        calls++;
        lastCheckAt = timers.now; // 成功才写最后检查时间
      },
      onError: (e) => logs.push(e),
    },
    24,
  );
  check(
    "⑮a 启动 auto=on 一律 3s 首检（历史 lastCheckAt 未过期不压制）",
    timers.nextDelay() === 3_000,
  );
  await timers.advance(2_999);
  check("⑮b 2999ms 未触发", calls === 0);
  await timers.advance(1);
  check("⑮c 3000ms 触发第 1 次", calls === 1);
  check("⑮d 第 1 次成功后重排下一次（24h 后）", timers.nextDelay() === 24 * H);
  await timers.advance(24 * H - 1);
  check("⑮e 距第 2 次 1ms 时仍未触发", calls === 1);
  await timers.advance(1);
  check("⑮f 间隔到期触发第 2 次（重排生效）", calls === 2);
  check("⑮g 第 2 次后仍重排下一次", timers.nextDelay() === 24 * H);
  await timers.advance(24 * H);
  check("⑮h 间隔到期触发第 3 次（持续周期复查）", calls === 3);
  check("⑮i 成功路径无错误日志", logs.length === 0);
  sched.stop();
  await timers.advance(24 * H * 3);
  check("⑮j stop 后不再触发", calls === 3);

  // ⑯ 失败：不写 lastCheckAt + 退避重试 + 每次失败写日志
  const t2 = new FakeTimers();
  t2.now = 500_000;
  const stored = { lastCheckAt: 0 };
  let attempts = 0;
  const errs: unknown[] = [];
  const sched2 = startAutoCheckScheduler(
    {
      now: () => t2.now,
      setTimeout: (fn, ms) => t2.setTimeout(fn, ms),
      clearTimeout: (h) => t2.clearTimeout(h),
      getLastCheckAt: () => stored.lastCheckAt,
      check: async () => {
        attempts++;
        if (attempts <= 2) throw new Error("offline #" + attempts);
        stored.lastCheckAt = t2.now;
      },
      onError: (e) => errs.push(e),
    },
    24,
  );
  await t2.advance(3_000);
  check("⑯a 首检失败不写 lastCheckAt", attempts === 1 && stored.lastCheckAt === 0);
  check("⑯b 首次失败按 60s 退避重排", t2.nextDelay() === 60_000);
  check("⑯c 失败写日志（onError 非静默）", errs.length === 1);
  await t2.advance(60_000);
  check("⑯d 退避到期触发第 2 次仍失败", attempts === 2 && stored.lastCheckAt === 0);
  check("⑯e 二次失败按 120s 退避重排", t2.nextDelay() === 120_000);
  check("⑯f 两次失败日志 2 条", errs.length === 2);
  await t2.advance(120_000);
  check("⑯g 第 3 次成功后才写 lastCheckAt", attempts === 3 && stored.lastCheckAt === t2.now);
  check("⑯h 成功后重排间隔 24h（退避计数清零）", t2.nextDelay() === 24 * H);
  sched2.stop();
}

async function testRunner(): Promise<void> {
  // ⑰ 共享检查执行器：成功才写 lastCheckAt / 失败写日志不写 / 手动绕过守卫
  let now = 2_000_000;
  let checkCalls = 0;
  let failNext = false;
  const writes: number[] = [];
  const errors: unknown[] = [];
  const checkingSeq: boolean[] = [];
  const results: Array<{ info: UpdateInfo | null; show: boolean }> = [];
  const runner = createUpdateCheckRunner({
    now: () => now,
    checkUpdate: async () => {
      checkCalls++;
      if (failNext) throw new Error("network down");
      return fakeAvail;
    },
    readIgnored: () => "",
    writeLastCheckAt: (at) => writes.push(at),
    onChecking: (c) => checkingSeq.push(c),
    onResult: (info, d) => results.push({ info, show: d.show }),
    onError: (e) => errors.push(e),
  });
  const r1 = await runner.check({ auto: true });
  check(
    "⑰a 成功返回新版且横幅显示",
    r1?.version === fakeAvail.version && results[results.length - 1]?.show === true,
  );
  check("⑰b 成功才写 lastCheckAt（写 1 次，值为当前时刻）", writes.length === 1 && writes[0] === now);
  check("⑰c checking 状态 true→false", checkingSeq.join(",") === "true,false");
  const callsAfter1 = checkCalls;
  await runner.check({ auto: true });
  check("⑰d auto 10s 内重复尝试合并跳过（内存 lastAttemptAt 守卫）", checkCalls === callsAfter1);
  await runner.check(); // 手动（无 auto）绕过守卫
  check("⑰e 手动调用绕过自动守卫", checkCalls === callsAfter1 + 1);
  failNext = true;
  now += 20_000;
  let threw = false;
  try {
    await runner.check();
  } catch {
    threw = true;
  }
  check("⑰f 失败向上抛出", threw === true);
  check("⑰g 失败不写 lastCheckAt", writes.length === 2);
  check("⑰h 失败写日志回调（非静默）", errors.length === 1);
  const callsAfterFail = checkCalls;
  now += 5_000;
  await runner.check({ auto: true });
  check("⑰i 失败后 10s 内 auto 按内存 lastAttemptAt 跳过", checkCalls === callsAfterFail);
  now += 10_000;
  failNext = false;
  await runner.check({ auto: true });
  check("⑰j 10s 后 auto 重试成功并写 lastCheckAt", checkCalls === callsAfterFail + 1 && writes.length === 3);

  // 互斥：进行中第二次调用不双发
  let release: (v: UpdateInfo | null) => void = () => void 0;
  let c2 = 0;
  const runner2 = createUpdateCheckRunner({
    now: () => 1_000,
    checkUpdate: () => {
      c2++;
      return new Promise<UpdateInfo | null>((res) => {
        release = res;
      });
    },
    readIgnored: () => "",
    writeLastCheckAt: () => void 0,
  });
  const p1 = runner2.check();
  const p2 = runner2.check();
  check("⑰k 进行中第二次调用不双发（mutex）", c2 === 1);
  release(fakeAvail);
  const [x1, x2] = await Promise.all([p1, p2]);
  check("⑰l 互斥返回当前结果（进行中 → 旧 info=null）", x1?.version === fakeAvail.version && x2 === null);
}

async function testRuntime(): Promise<void> {
  // ⑱ auto=false 不排定时器；运行中开/关立即生效
  const timers = new FakeTimers();
  timers.now = 100_000;
  let enabled = false;
  let attempts = 0;
  let stamp = 0;
  const runtime = createAutoUpdateRuntime({
    isEnabled: () => enabled,
    now: () => timers.now,
    setTimeout: (fn, ms) => timers.setTimeout(fn, ms),
    clearTimeout: (h) => timers.clearTimeout(h),
    getLastCheckAt: () => stamp,
    check: async () => {
      attempts++;
      stamp = timers.now;
    },
  });
  const stopWhenDisabled = runtime.start(24);
  check("⑱a auto=false 启动不排定时器", timers.pending === 0 && !runtime.isActive());
  await timers.advance(H);
  check("⑱b auto=false 时间推进也不检查", attempts === 0);
  runtime.setEnabled(true, 24);
  check("⑱c 运行中打开 auto → 排 3s 首检", timers.nextDelay() === 3_000 && runtime.isActive());
  await timers.advance(3_000);
  check("⑱d 打开后 3s 检查 1 次", attempts === 1);
  runtime.setEnabled(false, 24);
  check("⑱e 运行中关闭 auto → 立即清掉定时器", timers.pending === 0 && !runtime.isActive());
  await timers.advance(48 * H);
  check("⑱f 关闭后不再检查", attempts === 1);
  runtime.setEnabled(true, 24);
  await timers.advance(3_000);
  check("⑱g 再次打开 auto 恢复调度", attempts === 2);
  stopWhenDisabled(); // auto=false 时 start 返回空清理函数，不得误停后来开启的调度
  check("⑱h auto=false 时的空清理函数不误停调度", runtime.isActive());
  runtime.stop();
  check("⑱i runtime.stop 后调度清空", !runtime.isActive() && timers.pending === 0);

  // 复查间隔变更（React effect cleanup→start 同 tick）：保留主锚点重排，不重新 3s 首检
  const t4 = new FakeTimers();
  t4.now = 1_000_000;
  let stamp4 = 0;
  let runs4 = 0;
  const rt4 = createAutoUpdateRuntime({
    isEnabled: () => true,
    now: () => t4.now,
    setTimeout: (fn, ms) => t4.setTimeout(fn, ms),
    clearTimeout: (h) => t4.clearTimeout(h),
    getLastCheckAt: () => stamp4,
    check: async () => {
      runs4++;
      stamp4 = t4.now;
    },
  });
  const stopA = rt4.start(24);
  await t4.advance(3_000);
  check("⑱j 首次 3s 检查成功", runs4 === 1);
  stopA(); // 模拟 React effect cleanup
  const stopB = rt4.start(12); // 同 tick 新 effect（间隔变更）
  check("⑱k 间隔变更只按 lastCheckAt 重排（12h），不重新 3s 首检", t4.nextDelay() === 12 * H);
  await t4.advance(3_000);
  check("⑱l 间隔变更后 3s 不触发额外检查", runs4 === 1);
  await t4.advance(12 * H - 3_000);
  check("⑱m 12h 到期触发下一次", runs4 === 2);
  stopB();
  await t4.advance(H);
  check("⑱n 清理（延迟 0ms）后不再触发", runs4 === 2);
}

async function testSourceAndCss(): Promise<void> {
  // ⑳ 源码/CSS 回归断言（读真实文件；node 内置模块动态 import，不依赖 @types/node）
  // @ts-ignore TS 无 @types/node（与 run_emptystate.ts 同口径）
  const fs = await import("node:fs");
  const root = process.cwd();
  const read = (p: string): string => fs.readFileSync(root + "/" + p, "utf8");

  const css = read("src/styles.css");
  const fillRule = /\.updatebanner-progress-fill\s*\{([^}]*)\}/.exec(css);
  const indetRule = /\.updatebanner-progress-fill\.is-indeterminate\s*\{([^}]*)\}/.exec(css);
  check(
    "⑳a CSS .updatebanner-progress-fill 含 display:block（回归：span 填充块尺寸生效）",
    !!fillRule && /display\s*:\s*block/.test(fillRule[1]),
  );
  check(
    "⑳b CSS indeterminate 仍有 width+animation 且继承 display:block",
    !!indetRule &&
      /\bwidth\s*:/.test(indetRule[1]) &&
      /\banimation\s*:/.test(indetRule[1]) &&
      !!fillRule &&
      /display\s*:\s*block/.test(fillRule[1]),
  );

  const settings = read("src/components/SettingsView.tsx");
  check(
    "⑳c SettingsView 读共享 store（useUpdateBanner/useUpgradeState）",
    settings.includes("useUpdateBanner()") && settings.includes("useUpgradeState()"),
  );
  check(
    "⑳d SettingsView 进度条走共享进度视图 upgView.showBar/widthPercent",
    settings.includes("upgView.showBar") && settings.includes("upgView.widthPercent"),
  );
  check(
    "⑳e SettingsView 已删除第二套自动调度 effect（无 if (!autoUpdate) return;）",
    !settings.includes("if (!autoUpdate) return;"),
  );
  check(
    "⑳f SettingsView 不再写 lastCheckAt（成功才写由共享执行器负责）",
    !settings.includes('localStorage.setItem("jmail.updater.lastCheckAt"'),
  );
  check(
    "⑳g SettingsView auto 开关调共享 setAutoUpdateEnabled(v, intervalH)",
    settings.includes("setAutoUpdateEnabled(v, intervalH)"),
  );
  check("⑳h SettingsView 升级入口走共享 startUpgrade()", settings.includes("startUpgrade()"));

  const bannerSrc = read("src/updateBanner.ts");
  check(
    "⑳i updateBanner.ts：成功才写 lastCheckAt（无 finally 无脑写）",
    bannerSrc.includes("writeLastCheckAt") && !/finally\s*\{[^}]*writeLastCheckAt/.test(bannerSrc),
  );
  check(
    "⑳j updateBanner.ts 失败日志非静默（console.error + write_error_log）",
    bannerSrc.includes("console.error(msg)") && bannerSrc.includes('invoke("write_error_log"'),
  );
  check(
    "⑳k updateBanner.ts 启动首检走调度器（startAutoUpdateCheck→autoUpdateRuntime.start）",
    bannerSrc.includes("autoUpdateRuntime.start(intervalHours)"),
  );
}

async function main(): Promise<void> {
  await testScheduler();
  await testRunner();
  await testRuntime();
  await testSourceAndCss();
  if (failCount > 0) {
    throw new Error(`updateBanner assert failed: ${failCount}`); // 非零退出 = node 未捕获异常
  }
  console.log("VERIFY-RESULT=PASS");
}

main().catch((e) => {
  console.log(`VERIFY-RESULT=FAIL fail=${failCount} error=${e instanceof Error ? e.message : String(e)}`);
  throw e; // 非零退出
});
