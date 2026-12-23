package com.jmail.app.ota

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import com.jmail.app.BuildConfig
import com.jmail.app.data.CoreRuntime
import com.jmail.app.data.DiagLog
import com.jmail.app.data.PrefsStore
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import java.io.File

/**
 * Android 应用内 OTA 统一模块（0.8.20 OTA M2）：
 *
 *   拉取 `ota/mobile/manifest.json` + `.sig`
 *   → core raw Ed25519 验签（公钥 dff324bb…；[OtaSignature]）
 *   → 解析 + mobile/purpose 域 + appId 校验（[OtaManifestParser]/[OtaLogic]）
 *   → 按 Build.SUPPORTED_ABIS（arm64-v8a/armeabi-v7a）选 variant
 *   → versionCode 严格递增（防降级）/minSdk/渠道/rolloutPercent（安装 ID 哈希取桶）
 *   → 下载 APK 到 cacheDir/ota（断点/重试/进度）
 *   → SHA-256 + size + APK 包名/versionCode/签名证书与当前安装包一致
 *   → FileProvider + 系统安装器（无权限先引导 Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES）
 *
 * 检查频率由 [OtaScheduler]（WorkManager 每日/每周）与启动后 3s 首检（[onAppLaunch]）承担；
 * 失败按 1h→6h→24h 退避并写 DiagLog；检查失败状态与“已是最新”严格分离。
 */
object OtaManager {

    private const val TAG = "OTA"
    private const val FIRST_CHECK_DELAY_MS = 3_000L
    private const val MAX_MANIFEST_BYTES = 512 * 1024
    private const val MAX_SIG_BYTES = 1024
    private const val OFFICIAL_DOWNLOAD_URL = "https://jmail.cn/download.html"

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val checkMutex = Mutex()
    private val downloadMutex = Mutex()

    @Volatile
    private var appContext: Context? = null
    private var checkJob: Job? = null
    private var downloadJob: Job? = null

    /** 最近一次通过校验的 APK 路径（安装器调起失败/权限返回后重试用，不落盘持久化）。 */
    @Volatile
    private var lastApkPath: String? = null

    private val _state = MutableStateFlow(OtaUiState())
    val state: StateFlow<OtaUiState> = _state

    fun init(context: Context) {
        if (appContext == null) appContext = context.applicationContext
    }

    private fun ctx(): Context = appContext ?: error("OtaManager not initialized")

    private fun baseUrl(): String {
        val raw = if (BuildConfig.DEBUG) BuildConfig.JMAIL_OTA_BASE_URL else "https://jmail.cn/ota/mobile/"
        return raw.trimEnd('/') + "/"
    }

    /** 清单路径（docs/ota-mobile-manifest.md §1）：stable = /ota/mobile/manifest.json；beta = /ota/mobile/beta/manifest.json。 */
    private fun manifestUrl(beta: Boolean): String {
        val base = baseUrl()
        return if (beta) "${base}beta/manifest.json" else "${base}manifest.json"
    }

    // ===== 启动 / 自动检查 =====

    /** 应用启动时调用（JmailApp 启动副作用）：同步周期任务 + 恢复待更新候选 + 3s 后按频率自动检查。 */
    fun onAppLaunch(context: Context) {
        init(context)
        OtaScheduler.sync(context)
        restorePending(context)
        scope.launch {
            delay(FIRST_CHECK_DELAY_MS)
            runCatching { autoCheckIfDue() }.onFailure {
                DiagLog.add(TAG, "自动检查异常 ${it.javaClass.simpleName}: ${it.message}")
            }
        }
    }

    private fun restorePending(context: Context) {
        val pending = loadPending(context) ?: return
        val installed = runCatching { OtaInstaller.installedInfo(context) }.getOrNull() ?: return
        if (pending.variant.versionCode <= installed.versionCode) {
            clearPending(context)
            return
        }
        if (pending.variant.versionCode == PrefsStore.otaIgnoredVersionCode(context) && !pending.forced) return
        val p = _state.value.phase
        if (p is OtaPhase.Idle || p is OtaPhase.UpToDate || p is OtaPhase.Checking) {
            _state.value = OtaUiState(phase = OtaPhase.Available(pending))
        }
    }

