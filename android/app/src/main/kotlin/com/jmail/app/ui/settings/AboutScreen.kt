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
import com.jmail.app.ui.theme.JmailTokens
import kotlinx.coroutines.launch

/**
 * 关于页（05 §7.4 商店/合规信息面 + 本波「检查更新」入口）。
 *
 * 内容：应用名与版本（[BuildConfig.VERSION_NAME]/[BuildConfig.VERSION_CODE]）、构建信息
 * （构建类型 / flavor / 最小与目标 SDK）、MIT 许可（仓库根 LICENSE，Copyright (c) 2026 EasySSHCN ·
 * Jmail）、官网链接（https://jmail.cn）、检查更新。
 *
 * 检查更新（0.8.20 OTA 开发阶段）：迁至统一 [com.jmail.app.ota.OtaManager]（签名清单→下载→校验→系统安装器），
 * 入口区块见 [OtaUpdateSection]；手动检查时仍顺带触发撤销清单同步（repo.syncRevokeManifest）。
 */
@Composable
fun AboutScreen(repo: com.jmail.app.data.MailRepository, onBack: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    // 版本取自 PackageManager（AGP 9 下 BuildConfig.VERSION_CODE 已弃用；此处与商店安装包一致）
    val pkgInfo = remember {
        runCatching { context.packageManager.getPackageInfo(context.packageName, 0) }.getOrNull()
    }
    val versionName = pkgInfo?.versionName ?: BuildConfig.VERSION_NAME
    val versionCode = pkgInfo?.longVersionCode ?: 0L
    var linkMessage by remember { mutableStateOf<String?>(null) }

    fun openUrl(url: String) {
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        runCatching { context.startActivity(intent) }
            .onFailure {
                // 无浏览器兜底：把链接显示出来（不静默失败）
                linkMessage = url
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
        // 0.8.20 OTA 开发阶段：检查更新 / 自动检查频率 / Beta 渠道 / 下载-校验-安装全流程
        OtaUpdateSection(
            onBeforeManualCheck = {
                // S11 §11.5④：撤销清单同步随更新检查触发（非阻塞，失败静默保留旧表）
                scope.launch { runCatching { repo.syncRevokeManifest() } }
            },
        )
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
        linkMessage?.let { url ->
            Text(
                text = url,
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.error,
                modifier = Modifier.padding(horizontal = JmailTokens.gutterEdge),
            )
        }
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


