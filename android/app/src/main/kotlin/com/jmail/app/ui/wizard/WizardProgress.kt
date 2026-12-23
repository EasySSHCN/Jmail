package com.jmail.app.ui.wizard

/**
 * R-20261221-001 项目协调 16:37 补充指令：向导首同步进度条——确定性进度计算纯函数（三端同口径，
 * 与 Windows wizardProgress.ts / Harmony WizardProgress.ets 对齐）。
 * done = 已完成文件夹数（FolderSynced 逐夹计数），total = 账户文件夹总数（添加成功后
 * listFolders 取得；取不到 = [TOTAL_UNKNOWN]）→ 返回 null = 半确定条（UI 配「已收 N 封」文案）。
 * 确定 percent ∈ [0,100]，done 越界钳满格不回退（事件/快照竞态）。
 */
object WizardProgress {
    /** 总夹数未知（listFolders 失败/未取）：半确定条。 */
    const val TOTAL_UNKNOWN: Int = -1

    /** @return 确定态百分比（0..100）；null = 半确定（不确定条）。 */
    fun percent(done: Int, total: Int): Float? {
        if (done < 0) return null
        if (total <= 0) return null
        if (done > total) return 100f
        return done.toFloat() / total * 100f
    }
}