    private suspend fun autoCheckIfDue() {
        val c = ctx()
        if (!PrefsStore.privacyAccepted(c)) {
            DiagLog.add(TAG, "自动检查跳过：隐私未同意")
            return
        }
        val mode = OtaAutoCheckMode.fromName(PrefsStore.otaAutoCheckModeName(c))
        val interval = mode.intervalMs ?: return
        val now = System.currentTimeMillis()
        if (now < PrefsStore.otaNextAllowedAt(c)) {
            DiagLog.add(TAG, "自动检查跳过：失败退避中")
            return
        }
        val last = PrefsStore.otaLastSuccessAt(c)
        val due = mode == OtaAutoCheckMode.LAUNCH || last == 0L || now - last >= interval
        if (!due) return
        checkNow(manual = false)
    }

    /** 手动/自动检查（异步，由 manager 进程级 scope 承载，离开页面不取消）。 */
    fun checkAsync(manual: Boolean) {
        if (checkJob?.isActive == true) return
        checkJob = scope.launch { checkNow(manual) }
    }

    /** 执行检查，返回最终 phase。失败抛错路径一律落 [OtaPhase.Failed]（绝不显示“已是最新”）。 */
    suspend fun checkNow(manual: Boolean): OtaPhase = checkMutex.withLock {
        val c = ctx()
        val currentPhase = _state.value.phase
        if (currentPhase is OtaPhase.Downloading || currentPhase is OtaPhase.Verifying ||
            currentPhase is OtaPhase.WaitingPermission || currentPhase is OtaPhase.AwaitingInstall
        ) {
            return@withLock currentPhase
        }
        if (!manual && !PrefsStore.privacyAccepted(c)) return@withLock currentPhase
        _state.value = OtaUiState(phase = OtaPhase.Checking)
        try {
            // 05 §5.3：隐私未同意前零联网（手动检查同样受门禁）
            if (!PrefsStore.privacyAccepted(c)) throw OtaException(OtaError.PRIVACY, "privacy not accepted")
            // 验签经 core FFI（JmailCore.verifyOtaSignature）→ 需要 core 就绪
            if (!CoreRuntime.initialize(c)) throw OtaException(OtaError.SIGNATURE_UNAVAILABLE, "core not ready")
            val installed = OtaInstaller.installedInfo(c)
            val beta = PrefsStore.otaBetaChannel(c)
            val installId = PrefsStore.otaInstallId(c)
            val ignored = PrefsStore.otaIgnoredVersionCode(c)
            val expectedChannel = if (beta) "beta" else "stable"
            val url = manifestUrl(beta)
            val pubkey = OtaLogic.hexToBytes(OtaLogic.OTA_PUBKEY_HEX)

            // 拉 manifest + .sig（no-cache）→ 先 raw 验签，再解析 JSON。
            // 轮转窗口（manifest 与 .sig 错配）允许整对重取一次，仍失败 fail-closed。
            var manifestBytes: ByteArray? = null
            var lastVerifyError: OtaException? = null
            for (attempt in 1..2) {
                val data = withContext(Dispatchers.IO) { OtaNetwork.getBytes(url, MAX_MANIFEST_BYTES) }
                val sig = withContext(Dispatchers.IO) { OtaNetwork.getBytes("$url.sig", MAX_SIG_BYTES) }
                try {
                    CoreRuntime.call { core -> OtaSignature.verify(core, data, sig, pubkey) }
                    manifestBytes = data
                    break
                } catch (e: OtaException) {
                    if (e.code == OtaError.SIGNATURE && attempt == 1) {
                        lastVerifyError = e
                        DiagLog.add(TAG, "清单验签失败，重取 manifest+.sig 一次")
                        continue
                    }
                    throw e
                }
            }
            val data = manifestBytes ?: throw (lastVerifyError ?: OtaException(OtaError.SIGNATURE, "verify failed"))
            val manifest = OtaManifestParser.parse(data, expectedChannel)
            if (!OtaLogic.appIdMatches(manifest.androidAppId, installed.packageName)) {
                throw OtaException(OtaError.APP_ID, "manifest=${manifest.androidAppId} installed=${installed.packageName}")
            }
            val selection = OtaLogic.select(
                variants = manifest.variants,
                deviceAbis = Build.SUPPORTED_ABIS.toList(),
                currentVersionCode = installed.versionCode,
                currentVersionName = installed.versionName,
                sdkInt = Build.VERSION.SDK_INT,
                betaChannel = beta,
                installId = installId,
                ignoredVersionCode = ignored,
            )
            val now = System.currentTimeMillis()
            PrefsStore.setOtaLastSuccessAt(c, now)
            PrefsStore.setOtaFailCount(c, 0)
            PrefsStore.setOtaNextAllowedAt(c, 0L)
            when (selection) {
                is OtaSelection.Update -> {
                    savePending(c, selection.candidate)
                    _state.value = OtaUiState(phase = OtaPhase.Available(selection.candidate))
                    DiagLog.add(
                        TAG,
                        "发现新版本 ${selection.candidate.variant.version}（code=${selection.candidate.variant.versionCode}, " +
                            "abi=${selection.candidate.variant.abi}, forced=${selection.candidate.forced}）",
                    )
                }
                is OtaSelection.ManualRequired -> {
                    clearPending(c)
                    _state.value = OtaUiState(phase = OtaPhase.ManualRequired(selection.variant))
                    DiagLog.add(
                        TAG,
                        "新版本 ${selection.variant.version} 需官网手动下载（当前 ${installed.versionName} < minVersion ${selection.variant.minVersion}）",
                    )
                }
                is OtaSelection.Deferred -> {
                    clearPending(c)
                    _state.value = OtaUiState(phase = OtaPhase.Deferred(selection.variant))
                    DiagLog.add(TAG, "新版本 ${selection.variant.version} 灰度未命中（rollout=${selection.variant.rolloutPercent}%）")
                }
                OtaSelection.NoUpdate -> {
                    clearPending(c)
                    _state.value = OtaUiState(phase = OtaPhase.UpToDate(installed.versionName, installed.versionCode, now))
                    DiagLog.add(TAG, "检查完成：已是最新（${installed.versionName}/${installed.versionCode}）")
                }
            }
            _state.value.phase
        } catch (t: Throwable) {
            if (t is CancellationException) throw t
            val e = t as? OtaException ?: OtaException(OtaError.NETWORK, t.message ?: t.javaClass.simpleName, t)
            val now = System.currentTimeMillis()
            val fails = PrefsStore.otaFailCount(c) + 1
            PrefsStore.setOtaFailCount(c, fails)
            PrefsStore.setOtaNextAllowedAt(c, now + OtaLogic.failureBackoffMs(fails))
            _state.value = OtaUiState(
                phase = OtaPhase.Failed(OtaStage.CHECK, e.code, e.detail, null),
                lastError = OtaFailure(OtaStage.CHECK, e.code, e.detail),
            )
            DiagLog.add(TAG, "检查失败 code=${e.code} fails=$fails detail=${e.detail ?: ""}")
            _state.value.phase
        }
    }

