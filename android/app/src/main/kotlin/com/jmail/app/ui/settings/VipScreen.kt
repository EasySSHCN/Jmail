package com.jmail.app.ui.settings

import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.OpenInNew
import androidx.compose.material.icons.filled.ContentPaste
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import com.jmail.app.R
import com.jmail.app.data.DiagLog
import com.jmail.app.data.MailRepository
import com.jmail.app.ui.theme.JmailTokens
import kotlinx.coroutines.launch
import uniffi.jmail_api.LicenseVerifyResult

/**
 * 设置 → VIP（VIP 方案 §9.4 的 Android 项；docs/10 移动端规范落地）。
 *
 * 三态（[VipUiState]）与文案来源的硬口径：
 * - **状态行**由 `valid` + `expired` 判定（未激活 / 已激活 / 已过期），文案走 i18n；
 * - **操作结果（成功/失败原因）一律显示 core 返回的 `message`**——core 已按
 *   「为空 / 三段 / 前缀 / base64 / 未内置公钥 / 验签失败 / 档位 / 已过期」逐类给文案
 *   （见 `core/crates/jmail-api/src/vip.rs`），这里**不另编**，否则同一种错误会出现两套说法；
 * - 到期日必须是**人话日期**（`2027-01-12`）而不是裸 unix 秒；永久码显示「永久」。
 *
 * 到期是**软降级**（VIP 方案 §3.6）：过期页明写「已有账户继续正常使用，但暂时无法新增」，
 * 并给「续费」入口（`https://jmail.vip/renew.html`）。
 *
 * 无障碍：`contentDescription` 一律挂在**可点击节点**的 modifier 上（Jmail 实测教训：
 * 挂在 `Icon` 上会让语义节点 bounds 变成 [0,0][0,0]，TalkBack 与 uiautomator 都取不到）。
 */
private const val VIP_RENEW_URL = "https://jmail.vip/renew.html"

/** 结果提示的两档语气（core 文案不变，只换颜色：成功走 primary，失败走 error）。 */
private enum class VipMessageTone { OK, ERROR }

