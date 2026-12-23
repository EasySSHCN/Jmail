# Android M2 列实现状态核查 v2（v0.8.1 重跑）

- 核查对象：`docs/01-产品方案.md:61-90` §2.1 功能矩阵 **M2 Android** 列（28 行）
- 基线：`docs/audit-android-m2.md`（2026-12-11，A=21/B=4/C=0/D=0，分母 25，84.0%）
- 分母依据：`docs/scope-rebaseline-v081.md` §二（厂商推送 S-01 = 未完成的范围内项，计入分母 D 档）
- 方式：**只读静态复核**（未跑 gradle/cargo/cargo test）；所有行号为本轮重新定位，未沿用基线行号
- 重跑时间：2026-12-12
- 路径缩写：`A/` = `android/app/src/main/kotlin/com/jmail/app/`；`C/` = `core/crates/`

## 0. 判定口径（沿用基线，不新增档）

| 档 | 定义 |
|---|---|
| **A** | UI 入口存在 + core 门面存在 + 二者有调用关系（渲染结果可达） |
| **B** | core 有实现，UI 无调用点（能力存在但不可达）；**必须能指名"只差哪一项外部件"**，指不出的降 C |
| **C** | 仅占位 / 隐藏（`exposed=false`、TODO、仅文案无逻辑），或替代实现但口径不符 |
| **D** | UI 与 core 两侧都找不到（零代码） |
| **A※** | 主体为 A，同行存在**子项**缺口。计数仍计 A，缺口单列 §5 |
| **N/A** | 方案 M2 列标 `—` 或「商店」，**不计入分母** |

分母 = 28 行 − 3 行 N/A（`—`×2 + 商店×1）= 25，**+ 厂商推送 1 行（S-01）= 26**。

## 1. 逐行判定表

