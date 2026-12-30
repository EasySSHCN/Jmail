// 2026-12-26 新邮件浮动提醒（相关改进）纯逻辑/静态断言——设计 §2 / §4。
// 运行：在 windows/src 下 esbuild bundle → node（不启动 Tauri/exe/网络）。
// 覆盖：payload 字段与契约对齐 / 800ms 合并 / 同 messageId 去重 / 最多 3 批且溢出合并 /
//       单条 active / notifyOn=false 不入队 / 显示失败只回退一次 / 提醒窗 DOM+CSS 静态断言 /
//       api/store/App 接线与三语 i18n 键。
// @ts-ignore 工作区无 @types/node；esbuild 打包时解析 node 内置模块
import { readFileSync } from "node:fs";
// @ts-ignore
import { join } from "node:path";
import {
  buildMailAlertPayload,
  MAIL_ALERT_ENTER_MS,
  MAIL_ALERT_EXIT_MS,
  MAIL_ALERT_HOLD_MS,
  MAIL_ALERT_MAX_BATCHES,
  MAIL_ALERT_MERGE_MS,
  MAIL_ALERT_QUEUE_ADVANCE_MS,
  MAIL_ALERT_VISIBLE_MS,
  MailAlertQueue,
  makeMailAlertBatch,
  newMailIdsForAlert,
  type MailAlertBatch,
  type MailAlertMessage,
  type MailAlertPayload,
} from "../mailAlert";
import { translate } from "../i18n";

declare const process: { cwd(): string };

const results: string[] = [];
let pass = 0;
let fail = 0;
const check = (name: string, ok: boolean, extra = "") => {
  results.push(`${ok ? "PASS" : "FAIL"}  ${name}${extra ? `  ${extra}` : ""}`);
  if (ok) pass++;
  else fail++;
};
const read = (rel: string): string => readFileSync(join(process.cwd(), rel), "utf8") as string;

// ── 可注入时钟（调度/取消与队列同形）────────────────────────────────────────
interface Task {
  id: number;
  at: number;
  fn: () => void;
  cancelled: boolean;
}
function makeClock() {
  let now = 0;
  let nextId = 1;
  const tasks: Task[] = [];
  return {
    now: () => now,
    pending: () => tasks.filter((t) => !t.cancelled).length,
    schedule: (fn: () => void, delayMs: number): Task => {
      const task: Task = { id: nextId++, at: now + Math.max(0, delayMs), fn, cancelled: false };
      tasks.push(task);
      return task;
    },
    cancel: (handle: unknown): void => {
      const task = handle as Task;
      if (task) task.cancelled = true;
    },
    advance: (ms: number): void => {
      const until = now + ms;
      for (;;) {
        const due = tasks
          .filter((t) => !t.cancelled && t.at <= until)
          .sort((a, b) => a.at - b.at || a.id - b.id)[0];
        if (!due) break;
        now = due.at;
        tasks.splice(tasks.indexOf(due), 1);
        due.fn();
      }
      now = until;
    },
  };
}

type Shown = { payload: MailAlertPayload; batch: MailAlertBatch };
type Failed = { payload: MailAlertPayload; batch: MailAlertBatch; error: unknown };

function makeQueue(init: {
  enabled?: () => boolean;
  fail?: () => boolean;
  shown: Shown[];
  failed: Failed[];
  throwSync?: () => boolean;
}) {
  const clock = makeClock();
  const q = new MailAlertQueue({
    now: clock.now,
    schedule: (fn, delayMs) => clock.schedule(fn, delayMs),
    cancel: (h) => clock.cancel(h),
    isEnabled: init.enabled,
    buildPayload: (batch) =>
      buildMailAlertPayload(batch.display, {
        extraCount: batch.extraCount,
        totalUnread: 42,
        lang: "zh",
        theme: "light",
      }),
    show: (payload, batch) => {
      if (init.throwSync?.()) throw new Error("sync show failed");
      if (init.fail?.()) return Promise.reject(new Error("mail alert window show failed"));
      init.shown.push({ payload, batch });
    },
    onShowFailed: (payload, batch, error) => {
      init.failed.push({ payload, batch, error });
    },
  });
  return { q, clock };
}

