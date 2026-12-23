package com.jmail.app.ota

import java.io.File
import java.net.URI
import java.security.MessageDigest

/**
 * OTA 纯逻辑（零 Android / 零 org.json 依赖，JVM 单测直接覆盖）：
 * 版本比较/防降级、ABI 选择、minVersion/forced、rolloutPercent 取桶、清单域校验、
 * 下载 URL 白名单、APK 身份校验。
 */
object OtaLogic {

    /** 移动 OTA 清单验签公钥（32 字节 raw Ed25519，hex；与 Windows minisign 同钥，评审结论③）。 */
    const val OTA_PUBKEY_HEX =
        "dff324bb833ef04f2d015bc9bdf2631d3ddeaef3b038ca537e27cf08bfc48a87"

    /** 0.8.20 起 release 签名证书 SHA-256（OTA 评审结论①；build.gradle 同值，用于 release 安装包二次断言）。 */
    const val RELEASE_CERT_SHA256 =
        "613272222baff00b5d555240d8fd9a2fe8ba71bb1d32052e961497c9024a7be0"

    /** 应用实际分发的 ABI（build.gradle.kts splits：release 仅这两个）。 */
    val OTA_ABIS = listOf("arm64-v8a", "armeabi-v7a")

    private val SHA256_REGEX = Regex("^[0-9a-f]{64}$")

    private val ALLOWED_HOSTS = setOf("jmail.cn", "www.jmail.cn", "jmail.vip", "www.jmail.vip")

    // ===== 语义版本 =====

    /** 语义版本比较：> 0 表示 a 新于 b；忽略 -cn/-global 后缀；非数字段按 0。 */
    fun compareVersions(a: String, b: String): Int {
        fun parts(s: String): List<Int> =
            s.substringBefore("-").split('.').map { it.toIntOrNull() ?: 0 }
        val pa = parts(a)
        val pb = parts(b)
        val size = maxOf(pa.size, pb.size)
        for (i in 0 until size) {
            val x = pa.getOrElse(i) { 0 }
            val y = pb.getOrElse(i) { 0 }
            if (x != y) return x.compareTo(y)
        }
        return 0
    }

    /** 防降级：目标 versionCode 必须严格大于当前。 */
    fun versionCodeIsUpgrade(current: Long, target: Long): Boolean = target > current

    /**
     * minVersion 门槛（docs/ota-mobile-manifest.md §3.2/§4）：当前版本 ≥ minVersion（缺省视为不限制）
     * 才允许直接应用内升级；不满足 → 阻断应用内升级并引导官网手动下载。
     */
    fun meetsMinVersion(variant: OtaVariant, currentVersionName: String, currentVersionCode: Long): Boolean {
        val minV = variant.minVersion
        if (!minV.isNullOrBlank() && compareVersions(currentVersionName, minV) < 0) return false
        val minC = variant.minVersionCode
        if (minC != null && minC > 0L && currentVersionCode < minC) return false
        return true
    }

    /** release 安装包证书断言：非 debug 构建必须恰为 release 证书 61327222…。 */
    fun releaseCertOk(certs: Set<String>, debugBuild: Boolean): Boolean =
        debugBuild || certs == setOf(RELEASE_CERT_SHA256)

    /** 失败退避：1h → 6h → 24h（封顶）。 */
    fun failureBackoffMs(failCount: Int): Long {
        val hour = 60L * 60 * 1000
        return when {
            failCount <= 1 -> hour
            failCount == 2 -> 6 * hour
            else -> 24 * hour
        }
    }

    // ===== 灰度取桶 =====

    /** 安装 ID 哈希取桶：SHA-256(installId) 前 4 字节大端 mod 100 → [0, 99]。 */
    fun rolloutBucket(installId: String): Int {
        val d = MessageDigest.getInstance("SHA-256").digest(installId.toByteArray(Charsets.UTF_8))
        val v = ((d[0].toLong() and 0xFF) shl 24) or
            ((d[1].toLong() and 0xFF) shl 16) or
            ((d[2].toLong() and 0xFF) shl 8) or
            (d[3].toLong() and 0xFF)
        return (v % 100L).toInt()
    }

    fun inRollout(installId: String, rolloutPercent: Int): Boolean {
        if (rolloutPercent >= 100) return true
        if (rolloutPercent <= 0) return false
        return rolloutBucket(installId) < rolloutPercent
    }

    // ===== 渠道 / ABI =====

    fun channelAllows(variantChannel: String, betaChannel: Boolean): Boolean {
        val c = variantChannel.trim().lowercase()
        return if (betaChannel) c == "beta" || c == "stable" || c.isEmpty()
        else c == "stable" || c.isEmpty()
    }

    /** 设备 ABI 列表 → 本应用可用的 ABI（保留设备优先级，仅 arm64-v8a/armeabi-v7a）。 */
    fun supportedAbis(deviceAbis: List<String>): List<String> = deviceAbis.filter { it in OTA_ABIS }

