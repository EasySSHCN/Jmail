package com.jmail.app.ota

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** OTA 纯逻辑单测（版本比较/防降级/ABI 选择/取桶/域校验/APK 身份校验）。 */
class OtaLogicTest {

    private fun variant(
        version: String = "0.8.20",
        versionCode: Long = 80200,
        abi: String = "arm64-v8a",
        minSdk: Int = 29,
        channel: String = "stable",
        minVersion: String? = null,
        minVersionCode: Long? = null,
        rollout: Int = 100,
        forced: Boolean = false,
        sha: String = "a".repeat(64),
    ) = OtaVariant(
        version = version,
        versionCode = versionCode,
        url = "https://jmail.cn/downloads/jmail-$version-$abi.apk",
        sha256 = sha,
        size = 1024L,
        abi = abi,
        minSdk = minSdk,
        channel = channel,
        minVersion = minVersion,
        minVersionCode = minVersionCode,
        notes = "notes",
        publishedAt = "2026-12-20",
        rolloutPercent = rollout,
        forced = forced,
    )

    private val deviceAbis = listOf("arm64-v8a", "armeabi-v7a")

    @Test
    fun compareVersions_ordersSemverAndIgnoresSuffix() {
        assertTrue(OtaLogic.compareVersions("0.8.20", "0.8.19") > 0)
        assertTrue(OtaLogic.compareVersions("0.8.19", "0.8.20") < 0)
        assertEquals(0, OtaLogic.compareVersions("0.8.20", "0.8.20-cn"))
        assertEquals(0, OtaLogic.compareVersions("0.8.20-cn", "0.8.20-global"))
        assertTrue(OtaLogic.compareVersions("0.10.0", "0.9.9") > 0)
        assertTrue(OtaLogic.compareVersions("1.0", "0.9.9") > 0)
    }

    @Test
    fun versionCodeMustBeStrictlyGreater_preventsDowngradeAndSameVersion() {
        val current = 80200L
        assertTrue(OtaLogic.versionCodeIsUpgrade(current, 80201L))
        assertFalse(OtaLogic.versionCodeIsUpgrade(current, current))
        assertFalse(OtaLogic.versionCodeIsUpgrade(current, 80190L))

        val lower = variant(version = "0.8.19", versionCode = 80190L)
        val same = variant(version = "0.8.20", versionCode = 80200L)
        assertNull(
            OtaLogic.chooseVariant(
                listOf(lower, same), deviceAbis, current, "0.8.20", 35, false, "install-1",
            ),
        )
        assertNotNull(
            OtaLogic.chooseVariant(
                listOf(variant(versionCode = 80201L)), deviceAbis, current, "0.8.20", 35, false, "install-1",
            ),
        )
    }

    @Test
    fun abiSelection_prefersDeviceAbiOrderAndFiltersUnsupportedAbis() {
        val arm64 = variant(versionCode = 80200L, abi = "arm64-v8a")
        val v7Higher = variant(version = "0.8.30", versionCode = 80300L, abi = "armeabi-v7a")
        // 设备首选 arm64：即使 v7 的 versionCode 更高，也取 arm64 变体
        val picked = OtaLogic.chooseVariant(
            listOf(arm64, v7Higher), deviceAbis, 80190L, "0.8.19", 35, false, "install-1",
        )
        assertEquals("arm64-v8a", picked?.variant?.abi)
        assertEquals(80200L, picked?.variant?.versionCode)

        // 只有 v7 可选（arm64 variant minSdk 超出）→ 回退到设备第二 ABI
        val arm64TooNew = variant(versionCode = 80200L, abi = "arm64-v8a", minSdk = 99)
        val fallback = OtaLogic.chooseVariant(
            listOf(arm64TooNew, variant(versionCode = 80210L, abi = "armeabi-v7a")),
            deviceAbis, 80190L, "0.8.19", 35, false, "install-1",
        )
        assertEquals("armeabi-v7a", fallback?.variant?.abi)

        // x86_64 设备不提供 OTA variant
        assertNull(
            OtaLogic.chooseVariant(
                listOf(arm64), listOf("x86_64"), 80190L, "0.8.19", 35, false, "install-1",
            ),
        )
        assertEquals(listOf("arm64-v8a", "armeabi-v7a"), OtaLogic.supportedAbis(listOf("x86_64", "arm64-v8a", "armeabi-v7a")))
    }

