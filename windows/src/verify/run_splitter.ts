// 行为验证：分隔栏拖动「只重分配相邻两栏，其它分隔栏不动」（2026-12-19 项目负责人 缺陷）。
// 被测 = 真实纯函数 src/layoutSplit.ts + 真实 store.ts（api/event 两个 import 换桩，见 verify-splitter-layout.ps1）。
import {
  splitPair,
  threadColumnLayout,
  threadBoundaryPositions,
  threadDividerAnchors,
  resizeThreadColumns,
  setThreadColumnTarget,
  THREAD_COL_MINS,
  type ThreadColWidths,
} from "../src/layoutSplit";
import { useStore } from "../src/_store.verify_split";
import { calls } from "./close_stub";

const results: string[] = [];
let pass = 0;
let fail = 0;
const check = (name: string, ok: boolean, extra = "") => {
  results.push(`${ok ? "PASS" : "FAIL"}  ${name}${extra ? "  " + extra : ""}`);
  ok ? pass++ : fail++;
};
const same = (a: number, b: number, eps = 0.001) => Math.abs(a - b) <= eps;
const pos = (w: ThreadColWidths, containerWidth = 900, multi = false) =>
  threadBoundaryPositions(containerWidth, multi, w);
const BASE: ThreadColWidths = { from: 170, time: 110, size: 84 };

// ── ① splitPair：相邻两栏像素守恒 + clamp ──────────────────────────────────
{
  const r = splitPair(232, 708, 100, { minA: 160, minB: 0, maxA: 480 });
  check("①a 侧栏拖动 +100：侧栏 232→332、列表 708→608、总和不变", r.a === 332 && r.b === 608 && r.a + r.b === 940);
  const c = splitPair(232, 708, -500, { minA: 160, minB: 0, maxA: 480 });
  check("①b 侧栏 min 160 clamp：a=160、增量被截断、总和不变", c.a === 160 && c.b === 780 && c.a + c.b === 940);
  const d = splitPair(232, 708, 500, { minA: 160, minB: 0, maxA: 480 });
  check("①c 侧栏 max 480 clamp：a=480、列表吸收剩余、总和不变", d.a === 480 && d.b === 460 && d.a + d.b === 940);
  const e = splitPair(232, 100, 50, { minA: 160, minB: 80, maxA: 480 });
  check("①d 邻栏 min 80 clamp：a=252、b=80（不把 b 压到负数）", e.a === 252 && e.b === 80 && e.appliedDelta === 20);
  const f = splitPair(600, 460, -300, { minA: 0, minB: 320, maxB: 900 });
  check("①e 阅读区拖动（向左 -300）：list 600→300、reader 460→760", f.a === 300 && f.b === 760);
  const g = splitPair(80, 80, 0, { minA: 160, minB: 120 });
  check("①f 总宽小于两栏 min：不产生负数/越界、总和守恒", g.a >= 0 && g.b >= 0 && g.a + g.b === 160);
  const h = splitPair(500, 300, 40, { minA: 0, minB: 240, maxB: 720 });
  check("①g 底部模式：拖动向下 +40 列表高 500→540、阅读高 300→260", h.a === 540 && h.b === 260 && h.a + h.b === 800);
}

// ── ② 三条列表分隔线：拖一条，其它两条 x 不动 ───────────────────────────────
{
  const p0 = pos(BASE);
  check("②0 基准几何（900px）：分隔线 x = 201 / 675 / 795", same(p0.from, 201) && same(p0.time, 675) && same(p0.size, 795), JSON.stringify(p0));

  const wFrom = resizeThreadColumns(900, false, BASE, "from", 30);
  const pFrom = pos(wFrom);
  check("②a 拖 from 边界 +30：from=200，time/size 列宽不变", wFrom.from === 200 && wFrom.time === 110 && wFrom.size === 84);
  check("②b 拖 from 边界：另两条分隔线 time=675、size=795 不动", same(pFrom.time, p0.time) && same(pFrom.size, p0.size), JSON.stringify(pFrom));

  const wTime = resizeThreadColumns(900, false, BASE, "time", 25);
  const pTime = pos(wTime);
  check("②c 拖 time 边界 +25：time=85（减 25），from/size 列宽不变", wTime.time === 85 && wTime.from === 170 && wTime.size === 84);
  check("②d 拖 time 边界：from 分隔线 201 与 size 分隔线 795 不动、被拖线 675→700", same(pTime.from, p0.from) && same(pTime.size, p0.size) && same(pTime.time, 700), JSON.stringify(pTime));

  const wSize = resizeThreadColumns(900, false, BASE, "size", -20);
  const pSize = pos(wSize);
  check("②e 拖 size 边界 -20：size 84→104、time 110→90（时间列吸收），from 170 不变", wSize.size === 104 && wSize.time === 90 && wSize.from === 170);
  check("②f 拖 size 边界：from 分隔线 201 与 time 分隔线 675 不动（修复前 time=645 会跟着走）", same(pSize.from, p0.from) && same(pSize.time, p0.time), JSON.stringify(pSize));
  check("②g 拖 size 边界：被拖 size 分隔线 795→775", same(pSize.size, 775));

  // 连续性：按像素 delta 逐帧从起点计算，不累计漂移
  const mid = resizeThreadColumns(900, false, BASE, "size", -10);
  const end = resizeThreadColumns(900, false, BASE, "size", -20);
  check("②h 帧间从起点重算：-10 帧与 -20 帧单调、最终与一次拖到位一致", mid.size === 94 && end.size === 104 && mid.time === 100 && end.time === 90);
}