@Composable
fun VipScreen(repo: MailRepository, onBack: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val scheme = MaterialTheme.colorScheme

    // core 状态（null = 还没读到）
    var status by remember { mutableStateOf<LicenseVerifyResult?>(null) }
    var reading by remember { mutableStateOf(true) }
    var code by rememberSaveable { mutableStateOf("") }
    // 只有**用户动作之后**才显示 message：进页时 core 给未激活用户的 message 是「未激活 VIP」，
    // 与状态行重复，且用 error 色显示会平白吓人。
    var message by remember { mutableStateOf<String?>(null) }
    var tone by remember { mutableStateOf(VipMessageTone.ERROR) }
    var busy by remember { mutableStateOf(false) }
    var confirmDeactivate by remember { mutableStateOf(false) }

    val limit by repo.accountLimit.collectAsState()

    // 进页读一次（core: keystore 读码 + 离线验签，无网络）
    LaunchedEffect(Unit) {
        runCatching { repo.vipStatus() }
            .onSuccess { status = it }
            .onFailure {
                message = it.message ?: it.javaClass.simpleName
                tone = VipMessageTone.ERROR
                DiagLog.add("VIP", "读取状态失败 ${it.javaClass.simpleName}: ${it.message}")
            }
        reading = false
    }

    val state = status?.let { vipUiStateOf(it.valid, it.expired, it.message) }
    val payload = status?.payload

    fun pasteFromClipboard(): Boolean {
        val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
        val text = cm?.primaryClip
            ?.takeIf { it.itemCount > 0 }
            ?.getItemAt(0)
            ?.coerceToText(context)
            ?.toString()
            ?.trim()
        if (text.isNullOrEmpty()) return false
        code = text
        return true
    }

    fun openRenew() {
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(VIP_RENEW_URL))
        if (runCatching { context.startActivity(intent) }.isFailure) {
            // 无浏览器/无网络时给一句可执行的话（不含链接本身，链接在按钮文案里已可见）
            scope.launch { repo.notify(R.string.vip_open_link_failed, VIP_RENEW_URL) }
        }
    }

    fun activate() {
        val c = code.trim()
        if (c.isEmpty() || busy) return
        busy = true
        message = null
        scope.launch {
            // 注意：Result.onSuccess/onFailure 的 lambda 非 suspend，里面不能直接 call 门面
            // （refreshVipState 是 suspend），故这里先取结果再分支。
            val r = runCatching { repo.activatePro(c) }
            val res = r.getOrNull()
            if (res != null) {
                status = res
                message = res.message // core 的逐类文案，原样显示
                tone = if (res.valid) VipMessageTone.OK else VipMessageTone.ERROR
                DiagLog.add("VIP", "激活结果 valid=${res.valid} expired=${res.expired}")
                if (res.valid) {
                    code = ""
                    // 上限跟随 VIP：激活成功后立刻刷新缓存（抽屉/设置页/门禁同刻生效）
                    repo.refreshVipState()
                }
            } else {
                val t = r.exceptionOrNull()
                message = t?.message ?: t?.javaClass?.simpleName ?: ""
                tone = VipMessageTone.ERROR
                DiagLog.add("VIP", "激活异常 ${t?.javaClass?.simpleName}: ${t?.message}")
            }
            busy = false
        }
    }

    fun deactivate() {
        if (busy) return
        busy = true
        message = null
        scope.launch {
            val ok = repo.deactivatePro()
            val st = runCatching { repo.vipStatus() }.getOrNull()
            if (st != null) {
                status = st
                message = st.message
                tone = VipMessageTone.ERROR // 解除后必然是未激活，这里只作中性提示
            }
            // 解除成功与否都重取一次上限（Windows `doDeactivate` 同口径）
            repo.refreshVipState()
            busy = false
            if (!ok) repo.notify(R.string.err_generic, "deactivate")
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .navigationBarsPadding(),
    ) {
        JmailSubPageBar(title = stringResource(R.string.vip_title), onBack = onBack)
        // 断点（docs/10 §1.1）：compact 满宽（减 edge gutter）；medium/expanded 收在 600dp 内居中。
        // 600dp 取 JmailTokens.breakpointMedium（token 唯一来源），不写裸数值。
        Box(modifier = Modifier.fillMaxWidth(), contentAlignment = Alignment.TopCenter) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .widthIn(max = JmailTokens.breakpointMedium)
                    .padding(horizontal = JmailTokens.gutterEdge),
                verticalArrangement = Arrangement.spacedBy(JmailTokens.spacingSm),
            ) {
                // ---- 状态行（四态：未激活/已激活/已过期/已吊销）----
                Text(
                    text = when {
                        reading -> stringResource(R.string.vip_reading)
                        state == VipUiState.ACTIVE -> stringResource(R.string.vip_state_active)
                        state == VipUiState.EXPIRED -> stringResource(R.string.vip_state_expired)
                        state == VipUiState.REVOKED -> stringResource(R.string.vip_state_revoked)
                        else -> stringResource(R.string.vip_state_inactive)
                    },
                    style = MaterialTheme.typography.titleMedium,
                    color = when (state) {
                        VipUiState.ACTIVE -> scheme.primary
                        VipUiState.EXPIRED, VipUiState.REVOKED -> scheme.error
                        else -> scheme.onSurfaceVariant
                    },
                )

                // ---- 吊销明细（core 已 sanitize 截断；去掉 REVOKED: 前缀后的原文）----
                // status 为委托属性不可 smart cast，先取局部值再判空
                val revokedMessage = status?.message
                if (state == VipUiState.REVOKED && revokedMessage != null) {
                    Text(
                        text = revokedMessage.removePrefix(VIP_REVOKED_PREFIX).trim(),
                        style = MaterialTheme.typography.bodyMedium,
                        color = scheme.error,
                    )
                }

                // ---- 授权账户 / 到期（payload 有才显示）----
                if (payload != null) {
                    InfoLine(
                        label = stringResource(R.string.vip_account_label),
                        value = payload.email,
                    )
                    InfoLine(
                        label = stringResource(R.string.vip_expiry_label),
                        value = payload.expiresAt
                            ?.let { formatExpiryDate(it) }
                            ?: stringResource(R.string.vip_expiry_permanent),
                    )
                }

                // ---- 当前账户上限（-1 = 不限；未取到则不显示）----
                val limitText = limit?.let {
                    if (it < 0) stringResource(R.string.vip_limit_unlimited) else it.toString()
                }
                if (limitText != null) {
                    InfoLine(
                        label = stringResource(R.string.vip_limit_label),
                        value = limitText,
                    )
                }

                // ---- 过期：软降级说明 + 续费入口 ----
                if (state == VipUiState.EXPIRED) {
                    Text(
                        text = stringResource(
                            R.string.vip_expired_hint,
                            payload?.expiresAt?.let { formatExpiryDate(it) } ?: "",
                        ),
                        style = MaterialTheme.typography.bodyMedium,
                        color = scheme.onSurfaceVariant,
                    )
                    RenewRow(onClick = ::openRenew)
                }

                // ---- 输入区（非激活态才有意义）----
                if (state != VipUiState.ACTIVE) {
                    OutlinedTextField(
                        value = code,
                        onValueChange = { code = it },
                        label = { Text(stringResource(R.string.vip_code_label)) },
                        placeholder = { Text(stringResource(R.string.vip_code_placeholder)) },
                        singleLine = true,
                        textStyle = MaterialTheme.typography.bodySmall.copy(
                            fontFamily = FontFamily.Monospace,
                        ),
                        trailingIcon = {
                            val pasteLabel = stringResource(R.string.cd_vip_paste)
                            IconButton(
                                onClick = {
                                    if (!pasteFromClipboard()) {
                                        scope.launch { repo.notify(R.string.vip_paste_empty) }
                                    }
                                },
                                // 语义标签挂在可点击节点（IconButton）上，Icon 自身 desc 置空
                                modifier = Modifier.semantics { contentDescription = pasteLabel },
                            ) {
                                Icon(Icons.Filled.ContentPaste, contentDescription = null)
                            }
                        },
                        modifier = Modifier.fillMaxWidth(),
                    )
                    Row(modifier = Modifier.fillMaxWidth()) {
                        Button(
                            onClick = ::activate,
                            enabled = code.isNotBlank() && !busy,
                        ) {
                            Text(
                                if (busy) stringResource(R.string.vip_activating)
                                else stringResource(R.string.vip_activate),
                            )
                        }
                    }
                    Text(
                        text = stringResource(R.string.vip_inactive_hint),
                        style = MaterialTheme.typography.labelMedium,
                        color = scheme.onSurfaceVariant,
                    )
                }

                // ---- 已激活：解除激活（二次确认）----
                if (state == VipUiState.ACTIVE) {
                    val deactivateLabel = stringResource(R.string.cd_vip_deactivate)
                    OutlinedButton(
                        onClick = { confirmDeactivate = true },
                        enabled = !busy,
                        modifier = Modifier.semantics { contentDescription = deactivateLabel },
                    ) {
                        Text(stringResource(R.string.vip_deactivate))
                    }
                    Text(
                        text = stringResource(R.string.vip_active_hint),
                        style = MaterialTheme.typography.labelMedium,
                        color = scheme.onSurfaceVariant,
                    )
                }

                // ---- core 原文（成功/失败同一条通道）----
                message?.let { msg ->
                    Text(
                        text = msg,
                        style = MaterialTheme.typography.bodyMedium,
                        color = if (tone == VipMessageTone.OK) scheme.primary else scheme.error,
                    )
                }

                Spacer(Modifier.height(JmailTokens.spacingLg))
            }
        }
    }

    if (confirmDeactivate) {
        AlertDialog(
            onDismissRequest = { confirmDeactivate = false },
            title = { Text(stringResource(R.string.vip_deactivate_confirm_title)) },
            text = { Text(stringResource(R.string.vip_deactivate_confirm_body)) },
            confirmButton = {
                TextButton(onClick = {
                    confirmDeactivate = false
                    deactivate()
                }) {
                    Text(stringResource(R.string.vip_deactivate_confirm_ok))
                }
            },
            dismissButton = {
                TextButton(onClick = { confirmDeactivate = false }) {
                    Text(stringResource(R.string.dialog_cancel))
                }
            },
        )
    }
}

/** 一行「标签 + 值」（值单行省略：邮箱/日期都短，长邮箱不挤爆行）。 */
@Composable
private fun InfoLine(label: String, value: String) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = JmailTokens.touchTargetMin),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Spacer(Modifier.width(JmailTokens.spacingMd))
        Text(
            text = value,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurface,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/** 续费入口：整行可点，语义标签挂在**可点击 Row** 上（不是 icon）。 */
@Composable
private fun RenewRow(onClick: () -> Unit) {
    val desc = stringResource(R.string.cd_vip_renew)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = JmailTokens.touchTargetMin)
            .clickable(onClick = onClick)
            .semantics { contentDescription = desc },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(
            Icons.AutoMirrored.Filled.OpenInNew,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.primary,
        )
        Spacer(Modifier.width(JmailTokens.spacingSm))
        Text(
            text = stringResource(R.string.vip_renew),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.primary,
        )
    }
}
