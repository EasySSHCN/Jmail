// W12 R-020：收取进度子窗应用（独立入口；主窗/子窗同听 sync-all-state 频道）。
// 状态：running（标题「收取邮件 - <账号>」+ 当前文件夹/已拉取数 + 进度条 + 取消）
// → done/all_done（✓ 任务成功完成 + 关闭）。右上最小化/关闭 = 最小化/仅隐藏。
// 子窗关闭请求 = 仅隐藏（后台编排继续，不取消）。
// W14 R-040 四缺陷修复：
// ①进度驱动：账号级条 + 细粒度行（FolderSynced 驱动「正在收取」、
//   MessageFetched/拉新 detail 驱动已拉取计数）；
// ②滚动条：外层 overflow hidden + box-sizing border-box（内容恒内收）；
// ③最小化/取消：子窗已入 capability（windows 列表）invoke/window API 全通；
//   取消点击即时「取消中…」反馈（等待 engine 边界终止，Cancelled 事件到达落定）；
// ④底色随主题：读 localStorage jmail.theme（与主窗同源共享）+ storage 事件 +
//   sync-theme 事件双通道联动（非系统 matchMedia）。
import React from "react";
import { createRoot } from "react-dom/client";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { invoke } from "@tauri-apps/api/core";

interface SyncAllState {
  accountId: number;
  email: string;
  index: number;
  total: number;
  state: "running" | "done" | "cancelled" | "failed" | "all_done";
  pulledNew: number;
  detail: string;
}

const win = getCurrentWindow();

function readTheme(): "light" | "dark" {
  try {
    const saved = localStorage.getItem("jmail.theme");
    return saved === "dark" ? "dark" : "light";
  } catch {
    return "light";
  }
}