// ── ③ 最小宽 clamp：只停在边界，不把增量转嫁给其它栏 ─────────────────────────
{
  const p0 = pos(BASE);
  const leftHuge = resizeThreadColumns(900, false, BASE, "size", -9999);
  const pL = pos(leftHuge);
  check(
    "③a 拖 size 向左超限：time 停在 min72，size=122，time 分隔线仍 675 不动",
    leftHuge.time === THREAD_COL_MINS.time && leftHuge.size === 122 && same(pL.time, p0.time),
    JSON.stringify(leftHuge),
  );
  const rightHuge = resizeThreadColumns(900, false, BASE, "size", 9999);
  check("③b 拖 size 向右超限：size 停在 min56，time=138，time 分隔线仍 675", rightHuge.size === THREAD_COL_MINS.size && rightHuge.time === 138 && same(pos(rightHuge).time, p0.time));
  const timeLeft = resizeThreadColumns(900, false, BASE, "time", -9999);
  check("③c 拖 time 向左超限：subject 停在 min240，from/size 列宽不变", threadColumnLayout(900, false, timeLeft).subject === THREAD_COL_MINS.subject && timeLeft.from === 170 && timeLeft.size === 84);
  const timeRight = resizeThreadColumns(900, false, BASE, "time", 9999);
  check("③d 拖 time 向右超限：time 停在 min72，size 分隔线 795 不动", timeRight.time === THREAD_COL_MINS.time && same(pos(timeRight).size, p0.size));
  const fromLeft = resizeThreadColumns(900, false, BASE, "from", -9999);
  check("③e 拖 from 向左超限：from 停在 min140，time/size 分隔线不动", fromLeft.from === THREAD_COL_MINS.from && same(pos(fromLeft).time, p0.time) && same(pos(fromLeft).size, p0.size));
  const fromRight = resizeThreadColumns(900, false, BASE, "from", 9999);
  check("③f 拖 from 向右超限：subject 停在 min240，time/size 分隔线不动", threadColumnLayout(900, false, fromRight).subject === THREAD_COL_MINS.subject && same(pos(fromRight).time, p0.time) && same(pos(fromRight).size, p0.size));
}

// ── ④ 多选态（兼容 multiMode 参数；已无 checkbox 列）、窄容器、双击适宽 ─────────
{
  const p0 = pos(BASE, 900, true);
  const w = resizeThreadColumns(900, true, BASE, "size", -20);
  const p = pos(w, 900, true);
  check("④a 多选态（multiMode=true 兼容参数，check 列=0）：size 边界拖动后 from/time 分隔线不动、size 分隔线移动", same(p.from, p0.from) && same(p.time, p0.time) && p.size < p0.size, JSON.stringify({ p0, p }));

  const narrow = 560;
  const pn = pos(BASE, narrow, false);
  const lockedFrom = resizeThreadColumns(narrow, false, BASE, "from", 30);
  const lockedTime = resizeThreadColumns(narrow, false, BASE, "time", 25);
  check(
    "④b 窄容器主题列已触底 240：from/time 边界拖动保持原样（不推走其它线）",
    lockedFrom.from === BASE.from && lockedTime.time === BASE.time && same(pos(lockedFrom, narrow).time, pn.time) && same(pos(lockedTime, narrow).size, pn.size),
  );
  const narrowSize = resizeThreadColumns(narrow, false, BASE, "size", -20);
  const pns = pos(narrowSize, narrow, false);
  check("④c 窄容器 size 边界仍可拖：time 分隔线不动、size 分隔线 -20", same(pns.time, pn.time) && same(pns.size, pn.size - 20), JSON.stringify({ pn, pns }));

  const fitSize = setThreadColumnTarget(900, false, BASE, "size", 130);
  check("④d 双击 size 适宽到 130：time 列反向吸收至 min72、size=122、时间分隔线不动", fitSize.time === 72 && fitSize.size === 122 && same(pos(fitSize).time, 675), JSON.stringify(fitSize));
  const fitFrom = setThreadColumnTarget(900, false, BASE, "from", 250);
  check("④e 双击 from 适宽到 250：from=250、time/size 列不变、time 分隔线不动", fitFrom.from === 250 && fitFrom.time === 110 && fitFrom.size === 84 && same(pos(fitFrom).time, 675));

  const anchors = threadDividerAnchors(false, BASE);
  check("④f 渲染锚点含 16px 行内边距：from left=201、time right=225、size right=105", anchors.fromLeft === 201 && anchors.timeRight === 225 && anchors.sizeRight === 105, JSON.stringify(anchors));
}

