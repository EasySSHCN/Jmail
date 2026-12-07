// Jmail Windows UI 入口（React 19 + Vite + zustand，02 §2.2）
// W13 诊断基建：全局错误捕获（window.onerror/unhandledrejection）+ React ErrorBoundary
//   → invoke write_error_log 落盘 data\error-log.txt（白屏/崩溃不再无迹可循）。
import React from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { App } from "./App";
import { ReaderWindow } from "./components/ReaderWindow";
import "./styles.css";

// 错误上报（截断 4000 字符防超长堆栈写爆日志；invoke 失败静默——诊断不打扰功能）
function reportError(msg: string): void {
  try {
    const stamp = new Date().toISOString();
    void invoke("write_error_log", { message: `[${stamp}] ${msg.slice(0, 4000)}` });
  } catch {
    /* 诊断通道自身异常静默 */
  }
}

// 全局兜底：同步错误 / 未处理的 Promise 拒绝
window.addEventListener("error", (e) => {
  reportError(`[window.error] ${e.message}\n${e.error?.stack ?? ""}`);
});
window.addEventListener("unhandledrejection", (e) => {
  const reason = e.reason;
  reportError(`[unhandledrejection] ${String(reason)}\n${reason?.stack ?? ""}`);
});

// React 渲染树崩溃兜底：显示错误屏（非白屏）+ 落盘 + 重载按钮
class ErrorBoundary extends React.Component<
  { children: React.ReactNode },
  { err: Error | null }
> {
  state: { err: Error | null } = { err: null };
  static getDerivedStateFromError(error: Error): { err: Error } {
    return { err: error };
  }
  componentDidCatch(error: Error, info: React.ErrorInfo): void {
    reportError(`[render] ${error.message}\n${error.stack ?? ""}\n${info.componentStack ?? ""}`);
  }
  render(): React.ReactNode {
    if (this.state.err !== null) {
      return (
        <div style={{ padding: 24, fontFamily: "Consolas, monospace", whiteSpace: "pre-wrap", color: "#c0392b" }}>
          <h2>界面异常（已记录日志，可复测反馈）</h2>
          <pre style={{ whiteSpace: "pre-wrap" }}>
            {String(this.state.err.message ?? this.state.err)}
            {"\n"}
            {String(this.state.err.stack ?? "")}
          </pre>
          <button
            onClick={() => {
              this.setState({ err: null });
              location.reload();
            }}
          >
            重载界面
          </button>
        </div>
      );
    }
    return this.props.children;
  }
}

const root = document.getElementById("root");
if (!root) {
  throw new Error("Jmail: #root 节点缺失");
}

// R-20261204-100⑬：独立阅读窗路由——主 bundle 复用；hash 含 win=reader 时渲染
// 阅读子窗组件（否则主界面）。Tauri 主窗无 hash，零影响。
const isReaderWin = (window.location.hash || "").includes("win=reader");

createRoot(root).render(
  <React.StrictMode>
    <ErrorBoundary>
      {isReaderWin ? <ReaderWindow /> : <App />}
    </ErrorBoundary>
  </React.StrictMode>,
);
