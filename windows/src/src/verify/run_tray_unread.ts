// 2026-12-26 托盘未读态（相关改进）纯逻辑断言——设计 §2.2 / §4。
// 运行：在 windows/src 下 esbuild bundle → node（不启动 Tauri/exe/网络）。
// 断言：多账号收件箱求和 / 清零 / 空账号与无收件箱不误报 / tooltip 三语 / i18n 键齐 / 源码接线。
// @ts-ignore 工作区无 @types/node；esbuild 打包时解析 node 内置模块
import { readdirSync, readFileSync } from "node:fs";
// @ts-ignore
import { join } from "node:path";
import {
  findInboxFolder,
  inboxUnreadForAccount,
  inboxUnreadTotal,
  parseFolderUnreadCounts,
  shouldShowTrayUnread,
  trayTooltip,
  type TrayFolderLike,
} from "../trayUnread";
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

const inbox = (id: number, remoteName = "INBOX"): TrayFolderLike => ({
  id,
  remoteName,
  specialUse: "inbox",
  isSelectable: true,
});
const other = (id: number, specialUse: string | null, remoteName: string): TrayFolderLike => ({
  id,
  remoteName,
  specialUse,
  isSelectable: true,
});

// ── 单账号收件箱判定与计数 ────────────────────────────────────────────────
{
  const folders: TrayFolderLike[] = [
    inbox(1),
    other(2, "sent", "Sent"),
    other(3, null, "Archive"),
  ];
  check(
    "①a specialUse=inbox 取该夹未读（其它夹不计）",
    inboxUnreadForAccount(folders, { 1: 7, 2: 99, 3: 5 }) === 7,
  );
  const fallback: TrayFolderLike[] = [other(4, null, "inbox"), other(5, "sent", "Sent")];
  check("①b specialUse 缺失 → remoteName 回退 INBOX（大小写不敏感）", inboxUnreadForAccount(fallback, { 4: 3 }) === 3);
  const noFallback: TrayFolderLike[] = [other(6, "sent", "INBOX")];
  check("①c specialUse 存在且非 inbox → 不回退 remoteName", inboxUnreadForAccount(noFallback, { 6: 8 }) === 0);
  check("①d 无收件箱 → 0（不误报其它文件夹）", inboxUnreadForAccount([other(7, "drafts", "Drafts")], { 7: 4 }) === 0);
  const unselectable: TrayFolderLike[] = [{ ...inbox(8), isSelectable: false }];
  check("①e \\Noselect 容器不计入收件箱", inboxUnreadForAccount(unselectable, { 8: 8 }) === 0 && findInboxFolder(unselectable) === null);
  check("①f 负数/非法未读 → 0", inboxUnreadForAccount([inbox(9)], { 9: -4 }) === 0);
  check("①g 收件箱无计数项 → 0", inboxUnreadForAccount([inbox(10)], {}) === 0);
  const dup: TrayFolderLike[] = [inbox(11), inbox(12)];
  check("①h 同 specialUse 重复收件箱：默认取首个（normalizeFolders 口径）", inboxUnreadForAccount(dup, { 11: 5, 12: 9 }) === 5);
  check("①i 当前选中夹优先：选中第二个重复收件箱 → 取其未读", inboxUnreadForAccount(dup, { 11: 5, 12: 9 }, 12) === 9);
  const dupFallback: TrayFolderLike[] = [other(13, null, "INBOX"), other(14, null, "inbox")];
  check("①j specialUse 缺失回退重复 INBOX：首个 / 选中优先", inboxUnreadForAccount(dupFallback, { 13: 2, 14: 7 }) === 2 && inboxUnreadForAccount(dupFallback, { 13: 2, 14: 7 }, 14) === 7);
  check("①k 显式 inbox 优先于 remoteName 回退", findInboxFolder([other(15, null, "INBOX"), inbox(16)])?.id === 16);
}

