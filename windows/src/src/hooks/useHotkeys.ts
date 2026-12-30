// 快捷键体系（01 §3.4 四套预设之「Jmail 默认套」；自定义/导入导出 开发阶段）。
// 输入控件聚焦时单键不触发；Ctrl 组合键全场景生效。状态一律 getState() 实时取，避免 stale closure。
import React from "react";
import { useStore } from "../store";

function isTyping(el: EventTarget | null): boolean {
  if (!(el instanceof HTMLElement)) return false;
  const tag = el.tagName.toLowerCase();
  return tag === "input" || tag === "textarea" || tag === "select" || el.isContentEditable;
}

function quoteOf(body: string): string {
  return "\n\n---- 引用原文 ----\n" + body.split("\n").map((l) => `> ${l}`).join("\n");
}

/** 事件名单一来源：与 components/TopBar.tsx:125（顶栏 Ctrl+K 按钮）同一事件，禁新造事件名。 */
function openPalette(): void {
  window.dispatchEvent(new CustomEvent("jmail-open-palette"));
}

/** 列表搜索框定位（与 CommandPalette.tsx:29「搜索邮件」动作同一路径：.toolbar .search；
 *  store 无搜索框 ref/字段可读，只能按 DOM 选择器取——与既有实现保持一致）。
 *  设置页/发件箱视图下工具栏未挂载 → 先切回邮件视图，再按同路径聚焦。 */
function focusListSearch(): void {
  const el = document.querySelector<HTMLInputElement>(".toolbar .search");
  if (el) {
    el.focus();
    el.select();
    return;
  }
  useStore.getState().setView("mail");
  window.setTimeout(() => {
    const late = document.querySelector<HTMLInputElement>(".toolbar .search");
    late?.focus();
    late?.select();
  }, 60);
}

export function useHotkeys() {
  React.useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      const typing = isTyping(e.target);
      const key = e.key;
      const st = useStore.getState();

      // ── 全局 Ctrl 组合（01 §3.4）──
      if ((e.ctrlKey || e.metaKey) && !e.altKey) {
        const k = key.toLowerCase();
        if (k === "n") { e.preventDefault(); st.openCompose(); return; }
        if (k === ",") { e.preventDefault(); st.setView("settings"); return; }
        if (k === "\\") { e.preventDefault(); st.toggleSidebar(); return; }
        // §3.4 命令面板：Ctrl+K 打开面板（原为仅 showToast("nav.palette")；改为派发与 TopBar 同一事件）
        if (k === "k") { e.preventDefault(); openPalette(); return; }
        // §3.4 搜索键：Ctrl+F 聚焦列表搜索框；Ctrl+Shift+F 全库搜索入口
        // （当前 store 无「全库/跨账号」搜索机制 → 按任务书「复用命令面板」口径走同一面板入口）
        if (k === "f") {
          e.preventDefault();
          if (e.shiftKey) { openPalette(); return; }
          focusListSearch();
          return;
        }
        if (/^[1-9]$/.test(key)) {
          e.preventDefault();
          // Ctrl+1 聚合，Ctrl+2..9 账户 1..8（01 §3.3）
          const idx = Number(key) - 1;
          const target = idx === 0 ? null : (st.accounts[idx - 1]?.id ?? null);
          void st.selectAccount(target);
          return;
        }
        return;
      }
      if (key === "F5") { e.preventDefault(); void st.loadThreads(true); return; }
      if (typing) return;

      // ── 列表/阅读单键（Jmail 默认套）──
      if (key === "j" || key === "ArrowDown") { e.preventDefault(); moveSelection(1); return; }
      if (key === "k" || key === "ArrowUp") { e.preventDefault(); moveSelection(-1); return; }
      if (key === "Enter") { e.preventDefault(); moveSelection(0); return; }
      if (key === "c" || key === "C") { e.preventDefault(); st.openCompose(); return; }
      if (key === "r" || key === "R") {
        const m = st.message?.record;
        if (m) {
          e.preventDefault();
          st.setComposeTo({ accountId: m.accountId, to: [m.fromText], subject: m.subject ? `Re: ${m.subject}` : "Re:", quote: quoteOf(m.bodyText) });
        }
        return;
      }
      if (key === "f" || key === "F") {
        const m = st.message?.record;
        if (m) {
          e.preventDefault();
          st.setComposeTo({ accountId: m.accountId, to: [], subject: m.subject ? `Fw: ${m.subject}` : "Fw:", quote: quoteOf(m.bodyText) });
        }
        return;
      }
      if (key === "Escape") {
        // 相关改进 Esc 优先级：弹窗 > 拖拽取消 > 清多选（不清详情）> 设置页返回 > 阅读窗关闭
        // ① 弹窗（compose/wizard 组件各自处理 Esc）
        if (st.composeOpen || st.wizardOpen) return;
        // ② 拖拽进行中：HTML5 原生 Esc 取消拖拽并触发 dragend（由 ThreadList/Sidebar
        //    清视觉态）；此处不继续清多选/关详情。拖拽中行带 .dragging 或落点高亮类。
        if (document.querySelector(".thread-row.dragging, .folder-row.drop-hover, .folder-row.drop-forbidden")) {
          return;
        }
        // ③ 多选：清多选与锚点，本次不继续关闭阅读详情（再按 Esc 才关）
        if (st.multiSelectedIds.length > 0) {
          e.preventDefault();
          st.clearMultiSelect();
          return;
        }
        // ④ 设置页返回
        if (st.view === "settings") { e.preventDefault(); st.setView("mail"); return; }
        // ⑤ 关闭阅读详情
        if (st.message) { e.preventDefault(); st.closeMessage(); }
        return;
      }
      if (key === "e" || key === "#" || key === "!" || key === "s" || key === "S" || key === "u" || key === "U") {
        // 开发阶段 追加：批量操作快捷键——多选选中 2+ 封时生效（走既有批量动作链）：
        // E=归档（弹目标选择 MoveDialog）/#=删除（确认框）/!=标记垃圾（确认框）/
        // S=星标切换/U=标记未读。单选态不响应（单封操作走右键/工具栏）。
        const n = st.multiSelectedIds.length;
        if (n < 2) return;
        e.preventDefault();
        if (key === "e") { st.setMoveAsk(true, "move"); return; }
        if (key === "#") { st.setBatchDeleteAsk(true); return; }
        if (key === "!") { st.setJunkAsk("junk"); return; }
        if (key === "s" || key === "S") {
          // 星标切换：按选中集多数态取反（全星 → 取消；否则加星）
          const rows = st.multiSelectedIds
            .map((id) => st.threads.find((x) => x.threadId === id))
            .filter((r) => !!r);
          const anyNotStarred = rows.some((r) => (r.flags & 4) === 0);
          void st.markSelectedFlag(4, anyNotStarred);
          return;
        }
        if (key === "u" || key === "U") { void st.markSelectedFlag(1, false); return; }
        return;
      }
    };

    function moveSelection(delta: number) {
      const st = useStore.getState();
      if (st.threads.length === 0) return;
      let idx = st.threads.findIndex((x) => x.threadId === st.selectedThreadId);
      if (idx === -1) idx = delta >= 0 ? -1 : 0;
      idx = Math.min(st.threads.length - 1, Math.max(0, idx + delta));
      const th = st.threads[idx];
      if (th) void st.openThread(th);
    }

    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, []);
}