function msg(id: number, over: Partial<MailAlertMessage> = {}): MailAlertMessage {
  return {
    messageId: id,
    accountId: 1,
    folderId: 10,
    threadId: null,
    accountEmail: "a@example.com",
    sender: `from${id}`,
    subject: `subject${id}`,
    receivedAt: 1000 + id,
    ...over,
  };
}

// ── ① newMailIdsForAlert：仅 done + notifyOn ──────────────────────────────
{
  check("①a done + ids → 去重保序（剔除 0/负/非整数）", JSON.stringify(newMailIdsForAlert({ state: "done", newMailIds: [5, 5, 0, -2, 6, 5] }, true)) === "[5,6]");
  check("①b failed 不入队", newMailIdsForAlert({ state: "failed", newMailIds: [1, 2] }, true).length === 0);
  check("①c cancelled 不入队", newMailIdsForAlert({ state: "cancelled", newMailIds: [1] }, true).length === 0);
  check("①d notifyOn=false 不入队", newMailIdsForAlert({ state: "done", newMailIds: [1, 2] }, false).length === 0);
  check("①e running/all_done 不入队", newMailIdsForAlert({ state: "all_done", newMailIds: [1] }, true).length === 0 && newMailIdsForAlert({ state: "running", newMailIds: [1] }, true).length === 0);
  check("①f done 无 newMailIds → 空", newMailIdsForAlert({ state: "done" }, true).length === 0);
}

// ── ② payload 形状逐字段对齐 §2.1 ─────────────────────────────────────────
{
  const payload = buildMailAlertPayload(
    {
      messageId: 101,
      accountId: 7,
      folderId: 55,
      threadId: null,
      accountEmail: "user@example.com",
      sender: "Sender <s@example.com>",
      subject: "主题",
      receivedAt: 123,
    },
    { extraCount: 2, totalUnread: 9, lang: "zh-TW", theme: "dark" },
  );
  const expectedKeys = [
    "accountEmail",
    "accountId",
    "extraCount",
    "folderId",
    "lang",
    "messageId",
    "sender",
    "subject",
    "theme",
    "threadId",
    "totalUnread",
  ];
  check("②a payload 字段集合与契约完全一致（11 字段）", JSON.stringify(Object.keys(payload).sort()) === JSON.stringify(expectedKeys), JSON.stringify(Object.keys(payload).sort()));
  const ok =
    payload.accountId === 7 &&
    payload.folderId === 55 &&
    payload.threadId === null &&
    payload.messageId === 101 &&
    payload.accountEmail === "user@example.com" &&
    payload.sender === "Sender <s@example.com>" &&
    payload.subject === "主题" &&
    payload.extraCount === 2 &&
    payload.totalUnread === 9 &&
    payload.lang === "zh-TW" &&
    payload.theme === "dark";
  check("②b payload 值逐字段正确（含 null option 保留）", ok, JSON.stringify(payload));
  const edge = buildMailAlertPayload(msg(5, { sender: "", subject: "", folderId: null, accountEmail: "x@example.com" }), {
    extraCount: -3,
    totalUnread: 4.9,
    lang: "en",
    theme: "light",
  });
  check("②c 空发件人回退账号邮箱 / 主题保留空串", edge.sender === "x@example.com" && edge.subject === "");
  check("②d extraCount/totalUnread 非负整数（u32 口径）", edge.extraCount === 0 && edge.totalUnread === 4);
  const mb = makeMailAlertBatch([
    msg(1, { receivedAt: 100 }),
    msg(2, { receivedAt: 300 }),
    msg(3, { receivedAt: 200 }),
    msg(2, { receivedAt: 300, subject: "updated" }),
  ]);
  check("②e 批次 = 最新一封 + others 计数；同 messageId 去重", !!mb && mb.display.messageId === 2 && mb.extraCount === 2 && mb.items.length === 3 && mb.display.subject === "updated", JSON.stringify(mb?.items.map((x) => x.messageId)));
  check("②f 空批次 → null", makeMailAlertBatch([]) === null);
}