function App() {
  const [st, setSt] = React.useState<SyncAllState | null>(null);
  const [allDone, setAllDone] = React.useState(false);
  // F8（R-103⑫）：终态失败摘要（all_done.detail 携带；空串 = 全部成功）——
  // 防止 failed 展示被紧随其后的 all_done「任务成功完成」毫秒级覆盖
  // （C2 死代理实证：t+2s 即见假成功，错误全程不可见）。
  const [failSummary, setFailSummary] = React.useState("");
  const [folderLine, setFolderLine] = React.useState("");
  const [pulled, setPulled] = React.useState(0);
  const [cancelling, setCancelling] = React.useState(false);
  const [theme, setTheme] = React.useState<"light" | "dark">(readTheme);
  // 关闭请求 = 仅隐藏（不取消后台编排）
  React.useEffect(() => {
    const un = win.onCloseRequested((e) => {
      e.preventDefault();
      void invoke("hide_sync_window");
    });
    return () => {
      void un.then((f: () => void) => f());
    };
  }, []);
  // W14 R-040④：主题联动（主窗 setTheme 落 localStorage → storage 事件；
  // 另听主窗显式 sync-theme 事件兜底）
  React.useEffect(() => {
    const onStorage = (e: StorageEvent) => {
      if (e.key === "jmail.theme") setTheme(readTheme());
    };
    window.addEventListener("storage", onStorage);
    let u: UnlistenFn | undefined;
    void listen<"light" | "dark">("sync-theme", (e) => setTheme(e.payload)).then((f) => (u = f));
    return () => {
      window.removeEventListener("storage", onStorage);
      u?.();
    };
  }, []);
  React.useEffect(() => {
    let u1: UnlistenFn | undefined;
    let u2: UnlistenFn | undefined;
    void listen<SyncAllState>("sync-all-state", (e) => {
      const d = e.payload;
      setSt(d);
      if (d.state === "all_done") {
        setAllDone(true);
        // F8（R-103⑫）：detail 非空 = 编排聚合的失败摘要 → 终态走失败面板，
        // 不再渲染「任务成功完成」假成功。
        setFailSummary(d.detail);
      }
      if (d.state === "running") {
        setFolderLine("");
        setPulled(0);
        setCancelling(false);
        // 2026-12-18：进度窗复用（ensure_sync_window 仅 show）——新一轮必须复位上一轮完成态
        setAllDone(false);
        setFailSummary("");
      }
      if (d.state === "cancelled") setCancelling(false);
    }).then((f) => (u1 = f));
    void listen<{ accountId: number; kind: string; folder: string | null; detail: string }>(
      "sync-event",
      (e) => {
        const ev = e.payload;
        if (st == null || ev.accountId !== st.accountId) return;
        // W14 R-040①：细粒度驱动——FolderSynced 直接换当前文件夹；
        // MessageFetched 计数 +1（不依赖 detail 文本解析）
        if (ev.kind === "MessageFetched") {
          setPulled((p) => p + 1);
          if (ev.folder) setFolderLine(ev.folder);
          return;
        }
        if (ev.kind === "FolderSynced") {
          if (ev.folder) setFolderLine(ev.folder);
          return;
        }
        if (ev.kind === "Cancelled") setCancelling(true);
      },
    ).then((f) => (u2 = f));
    return () => {
      u1?.();
      u2?.();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [st?.accountId]);

  // 2026-12-18：成功完成自动隐藏（进度窗不再留在桌面）；失败终态保留窗口供读错误明细。
  // 主窗隐藏到托盘时壳侧也会隐藏本窗（见 main.rs show/hide 路径），此处管同步完成时机。
  React.useEffect(() => {
    if (!allDone || failSummary) return;
    const t = window.setTimeout(() => {
      void invoke("hide_sync_window").catch(() => {});
    }, 1500);
    return () => window.clearTimeout(t);
  }, [allDone, failSummary]);

  const accent = theme === "dark" ? "#EF5350" : "#C62828";
  const bg = theme === "dark" ? "#1b1f27" : "#f7f8fa";
  const fg = theme === "dark" ? "#e5e7eb" : "#1f2937";
  const sub = theme === "dark" ? "#9aa1ad" : "#5f6672";
  const track = theme === "dark" ? "#39404d" : "#e6e8ee";
  // F8（R-103⑫）：解析 all_done.detail 失败摘要——格式「{N} 个账号收取失败：明细1；明细2」
  //（壳侧 commands.rs sync_all_sequential 聚合产出）；不匹配时全文兜底展示。
  const failMatch = failSummary.match(/^(\d+) 个账号收取失败：/);
  const failCount = failMatch ? Number(failMatch[1]) : 0;
  const failItems = failSummary.replace(/^(\d+) 个账号收取失败：/, "").split("；").filter(Boolean);
  const border = theme === "dark" ? "#39404d" : "#e2e4ea";
  const progress = allDone
    ? 100
    : st
      ? Math.round((((st.index + (st.state === "done" ? 1 : 0.5)) / Math.max(st.total, 1)) * 100))
      : 0;
  const cancelCurrent = () => {
    if (st && !cancelling) {
      setCancelling(true);
      void invoke("cancel_sync_cmd", { accountId: st.accountId });
    }
  };
  const minimize = () => void win.minimize();
  const hideWin = () => void invoke("hide_sync_window");

  return (
    <div
      style={{
        height: "100vh",
        display: "flex",
        flexDirection: "column",
        fontFamily: "'Segoe UI','Microsoft YaHei',sans-serif",
        background: bg,
        color: fg,
        userSelect: "none",
        overflow: "hidden",
        boxSizing: "border-box",
        // W28 R-092：四角白尖修复——W23 实证本机 WebView2 transparent 合成链路
        // 整窗纯白（splash 同款结论），透明化路线不可行；改用 splash 现行配方：
        // 内容全矩形承担背景（radius 0，窗口矩形 = 内容矩形，四角无露白），
        // 边界由 1px border 描出。
        borderRadius: 0,
        border: `1px solid ${border}`,
      }}
    >
      <div
        data-tauri-drag-region
        style={{ display: "flex", alignItems: "center", gap: 8, padding: "10px 12px 6px", flex: "0 0 auto" }}
      >
        <span style={{ fontSize: 13, fontWeight: 600, flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
          {allDone
            ? "收取邮件"
            : st
              ? `收取邮件 - ${st.email}`
              : "收取邮件"}
        </span>
        <button onClick={minimize} title="最小化" style={btnIcon(theme)}>—</button>
        <button onClick={hideWin} title="隐藏（后台继续）" style={btnIcon(theme)}>✕</button>
      </div>
      <div style={{ flex: 1, minHeight: 0, padding: "4px 16px", display: "flex", flexDirection: "column", gap: 10, overflow: "hidden" }}>
        {allDone ? (
          failSummary ? (
            // F8（R-103⑫）：终态失败面板——✕ + 「收取完成（N 个账号失败）」
            // + 逐账号明细（保留 failed 信息不被覆盖；原文来自 all_done.detail）。
            <div style={{ flex: 1, minHeight: 0, display: "flex", flexDirection: "column", justifyContent: "center", gap: 8, overflow: "hidden" }}>
              <div style={{ display: "flex", alignItems: "center", gap: 10, flex: "0 0 auto" }}>
                <span style={{ color: accent, fontSize: 26 }}>✕</span>
                <span style={{ fontSize: 15, fontWeight: 600 }}>
                  收取完成（{failCount} 个账号失败）
                </span>
              </div>
              <div style={{ fontSize: 12, color: accent, overflow: "auto", minHeight: 0, whiteSpace: "pre-wrap", wordBreak: "break-all" }}>
                {failItems.join("\n")}
              </div>
            </div>
          ) : (
            <div style={{ flex: 1, display: "flex", alignItems: "center", gap: 10 }}>
              <span style={{ color: "#3fa34d", fontSize: 26 }}>✓</span>
              <span style={{ fontSize: 15, fontWeight: 600 }}>任务成功完成</span>
            </div>
          )
        ) : (
          <>
            <div style={{ fontSize: 12, color: sub, whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>
              {st
                ? `第 ${st.index + 1}/${st.total} 个账号 · ${st.email}`
                : "准备中…"}
            </div>
            <div style={{ fontSize: 12, color: sub, whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>
              {cancelling
                ? "正在取消（已收取数据保留）…"
                : folderLine
                  ? `正在收取：${folderLine}`
                  : "检查文件夹状态…"}
              {pulled > 0 ? ` · 已拉取 ${pulled} 封` : ""}
            </div>
            <div style={{ height: 6, borderRadius: 4, background: track, overflow: "hidden", flex: "none" }}>
              <div
                style={{
                  width: `${Math.max(4, progress)}%`,
                  height: "100%",
                  background: accent,
                  transition: "width .3s ease",
                }}
              />
            </div>
            {st?.state === "failed" && (
              <div style={{ fontSize: 12, color: accent, overflow: "hidden", textOverflow: "ellipsis" }}>
                该账号收取失败：{st.detail}
              </div>
            )}
            {st?.state === "cancelled" && !cancelling && (
              <div style={{ fontSize: 12, color: sub }}>已取消（已收取数据保留）</div>
            )}
          </>
        )}
      </div>
      <div style={{ display: "flex", justifyContent: "flex-end", gap: 8, padding: "10px 14px 14px", flex: "0 0 auto" }}>
        {allDone ? (
          <button onClick={hideWin} style={btnPrimary(accent)}>关闭</button>
        ) : (
          <button onClick={cancelCurrent} disabled={cancelling} style={btnGhost(theme, cancelling)}>
            {cancelling ? "取消中…" : "取消"}
          </button>
        )}
      </div>
    </div>
  );
}

const btnIcon = (theme: string): React.CSSProperties => ({
  width: 26,
  height: 22,
  border: "none",
  borderRadius: 4,
  cursor: "pointer",
  background: "transparent",
  color: theme === "dark" ? "#cfd4dd" : "#5f6672",
  fontSize: 12,
});
const btnPrimary = (accent: string): React.CSSProperties => ({
  padding: "5px 18px",
  border: "none",
  borderRadius: 6,
  cursor: "pointer",
  background: accent,
  color: "#fff",
  fontSize: 13,
});
const btnGhost = (theme: string, disabled = false): React.CSSProperties => ({
  padding: "5px 18px",
  borderRadius: 6,
  cursor: disabled ? "default" : "pointer",
  background: "transparent",
  color: disabled ? (theme === "dark" ? "#6b7280" : "#aab0b9") : theme === "dark" ? "#cfd4dd" : "#5f6672",
  border: `1px solid ${theme === "dark" ? "#39404d" : "#d8dae0"}`,
  fontSize: 13,
});

createRoot(document.getElementById("root")!).render(<App />);
