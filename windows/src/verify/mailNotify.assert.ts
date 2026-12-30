// 2026-12-17 项目负责人：Windows「新邮件到达通知」行为断言。
// 跑法（在 Jmail/windows/src 下）：
//   npx tsc src/mailNotify.ts src/i18n.ts verify/mailNotify.assert.ts --outDir verify/out \
//     --module es2022 --target es2021 --moduleResolution bundler --strict --esModuleInterop --skipLibCheck
//   node verify/out/verify/mailNotify.assert.js
// 覆盖：聚合计数 / 同轮合并与去重 / 开关关闭不弹 / 内容格式（三语） /
//       点击定位回调+命令接线 / 频率控制（冷却+跨轮合并）。
// 形状纪律：替身事件用 satisfies SyncDoneLike，与壳侧 SyncAllState 的
// camelCase 字段（api/types.ts SyncAllStateDto）逐字段一致。
import {
  accountIdFromNotificationAction,
  MailNotifier,
  type SyncDoneLike,
} from "../src/mailNotify.js";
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
  /** 通知 id = 账号 id（点击 actionPerformed 的映射键） */
  accountId: number;
}
let shown: Shown[] = [];
let snapshots: number[] = [];
let enabled = true;
let lang: Lang = "zh";

function makeNotifier(cooldownMs?: number, captureSnapshots = false): MailNotifier {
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
    show: (title, body, accountId) => {
      shown.push({ title, body, accountId });
    },
    onChange: (snap) => {
      if (captureSnapshots) snapshots.push(snap.total);
    },
  });
}
const done = (accountId: number, email: string, pulledNew: number): SyncDoneLike =>
  ({ accountId, email, state: "done", pulledNew }) satisfies SyncDoneLike;

// ── ① 聚合计数 + 每账号一条 + 内容格式（zh） ─────────────────────
{
  const n = makeNotifier();
  n.beginRound();
  n.record(done(1, "info8@example.test", 2));
  n.finishRound();
  check("①a 单账号 2 封 → 恰好一条通知", shown.length === 1);
  check("①b 标题=账号邮箱", shown[0]?.title === "info8@example.test");
  check("①c 正文=您收到 2 封新邮件。", shown[0]?.body === "您收到 2 封新邮件。");
  check(
    "①d 内容仅账号+计数（无发件人/主题/正文）",
    shown[0]?.title === "info8@example.test" && /^您收到 \d+ 封新邮件。$/.test(shown[0]?.body ?? ""),
  );
}

// ── ② 同轮合并 + 去重 + 多账号每账号一条 ─────────────────────────
{
  shown = [];
  const n = makeNotifier();
  n.beginRound();
  // 同账号同轮重复 done 事件（重放/重复）：不重复累加，取较大值
  n.record(done(1, "info8@example.test", 2));
  n.record(done(1, "info8@example.test", 2));
  n.record(done(1, "info8@example.test", 3));
  // 多账号：各一条
  n.record(done(2, "work@example.com", 1));
  n.finishRound();
  check("②a 同轮多账号 → 每账号一条（共 2 条）", shown.length === 2);
  const a1 = shown.find((s) => s.title === "info8@example.test");
  const a2 = shown.find((s) => s.title === "work@example.com");
  check("②b 同账号重复 done 不重复计（取较大值 3 而非相加 7）", a1?.body === "您收到 3 封新邮件。");
  check("②c 另一账号独立计数 1", a2?.body === "您收到 1 封新邮件。");
  // 同轮合并：一轮内同账号只此一条，无逐封通知
  check(
    "②d 同轮仅按账号各一条（无逐封刷屏）",
    shown.filter((s) => s.title === "info8@example.test").length === 1,
  );
}

