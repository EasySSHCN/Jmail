// 2026-12-17 LB：Windows「新邮件到达通知」行为断言。
// 跑法（在 Jmail/windows/src 下）：
//   npx tsc src/mailNotify.ts src/i18n.ts verify/mailNotify.assert.ts --outDir verify/out \
//     --module es2022 --target es2021 --moduleResolution bundler --strict --esModuleInterop --skipLibCheck
//   node verify/out/verify/mailNotify.assert.js
// 覆盖：聚合计数 / 同轮合并与去重 / 开关关闭不弹 / 内容格式（三语） /
//       点击定位回调+命令接线 / 频率控制（冷却+跨轮合并）。
// 形状纪律：替身事件用 satisfies SyncDoneLike，与壳侧 SyncAllState 的
// camelCase 字段（api/types.ts SyncAllStateDto）逐字段一致。
import { MailNotifier, type SyncDoneLike } from "../src/mailNotify.js";
import { translate, type Lang } from "../src/i18n.js";

declare const process: { cwd(): string; exitCode?: number };

let failCount = 0;
function check(name: string, cond: boolean): void {
  console.log(`${cond ? "PASS" : "FAIL"} ${name}`);
  if (!cond) failCount++;
}

// ── 可注入时钟/定时器 ─────────────────────────────────────────────
let now = 1_000_000;
let nextTimerId = 1;
let timers: Array<{ id: number; at: number; fn: () => void }> = [];
const schedule = (fn: () => void, delayMs: number): number => {
  const id = nextTimerId++;
  timers.push({ id, at: now + delayMs, fn });
  return id;
};
const cancel = (handle: unknown): void => {
  timers = timers.filter((t) => t.id !== handle);
};
function advance(ms: number): void {
  now += ms;
  for (;;) {
    const due = timers.filter((t) => t.at <= now).sort((a, b) => a.at - b.at)[0];
    if (!due) break;
    timers = timers.filter((t) => t.id !== due.id);
    due.fn();
  }
}

// ── 通知替身 ──────────────────────────────────────────────────────
interface Shown {
  title: string;
  body: string;
  onClick: () => void;
}
let shown: Shown[] = [];
let activated: number[] = [];
let enabled = true;
let lang: Lang = "zh";

function makeNotifier(cooldownMs?: number): MailNotifier {
  return new MailNotifier({
    cooldownMs,
    now: () => now,
    schedule,
    cancel,
    isEnabled: () => enabled,
    format: (email, count) => ({
      title: email,
      body: translate(lang, "notify.newMail", { n: count }),
    }),
    show: (title, body, onClick) => {
      shown.push({ title, body, onClick });
    },
    activate: (accountId) => {
      activated.push(accountId);
    },
  });
}
const done = (accountId: number, email: string, pulledNew: number): SyncDoneLike =>
  ({ accountId, email, state: "done", pulledNew }) satisfies SyncDoneLike;

// ── ① 聚合计数 + 每账号一条 + 内容格式（zh） ─────────────────────
{
  const n = makeNotifier();
  n.beginRound();
  n.record(done(1, "info8@126.com", 2));
  n.finishRound();
  check("①a 单账号 2 封 → 恰好一条通知", shown.length === 1);
  check("①b 标题=账号邮箱", shown[0]?.title === "info8@126.com");
  check("①c 正文=您收到 2 封新邮件。", shown[0]?.body === "您收到 2 封新邮件。");
  check(
    "①d 内容仅账号+计数（无发件人/主题/正文）",
    shown[0]?.title === "info8@126.com" && /^您收到 \d+ 封新邮件。$/.test(shown[0]?.body ?? ""),
  );
}

// ── ② 同轮合并 + 去重 + 多账号每账号一条 ─────────────────────────
{
  shown = [];
  const n = makeNotifier();
  n.beginRound();
  // 同账号同轮重复 done 事件（重放/重复）：不重复累加，取较大值
  n.record(done(1, "info8@126.com", 2));
  n.record(done(1, "info8@126.com", 2));
  n.record(done(1, "info8@126.com", 3));
  // 多账号：各一条
  n.record(done(2, "work@example.com", 1));
  n.finishRound();
  check("②a 同轮多账号 → 每账号一条（共 2 条）", shown.length === 2);
  const a1 = shown.find((s) => s.title === "info8@126.com");
  const a2 = shown.find((s) => s.title === "work@example.com");
  check("②b 同账号重复 done 不重复计（取较大值 3 而非相加 7）", a1?.body === "您收到 3 封新邮件。");
  check("②c 另一账号独立计数 1", a2?.body === "您收到 1 封新邮件。");
  // 同轮合并：一轮内同账号只此一条，无逐封通知
  check(
    "②d 同轮仅按账号各一条（无逐封刷屏）",
    shown.filter((s) => s.title === "info8@126.com").length === 1,
  );
}