| # | 功能 | 判定 | 证据(路径:行) | 与基线变化 |
|---|---|---|---|---|
| 1 | 账户·IMAP/POP3/SMTP 多账户 | **A** | `A/ui/wizard/WizardScreen.kt:89`（`exposed=true`）、`:94`（IMAP+应用专用密码）、`:102`（POP3）；`A/data/MailRepository.kt:465` addAccount；`C/jmail-api/src/lib.rs:1284` add_account | 不变 |
| 2 | 账户·OAuth2（Gmail/Outlook） | **B** | `A/ui/wizard/WizardScreen.kt:114-119`（O_AUTH2 档可选）；`C/jmail-api/src/lib.rs:1289`（无 `oauth2:` 前缀即拒）+ `:1054-1058`（缺 token 明确报错）；**门面仍缺**：`pub async fn.*oauth` 于 `lib.rs` = **0 命中**、`oauth2::` 于 `lib.rs` = **0 命中**（`login_with_oauth` 仅在 `C/jmail-sync/src/engine.rs:1804`） | **不变（B 保持）** |
| 3 | 账户·QQ/163/126/企业自建 | **A** | `A/ui/wizard/WizardScreen.kt:92-102`（预设档）；`A/data/MailRepository.kt:459` testConnection；`C/jmail-api/src/lib.rs:2893` test_connection | 不变 |
| 4 | 账户·JMAP 预留（UI 不露出） | **A** | `C/jmail-model/src/lib.rs:130`（`Provider::Jmap`）；`A/ui/wizard/WizardScreen.kt:89-121`（三档预设，无 JMAP 档） | 不变 |
| 5 | 账户·别名与身份切换、签名 | **A** | `A/ui/settings/IdentitySettingsScreen.kt:65`（listIdentities/upsert/delete）、`:175`（deleteIdentity）；`A/ui/compose/ComposeScreen.kt:216`（identityId 落参） | 不变 |
| 6 | 账户·免费账户数 / Pro 不限 | **A** | `A/ui/settings/SettingsScreen.kt:89-91`（`freeLimit ← repo.freeAccountLimit()`）、`:188-199`（摘要改「已用/上限」，超额 `settings_accounts_limit_reached`）；`A/data/MailRepository.kt:547`；`C/jmail-api/src/lib.rs:2885` free_account_limit + `:56` `FREE_ACCOUNT_LIMIT=5` | **B → A** |
| 7 | 同步·首次同步（90 天可选全量）/IDLE/增量 | **A** | `A/ui/wizard/WizardScreen.kt:164`（preset 状态）；`A/data/MailRepository.kt:490` syncAccountNow；`A/service/IdleForegroundService.kt:145` startIdle；`C/jmail-api/src/lib.rs:1428` sync_account、`:4288` start_idle | 不变 |
| 8 | 同步·后台收信（前台服务+周期） | **A** | `A/service/IdleForegroundService.kt:145`（startIdle）；`A/work/SyncScheduler.kt:42`（PeriodicWorkRequest）、`:46`（enqueueUniquePeriodicWork）；`A/work/SyncWorker.kt:18-21` | **口径迁移**：厂商推送子项拆为独立行 #29，本行只计前台服务+周期 |
| 9 | 同步·离线缓存、仅头优先按需下载正文 | **A** | `A/ui/read/ReadScreen.kt:470-479`（`LaunchedEffect`：`fetchState==HEADER_ONLY` 或正文空白 → `repo.messageBody(id)` 回填 `bodyText`/`safeHtml`）；`A/data/MailRepository.kt:549` messageBody；`C/jmail-api/src/lib.rs:4425` get_message_body | **B → A** |
| 10 | 同步·多端同步冲突提示 | **A** | `A/ui/mail/MailboxScreen.kt:176`（ConflictsBanner 挂载）、`:427`（组件定义）、`:435`（`repo.conflicts()`）、`:459`（横幅文案）；`C/jmail-api/src/lib.rs:4839` list_conflicts、`:4850` resolve_conflict | 不变 |
| 11 | 阅读·聚合收件箱、会话视图、账户色标 | **A※** | `A/ui/mail/MailboxScreen.kt:176`（聚合列表）；`A/ui/read/ReadScreen.kt:196-205`（会话视图）；`A/ui/components/JmailThreadRow.kt:85`（`avatarColor(avatarIndex)` → `MailboxScreen.kt:862` `index % 3`） | 不变（**色标子项仍 B**，见 §5） |
| 12 | 阅读·全文搜索（FTS5）+ 搜索语法 | **A** | `A/ui/search/SearchScreen.kt:72`（防抖 → searchThreads）；`C/jmail-api/src/lib.rs:1997` search_threads | 不变 |
| 13 | 阅读·快捷键 + 命令面板 | **N/A** | M2 列 = `—`（实现反而存在：`JmailCommandPalette.kt` + Ctrl+K） | 不计分母 |
| 14 | 阅读·过滤器与规则 | **A** | `A/ui/settings/RulesScreen.kt:87`（listRules）、`:179`（setRuleEnabled）、`:231`（createRule） | 不变 |
| 15 | 阅读·标签、稍后处理、批量操作 | **A** | `A/ui/settings/LabelsScreen.kt:165`（deleteLabel）、`:288`（createLabel）；`A/ui/settings/SnoozeScreen.kt:88`（unsnoozeThread）；`A/ui/components/JmailBatchBar.kt:53` | 不变 |
| 16 | 撰写·HTML/纯文本、附件、定时发送 | **A**（子项 D 已清零） | 切换：`A/ui/compose/ComposeScreen.kt:531-565`（纯文本/HTML 源码 FilterChip）；下发：`:221-224` `bodyHtml`（`htmlToPlainFallback` 兜底 `bodyText`）；core 入参：`C/jmail-api/src/records.rs:248` `ComposeInput.body_html`；MIME：`C/jmail-mail/src/lib.rs:3273`（`alternative_block`）、`:3300`（`build_outgoing_html` → multipart/alternative）；发送：`C/jmail-api/src/lib.rs:2320`；草稿：`records.rs:615` + `lib.rs:2096`；回归：`C/jmail-api/tests/r034_html_compose_test.rs`（断言真实 SMTP DATA 双部件 + 纯文本回归 + 草稿往返） | **子项 D → 消失**（本行原 A※ 现有证据不再有缺口） |
| 17 | 撰写·大附件提示（>服务器限额） | **A** | `A/ui/compose/AttachmentSizeAdvice.kt:47`（shouldWarn）；`A/ui/compose/ComposeScreen.kt:585-587` | 不变（仍按经验阈值，见 §5） |
| 18 | 安全·TLS 强校验（不可远程关闭） | **A** | `C/jmail-api/src/lib.rs:1043-1045`（`plaintext_allowed` 闸门）；`A/ui/wizard/WizardScreen.kt`（SSL/STARTTLS 二选，无「关闭校验」项） | 不变 |
| 19 | 安全·凭据系统级加密（Keystore） | **A** | `A/data/KeystoreBridge.kt:28`（AndroidKeyStore）、`:73`（Cipher）；`C/jmail-api/src/lib.rs:2515` keystore_kind | 不变 |
| 20 | 安全·反钓鱼提示 | **A** | `A/ui/read/RiskBanner.kt:67`（三态横幅）、`:76`；`ReadScreen.kt` 会话级 riskFlags 并集 | 不变 |
| 21 | 安全·远程图片默认不加载 + 图片代理 | **A** | `A/ui/read/ImageProxy.kt:194`（buildInlineHtml）；`A/ui/read/ReadScreen.kt:496`（经 repo 取字节内联）；`C/jmail-api/src/lib.rs:2834` fetch_remote_image | 不变 |
| 22 | 安全·E2E（OpenPGP + Autocrypt） | **N/A** | M2 列 = `—`（core 侧已具备 pgp_* 门面，UI 无入口——符合方案） | 不计分母 |
| 23 | 安全·应用锁/生物识别锁 | **A** | `A/security/AppLock.kt:96`（AuthenticationCallback）、`:108`（BiometricPrompt） | 不变 |
| 24 | 外观·简繁英 + 深色 + 主题 | **A** | `A/ui/settings/SettingsScreen.kt:152-167`（外观/语言行）；`A/ui/settings/AppearanceSettingsScreen.kt:34`（fontScale）、`:46`（三态主题） | 不变 |
| 25 | 运维·自更新 | **N/A** | M2 列 = 「商店」（`A/ui/settings/AboutScreen.kt:121` 仅做 latest.json 版本比较，不做自装/回滚） | 不计分母 |
| 26 | 运维·子系统日志（脱敏）+ 诊断包 | **A** | `A/ui/settings/DiagnosticsScreen.kt:122`（预览）、`:181`（`DiagLog.maskEmail`）；`A/data/DiagLog.kt:41,46` | 不变 |
| 27 | 运维·数据导出（EML/MBOX）+ 备份/恢复 | **A** | `A/ui/settings/BackupScreen.kt:86`（backupTo）、`:111`（restoreFrom）、`:140`（exportMbox）、`:169`（exportEml）；`C/jmail-api/src/lib.rs:4511/4608/4630/4658` | 不变 |
| 28 | 商业·Pro 账号/激活码/许可管理 | **B** | `C/jmail-api/src/lib.rs:3553` register_device、`:3601` list_devices、`:3607` deactivate_device；`grep '激活\|license\|registerDevice'` 于 `A/` = 0 命中 | 不变（◐ 预留口径） |
| 29 | 通知·厂商推送（华为 HMS/小米/OPPO/vivo） | **D** | `grep -E 'firebase\|FCM\|HmsInstanceId\|MiPush\|pushToken\|hmscore'` 于 `A/` = **0 命中**；`build.gradle.kts` 无推送 SDK 依赖 | **新增行（S-01，D 档）** |

