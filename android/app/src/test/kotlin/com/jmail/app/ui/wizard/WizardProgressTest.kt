package com.jmail.app.ui.wizard

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/**
 * R-20261221-001 项目协调 16:37 补充指令：向导首同步进度条——确定性进度纯函数单测
 * （逻辑层，无 Robolectric/Compose；口径与 Windows wizardProgress.ts / Harmony
 * WizardProgress.ets 三端对齐：total 未知→null 半确定；done 越界钳 100 不回退）。
 */
class WizardProgressTest {

    @Test
    fun determinatePercentInRange() {
        assertEquals(0f, WizardProgress.percent(0, 6)!!, 0.001f)
        assertEquals(50f, WizardProgress.percent(3, 6)!!, 0.001f)
        assertEquals(100f, WizardProgress.percent(6, 6)!!, 0.001f)
        // 连续值口径（UI width/fraction 直用，不取整；Windows 侧仅显示层 Math.round）
        assertEquals(33.3333f, WizardProgress.percent(1, 3)!!, 0.001f)
    }

    @Test
    fun unknownTotalYieldsIndeterminate() {
        assertNull(WizardProgress.percent(2, WizardProgress.TOTAL_UNKNOWN))
        assertNull(WizardProgress.percent(2, 0)) // 除零防护
        assertNull(WizardProgress.percent(2, -3))
    }

    @Test
    fun negativeDoneYieldsIndeterminate() {
        assertNull(WizardProgress.percent(-1, 6))
    }

    @Test
    fun doneBeyondTotalClampsToFullNeverRegresses() {
        // 事件与快照竞态（同步中新建服务器夹致 total 过期）：不回退、钳满格
        assertEquals(100f, WizardProgress.percent(8, 6)!!)
    }
}