// ── ③ 智能通知开关关闭不弹 ───────────────────────────────────────
{
  shown = [];
  const n = makeNotifier();
  enabled = false;
  n.beginRound();
  n.record(done(1, "info8@126.com", 5));
  n.finishRound();
  check("③a notifyOn=false → 不弹", shown.length === 0);
  // 关闭时应丢弃冷却中的待发累积，之后重开也不补弹
  enabled = true;
  n.beginRound();
  n.record(done(1, "info8@126.com", 1));
  n.finishRound();
  check("③b 重新开启后新一轮正常弹", shown.length === 1);
  // 冷却中途关闭 → 定时器到期也不弹
  shown = [];
  enabled = true;
  n.beginRound();
  n.record(done(1, "info8@126.com", 2));
  n.finishRound(); // 距离上次通知 0ms → 冷却中（deferred）
  check("③c 冷却中暂不弹", shown.length === 0);
  enabled = false;
  advance(60_000);
  check("③d 冷却到期时 notifyOn=false → 不弹且丢弃累积", shown.length === 0);
  enabled = true;
  advance(60_000);
  check("③e 关闭丢弃后重开不再补弹旧累积", shown.length === 0);
}

// ── ④ 三语内容格式（实际语言集 zh / zh-TW / en） ─────────────────
{
  const zh = translate("zh", "notify.newMail", { n: 2 });
  const tw = translate("zh-TW", "notify.newMail", { n: 2 });
  const en = translate("en", "notify.newMail", { n: 2 });
  check("④a zh：您收到 2 封新邮件。", zh === "您收到 2 封新邮件。");
  check("④b zh-TW：您收到 2 封新郵件。", tw === "您收到 2 封新郵件。");
  check("④c en：You received 2 new message(s).", en === "You received 2 new message(s).");
  // 格式器实时读 lang：切语言后下一条用新语言
  shown = [];
  enabled = true;
  const n = makeNotifier();
  lang = "zh-TW";
  n.beginRound();
  n.record(done(9, "tw@example.com", 4));
  n.finishRound();
  check("④d 切换 zh-TW 后正文跟随", shown[0]?.body === "您收到 4 封新郵件。");
  lang = "en";
  n.beginRound();
  n.record(done(10, "en@example.com", 4));
  n.finishRound();
  check("④e 切换 en 后正文跟随", shown[1]?.body === "You received 4 new message(s).");
  lang = "zh";
}

// ── ⑤ 点击定位：通知点击回调 → activate(accountId) ───────────────
{
  shown = [];
  activated = [];
  enabled = true;
  const n = makeNotifier();
  n.beginRound();
  n.record(done(7, "info8@126.com", 2));
  n.finishRound();
  shown[0]?.onClick();
  check("⑤a 点击通知回调 → activate 收到该账号 id", activated.length === 1 && activated[0] === 7);
  // 账号定位回调绑定的是各自账号（多账号两条不串）
  activated = [];
  shown = [];
  n.beginRound();
  n.record(done(7, "a@example.com", 1));
  n.record(done(8, "b@example.com", 1));
  advance(60_000);
  n.finishRound();
  shown.find((s) => s.title === "b@example.com")?.onClick();
  check("⑤b 多账号点击各自定位到对应账号", activated.length === 1 && activated[0] === 8);
}