## 2. 计数与两个百分比

| 档 | 行数 | 行号 |
|---|---|---|
| **A** | **23** | 1,3,4,5,6,7,8,9,10,11※,12,14,15,16,17,18,19,20,21,23,24,26,27 |
| **B** | **2** | 2（OAuth2）、28（Pro） |
| **C** | **0** | — |
| **D** | **1** | 29（厂商推送，新增） |
| N/A（不计分母） | 3 | 13、22、25 |
| **判定行合计（分母）** | **26** | 23+2+0+1 |

```
A 完成率   = A / 26 = 23 / 26 = 88.5%
A+B 可用率 = (A+B) / 26 = 25 / 26 = 96.2%
```

对照 `docs/01-产品方案.md:109`「功能对齐 M1 ≥95%」门禁：
- 按 **A 口径 88.5%** → **未达**（差 6.5 个百分点；基线时差 11 个百分点）
- 按 **A+B 口径 96.2%** → **达标**（B 档两项均有具名外部件，见 §4）

> 分母已按 `docs/scope-rebaseline-v081.md` 固定为 **26**；未回退 25。

## 3. 与基线的判定变化（逐处）

| 行 | 项 | 基线 | 本轮 | 依据 |
|---|---|---|---|---|
| 6 | 免费账户数额度展示 | B | **A** | `SettingsScreen.kt:89-91,188-199` 已把摘要从「账户数」改为「已用/上限」，超额给专门文案；`MailRepository.kt:547` 提供调用点（基线时 `grep freeAccountLimit` = 0 命中） |
| 9 | 仅头优先按需下载正文 | B | **A** | `ReadScreen.kt:470-479` 新增 `LaunchedEffect`：`HEADER_ONLY` 或正文空白时调 `repo.messageBody`，结果覆盖 `bodyText`/`safeHtml`（基线时 `grep getMessageBody\|headerOnly` = 0 命中） |
| 16 | HTML 撰写（原为行内**子项 D**） | A※（子项 D） | **A（无子项缺口）** | `records.rs:248` + `jmail-mail:3273,3300` + `lib.rs:2320` + `ComposeScreen.kt:221-224,531-565` + `r034_html_compose_test.rs` 全链路打通；基线 P0-3 闭合 |
| 29 | 厂商推送 | （基线段内子项，未计分母） | **D（新增行，计分母）** | `scope-rebaseline-v081.md` §二评审结论；代码侧 grep = 0，属零实现 |
| 8 | 后台收信 | A※（子项缺推送） | **A**（推送拆出） | 行内不再含推送子项，避免与 #29 重复计分 |
| 2 | OAuth2 | B | **B（不变）** | 门面 `pub async fn.*oauth` 仍 0 命中；本轮 `R-20261211-033` 只在 `add_account` 加了拒绝侧（`lib.rs:1289`） |