    // ===== 下载 → 校验 → 安装 =====

    fun downloadAndInstall(context: Context) {
        init(context)
        val candidate = when (val p = _state.value.phase) {
            is OtaPhase.Available -> p.candidate
            is OtaPhase.Failed -> p.candidate
            else -> null
        } ?: return
        if (downloadJob?.isActive == true) return
        downloadJob = scope.launch { downloadAndInstallInternal(candidate) }
    }

    private suspend fun downloadAndInstallInternal(candidate: OtaCandidate) {
        downloadMutex.withLock {
            val c = ctx()
            val v = candidate.variant
            try {
                if (!OtaLogic.isAllowedDownloadUrl(v.url, BuildConfig.DEBUG)) {
                    throw OtaException(OtaError.URL, "manifest download url not allowed")
                }
                val dir = File(c.cacheDir, "ota").apply { mkdirs() }
                val apk = File(dir, "jmail-${v.versionCode}-${v.abi}.apk")
                val part = File(dir, "${apk.name}.part")
                val existing = if (part.exists()) part.length().coerceAtMost(v.size) else 0L
                _state.value = OtaUiState(
                    phase = OtaPhase.Downloading(v.version, existing, v.size, ((existing * 100) / v.size).toInt()),
                )
                withContext(Dispatchers.IO) {
                    OtaNetwork.downloadResumable(v.url, part, v.size) { done, total ->
                        val pct = if (total > 0L) ((done * 100) / total).toInt().coerceIn(0, 100) else 0
                        _state.value = OtaUiState(phase = OtaPhase.Downloading(v.version, done, total, pct))
                    }
                }
                _state.value = OtaUiState(phase = OtaPhase.Verifying(v.version))
                withContext(Dispatchers.IO) { verifyDownloaded(c, apk, part, v) }
                lastApkPath = apk.absolutePath
                launchInstallerInternal(c, candidate, apk)
            } catch (t: Throwable) {
                if (t is CancellationException) throw t
                val e = t as? OtaException ?: OtaException(OtaError.DOWNLOAD, t.message ?: t.javaClass.simpleName, t)
                _state.value = OtaUiState(phase = OtaPhase.Failed(OtaStage.DOWNLOAD, e.code, e.detail, candidate))
                DiagLog.add(TAG, "下载/校验失败 code=${e.code} detail=${e.detail ?: ""}")
            }
        }
    }