// ── ③ 智能通知开关关闭不弹 ───────────────────────────────────────
{
  shown = [];
  const n = makeNotifier();
  enabled = false;
  n.beginRound();
  n.record(done(1, "info8@example.test", 5));
  n.finishRound();
  check("③a notifyOn=false → 不弹", shown.length === 0);
  // 关闭时应丢弃冷却中的待发累积，之后重开也不补弹
  enabled = true;
  n.beginRound();
  n.record(done(1, "info8@example.test", 1));
  n.finishRound();
  check("③b 重新开启后新一轮正常弹", shown.length === 1);
  // 冷却中途关闭 → 定时器到期也不弹
  shown = [];
  enabled = true;
  n.beginRound();
  n.record(done(1, "info8@example.test", 2));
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

// ── ⑤ 点击定位：通知 id=账号 id + 插件 actionPerformed 解析 ──────
// 根因：window.Notification 被 tauri-plugin-notification 注入 shim 接管，onclick
// 不入参永不触发；点击只经插件 actionPerformed（actionId=tap, notification.id）。
{
  shown = [];
  enabled = true;
  const n = makeNotifier();
  n.beginRound();
  n.record(done(7, "info8@example.test", 2));
  n.finishRound();
  check("⑤a 通知发出携带账号 id（通知 id = accountId）", shown[0]?.accountId === 7);
  const ev = (id: unknown, actionId = "tap") => ({ actionId, notification: { id } });
  check("⑤b tap + 正整数通知 id → 解析出账号 id", accountIdFromNotificationAction(ev(7)) === 7);
  check(
    "⑤c 非 tap / 非法 id → null（不误定位）",
    accountIdFromNotificationAction(ev(7, "reply")) === null &&
      accountIdFromNotificationAction(ev(0)) === null &&
      accountIdFromNotificationAction(ev(-3)) === null &&
      accountIdFromNotificationAction(ev(1.5)) === null &&
      accountIdFromNotificationAction(ev("7")) === null &&
      accountIdFromNotificationAction({ actionId: "tap", notification: null }) === null,
  );
  // 多账号：各通知带各自账号 id（不串）
  shown = [];
  n.beginRound();
  n.record(done(7, "a@example.com", 1));
  n.record(done(8, "b@example.com", 1));
  advance(60_000);
  n.finishRound();
  const a = shown.find((s) => s.title === "a@example.com");
  const b = shown.find((s) => s.title === "b@example.com");
  check("⑤d 多账号通知各带对应账号 id", a?.accountId === 7 && b?.accountId === 8);
}

// ── ⑥ 频率控制：冷却 + 跨轮合并（不轰炸） ────────────────────────
{
  shown = [];
  enabled = true;
  timers = [];
  now = 5_000_000;
  const n = makeNotifier(); // 默认 60s 冷却
  n.beginRound();
  n.record(done(1, "info8@example.test", 1));
  n.finishRound();
  check("⑥a 首轮立即弹 1 条", shown.length === 1 && shown[0].body === "您收到 1 封新邮件。");
  advance(10_000);
  n.beginRound();
  n.record(done(1, "info8@example.test", 2));
  n.finishRound();
  check("⑥b 10s 后连续同步：冷却中不弹", shown.length === 1);
  advance(10_000);
  n.beginRound();
  n.record(done(1, "info8@example.test", 3));
  n.finishRound();
  check("⑥c 再过 10s 再同步：仍不弹", shown.length === 1);
  // 另一账号不受账号 1 冷却影响（每账号独立冷却）
  n.beginRound();
  n.record(done(2, "work@example.com", 1));
  n.finishRound();
  check("⑥d 其他账号独立冷却：立即弹 1 条", shown.length === 2 && shown[1].title === "work@example.com");
  // 冷却到期：账号 1 合并跨轮计数 2+3=5 一条发出（不再逐轮发）
  advance(40_000); // 首轮后 60s
  const acct1 = shown.filter((s) => s.title === "info8@example.test");
  check("⑥e 冷却到期合并为一条（2 条累积 → 总条数 2）", acct1.length === 2);
  check("⑥f 合并计数 2+3=5", acct1[1]?.body === "您收到 5 封新邮件。");
  // 再等 60s 不再重发
  advance(120_000);
  check("⑥g 冷却结束后不重复弹", shown.filter((s) => s.title === "info8@example.test").length === 2);
  n.dispose();
}

// ── ⑦ 失败/取消轮不弹 ────────────────────────────────────────────
{
  shown = [];
  timers = [];
  now = 8_000_000;
  const n = makeNotifier();
  n.beginRound();
  n.record(done(1, "info8@example.test", 2));
  n.record({ accountId: 2, email: "f@example.com", state: "failed", pulledNew: 9 });
  n.discardRound(); // 模拟本轮有失败（既有口径：有失败不触发新邮件通知）
  n.finishRound();
  check("⑦a 本轮失败丢弃 → 不弹", shown.length === 0);
  check("⑦b 失败/取消后状态栏不计（快照 0）", n.snapshot().total === 0);
}

// ── ⑨ 三轮同值（测试通道 实测场景）：每轮 2 封、间隔 2min → 气泡与状态栏均每轮 2 ──
// 旧痛：气泡 2/2/2，状态栏按 MessageFetched 跨轮累计 2/4/6。现统一口径后状态栏 2/2/2。
{
  shown = [];
  timers = [];
  now = 9_000_000;
  enabled = true;
  const n = makeNotifier();
  const perRound: Array<{ body: string | undefined; total: number }> = [];
  for (let i = 0; i < 3; i++) {
    if (i > 0) advance(120_000);
    n.beginRound();
    n.record(done(1, "ad@example.test", 2));
    n.finishRound();
    perRound.push({ body: shown[shown.length - 1]?.body, total: n.snapshot().total });
  }
  check("⑨a 三轮气泡均为 2 封（每轮一条）", perRound.every((r) => r.body === "您收到 2 封新邮件。") && shown.length === 3);
  check("⑨b 状态栏同源每轮 2（2/4/6 累计已消除）", perRound.every((r) => r.total === 2));
  n.dispose();
}

// ── ⑩ 冷却窗口合并计数 + 状态栏与气泡同源一致 ────────────────────
{
  shown = [];
  timers = [];
  now = 10_000_000;
  enabled = true;
  snapshots = [];
  const n = makeNotifier(undefined, true);
  n.beginRound();
  n.record(done(1, "info8@example.test", 2));
  n.finishRound();
  check("⑩a 首轮弹 2、快照 2", shown.length === 1 && shown[0].body === "您收到 2 封新邮件。" && n.snapshot().total === 2);
  advance(20_000);
  n.beginRound();
  n.record(done(1, "info8@example.test", 2));
  n.finishRound();
  check("⑩b 冷却内新一轮 2：不弹、状态栏待发 2", shown.length === 1 && n.snapshot().total === 2);
  advance(20_000);
  n.beginRound();
  n.record(done(1, "info8@example.test", 2));
  n.finishRound();
  check("⑩c 冷却内再一轮 2：合并待发 4、状态栏 4", shown.length === 1 && n.snapshot().total === 4);
  advance(20_000); // 首轮后 60s → 冷却到期发出合并的 4
  check(
    "⑩d 冷却到期气泡=您收到 4 封新邮件。且与状态栏 4 一致",
    shown.length === 2 && shown[1].body === "您收到 4 封新邮件。" && n.snapshot().total === 4,
  );
  n.beginRound();
  n.finishRound(); // 无新增轮
  check("⑩e 下一轮无新增：状态栏归零=已是最新", n.snapshot().total === 0);
  check(
    "⑩f onChange 快照序列含 0/2/4（状态栏接线可验）",
    snapshots.includes(0) && snapshots.includes(2) && snapshots.includes(4),
  );
  n.dispose();
}

// ── ⑪ 通知关闭：不弹但状态栏仍显示本轮新增（应用内口径）；重开不补弹 ──
{
  shown = [];
  timers = [];
  now = 11_000_000;
  enabled = false;
  const n = makeNotifier();
  n.beginRound();
  n.record(done(1, "info8@example.test", 5));
  n.finishRound();
  check("⑪a notifyOn=false：不弹、状态栏本轮 5", shown.length === 0 && n.snapshot().total === 5);
  enabled = true;
  advance(120_000);
  check("⑪b 重开后不补弹旧累积", shown.length === 0);
  n.dispose();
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
  const foregroundRs = read("../src-tauri/src/foreground.rs");
  const statusBar = read("src/components/StatusBar.tsx");
  const progress = read("src-sync/progress.tsx");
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
    "⑧g Rust focus_main_window 命令打点并复用壳侧 show_main_window",
    /pub fn focus_main_window\(app: AppHandle, state: State<'_, AppState>\)\s*\{\s*boot_log\(&state\.data_dir, "focus_main_window"\);\s*crate::show_main_window\(&app\);/.test(
      commands,
    ) && /commands::focus_main_window,/.test(mainRs),
  );
  check("⑧h i18n 实际语言集为 zh/zh-TW/en", /export type Lang = "zh" \| "zh-TW" \| "en";/.test(i18n));
  check(
    "⑧i i18n 三语 notify.newMail 均已补齐",
    i18n.includes('"notify.newMail": "您收到 {n} 封新邮件。"') &&
      i18n.includes('"notify.newMail": "您收到 {n} 封新郵件。"') &&
      i18n.includes('"notify.newMail": "You received {n} new message(s)."'),
  );
  // 2026-12-18 点击链路修复接线
  check(
    "⑧j store 用插件 sendNotification 且通知 id=accountId",
    /sendNotification\(\{\s*id:\s*accountId,\s*title,\s*body\s*\}\)/.test(store),
  );
  check(
    "⑧k store 注册 onAction 并以 actionPerformed 的 notification.id 定位账号",
    /await onAction\(\(ev\)\s*=>\s*\{/.test(store) &&
      /accountIdFromNotificationAction\(ev\)/.test(store) &&
      /if \(accountId != null\) activateAccountInbox\(accountId\)/.test(store) &&
      /await bindNewMailNotificationActions\(\)/.test(store),
  );
  check("⑧l store 不再使用浏览器 Notification onclick（插件 shim 下永不触发）", !/note\.onclick/.test(store) && !/new Notification\(/.test(store));
  // 2026-12-18 计数口径统一接线
  check(
    "⑧m status 栏计数改读 store.newMailCount（与气泡同源），不再按 MessageFetched 累计",
    /const newMail = s\.newMailCount;/.test(statusBar) &&
      !/syncEvents\.filter\(\(e\) => e\.kind === "MessageFetched"\)/.test(statusBar) &&
      /sync\.doneNew", \{ n: newMail \}/.test(statusBar),
  );
  check(
    "⑧n store 把 MailNotifier.onChange 快照写入 newMailCount",
    /onChange:\s*\(snap\)\s*=>\s*\{\s*useStore\.setState\(\{ newMailCount: snap\.total \}\);/.test(store),
  );
  // 2026-12-18 focus 加固接线
  check(
    "⑧o Rust show_main_window 追加 Windows 前台加固",
    /pub\(crate\) fn show_main_window\(app: &tauri::AppHandle\)[\s\S]*?foreground::force_main_window\(app, &w\);/.test(mainRs) &&
      /mod foreground;/.test(mainRs),
  );
  check(
    "⑧p foreground 加固含 AttachThreadInput/topmost 翻转/SetForegroundWindow + boot-log",
    /AttachThreadInput/.test(foregroundRs) &&
      /SetForegroundWindow/.test(foregroundRs) &&
      /HWND_TOPMOST/.test(foregroundRs) &&
      /focus_main_window_forced/.test(foregroundRs),
  );
  // 2026-12-18 观察项：进度窗完成自动隐藏 + 主窗托盘隐藏联动
  check(
    "⑧q progress.tsx 成功完成自动隐藏（失败保留）且 running 复位完成态",
    /if \(!allDone \|\| failSummary\) return;/.test(progress) &&
      /invoke\("hide_sync_window"\)/.test(progress) &&
      /setAllDone\(false\);\s*\n\s*setFailSummary\(""\);/.test(progress),
  );
  check("⑧r Rust 主窗隐藏到托盘时一并隐藏进度窗", /hide_sync_window_if_any\(app\)/.test(mainRs) && /hide_sync_window_if_any\(win2\.app_handle\(\)\)/.test(mainRs));
}

await testWiring();

console.log(`\nMAIL-NOTIFY-RESULT=${failCount === 0 ? "PASS" : "FAIL"} fail=${failCount}`);
if (failCount > 0) {
  process.exitCode = 1;
}