    /**
     * 完整判定（docs/ota-mobile-manifest.md §4 顺序）：
     * 设备 ABI 优先级（arm64-v8a → armeabi-v7a）→ 渠道 → minSdk → versionCode 严格递增
     * → 取最高 versionCode → minVersion 门槛（不满足 ⇒ ManualRequired 官网手动下载）
     * → rolloutPercent 灰度（未命中 ⇒ Deferred，不显示“已是最新”）
     * → 非强制版本被用户忽略 ⇒ NoUpdate；否则 Update。
     */
    fun select(
        variants: List<OtaVariant>,
        deviceAbis: List<String>,
        currentVersionCode: Long,
        currentVersionName: String,
        sdkInt: Int,
        betaChannel: Boolean,
        installId: String,
        ignoredVersionCode: Long = 0L,
    ): OtaSelection {
        for (abi in supportedAbis(deviceAbis)) {
            val eligible = variants
                .filter { it.abi == abi }
                .filter { channelAllows(it.channel, betaChannel) }
                .filter { versionCodeIsUpgrade(currentVersionCode, it.versionCode) }
                .filter { it.minSdk <= sdkInt }
                .sortedByDescending { it.versionCode }
            if (eligible.isEmpty()) continue
            val top = eligible.first()
            if (!meetsMinVersion(top, currentVersionName, currentVersionCode)) {
                return OtaSelection.ManualRequired(top)
            }
            if (!inRollout(installId, top.rolloutPercent)) {
                return OtaSelection.Deferred(top)
            }
            if (!top.forced && top.versionCode == ignoredVersionCode) {
                return OtaSelection.NoUpdate
            }
            return OtaSelection.Update(OtaCandidate(top, top.forced))
        }
        return OtaSelection.NoUpdate
    }

    /** 兼容便捷入口：仅返回“可应用内安装”的候选（ManualRequired/Deferred/NoUpdate → null）。 */
    fun chooseVariant(
        variants: List<OtaVariant>,
        deviceAbis: List<String>,
        currentVersionCode: Long,
        currentVersionName: String,
        sdkInt: Int,
        betaChannel: Boolean,
        installId: String,
        ignoredVersionCode: Long = 0L,
    ): OtaCandidate? = (
        select(
            variants, deviceAbis, currentVersionCode, currentVersionName, sdkInt,
            betaChannel, installId, ignoredVersionCode,
        ) as? OtaSelection.Update
        )?.candidate

    // ===== 清单域 / appId =====

    /**
     * 防与 Windows latest.json 混用：必须有 platforms.android，且 purpose 带 mobile，
     * 同时 mobile 域存在或 schema 带 mobile。
     */
    fun manifestDomainOk(
        schema: String,
        purpose: String,
        hasMobileField: Boolean,
        hasPlatformsAndroid: Boolean,
    ): Boolean {
        if (!hasPlatformsAndroid) return false
        if (!purpose.contains("mobile", ignoreCase = true)) return false
        return hasMobileField || schema.contains("mobile", ignoreCase = true)
    }

    /** 清单 appId 与当前包名匹配（debug 构建包名带 .debug 后缀，容忍其基名）。 */
    fun appIdMatches(manifestAppId: String, installedPackage: String): Boolean {
        if (manifestAppId.isBlank()) return false
        val base = installedPackage.removeSuffix(".debug")
        return manifestAppId == installedPackage || manifestAppId == base
    }

    // ===== URL 白名单 =====

    /**
     * 下载地址白名单：release 仅 https + jmail.cn/jmail.vip；debug 构建允许 http/https
     * （供本地清单联调；APK 签名/证书校验始终执行）。
     */
    fun isAllowedDownloadUrl(url: String, debug: Boolean = false): Boolean {
        val uri = runCatching { URI(url) }.getOrNull() ?: return false
        val scheme = uri.scheme?.lowercase() ?: return false
        val host = uri.host?.lowercase() ?: return false
        if (host.isBlank()) return false
        if (debug) return scheme == "https" || scheme == "http"
        if (scheme != "https") return false
        return host in ALLOWED_HOSTS
    }

    // ===== 校验工具 =====

    fun isSha256Hex(s: String): Boolean = SHA256_REGEX.matches(s.lowercase())

    fun hexToBytes(hex: String): ByteArray {
        val clean = hex.trim()
        require(clean.length % 2 == 0) { "odd hex length" }
        return ByteArray(clean.length / 2) { i ->
            clean.substring(i * 2, i * 2 + 2).toInt(16).toByte()
        }
    }

    fun sha256Hex(bytes: ByteArray): String =
        MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }

    fun sha256HexFile(file: File): String {
        val md = MessageDigest.getInstance("SHA-256")
        file.inputStream().use { ins ->
            val buf = ByteArray(64 * 1024)
            while (true) {
                val n = ins.read(buf)
                if (n < 0) break
                md.update(buf, 0, n)
            }
        }
        return md.digest().joinToString("") { "%02x".format(it) }
    }

    /**
     * APK 身份校验（下载后、交给系统安装器前）：
     * - 包名必须等于当前安装包（换包名无法覆盖安装）；
     * - versionCode 必须等于清单 variant.versionCode；
     * - 签名证书 SHA-256 集合必须与当前安装包完全一致（release 改签名后旧 debug 包在此被拒）。
     * 返回 null = 通过；否则 OtaError.*。
     */
    fun apkValidationError(
        installedPackage: String,
        expectedVersionCode: Long,
        archivePackage: String?,
        archiveVersionCode: Long,
        archiveCerts: Set<String>,
        installedCerts: Set<String>,
    ): String? {
        if (archivePackage == null || archivePackage != installedPackage) return OtaError.APK_PACKAGE
        if (archiveVersionCode != expectedVersionCode) return OtaError.APK_VERSION
        if (installedCerts.isEmpty() || archiveCerts.isEmpty() || archiveCerts != installedCerts) {
            return OtaError.APK_SIGNATURE
        }
        return null
    }
}
