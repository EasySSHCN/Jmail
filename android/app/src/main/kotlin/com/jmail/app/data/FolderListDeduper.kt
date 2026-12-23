package com.jmail.app.data

import uniffi.jmail_api.FolderRecord

/**
 * 侧栏文件夹列表去重（R-20261215-005 / 用例1）。
 *
 * 【现象】真机实测（2026-12-15 09:08-09:14）：抽屉里「已发送 / 垃圾邮件 / 已删除」各出现两次。
 *
 * 【根因】core 侧 `folder` 表按 (account_id, remote_name) upsert：账户建档时本地
 * `repair_default_folders` 建 protected 默认五夹（remote_name = "Sent Messages" /
 * "Deleted Messages" / "Junk"…）；同步 LIST 又会 upsert 服务器自报的同 special_use
 * 文件夹（remote_name = "Sent" / "Trash" / "Junk"…，is_protected=0）——两行 remote_name
 * 不同、special_use 相同，双双入库。core 的 `dedupe_special_use_folders` 因 P0 教训
 * 白名单收窄只合并 `archive`（jmail-store/src/dao.rs:857-882），sent/trash/junk 的
 * 双行不合并 → `listFolders` 返回重复条目 → 抽屉逐行渲染即重复。
 *
 * 【本修复层】android/ 侧在 folders 装配投影层去重（MailRepository 两个装载点共用）：
 * 同 (accountId, specialUse) 非空组只保留一行，保留优先级
 * isSynced DESC → isProtected DESC → id ASC（**已同步行优先**：远端拉取的消息都在
 * isSynced=1 的服务器自报夹里，保留空壳默认夹会隐藏用户已发送/已删除邮件；
 * 与 core archive 去重保留序 is_synced DESC → id 同向）。
 *
 * 【注记（core 侧根治，留待后续排期）】根治应扩 core `dedupe_special_use_folders`
 * 白名单至 sent/trash/junk 并以 merge_folders 的 is_protected 保险丝保「默认夹永不
 * 被吞」；本投影层去重会让被隐藏行的消息暂不可见（该行消息在下一次 core 根治后回归），
 * 属已知代价，记需求池回执。
 */
object FolderListDeduper {

    /**
     * 按 (accountId, specialUse≠null) 去重；specialUse 为 null 的普通文件夹不参与
     * （不同 remote_name 的普通夹是合法并存）。保持保留行的原相对顺序。
     */
    fun dedupe(folders: List<FolderRecord>): List<FolderRecord> {
        val keepByGroup = HashMap<Pair<Long, String>, FolderRecord>()
        val out = ArrayList<FolderRecord>(folders.size)
        for (f in folders) {
            val su = f.specialUse ?: run { out.add(f); continue }
            val key = f.accountId to su.name
            val current = keepByGroup[key]
            if (current == null || prefer(f, current)) {
                keepByGroup[key] = f
                // 保留行换人时，把旧保留行从输出里替换掉（保持原位置）
                if (current != null) {
                    val idx = out.indexOfFirst { it === current || it == current }
                    if (idx >= 0) out[idx] = f
                } else {
                    out.add(f)
                }
            }
            // 非 keep：直接丢弃（不进输出）
        }
        return out
    }

    /** 保留优先级：isSynced 优先 → isProtected 优先 → id 小者优先。 */
    private fun prefer(a: FolderRecord, b: FolderRecord): Boolean {
        if (a.isSynced != b.isSynced) return a.isSynced
        if (a.isProtected != b.isProtected) return a.isProtected
        return a.id < b.id
    }
}