// ── 时间常量与设计一致 ─────────────────────────────────────────────────────
{
  check("③a 800ms 合并 / 最多 3 批", MAIL_ALERT_MERGE_MS === 800 && MAIL_ALERT_MAX_BATCHES === 3);
  check("③b 420ms 浮起 / 6s 停留 / 220ms 退出", MAIL_ALERT_ENTER_MS === 420 && MAIL_ALERT_VISIBLE_MS === 6000 && MAIL_ALERT_EXIT_MS === 220);
  check("③c 展示保持 6220ms、主窗队列推进 6300ms", MAIL_ALERT_HOLD_MS === 6220 && MAIL_ALERT_QUEUE_ADVANCE_MS === 6300);
}

// ── ④ 合并窗：800ms 内同/跨账号合并为一批 ──────────────────────────────────
{
  const shown: Shown[] = [];
  const failed: Failed[] = [];
  const { q, clock } = makeQueue({ shown, failed });
  q.enqueue([msg(1, { receivedAt: 100, accountId: 1, accountEmail: "a@example.com" })]);
  clock.advance(400);
  q.enqueue([msg(2, { receivedAt: 200, accountId: 2, accountEmail: "b@example.com" })]);
  clock.advance(399);
  check("④a 合并窗未到（799ms）不展示", shown.length === 0 && q.pendingCount() === 2);
  clock.advance(1);
  check("④b 800ms 到点仅展示一批", shown.length === 1 && q.pendingCount() === 0);
  check(
    "④c 跨账号同批：最新一封作主题，其余计入 extraCount",
    shown[0]?.payload.accountId === 2 &&
      shown[0]?.payload.accountEmail === "b@example.com" &&
      shown[0]?.payload.messageId === 2 &&
      shown[0]?.payload.extraCount === 1 &&
      shown[0]?.payload.totalUnread === 42,
    JSON.stringify(shown[0]?.payload),
  );
  check("④d 同一时刻只展示一条（active 单条）", q.active()?.messageId === 2 && q.activeBatch()?.display.messageId === 2);
}

// ── ⑤ 同 messageId 跨合并窗去重 ────────────────────────────────────────────
{
  const shown: Shown[] = [];
  const failed: Failed[] = [];
  const { q, clock } = makeQueue({ shown, failed });
  q.enqueue([msg(1)]);
  clock.advance(800);
  check("⑤a 首封展示", shown.length === 1 && shown[0].batch.items.length === 1);
  q.enqueue([msg(1), msg(2, { receivedAt: 200 })]);
  clock.advance(800);
  check("⑤b 重复 messageId 被丢弃（只入新 id）", q.seenCount() === 2 && q.queuedCount() === 1 && shown.length === 1);
  q.completeActive();
  check("⑤c 下一条仅展示新邮件", shown.length === 2 && shown[1].payload.messageId === 2 && shown[1].payload.extraCount === 0);
}

// ── ⑥ 最多保留 3 批、溢出合并进最后一排 ───────────────────────────────────
{
  const shown: Shown[] = [];
  const failed: Failed[] = [];
  const { q, clock } = makeQueue({ shown, failed });
  q.enqueue([msg(1)]);
  clock.advance(800);
  check("⑥a 第 1 批 active", shown.length === 1 && q.queuedCount() === 0);
  for (let id = 2; id <= 6; id++) {
    q.enqueue([msg(id)]);
    clock.advance(800);
    const expectedQueue = Math.min(id - 1, 3);
    check(`⑥ 第 ${id} 批后排队 = ${expectedQueue}（≤3）`, q.queuedCount() === expectedQueue, `queued=${q.queuedCount()}`);
  }
  check("⑥b 排队期间不展示新批（active 仍为第 1 批）", shown.length === 1 && q.active()?.messageId === 1);
  q.completeActive();
  check("⑥c 推进第 2 批", shown.length === 2 && shown[1].payload.messageId === 2 && shown[1].payload.extraCount === 0);
  q.completeActive();
  check("⑥d 推进第 3 批", shown.length === 3 && shown[2].payload.messageId === 3 && shown[2].payload.extraCount === 0);
  q.completeActive();
  check(
    "⑥e 溢出批合并进最后一排（4/5/6 → 最新 6 + 另有 2）",
    shown.length === 4 && shown[3].payload.messageId === 6 && shown[3].payload.extraCount === 2 && shown[3].batch.items.length === 3,
    JSON.stringify(shown[3]?.payload),
  );
  check("⑥f 全部展示后无排队（最后一排成为 active）", q.queuedCount() === 0 && q.active()?.messageId === 6);
  q.completeActive();
  check("⑥g 最后一批展示结束 → 队列空闲", q.isIdle() && q.active() === null);
}