    @Test
    fun minSdk_filtersIncompatibleVariants() {
        val v = variant(minSdk = 34)
        assertNull(
            OtaLogic.chooseVariant(listOf(v), deviceAbis, 80190L, "0.8.19", 33, false, "install-1"),
        )
        assertNotNull(
            OtaLogic.chooseVariant(listOf(v), deviceAbis, 80190L, "0.8.19", 34, false, "install-1"),
        )
    }

    @Test
    fun channel_stableDoesNotSeeBeta_betaSeesBoth() {
        val beta = variant(version = "0.8.21", versionCode = 80210L, channel = "beta")
        val stable = variant(version = "0.8.20", versionCode = 80200L, channel = "stable")
        val stableOnly = OtaLogic.chooseVariant(
            listOf(beta, stable), deviceAbis, 80190L, "0.8.19", 35, false, "install-1",
        )
        assertEquals(80200L, stableOnly?.variant?.versionCode)
        val betaOn = OtaLogic.chooseVariant(
            listOf(beta, stable), deviceAbis, 80190L, "0.8.19", 35, true, "install-1",
        )
        assertEquals(80210L, betaOn?.variant?.versionCode)
        // 空白 channel 视为 stable
        assertTrue(OtaLogic.channelAllows("", false))
        assertFalse(OtaLogic.channelAllows("beta", false))
    }

    @Test
    fun minVersion_blocksInAppUpgradeAndRequiresManualDownload() {
        // 当前 0.8.19 < minVersion 0.8.20 → 不允许应用内升级，强制引导官网手动下载
        val v = variant(version = "0.8.20", versionCode = 80200L, minVersion = "0.8.20")
        assertFalse(OtaLogic.meetsMinVersion(v, "0.8.19", 80190L))
        assertTrue(OtaLogic.meetsMinVersion(v, "0.8.20", 80200L))
        assertNull(OtaLogic.chooseVariant(listOf(v), deviceAbis, 80190L, "0.8.19", 35, false, "install-1"))
        val blocked = OtaLogic.select(listOf(v), deviceAbis, 80190L, "0.8.19", 35, false, "install-1")
        assertTrue(blocked is OtaSelection.ManualRequired)

        // 0.8.20 → 0.8.21 候选（minVersion=0.8.20）：当前版本 ≥ minVersion → 正常应用内升级
        val next = variant(version = "0.8.21", versionCode = 80210L, minVersion = "0.8.20")
        val ok = OtaLogic.select(listOf(next), deviceAbis, 80200L, "0.8.20", 35, false, "install-1")
        assertTrue(ok is OtaSelection.Update)
        assertFalse((ok as OtaSelection.Update).candidate.forced)

        // minVersionCode 门槛
        val viaMinCode = variant(minVersionCode = 80200L)
        assertFalse(OtaLogic.meetsMinVersion(viaMinCode, "0.8.20", 80190L))
        assertTrue(OtaLogic.meetsMinVersion(viaMinCode, "0.8.20", 80200L))
    }

    @Test
    fun forcedFlag_cannotBeIgnored_normalVersionCanBeIgnored() {
        val flagged = variant(versionCode = 80200L, forced = true)
        val selForced = OtaLogic.select(
            listOf(flagged), deviceAbis, 80190L, "0.8.19", 35, false, "install-1", ignoredVersionCode = 80200L,
        )
        assertTrue(selForced is OtaSelection.Update)
        assertTrue((selForced as OtaSelection.Update).candidate.forced)

        // 非强制版本被忽略 → NoUpdate
        val normal = variant(versionCode = 80200L)
        assertNull(
            OtaLogic.chooseVariant(
                listOf(normal), deviceAbis, 80190L, "0.8.19", 35, false, "install-1", ignoredVersionCode = 80200L,
            ),
        )
        val selIgnored = OtaLogic.select(
            listOf(normal), deviceAbis, 80190L, "0.8.19", 35, false, "install-1", ignoredVersionCode = 80200L,
        )
        assertTrue(selIgnored is OtaSelection.NoUpdate)
    }

