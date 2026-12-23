// R-20261221-001 项目协调 16:37 补充指令：向导首同步进度条——确定性进度计算纯函数（三端同口径）。
// done = 已完成文件夹数（FolderSynced 逐夹计数），total = 账户文件夹总数（添加成功后
// api.listFolders 取得）；total 取不到（null/<=0）或 done 越界 → 半确定条（indeterminate=true），
// UI 退「已收 N 封」文案 + 滚动条。percent 恒在 [0,100]，determinate 时 = done/total*100。
export function wizardProgress(
  done: number,
  total: number | null,
): { indeterminate: boolean; percent: number } {
  if (typeof done !== "number" || !Number.isFinite(done) || done < 0) {
    return { indeterminate: true, percent: 0 };
  }
  if (typeof total !== "number" || !Number.isFinite(total) || total <= 0) {
    return { indeterminate: true, percent: 0 };
  }
  if (done > total) {
    // 事件与快照竞态（同步新建成服务器夹导致 total 过期）：不回退，钳满格。
    return { indeterminate: false, percent: 100 };
  }
  return { indeterminate: false, percent: Math.round((done / total) * 100) };
}
