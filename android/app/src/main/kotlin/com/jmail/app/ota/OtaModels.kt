package com.jmail.app.ota

/** OTA 阶段（失败原因归属 + UI 文案映射用）。 */
enum class OtaStage { CHECK, DOWNLOAD, VERIFY, INSTALL }

/** 自动检查频率（设置项；默认 DAILY）。intervalMs = 0 表示“每次启动”，null 表示关闭。 */
enum class OtaAutoCheckMode(val intervalMs: Long?) {
    LAUNCH(0L),
    DAILY(24L * 60 * 60 * 1000),
    WEEKLY(7L * 24 * 60 * 60 * 1000),
    OFF(null);

    companion object {
        fun fromName(name: String?): OtaAutoCheckMode =
            entries.firstOrNull { it.name == name } ?: DAILY
    }
}

/** 失败码（与 i18n `ota_err_*` 一对一；不带任何明文 URL/凭据）。 */
object OtaError {
    const val NETWORK = "network"
    const val HTTP = "http"
    const val SIGNATURE = "signature"
    const val SIGNATURE_UNAVAILABLE = "signature_unavailable"
    const val MANIFEST = "manifest"
    const val DOMAIN = "manifest_domain"
    const val APP_ID = "app_id"
    const val URL = "url_not_allowed"
    const val DOWNLOAD = "download"
    const val SIZE = "size_mismatch"
    const val SHA = "sha_mismatch"
    const val APK_INFO = "apk_info"
    const val APK_PACKAGE = "apk_package"
    const val APK_VERSION = "apk_version"
    const val APK_SIGNATURE = "apk_signature"
    const val PERMISSION = "permission"
    const val INSTALLER = "installer"
    const val PRIVACY = "privacy_not_accepted"
}

open class OtaException(
    val code: String,
    val detail: String? = null,
    cause: Throwable? = null,
) : Exception(detail ?: code, cause)

class OtaHttpException(val status: Int) : OtaException(OtaError.HTTP, "HTTP $status")

/** 移动清单 android variant（§2.1 统一 schema）。 */
data class OtaVariant(
    val version: String,
    val versionCode: Long,
    val url: String,
    val sha256: String,
    val size: Long,
    val abi: String,
    val minSdk: Int,
    val channel: String,
    val minVersion: String?,
    val minVersionCode: Long?,
    val notes: String,
    val publishedAt: String?,
    val rolloutPercent: Int,
    val forced: Boolean,
)

data class OtaManifest(
    val schema: String,
    val purpose: String,
    val generatedAt: String?,
    val androidAppId: String,
    val channel: String,
    val variants: List<OtaVariant>,
)

/** 选中待安装的 variant；forced = 清单 variant.forced（可选字段；minVersion 不满足另走 ManualRequired）。 */
data class OtaCandidate(val variant: OtaVariant, val forced: Boolean)

/** 一次检查的最终判定（对齐 docs/ota-mobile-manifest.md §4）。 */
sealed interface OtaSelection {
    /** 无更新：没有更高 versionCode 的可用 variant。 */
    data object NoUpdate : OtaSelection

    /** 可应用内升级。 */
    data class Update(val candidate: OtaCandidate) : OtaSelection

    /** 新版本存在，但当前版本 < minVersion：阻断应用内升级，强制引导官网手动下载。 */
    data class ManualRequired(val variant: OtaVariant) : OtaSelection

    /** 新版本存在，但 rolloutPercent 未命中（分批推送）：提示暂无更新，不显示“已是最新”。 */
    data class Deferred(val variant: OtaVariant) : OtaSelection
}

/** 当前安装包身份（versionCode + 签名证书 SHA-256 集合）。 */
data class OtaInstalledInfo(
    val packageName: String,
    val versionName: String,
    val versionCode: Long,
    val certSha256: Set<String>,
)

data class OtaFailure(val stage: OtaStage, val code: String, val detail: String?)

/** 关于页「检查更新」状态机。 */
sealed interface OtaPhase {
    data object Idle : OtaPhase
    data object Checking : OtaPhase
    data class UpToDate(val versionName: String, val versionCode: Long, val checkedAt: Long) : OtaPhase
    data class Available(val candidate: OtaCandidate) : OtaPhase
    data class Downloading(val version: String, val downloaded: Long, val total: Long, val percent: Int) : OtaPhase
    data class Verifying(val version: String) : OtaPhase
    /** minVersion 阻断：强制引导官网手动下载（不可忽略）。 */
    data class ManualRequired(val variant: OtaVariant) : OtaPhase
    /** 灰度未命中：暂无可用更新（不是“已是最新”）。 */
    data class Deferred(val variant: OtaVariant) : OtaPhase
    data class WaitingPermission(val candidate: OtaCandidate, val apkPath: String) : OtaPhase
    data class AwaitingInstall(val candidate: OtaCandidate, val apkPath: String) : OtaPhase
    data class Failed(
        val stage: OtaStage,
        val code: String,
        val detail: String?,
        val candidate: OtaCandidate?,
    ) : OtaPhase
}

data class OtaUiState(
    val phase: OtaPhase = OtaPhase.Idle,
    val lastError: OtaFailure? = null,
)