> 注：`WizardScreen.kt:110` 注释写「R-20261211-026：门面已接 `login_with_oauth`」，与代码不符——`login_with_oauth` 仍在 `jmail-sync/engine.rs`，`jmail-api` 无导出。判定以调用面为准，该注释属**陈旧注释**，建议随下次改动一并更正。

## 4. B 档逐项：就位证据 + 缺的具体外部件

| # | 项 | 已就位证据 | 只差哪一项外部件 |
|---|---|---|---|
| 1 | OAuth2 授权流（行 2） | 协议层全链路 `C/jmail-protocol/src/oauth2.rs`（`authorize_url`/`exchange_code`/`refresh_token`/PKCE `code_challenge_s256`）；登录侧 `C/jmail-sync/src/engine.rs:1804` login_with_oauth、`:1811` login_xoauth2；`C/jmail-api/src/lib.rs:1289` 已确立 `oauth2:` 前缀凭据契约、`:1054-1058` 已给「缺 access token」明确文案 | ① **门面导出**（我方代码，约 1–2 天）② **Google / Microsoft 的 CLIENT_ID + CLIENT_SECRET**（外部，`scope-rebaseline-v081.md` E-01） |
| 2 | Pro 账号/激活码/许可管理（行 28） | `C/jmail-api/src/lib.rs:3553/3601/3607`（设备注册/列举/注销）；方案 M2 列本为 `◐ 预留` | ① **激活码/许可校验服务端**（外部）② UI 面（我方代码；方案允许 ◐ 预留，本版不排期） |

## 5. A※ 与子项缺口（不计入 B/C/D，但仍在账上)

| 行 | 缺口 | 证据 |
|---|---|---|
| 11 聚合/会话/色标 | 账户色标未用 `account.color`，头像色按行序号（`index%3`）取；抽屉未读数恒 `null` | `A/ui/components/JmailThreadRow.kt:85`（`avatarColor(avatarIndex)`）；`A/ui/mail/MailboxScreen.kt:862`（`index % 3`）、`:561`（avatarIndex= 列表序号）；`C/jmail-api/src/records.rs:106` `AccountSummaryRecord.color` 未被引用 |
| 17 大附件提示 | 用 25MB 经验阈值 + base64 膨胀估算，core 未暴露服务器 SIZE 上限；只提示不阻断 | `A/ui/compose/AttachmentSizeAdvice.kt:47`；`ComposeScreen.kt:585-587` |
| 15 标签/稍后/批量 | 批量与会话级打标签为逐封调用（core 无 thread 级 API） | `A/data/MailRepository.kt:398-404,769-776` |
| 14 过滤器与规则 | `update_rule` 零 UI 调用点（无规则编辑/排序） | `grep updateRule` 于 `A/` = 0 |

## 6. 复现命令（工作目录 = Jmail/，PowerShell）

```powershell
# ① 本轮两项 B→A 的调用点（期望非 0）
Select-String android\app\src\main\kotlin\com\jmail\app -Pattern 'freeAccountLimit|messageBody' -Recurse
# ② OAuth2 门面仍缺（期望 0）
(Select-String core\crates\jmail-api\src\lib.rs -Pattern 'pub async fn[^\n]*oauth').Count   # 0
(Select-String core\crates\jmail-api\src\lib.rs -Pattern 'oauth2::').Count                 # 0
# ③ 厂商推送仍零实现（期望 0）
(Get-ChildItem android\app\src\main\kotlin -Recurse -Filter *.kt |
  Select-String -Pattern 'firebase|FCM|HmsInstanceId|MiPush|pushToken').Count               # 0
# ④ HTML 撰写链路
Select-String core\crates\jmail-mail\src\lib.rs -Pattern 'alternative_block|build_outgoing_html'
Select-String android\app\src\main\kotlin\com\jmail\app\ui\compose\ComposeScreen.kt -Pattern 'bodyHtml|compose_format_html'
```

## 7. 核查边界

- 只读静态分析：未跑 `./gradlew`、未跑 `cargo test`、未连真机。`A` = 代码层接线完整，**不等同真机通过**（M2 硬指标中的冷启动 ≤2s、搜索 ≤200ms、≤5 分钟到达需真机实测）。
- 行号为本轮用 `Select-String` 重新定位（基线行号已因 `9795274`/`b6230c6`/`27bdbe0` 等提交漂移，禁止直接复用）。
- 本文件为新增产物，未改动任何业务代码、未提交 git。
