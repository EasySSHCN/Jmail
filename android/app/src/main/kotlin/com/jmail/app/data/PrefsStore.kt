package com.jmail.app.data

import android.content.Context
import android.content.res.Configuration
import android.os.LocaleList
import java.util.Locale

/**
 * 轻量偏好存取（docs/10 §5.1 手势开关起步；本波扩展为设置中心全量偏好面）。
 *
 * - 存储：SharedPreferences `jmail_prefs`（单进程、小体积、写少读多；DataStore 迁移留后续波）。
 * - 分层纪律：本文件只存**值**（枚举/布尔/整数），不引用 ui 包类型——`data → ui` 反依赖会踩
 *   项目工程规范 架构规范 2；UI 侧按 `name` 还原枚举（`JmailThemeMode.valueOf` 等）。
 * - 语言偏好：AppLanguage 五档，attachBaseContext 包装生效（四语波既有机制）。
 */
object PrefsStore {

    private const val FILE = "jmail_prefs"

    private const val KEY_LIST_GESTURES = "list_gestures_enabled"
    private const val KEY_APP_LANGUAGE = "app_language"
    private const val KEY_THEME_MODE = "theme_mode"
    private const val KEY_FONT_SCALE = "font_scale"
    private const val KEY_LIST_DENSITY = "list_density"
    private const val KEY_BLOCK_REMOTE_IMAGES = "block_remote_images"
    private const val KEY_NOTIFY_ENABLED = "notify_enabled"
    private const val KEY_NOTIFY_MUTED_ACCOUNTS = "notify_muted_accounts"
    private const val KEY_QUIET_ENABLED = "quiet_hours_enabled"
    private const val KEY_QUIET_START = "quiet_hours_start"
    private const val KEY_QUIET_END = "quiet_hours_end"
    private const val KEY_LOCK_PREVIEW = "notify_lock_preview"
    private const val KEY_SMART_NOTIFY_PRO = "notify_smart_pro"
    private const val KEY_APP_LOCK = "app_lock_enabled"
    private const val KEY_SECURE_SCREEN = "secure_screen_enabled"
    private const val KEY_REALTIME = "realtime_enabled"
    private const val KEY_SYNC_INTERVAL = "sync_interval_minutes"
    private const val KEY_PRIVACY_ACCEPTED = "privacy_accepted"
    private const val KEY_SYNC_WINDOW_DEFAULT = "sync_window_default"
    private const val KEY_SYNC_WINDOW_PREFIX = "sync_window_account_"

    /** 「全量」窗口语义值：core 只把 sync_window_days 记录为整数（jmail-sync 未参与裁剪判定），100 年即全量。 */
    const val SYNC_WINDOW_ALL: Long = 36500L

