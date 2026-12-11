package com.jmail.app.ui.settings

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.jmail.app.R
import com.jmail.app.data.MailRepository
import com.jmail.app.ui.theme.JmailTokens
import kotlinx.coroutines.launch
import uniffi.jmail_api.FolderRecord
import uniffi.jmail_api.LabelRecord
import uniffi.jmail_api.RuleActionSpec
import uniffi.jmail_api.RuleConditionSpec
import uniffi.jmail_api.RuleInput
import uniffi.jmail_api.RuleRecord

/**
 * 规则管理（R-20261211-019 ①：core 规则引擎已实装但 Android 端「零 UI」）。
 *
 * 为什么这页是必需的：规则是**会替用户动邮件**的自动化（移动/标记/删除/通知），
 * 用户看不到规则列表就无法判断"我的邮件为什么自己跑了"，也没有任何关闭误伤规则的出口。
 *
 * 数据面全部走 core 门面（AGENTS 红线 2，零 SQL）：
 * `listRules(accountId)` / `createRule(RuleInput)` / `deleteRule(id)` / `setRuleEnabled(id, on)`。
 *
 * 形参口径与 core `jmail-rules` 对齐：
 * - 条件 `field` ∈ subject / from / to / has_attachment / risk_flags；`op` ∈ contains /
 *   equals / starts_with / is_set；多个条件是 **AND**；
 * - 动作 `kind` ∈ move_to_folder / mark_read / mark_starred / add_label / delete_local / notify；
 *   `param` 对 move_to_folder = 目标文件夹 rowid 字符串，add_label = 标签 id，其余空。
 *
 * 首版刻意只做「一条件 + 一动作」的常见形态（单条件足够覆盖"某发件人 → 移到某夹"这类主力场景）；
 * 多条件/多动作用于高级编排，登记为后续波次（见交付报告遗留）。
 */
@Composable
fun RulesScreen(repo: MailRepository, onBack: () -> Unit) {
    val scope = rememberCoroutineScope()
    val scheme = MaterialTheme.colorScheme
    val state by repo.state.collectAsState()

    // 作用域：null = 全局规则；否则为某账户（core RuleInput.accountId）
    var scopeAccountId by remember { mutableStateOf<Long?>(null) }
    var rules by remember { mutableStateOf<List<RuleRecord>?>(null) }
    var folders by remember { mutableStateOf<List<FolderRecord>>(emptyList()) }
    var labels by remember { mutableStateOf<List<LabelRecord>>(emptyList()) }
    var createOpen by remember { mutableStateOf(false) }

    suspend fun reload() {
        rules = repo.listRules(scopeAccountId)
        // 文件夹/标签只用于「动作参数」下拉：全局规则下给全部账户的文件夹（core 按命中邮件所属
        // 账户解析 rowid，用户挑的是具体某个夹，语义无歧义）
        folders = state.folders.filter { scopeAccountId == null || it.accountId == scopeAccountId }
        labels = scopeAccountId?.let { repo.labels(it) } ?: emptyList()
    }

    LaunchedEffect(scopeAccountId, state.accounts) { reload() }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .navigationBarsPadding(),
    ) {
        JmailSubPageBar(title = stringResource(R.string.rules_title), onBack = onBack)

        // 作用域切换（全局 / 各账户）：改变 core 查询的 accountId
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = JmailTokens.gutterEdge, vertical = JmailTokens.spacingSm),
            horizontalArrangement = Arrangement.spacedBy(JmailTokens.spacingSm),
        ) {
            OutlinedButton(onClick = { scopeAccountId = null }) {
                Text(
                    text = stringResource(R.string.rules_scope_global),
                    color = if (scopeAccountId == null) scheme.primary else scheme.onSurfaceVariant,
                )
            }
            state.accounts.forEach { acc ->
                OutlinedButton(onClick = { scopeAccountId = acc.id }) {
                    Text(
                        text = acc.displayName?.takeIf { it.isNotBlank() } ?: acc.email,
                        color = if (scopeAccountId == acc.id) scheme.primary else scheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = JmailTokens.gutterEdge, vertical = JmailTokens.spacingSm),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = stringResource(R.string.rules_section),
                style = MaterialTheme.typography.titleMedium,
                color = scheme.primary,
                modifier = Modifier.weight(1f),
            )
            TextButton(onClick = { createOpen = true }) {
                Icon(Icons.Filled.Add, contentDescription = null, modifier = Modifier.width(18.dp))
                Spacer(Modifier.width(JmailTokens.spacingXs))
                Text(stringResource(R.string.rules_add))
            }
        }

        val list = rules
        when {
            list == null -> HintText(stringResource(R.string.list_loading))
            list.isEmpty() -> HintText(stringResource(R.string.rules_empty))
            else -> list.forEach { rule ->
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = JmailTokens.gutterEdge, vertical = JmailTokens.spacingSm),
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            text = rule.name,
                            style = MaterialTheme.typography.bodyMedium,
                            fontWeight = FontWeight.SemiBold,
                            color = scheme.onSurface,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                        Text(
                            text = stringResource(R.string.rules_priority, rule.priority.toInt()),
                            style = MaterialTheme.typography.labelMedium,
                            color = scheme.onSurfaceVariant,
                        )
                        Spacer(Modifier.width(JmailTokens.spacingSm))
                        // 开关即时落库（setRuleEnabled）：用户关掉误伤规则应当立刻生效
                        Switch(
                            checked = rule.enabled,
                            onCheckedChange = { on ->
                                scope.launch {
                                    repo.setRuleEnabled(rule.id, on)
                                    reload()
                                }
                            },
                        )
                        IconButton(onClick = {
                            scope.launch {
                                repo.deleteRule(rule.id)
                                reload()
                            }
                        }) {
                            Icon(
                                Icons.Filled.Delete,
                                contentDescription = stringResource(R.string.rules_delete),
                                tint = scheme.error,
                            )
                        }
                    }
                    // 条件/动作的可读摘要（原文 key 直译：避免与 core 语义漂移）
                    val cond = rule.conditions.firstOrNull()
                    val act = rule.actions.firstOrNull()
                    Text(
                        text = buildString {
                            if (cond != null) {
                                append(conditionLabel(cond))
                            } else {
                                append(stringResource(R.string.rules_no_condition))
                            }
                            append(" → ")
                            if (act != null) append(actionLabel(act, folders, labels)) else
                                append(stringResource(R.string.rules_no_action))
                        },
                        style = MaterialTheme.typography.labelMedium,
                        color = scheme.onSurfaceVariant,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                JmailSettingDivider()
            }
        }
        Spacer(Modifier.height(JmailTokens.spacingXl))
    }

    if (createOpen) {
        RuleCreateDialog(
            accountId = scopeAccountId,
            folders = folders,
            labels = labels,
            onDismiss = { createOpen = false },
            onCreate = { input ->
                scope.launch {
                    repo.createRule(input)
                    createOpen = false
                    reload()
                }
            },
        )
    }
}