// ── ⑤ 主三栏/底部布局：外侧边界（阅读区/侧栏分隔线）不连锁 ─────────────────────
{
  let sidebar = 232, list = 708, reader = 460;
  const readerBoundaryBefore = sidebar + list;
  const s = splitPair(sidebar, list, 100, { minA: 160, minB: 0, maxA: 480 });
  sidebar = s.a; list = s.b;
  check("⑤a 拖侧栏分隔线 +100：侧栏 332、列表 608、阅读区 460 不变、阅读区分隔线位置不变", sidebar === 332 && list === 608 && reader === 460 && sidebar + list === readerBoundaryBefore);
  const r = splitPair(list, reader, -60, { minA: 0, minB: 320, maxB: 900 });
  list = r.a; reader = r.b;
  check("⑤b 拖阅读区分隔线 -60：列表 548、阅读区 520、侧栏 332 不变、侧栏分隔线不动", list === 548 && reader === 520 && sidebar === 332);
  const rb = splitPair(500, 300, -9999, { minA: 0, minB: 240, maxB: 720 });
  check("⑤c 底部模式拖上缘向上超限：阅读区停在 max720、列表高 80 吸收、总和 800", rb.a === 80 && rb.b === 720 && rb.a + rb.b === 800);
}

// ── ⑥ 持久化：ui-config 分字段保存，拖一栏不改其它字段 ─────────────────────────
{
  const lastPatch = (): Record<string, unknown> => {
    const c = calls[calls.length - 1];
    return JSON.parse(String(c?.args[0] ?? "{}")) as Record<string, unknown>;
  };
  useStore.setState({
    sidebarWidth: 232,
    readerWidth: 460,
    readerHeight: 300,
    threadColWidths: { ...BASE },
  });
  calls.length = 0;
  await useStore.getState().saveUiPatch({});
  let cfg = lastPatch();
  const tc0 = cfg.threadColWidths as ThreadColWidths;
  check(
    "⑥a 首次落盘：sidebarWidth/readerWidth/readerHeight/threadColWidths 分别独立写入",
    cfg.sidebarWidth === 232 && cfg.readerWidth === 460 && cfg.readerHeight === 300 &&
      tc0.from === 170 && tc0.time === 110 && tc0.size === 84,
    JSON.stringify({ sidebarWidth: cfg.sidebarWidth, readerWidth: cfg.readerWidth, readerHeight: cfg.readerHeight, threadColWidths: tc0 }),
  );

  const dragged = resizeThreadColumns(900, false, BASE, "size", -20);
  useStore.setState({ threadColWidths: { ...dragged } });
  calls.length = 0;
  await useStore.getState().saveUiPatch({});
  cfg = lastPatch();
  const tc1 = cfg.threadColWidths as ThreadColWidths;
  check(
    "⑥b 拖 size 边界后落盘：只有 threadColWidths.time/size 变化，from 与三栏宽高字段不动",
    cfg.sidebarWidth === 232 && cfg.readerWidth === 460 && cfg.readerHeight === 300 &&
      tc1.from === 170 && tc1.time === 90 && tc1.size === 104,
    JSON.stringify({ sidebarWidth: cfg.sidebarWidth, readerWidth: cfg.readerWidth, readerHeight: cfg.readerHeight, threadColWidths: tc1 }),
  );

  const side = splitPair(232, 708, 50, { minA: 160, minB: 0, maxA: 480 });
  useStore.setState({ sidebarWidth: side.a });
  calls.length = 0;
  await useStore.getState().saveUiPatch({});
  cfg = lastPatch();
  const tc2 = cfg.threadColWidths as ThreadColWidths;
  check(
    "⑥c 拖侧栏后落盘：只 sidebarWidth 变化，readerWidth/readerHeight/threadColWidths 全部保持",
    cfg.sidebarWidth === 282 && cfg.readerWidth === 460 && cfg.readerHeight === 300 &&
      tc2.from === 170 && tc2.time === 90 && tc2.size === 104,
  );
}

console.log(results.join("\n"));
console.log(`VERIFY-RESULT=${fail === 0 ? "PASS" : "FAIL"} pass=${pass} fail=${fail}`);
process.exit(fail === 0 ? 0 : 1);