    private fun verifyDownloaded(c: Context, apk: File, part: File, v: OtaVariant) {
        if (!part.exists()) throw OtaException(OtaError.DOWNLOAD, "partial file missing")
        val actualSize = part.length()
        if (actualSize != v.size) {
            part.delete()
            throw OtaException(OtaError.SIZE, "size=$actualSize expected=${v.size}")
        }
        val sha = OtaLogic.sha256HexFile(part)
        if (!sha.equals(v.sha256, ignoreCase = true)) {
            part.delete()
            throw OtaException(OtaError.SHA, "sha256 mismatch")
        }
        if (apk.exists()) apk.delete()
        if (!part.renameTo(apk)) {
            part.copyTo(apk, overwrite = true)
            part.delete()
        }
        val installed = OtaInstaller.installedInfo(c)
        val archive = OtaInstaller.apkArchiveInfo(c, apk)
        val err = OtaLogic.apkValidationError(
            installedPackage = installed.packageName,
            expectedVersionCode = v.versionCode,
            archivePackage = archive.packageName,
            archiveVersionCode = archive.versionCode,
            archiveCerts = archive.certSha256,
            installedCerts = installed.certSha256,
        )
        if (err != null) {
            apk.delete()
            DiagLog.add(
                TAG,
                "APK 校验失败 code=$err pkg=${archive.packageName} vc=${archive.versionCode} certs=${archive.certSha256.size}",
            )
            throw OtaException(err, "apk identity mismatch")
        }
        // release 构建额外断言：APK 证书必须恰为 0.8.20 起 release 证书 61327222…（OTA 评审结论①）
        if (!OtaLogic.releaseCertOk(archive.certSha256, BuildConfig.DEBUG)) {
            apk.delete()
            DiagLog.add(TAG, "APK 证书不是期望的 release 证书（61327222…）")
            throw OtaException(OtaError.APK_SIGNATURE, "apk cert is not release cert")
        }
        DiagLog.add(TAG, "APK 校验通过（pkg=${archive.packageName} vc=${archive.versionCode} sha256=${v.sha256.take(12)}…）")
    }

