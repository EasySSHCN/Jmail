// R-20261204-100⑬：独立阅读窗管理（Foxmail 式双击列表行弹窗）。
// 单窗复用语义（报告说明）：label 固定 "reader-win"——已开则事件换载邮件并聚焦，
// 未开则经 Rust 侧 open_reader_window 建窗（尺寸记忆 = localStorage，由本模块
// 读写并经命令参数传入建窗尺寸；关闭即销毁，主窗不受影响）。
import { invoke } from "@tauri-apps/api/core";

const RECT_KEY = "jmail.readerWin.rect";

/** 读取记忆的阅读窗尺寸（localStorage 跨窗共享；域钳制防 0/超大）。 */
export function loadReaderWinRect(): { w: number; h: number } {
  try {
    const raw = localStorage.getItem(RECT_KEY);
    if (raw) {
      const o = JSON.parse(raw) as { w?: unknown; h?: unknown };
      const w = Math.round(Number(o.w));
      const h = Math.round(Number(o.h));
      if (Number.isFinite(w) && Number.isFinite(h)) {
        return {
          w: Math.min(2000, Math.max(480, w)),
          h: Math.min(1600, Math.max(360, h)),
        };
      }
    }
  } catch {
    /* 损坏忽略 → 默认 */
  }
  return { w: 900, h: 680 };
}

/** 子窗 resize 回写记忆（去抖由调用方处理）。 */
export function saveReaderWinRect(w: number, h: number): void {
  try {
    localStorage.setItem(
      RECT_KEY,
      JSON.stringify({ w: Math.round(w), h: Math.round(h) }),
    );
  } catch {
    /* 存储不可用静默 */
  }
}

/** 双击列表行 → 独立阅读窗（已开 = 换载；未开 = 建窗）。 */
export async function openReaderWin(messageId: number): Promise<void> {
  const rect = loadReaderWinRect();
  try {
    await invoke("open_reader_window", {
      messageId,
      width: rect.w,
      height: rect.h,
    });
  } catch (e) {
    // 壳侧命令缺失（异常态）静默降级——不打断列表操作
    console.warn("open_reader_window failed:", e);
  }
}