// ── 多账号合计 / 清零 / 空账号 ─────────────────────────────────────────────
{
  const accounts = [{ id: 1, email: "a@example.com" }, { id: 2 }, { id: 3 }];
  const foldersByAccount = {
    1: [inbox(11), other(12, "sent", "Sent")],
    2: [other(21, null, "INBOX"), other(22, "archive", "Archive")],
    3: [other(31, "drafts", "Drafts")],
  };
  const unreadByAccount = {
    1: { 11: 8, 12: 999 },
    2: { 21: 5, 22: 100 },
    3: { 31: 50 },
  };
  check("②a 多账号收件箱求和 = 8 + 5 + 0", inboxUnreadTotal(accounts, foldersByAccount, unreadByAccount) === 13);
  check("②b 缺失账号投影 → 该账号按 0", inboxUnreadTotal(accounts, foldersByAccount, { 1: { 11: 2 } }) === 2);
  check("②c 空账号列表 → 0", inboxUnreadTotal([], foldersByAccount, unreadByAccount) === 0);
  const zero = inboxUnreadTotal(accounts, foldersByAccount, { 1: { 11: 0 }, 2: { 21: 0 }, 3: {} });
  check("②d 读完全部未读（全 0）→ 合计 0 → 普通态", zero === 0 && shouldShowTrayUnread(zero) === false);
  check("②e >0 → 未读态", shouldShowTrayUnread(1) && shouldShowTrayUnread(13));
  check("②f 非法/负数不显示未读态", !shouldShowTrayUnread(0) && !shouldShowTrayUnread(-2) && !shouldShowTrayUnread(Number.NaN));
  check(
    "②g 合计传 selectedFolderId：选中重复收件箱取选中者",
    inboxUnreadTotal([{ id: 1 }], { 1: [inbox(41), inbox(42)] }, { 1: { 41: 5, 42: 9 } }, 42) === 9,
  );
  check(
    "②h 合计无选中时重复收件箱取首个",
    inboxUnreadTotal([{ id: 1 }], { 1: [inbox(41), inbox(42)] }, { 1: { 41: 5, 42: 9 } }) === 5,
  );
}

// ── folder_unread_counts JSON 解析 ─────────────────────────────────────────
{
  const parsed = parseFolderUnreadCounts('[{"folderId":1,"unread":5},{"folderId":2,"unread":3}]');
  check("③a 合法 JSON 解析", parsed[1] === 5 && parsed[2] === 3 && Object.keys(parsed).length === 2);
  const clamp = parseFolderUnreadCounts('[{"folderId":3,"unread":-9},{"folderId":4,"unread":2.9}]');
  check("③b 负数钳 0 / 小数取整", clamp[3] === 0 && clamp[4] === 2);
  check("③c 非法 JSON → 空投影", Object.keys(parseFolderUnreadCounts("{oops")).length === 0);
  check("③d 非数组 → 空投影", Object.keys(parseFolderUnreadCounts('{"folderId":1,"unread":2}')).length === 0);
  check("③e 空串 → 空投影", Object.keys(parseFolderUnreadCounts("")).length === 0);
}

// ── tooltip 三语 + 清零恢复普通态 ─────────────────────────────────────────
{
  check("④a 普通态沿用 Jmail v{version}", trayTooltip("zh", 0, "0.8.25") === "Jmail v0.8.25");
  check("④b 未读清零恢复普通态（不残留未读文案）", trayTooltip("en", 0, "0.8.25") === "Jmail v0.8.25");
  check("④c 版本缺失也不输出悬空 v", trayTooltip("zh", 0, "") === "Jmail");
  const zh = trayTooltip("zh", 3, "0.8.25");
  const tw = trayTooltip("zh-TW", 3, "0.8.25");
  const en = trayTooltip("en", 3, "0.8.25");
  check("④d zh 未读 tooltip 含 n=3 与 i18n 一致", zh === translate("zh", "tray.unreadTooltip", { n: 3 }) && zh.includes("3"));
  check("④e zh-TW 未读 tooltip 为繁体", tw !== zh && tw.includes("未讀") && tw.includes("3"));
  check("④f en 未读 tooltip 为英文", en.includes("unread") && en.includes("3") && en !== zh);
  check("④g 负数按 0 处理", trayTooltip("zh", -5, "1.0") === "Jmail v1.0");
}