// ── ⑦ notifyOn=false 不入队（起始关闭 / 合并窗中途关闭）─────────────────────
{
  const shown: Shown[] = [];
  const failed: Failed[] = [];
  let enabled = false;
  const { q, clock } = makeQueue({ shown, failed, enabled: () => enabled });
  q.enqueue([msg(1)]);
  clock.advance(1000);
  check("⑦a 开关关：不入队、不展示、不占去重表", shown.length === 0 && q.pendingCount() === 0 && q.seenCount() === 0 && clock.pending() === 0);
  enabled = true;
  q.enqueue([msg(1)]);
  clock.advance(800);
  check("⑦b 开关开启后正常展示", shown.length === 1 && shown[0].payload.messageId === 1);
  q.clear();

  const shown2: Shown[] = [];
  const failed2: Failed[] = [];
  let enabled2 = true;
  const q2 = makeQueue({ shown: shown2, failed: failed2, enabled: () => enabled2 });
  q2.q.enqueue([msg(9)]);
  enabled2 = false; // 合并窗中途关闭
  q2.clock.advance(800);
  check("⑦c 合并窗中途关闭：到期丢弃待合并批", shown2.length === 0 && q2.q.pendingCount() === 0 && q2.q.queuedCount() === 0);
}

// ── 异步：显示失败只回退一次（同一条不双弹）─────────────────────────────────
async function testFailures(): Promise<void> {
  const shown: Shown[] = [];
  const failed: Failed[] = [];
  const { q, clock } = makeQueue({ shown, failed, fail: () => true });
  q.enqueue([msg(1), msg(2)]);
  clock.advance(800);
  await Promise.resolve();
  await Promise.resolve();
  await Promise.resolve();
  check(
    "⑧a show 失败 → onShowFailed 一次、payload 为同一批",
    failed.length === 1 && failed[0].payload.messageId === 2 && failed[0].payload.extraCount === 1 && shown.length === 0,
  );
  q.completeActive();
  await Promise.resolve();
  check("⑧b 回退后不再重复触发", failed.length === 1 && shown.length === 0);

  const shown2: Shown[] = [];
  const failed2: Failed[] = [];
  const q2 = makeQueue({ shown: shown2, failed: failed2, throwSync: () => true });
  q2.q.enqueue([msg(3)]);
  q2.clock.advance(800);
  check("⑧c show 同步抛错同样只回退一次", failed2.length === 1 && failed2[0].payload.messageId === 3 && shown2.length === 0);
  q2.q.completeActive();
  check("⑧d 同步失败后队列可继续推进", q2.q.isIdle() && failed2.length === 1);
}

// ── ⑩ r6i-7 FAIL①：合并窗锚定到达时刻（防 getMessage IPC 拖延错位合并）────
{
  const shown: Shown[] = [];
  const failed: Failed[] = [];
  const { q, clock } = makeQueue({ shown, failed });
  // 批 1：done@1000 立即入队（anchor=1000）→ 1800 flush 展示
  clock.advance(1000);
  q.enqueue([msg(1)], { arrivedAt: clock.now() });
  clock.advance(800); // now=1800
  check("⑩a 到达即入队 → 800ms 后正常展示", shown.length === 1 && shown[0].payload.messageId === 1);
  // 批 2：done@2000 到达，但 getMessage 拖到 3000 才入队（anchor 仍=2000）
  clock.advance(200); // now=2000（done2 到达）
  clock.advance(1000); // now=3000（getMessage 拖延后入队）
  q.enqueue([msg(2)], { arrivedAt: 2000 });
  clock.advance(0); // delay=0 的 flush 到点执行
  check("⑩b 入队拖延 1s：合并窗按到达时刻已到期 → 立即 flush 排队", q.pendingCount() === 0 && q.queuedCount() === 1);
  // 批 3：done@4500 到达，入队@4500（anchor=4500）→ 独立批，不并入批 2
  clock.advance(1500); // now=4500
  q.enqueue([msg(3)], { arrivedAt: 4500 });
  clock.advance(300); // now=4800 → anchor+800=5300 未到
  check("⑩c 批 3 未到窗仍待合并", q.pendingCount() === 1 && q.queuedCount() === 1);
  clock.advance(500); // now=5300 flush
  check("⑩d 批 2/3 各自成批（不合并）", q.queuedCount() === 2);
  q.completeActive();
  check("⑩e 推进后先展示批 2（subject2 独立）", shown.length === 2 && shown[1].payload.messageId === 2 && shown[1].payload.extraCount === 0);
  q.completeActive();
  check("⑩f 再推进展示批 3", shown.length === 3 && shown[2].payload.messageId === 3 && shown[2].payload.extraCount === 0);
}

