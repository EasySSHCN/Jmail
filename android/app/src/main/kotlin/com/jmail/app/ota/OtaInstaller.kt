package com.jmail.app.ota

import android.content.Context
import android.content.Intent
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.net.Uri
import android.provider.Settings
import androidx.core.content.FileProvider
import java.io.File

data class OtaApkArchiveInfo(
    val packageName: String?,
    val versionCode: Long,
    val certSha256: Set<String>,
)

/**
 * APK 身份读取 + 系统安装器调起：
 * - 当前安装包签名证书 SHA-256（GET_SIGNING_CERTIFICATES，API 28+；minSdk 29）；
 * - 待安装 APK 的 archive info（包名/versionCode/签名证书）；
 * - FileProvider（authority `${applicationId}.fileprovider`）content:// + ACTION_VIEW
 *   + application/vnd.android.package-archive + FLAG_GRANT_READ_URI_PERMISSION；
 * - 无“安装未知应用”权限时跳 Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES。
 */
object OtaInstaller {

    @Suppress("DEPRECATION")
    fun installedInfo(context: Context): OtaInstalledInfo {
        val pm = context.packageManager
        val pkg = context.packageName
        val info = pm.getPackageInfo(pkg, PackageManager.GET_SIGNING_CERTIFICATES)
        return OtaInstalledInfo(
            packageName = pkg,
            versionName = info.versionName ?: "",
            versionCode = info.longVersionCode,
            certSha256 = signerDigests(info),
        )
    }

    @Suppress("DEPRECATION")
    fun apkArchiveInfo(context: Context, apk: File): OtaApkArchiveInfo {
        val pm = context.packageManager
        val info = pm.getPackageArchiveInfo(apk.absolutePath, PackageManager.GET_SIGNING_CERTIFICATES)
            ?: throw OtaException(OtaError.APK_INFO, "cannot parse APK")
        val certs = runCatching { signerDigests(info) }.getOrDefault(emptySet())
        return OtaApkArchiveInfo(info.packageName, info.longVersionCode, certs)
    }

    private fun signerDigests(info: PackageInfo): Set<String> {
        val out = LinkedHashSet<String>()
        val si = info.signingInfo
        val current = si?.apkContentsSigners
        val history = si?.signingCertificateHistory
        val signers = if (current != null && current.isNotEmpty()) current else history
        signers?.forEach { sig -> out.add(OtaLogic.sha256Hex(sig.toByteArray())) }
        return out
    }

    fun canRequestPackageInstalls(context: Context): Boolean =
        context.packageManager.canRequestPackageInstalls()

    fun unknownSourcesSettingsIntent(context: Context): Intent =
        Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${context.packageName}"))
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)

    fun buildInstallIntent(context: Context, apk: File): Intent {
        val uri = FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", apk)
        return Intent(Intent.ACTION_VIEW)
            .setDataAndType(uri, "application/vnd.android.package-archive")
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
    }
}
