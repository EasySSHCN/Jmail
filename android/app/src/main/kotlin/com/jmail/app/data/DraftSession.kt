package com.jmail.app.data

/**
 * 草稿保存决策（R-20261211-008 ①「同一封信堆 N 行」的纯逻辑核心）。
 *
 * 现状缺陷（审计确认）：撰写页 5s 防抖每次调 `saveDraft`，而 `save_draft` 是**纯 INSERT**，
 * 于是一封信写 3 分钟 = 一堆只差几行的重复草稿行（草稿箱看起来像刷屏）。
 *
 * 正确姿态（与 core `update_draft` 的设计对称）：
 * 1. **首次**保存 → `saveDraft` 拿到 draftId（一封信只有一次 INSERT）；
 * 2. **后续**每次保存 → `updateDraft(draftId, compose)` 覆盖同一行（subject/正文/收件人/scheduled/encrypt），
 *    归属（账户/身份/创建时间）不随编辑漂移；
 * 3. 若 core 的 `updateDraft` 绑定尚未就绪（见 [DraftBridge]），则**宁可跳过也不 INSERT** ——
 *    重复行是用户可见的脏数据，跳过只影响「首存之后的内容不再更新」，且诊断日志留痕；
 *    绑定再生后自动恢复 UPDATE 路径（无需改本函数）。
 *
 * 纯函数（无 Android / 无协程），JVM 单测直接覆盖 [decide]。
 */
object DraftSession {

    /** 本次保存应执行的动作。 */
    enum class Action {
        /** 正文/收件人/主题全空：不落库（防"打开撰写页就产生一条空草稿"）。 */
        SKIP_EMPTY,

        /** 首次保存：`saveDraft`（INSERT），返回值即后续 draftId。 */
        INSERT,

        /** 已有 draftId：`updateDraft(draftId, compose)`（UPDATE，不新增行）。 */
        UPDATE,

        /** 已有 draftId 但绑定未就绪：跳过（不 INSERT、不重复堆行），诊断留痕。 */
        SKIP_BINDING_PENDING,
    }

    /**
     * 决定本次草稿保存动作。
     *
     * @param currentDraftId 首存返回的草稿 id；< 1 视为「还没有草稿」
     * @param hasContent 是否有可保存内容（收件人/主题/正文任一非空）
     * @param updateSupported core `updateDraft` 门面绑定是否就绪
     */
    fun decide(currentDraftId: Long, hasContent: Boolean, updateSupported: Boolean): Action = when {
        !hasContent -> Action.SKIP_EMPTY
        currentDraftId < 1L -> Action.INSERT
        updateSupported -> Action.UPDATE
        else -> Action.SKIP_BINDING_PENDING
    }

    /** 是否有可保存内容（三要素任一非空；收件人按逗号/分号/空格切分后去空判断）。 */
    fun hasContent(to: String, subject: String, body: String): Boolean =
        to.split(',', ';', ' ', '\n').any { it.isNotBlank() } ||
            subject.isNotBlank() ||
            body.isNotBlank()
}