// ── ⑪ r6i-7 FAIL①：推进计时锚定投递 resolve（防可见期无缝拼接）───────────
async function testAdvanceAnchor(): Promise<void> {
  {
    // 直接构造带延迟 show 的队列
    const failed: Failed[] = [];
    const clock = makeClock();
    let resolveShow: (() => void) | null = null;
    const q = new MailAlertQueue({
      now: clock.now,
      schedule: (fn, delayMs) => clock.schedule(fn, delayMs),
      cancel: (h) => clock.cancel(h),
      isEnabled: () => true,
      buildPayload: (batch) =>
        buildMailAlertPayload(batch.display, { extraCount: batch.extraCount, totalUnread: 1, lang: "zh", theme: "light" }),
      show: () =>
        new Promise<void>((r) => {
          resolveShow = r;
        }),
      onShowFailed: (payload, batch, error) => failed.push({ payload, batch, error }),
    });
    q.enqueue([msg(1)], { arrivedAt: clock.now() });
    clock.advance(800);
    check("⑪b show() 悬而未决：不排推进计时（无既有计时）、当前批保持 active", q.active()?.messageId === 1);
    // resolve 投递 → 推进计时才开始（displayMs=6300 后 completeActive）
    resolveShow!();
    await Promise.resolve();
    clock.advance(6300);
    check("⑪c resolve 后 displayMs 到点推进", q.active() === null);
    q.enqueue([msg(2)], { arrivedAt: clock.now() });
    clock.advance(800);
    check("⑪d 推进后下一批立即展示（队列未卡死）", q.active()?.messageId === 2);
    // reject 路径：回退一次 + 仍推进（队列不因失败停摆）
    let rejectShow: ((e: Error) => void) | null = null;
    const q3 = new MailAlertQueue({
      now: clock.now,
      schedule: (fn, delayMs) => clock.schedule(fn, delayMs),
      cancel: (h) => clock.cancel(h),
      isEnabled: () => true,
      buildPayload: (batch) =>
        buildMailAlertPayload(batch.display, { extraCount: batch.extraCount, totalUnread: 1, lang: "zh", theme: "light" }),
      show: () =>
        new Promise<void>((_r, rej) => {
          rejectShow = rej;
        }),
      onShowFailed: (payload, batch, error) => failed.push({ payload, batch, error }),
    });
    q3.enqueue([msg(9)], { arrivedAt: clock.now() });
    clock.advance(800);
    rejectShow!(new Error("mail alert window show failed"));
    await Promise.resolve();
    check("⑪e show reject → onShowFailed 一次且仍排推进", failed.some((f) => f.payload.messageId === 9));
    clock.advance(6300);
    check("⑪f 失败批 displayMs 后推进（不卡队列）", q3.active() === null && q3.isIdle());
  }
}