    @Test
    fun rolloutMiss_returnsDeferredInsteadOfUpToDate() {
        val id = (1..200).map { "install-$it" }.first { OtaLogic.rolloutBucket(it) > 0 }
        val bucket = OtaLogic.rolloutBucket(id)
        val heldBack = variant(rollout = bucket) // bucket < rolloutPercent 为命中 → 此处未命中
        val sel = OtaLogic.select(listOf(heldBack), deviceAbis, 80190L, "0.8.19", 35, false, id)
        assertTrue(sel is OtaSelection.Deferred)
        assertFalse(sel is OtaSelection.NoUpdate)
        // 全量灰度 → 正常更新
        val full = variant(rollout = 100)
        assertTrue(OtaLogic.select(listOf(full), deviceAbis, 80190L, "0.8.19", 35, false, id) is OtaSelection.Update)
        // 没有更高 versionCode → 真正的 NoUpdate
        val equal = variant(versionCode = 80190L)
        assertTrue(OtaLogic.select(listOf(equal), deviceAbis, 80190L, "0.8.19", 35, false, id) is OtaSelection.NoUpdate)
    }

    @Test
    fun releaseCert_releaseBuildRequiresExpectedCertificate() {
        assertTrue(OtaLogic.releaseCertOk(setOf(OtaLogic.RELEASE_CERT_SHA256), debugBuild = false))
        assertFalse(OtaLogic.releaseCertOk(setOf("22".repeat(32)), debugBuild = false))
        assertFalse(OtaLogic.releaseCertOk(emptySet(), debugBuild = false))
        // debug 构建走测试钥，不做 61327222… 断言
        assertTrue(OtaLogic.releaseCertOk(setOf("22".repeat(32)), debugBuild = true))
        assertEquals(
            "613272222baff00b5d555240d8fd9a2fe8ba71bb1d32052e961497c9024a7be0",
            OtaLogic.RELEASE_CERT_SHA256,
        )
    }

    @Test
    fun rolloutBucket_isDeterministicInRangeAndThresholded() {
        val ids = (1..200).map { "install-$it" }
        for (id in ids) {
            val b = OtaLogic.rolloutBucket(id)
            assertTrue(b in 0..99)
            assertEquals(b, OtaLogic.rolloutBucket(id))
        }
        assertTrue(OtaLogic.inRollout("any", 100))
        assertFalse(OtaLogic.inRollout("any", 0))
        val b = OtaLogic.rolloutBucket("abc")
        assertTrue(OtaLogic.inRollout("abc", b + 1))
        assertFalse(OtaLogic.inRollout("abc", b))
        // 50% 灰度应同时存在命中与未命中（确定性伪随机分布）
        assertTrue(ids.any { OtaLogic.inRollout(it, 50) })
        assertTrue(ids.any { !OtaLogic.inRollout(it, 50) })
        // 灰度未命中 → 无更新
        val v = variant(rollout = 50)
        val id = "install-1"
        val hit = OtaLogic.inRollout(id, 50)
        val chosen = OtaLogic.chooseVariant(listOf(v), deviceAbis, 80190L, "0.8.19", 35, false, id)
        assertEquals(hit, chosen != null)
    }

    @Test
    fun manifestDomain_rejectsWindowsManifestAndAcceptsMobileManifest() {
        assertFalse(OtaLogic.manifestDomainOk("", "", false, false))
        assertFalse(OtaLogic.manifestDomainOk("jmail-latest/1", "", true, true))
        assertFalse(OtaLogic.manifestDomainOk("jmail.mobile.ota/1", "desktop", true, true))
        assertFalse(OtaLogic.manifestDomainOk("jmail.mobile.ota/1", "mobile", false, false))
        assertTrue(OtaLogic.manifestDomainOk("jmail.mobile.ota/1", "mobile-ota", false, true))
        assertTrue(OtaLogic.manifestDomainOk("jmail.ota/1", "mobile", true, true))
    }

    @Test
    fun appIdMatches_toleratesDebugSuffix() {
        assertTrue(OtaLogic.appIdMatches("cn.jmail.app", "cn.jmail.app"))
        assertTrue(OtaLogic.appIdMatches("cn.jmail.app", "cn.jmail.app.debug"))
        assertFalse(OtaLogic.appIdMatches("cn.jmail.app", "app.jmail.global"))
        assertFalse(OtaLogic.appIdMatches("", "cn.jmail.app"))
    }

