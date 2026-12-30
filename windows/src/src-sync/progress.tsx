// 开发阶段 相关改进：收取进度子窗应用（独立入口；主窗/子窗同听 sync-all-state 频道）。
// 状态：running（标题「收取邮件 - <账号>」+ 当前文件夹/已拉取数 + 进度条 + 取消）
// → done/all_done（✓ 任务成功完成 + 关闭）。右上最小化/关闭 = 最小化/仅隐藏。
// 子窗关闭请求 = 仅隐藏（后台编排继续，不取消）。
// 开发阶段 相关改进 四缺陷修复：
// ①进度驱动：账号级条 + 细粒度行（MessageFetched/拉新 detail 驱动已拉取计数）；
// ②滚动条：外层 overflow hidden + box-sizing border-box（内容恒内收）；
// ③最小化/取消：子窗已入 capability（windows 列表）invoke/window API 全通；
//   取消点击即时「取消中…」反馈（等待 engine 边界终止，Cancelled 事件到达落定）；
// ④底色随主题：读 localStorage jmail.theme（与主窗同源共享）+ storage 事件 +
//   sync-theme 事件双通道联动（非系统 matchMedia）。
// P1 夹级进度升级（收取进度对话框-设计-20261228 §2.1/§2.2，零 core 改动）：
// ⑤新增「检查所有文件夹（第 N 个/共 M 个）」行（i18n sync.foldersScan 三语）——
//   N/M 解析自 core FolderStarted/FolderSynced 事件 detail 文本「文件夹 N/M：…」
//   （jmail-sync engine.rs:420-436/474-478，权威事件源 = FolderStarted，
//   相关改进 锁定其先于抓取 emit）；FolderStarted 驱动「正在收取」当前夹名
//   （修正原 FolderSynced 滞后一拍的误用）；
// ⑥进度条升级为夹级折算：账号段 = (已完成账号数 + 当前账号夹级占比)/总账号，
//   夹级占比 = foldN/foldM（N/M 来自事件 detail，与 engine 逐轮一致）；
//   N/M 未知时维持原 0.5 折算兜底（不画假进度）；
// ⑦全部色值 token 化（design/tokens.json v0.3.0 经 src/tokens.ts 引入，
//   清除原红色强调/深浅底色等 9 处硬编码十六进制色值，零新色值）。
// ⑧取消语义不变：中止当前账户、已收取保留、后续账户继续（壳侧串行编排不动）；
//   成功自动关闭 1500ms、失败终态保留窗口（现有行为保持）。
import React from "react";
import { createRoot } from "react-dom/client";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { invoke } from "@tauri-apps/api/core";
import { translate, type Lang } from "../src/i18n";
import { tokens } from "../src/tokens";
import { parseFolderNm } from "./folderNm";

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

// 语言经 localStorage 回填（子窗无主窗 store；与 ReaderWindow 同口径）
function readLang(): Lang {
  try {
    const saved = localStorage.getItem("jmail.lang");
    return saved === "zh-TW" || saved === "en" ? saved : "zh";
  } catch {
    return "zh";
  }
}

// 解析逻辑在 ./folderNm（与离线 verify 共用）

