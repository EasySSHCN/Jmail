/**
 * R-20261221-001 项目协调 16:37 补充指令：向导首同步进度条——确定性进度计算纯函数
 * （三端同口径，与 Windows wizardProgress.ts / Android WizardProgress.kt 对齐）。
 * done = 已完成文件夹数（FolderSynced 逐夹计数），total = 账户文件夹总数
 * （添加成功后 JmailRepository.listFolders 取得；取不到 <= 0）→ indeterminate=true
 * = 半确定指示（UI 配「已收 N 封」文案 + LoadingProgress）；确定态 percent ∈ [0,100]，
 * done 越界钳满格不回退（事件/快照竞态）。
 */
export interface WizardProgressView {
  indeterminate: boolean;
  percent: number;
}

export function wizardProgress(done: number, total: number): WizardProgressView {
  if (done < 0 || total <= 0) {
    return { indeterminate: true, percent: 0 };
  }
  if (done > total) {
    return { indeterminate: false, percent: 100 };
  }
  return { indeterminate: false, percent: Math.round(done / total * 100) };
}
