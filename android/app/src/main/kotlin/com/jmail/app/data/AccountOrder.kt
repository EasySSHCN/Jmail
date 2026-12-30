package com.jmail.app.data

/**
 * 账号抽屉顺序的纯逻辑（0.8.25；无 Android 依赖，可直接 JVM 单测）。
 *
 * 持久化形态：SharedPreferences `jmail_prefs` 的 `account_order_v1` 键，值为逗号分隔的
 * accountId（十进制 Long），如 "3,1,2"。选择字符串列表而非 JSON：零新依赖、单 String 值、
 * 解析天然容错（坏 token 忽略，重复去重）。
 *
 * 合并纪律（[merge]）：
 *  - 已保存顺序中仍存在的 id 按保存顺序在前；
 *  - 当前存在但未保存的 id（新账号 / 首次升级本功能）按当前顺序追加末尾；
 *  - 当前已不存在的 id（删除账号）丢弃，并在写回时清理。
 *
 * 该对象只做顺序计算，不读写磁盘；落盘由 [PrefsStore] 负责，接线由 [MailRepository] 负责。
 */
object AccountOrder {

    /** SharedPreferences key（PrefsStore 同名引用，报告口径以此为准）。 */
    const val STORAGE_KEY: String = "account_order_v1"

    private const val SEPARATOR = ","

    /** 编码为持久化字符串；去重保序。 */
    fun encode(ids: List<Long>): String = ids.distinct().joinToString(SEPARATOR)

    /** 解码持久化字符串；空白/坏 token/重复 id 容错。 */
    fun decode(raw: String?): List<Long> {
        if (raw.isNullOrBlank()) return emptyList()
        return raw.split(SEPARATOR)
            .mapNotNull { it.trim().toLongOrNull() }
            .distinct()
    }

    /**
     * 把保存顺序与当前账号合并：保存顺序（仅仍存在的）在前，新账号按当前顺序追加末尾，
     * 已删除 id 丢弃。返回值与 [currentIds] 的元素集合一致（不丢账号）。
     */
    fun merge(saved: List<Long>, currentIds: List<Long>): List<Long> {
        val current = currentIds.distinct()
        val currentSet = current.toSet()
        val ordered = ArrayList<Long>(current.size)
        val seen = HashSet<Long>()
        for (id in saved) {
            if (id in currentSet && seen.add(id)) ordered.add(id)
        }
        for (id in current) {
            if (seen.add(id)) ordered.add(id)
        }
        return ordered
    }

    /**
     * 用户拖动提交的顺序：以 [orderedIds] 为准，但只接受当前仍存在的账号；
     * 当前存在却未出现在 [orderedIds] 中的账号（并发新增等）追加末尾，不丢账号。
     */
    fun applyUserOrder(currentIds: List<Long>, orderedIds: List<Long>): List<Long> =
        merge(orderedIds, currentIds)

    /** 把 [id] 从当前位置移到 [toIndex]（0 基、目标位置的最终下标）；越界/不存在返回原顺序副本。 */
    fun moveId(order: List<Long>, id: Long, toIndex: Int): List<Long> {
        val from = order.indexOf(id)
        if (from < 0) return order.toList()
        return move(order, from, toIndex)
    }

    /** 把 [fromIndex] 的元素移到 [toIndex]（0 基、最终下标）；越界/原地返回原顺序副本。 */
    fun move(order: List<Long>, fromIndex: Int, toIndex: Int): List<Long> {
        if (fromIndex !in order.indices || toIndex !in order.indices) return order.toList()
        if (fromIndex == toIndex) return order.toList()
        val out = order.toMutableList()
        val item = out.removeAt(fromIndex)
        out.add(toIndex, item)
        return out
    }

    /** 删除账号后清理该 id。 */
    fun remove(order: List<Long>, id: Long): List<Long> = order.filter { it != id }

    /** 1 基位置；不存在返回 0（仅用于状态提示/无障碍播报）。 */
    fun positionOf(order: List<Long>, id: Long): Int = order.indexOf(id) + 1

    /**
     * 拖动落点判定：传入"除被拖项外的其他组中心点（按当前顺序）"与被拖组中心点，
     * 返回被拖项在最终顺序中的 0 基下标（= 中心点仍高于被拖组中心的其他组数量）。
     */
    fun dropIndex(otherCenters: List<Float>, draggedCenter: Float): Int =
        otherCenters.count { it < draggedCenter }
}
