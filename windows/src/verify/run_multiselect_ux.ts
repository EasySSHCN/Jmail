// 2026-12-27 相关改进 Windows 邮件列表多选 UX 行为断言。
// 运行：scripts/verify-win-multiselect-ux.ps1（stage store.ts → ui_0821_stub → tsc → esbuild → node）。
// 不启动 exe/Tauri：驱动真实 store 状态机（plain/ctrl/shift 点击序列）与 App.tsx 使用的
// readerLayoutVisibility 纯函数；不是源码正则断言。
import { readerLayoutVisibility, planReaderExpand, resolveReaderView } from "../src/readerState";
import { api } from "./ui_0821_stub";
import { useStore } from "../src/_store.verify_multiselect";
import type { MessageView, ThreadSummaryDto } from "../src/api/types";

const results: string[] = [];
let pass = 0;
let fail = 0;
const check = (name: string, ok: boolean, extra = "") => {
  results.push(`${ok ? "PASS" : "FAIL"}  ${name}${extra ? "  " + extra : ""}`);
  if (ok) pass++;
  else fail++;
};
const eq = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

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

const T1 = mkThread(1);
const T2 = mkThread(2);
const T3 = mkThread(3);
const T4 = mkThread(4);
const T5 = mkThread(5);

const mkMsg = (id: number): MessageView =>
  ({ record: { id, folderId: 10, accountId: 1, flags: 0 }, plainHtml: "", safeHtml: null, links: [] }) as unknown as MessageView;

const realApi = api as unknown as {
  getMessage: (id: number) => Promise<MessageView>;
  setMessageFlags: (id: number, flags: number) => Promise<void>;
};

function installApi() {
  realApi.getMessage = async (id: number) => mkMsg(id);
  realApi.setMessageFlags = async () => undefined;
}

function resetWorld() {
  installApi();
  useStore.setState({
    selectedAccountId: 1,
    expandedAccountId: 1,
    selectedFolderId: 14,
    folders: [],
    threads: [T1, T2, T3, T4, T5],
    threadsTotal: 5,
    threadsLoading: false,
    threadsDone: true,
    selectedThreadId: null,
    message: null,
    messageLoading: false,
    rawView: false,
    multiSelectedIds: [],
    shiftAnchor: null,
    searchActive: false,
    searchQuery: "",
    threadGroupOn: false,
    markReadOnOpen: false,
    batchDeleteAsk: false,
    dropAskTarget: null,
    moveAsk: false,
    moveAskThreadId: null,
    junkAsk: false,
    junkAskKind: null,
    unjunkAsk: false,
    junkAskThreadId: null,
    newArrivedIds: [],
    folderUnread: {},
    readSet: {},
    err: null,
    readerLayout: "right",
    readerCollapsed: false,
    readerWidth: 460,
    readerHeight: 300,
  } as never);
}

const st = () => useStore.getState();

/** 镜像 ThreadList.rowClick 普通左键：清多选（若在多选）→ openThread（单选并更新锚点） */
async function plainClick(th: ThreadSummaryDto) {
  const s = useStore.getState();
  if (s.multiSelectedIds.length > 0) s.clearMultiSelect();
  await s.openThread(th);
}
/** 镜像 ThreadList.rowClick Ctrl+左键 */
function ctrlClick(th: ThreadSummaryDto) {
  st().multiSelect(th.threadId, "toggle");
}
/** 镜像 ThreadList.rowClick Shift+左键 */
function shiftClick(th: ThreadSummaryDto) {
  st().multiSelect(th.threadId, "range");
}
const multiReaderVisible = () =>
  readerLayoutVisibility({
    multiMode: st().multiSelectedIds.length > 0,
    readerLayout: st().readerLayout,
    readerCollapsed: st().readerCollapsed,
  });

/** 镜像 App.tsx expandReader（.reader-edge onClick）：多选态 = 清多选 + 展开 */
function mirrorExpandReader() {
  const s = useStore.getState();
  const plan = planReaderExpand({ multiMode: s.multiSelectedIds.length > 0 });
  if (plan.clearMultiSelect) s.clearMultiSelect();
  useStore.setState({ readerCollapsed: plan.readerCollapsed });
}

