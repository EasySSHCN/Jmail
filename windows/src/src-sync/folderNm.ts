// P1 夹级进度（收取进度对话框-设计-20261228 §1.1/§2.1）：core engine detail 文本
// 「文件夹 N/M：…」解析——权威事件源 = jmail-sync engine.rs FolderStarted(:432-436)，
// FolderSynced（含 Noselect 跳过 :420-427 / 拉新 :474-478）同格式。
// 独立模块：progress.tsx 与离线 verify 脚本共用（verify 侧 import 不得触发
// progress.tsx 的 Tauri/React 运行时副作用）。
export interface FolderNm {
  n: number;
  m: number;
}

/** 解析「文件夹 N/M：…」为 {n, m}；非该格式 / N<1 / M<1 / N>M 返回 null。 */
export function parseFolderNm(detail: string): FolderNm | null {
  const m = /^文件夹\s*(\d+)\s*\/\s*(\d+)/.exec(detail ?? "");
  if (!m) return null;
  const n = Number(m[1]);
  const total = Number(m[2]);
  if (n < 1 || total < 1 || n > total) return null;
  return { n, m: total };
}