// ── ⑥ 频率控制：冷却 + 跨轮合并（不轰炸） ────────────────────────
{
  shown = [];
  enabled = true;
  timers = [];
  now = 5_000_000;
  const n = makeNotifier(); // 默认 60s 冷却
  n.beginRound();
  n.record(done(1, "info8@126.com", 1));
  n.finishRound();
  check("⑥a 首轮立即弹 1 条", shown.length === 1 && shown[0].body === "您收到 1 封新邮件。");
  advance(10_000);
  n.beginRound();
  n.record(done(1, "info8@126.com", 2));
  n.finishRound();
  check("⑥b 10s 后连续同步：冷却中不弹", shown.length === 1);
  advance(10_000);
  n.beginRound();
  n.record(done(1, "info8@126.com", 3));
  n.finishRound();
  check("⑥c 再过 10s 再同步：仍不弹", shown.length === 1);
  // 另一账号不受账号 1 冷却影响（每账号独立冷却）
  n.beginRound();
  n.record(done(2, "work@example.com", 1));
  n.finishRound();
  check("⑥d 其他账号独立冷却：立即弹 1 条", shown.length === 2 && shown[1].title === "work@example.com");
  // 冷却到期：账号 1 合并跨轮计数 2+3=5 一条发出（不再逐轮发）
  advance(40_000); // 首轮后 60s
  const acct1 = shown.filter((s) => s.title === "info8@126.com");
  check("⑥e 冷却到期合并为一条（2 条累积 → 总条数 2）", acct1.length === 2);
  check("⑥f 合并计数 2+3=5", acct1[1]?.body === "您收到 5 封新邮件。");
  // 再等 60s 不再重发
  advance(120_000);
  check("⑥g 冷却结束后不重复弹", shown.filter((s) => s.title === "info8@126.com").length === 2);
  n.dispose();
}

// ── ⑦ 失败/取消轮不弹 ────────────────────────────────────────────
{
  shown = [];
  timers = [];
  now = 8_000_000;
  const n = makeNotifier();
  n.beginRound();
  n.record(done(1, "info8@126.com", 2));
  n.record({ accountId: 2, email: "f@example.com", state: "failed", pulledNew: 9 });
  n.discardRound(); // 模拟本轮有失败（既有口径：有失败不触发新邮件通知）
  n.finishRound();
  check("⑦a 本轮失败丢弃 → 不弹", shown.length === 0);
}

// ── ⑧ 源码/命令接线断言（真实文件） ──────────────────────────────
async function testWiring(): Promise<void> {
  // @ts-ignore TS 无 @types/node（与 run_emptystate.ts 同口径）
  const fs = await import("node:fs");
  const root = process.cwd();
  const read = (p: string): string => fs.readFileSync(root + "/" + p, "utf8");
  const store = read("src/store.ts");
  const client = read("src/api/client.ts");
  const commands = read("../src-tauri/src/commands.rs");
  const mainRs = read("../src-tauri/src/main.rs");
  const i18n = read("src/i18n.ts");

  check("⑧a store 监听把 sync-all-state 送入 mailNotifier.record(st)", /mailNotifier\.record\(st\)/.test(store));
  check(
    "⑧b 两处同步编排都 beginRound/finishRound（单账号+全部）",
    (store.match(/mailNotifier\.beginRound\(\)/g) ?? []).length >= 2 &&
      (store.match(/mailNotifier\.finishRound\(\)/g) ?? []).length >= 2,
  );
  check("⑧c 通知开关 isEnabled 读 store.notifyOn", /isEnabled:\s*\(\)\s*=>\s*useStore\.getState\(\)\.notifyOn/.test(store));
  check(
    "⑧d 点击定位 activateAccountInbox：setView(mail)+focusMainWindow+selectAccount",
    /function activateAccountInbox/.test(store) &&
      /s\.setView\("mail"\)/.test(store) &&
      /api\.focusMainWindow\(\)/.test(store) &&
      /s\.selectAccount\(accountId\)/.test(store),
  );
  check("⑧e 标题=账号邮箱（format title: email）", /format:\s*\(email,\s*count\)\s*=>\s*\(\{\s*title:\s*email/.test(store));
  check("⑧f client 暴露 focus_main_window 命令", /focusMainWindow:\s*\(\):\s*Promise<void>\s*=>\s*invoke\("focus_main_window"\)/.test(client));
  check(
    "⑧g Rust focus_main_window 命令复用壳侧 show_main_window",
    /pub fn focus_main_window\(app: AppHandle\)\s*\{\s*crate::show_main_window\(&app\);/.test(commands) &&
      /commands::focus_main_window,/.test(mainRs),
  );
  check("⑧h i18n 实际语言集为 zh/zh-TW/en", /export type Lang = "zh" \| "zh-TW" \| "en";/.test(i18n));
  check(
    "⑧i i18n 三语 notify.newMail 均已补齐",
    i18n.includes('"notify.newMail": "您收到 {n} 封新邮件。"') &&
      i18n.includes('"notify.newMail": "您收到 {n} 封新郵件。"') &&
      i18n.includes('"notify.newMail": "You received {n} new message(s)."'),
  );
}

await testWiring();

console.log(`\nMAIL-NOTIFY-RESULT=${failCount === 0 ? "PASS" : "FAIL"} fail=${failCount}`);
if (failCount > 0) {
  process.exitCode = 1;
}