// ── 静态断言：api / store / App / 提醒窗 / CSS / i18n ──────────────────────
function testStatic(): void {
  const client = read("src/api/client.ts");
  const store = read("src/store.ts");
  const app = read("src/App.tsx");
  const html = read("mail-alert.html");
  const vite = read("vite.config.ts");
  const tsconfig = read("tsconfig.json");
  const tsx = read("src-src/mailAlertWindow.tsx");
  const css = read("src-src/mailAlert.css");
  const i18n = read("src/i18n.ts");

  check(
    "⑨a client 暴露 §2.1 五个固定命令 + 两个事件",
    /invoke\("set_tray_unread_state",\s*\{\s*unread,\s*tooltip\s*\}\)/.test(client) &&
      /invoke\("show_mail_alert_window",\s*\{\s*payload\s*\}\)/.test(client) &&
      /invoke\("mail_alert_ready"\)/.test(client) &&
      /invoke\("mail_alert_hide"\)/.test(client) &&
      /invoke\("mail_alert_activate",\s*\{\s*\n?\s*accountId:\s*target\.accountId/.test(client) &&
      /listen<MailAlertOpenPayload>\("mail-alert-open"/.test(client) &&
      /listen<MailAlertPayload>\("mail-alert-show"/.test(client),
  );
  check(
    "⑨b mail_alert_activate 参数 camelCase 四字段",
    /accountId:\s*target\.accountId/.test(client) &&
      /folderId:\s*target\.folderId \?\? null/.test(client) &&
      /threadId:\s*target\.threadId \?\? null/.test(client) &&
      /messageId:\s*target\.messageId \?\? null/.test(client),
  );
  check(
    "⑨c store：新邮件只入浮动提醒队列（仅 done/newMailIds + notifyOn 门）",
    /new MailAlertQueue\(/.test(store) &&
      /newMailIdsForAlert\(st,\s*get\(\)\.notifyOn\)/.test(store) &&
      /queueNewMailAlerts\(st\.accountId,\s*st\.email,\s*alertIds,\s*arrivedAt\)/.test(store) &&
      /api\.showMailAlertWindow\(payload\)/.test(store) &&
      /buildMailAlertPayload\(batch\.display/.test(store),
  );
  check("⑨d store：MailNotifier 不再以 showNewMailNotification 发新邮件系统通知（仅回退用）", !/show:\s*showNewMailNotification/.test(store) && /onShowFailed:\s*\(payload,\s*batch,\s*error\)/.test(store) && /showNewMailNotification\(\s*\n?\s*payload\.accountEmail/.test(store));
  check("⑨e store：收取失败错误通知保留", /notifySyncFailure\(msg\)/.test(store) && /sendNotification\(\{\s*title:\s*"Jmail 收取失败"/.test(store));
  check(
    "⑨r store：done 事件捕获 arrivedAt 并传入 queueNewMailAlerts/enqueue（r6i-7 合并窗锚定到达时刻）",
    /const arrivedAt = Date\.now\(\)/.test(store) &&
      /queueNewMailAlerts\(st\.accountId,\s*st\.email,\s*alertIds,\s*arrivedAt\)/.test(store) &&
      /enqueue\(messages,\s*\{\s*arrivedAt\s*\}\)/.test(store),
  );
  check(
    "⑨f store：notifyOn=false 清队列并隐藏提醒窗", /if \(!v\) \{\s*\n?\s*\/\/[^\n]*\n?\s*mailAlertQueue\.clear\(\);/.test(store) && /api\.mailAlertHide\(\)/.test(store));
  check("⑨g store：openMailFromAlert 切账号/文件夹并定位线程或平铺邮件、回退收件箱", /async openMailFromAlert\(target\)/.test(store) && /await get\(\)\.selectAccount\(aid\)/.test(store) && /await get\(\)\.selectFolder\(f\.id\)/.test(store) && /await get\(\)\.openThread\(row\)/.test(store) && /const inbox = findInboxFolder\(get\(\)\.folders\)/.test(store));
  check("⑨h App 监听 mail-alert-open 并在卸载清理", /onMailAlertOpen\(\(target\) =>/.test(app) && /openMailFromAlert\(target\)/.test(app) && /unOpen\?\.\(\)/.test(app));
  check(
    "⑨i 提醒窗独立入口：html→src-src→vite 多页→tsconfig",
    html.includes("/src-src/mailAlertWindow.tsx") &&
      html.includes('id="root"') &&
      vite.includes('mailAlert: resolve(__dirname, "mail-alert.html")') &&
      tsconfig.includes('"src-src"') &&
      tsx.includes("onMailAlertShow") &&
      tsx.includes("api.mailAlertReady()") &&
      tsx.includes("api.mailAlertHide()") &&
      tsx.includes("api.mailAlertActivate") &&
      tsx.includes("logoPlateLight") &&
      tsx.includes("logoPlateDark") &&
      tsx.includes("mailAlert.more") &&
      tsx.includes("mailAlert.accountUnread") &&
      tsx.includes("mailAlert.noSubject") &&
      tsx.includes("applyTokensToDom"),
  );
  check(
    "⑨j 提醒窗内容/行为静态：账号/发件人/主题/另有 N 封 + LOGO 双皮肤",
    tsx.includes("mail-alert-logo") &&
      tsx.includes("mail-alert-account") &&
      tsx.includes("mail-alert-sender") &&
      tsx.includes("mail-alert-subject") &&
      tsx.includes("mail-alert-more") &&
      tsx.includes("extraCount > 0") &&
      tsx.includes("MAIL_ALERT_VISIBLE_MS") &&
      tsx.includes("MAIL_ALERT_EXIT_MS"),
  );
  check(
    "⑨k CSS：420ms 浮起 + 220ms 退出 + 18px 位移动画 + 透明窗",
    css.includes("420ms") &&
      css.includes("220ms") &&
      css.includes("translateY(18px)") &&
      css.includes("opacity: 0") &&
      /@keyframes mail-alert-in/.test(css) &&
      /@keyframes mail-alert-out/.test(css) &&
      /@keyframes mail-alert-in[\s\S]*?420ms/.test(css) === false &&
      /animation:\s*mail-alert-in 420ms/.test(css) &&
      /animation:\s*mail-alert-out 220ms/.test(css) &&
      /background:\s*transparent/.test(css),
  );
  check(
    "⑨l CSS 只用 token 变量（无十六进制色值）",
    !/#[0-9a-fA-F]{3,8}/.test(css) &&
      css.includes("var(--c-surface)") &&
      css.includes("var(--c-border)") &&
      css.includes("var(--c-primary)") &&
      css.includes("var(--c-danger)") &&
      css.includes("var(--r-lg)") &&
      css.includes("var(--sp-md)") &&
      css.includes("var(--fs-base)"),
  );
  check(
    "⑨m i18n 三语新增键齐（各 3 处）",
    ["tray.unreadTooltip", "mailAlert.title", "mailAlert.more", "mailAlert.accountUnread", "mailAlert.noSubject", "mailAlert.fallbackAccount"].every(
      (k) => i18n.split(`"${k}"`).length - 1 === 3,
    ),
  );
  check(
    "⑨n i18n 三语实际可用（非 key 原样、占位符可替换）",
    translate("zh", "mailAlert.more", { n: 4 }).includes("4") &&
      translate("zh-TW", "mailAlert.more", { n: 4 }).includes("4") &&
      translate("en", "mailAlert.more", { n: 4 }).includes("4") &&
      translate("zh", "mailAlert.accountUnread", { n: 2 }) !== "mailAlert.accountUnread" &&
      translate("zh-TW", "mailAlert.accountUnread", { n: 2 }) !== "mailAlert.accountUnread" &&
      translate("en", "mailAlert.accountUnread", { n: 2 }) !== "mailAlert.accountUnread" &&
      translate("zh", "mailAlert.fallbackAccount", { id: 7 }).includes("7") &&
      translate("zh-TW", "mailAlert.fallbackAccount", { id: 7 }).includes("7") &&
      translate("en", "mailAlert.fallbackAccount", { id: 7 }).includes("7") &&
      translate("en", "mailAlert.fallbackAccount", { id: 7 }) !== "mailAlert.fallbackAccount",
  );
  const queueBody = /async function queueNewMailAlerts[\s\S]*?\n\}/.exec(store)?.[0] ?? "";
  check(
    "⑨o queueNewMailAlerts 账号兜底走 i18n mailAlert.fallbackAccount（不再硬编码 账号 ${accountId}）",
    queueBody.includes('translate(useStore.getState().lang, "mailAlert.fallbackAccount", { id: accountId })') &&
      !queueBody.includes("`账号 ${accountId}`"),
  );

  // r6d：提醒窗自动隐藏后仍 VISIBLE（空壳拦截托盘）——show_no_activate 绕开 tao 可见
  // 状态，alert.hide() 成 no-op；所有隐藏路径必须统一走 Win32 hide_no_activate。
  const rustCmd = read("../src-tauri/src/commands.rs");
  const rustMain = read("../src-tauri/src/main.rs");
  const rustFg = read("../src-tauri/src/foreground.rs");
  const betweenRust = (src: string, start: string, end: string): string => {
    const s = src.indexOf(start);
    if (s < 0) return "";
    const e = src.indexOf(end, s);
    return e > s ? src.slice(s, e) : "";
  };
  const hideFn = betweenRust(rustCmd, "pub fn mail_alert_hide", "/// 点击提醒：隐藏自身");
  const activateFn = betweenRust(rustCmd, "pub fn mail_alert_activate", "}\n\n#[cfg(test)]");
  const ensureFn = betweenRust(
    rustMain,
    "pub(crate) fn ensure_mail_alert_window",
    "/// 不激活显示提醒窗",
  );
  const hideImpl = betweenRust(
    rustFg,
    "#[cfg(windows)]\npub(crate) fn hide_no_activate",
    "#[cfg(not(windows))]",
  );
  check(
    "⑨p 提醒窗隐藏统一 Win32 hide_no_activate（SW_HIDE + SWP_HIDEWINDOW|SWP_NOACTIVATE，保留 WS_EX_NOACTIVATE），不再走 tauri hide() no-op",
    hideFn.includes("crate::foreground::hide_no_activate(&alert)") &&
      !hideFn.includes(".hide()") &&
      activateFn.includes("crate::foreground::hide_no_activate(&alert)") &&
      !activateFn.includes(".hide()") &&
      activateFn.includes("crate::show_main_window(&app);") &&
      ensureFn.includes("foreground::hide_no_activate(&win)") &&
      !ensureFn.includes("win.hide()") &&
      hideImpl.includes("ShowWindow(hwnd, SW_HIDE)") &&
      hideImpl.includes("SWP_HIDEWINDOW") &&
      hideImpl.includes("SWP_NOACTIVATE") &&
      hideImpl.includes("SWP_NOZORDER") &&
      hideImpl.includes("ensure_no_activate(w)") &&
      !hideImpl.includes("SW_SHOW") &&
      !hideImpl.includes("SetForegroundWindow"),
  );
  // ⑫ r6i-7 r5 设备面 FAIL RCA（QUEUE-DEVICE-RCA.md）：hide 完成回执事件驱动推进，
  // 取代与 hide 竞态的 6300ms 定时推进（定时器保留兜底）。
  check(
    "⑫ hide 回执事件驱动推进：壳 mail_alert_hide emit mail-alert-hidden → client onMailAlertHidden → store completeActive（定时器兜底保留）",
    hideFn.includes('emit_to("main", "mail-alert-hidden"') &&
      /listen<null>\("mail-alert-hidden",\s*\(\) => cb\(\)\)/.test(client) &&
      /onMailAlertHidden\(\(\) => \{\s*\n?\s*mailAlertQueue\.completeActive\(\);/.test(store) &&
      /MAIL_ALERT_QUEUE_ADVANCE_MS = MAIL_ALERT_HOLD_MS \+ 80/.test(read("src/mailAlert.ts")),
  );
}

testStatic();

void testAdvanceAnchor()
  .then(() => testFailures())
  .then(() => {
    console.log(results.join("\n"));
    console.log(`MAIL-ALERT-RESULT=${fail === 0 && pass > 0 ? "PASS" : "FAIL"} pass=${pass} fail=${fail}`);
    if (fail > 0 || pass === 0) throw new Error(`MAIL-ALERT-RESULT FAIL pass=${pass} fail=${fail}`);
  })
  .catch((e) => {
    console.log(results.join("\n"));
    console.log(`MAIL-ALERT-RESULT=FAIL pass=${pass} fail=${fail}`);
    throw e;
  });