/** 新建规则对话框：名称 + 优先级 + trigger + 单条件 + 单动作 + 命中后短路。 */
@Composable
private fun RuleCreateDialog(
    accountId: Long?,
    folders: List<FolderRecord>,
    labels: List<LabelRecord>,
    onDismiss: () -> Unit,
    onCreate: (RuleInput) -> Unit,
) {
    val scheme = MaterialTheme.colorScheme
    var name by remember { mutableStateOf("") }
    var priority by remember { mutableStateOf("100") }
    var trigger by remember { mutableStateOf("incoming") }
    var field by remember { mutableStateOf("subject") }
    var op by remember { mutableStateOf("contains") }
    var value by remember { mutableStateOf("") }
    var actionKind by remember { mutableStateOf("mark_read") }
    var actionParam by remember { mutableStateOf<String?>(null) }
    var stopProcessing by remember { mutableStateOf(false) }
    var menuFor by remember { mutableStateOf<String?>(null) }

    val fields = listOf("subject", "from", "to", "has_attachment", "risk_flags")
    val ops = listOf("contains", "equals", "starts_with", "is_set")
    val actions = listOf(
        "move_to_folder", "mark_read", "mark_starred", "add_label", "delete_local", "notify",
    )

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.rules_add)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(JmailTokens.spacingSm)) {
                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it },
                    label = { Text(stringResource(R.string.rules_field_name)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    value = priority,
                    onValueChange = { priority = it.filter { ch -> ch.isDigit() }.take(4) },
                    label = { Text(stringResource(R.string.rules_field_priority)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                // trigger：下拉三项（incoming 收到时 / manual 手动执行 / both）
                PickerRow(
                    label = stringResource(R.string.rules_field_trigger),
                    value = trigger,
                    options = listOf("incoming", "manual", "both"),
                    expanded = menuFor == "trigger",
                    onExpand = { menuFor = "trigger" },
                    onDismiss = { menuFor = null },
                    onPick = { trigger = it; menuFor = null },
                )
                PickerRow(
                    label = stringResource(R.string.rules_field_when),
                    value = field,
                    options = fields,
                    expanded = menuFor == "field",
                    onExpand = { menuFor = "field" },
                    onDismiss = { menuFor = null },
                    onPick = { field = it; menuFor = null },
                )
                PickerRow(
                    label = stringResource(R.string.rules_field_op),
                    value = op,
                    options = ops,
                    expanded = menuFor == "op",
                    onExpand = { menuFor = "op" },
                    onDismiss = { menuFor = null },
                    onPick = { op = it; menuFor = null },
                )
                if (op != "is_set" && field != "has_attachment") {
                    OutlinedTextField(
                        value = value,
                        onValueChange = { value = it },
                        label = { Text(stringResource(R.string.rules_field_value)) },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                PickerRow(
                    label = stringResource(R.string.rules_field_action),
                    value = actionKind,
                    options = actions,
                    expanded = menuFor == "action",
                    onExpand = { menuFor = "action" },
                    onDismiss = { menuFor = null },
                    onPick = { actionKind = it; actionParam = null; menuFor = null },
                )
                // 动作参数（仅两类需要）：移动目标文件夹 / 加标签
                when (actionKind) {
                    "move_to_folder" -> PickerRow(
                        label = stringResource(R.string.rules_field_param),
                        value = folders.firstOrNull { it.id.toString() == actionParam }?.displayName
                            ?: stringResource(R.string.rules_pick_folder),
                        options = folders.map { it.displayName },
                        expanded = menuFor == "param",
                        onExpand = { menuFor = "param" },
                        onDismiss = { menuFor = null },
                        onPick = { picked ->
                            actionParam = folders.firstOrNull { it.displayName == picked }?.id?.toString()
                            menuFor = null
                        },
                    )
                    "add_label" -> PickerRow(
                        label = stringResource(R.string.rules_field_param),
                        value = labels.firstOrNull { it.id.toString() == actionParam }?.name
                            ?: stringResource(R.string.rules_pick_label),
                        options = labels.map { it.name },
                        expanded = menuFor == "param",
                        onExpand = { menuFor = "param" },
                        onDismiss = { menuFor = null },
                        onPick = { picked ->
                            actionParam = labels.firstOrNull { it.name == picked }?.id?.toString()
                            menuFor = null
                        },
                    )
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        text = stringResource(R.string.rules_stop_processing),
                        style = MaterialTheme.typography.bodySmall,
                        color = scheme.onSurface,
                        modifier = Modifier.weight(1f),
                    )
                    Switch(checked = stopProcessing, onCheckedChange = { stopProcessing = it })
                }
                if (accountId == null) {
                    Text(
                        text = stringResource(R.string.rules_global_note),
                        style = MaterialTheme.typography.labelMedium,
                        color = scheme.onSurfaceVariant,
                    )
                }
            }
        },
        confirmButton = {
            TextButton(
                enabled = name.isNotBlank(),
                onClick = {
                    onCreate(
                        RuleInput(
                            accountId = accountId,
                            name = name.trim(),
                            priority = priority.toLongOrNull() ?: 100L,
                            trigger = trigger,
                            conditions = listOf(
                                RuleConditionSpec(
                                    field = field,
                                    op = op,
                                    value = value.takeIf { it.isNotBlank() },
                                ),
                            ),
                            actions = listOf(
                                RuleActionSpec(kind = actionKind, param = actionParam),
                            ),
                            stopProcessing = stopProcessing,
                        ),
                    )
                },
            ) {
                Text(stringResource(R.string.dialog_confirm))
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) { Text(stringResource(R.string.dialog_cancel)) }
        },
    )
}

/** 一行「标签 + 当前值 + 下拉」选择器（规则对话框与身份页共用形态）。 */
@Composable
private fun PickerRow(
    label: String,
    value: String,
    options: List<String>,
    expanded: Boolean,
    onExpand: () -> Unit,
    onDismiss: () -> Unit,
    onPick: (String) -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(JmailTokens.settingRowHeight)
            .clickable(onClick = onExpand),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Spacer(Modifier.width(JmailTokens.spacingSm))
        androidx.compose.foundation.layout.Box(modifier = Modifier.weight(1f)) {
            Text(
                text = value,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.clickable(onClick = onExpand),
            )
            DropdownMenu(expanded = expanded, onDismissRequest = onDismiss) {
                options.forEach { option ->
                    DropdownMenuItem(
                        text = { Text(option, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                        onClick = { onPick(option) },
                    )
                }
            }
        }
    }
}

/** 条件可读文案（field/op 保留原文，避免与 core 语义漂移；值直出）。 */
@Composable
private fun conditionLabel(spec: RuleConditionSpec): String = when (spec.op) {
    "is_set" -> "${spec.field} is set"
    else -> "${spec.field} ${spec.op} ${spec.value.orEmpty()}"
}

/** 动作可读文案（move_to_folder / add_label 尽量翻译成文件夹名/标签名）。 */
@Composable
private fun actionLabel(
    spec: RuleActionSpec,
    folders: List<FolderRecord>,
    labels: List<LabelRecord>,
): String = when (spec.kind) {
    "move_to_folder" -> {
        val name = folders.firstOrNull { it.id.toString() == spec.param }?.displayName
        stringResource(R.string.rules_action_move, name ?: spec.param.orEmpty())
    }
    "add_label" -> {
        val name = labels.firstOrNull { it.id.toString() == spec.param }?.name
        stringResource(R.string.rules_action_label, name ?: spec.param.orEmpty())
    }
    else -> spec.kind
}
