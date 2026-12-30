// 0.8.21 Windows 三项需求 —— UI 层验证（字重 / VIP 金徽章 / 多选+拖拽+批量移动 UI）
// 被测 = 真实源码文件（styles.css / TopBar.tsx / ThreadList.tsx / Sidebar.tsx / tokens.ts /
//        tokens.json / i18n.ts / threadSelection.ts）+ 真实 store.ts（经 ps1 替换 api/event import 为桩）。
// 运行方式由 scripts/verify-win-0821-features.ps1 编排（先 tsc 主工程 → 桩/verify 单独 tsc → esbuild → node）。
// 注意：测试桩 api 的形状取自 verify/stub.ts（类型对齐 src/api/types），effectiveAccountLimit 于运行期注入；
//       FolderDto / ThreadSummaryDto 夹具用真实类型逐字段构造（不写平铺假形状）。
// @ts-ignore 工作区无 @types/node；esbuild 打包时解析 node 内置模块
import { readFileSync } from "node:fs";
// @ts-ignore
import { join } from "node:path";
import type { FolderDto, ThreadSummaryDto } from "../src/api/types";
import { translate, type Lang } from "../src/i18n";
import { applyTokensToDom } from "../src/tokens";
import {
  DRAG_END_CLICK_GUARD_MS,
  DROP_FORBIDDEN_KEYS,
  THREAD_DRAG_MIME,
  buildDragPayload,
  canDropOnFolder,
  isRowUnread,
  parseDragPayload,
  pruneSelection,
  rangeSelection,
  resolveDragIds,
  toggleSelection,
  type DropDenyReason,
} from "../src/threadSelection";
import { useStore } from "../src/_store.verify_0821ui";
import { api } from "./ui_0821_stub";

declare const process: { argv: string[]; exit(code: number): never };

const ROOT = process.argv[2] ?? "";
if (!ROOT) {
  console.log("VERIFY-RESULT=FAIL pass=0 fail=1 reason=missing-root-arg");
  process.exit(1);
}
const SRC = join(ROOT, "windows", "src", "src");
const readSrc = (rel: string): string => readFileSync(join(SRC, rel), "utf8");

const results: string[] = [];
let pass = 0;
let fail = 0;
const check = (name: string, ok: boolean, extra = "") => {
  results.push(`${ok ? "PASS" : "FAIL"}  ${name}${extra ? "  " + extra : ""}`);
  ok ? pass++ : fail++;
};

// ── CSS 规则读取（找到 selector 首次出现后的 { … } 块）──────────────────────────
const declFor = (css: string, needle: string): string => {
  const i = css.indexOf(needle);
  if (i < 0) return "";
  const open = css.indexOf("{", i);
  const close = css.indexOf("}", open);
  return open >= 0 && close > open ? css.slice(open + 1, close) : "";
};
const norm = (s: string) => s.replace(/\s+/g, " ").trim();

const css = readSrc("styles.css");
const topbar = readSrc("components/TopBar.tsx");
const threadList = readSrc("components/ThreadList.tsx");
const sidebar = readSrc("components/Sidebar.tsx");
const tokensTs = readSrc("tokens.ts");
const tokensJsonRaw = readFileSync(join(ROOT, "design", "tokens.json"), "utf8");
const tokensJson = JSON.parse(tokensJsonRaw) as {
  meta: { version: string };
  vipBadge: { light: Record<string, string>; dark: Record<string, string> };
};

