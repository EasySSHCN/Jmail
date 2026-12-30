package com.jmail.app.ui.nav

import java.io.File
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 0.8.25 账号拖拽排序：静态源码/资源断言（纯 JVM）。
 * 目的：四语 strings 键齐全、抽屉使用长按拖拽手势与语义属性、排序走 AccountOrder + repo 落盘。
 * 说明：仅做存在性断言，不替代真机手势验证（真机由 测试通道 另排）。
 */
class DrawerDragResourcesTest {

    private fun appDir(): File {
        val cwd = File(System.getProperty("user.dir") ?: ".")
        val candidates = listOf(cwd, File(cwd, "app"), File(cwd, "android/app"))
        return candidates.firstOrNull { File(it, "src/main/res/values/strings.xml").exists() }
            ?: error("app module dir not found from $cwd")
    }

    @Test
    fun fourLocalesContainAllDragStrings() {
        val keys = listOf(
            "drawer_account_position",
            "drawer_account_header_cd",
            "drawer_account_moving",
            "drawer_account_moved",
            "drawer_account_move_up",
            "drawer_account_move_down",
        )
        val locales = listOf("values", "values-zh-rTW", "values-en", "values-ko")
        val root = appDir()
        for (locale in locales) {
            val xml = File(root, "src/main/res/$locale/strings.xml").readText(Charsets.UTF_8)
            for (key in keys) {
                assertTrue("$locale 缺 string: $key", xml.contains("name=\"$key\""))
            }
        }
    }

    @Test
    fun drawerSourceUsesLongPressDragAndSemantics() {
        val src = File(appDir(), "src/main/kotlin/com/jmail/app/ui/nav/JmailDrawer.kt")
            .readText(Charsets.UTF_8)
        assertTrue(src.contains("detectDragGesturesAfterLongPress"))
        assertTrue(src.contains("AccountOrder.dropIndex"))
        assertTrue(src.contains("AccountOrder.move("))
        assertTrue(src.contains("repo.reorderAccounts(next)"))
        assertTrue(src.contains("contentDescription = headerCd"))
        assertTrue(src.contains("stateDescription = positionDesc"))
        assertTrue(src.contains("liveRegion = LiveRegionMode.Polite"))
        assertTrue(src.contains("drawer_account_header_cd"))
        // 账号组整体浮起：translationY + 阴影
        assertTrue(src.contains("translationY = dragOffsetY"))
        assertTrue(src.contains("shadowElevation"))
    }
}
