package com.jmail.app.ui.settings

import android.content.Intent
import android.net.Uri
import android.os.Build
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Description
import androidx.compose.material.icons.filled.Language
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Star
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import com.jmail.app.BuildConfig
import com.jmail.app.R
import com.jmail.app.data.DiagLog
import com.jmail.app.data.CoreRuntime
import com.jmail.app.ui.theme.JmailTokens
import kotlinx.coroutines.launch

/**
 * 关于页（05 §7.4 商店/合规信息面 + 本波「检查更新」入口）。
 *
 * 内容：应用名与版本（[BuildConfig.VERSION_NAME]/[BuildConfig.VERSION_CODE]）、构建信息
 * （构建类型 / flavor / 最小与目标 SDK）、MIT 许可（仓库根 LICENSE，Copyright (c) 2026 EasySSHCN ·
 * Jmail）、官网链接（https://jmail.cn）、检查更新。
 *
 * 检查更新走 **core 已导出**的 `fetchLatestUpdateJson(url)`（https GET latest.json 原文，
 * 解析与版本比较在壳侧——与 Windows 侧 M1-W42 updater 同口径）；网络/解析失败给出可见错误原文。
 */
@Composable
fun AboutScreen(repo: com.jmail.app.data.MailRepository, onBack: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var checking by remember { mutableStateOf(false) }
    var updateMessage by remember { mutableStateOf<String?>(null) }
    var updateIsError by remember { mutableStateOf(false) }
    // 版本取自 PackageManager（AGP 9 下 BuildConfig.VERSION_CODE 已弃用；此处与商店安装包一致）
    val pkgInfo = remember {
        runCatching { context.packageManager.getPackageInfo(context.packageName, 0) }.getOrNull()
    }
    val versionName = pkgInfo?.versionName ?: BuildConfig.VERSION_NAME
    val versionCode = pkgInfo?.longVersionCode ?: 0L

    fun openUrl(url: String) {
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        runCatching { context.startActivity(intent) }
            .onFailure {
                // 无浏览器兜底：把链接显示出来（不静默失败）
                updateMessage = url
                updateIsError = true
            }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState()),
    ) {
        JmailSubPageBar(title = stringResource(R.string.about_title), onBack = onBack)

        JmailGroupHeader(stringResource(R.string.about_group_version))
        Text(
            text = stringResource(R.string.about_app_line, versionName),
            style = MaterialTheme.typography.bodyLarge,
            color = MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.padding(horizontal = JmailTokens.gutterEdge),
        )
        Text(
            text = stringResource(R.string.about_build_line, BuildConfig.BUILD_TYPE, BuildConfig.FLAVOR),
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(horizontal = JmailTokens.gutterEdge),
        )
        Text(
            text = stringResource(
                R.string.about_device_line,
                "${Build.MANUFACTURER} ${Build.MODEL}",
                Build.VERSION.RELEASE,
                Build.VERSION.SDK_INT.toString(),
            ),
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(horizontal = JmailTokens.gutterEdge),
        )
        Text(
            text = stringResource(R.string.about_version_code, versionCode.toString()),
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(horizontal = JmailTokens.gutterEdge),
        )
        JmailSettingDivider()

        JmailGroupHeader(stringResource(R.string.about_group_links))
        JmailSettingRow(
            Icons.Filled.Refresh,
            stringResource(R.string.about_check_update),
            summary = if (checking) stringResource(R.string.about_update_checking) else null,
            enabled = !checking,
            onClick = {
                checking = true
                updateMessage = null
                updateIsError = false
                scope.launch {
                    val result = runCatching {
                        // debug 私网 TLS 例外（2026-12-15 LEAD 裁定）：debug 构建走
                        // DebugTls 变体（core 内仍限私网/回环目标）；release 走原方法，
                        // BuildConfig.DEBUG 恒 false，R8 静态折叠，字节语义不变。
                        val raw = CoreRuntime.call {
                            if (BuildConfig.DEBUG) it.fetchLatestUpdateJsonDebugTls(updateUrl, true)
                            else it.fetchLatestUpdateJson(updateUrl)
                        }
                        val latest = Regex("\"version\"\\s*:\\s*\"([^\"]+)\"").find(raw)?.groupValues?.get(1)
                        latest
                    }
                    // S11 §11.5④：撤销清单同步随更新检查触发（与 Windows check_update 同构，
                    // commands.rs:1212）。非阻塞独立协程：404/网络失败/超 5s 由
                    // syncRevokeManifest 内部降级（返回 null 保留旧表），不影响本流程。
                    scope.launch { runCatching { repo.syncRevokeManifest() } }
                    checking = false
                    result.onSuccess { latest ->
                        val current = versionName.substringBefore("-")
                        when {
                            latest == null -> {
                                updateIsError = true
                                updateMessage = context.getString(R.string.about_update_failed, "latest.json 无 version 字段")
                            }
                            compareVersions(latest, current) > 0 -> {
                                updateIsError = false
                                updateMessage = context.getString(R.string.about_update_available, latest)
                                DiagLog.add("About", "发现新版本 $latest（当前 $current）")
                            }
                            else -> {
                                updateIsError = false
                                updateMessage = context.getString(R.string.about_update_latest)
                            }
                        }
                    }.onFailure { t ->
                        updateIsError = true
                        val detail = t.message ?: t.javaClass.simpleName
                        updateMessage = context.getString(R.string.about_update_failed, detail)
                        DiagLog.add("About", "检查更新失败 ${t.javaClass.simpleName}: $detail")
                    }
                    // ── S11 §11.5④：撤销清单同步随更新检查触发（404/失败/超时静默保留旧表，
                    // 不影响本页更新提示——失败在 repo 内已记 DiagLog）。
                    runCatching { repo.syncRevokeManifest() }
                }
            },
        )
        updateMessage?.let { msg ->
            Text(
                text = msg,
                style = MaterialTheme.typography.labelMedium,
                color = if (updateIsError) MaterialTheme.colorScheme.error
                else MaterialTheme.colorScheme.primary,
                modifier = Modifier.padding(horizontal = JmailTokens.gutterEdge),
            )
        }
        JmailSettingRow(
            Icons.Filled.Language,
            stringResource(R.string.about_website),
            summary = "jmail.cn",
            onClick = { openUrl("https://jmail.cn") },
        )
        JmailSettingRow(
            Icons.Filled.Star,
            stringResource(R.string.about_feedback),
            onClick = { openUrl("https://jmail.cn/feedback.html") },
        )
        JmailSettingDivider()

        JmailGroupHeader(stringResource(R.string.about_group_license))
        Column(modifier = Modifier.padding(horizontal = JmailTokens.gutterEdge)) {
            Text(
                text = stringResource(R.string.about_license_title),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurface,
            )
            Spacer(Modifier.height(JmailTokens.spacingSm))
            Text(
                text = MIT_TEXT,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Spacer(Modifier.height(JmailTokens.spacingSm))
            Text(
                text = stringResource(R.string.about_license_note),
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        Spacer(Modifier.height(JmailTokens.spacingXl))
    }
}

/**
 * 检查更新源（与官网 latest.json 契约一致；占位域名仅 jmail.cn）。
 * debug 联测覆盖开关（LEAD 2026-12-15 10:29 裁定）：debug 构建读 BuildConfig.JMAIL_UPDATE_URL_DEBUG
 * （由 build.gradle.kts debug 块 buildConfigField 生成，可 -PjmailDebugUpdateHost 覆盖）；
 * release 走原硬编码常量——BuildConfig.DEBUG 恒 false，R8 静态折叠，字节语义不变。
 */
private val updateUrl: String
    get() = if (BuildConfig.DEBUG) BuildConfig.JMAIL_UPDATE_URL_DEBUG
    else "https://jmail.cn/update/latest.json"

/** MIT 许可正文（仓库根 LICENSE 摘要，四语同文本——法律文本不翻译）。 */
private const val MIT_TEXT =
    "Copyright (c) 2026 EasySSHCN · Jmail\n\n" +
        "Permission is hereby granted, free of charge, to any person obtaining a copy of this " +
        "software and associated documentation files (the \"Software\"), to deal in the Software " +
        "without restriction, including without limitation the rights to use, copy, modify, merge, " +
        "publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons " +
        "to whom the Software is furnished to do so, subject to the following conditions:\n\n" +
        "The above copyright notice and this permission notice shall be included in all copies or " +
        "substantial portions of the Software.\n\n" +
        "THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, " +
        "INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR " +
        "PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE " +
        "FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR " +
        "OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER " +
        "DEALINGS IN THE SOFTWARE."

/** 语义版本比较：> 0 表示 a 新于 b；非数字段按 0 处理（容忍 -cn/-global 后缀）。 */
private fun compareVersions(a: String, b: String): Int {
    fun parts(s: String): List<Int> =
        s.substringBefore("-").split('.').map { it.toIntOrNull() ?: 0 }
    val pa = parts(a)
    val pb = parts(b)
    val size = maxOf(pa.size, pb.size)
    for (i in 0 until size) {
        val x = pa.getOrElse(i) { 0 }
        val y = pb.getOrElse(i) { 0 }
        if (x != y) return x - y
    }
    return 0
}