// ════════════════════════════════════════════════════════════════════════════
// ① 发件人列字重（相关改进）
// ════════════════════════════════════════════════════════════════════════════
{
  const defSel = ".thread-row.grid-row .cell-from .from";
  const unreadSel = ".thread-row.grid-row.unread .cell-from .from";
  const defDecl = norm(declFor(css, defSel));
  const unreadDecl = norm(declFor(css, unreadSel));
  check("①a grid 发件人默认 font-weight:400（原 600 已改）", /font-weight:\s*400\b/.test(defDecl) && !/font-weight:\s*600\b/.test(defDecl));
  check("①b 未读发件人高特异性规则 font-weight:700 存在", /font-weight:\s*700\b/.test(unreadDecl));
  check("①c 未读规则位于默认规则之后（同特异性来源序兜底）", css.indexOf(unreadSel) > css.indexOf(defSel) && css.indexOf(unreadSel) > 0);
  const unreadSelSpecificity = (unreadSel.match(/\.[A-Za-z0-9_-]+/g) ?? []).length;
  const defSelSpecificity = (defSel.match(/\.[A-Za-z0-9_-]+/g) ?? []).length;
  check("①d 未读规则特异性 0,5,0 > 默认 0,4,0", unreadSelSpecificity === 5 && defSelSpecificity === 4, `${unreadSelSpecificity} vs ${defSelSpecificity}`);
  check("①e 非 grid 兜底 .thread-row.unread .from 700 保留", /font-weight:\s*700\b/.test(norm(declFor(css, ".thread-row.unread .from"))));
  check("①f 未读主题 600 保留（.thread-row.unread .subj）", /font-weight:\s*600\b/.test(norm(declFor(css, ".thread-row.unread .subj"))));
  const gridSubj = norm(declFor(css, ".thread-row.grid-row .subj"));
  check("①g grid 主题列不设字重（已读 400 / 未读 600 继承链不变）", gridSubj.length > 0 && !/font-weight/.test(gridSubj));
  // 2026-12-27 测试同步：windows-list-feedback-20261226 已移除前置 checkbox 列与 multiMode check 轨道
  // （报告 §1/§3：colTemplate 仅 4 列、无 cell-check/row-check）。断言改为锁定当前 4 列契约 + 列宽下限，
  // 并显式证明旧 check 轨道不再回流（非降门槛）。
  check(
    "①h 列模板/列宽：4 列无前置选择框（colTemplate 无 check 前缀，minmax 下限保留）",
    threadList.includes("function colTemplate(w: ThreadColWidths): string") &&
      threadList.includes("return `minmax(140px, ${w.from}px) minmax(240px, 1fr) ${w.time}px ${w.size}px`;") &&
      !threadList.includes("const check = multiMode") &&
      !threadList.includes("cell-check") &&
      !threadList.includes("row-check"),
  );
  // 行未读类名条件（与渲染同口径纯函数）
  const th = (id: number, unreadCount: number): Pick<ThreadSummaryDto, "threadId" | "unreadCount"> => ({ threadId: id, unreadCount });
  check("①i 未读行（unreadCount>0 且未在 readSet）→ unread 类（700）", isRowUnread(th(1, 2), {}, false) === true);
  check("①j 已读行（unreadCount=0 / readSet 命中）→ 无 unread 类（400）", isRowUnread(th(1, 0), {}, false) === false && isRowUnread(th(1, 2), { 1: true }, false) === false);
  check("①k sent/trash forceRead → 无 unread 类（400）", isRowUnread(th(1, 5), {}, true) === false);
  check(
    "①l ThreadList 以 isRowUnread 计算 unread 并渲染 className 的 unread 分支",
    threadList.includes("unread={isRowUnread(th, s.readSet, forceRead)}") && threadList.includes("${unread ? \"unread\" : \"\"}"),
  );
  // 多选/当前行并存样式（相关改进）
  // 2026-12-27 测试同步：windows-list-feedback-20261226 把单选/多选统一为整行 12% primary 底色、去掉左侧 3px 条
  //（报告 §1：`.selected` 改整行底色 + box-shadow:none；multi-checked 同口径）。断言锁定该契约且仍校验
  // 0,4,0 特异性、源码序在 .selected 之后、无 inset 条回流（非降门槛）。
  const multiSel = ".threadlist .thread-row.grid-row.multi-checked";
  const selectedSel = ".threadlist .thread-row.grid-row.selected";
  const multiDecl = norm(declFor(css, multiSel));
  const selDecl = norm(declFor(css, selectedSel));
  const tint12 = /background:\s*color-mix\(in srgb,\s*var\(--c-primary\) 12%,\s*var\(--c-surface\)\)/;
  const spec4 = (sel: string) => (sel.match(/\.[A-Za-z0-9_-]+/g) ?? []).length === 4;
  check(
    "①m 单选/多选同口径整行底色 0,4,0（12% primary），.selected 之后、无 3px 内嵌条",
    tint12.test(multiDecl) &&
      tint12.test(selDecl) &&
      spec4(multiSel) &&
      spec4(selectedSel) &&
      css.indexOf(multiSel) > css.indexOf(selectedSel) &&
      /box-shadow:\s*none/.test(selDecl) &&
      !/inset 3px/.test(selDecl) &&
      !/inset 3px/.test(multiDecl),
  );
  check("①n 拖拽源行 .thread-row.dragging opacity:.55 存在", /opacity:\s*0?\.55\b/.test(norm(declFor(css, ".threadlist .thread-row.dragging"))));
}