    @Test
    fun downloadUrlAllowlist_releaseRequiresHttpsAndJmailHosts() {
        assertTrue(OtaLogic.isAllowedDownloadUrl("https://jmail.cn/downloads/a.apk", debug = false))
        assertTrue(OtaLogic.isAllowedDownloadUrl("https://www.jmail.vip/downloads/a.apk", debug = false))
        assertFalse(OtaLogic.isAllowedDownloadUrl("http://jmail.cn/downloads/a.apk", debug = false))
        assertFalse(OtaLogic.isAllowedDownloadUrl("https://evil.example.com/a.apk", debug = false))
        assertFalse(OtaLogic.isAllowedDownloadUrl("https://jmail.cn.evil.com/a.apk", debug = false))
        assertFalse(OtaLogic.isAllowedDownloadUrl("file:///data/a.apk", debug = false))
        // debug 允许本地联调端点
        assertTrue(OtaLogic.isAllowedDownloadUrl("http://127.0.0.1:8080/manifest.json", debug = true))
        assertFalse(OtaLogic.isAllowedDownloadUrl("ftp://127.0.0.1/a.apk", debug = true))
    }

    @Test
    fun apkValidation_requiresPackageVersionAndSameSigningCert() {
        val installedCerts = setOf("11".repeat(32))
        val archiveCerts = setOf("11".repeat(32))
        assertNull(
            OtaLogic.apkValidationError(
                "cn.jmail.app", 80200L, "cn.jmail.app", 80200L, archiveCerts, installedCerts,
            ),
        )
        assertEquals(
            OtaError.APK_PACKAGE,
            OtaLogic.apkValidationError(
                "cn.jmail.app", 80200L, "cn.jmail.app.debug", 80200L, archiveCerts, installedCerts,
            ),
        )
        assertEquals(
            OtaError.APK_PACKAGE,
            OtaLogic.apkValidationError(
                "cn.jmail.app", 80200L, null, 80200L, archiveCerts, installedCerts,
            ),
        )
        assertEquals(
            OtaError.APK_VERSION,
            OtaLogic.apkValidationError(
                "cn.jmail.app", 80200L, "cn.jmail.app", 80190L, archiveCerts, installedCerts,
            ),
        )
        // debug 0.8.19 安装包证书 vs release 证书 → 拒绝
        assertEquals(
            OtaError.APK_SIGNATURE,
            OtaLogic.apkValidationError(
                "cn.jmail.app", 80200L, "cn.jmail.app", 80200L, setOf("22".repeat(32)), installedCerts,
            ),
        )
        assertEquals(
            OtaError.APK_SIGNATURE,
            OtaLogic.apkValidationError(
                "cn.jmail.app", 80200L, "cn.jmail.app", 80200L, emptySet(), installedCerts,
            ),
        )
        assertEquals(
            OtaError.APK_SIGNATURE,
            OtaLogic.apkValidationError(
                "cn.jmail.app", 80200L, "cn.jmail.app", 80200L, archiveCerts, emptySet(),
            ),
        )
    }

    @Test
    fun pubkeyAndHashHelpers_matchKnownVectors() {
        val pubkey = OtaLogic.hexToBytes(OtaLogic.OTA_PUBKEY_HEX)
        assertEquals(32, pubkey.size)
        assertEquals("dff324bb", pubkey.take(4).joinToString("") { "%02x".format(it) })
        assertEquals(
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            OtaLogic.sha256Hex("abc".toByteArray()),
        )
        assertTrue(OtaLogic.isSha256Hex("A".repeat(64)))
        assertFalse(OtaLogic.isSha256Hex("g".repeat(64)))
        assertFalse(OtaLogic.isSha256Hex("a".repeat(63)))
    }

    @Test
    fun failureBackoff_capsAt24Hours() {
        val hour = 60L * 60 * 1000
        assertEquals(hour, OtaLogic.failureBackoffMs(1))
        assertEquals(6 * hour, OtaLogic.failureBackoffMs(2))
        assertEquals(24 * hour, OtaLogic.failureBackoffMs(3))
        assertEquals(24 * hour, OtaLogic.failureBackoffMs(10))
    }
}
