package com.jmail.app.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 草稿 draftId 复用判定单测（R-20261211-008 ②：同一封信堆 N 行的根因）。
 *
 * 关键断言：
 * 1. 首次保存必须 INSERT（拿到 draftId）；
 * 2. 之后必须 UPDATE（绝不第二次 INSERT）；
 * 3. updateDraft 绑定未就绪时**跳过**（宁可这次不更新，也不新增重复行）；
 * 4. 空内容不落库（防打开撰写页就生成一条空草稿）。
 */
class DraftSessionTest {

    @Test
    fun firstSave_inserts() {
        assertEquals(
            DraftSession.Action.INSERT,
            DraftSession.decide(currentDraftId = -1L, hasContent = true, updateSupported = true),
        )
    }

    @Test
    fun secondSave_updatesSameRow() {
        assertEquals(
            DraftSession.Action.UPDATE,
            DraftSession.decide(currentDraftId = 42L, hasContent = true, updateSupported = true),
        )
    }

    @Test
    fun bindingPending_skipsInsteadOfDuplicating() {
        // 这是"不堆 N 行"的兜底：绑定未再生时宁可本次不保存
        assertEquals(
            DraftSession.Action.SKIP_BINDING_PENDING,
            DraftSession.decide(currentDraftId = 42L, hasContent = true, updateSupported = false),
        )
    }

    @Test
    fun bindingPending_stillAllowsFirstInsert() {
        // 首存走的是 core saveDraft（既有绑定），与 updateDraft 是否就绪无关
        assertEquals(
            DraftSession.Action.INSERT,
            DraftSession.decide(currentDraftId = 0L, hasContent = true, updateSupported = false),
        )
    }

    @Test
    fun emptyContent_neverPersists() {
        assertEquals(
            DraftSession.Action.SKIP_EMPTY,
            DraftSession.decide(currentDraftId = -1L, hasContent = false, updateSupported = true),
        )
        assertEquals(
            DraftSession.Action.SKIP_EMPTY,
            DraftSession.decide(currentDraftId = 42L, hasContent = false, updateSupported = true),
        )
    }

    @Test
    fun repeatedAutosave_neverProducesMoreThanOneInsert() {
        // 模拟 5s 防抖连打 10 次：只有第 1 次 INSERT，其余全 UPDATE
        var draftId = -1L
        var inserts = 0
        var updates = 0
        repeat(10) {
            when (DraftSession.decide(draftId, hasContent = true, updateSupported = true)) {
                DraftSession.Action.INSERT -> {
                    inserts++
                    draftId = 100L + inserts
                }
                DraftSession.Action.UPDATE -> updates++
                else -> Unit
            }
        }
        assertEquals(1, inserts)
        assertEquals(9, updates)
    }

    @Test
    fun hasContent_ignoresBlankRecipientSeparators() {
        assertFalse(DraftSession.hasContent("  ,;  ", "", "   "))
        assertTrue(DraftSession.hasContent("a@b.com", "", ""))
        assertTrue(DraftSession.hasContent("", "主题", ""))
        assertTrue(DraftSession.hasContent("", "", "正文"))
    }
}