    private fun prefs(context: Context) =
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE)

    // ===== 语言（四语波既有） =====

    /**
     * 语言偏好值域（值与 SettingsScreen 单选一致；资源目录 values-zh-rTW ↔ zh-TW）。
     * 序列化契约：以枚举 name 存取（新档位追加 name 不变即零迁移）；
     * tag 供 Locale.forLanguageTag 解析包装 Locale。
     */
    enum class AppLanguage(val tag: String) {
        SYSTEM("system"),
        ZH_CN("zh-CN"),
        ZH_TW("zh-TW"),
        EN("en"),
        KO("ko"),
    }

    fun appLanguage(context: Context): AppLanguage =
        prefs(context).getString(KEY_APP_LANGUAGE, AppLanguage.SYSTEM.name)
            ?.let { stored -> AppLanguage.entries.firstOrNull { it.name == stored } }
            ?: AppLanguage.SYSTEM

    fun setAppLanguage(context: Context, value: AppLanguage) {
        prefs(context).edit().putString(KEY_APP_LANGUAGE, value.name).apply()
    }

    /**
     * 按语言偏好包装 Context（纯 ComponentActivity 方案，零新依赖、无 AppCompat）：
     * SYSTEM 原样返回；否则 configuration.setLocales + createConfigurationContext。
     * MainActivity.attachBaseContext 调用；切换后 Activity.recreate() 即时生效。
     * zh-TW 用 "zh-TW" tag：Locale.forLanguageTag("zh-TW") 产出 Locale(zh, TW)，
     * 按 language+region 命中 values-zh-rTW（getScript 为空，非 Hant 脚本命中）。
     */
    fun wrapLocale(context: Context): Context {
        val lang = appLanguage(context)
        if (lang == AppLanguage.SYSTEM) return context
        val locale = Locale.forLanguageTag(lang.tag)
        val config = Configuration(context.resources.configuration)
        config.setLocales(LocaleList(locale))
        return context.createConfigurationContext(config)
    }

    // ===== 列表手势（docs/10 §5.1，默认开） =====

    fun gesturesEnabled(context: Context): Boolean =
        prefs(context).getBoolean(KEY_LIST_GESTURES, true)

    fun setGesturesEnabled(context: Context, value: Boolean) {
        prefs(context).edit().putBoolean(KEY_LIST_GESTURES, value).apply()
    }

    // ===== 外观（docs/10 §9：主题三态 + 字号 + 列表密度，全部持久化） =====

    /** 主题三态（值 = JmailThemeMode 的 name；UI 侧 valueOf 还原，默认跟随系统）。 */
    fun themeModeName(context: Context): String =
        prefs(context).getString(KEY_THEME_MODE, "SYSTEM") ?: "SYSTEM"

    fun setThemeModeName(context: Context, name: String) {
        prefs(context).edit().putString(KEY_THEME_MODE, name).apply()
    }

    /** 正文字号三档（spscale；系统 fontScale 之上再乘本系数）。 */
    enum class FontScale(val factor: Float) { SMALL(0.9f), NORMAL(1.0f), LARGE(1.15f) }

    fun fontScale(context: Context): FontScale =
        prefs(context).getString(KEY_FONT_SCALE, FontScale.NORMAL.name)
            ?.let { stored -> FontScale.entries.firstOrNull { it.name == stored } }
            ?: FontScale.NORMAL

    fun setFontScale(context: Context, value: FontScale) {
        prefs(context).edit().putString(KEY_FONT_SCALE, value.name).apply()
    }

    /** 列表密度两档（紧凑 = 72dp 行高 0.85 倍，docs/10 §13 风险 10 的「紧凑列表」开关）。 */
    enum class ListDensity(val rowFactor: Float) { COMFORTABLE(1.0f), COMPACT(0.85f) }

    fun listDensity(context: Context): ListDensity =
        prefs(context).getString(KEY_LIST_DENSITY, ListDensity.COMFORTABLE.name)
            ?.let { stored -> ListDensity.entries.firstOrNull { it.name == stored } }
            ?: ListDensity.COMFORTABLE

    fun setListDensity(context: Context, value: ListDensity) {
        prefs(context).edit().putString(KEY_LIST_DENSITY, value.name).apply()
    }

    // ===== 阅读页图片策略（docs/10 UC-11：远程图片默认关） =====

    fun blockRemoteImages(context: Context): Boolean =
        prefs(context).getBoolean(KEY_BLOCK_REMOTE_IMAGES, true)

    fun setBlockRemoteImages(context: Context, value: Boolean) {
        prefs(context).edit().putBoolean(KEY_BLOCK_REMOTE_IMAGES, value).apply()
    }

    // ===== 通知（05 §6） =====

    fun notificationsEnabled(context: Context): Boolean =
        prefs(context).getBoolean(KEY_NOTIFY_ENABLED, true)

    fun setNotificationsEnabled(context: Context, value: Boolean) {
        prefs(context).edit().putBoolean(KEY_NOTIFY_ENABLED, value).apply()
    }

    fun mutedAccountIds(context: Context): Set<Long> =
        prefs(context).getStringSet(KEY_NOTIFY_MUTED_ACCOUNTS, emptySet())
            ?.mapNotNull { it.toLongOrNull() }
            ?.toSet()
            ?: emptySet()

    fun setAccountMuted(context: Context, accountId: Long, muted: Boolean) {
        val next = mutedAccountIds(context).toMutableSet()
        if (muted) next.add(accountId) else next.remove(accountId)
        prefs(context).edit()
            .putStringSet(KEY_NOTIFY_MUTED_ACCOUNTS, next.map { it.toString() }.toSet())
            .apply()
    }

    fun quietHoursEnabled(context: Context): Boolean =
        prefs(context).getBoolean(KEY_QUIET_ENABLED, false)

    fun setQuietHoursEnabled(context: Context, value: Boolean) {
        prefs(context).edit().putBoolean(KEY_QUIET_ENABLED, value).apply()
    }

    /** 免打扰起始（当日分钟数；默认 22:00）。 */
    fun quietStartMinute(context: Context): Int = prefs(context).getInt(KEY_QUIET_START, 22 * 60)

    /** 免打扰结束（当日分钟数；默认 08:00）。 */
    fun quietEndMinute(context: Context): Int = prefs(context).getInt(KEY_QUIET_END, 8 * 60)

    fun setQuietHours(context: Context, startMinute: Int, endMinute: Int) {
        prefs(context).edit()
            .putInt(KEY_QUIET_START, startMinute)
            .putInt(KEY_QUIET_END, endMinute)
            .apply()
    }

    /** 锁屏预览（05 §6：关闭时用 PublicVersion 只显示「新邮件 N 封」）。 */
    fun lockScreenPreview(context: Context): Boolean =
        prefs(context).getBoolean(KEY_LOCK_PREVIEW, false)

    fun setLockScreenPreview(context: Context, value: Boolean) {
        prefs(context).edit().putBoolean(KEY_LOCK_PREVIEW, value).apply()
    }

    /** 智能通知（Pro 占位，默认关；仅存标记，规则判定由 core 后续波次提供）。 */
    fun smartNotifyPro(context: Context): Boolean =
        prefs(context).getBoolean(KEY_SMART_NOTIFY_PRO, false)

    fun setSmartNotifyPro(context: Context, value: Boolean) {
        prefs(context).edit().putBoolean(KEY_SMART_NOTIFY_PRO, value).apply()
    }

    // ===== 安全（05 §6 应用锁 + FLAG_SECURE 可选） =====

    fun appLockEnabled(context: Context): Boolean =
        prefs(context).getBoolean(KEY_APP_LOCK, false)

    fun setAppLockEnabled(context: Context, value: Boolean) {
        prefs(context).edit().putBoolean(KEY_APP_LOCK, value).apply()
    }

    fun secureScreenEnabled(context: Context): Boolean =
        prefs(context).getBoolean(KEY_SECURE_SCREEN, false)

    fun setSecureScreenEnabled(context: Context, value: Boolean) {
        prefs(context).edit().putBoolean(KEY_SECURE_SCREEN, value).apply()
    }

    // ===== 后台收信（05 §5） =====

    /** 实时收信（前台服务 IDLE）开关；默认开（05 §5.2），实际启停受通知权限/系统限制约束。 */
    fun realtimeEnabled(context: Context): Boolean =
        prefs(context).getBoolean(KEY_REALTIME, true)

    fun setRealtimeEnabled(context: Context, value: Boolean) {
        prefs(context).edit().putBoolean(KEY_REALTIME, value).apply()
    }

    /** WorkManager 周期（15/30/60 分钟，05 §5.1 默认 15）。 */
    fun syncIntervalMinutes(context: Context): Int =
        prefs(context).getInt(KEY_SYNC_INTERVAL, 15)

    fun setSyncIntervalMinutes(context: Context, minutes: Int) {
        prefs(context).edit().putInt(KEY_SYNC_INTERVAL, minutes.coerceIn(15, 60)).apply()
    }

    // ===== 隐私同意（05 §5.3/§7.3：同意前零联网/零权限申请） =====

    fun privacyAccepted(context: Context): Boolean =
        prefs(context).getBoolean(KEY_PRIVACY_ACCEPTED, false)

    fun setPrivacyAccepted(context: Context, value: Boolean) {
        prefs(context).edit().putBoolean(KEY_PRIVACY_ACCEPTED, value).apply()
    }

    // ===== 会话聚合开关（相关改进 · 0.8.22） =====

    private const val KEY_THREAD_GROUP = "thread_group_enabled"

    /**
     * 会话线程聚合开关（项目负责人 终裁口径）：**默认 false = 逐封平铺**（每封邮件独立一行，
     * 同主题同人也分列）；true = 会话聚合（同主题往来邮件归并一个会话条目，原行为）。
     * 区别于账户层「聚合收件箱 vs 逐账户视图」口径。生效于下次列表加载。
     */
    fun threadGroupEnabled(context: Context): Boolean =
        prefs(context).getBoolean(KEY_THREAD_GROUP, false)

    fun setThreadGroupEnabled(context: Context, value: Boolean) {
        prefs(context).edit().putBoolean(KEY_THREAD_GROUP, value).apply()
    }

    // ===== 首同步窗口（30/90/全量；向导选择 + 账户设置可改） =====

    /** 向导默认首同步窗口（天）；[SYNC_WINDOW_ALL] = 全量。 */
    fun defaultSyncWindowDays(context: Context): Long =
        prefs(context).getLong(KEY_SYNC_WINDOW_DEFAULT, 30L)

    fun setDefaultSyncWindowDays(context: Context, days: Long) {
        prefs(context).edit().putLong(KEY_SYNC_WINDOW_DEFAULT, days).apply()
    }

    /**
     * 账户级首同步窗口（天）。core 的 AccountConfig.syncWindowDays 只在 addAccount 时落库
     * （无 update_account 门面 → 见交付报告 core 缺口），故账户级值先落本地偏好，
     * 供「账户设置」展示与下次重建账户/首次同步口径一致。
     */
    fun syncWindowDays(context: Context, accountId: Long): Long =
        prefs(context).getLong(KEY_SYNC_WINDOW_PREFIX + accountId, defaultSyncWindowDays(context))

    fun setSyncWindowDays(context: Context, accountId: Long, days: Long) {
        prefs(context).edit().putLong(KEY_SYNC_WINDOW_PREFIX + accountId, days).apply()
    }

    // ===== 账号抽屉顺序（0.8.25：长按拖拽排序） =====

    /** 账号顺序 key：`account_order_v1`，值为逗号分隔的 accountId（见 [AccountOrder]）。 */
    private const val KEY_ACCOUNT_ORDER = AccountOrder.STORAGE_KEY

    /** 读取已保存的账号顺序（无记录/脏数据容错为空列表；空列表 = 使用 core 返回顺序）。 */
    fun accountOrder(context: Context): List<Long> =
        AccountOrder.decode(prefs(context).getString(KEY_ACCOUNT_ORDER, null))

    /** 整体写回账号顺序（拖动落定 / 刷新合并回写共用）。 */
    fun setAccountOrder(context: Context, ids: List<Long>) {
        prefs(context).edit().putString(KEY_ACCOUNT_ORDER, AccountOrder.encode(ids)).apply()
    }

    /** 删除账号时从持久化顺序中清理该 id（refreshAll 的合并清理是另一道保险）。 */
    fun removeAccountFromOrder(context: Context, accountId: Long) {
        val current = accountOrder(context)
        val next = AccountOrder.remove(current, accountId)
        if (next != current) setAccountOrder(context, next)
    }

    // ===== OTA（0.8.20 开发阶段：应用内更新） =====

    private const val KEY_OTA_AUTO_CHECK = "ota_auto_check_mode"
    private const val KEY_OTA_BETA = "ota_beta_channel"
    private const val KEY_OTA_INSTALL_ID = "ota_install_id"
    private const val KEY_OTA_LAST_SUCCESS_AT = "ota_last_success_at"
    private const val KEY_OTA_FAIL_COUNT = "ota_fail_count"
    private const val KEY_OTA_NEXT_ALLOWED_AT = "ota_next_allowed_at"
    private const val KEY_OTA_IGNORED_VC = "ota_ignored_version_code"
    private const val KEY_OTA_PENDING = "ota_pending_update"

    /** 自动检查频率名（OtaAutoCheckMode.name；默认 DAILY = 每天一次）。 */
    fun otaAutoCheckModeName(context: Context): String =
        prefs(context).getString(KEY_OTA_AUTO_CHECK, "DAILY") ?: "DAILY"

    fun setOtaAutoCheckModeName(context: Context, name: String) {
        prefs(context).edit().putString(KEY_OTA_AUTO_CHECK, name).apply()
    }

    /** Beta 渠道开关（默认关；开启后优先取 manifest-beta.json / channel=beta）。 */
    fun otaBetaChannel(context: Context): Boolean =
        prefs(context).getBoolean(KEY_OTA_BETA, false)

    fun setOtaBetaChannel(context: Context, value: Boolean) {
        prefs(context).edit().putBoolean(KEY_OTA_BETA, value).apply()
    }

    /**
     * 安装 ID：首次调用时本地随机生成（UUID）并持久化，仅用于 rolloutPercent 灰度取桶；
     * 不上传、不采集任何设备号。
     */
    fun otaInstallId(context: Context): String {
        val p = prefs(context)
        val existing = p.getString(KEY_OTA_INSTALL_ID, null)
        if (!existing.isNullOrBlank()) return existing
        val generated = java.util.UUID.randomUUID().toString()
        p.edit().putString(KEY_OTA_INSTALL_ID, generated).apply()
        return generated
    }

    fun otaLastSuccessAt(context: Context): Long =
        prefs(context).getLong(KEY_OTA_LAST_SUCCESS_AT, 0L)

    fun setOtaLastSuccessAt(context: Context, value: Long) {
        prefs(context).edit().putLong(KEY_OTA_LAST_SUCCESS_AT, value).apply()
    }

    fun otaFailCount(context: Context): Int = prefs(context).getInt(KEY_OTA_FAIL_COUNT, 0)

    fun setOtaFailCount(context: Context, value: Int) {
        prefs(context).edit().putInt(KEY_OTA_FAIL_COUNT, value).apply()
    }

    fun otaNextAllowedAt(context: Context): Long =
        prefs(context).getLong(KEY_OTA_NEXT_ALLOWED_AT, 0L)

    fun setOtaNextAllowedAt(context: Context, value: Long) {
        prefs(context).edit().putLong(KEY_OTA_NEXT_ALLOWED_AT, value).apply()
    }

    fun otaIgnoredVersionCode(context: Context): Long =
        prefs(context).getLong(KEY_OTA_IGNORED_VC, 0L)

    fun setOtaIgnoredVersionCode(context: Context, value: Long) {
        prefs(context).edit().putLong(KEY_OTA_IGNORED_VC, value).apply()
    }

    fun otaPendingJson(context: Context): String? =
        prefs(context).getString(KEY_OTA_PENDING, null)

    fun setOtaPendingJson(context: Context, json: String?) {
        val e = prefs(context).edit()
        if (json == null) e.remove(KEY_OTA_PENDING) else e.putString(KEY_OTA_PENDING, json)
        e.apply()
    }
}