// ════════════════════════════════════════════════════════════════════════════
// ② VIP 金色版本徽章（相关改进）
// ════════════════════════════════════════════════════════════════════════════
{
  const light = tokensJson.vipBadge?.light ?? {};
  const dark = tokensJson.vipBadge?.dark ?? {};
  check(
    "②a design/tokens.json 顶层 vipBadge light 三值精确",
    light.bg === "#F7E3A8" && light.fg === "#5C3D00" && light.border === "#B8871B",
    JSON.stringify(light),
  );
  check(
    "②b design/tokens.json 顶层 vipBadge dark 三值精确",
    dark.bg === "#3B2F12" && dark.fg === "#F2D27A" && dark.border === "#E7B54B",
    JSON.stringify(dark),
  );
  check("②c meta.version=0.3.0 且 vipBadge 不在 color.*（不触发移动端抄录门禁）", tokensJson.meta.version === "0.3.0" && !("vipBadge" in ((tokensJson as unknown as { color?: object }).color ?? {})));

  const srgb = (c: number) => {
    const v = c / 255;
    return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4);
  };
  const lum = (hex: string) => {
    const n = parseInt(hex.slice(1), 16);
    return 0.2126 * srgb((n >> 16) & 255) + 0.7152 * srgb((n >> 8) & 255) + 0.0722 * srgb(n & 255);
  };
  const contrast = (a: string, b: string) => {
    const l1 = lum(a);
    const l2 = lum(b);
    return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
  };
  const cLight = contrast(light.fg, light.bg);
  const cDark = contrast(dark.fg, dark.bg);
  check("②d WCAG 文本对比 light fg/bg ≥4.5（实算）", cLight >= 4.5, `ratio=${cLight.toFixed(2)}`);
  check("②e WCAG 文本对比 dark fg/bg ≥4.5（实算）", cDark >= 4.5, `ratio=${cDark.toFixed(2)}`);
  check("②f WCAG 非文本边框对比（light vs #ffffff / dark vs #1f2937）≥3", contrast(light.border, "#ffffff") >= 3 && contrast(dark.border, "#1f2937") >= 3, `${contrast(light.border, "#ffffff").toFixed(2)} / ${contrast(dark.border, "#1f2937").toFixed(2)}`);

  // tokens.ts 行为：mock document → applyTokensToDom 注入 --c-vip-badge-*（浅/深）
  const props: Record<string, string> = {};
  const fakeEl = {
    style: { setProperty: (k: string, v: string) => { props[k] = v; } },
    dataset: {} as Record<string, string>,
  };
  (globalThis as unknown as { document: unknown }).document = { documentElement: fakeEl };
  applyTokensToDom("light");
  const lightSnap = { bg: props["--c-vip-badge-bg"], fg: props["--c-vip-badge-fg"], border: props["--c-vip-badge-border"], theme: fakeEl.dataset.theme };
  const lightInjected =
    lightSnap.bg === "#F7E3A8" &&
    lightSnap.fg === "#5C3D00" &&
    lightSnap.border === "#B8871B" &&
    lightSnap.theme === "light";
  applyTokensToDom("dark");
  const darkInjected =
    props["--c-vip-badge-bg"] === "#3B2F12" &&
    props["--c-vip-badge-fg"] === "#F2D27A" &&
    props["--c-vip-badge-border"] === "#E7B54B" &&
    fakeEl.dataset.theme === "dark";
  check("②g applyTokensToDom('light') 注入 --c-vip-badge-bg/fg/border 为 light 值", lightInjected, JSON.stringify(lightSnap));
  check("②h applyTokensToDom('dark') 注入 --c-vip-badge-* 为 dark 值（复写浅值）", darkInjected && props["--c-vip-badge-bg"] === "#3B2F12");
  check("②i tokens.ts 源码含 --c-vip-badge- 注入且 Tokens 接口含 vipBadge", tokensTs.includes("--c-vip-badge-") && /vipBadge\?:/.test(tokensTs));

  const baseDecl = norm(declFor(css, ".brand .version-badge {"));
  const vipDecl = norm(declFor(css, ".brand .version-badge.vip"));
  const darkVipDecl = norm(declFor(css, "[data-theme=\"dark\"] .brand .version-badge.vip"));
  check("②j 基础 .brand .version-badge 加 border:1px solid transparent（防 VIP 切换位移）", /border:\s*1px solid transparent/.test(baseDecl));
  check(
    "②k .brand .version-badge.vip 三变量（bg/fg/border-color）均引用 --c-vip-badge-*",
    /background:\s*var\(--c-vip-badge-bg\)/.test(vipDecl) &&
      /color:\s*var\(--c-vip-badge-fg\)/.test(vipDecl) &&
      /border-color:\s*var\(--c-vip-badge-border\)/.test(vipDecl),
  );
  check(
    "②l [data-theme=dark] .brand .version-badge.vip 显式暗色规则三变量齐全（0,4,0 压过旧暗色 0,3,0）",
    /background:\s*var\(--c-vip-badge-bg\)/.test(darkVipDecl) &&
      /color:\s*var\(--c-vip-badge-fg\)/.test(darkVipDecl) &&
      /border-color:\s*var\(--c-vip-badge-border\)/.test(darkVipDecl) &&
      css.indexOf("[data-theme=\"dark\"] .brand .version-badge.vip") > css.indexOf("[data-theme=\"dark\"] .brand .version-badge {"),
  );
  check(
    "②m TopBar 版本徽章按 s.effectiveLimit < 0 条件加 vip 类（非 VIP 不加）",
    topbar.includes("version-badge${s.effectiveLimit < 0 ? \" vip\" : \"\"}"),
  );
  check(
    "②n 品牌区结构未动（bw-j + bw-mail + LogoMark 保留）",
    topbar.includes("className=\"bw-j\"") && topbar.includes("className=\"bw-mail\"") && topbar.includes("<LogoMark theme={s.theme} />"),
  );

  // 行为：真实 store.refreshVipState + stub api.effectiveAccountLimit（形状对齐真实 ()=>Promise<number>）
  type StubApi = Record<string, (...a: unknown[]) => Promise<unknown>>;
  let vipLimit: number | Error = -1;
  let vipCalls = 0;
  (api as unknown as StubApi).effectiveAccountLimit = async (): Promise<number> => {
    vipCalls++;
    if (vipLimit instanceof Error) throw vipLimit;
    return vipLimit;
  };
  vipLimit = -1;
  await useStore.getState().refreshVipState();
  const activeLimit = useStore.getState().effectiveLimit;
  vipLimit = 5;
  await useStore.getState().refreshVipState();
  const inactiveLimit = useStore.getState().effectiveLimit;
  const origErr = console.error;
  console.error = () => {};
  vipLimit = new Error("mock effectiveAccountLimit failure");
  await useStore.getState().refreshVipState();
  const fallbackLimit = useStore.getState().effectiveLimit;
  console.error = origErr;
  check("②o store.refreshVipState：-1 → effectiveLimit=-1（badge 加 vip 类）", activeLimit === -1 && activeLimit < 0, `limit=${activeLimit}`);
  check("②p store.refreshVipState：5 → effectiveLimit=5（badge 非 vip）", inactiveLimit === 5 && !(inactiveLimit < 0), `limit=${inactiveLimit}`);
  check("②q store.refreshVipState：读取失败保守回落 5（非 VIP）", fallbackLimit === 5 && vipCalls === 3, `limit=${fallbackLimit} calls=${vipCalls}`);
  // active/inactive × light/dark 映射模型（与 TopBar 条件 + tokens 值 + CSS 变量同源）
  const badgeModel = (limit: number, theme: "light" | "dark") => {
    const vip = limit < 0;
    return {
      className: `version-badge${vip ? " vip" : ""}`,
      tokens: vip ? tokensJson.vipBadge[theme] : null,
    };
  };
  const mAl = badgeModel(activeLimit, "light");
  const mAd = badgeModel(activeLimit, "dark");
  const mIl = badgeModel(inactiveLimit, "light");
  const mId = badgeModel(inactiveLimit, "dark");
  check(
    "②r active/inactive × light/dark 类名与 token 映射四态",
    mAl.className === "version-badge vip" && mAl.tokens?.bg === "#F7E3A8" &&
      mAd.className === "version-badge vip" && mAd.tokens?.bg === "#3B2F12" &&
      mIl.className === "version-badge" && mIl.tokens === null &&
      mId.className === "version-badge" && mId.tokens === null,
  );
}

