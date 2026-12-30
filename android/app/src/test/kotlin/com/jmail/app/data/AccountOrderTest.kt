package com.jmail.app.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 0.8.25 账号列表拖拽排序：顺序纯逻辑回归（纯 JVM，无 Android/Robolectric 依赖）。
 * 覆盖：编码/解码容错、保存顺序合并、新账号追加末尾、删除清理、移动（上/下/越界）、
 * 用户提交序与落点判定。
 */
class AccountOrderTest {

    @Test
    fun encodeDecode_roundTrip() {
        val ids = listOf(3L, 1L, 2L)
        assertEquals("3,1,2", AccountOrder.encode(ids))
        assertEquals(ids, AccountOrder.decode("3,1,2"))
    }

    @Test
    fun encodeDecode_blankAndMalformedAreTolerated() {
        assertEquals(emptyList<Long>(), AccountOrder.decode(null))
        assertEquals(emptyList<Long>(), AccountOrder.decode("   "))
        // 坏 token 忽略；重复 id 保序去重；允许 token 两侧空白
        assertEquals(listOf(2L, 5L), AccountOrder.decode("2, x, 5, 2, ,"))
        assertEquals(listOf(2L, 5L), AccountOrder.decode(" 2 , 5 "))
        assertEquals("3,1,2", AccountOrder.encode(listOf(3L, 1L, 2L, 3L, 1L)))
    }

    @Test
    fun merge_keepsSavedOrder_appendsNewAccountsAtEnd() {
        // core 返回 [1,2,3,4]，保存顺序 [3,1]：旧账号按保存顺序在前，新账号 2/4 按当前顺序追加末尾
        val merged = AccountOrder.merge(saved = listOf(3L, 1L), currentIds = listOf(1L, 2L, 3L, 4L))
        assertEquals(listOf(3L, 1L, 2L, 4L), merged)
    }

    @Test
    fun merge_dropsDeletedAccounts() {
        // 保存里有 9（已删除），当前 [1,2,3] → 9 被清理，顺序保留
        val merged = AccountOrder.merge(saved = listOf(9L, 3L, 1L), currentIds = listOf(1L, 2L, 3L))
        assertEquals(listOf(3L, 1L, 2L), merged)
    }

    @Test
    fun merge_emptySaved_keepsCoreOrder() {
        assertEquals(listOf(1L, 2L, 3L), AccountOrder.merge(emptyList(), listOf(1L, 2L, 3L)))
        assertEquals(emptyList<Long>(), AccountOrder.merge(listOf(1L, 2L), emptyList()))
    }

    @Test
    fun merge_outputAlwaysEqualsCurrentSet() {
        val current = listOf(5L, 6L, 7L)
        val saved = listOf(7L, 99L, 7L, 5L)
        val merged = AccountOrder.merge(saved, current)
        assertEquals(current.toSet(), merged.toSet())
        assertEquals(current.size, merged.size)
    }

    @Test
    fun applyUserOrder_ignoresUnknownIds_andAppendsMissingCurrentAccounts() {
        // 并发新增的 4 不在用户提交序里 → 追加末尾不丢；未知 99 丢弃
        val next = AccountOrder.applyUserOrder(
            currentIds = listOf(1L, 2L, 3L, 4L),
            orderedIds = listOf(3L, 99L, 1L),
        )
        assertEquals(listOf(3L, 1L, 2L, 4L), next)
    }

    @Test
    fun move_upDownAndToEdges() {
        val order = listOf(1L, 2L, 3L, 4L)
        assertEquals(listOf(2L, 1L, 3L, 4L), AccountOrder.move(order, 1, 0))
        assertEquals(listOf(1L, 3L, 4L, 2L), AccountOrder.move(order, 1, 3))
        assertEquals(listOf(4L, 1L, 2L, 3L), AccountOrder.move(order, 3, 0))
        assertEquals(listOf(2L, 3L, 1L, 4L), AccountOrder.moveId(order, 1L, 2))
    }

    @Test
    fun move_noopOrOutOfRange_returnsSameOrderCopy() {
        val order = listOf(1L, 2L, 3L)
        assertEquals(order, AccountOrder.move(order, 1, 1))
        assertEquals(order, AccountOrder.move(order, -1, 0))
        assertEquals(order, AccountOrder.move(order, 0, 3))
        assertEquals(order, AccountOrder.moveId(order, 42L, 0))
        assertNotEquals(order, AccountOrder.move(order, 0, 1))
        // 返回副本：修改不影响入参
        val moved = AccountOrder.move(order, 0, 1)
        assertTrue(order == listOf(1L, 2L, 3L))
        assertEquals(listOf(2L, 1L, 3L), moved)
    }

    @Test
    fun remove_cleansDeletedId() {
        assertEquals(listOf(1L, 3L), AccountOrder.remove(listOf(1L, 2L, 3L), 2L))
        assertEquals(listOf(1L, 3L), AccountOrder.remove(listOf(1L, 3L), 2L))
        // 清理后再合并：顺序稳定
        val cleaned = AccountOrder.remove(listOf(3L, 2L, 1L), 2L)
        assertEquals(listOf(3L, 1L), AccountOrder.merge(cleaned, listOf(1L, 3L)))
    }

    @Test
    fun dropIndex_usesOtherCenters() {
        // 其他组中心点（按当前顺序）：A 中心 50、B 中心 150、C 中心 250
        val centers = listOf(50f, 150f, 250f)
        assertEquals(0, AccountOrder.dropIndex(centers, 10f))    // 拖到最上
        assertEquals(1, AccountOrder.dropIndex(centers, 100f))   // A 下、B 上
        assertEquals(2, AccountOrder.dropIndex(centers, 200f))   // B 下、C 上
        assertEquals(3, AccountOrder.dropIndex(centers, 400f))   // 拖到最下
        assertEquals(0, AccountOrder.dropIndex(emptyList(), 0f))
    }

    @Test
    fun dropThenMoveEndToEnd() {
        // 场景：顺序 [1,2,3]，拖 3 到最上（中心点高于 1），落点索引 -> move -> 新顺序
        val order = listOf(1L, 2L, 3L)
        val others = listOf(1L, 2L).map { it * 100f } // 中心 100、200
        val draggedCenter = 50f
        val target = AccountOrder.dropIndex(others, draggedCenter)
        assertEquals(0, target)
        assertEquals(listOf(3L, 1L, 2L), AccountOrder.move(order, order.indexOf(3L), target))
    }

    @Test
    fun positionOf_isOneBased() {
        val order = listOf(3L, 1L, 2L)
        assertEquals(1, AccountOrder.positionOf(order, 3L))
        assertEquals(3, AccountOrder.positionOf(order, 2L))
        assertEquals(0, AccountOrder.positionOf(order, 99L))
    }

    @Test
    fun storageKey_contract() {
        assertEquals("account_order_v1", AccountOrder.STORAGE_KEY)
    }
}