async function run() {
  // ① 普通左键单选建立“待用锚点”；单选阅读正常
  resetWorld();
  await plainClick(T1);
  check(
    "①a 无修饰左键选中 T1：单选 + 待用锚点=T1（multi 为空）",
    st().selectedThreadId === 1 &&
      st().shiftAnchor === 1 &&
      st().multiSelectedIds.length === 0 &&
      st().message?.record.id === 1001,
  );
  check(
    "①b 单选态阅读区可见（readerShown=true, edgeShown=false）",
    multiReaderVisible().readerShown && !multiReaderVisible().edgeShown,
  );

  // ② plain T1 → Shift T3/T5/T2：范围含两端、锚点保持、可扩展/收缩
  shiftClick(T3);
  check(
    "②a T1→Shift 点 T3：区间 [1,2,3] 含两端，锚点 T1，阅读区内容清空",
    eq(st().multiSelectedIds, [1, 2, 3]) &&
      st().shiftAnchor === 1 &&
      st().selectedThreadId === null &&
      st().message === null &&
      st().messageLoading === false,
  );
  shiftClick(T5);
  check(
    "②b 继续 Shift 点 T5：从锚点 T1 扩展 [1..5]，锚点保持",
    eq(st().multiSelectedIds, [1, 2, 3, 4, 5]) && st().shiftAnchor === 1,
  );
  shiftClick(T2);
  check(
    "②c 继续 Shift 点 T2：从锚点 T1 收缩 [1,2]，锚点保持",
    eq(st().multiSelectedIds, [1, 2]) && st().shiftAnchor === 1,
  );
  {
    const vis = multiReaderVisible();
    check(
      "②d 多选态：readerShown 仍 true、edgeShown false（阅读区布局不消失）",
      vis.readerShown === true && vis.edgeShown === false,
      JSON.stringify(vis),
    );
    check(
      "②e 多选态阅读区仅清内容（resolveReaderView=empty），分栏/宽度/折叠不变",
      resolveReaderView({
        selectedThreadId: st().selectedThreadId,
        message: st().message,
        messageLoading: st().messageLoading,
        threads: st().threads,
      }) === "empty" &&
        st().readerLayout === "right" &&
        st().readerWidth === 460 &&
        st().readerHeight === 300 &&
        st().readerCollapsed === false,
    );
  }

  // ③ plain T2 → Ctrl T4/T5/T4/T2/T5：先前那封为第一项/锚点；追加/取消；锚点迁移
  resetWorld();
  await plainClick(T2);
  ctrlClick(T4);
  check(
    "③a T2→Ctrl 点 T4：先前 T2 为第一项/锚点、T4 加入为第二项 [2,4]",
    eq(st().multiSelectedIds, [2, 4]) &&
      st().shiftAnchor === 2 &&
      st().selectedThreadId === null &&
      st().message === null,
  );
  ctrlClick(T5);
  check("③b 继续 Ctrl 点 T5：追加 [2,4,5]，锚点保持 T2", eq(st().multiSelectedIds, [2, 4, 5]) && st().shiftAnchor === 2);
  ctrlClick(T4);
  check("③c 继续 Ctrl 点 T4：取消 [2,5]，锚点保持 T2", eq(st().multiSelectedIds, [2, 5]) && st().shiftAnchor === 2);
  ctrlClick(T2);
  check("③d Ctrl 取消锚点 T2：锚点迁移到剩余第一项 T5", eq(st().multiSelectedIds, [5]) && st().shiftAnchor === 5);
  ctrlClick(T5);
  check(
    "③e Ctrl 取消最后一封：退出多选、锚点 null、阅读区仍空",
    st().multiSelectedIds.length === 0 &&
      st().shiftAnchor === null &&
      st().selectedThreadId === null &&
      st().message === null,
  );

  // ④ plain T1 → Ctrl T3 → Shift T4：Ctrl 入口锚点供后续 Shift 使用
  resetWorld();
  await plainClick(T1);
  ctrlClick(T3);
  check("④a T1→Ctrl T3：[1,3] 锚点 T1（T1 第一项 T3 第二项）", eq(st().multiSelectedIds, [1, 3]) && st().shiftAnchor === 1);
  shiftClick(T4);
  check("④b 随后 Shift 点 T4：以锚点 T1 展开 [1..4]", eq(st().multiSelectedIds, [1, 2, 3, 4]) && st().shiftAnchor === 1);

  // ⑤ 普通左键重置：清空多选、单选该封并更新锚点；后续 Ctrl/Shift 以新锚点为准
  resetWorld();
  await plainClick(T1);
  shiftClick(T4);
  await plainClick(T3);
  check(
    "⑤a 多选期间普通左键点 T3：清空多选、单选 T3、锚点更新为 T3",
    st().multiSelectedIds.length === 0 &&
      st().selectedThreadId === 3 &&
      st().shiftAnchor === 3 &&
      st().message?.record.id === 1003,
  );
  ctrlClick(T5);
  check("⑤b plain 后 Ctrl 点 T5：以 T3 为锚点/第一项 [3,5]", eq(st().multiSelectedIds, [3, 5]) && st().shiftAnchor === 3);
  shiftClick(T1);
  check("⑤c 随后 Shift 点 T1：以 T3 为锚点覆盖 [1,2,3]，锚点保持", eq(st().multiSelectedIds, [1, 2, 3]) && st().shiftAnchor === 3);

  // ⑥ 原“先按 Ctrl/Shift 再点第一封”顺序保留
  resetWorld();
  ctrlClick(T3);
  check("⑥a 先按 Ctrl 点第一封 T3：[3]、锚点 T3", eq(st().multiSelectedIds, [3]) && st().shiftAnchor === 3);
  ctrlClick(T5);
  check("⑥b 继续 Ctrl 加 T5：[3,5]，锚点保持 T3", eq(st().multiSelectedIds, [3, 5]) && st().shiftAnchor === 3);
  resetWorld();
  shiftClick(T3);
  check("⑥c 先按 Shift 点第一封 T3：[3]、锚点 T3", eq(st().multiSelectedIds, [3]) && st().shiftAnchor === 3);
  shiftClick(T1);
  check("⑥d 继续 Shift 点 T1：锚点 T3→1 覆盖 [1,2,3]，锚点保持 T3", eq(st().multiSelectedIds, [1, 2, 3]) && st().shiftAnchor === 3);

  // ⑦ toggleMultiSelectAt 包装与 multiSelect 同口径（Ctrl 从单选进入 + 后续追加）
  resetWorld();
  await plainClick(T2);
  st().toggleMultiSelectAt(4, { orderedIds: [1, 2, 3, 4, 5] });
  check("⑦a toggleMultiSelectAt Ctrl 从单选进入：[2,4]、锚点 T2", eq(st().multiSelectedIds, [2, 4]) && st().shiftAnchor === 2);
  st().toggleMultiSelectAt(5, { ctrl: true, orderedIds: [1, 2, 3, 4, 5] });
  check("⑦b 继续 Ctrl 追加 [2,4,5]、锚点保持 T2", eq(st().multiSelectedIds, [2, 4, 5]) && st().shiftAnchor === 2);

  // ⑧ 阅读区布局可见性与 multiMode 无关（right/bottom/list × 折叠与否）
  for (const layout of ["right", "bottom"] as const) {
    const a = readerLayoutVisibility({ multiMode: true, readerLayout: layout, readerCollapsed: false });
    const b = readerLayoutVisibility({ multiMode: false, readerLayout: layout, readerCollapsed: false });
    check(
      `⑧ ${layout} 未折叠：multiMode 前后一致（readerShown=true, edgeShown=false）`,
      eq(a, b) && a.readerShown === true && a.edgeShown === false,
    );
    const c = readerLayoutVisibility({ multiMode: true, readerLayout: layout, readerCollapsed: true });
    const d = readerLayoutVisibility({ multiMode: false, readerLayout: layout, readerCollapsed: true });
    check(
      `⑧ ${layout} 折叠：multiMode 前后一致（readerShown=false, edgeShown=true）`,
      eq(c, d) && c.readerShown === false && c.edgeShown === true,
    );
  }
  const listVis = readerLayoutVisibility({ multiMode: true, readerLayout: "list", readerCollapsed: false });
  check("⑧ list 布局：readerShown=false edgeShown=false（多选不改变）", !listVis.readerShown && !listVis.edgeShown);

  // ⑨ 折叠态进入多选不改折叠/边条；退出多选单选后阅读内容恢复且布局一致
  resetWorld();
  useStore.setState({ readerCollapsed: true } as never);
  shiftClick(T2);
  check(
    "⑨a 折叠态进入多选：折叠状态不变、edgeShown=true（布局/可见性不变）",
    st().readerCollapsed === true &&
      readerLayoutVisibility({
        multiMode: st().multiSelectedIds.length > 0,
        readerLayout: st().readerLayout,
        readerCollapsed: st().readerCollapsed,
      }).edgeShown === true,
  );
  resetWorld();
  useStore.setState({ readerLayout: "bottom" } as never);
  await plainClick(T1);
  ctrlClick(T2);
  const before = multiReaderVisible();
  await plainClick(T2);
  const after = multiReaderVisible();
  check(
    "⑨b 退出多选（单选 T2）恢复阅读内容与同一布局（bottom 未折叠）",
    st().multiSelectedIds.length === 0 &&
      st().selectedThreadId === 2 &&
      st().message?.record.id === 1002 &&
      resolveReaderView({
        selectedThreadId: st().selectedThreadId,
        message: st().message,
        messageLoading: st().messageLoading,
        threads: st().threads,
      }) === "message" &&
      eq(before, after) &&
      st().readerLayout === "bottom" &&
      st().readerHeight === 300,
  );

  // ⑨c bottom + 已折叠 → 多选 → 点边条展开（清多选 + 展开；相关改进 残项）
  resetWorld();
  useStore.setState({ readerLayout: "bottom", readerCollapsed: true } as never);
  await plainClick(T1);
  ctrlClick(T3);
  {
    const v = multiReaderVisible();
    check(
      "⑨c-1 bottom 折叠态进入多选：readerShown=false edgeShown=true、折叠不变、多选 2 封",
      v.readerShown === false &&
        v.edgeShown === true &&
        st().readerCollapsed === true &&
        eq(st().multiSelectedIds, [1, 3]),
      JSON.stringify({ vis: v, mul: st().multiSelectedIds }),
    );
    mirrorExpandReader();
    const v2 = multiReaderVisible();
    check(
      "⑨c-2 bottom 折叠态多选中点边条（expandReader）：退出多选 + 展开（readerShown=true, edgeShown=false）",
      st().multiSelectedIds.length === 0 &&
        st().readerCollapsed === false &&
        v2.readerShown === true &&
        v2.edgeShown === false &&
        st().readerLayout === "bottom" &&
        st().readerHeight === 300,
      JSON.stringify({ vis: v2, collapsed: st().readerCollapsed }),
    );
  }

  // ⑨d bottom 多选中折叠（点 .reader-resizer）→ 退出多选（取消多选）不自动展开 → 点边条展开
  resetWorld();
  useStore.setState({ readerLayout: "bottom" } as never);
  await plainClick(T1);
  ctrlClick(T3);
  // 镜像 App.tsx ReaderResizer onClick：setState({ readerCollapsed: true }) + saveUiPatch
  useStore.setState({ readerCollapsed: true } as never);
  {
    const v = multiReaderVisible();
    check(
      "⑨d-1 bottom 多选中点 reader-resizer 折叠：多选保持 2 封、readerShown=false edgeShown=true",
      eq(st().multiSelectedIds, [1, 3]) &&
        st().readerCollapsed === true &&
        v.readerShown === false &&
        v.edgeShown === true,
      JSON.stringify({ vis: v, mul: st().multiSelectedIds }),
    );
    st().clearMultiSelect(); // 「取消多选」按钮
    const v2 = multiReaderVisible();
    check(
      "⑨d-2 bottom 折叠态退出多选（clearMultiSelect）：仍折叠、不自动展开（edge 仍在）",
      st().multiSelectedIds.length === 0 &&
        st().readerCollapsed === true &&
        v2.readerShown === false &&
        v2.edgeShown === true,
      JSON.stringify({ vis: v2, collapsed: st().readerCollapsed }),
    );
    mirrorExpandReader();
    const v3 = multiReaderVisible();
    check(
      "⑨d-3 退出多选后点边条展开：readerShown=true edgeShown=false、bottom 布局/高度不变",
      st().readerCollapsed === false &&
        v3.readerShown === true &&
        v3.edgeShown === false &&
        st().readerLayout === "bottom" &&
        st().readerHeight === 300,
      JSON.stringify({ vis: v3, collapsed: st().readerCollapsed }),
    );
  }

  // ⑨e list 布局：reader-wrap 与 reader-edge 均不渲染（App.tsx: readerShown/edgeShown 条件），
  //    readerCollapsed 取任何值都不产生可折叠/可展开的阅读区元素。
  for (const collapsed of [false, true]) {
    for (const multiMode of [false, true]) {
      const v = readerLayoutVisibility({ multiMode, readerLayout: "list", readerCollapsed: collapsed });
      check(
        `⑨e list 布局 collapsed=${collapsed} multi=${multiMode}：无 reader-wrap 无 reader-edge`,
        v.readerShown === false && v.edgeShown === false,
        JSON.stringify(v),
      );
    }
  }

  console.log(results.join("\n"));
  console.log(`MULTISELECT-UX-TEST=${fail === 0 && pass > 0 ? "PASS" : "FAIL"} pass=${pass} fail=${fail}`);
  if (fail > 0 || pass === 0) throw new Error(`MULTISELECT-UX-TEST FAIL pass=${pass} fail=${fail}`);
}

void run().catch((e) => {
  console.log(results.join("\n"));
  console.log(`MULTISELECT-UX-TEST=FAIL pass=${pass} fail=${fail}`);
  throw e;
});
