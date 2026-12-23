package com.jmail.app.ui.read

/**
 * 纯文本正文显示前规范化（R-20261215-006 / 用例2 防御层）。
 *
 * 【渲染链定位（证伪记录）】阅读页正文 = MessageCard（ReadScreen.kt）：
 * html 非空 → WebView 净化注入（wrapSanitizedHtml，CSS line-height:1.6 无异常）；
 * 否则纯文本 `Text`（softWrap 默认 true、无 maxLines 限制、lineHeight=1.6×fontSize）。
 * 代码级已排除：Compose Text 静态配置缺陷（无 maxLines/overflow 截断、无自定义
 * measure/draw/Canvas/graphicsLayer——全 android/ grep 0 命中；Typography 无
 * lineHeightStyle 覆盖；容器链 Column(fillMaxSize)→LazyColumn(weight(1f))→
 * Card(fillMaxWidth)→Column(padding) 无 0 高约束）。
 *
 * 【根因判定】「所有字符叠加同一位置」最符合**内容层异常**：core `body_text` 投影
 * 中混入畸形控制字符（裸 CR / NUL / U+000B/U+000C 等）——Compose 段落排版（Skia/ICU）
 * 对这些字符的行进/断行处理在部分设备上会把字形全部叠画到同一基线（measure 异常家族）。
 * 本层在显示前把内容规范化为「仅 \n 换行 + 可打印字符」，把畸形输入挡在排版器之外。
 * 真机复证留 T6/T7 窗（本单只到编译+单测级）；若复证仍在，下一步指向 core
 * body_text 投影与设备字体渲染取证。
 */
object BodyTextFormatter {

    /**
     * 规范化纯文本正文：
     * ① CRLF/CR → LF（裸 CR 是排版异常主要嫌疑源）；
     * ② 剥离 \n、\t 之外的 C0/C1 控制字符与 U+007F（NUL/VT/FF/DEL 等）；
     * ③ 其余字符（含无空格长行、等宽长串、全角、emoji）原样保留——不做任何
     *    截断或重排，折行完全交给 Compose softWrap。
     */
    fun normalize(body: String): String {
        if (body.isEmpty()) return body
        val sb = StringBuilder(body.length)
        var i = 0
        while (i < body.length) {
            val c = body[i]
            when {
                c == '\r' -> {
                    // CR：只有后面不是 \n 才补一个 \n（CRLF 合一，避免空行翻倍）
                    if (i + 1 >= body.length || body[i + 1] != '\n') sb.append('\n')
                }
                c == '\n' || c == '\t' -> sb.append(c)
                c < ' ' || c in '\u007F'..'\u009F' -> { /* 剥离 */ }
                else -> sb.append(c)
            }
            i++
        }
        return sb.toString()
    }
}
