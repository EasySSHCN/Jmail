// W12 R-024：启动画面（独立入口）——居中品牌 LOGO（随系统深浅色选 LOGO1/LOGO2）
// + 真实启动阶段进度条（boot-stage 事件：db_opened → migration_done →
// main_window_ready，folders_ready 由主窗 init 完成 invoke 前自报）。
// 不可拖动、不可调整大小（壳侧 decorations:false + resizable:false 锁定）；
// 进度条只前进（阶段单调映射）。
import React from "react";
import { createRoot } from "react-dom/client";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";

const STAGE_PCT: Record<string, number> = {
  shell_up: 12,
  db_opened: 30,
  migration_done: 60,
  main_window_ready: 85,
  folders_ready: 100,
};

function App() {
  const dark = React.useMemo(
    () => window.matchMedia?.("(prefers-color-scheme: dark)").matches ?? false,
    [],
  );
  const [pct, setPct] = React.useState(8); // 起步可见最小值
  const [stage, setStage] = React.useState("正在启动…");
  // R-023 v2（W23 二轮）：splash 首绘就绪显窗——mount 后 120ms（React 已提交
  // LOGO/进度/文案 DOM）调用壳侧 splash_ready：打点 splash_visible（语义 =
  // 真实可见）并 show 窗口。配合壳侧 visible(false)，pre-paint 白窗结构上不可能。
  // 120ms 而非 rAF：WebView2 隐藏窗页面 document.hidden=true 会挂起 rAF。
  React.useEffect(() => {
    const t = window.setTimeout(() => {
      invoke("splash_ready").catch(() => {
        /* 非 Tauri 环境静默 */
      });
    }, 120);
    return () => window.clearTimeout(t);
  }, []);
  React.useEffect(() => {
    let un: (() => void) | undefined;
    void listen<string>("boot-stage", (e) => {
      const s = e.payload;
      setStage(
        s === "shell_up"
          ? "正在启动…"
          : s === "db_opened"
            ? "数据库已打开…"
            : s === "migration_done"
              ? "数据就绪…"
              : s === "main_window_ready"
                ? "加载文件夹树…"
                : "即将完成",
      );
      const target = STAGE_PCT[s] ?? 0;
      setPct((p) => Math.max(p, target)); // 单调不倒退
    }).then((f) => (un = f));
    return () => un?.();
  }, []);
  const accent = dark ? "#EF5350" : "#C62828";
  const bg = dark ? "#1b1f27" : "#f7f8fa";
  const fg = dark ? "#e5e7eb" : "#1f2937";
  const sub = dark ? "#9aa1ad" : "#5f6672";
  const logo = dark
    ? "assets/logo-plate-dark-*.png" // 构建产物 hash 名——用 import 保证命中
    : "assets/logo-plate-light-*.png";
  void logo; // 占位（实际走下方 import 注入 URL）
  return (
    <div
      style={{
        height: "100vh",
        display: "flex",
        flexDirection: "column",
        alignItems: "center",
        justifyContent: "center",
        gap: 18,
        fontFamily: "'Segoe UI','Microsoft YaHei',sans-serif",
        background: bg,
        color: fg,
        userSelect: "none",
      }}
    >
      <img src={dark ? logoDarkUrl : logoLightUrl} width={72} height={72} alt="Jmail" />
      <div style={{ fontSize: 20, fontWeight: 700, letterSpacing: 0.5 }}>
        <span style={{ color: accent }}>J</span>mail
        <span style={{ fontSize: 14, fontWeight: 400, marginLeft: 8, color: sub }}>捷妹儿</span>
      </div>
      <div style={{ width: 220, height: 5, borderRadius: 3, background: dark ? "#39404d" : "#e6e8ee", overflow: "hidden" }}>
        <div style={{ width: `${pct}%`, height: "100%", background: accent, transition: "width .35s ease" }} />
      </div>
      <div style={{ fontSize: 12, color: sub }}>{stage}</div>
    </div>
  );
}

// Vite 构建期资源（hash 名由 import 注入；运行时自动命中产物）
import logoLightUrl from "../src/assets/logo-plate-light.png";
import logoDarkUrl from "../src/assets/logo-plate-dark.png";

createRoot(document.getElementById("root")!).render(<App />);