// ── i18n 三语键齐（每次出现 = 一个字典条目；恰 3 处）─────────────────────
{
  const i18n = read("src/i18n.ts");
  for (const key of [
    "tray.unreadTooltip",
    "mailAlert.title",
    "mailAlert.more",
    "mailAlert.accountUnread",
    "mailAlert.noSubject",
    "mailAlert.fallbackAccount",
  ]) {
    const count = i18n.split(`"${key}"`).length - 1;
    check(`⑤ i18n ${key} 三语齐（3 处）`, count === 3, `occurrences=${count}`);
  }
  const twMore = translate("zh-TW", "mailAlert.more", { n: 2 });
  const zhMore = translate("zh", "mailAlert.more", { n: 2 });
  const enMore = translate("en", "mailAlert.more", { n: 2 });
  check("⑤b mailAlert.more 三语非占位原样", zhMore.includes("2") && zhMore !== twMore && enMore.includes("2") && enMore !== zhMore);
}

// ── 源码接线：api/client 固定命令 + store 回读刷新 ─────────────────────────
{
  const client = read("src/api/client.ts");
  const store = read("src/store.ts");
  check(
    "⑥a client 暴露 setTrayUnreadState → set_tray_unread_state({unread,tooltip})",
    /setTrayUnreadState:\s*\(unread:\s*boolean,\s*tooltip:\s*string\):\s*Promise<void>\s*=>\s*invoke\("set_tray_unread_state",\s*\{\s*unread,\s*tooltip\s*\}\)/.test(
      client,
    ),
  );
  check("⑥b store 调用 setTrayUnreadState（只切图标/tooltip）", /api\.setTrayUnreadState\(shouldShowTrayUnread\(total\),\s*tooltip\)/.test(store));
  check(
    "⑥c store 回读 listFolders + folderUnreadCounts 计算 inboxUnreadTotal（传选中夹，重复收件箱与 normalizeFolders 对齐）",
    /api\.listFolders\(acc\.id\)/.test(store) &&
      /api\.folderUnreadCounts\(acc\.id\)/.test(store) &&
      /inboxUnreadTotal\(accounts,\s*foldersByAccount,\s*unreadByAccount,\s*cur\.selectedFolderId\)/.test(store),
  );
  check("⑥d store 初始化/同步/列表汇聚/已读落库后都有刷新触发", /void get\(\)\.refreshTrayUnread\(\)/.test(store) && (store.split("scheduleTrayUnreadRefresh();").length - 1) >= 3);
  check("⑥e 读取失败保守跳过写回（不误清零）", /任一账号回读失败跳过本次写回/.test(store));
  const earlyBody =
    /if \(get\(\)\.selectedAccountId == null \|\| get\(\)\.selectedFolderId == null\) \{([\s\S]*?)\n      return;/.exec(
      store,
    )?.[1] ?? "";
  check(
    "⑥f loadThreads 无账号/无文件夹早退分支也触发 scheduleTrayUnreadRefresh（复核修订 1）",
    earlyBody.includes("scheduleTrayUnreadRefresh();"),
  );
}

// ── 相关改进：双态图标闪烁接线静态断言 ───────────────────────────────
{
  const client = read("src/api/client.ts");
  const store = read("src/store.ts");
  check(
    "⑦a client 暴露 trayBlinkAck / trayNotifyNewMail → 固定壳命令",
    /trayBlinkAck:\s*\(\):\s*Promise<void>\s*=>\s*invoke\("tray_blink_ack"\)/.test(client) &&
      /trayNotifyNewMail:\s*\(\):\s*Promise<void>\s*=>\s*invoke\("tray_notify_new_mail"\)/.test(client),
  );
  check(
    "⑦b store：sync-all-state done 且 newMailIds 非空 → trayNotifyNewMail（不受 notifyOn 影响）",
    /if \(st\.state === "done" && \(st\.newMailIds\?\.length \?\? 0\) > 0\) \{\s*\n\s*\/\/[^\n]*\n\s*void api\.trayNotifyNewMail\(\)\.catch\(\(\) => \{\}\);/.test(
      store,
    ),
  );
  const otStart = store.indexOf("async openThread(t)");
  const otEnd = store.indexOf("async openMailFromAlert(target)");
  const openThreadBody = otStart >= 0 && otEnd > otStart ? store.slice(otStart, otEnd) : "";
  check(
    "⑦c store：openThread 成功 → trayBlinkAck（查看即停止闪烁）",
    /await api\.getMessage\(t\.lastMessageId\)[\s\S]*void api\.trayBlinkAck\(\)/.test(openThreadBody),
  );
  const mfStart = store.indexOf("async markFlag(messageId, bit, on)");
  const mfEnd = store.indexOf("async markSelectedFlag(bit, on)");
  const mfBody = mfStart >= 0 && mfEnd > mfStart ? store.slice(mfStart, mfEnd) : "";
  const msStart = store.indexOf("async markSelectedFlag(bit, on)");
  const msEnd = store.indexOf("async batchDeleteSelected()");
  const msBody = msStart >= 0 && msEnd > msStart ? store.slice(msStart, msEnd) : "";
  const mmStart = store.indexOf("async markMessage(messageId, addBits, toastKey)");
  const mmEnd = store.indexOf("async deleteMessageById(");
  const mmBody = mmStart >= 0 && mmEnd > mmStart ? store.slice(mmStart, mmEnd) : "";
  check(
    "⑦d store：单封/批量/详情标记已读路径 → trayBlinkAck（批量仅至少一封成功才 ack）",
    /if \(bit === 1 && on\) void api\.trayBlinkAck\(\)/.test(mfBody) &&
      /let succeeded = 0;/.test(msBody) &&
      /await api\.setMessageFlags\(th\.lastMessageId, next\);\s*\n\s*succeeded\+\+;/.test(msBody) &&
      /if \(bit === 1 && on && succeeded > 0\) void api\.trayBlinkAck\(\)/.test(msBody) &&
      /if \(\(addBits & 1\) !== 0\) void api\.trayBlinkAck\(\)/.test(mmBody),
  );
  const blinkRs = read("../src-tauri/src/tray_blink.rs");
  check(
    "⑦e store：未读清零由既有 setTrayUnreadState(false) 兜底；壳侧 unread=0 复位 paused",
    /setTrayUnreadState\(shouldShowTrayUnread\(total\),\s*tooltip\)/.test(store) &&
      /if !unread \{[\s\S]{0,160}self\.paused = false/.test(blinkRs),
  );
  const iconsDir = "../src-tauri/icons";
  const icons = readdirSync(join(process.cwd(), iconsDir)) as string[];
  const banned = "tray-" + "unread";
  check(
    "⑦f 旧 overlay 图标已从 icons/ 移除且 Rust 源码不再引用",
    icons.every((n) => !n.startsWith(banned)) &&
      !read("../src-tauri/src/commands.rs").includes(banned) &&
      !read("../src-tauri/src/main.rs").includes(banned),
  );
  const blinkSizes = [16, 24, 32, 48].map((size) => {
    const buf = readFileSync(join(process.cwd(), iconsDir, `tray-blink-${size}.png`));
    return buf.readUInt32BE(16) === size && buf.readUInt32BE(20) === size;
  });
  check(
    "⑦g tray-blink-{16,24,32,48}.png 存在且尺寸正确；普通图标仍 tray-32.png",
    blinkSizes.every(Boolean) && icons.includes("tray-32.png"),
  );
  const rustMain = read("../src-tauri/src/main.rs");
  const rustCmd = read("../src-tauri/src/commands.rs");
  const menuStart = rustMain.indexOf("fn handle_tray_menu_event");
  const menuEnd = rustMain.indexOf("fn tray_menu_texts");
  const menuBody = menuStart >= 0 && menuEnd > menuStart ? rustMain.slice(menuStart, menuEnd) : "";
  check(
    "⑦h Rust：tray_blink_ack / tray_notify_new_mail 已注册；左键先 ack 再 toggle；右键菜单不 ack",
    rustMain.includes("commands::tray_blink_ack") &&
      rustMain.includes("commands::tray_notify_new_mail") &&
      rustMain.includes("commands::tray_blink_ack_impl(app);") &&
      menuBody.length > 0 &&
      !menuBody.includes("tray_blink_ack"),
  );
  const between = (src: string, start: string, end: string): string => {
    const s = src.indexOf(start);
    if (s < 0) return "";
    const e = src.indexOf(end, s);
    return e > s ? src.slice(s, e) : "";
  };
  const rustLoop = between(rustCmd, "fn spawn_tray_blink_loop", "/// 只原地切托盘图标");
  const tickBody = between(rustCmd, "fn tick_tray_blink_on_main_thread", "/// 单一异步循环");
  const helperBody = between(rustCmd, "fn run_tray_blink_on_main_thread", "/// 主线程内执行一次 600ms 节拍");
  const setStateBody = between(rustCmd, "pub fn set_tray_unread_state", "/// 查看/打开/标已读");
  const ackBody = between(rustCmd, "pub(crate) fn tray_blink_ack_impl", "/// 前端 openThread");
  const notifyBody = between(rustCmd, "pub fn tray_notify_new_mail", "/// 退出/清理");
  check(
    "⑦i Rust：600ms 单一循环 + 主线程节拍闭包内操作锁 tick_and_write（取相位+set_icon 原子）+ 降级静态 tray-blink-32 + 退出 shutdown",
    blinkRs.includes("BLINK_INTERVAL_MS: u64 = 600") &&
      blinkRs.includes("pub fn tick_and_write") &&
      rustLoop.includes("app.run_on_main_thread(") &&
      tickBody.includes("tray_blink.lock()") &&
      tickBody.includes("b.tick_and_write(generation, |phase| set_tray_icon(app, phase))") &&
      tickBody.includes("degrade_after_icon_failure(app, &mut b, phase, e)") &&
      rustCmd.includes("fn execute_tray_blink_plan_locked(") &&
      rustCmd.includes("degrade_after_icon_failure(") &&
      !rustCmd.includes("set_tray_icon_or_degrade") &&
      !rustCmd.includes("execute_tray_blink_plan(") &&
      /BlinkPhase::Blink => tauri::include_image!\("icons\/tray-blink-32\.png"\)/.test(rustCmd) &&
      rustMain.includes("commands::shutdown_tray_blink(app);"),
  );
  check(
    "⑦l Rust：ack/清零/新邮件均 marshal 主线程，在同一操作锁内完成状态迁移 + set_icon；旧 tick 晚到/并发测试存在",
    ackBody.includes("run_tray_blink_on_main_thread(") &&
      ackBody.includes("tray_blink") &&
      ackBody.includes(".lock()") &&
      ackBody.includes("b.ack()") &&
      ackBody.includes("execute_tray_blink_plan_locked(app, &mut b, plan)") &&
      setStateBody.includes("run_tray_blink_on_main_thread(") &&
      setStateBody.includes(".lock()") &&
      setStateBody.includes("b.set_unread_state(unread)") &&
      setStateBody.includes("execute_tray_blink_plan_locked(app, &mut b, plan)") &&
      notifyBody.includes("run_tray_blink_on_main_thread(") &&
      notifyBody.includes(".lock()") &&
      notifyBody.includes("b.notify_new_mail()") &&
      notifyBody.includes("execute_tray_blink_plan_locked(app, &mut b, plan)") &&
      blinkRs.includes("fn late_tick_after_ack_does_not_overwrite_normal_icon") &&
      blinkRs.includes("fn late_tick_after_unread_zero_does_not_overwrite_normal_icon") &&
      blinkRs.includes("fn concurrent_ack_and_tick_serialized_final_icon_is_normal"),
  );
  check(
    "⑦m 死锁修复：worker 不持 tray_blink 锁/不直调 set_icon/不同步等主线程；tick 与投递助手在主线程取锁写图标",
    rustLoop.includes("app.run_on_main_thread(") &&
      !rustLoop.includes("tray_blink.lock()") &&
      !rustLoop.includes("tick_and_write") &&
      !rustLoop.includes("set_tray_icon(") &&
      !rustLoop.includes("rx.recv()") &&
      helperBody.includes("app.run_on_main_thread(") &&
      helperBody.includes("rx.recv()") &&
      !helperBody.includes(".lock()") &&
      tickBody.includes("tray_blink.lock()") &&
      tickBody.includes("set_tray_icon(app, phase)") &&
      setStateBody.includes("run_tray_blink_on_main_thread(") &&
      ackBody.includes("run_tray_blink_on_main_thread(") &&
      notifyBody.includes("run_tray_blink_on_main_thread("),
  );
  check(
    "⑦j 前端组件：侧栏/阅读窗标记已读也 ack",
    /api\.trayBlinkAck\(\)/.test(read("src/components/Sidebar.tsx")) &&
      /api\.trayBlinkAck\(\)/.test(read("src/components/ReaderWindow.tsx")),
  );
  const fg = read("../src-tauri/src/foreground.rs");
  const winStart = fg.indexOf("#[cfg(windows)]\npub(crate) fn show_no_activate");
  const winEnd = winStart >= 0 ? fg.indexOf("#[cfg(not(windows))]", winStart) : -1;
  const winBody = winStart >= 0 && winEnd > winStart ? fg.slice(winStart, winEnd) : "";
  const alertShowStart = rustMain.indexOf("pub(crate) fn show_mail_alert_no_activate");
  const alertShowBody = alertShowStart >= 0 ? rustMain.slice(alertShowStart, alertShowStart + 400) : "";
  check(
    "⑦k 焦点修复：提醒窗 Win32 no-activate 显示（SW_SHOWNOACTIVATE + SWP_NOACTIVATE，无激活 API），不走 tauri show",
    winBody.includes("SW_SHOWNOACTIVATE") &&
      winBody.includes("SWP_NOACTIVATE") &&
      winBody.includes("SWP_SHOWWINDOW") &&
      winBody.includes("HWND_TOPMOST") &&
      !winBody.includes("SetForegroundWindow") &&
      !winBody.includes("BringWindowToTop") &&
      !winBody.includes("SetActiveWindow") &&
      alertShowBody.includes("foreground::show_no_activate(alert)") &&
      !alertShowBody.includes(".show()"),
  );
  const hideWinStart = fg.indexOf("#[cfg(windows)]\npub(crate) fn hide_no_activate");
  const hideWinEnd = hideWinStart >= 0 ? fg.indexOf("#[cfg(not(windows))]", hideWinStart) : -1;
  const hideWinBody = hideWinStart >= 0 && hideWinEnd > hideWinStart ? fg.slice(hideWinStart, hideWinEnd) : "";
  const mailHideBody = between(rustCmd, "pub fn mail_alert_hide", "/// 点击提醒：隐藏自身");
  const mailActivateBody = between(rustCmd, "pub fn mail_alert_activate", "}\n\n#[cfg(test)]");
  check(
    "⑦n 提醒窗隐藏统一 Win32 hide_no_activate（SW_HIDE + SWP_HIDEWINDOW|SWP_NOACTIVATE）；mail_alert_hide/activate 不再走 tauri hide() no-op",
    hideWinBody.includes("ShowWindow(hwnd, SW_HIDE)") &&
      hideWinBody.includes("SWP_HIDEWINDOW") &&
      hideWinBody.includes("SWP_NOACTIVATE") &&
      hideWinBody.includes("SWP_NOZORDER") &&
      hideWinBody.includes("ensure_no_activate(w)") &&
      !hideWinBody.includes("SW_SHOW") &&
      !hideWinBody.includes("SetForegroundWindow") &&
      mailHideBody.includes("crate::foreground::hide_no_activate(&alert)") &&
      !mailHideBody.includes(".hide()") &&
      mailActivateBody.includes("crate::foreground::hide_no_activate(&alert)") &&
      !mailActivateBody.includes(".hide()") &&
      mailActivateBody.includes("crate::show_main_window(&app);"),
  );
}

console.log(results.join("\n"));
console.log(`TRAY-UNREAD-RESULT=${fail === 0 && pass > 0 ? "PASS" : "FAIL"} pass=${pass} fail=${fail}`);
if (fail > 0 || pass === 0) throw new Error(`TRAY-UNREAD-RESULT FAIL pass=${pass} fail=${fail}`);