function App() {
  const [st, setSt] = React.useState<SyncAllState | null>(null);
  const [allDone, setAllDone] = React.useState(false);
  // F8（相关改进⑫）：终态失败摘要（all_done.detail 携带；空串 = 全部成功）——
  // 防止 failed 展示被紧随其后的 all_done「任务成功完成」毫秒级覆盖
  // （C2 死代理实证：t+2s 即见假成功，错误全程不可见）。
  const [failSummary, setFailSummary] = React.useState("");
  const [folderLine, setFolderLine] = React.useState("");
  const [pulled, setPulled] = React.useState(0);
  const [cancelling, setCancelling] = React.useState(false);
  const [theme, setTheme] = React.useState<"light" | "dark">(readTheme);
  // P1⑤：夹级 N/M（来自事件 detail 解析；0 = 未知）
  const [foldN, setFoldN] = React.useState(0);
  const [foldM, setFoldM] = React.useState(0);
  const lang = React.useMemo(readLang, []);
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
  // 开发阶段 相关改进④：主题联动（主窗 setTheme 落 localStorage → storage 事件；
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
        // F8（相关改进⑫）：detail 非空 = 编排聚合的失败摘要 → 终态走失败面板，
        // 不再渲染「任务成功完成」假成功。
        setFailSummary(d.detail);
      }
      if (d.state === "running") {
        setFolderLine("");
        setPulled(0);
        setCancelling(false);
        setFoldN(0);
        setFoldM(0);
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
        // 开发阶段 相关改进①：MessageFetched 计数 +1（不依赖 detail 文本解析）
        if (ev.kind === "MessageFetched") {
          setPulled((p) => p + 1);
          return;
        }
        // P1⑤：FolderStarted = 当前夹开始（权威事件源，engine.rs:432-436）——
        // detail「文件夹 N/M：开始同步 {name}」同时驱动夹级 N/M 与「正在收取」夹名。
        if (ev.kind === "FolderStarted") {
          const nm = parseFolderNm(ev.detail);
          if (nm) {
            setFoldN(nm.n);
            setFoldM(nm.m);
          }
          if (ev.folder) setFolderLine(ev.folder);
          return;
        }
        // FolderSynced（含 Noselect 跳过 :420-427）：同步夹级 N/M（计数不回退）
        if (ev.kind === "FolderSynced") {
          const nm = parseFolderNm(ev.detail);
          if (nm) {
            setFoldN((prev) => Math.max(prev, nm.n));
            setFoldM(nm.m);
          }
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

  // P1⑦：色值全部来自 design/tokens.json（深浅两套，零新色值）
  const c = tokens.color[theme];
  const accent = c.primary;
  const bg = c.bg;
  const fg = c.text;
  const sub = c.textSecondary;
  const track = c.border;
  const border = c.border;
  const success = c.success;
  // F8（相关改进⑫）：解析 all_done.detail 失败摘要——格式「{N} 个账号收取失败：明细1；明细2」
  //（壳侧 commands.rs sync_all_sequential 聚合产出）；不匹配时全文兜底展示。
  const failMatch = failSummary.match(/^(\d+) 个账号收取失败：/);
  const failCount = failMatch ? Number(failMatch[1]) : 0;
  const failItems = failSummary.replace(/^(\d+) 个账号收取失败：/, "").split("；").filter(Boolean);
  // P1⑥：夹级折算进度——账号段 = (已完成账号 + 当前账号夹级占比)/总账号；
  // 夹级占比 = foldN/foldM（与 engine detail「文件夹 N/M」逐轮一致）；
  // N/M 未知时维持原 0.5 折算兜底。
  const foldRatio = foldM > 0 && foldN > 0 ? Math.min(foldN / foldM, 1) : 0.5;
  const progress = allDone
    ? 100
    : st
      ? Math.round((((st.index + (st.state === "done" ? 1 : foldRatio)) / Math.max(st.total, 1)) * 100))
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
        // 开发阶段 相关改进：四角白尖修复——开发阶段 实证本机 WebView2 transparent 合成链路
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
        <button onClick={minimize} title="最小化" style={btnIcon(c)}>—</button>
        <button onClick={hideWin} title="隐藏（后台继续）" style={btnIcon(c)}>✕</button>
      </div>
      <div style={{ flex: 1, minHeight: 0, padding: "4px 16px", display: "flex", flexDirection: "column", gap: 10, overflow: "hidden" }}>
        {allDone ? (
          failSummary ? (
            // F8（相关改进⑫）：终态失败面板——✕ + 「收取完成（N 个账号失败）」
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
              <span style={{ color: success, fontSize: 26 }}>✓</span>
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
            {foldM > 0 && foldN > 0 && (
              <div data-testid="folders-scan" style={{ fontSize: 12, color: sub, whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>
                {translate(lang, "sync.foldersScan", { n: foldN, m: foldM })}
              </div>
            )}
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
          <button onClick={hideWin} style={btnPrimary(accent, c)}>关闭</button>
        ) : (
          <button onClick={cancelCurrent} disabled={cancelling} style={btnGhost(c, cancelling)}>
            {cancelling ? "取消中…" : "取消"}
          </button>
        )}
      </div>
    </div>
  );
}

const btnIcon = (c: Record<string, string>): React.CSSProperties => ({
  width: 26,
  height: 22,
  border: "none",
  borderRadius: 4,
  cursor: "pointer",
  background: "transparent",
  color: c.textSecondary,
  fontSize: 12,
});
const btnPrimary = (accent: string, c: Record<string, string>): React.CSSProperties => ({
  padding: "5px 18px",
  border: "none",
  borderRadius: 6,
  cursor: "pointer",
  background: accent,
  color: c.surface,
  fontSize: 13,
});
const btnGhost = (c: Record<string, string>, disabled = false): React.CSSProperties => ({
  padding: "5px 18px",
  borderRadius: 6,
  cursor: disabled ? "default" : "pointer",
  background: "transparent",
  color: disabled ? c.textSecondary : c.textSecondary,
  border: `1px solid ${c.border}`,
  fontSize: 13,
});

createRoot(document.getElementById("root")!).render(<App />);