// ════════════════════════════════════════════════════════════════════════════
// ③ threadSelection 纯函数
// ════════════════════════════════════════════════════════════════════════════
{
  const ord = [10, 20, 30, 40, 50];
  const eq = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

  // toggle（Ctrl）—— 2026-12-27 相关改进：先前选中/打开项为锚点（多选第一项），
  // Ctrl 继续追加/取消保持锚点（取消锚点迁移到剩余选集第一项），选集保持加入顺序。
  let r = toggleSelection([], 20, null, ord);
  check("③a toggle 加入：[] + 20 → [20], anchor=20", eq(r.selected, [20]) && r.anchor === 20);
  r = toggleSelection([20, 40], 40, 20, ord);
  check("③b toggle 移除： [20,40] - 40 → [20]，anchor 保持第一项 20", eq(r.selected, [20]) && r.anchor === 20);
  r = toggleSelection([40, 10], 30, 40, ord);
  check("③c toggle 追加保序：[40,10]+30 → [40,10,30]，anchor 保持 40", eq(r.selected, [40, 10, 30]) && r.anchor === 40);
  r = toggleSelection([10], 99, 10, ord);
  check("③d toggle 不可见 id：保留原 anchor 且不丢原选", eq(r.selected, [10, 99]) && r.anchor === 10);
  r = toggleSelection([], 40, null, ord, 20);
  check("③d2 单选待用锚点 20 → Ctrl 点 40：多选 [20,40]、anchor=20（先前那封第一项）", eq(r.selected, [20, 40]) && r.anchor === 20);
  r = toggleSelection([20, 40], 20, 20, ord);
  check("③d3 Ctrl 取消锚点 → 迁移到剩余第一项 40", eq(r.selected, [40]) && r.anchor === 40);
  r = toggleSelection([40], 40, 40, ord);
  check("③d4 Ctrl 取消最后一封 → 选集空、anchor=null", eq(r.selected, []) && r.anchor === null);

  // range（Shift）
  r = rangeSelection([20], 20, 40, ord);
  check("③e Shift 正向：anchor 20 → 40 = [20,30,40]，anchor 保持 20", eq(r.selected, [20,30,40]) && r.anchor === 20);
  r = rangeSelection([40], 40, 20, ord);
  check("③f Shift 反向：anchor 40 → 20 = [20,30,40]，anchor 保持 40", eq(r.selected, [20,30,40]) && r.anchor === 40);
  r = rangeSelection([10,20,30,40,50], 20, 50, ord);
  check("③g 连续 Shift 从同锚扩展（原 20..40，anchor 20 → 50 = 20..50）", eq(r.selected, [20,30,40,50]) && r.anchor === 20);
  r = rangeSelection([10,20,30], 20, 10, ord);
  check("③h 连续 Shift 向另一端收缩（anchor 20 → 10 = [10,20]）", eq(r.selected, [10,20]) && r.anchor === 20);
  // 搜索/过滤下 orderedIds（当前可见排序）
  const searched = [30, 10, 50];
  r = rangeSelection([30], 30, 50, searched);
  check("③i 搜索过滤下 orderedIds：anchor 30 → 50 只含可见 [30,10,50]", eq(r.selected, [30,10,50]) && r.anchor === 30);
  r = rangeSelection([10], 20, 10, searched);
  check("③j 锚点不在可见集（20 被过滤）→ 退化为 [10]，anchor=10", eq(r.selected, [10]) && r.anchor === 10);
  r = rangeSelection([], null, 50, ord);
  check("③k 无锚无选：Shift 点 50 → [50]，anchor=50", eq(r.selected, [50]) && r.anchor === 50);
  r = rangeSelection([20, 30], null, 50, ord);
  check("③l 无锚但有选：取选中末项 30 为有效锚 → [30,40,50]，anchor=30", eq(r.selected, [30,40,50]) && r.anchor === 30);
  r = rangeSelection([20], 20, 99, ord);
  check("③m 目标不在可见集 → 退化为 [99]，anchor=99", eq(r.selected, [99]) && r.anchor === 99);

  // prune
  check("③n prune：[10,20,30,99] ∩ visible [30,10,20] → [30,10,20]", eq(pruneSelection([10,20,30,99], [30,10,20]), [30,10,20]));
  check("③o prune 去重且剔除不可见：[10,10,77] visible [10,20] → [10]", eq(pruneSelection([10,10,77], [10,20]), [10]));

  // resolveDragIds
  check("③p 拖动未选中行 → 单条 [30]", eq(resolveDragIds([10,20], 30, ord), [30]));
  check("③q 拖动选中行 → 全部选中（无 orderedIds 原序）", eq(resolveDragIds([40,10,20], 10), [40,10,20]));
  check("③r 拖动选中行 → 全部选中且按可见顺序（orderedIds）", eq(resolveDragIds([40,10,20], 10, ord), [10,20,40]));
  check("③s 单条拖动（选中集为空）", eq(resolveDragIds([], 10, ord), [10]));

  // canDropOnFolder
  const okTarget = { id: 200, accountId: 1, remoteName: "INBOX.Archive", isSelectable: true };
  const okSource = { accountIds: [1], folderIds: [100] };
  const deny = (x: { allowed: boolean; denyReason?: DropDenyReason }) => x.allowed === false && !!x.denyReason;
  check("③t 允许：同账号可选文件夹（自定义/收件箱/归档/垃圾/已删除皆走此判定）", canDropOnFolder(okSource, okTarget).allowed === true && canDropOnFolder(okSource, okTarget).denyReason === undefined);
  check("③u container：isSelectable=false（\\Noselect/虚拟容器）→ deny container", deny(canDropOnFolder(okSource, { ...okTarget, isSelectable: false })) && canDropOnFolder(okSource, { ...okTarget, isSelectable: false }).denyReason === "container");
  check("③v cross-account：源账号 1 → 目标账号 2", canDropOnFolder(okSource, { ...okTarget, accountId: 2 }).denyReason === "cross-account");
  check("③w cross-account：混合账号选中集 [1,2] 拖到账号 1 也拒绝", canDropOnFolder({ accountIds: [1, 2], folderIds: [100] }, okTarget).denyReason === "cross-account");
  check("③x same-folder：源夹 200 = 目标 200 → deny same-folder", canDropOnFolder({ accountIds: [1], folderIds: [200] }, okTarget).denyReason === "same-folder");
  check("③y no-remote：目标 remoteName 空串/null → deny no-remote", canDropOnFolder(okSource, { ...okTarget, remoteName: "" }).denyReason === "no-remote" && canDropOnFolder(okSource, { ...okTarget, remoteName: null }).denyReason === "no-remote");
  check("③z no-remote：源夹 remoteMissing=true → deny no-remote", canDropOnFolder({ ...okSource, remoteMissing: true }, okTarget).denyReason === "no-remote");
  check("③aa not-found：目标/源缺失 → deny not-found", canDropOnFolder(okSource, null).denyReason === "not-found" && canDropOnFolder(null, okTarget).denyReason === "not-found" && canDropOnFolder({ accountIds: [], folderIds: [] }, okTarget).denyReason === "not-found");
  check("③ab 判定顺序：不可选容器优先于跨账号", canDropOnFolder(okSource, { ...okTarget, accountId: 2, isSelectable: false }).denyReason === "container");
  check("③ac DROP_FORBIDDEN_KEYS 覆盖全部 6 个 denyReason（含跨账号非 IMAP 目标）", (Object.keys(DROP_FORBIDDEN_KEYS) as DropDenyReason[]).length === 6 && ["container", "cross-account", "target-not-imap", "same-folder", "no-remote", "not-found"].every((k) => typeof DROP_FORBIDDEN_KEYS[k as DropDenyReason] === "string"));

  // 拖拽 payload
  check("③ad buildDragPayload：JSON {v:1,threadIds}（去重保序）", buildDragPayload([30, 10, 30, 20]) === "{\"v\":1,\"threadIds\":[30,10,20]}");
  check("③ae parseDragPayload：v1 JSON 往返", eq(parseDragPayload(buildDragPayload([30, 10, 20])), [30, 10, 20]));
  check("③af parseDragPayload：旧格式纯数字串 \"42\" 兼容 → [42]", eq(parseDragPayload("42"), [42]));
  check("③ag parseDragPayload：非法/空/未知版本/未知形状 → [] 不抛错", eq(parseDragPayload(""), []) && eq(parseDragPayload("abc"), []) && eq(parseDragPayload("{\"v\":2,\"threadIds\":[1]}"), []) && eq(parseDragPayload("[1,2]"), []) && eq(parseDragPayload("{broken"), []));
  check("③ah parseDragPayload：过滤非数字项（\"a\",1）→ [1]", eq(parseDragPayload("{\"v\":1,\"threadIds\":[\"a\",1,null,2]}"), [1, 2]));
  check("③ai 常量：MIME 与 150ms 护栏", THREAD_DRAG_MIME === "application/x-jmail-threads" && DRAG_END_CLICK_GUARD_MS === 150);

  // ThreadList 接线（静态）
  // 2026-12-27 测试同步：旧断言要求 checkbox 内的 draggable={false}；windows-list-feedback-20261226 移除 checkbox 列后
  // 全行恒 draggable={true}（无任何非 true 的 draggable 表达式）。改为校验“唯一 draggable 绑定为 true”，更严格。
  check(
    "③aj ThreadList 全行 draggable（恒 true，非 multiMode 条件化/无其它 draggable 分支）",
    threadList.includes("draggable={true}") &&
      !threadList.includes("draggable={multiMode}") &&
      !threadList.includes("draggable={false}") &&
      (threadList.match(/draggable=\{/g) ?? []).length === 1,
  );
  check("③ak ThreadList dragstart：resolveDragIds + JSON payload 写入 MIME + effectAllowed=move", threadList.includes("resolveDragIds(") && threadList.includes("setData(THREAD_DRAG_MIME, buildDragPayload(ids))") && threadList.includes("effectAllowed = \"move\""));
  check("③al ThreadList dragend 护栏：记录 lastDragEndAt，click/双击入口检查 <150ms 吞掉", threadList.includes("lastDragEndAt = Date.now()") && threadList.includes("Date.now() - lastDragEndAt >= DRAG_END_CLICK_GUARD_MS") && threadList.includes("suppressAfterDrag(e)"));
  check("③am ThreadList 行点击仍调既有 store.multiSelect(toggle/range)（接口名不变）", threadList.includes("s.multiSelect(th.threadId, \"toggle\")") && threadList.includes("s.multiSelect(th.threadId, \"range\")"));
  check("③an ThreadList 行 className 含 selected/multi-checked/unread/dragging", threadList.includes("${multiChecked ? \"multi-checked\" : \"\"}") && threadList.includes("${dragging ? \"dragging\" : \"\"}"));

  // Sidebar 接线（静态）
  check("③ao Sidebar 统一 useFolderDrop 挂 renderFolder 与 groupRoot（dropProps 至少 2 处）", (sidebar.match(/drop\.dropProps\(/g) ?? []).length >= 2 && sidebar.includes("drop.rowClass(") && sidebar.includes("drop.rowTitle("));
  check("③ap Sidebar dragover 用 canDropOnFolder 校验，允许才 preventDefault+drop-hover，禁止 dropEffect=none + forbidden", sidebar.includes("canDropOnFolder(sourceInfo(") && sidebar.includes("if (res.allowed)") && sidebar.includes("e.preventDefault()") && sidebar.includes("dropEffect = \"move\"") && sidebar.includes("dropEffect = \"none\"") && sidebar.includes("drop-forbidden") && sidebar.includes("drop-hover"));
  check("③aq Sidebar onDrop 解析 payload → 调 store.dropThreadsToFolder（同账号 move / 跨账号 IMAP 确认后 copy；不再 setDropAskTarget）", sidebar.includes("parseDragPayload(e.dataTransfer.getData(THREAD_DRAG_MIME))") && sidebar.includes("dropThreadsToFolder") && sidebar.includes("target-not-imap") && !sidebar.includes("setDropAskTarget"));
  check("③ar Sidebar 禁止说明：title 追加原因 + aria-dropeffect + .drop-hint role=status", sidebar.includes("drop.rowTitle(") && sidebar.includes("aria-dropeffect={drop.rowAria(") && sidebar.includes("className=\"drop-hint\" role=\"status\"") && sidebar.includes("DROP_FORBIDDEN_KEYS[forbidden.reason]"));
  // 2026-12-27 测试同步：windows-list-feedback-20261226 把 drop-hover 底色提高到 primary 20% surface（保留左侧 3px 条；
  // 报告 §1）。其余判据（左条 / forbidden 虚线+not-allowed / drop-hint）不变，另补 opacity .55 断言（加强）。
  check(
    "③as CSS 落点反馈：drop-hover（primary 20%+左条）/ drop-forbidden（danger 虚线+not-allowed+opacity .55）/ drop-hint",
    /color-mix\(in srgb, var\(--c-primary\) 20%, var\(--c-surface\)\)/.test(norm(declFor(css, ".folder-row.drop-hover"))) &&
      /box-shadow:\s*inset 3px 0 0 var\(--c-primary\)/.test(norm(declFor(css, ".folder-row.drop-hover"))) &&
      /border:\s*1px dashed var\(--c-danger\)/.test(norm(declFor(css, ".folder-row.drop-forbidden"))) &&
      /cursor:\s*not-allowed/.test(norm(declFor(css, ".folder-row.drop-forbidden"))) &&
      /opacity:\s*0?\.55\b/.test(norm(declFor(css, ".folder-row.drop-forbidden"))) &&
      declFor(css, ".drop-hint").length > 0,
  );
}

// ════════════════════════════════════════════════════════════════════════════
// ④ 三语 i18n key 齐全（zh / zh-TW / en）
// ════════════════════════════════════════════════════════════════════════════
{
  const keys = [
    "folder.movePartial",
    "folder.dropForbiddenContainer",
    "folder.dropForbiddenCrossAccount",
    "folder.dropForbiddenSameFolder",
    "folder.dropForbiddenNoRemote",
    "folder.dropForbiddenNotFound",
    "folder.dropMovedN",
    "folder.dropMovePartialN",
    "folder.dropHint",
    "toast.moveDone",
    "toast.movePartial",
    "toast.moveFailed",
  ];
  const langs: Lang[] = ["zh", "zh-TW", "en"];
  const missing: string[] = [];
  for (const lang of langs) {
    for (const key of keys) {
      const val = translate(lang, key);
      if (!val || val === key) missing.push(`${lang}:${key}`);
    }
  }
  check("④a 新增 12 个 key 三语全部存在且非空", missing.length === 0, missing.join(","));
  // 占位符三语一致（{n}/{ok}/{fail}/{name}）
  const ph = (s: string) => (s.match(/\{[A-Za-z]+\}/g) ?? []).sort().join(",");
  const phBad: string[] = [];
  for (const key of keys) {
    const base = ph(translate("zh", key));
    for (const lang of langs) {
      if (ph(translate(lang, key)) !== base) phBad.push(`${lang}:${key}`);
    }
  }
  check("④b 占位符三语一致（{n}/{ok}/{fail}/{name}）", phBad.length === 0, phBad.join(","));
  check(
    "④c 插值行为：folder.dropMovedN / dropMovePartialN 渲染数值与名称",
    translate("zh", "folder.dropMovedN", { n: 3, name: "归档" }) === "已移动 3 封邮件到「归档」" &&
      translate("en", "folder.dropMovePartialN", { ok: 2, fail: 1 }) === "2 moved, 1 failed",
  );
  const mapMissing: string[] = [];
  for (const reason of Object.keys(DROP_FORBIDDEN_KEYS) as DropDenyReason[]) {
    for (const lang of langs) {
      const val = translate(lang, DROP_FORBIDDEN_KEYS[reason]);
      if (val === DROP_FORBIDDEN_KEYS[reason]) mapMissing.push(`${lang}:${reason}`);
    }
  }
  check("④d DROP_FORBIDDEN_KEYS 映射的 5 个 key 三语齐全", mapMissing.length === 0, mapMissing.join(","));
}

// ════════════════════════════════════════════════════════════════════════════
// ⑤ 多选状态机 store 行为（真实 store.ts + 桩 api）
// ════════════════════════════════════════════════════════════════════════════
{
  const mkThread = (id: number): ThreadSummaryDto => ({
    threadId: id,
    accountId: 1,
    lastMessageId: 1000 + id,
    subject: `s${id}`,
    fromText: `f${id}`,
    snippet: "",
    lastAt: id,
    unreadCount: 0,
    messageCount: 1,
    isPinned: false,
    isMuted: false,
    flags: 0,
    hasAttachments: false,
    totalSize: 0,
  });
  const mkFolder = (id: number, accountId: number, remoteName: string, extra: Partial<FolderDto> = {}): FolderDto => ({
    id,
    accountId,
    remoteName,
    displayName: remoteName,
    specialUse: null,
    uidvalidity: 0,
    lastUid: 0,
    isSynced: true,
    parentId: null,
    isProtected: false,
    delimiter: "/",
    isSelectable: true,
    isNoInferiors: false,
    ...extra,
  });
  // 夹具用真实类型逐字段构造（桩形状对齐真实 types）
  const folders: FolderDto[] = [mkFolder(100, 1, "INBOX", { specialUse: "inbox" }), mkFolder(200, 1, "INBOX.Archive", { specialUse: "archive" })];
  useStore.setState({
    threads: [1, 2, 3, 4, 5].map(mkThread),
    folders,
    selectedThreadId: null,
    message: null,
    multiSelectedIds: [],
    shiftAnchor: null,
  });
  const st = () => useStore.getState();
  st().multiSelect(2, "toggle");
  const a1 = st().multiSelectedIds [0] === 2 && st().shiftAnchor === 2 && st().multiSelectedIds.length === 1;
  st().multiSelect(4, "toggle");
  const a2 = JSON.stringify(st().multiSelectedIds) === JSON.stringify([2, 4]) && st().shiftAnchor === 2;
  st().multiSelect(3, "range");
  const a3 = JSON.stringify(st().multiSelectedIds) === JSON.stringify([2, 3]) && st().shiftAnchor === 2;
  st().multiSelect(1, "range");
  const a4 = JSON.stringify(st().multiSelectedIds) === JSON.stringify([1, 2]) && st().shiftAnchor === 2;
  st().clearMultiSelect();
  const a5 = st().multiSelectedIds.length === 0 && st().shiftAnchor === null;
  check("⑤a store.multiSelect toggle 加入/移除 + anchor 保持第一项（取消迁移）", a1 && a2);
  check("⑤b store.multiSelect range 基于可见顺序覆盖区间 + 锚点保持/连续 Shift 扩展收缩", a3 && a4);
  check("⑤c store.clearMultiSelect 清空选集与锚点", a5);
  // 与 threadSelection 同口径核对（store 的 range 结果 = 纯函数结果）
  const pure = rangeSelection([2, 4], 4, 3, [1, 2, 3, 4, 5]);
  useStore.setState({ multiSelectedIds: [2, 4], shiftAnchor: 4 });
  st().multiSelect(3, "range");
  check("⑤d store.multiSelect(range) 与 rangeSelection 纯函数输出一致", JSON.stringify(st().multiSelectedIds) === JSON.stringify(pure.selected) && st().shiftAnchor === pure.anchor, JSON.stringify({ store: st().multiSelectedIds, pure: pure.selected }));
  st().clearMultiSelect();
}

console.log(results.join("\n"));
console.log(`VERIFY-RESULT=${fail === 0 ? "PASS" : "FAIL"} pass=${pass} fail=${fail}`);
process.exit(fail === 0 ? 0 : 1);