    private fun launchInstallerInternal(c: Context, candidate: OtaCandidate, apk: File) {
        if (!apk.exists()) {
            _state.value = OtaUiState(phase = OtaPhase.Failed(OtaStage.INSTALL, OtaError.DOWNLOAD, "apk missing", candidate))
            return
        }
        if (!OtaInstaller.canRequestPackageInstalls(c)) {
            _state.value = OtaUiState(phase = OtaPhase.WaitingPermission(candidate, apk.absolutePath))
            DiagLog.add(TAG, "等待“安装未知应用”权限")
            return
        }
        try {
            c.startActivity(OtaInstaller.buildInstallIntent(c, apk))
            _state.value = OtaUiState(phase = OtaPhase.AwaitingInstall(candidate, apk.absolutePath))
            DiagLog.add(TAG, "已调起系统安装器 ${candidate.variant.version}（code=${candidate.variant.versionCode}）")
        } catch (t: Throwable) {
            _state.value = OtaUiState(
                phase = OtaPhase.Failed(OtaStage.INSTALL, OtaError.INSTALLER, t.message ?: t.javaClass.simpleName, candidate),
            )
            DiagLog.add(TAG, "调起安装器失败 ${t.javaClass.simpleName}: ${t.message}")
        }
    }

    fun retryInstall(context: Context) {
        init(context)
        val c = ctx()
        val (candidate, path) = when (val p = _state.value.phase) {
            is OtaPhase.WaitingPermission -> p.candidate to p.apkPath
            is OtaPhase.AwaitingInstall -> p.candidate to p.apkPath
            // 系统安装器调起失败后重试：复用最近一次通过校验的 APK
            is OtaPhase.Failed -> p.candidate?.let { cand -> lastApkPath?.let { cand to it } } ?: return
            else -> return
        }
        launchInstallerInternal(c, candidate, File(path))
    }

    fun openInstallPermissionSettings(context: Context) {
        init(context)
        runCatching { ctx().startActivity(OtaInstaller.unknownSourcesSettingsIntent(ctx())) }
            .onFailure { DiagLog.add(TAG, "打开未知应用权限设置失败 ${it.javaClass.simpleName}") }
    }

    /** 关于页 ON_RESUME 调用：从“安装未知应用”设置返回且已授权 → 自动继续安装。 */
    fun onResumeFromSettings() {
        val c = appContext ?: return
        val p = _state.value.phase
        if (p is OtaPhase.WaitingPermission && OtaInstaller.canRequestPackageInstalls(c)) {
            launchInstallerInternal(c, p.candidate, File(p.apkPath))
        }
    }

    fun ignoreCurrent(context: Context) {
        init(context)
        val cand = (_state.value.phase as? OtaPhase.Available)?.candidate ?: return
        if (cand.forced) return
        val c = ctx()
        PrefsStore.setOtaIgnoredVersionCode(c, cand.variant.versionCode)
        clearPending(c)
        val installed = runCatching { OtaInstaller.installedInfo(c) }.getOrNull()
        _state.value = OtaUiState(
            phase = if (installed != null) {
                OtaPhase.UpToDate(installed.versionName, installed.versionCode, System.currentTimeMillis())
            } else {
                OtaPhase.Idle
            },
        )
        DiagLog.add(TAG, "已忽略版本 ${cand.variant.version}（code=${cand.variant.versionCode}）")
    }

    fun openOfficialDownload(context: Context): Boolean {
        init(context)
        return runCatching {
            ctx().startActivity(
                Intent(Intent.ACTION_VIEW, Uri.parse(OFFICIAL_DOWNLOAD_URL)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            )
            true
        }.getOrDefault(false)
    }

    fun setAutoCheckMode(context: Context, mode: OtaAutoCheckMode) {
        init(context)
        PrefsStore.setOtaAutoCheckModeName(ctx(), mode.name)
        OtaScheduler.sync(ctx())
    }

    fun setBetaChannel(context: Context, beta: Boolean) {
        init(context)
        PrefsStore.setOtaBetaChannel(ctx(), beta)
    }

    // ===== 待更新候选持久化 =====

    private fun savePending(context: Context, candidate: OtaCandidate) {
        PrefsStore.setOtaPendingJson(context, OtaManifestParser.encodeCandidate(candidate))
    }

    private fun loadPending(context: Context): OtaCandidate? =
        PrefsStore.otaPendingJson(context)?.let { OtaManifestParser.decodeCandidate(it) }

    private fun clearPending(context: Context) {
        PrefsStore.setOtaPendingJson(context, null)
    }
}
