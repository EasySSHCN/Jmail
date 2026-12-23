# Android M2 列实现状态核查（对照 `docs/01-产品方案.md` §2.1）

- 核查对象：`docs/01-产品方案.md:61-90` 功能矩阵 **M2 Android** 列（§2.1 表，第 61 行表头 / 第 90 行末行）
- 核查方式：只读静态分析（未跑 gradle/cargo）。UI 入口 → `android/app/src/main/kotlin/com/jmail/app/`；core 门面 → `core/crates/jmail-api/src/lib.rs`；接线 → UI 是否调用 `MailRepository`/`CoreRuntime` 中对应方法
- 核查时间：2026-12-11

## 0. 判定口径

| 档 | 定义 |
|---|---|
| **A** | 已实现且可用：UI 入口存在 + core 门面存在 + 二者有调用关系 |
| **B** | core 有实现，UI 无调用点（能力存在但不可达） |
| **C** | 仅占位/隐藏（`exposed=false`、TODO、字符串存在但无逻辑） |
| **D** | UI 与 core 两处都找不到 |

补充约定：

- **`A※`** = 主体能力为 A，但同一行内存在子项缺口（缺口在「差距/备注」列写明，并在 §5 单列）。计数仍计入 A。
- **N/A** = M2 列本身为 `—` 或「商店」（方案不要求 App 内实现），不参与完成率计算。
- 「M2 要求」列照抄方案原文；`同` 指方案写「同」（= 与 M1 同口径 5 个免费账户 / Pro 不限）。

## 1. 逐行判定表

| 功能域 | 功能 | M2 要求 | 判定 | 证据(路径:行) | 差距/备注 |
|---|---|---|---|---|---|
| 账户 | IMAP/POP3/SMTP 多账户 | ✅ | **A** | `android/app/src/main/kotlin/com/jmail/app/ui/wizard/WizardScreen.kt:92-105`（IMAP/POP3 两档预设）· `.../data/MailRepository.kt:464`（addAccount）· `core/crates/jmail-api/src/lib.rs:1284`（add_account）· `lib.rs:2806`（list_accounts） | 无账户编辑/删除入口：`update_account_secret`（`lib.rs:1249`）与 `delete_account`（`lib.rs:2962`）零 UI 调用点（`grep updateAccountSecret\|deleteAccount` 于 android/ = 0 命中） |
| 账户 | OAuth2：Gmail、Outlook | ✅ | **B** | 入口：`WizardScreen.kt:114-120`（`exposed` 默认 true，`WizardScreen.kt:89`）· XOAUTH2 登录：`lib.rs:2861`、`lib.rs:1475`· 无 token 明确报错：`lib.rs:1054-1058`· `login_with_oauth` 仅在 `core/crates/jmail-sync/src/engine.rs:1804`· 协议层 `core/crates/jmail-protocol/src/oauth2.rs`（36KB）未被门面引用（`grep "oauth2::"` 于 lib.rs = 0 命中） | 缺「浏览器授权 → code/token 交换」链路与 CLIENT_ID 注入；选该档必然得到「尚未完成授权：缺少 access token」。UI 侧 `WizardScreen.kt:486` 对 OAuth2 故意不提供口令输入框，属已知设计 |
| 账户 | QQ/163/126/企业自建（授权码/密码向导） | ✅ | **A** | `WizardScreen.kt:92-97`（IMAP+应用专用密码档）· `WizardScreen.kt:217-245`（secret/端口/security 组装）· `MailRepository.kt:458`（testConnection）· `lib.rs:2831`（test_connection，IMAP/SMTP 分探） | 企业自建复用 IMAP 档，无独立预设/自动发现（可接受，方案未要求发现） |
| 账户 | JMAP 预留接口（feature gate，UI 不露出） | ◐ | **A** | `core/crates/jmail-model/src/lib.rs:130`（`Provider::Jmap`）· `core/crates/jmail-sync/src/engine.rs:1356`（`SyncBranch::NotImplemented`）· `WizardScreen.kt:90-121`（仅三档预设，无 JMAP） | 符合 ◐ 口径（预留 + 不露出）；`jmail-api` 无 JMAP 门面，属预期 |
| 账户 | 别名与身份切换、签名 | ✅ | **A** | `.../ui/settings/IdentitySettingsScreen.kt:80,175,202`（列出/删除/保存）· `.../ui/compose/ComposeScreen.kt:434-467`（身份下拉切换）、`:472-492`（签名提示）· `MailRepository.kt:577,734`· `lib.rs:4779,4785,4810` | 签名由 core `do_send_mail` 自动拼接，UI 只提示不预填（`SignaturePlan.kt:26`、`ComposeScreen.kt:470-471` 注释口径） |
| 账户 | 免费账户数 / Pro 不限 | 同（5 / Pro） | **B** | 强制：`lib.rs:56`（`FREE_ACCOUNT_LIMIT = 5`）、`lib.rs:1285-1289`（超额拒绝原文）· 门面：`lib.rs:2823`（free_account_limit）· `grep freeAccountLimit` 于 android/ = 0 命中（唯一命中是 `ui/nav/JmailDrawer.kt:119` 的注释） | 上限由 core 硬拦、错误原文可浮出；但无 UI 展示「3/5 账户」，Pro 不限档属 M4 |
| 同步 | 首次同步（近 90 天可选全量）、IDLE、增量 | ✅ | **A** | 窗口三档：`WizardScreen.kt:62-67,515-521`（30/90/全量 → `PrefsStore`）· 同步：`MailRepository.kt:489`（syncAccountNow）· `lib.rs:1417`（sync_account，增量/UID 窗口）· IDLE：`lib.rs:4208`（start_idle） | — |
| 同步 | 后台收信（前台服务+周期+厂商推送） | ✅ | **A※** | 前台服务：`.../service/IdleForegroundService.kt:145`（startIdle）、`:156`、`:256`· 周期：`.../work/SyncScheduler.kt:46`（WorkManager 唯一周期任务）· `.../work/SyncWorker.kt:18-21` | **子项缺**：厂商推送 / FCM 未接（`grep firebase\|FCM\|hms\|mipush` 于 android/ = 0 命中，仅命中导航 `push()`）。方案硬指标 `docs/01-产品方案.md:109` 明确要求 Play 版 FCM ≤1 分钟 |
| 同步 | 离线缓存、仅头优先按需下载正文 | ✅ | **B** | 离线缓存：`lib.rs:1543`（list_threads 读本地 SQLCipher 库）、`lib.rs:1921`（get_message）· 仅头：`core/crates/jmail-sync/src/engine.rs:1292`（`FetchState::HeaderOnly`）· 补拉门面：`lib.rs:4345`（get_message_body，含「正文补拉需联网」原文）· `grep getMessageBody\|补拉\|headerOnly` 于 android/ = 0 命中 | 离线读/搜正常；**打开 header_only 邮件不会补拉正文** → 该封正文空白（`ReadScreen.kt:197-204` 只读 `listThreadMessages`/`getMessage` 的 `bodyText`，无补拉分支） |
| 同步 | 多端同步冲突提示 | ✅ | **A** | `.../ui/mail/MailboxScreen.kt:435`（conflicts）、`:459-515`（横幅 + 保留本地/远端）· `MailRepository.kt:826,831`· `lib.rs:4759,4770` | — |
| 阅读与整理 | 聚合收件箱、会话视图、账户色标 | ✅ | **A※** | 聚合：`MailRepository.kt:97`（`currentFolderId` 默认 null）、`:180-205`（各账户分页合并按 lastAt 排序）· 会话：`.../ui/read/ReadScreen.kt:196-205`· 色标：`.../ui/components/JmailThreadRow.kt:85`（`avatarColor(index)`）+ `MailboxScreen.kt:862-865`（index % 3） | **子项 = B（账户色标）**：core 有 `AccountSummaryRecord.color`（`core/crates/jmail-api/src/records.rs:106`）与 `AccountConfig.color`（`:13`），UI 未使用该字段，头像色按行序号取；另抽屉未读数恒 `null`（`ui/nav/JmailDrawer.kt:119`，`folder_unread_counts_json`（`lib.rs:3872`）零调用点） |
| 阅读与整理 | 全文搜索（FTS5）+ 搜索语法 | ✅ | **A** | `.../ui/search/SearchScreen.kt:63-76`（300ms 防抖 → searchThreads）、`:97-99`（from:/to:/subject:/has:attachment/is:unread chips）· `lib.rs:1986`（search_threads）· 性能：`core/crates/jmail-store/tests/r028_search_perf_test.rs`（p95=23ms，已知事实） | 搜索历史 / 结果内二次筛选后置（`SearchScreen.kt:48` 注释登记） |
| 阅读与整理 | 快捷键 + 命令面板 | — | **N/A** | 实现反而存在：`.../ui/components/JmailCommandPalette.kt:56` + `ui/nav/JmailApp.kt:788`（Ctrl+K） | M2 方案为 `—`，不计入完成率；桌面专属能力提前落地，无害 |
| 阅读与整理 | 过滤器与规则（条件/动作/顺序） | ✅ | **A** | `.../ui/settings/RulesScreen.kt:87`（listRules）、`:179`（setRuleEnabled）、`:186`（deleteRule）、`:231`（createRule）、`:198-215`（条件/动作摘要）· `lib.rs:3301,3307,3349,3358` | 无规则编辑/排序 UI：`update_rule`（`lib.rs:3328`）零调用点（`grep updateRule` 于 android/ = 0 命中）；「顺序」由 core priority 决定，用户不可调 |
| 阅读与整理 | 标签、稍后处理、批量操作 | ✅ | **A** | 标签：`.../ui/settings/LabelsScreen.kt:75,80,288` · 稍后：`.../ui/settings/SnoozeScreen.kt:45,88` + `.../ui/components/JmailThreadActions.kt:170` · 批量：`ui/nav/JmailApp.kt:286-324` + `.../ui/components/JmailBatchBar.kt:53`（挂载于 `JmailApp.kt:541`）· `lib.rs:4616,4733,4751` | 批量 = 逐封 `moveMessage`（core 无 thread 级 API，`MailRepository.kt:398-404`）；会话级打标签同样逐封（`MailRepository.kt:769-776`） |
| 撰写 | HTML/纯文本、附件拖放、定时发送 | ✅ | **A※** | 附件：`.../ui/compose/ComposeScreen.kt:530`（SAF 多选）、`:710-719`（真实附件入参）· `lib.rs:2171`（send_mail_with_attachments）· 定时：`ComposeScreen.kt:662` + `lib.rs:2369`（schedule_send）· HTML：`records.rs:235-250`（ComposeInput 只有 `body_text`）；`ComposeScreen.kt:517-523` 为纯文本 `OutlinedTextField` | **子项 = D（HTML 撰写）**：core 门面无 HTML 正文入参，UI 无富文本编辑器（`grep html` 于 ComposeScreen = 0 命中）；手机端「附件拖放」以 SAF 选择等价实现 |
| 撰写 | 大附件提示（>服务器限额） | ✅ | **A** | `.../ui/compose/AttachmentSizeAdvice.kt:48`（shouldWarn）+ `ComposeScreen.kt:585-587` · `lib.rs:2171` 侧 base64 投递 | core 不暴露服务器 SIZE 上限 → 用 25MB 经验阈值 + base64 膨胀估算，只提示不阻断（`ComposeScreen.kt:582-584` 注释） |
| 安全 | TLS 强校验（不可远程关闭） | ✅ | **A** | `lib.rs:1044`（`plaintext_allowed` 拒绝 OAuth+明文）、`lib.rs:2849,2882`（连通性测试同判）· `WizardScreen.kt:439`（SSL 开关 = SSL/STARTTLS 二选）· `WizardScreen.kt:442`（明文 fixture 开关仅 `BuildConfig.DEBUG` 出现） | release 无「关闭 TLS」入口；明文口仅是 debug 冒烟接缝 |
| 安全 | 凭据系统级加密（Keystore…） | ✅ | **A** | `.../data/KeystoreBridge.kt:25,57`（AndroidKeyStore 加解密）· `.../data/MasterSecretStore.kt:34,248`（主密码 KEK 落盘加固）· `.../data/CoreRuntime.kt:50`（初始化时解主密码）· `lib.rs:2453`（keystore_kind） | 主密码 KEK 不绑生物识别（后台收信需锁屏态解密，`KeystoreBridge.kt:20-21` 口径） |
| 安全 | 反钓鱼提示（仿冒/Reply-To/认证头/危险附件） | ✅ | **A** | `.../ui/read/RiskBanner.kt:67`（三态横幅）、`:76-78`（HIGH/NONE 取色）· `ReadScreen.kt:220-241`（会话级 riskFlags 并集 + 安全通知）· `lib.rs` MessageRecord `risk_flags` 投影 | 风险位计算在 core，UI 只做展示 + 通知；无独立「详情清单」页（横幅内逐项列出） |
| 安全 | 远程图片默认不加载，图片代理 | ✅ | **A** | `.../ui/read/ImageProxy.kt:191`（fetch 注入点）· `ReadScreen.kt:189`（会话级放行）、`:484`（经 repo 取字节）· `MailRepository.kt:717`（fetchRemoteImage）· `lib.rs:2772`（reqwest 无 cookie jar、10MB/15s） | 放行 = 经 core 取字节后内联 `data:` URI，非直连 |
| 安全 | E2E 加密（OpenPGP + Autocrypt） | — | **N/A** | core 已具备：`lib.rs:3390-3642`（pgp_import/export/list/delete、decrypt_message、check_recipients_encryptable） | M2 方案为 `—`，不计入；UI 无 PGP 入口（符合方案） |
| 安全 | 应用锁/生物识别锁 | ◐ | **A** | `.../security/AppLock.kt:25,72`（BiometricPrompt）· `ui/nav/JmailApp.kt:828-914`（锁定页/解锁）· `.../ui/settings/SettingsScreen.kt:276-284`（开关）· `MainActivity.kt:72,91,102`（前后台钩子） | 要求即 ◐（预置），已达成；含防截屏开关（`SettingsScreen.kt:291-294`） |
| 外观 | 简中/繁中/英文；深色模式；主题 | ✅ | **A** | `.../ui/settings/SettingsScreen.kt:352-372`（系统/简/繁/英/韩）· `.../ui/settings/AppearanceSettingsScreen.kt:46-85`（跟随系统/浅/深 + 字号 + 密度）· 资源：`res/values`、`res/values-en`、`res/values-zh-rTW`、`res/values-ko` · `.../data/PrefsStore.kt:62` | 多出韩文一档（超出方案，无害）；主题仅明暗两套，无「主题包」（M4 Pro） |
| 运维 | 自更新（签名校验 + 回滚） | 商店 | **N/A** | 现状：`.../ui/settings/AboutScreen.kt:112-150`（检查更新）+ `lib.rs:556`（fetch_latest_update_json） | M2 口径为「商店」分发，不计入；App 内只做 latest.json 版本比较提示，不做自装/回滚 |
| 运维 | 子系统日志（脱敏）、导出诊断包 | ✅ | **A** | `.../data/DiagLog.kt:41`（maskEmail）、`:46`（token 打码）· `.../ui/settings/DiagnosticsScreen.kt:61-73`（SAF 导出）、`:152-186`（包内容：版本/设备/ABI/语言/账户打码/计数/偏好/日志环形缓冲） | 诊断包为壳侧拼装（core 无对应门面）；账号邮箱已打码，可先预览再导出 |
| 运维 | 数据导出（EML/MBOX）与备份/恢复 | ✅ | **A** | `.../ui/settings/BackupScreen.kt:86`（backupTo）、`:111`（restoreFrom）、`:140`（exportMbox）、`:169`（exportEml）· `lib.rs:4431,4528,4550,4578`· 跨端互导：`core/crates/jmail-api/tests/r027_cross_device_backup_test.rs`（已知事实） | 备份/导出只吃真实路径，SAF 搬运在 `.../data/StorageBridge.kt:13-14` |
| 商业 | Pro 账号、激活码、许可管理 | ◐ | **B** | 设备/许可侧门面：`lib.rs:3491`（register_device）、`:3539`（list_devices）、`:3545`（deactivate_device）· `grep 激活\|license\|registerDevice` 于 android/ = 0 命中 | 符合 ◐「预留」口径（不列 P0）；UI 完全无 Pro 面，仅通知设置里一个置灰的「智能通知 Pro」占位（`.../ui/settings/NotificationSettingsScreen.kt:166-180`） |

## 2. 计数与完成率

| 档 | 行数 | 行号（表内序号，见 §1 顺序） |
|---|---|---|
| **A**（含 A※ 5 行） | **21** | 1,3,4,5,7,8※,10,11※,12,14,15,16※,17,18,19,20,21,23,24,26,27 |
| **B** | **4** | 2, 6, 9, 28 |
| **C** | **0** | — |
| **D** | **0** | — |
| N/A（方案 `—`/商店） | 3 | 13, 22, 25 |
| 判定行合计 | 25 | 21 + 4 + 0 + 0 |

**M2 完成率 = A / (A+B+C+D) = 21 / 25 = 84.0%**

对照 `docs/01-产品方案.md:109`「功能对齐 M1 ≥95%」门禁：**未达**（差 11 个百分点）。

## 3. B 档清单（core 已有门面，接上 UI 即可用）

| # | 能力 | 现成门面 | 接线点 |
|---|---|---|---|
| 1 | 正文按需补拉 | `core/crates/jmail-api/src/lib.rs:4345` `get_message_body`（含联网/无 UID 的错误原文） | `.../ui/read/ReadScreen.kt:197-204` 打开会话时对 `fetch_state=header_only` 的封补一次，回填 `bodyText` |
| 2 | 免费账户额度过户展示 | `lib.rs:2823` `free_account_limit` + `lib.rs:56` | `.../ui/settings/SettingsScreen.kt:180-186`（账户行）或 `WizardScreen` 底部显示「3/5」 |
| 3 | OAuth2 授权链路 | 协议层已实现：`core/crates/jmail-protocol/src/oauth2.rs`；引擎侧 `core/crates/jmail-sync/src/engine.rs:1804` `login_with_oauth` | 新增门面 `login_with_oauth(email, client_id, code/pkce)` → 写 keystore → `WizardScreen` OAuth2 档加授权页（当前 `WizardScreen.kt:486` 故意跳过口令输入） |
| 4 | 账户色标 | `core/crates/jmail-api/src/records.rs:106` `AccountSummaryRecord.color`（`AccountConfig.color` :13） | `.../ui/components/JmailThreadRow.kt:85` 由 `avatarColor(index)` 改为按 `acc.color` 取色（`MailboxScreen.kt:862-865` 保留兜底） |
| 5 | Pro 设备/许可管理 | `lib.rs:3491/3539/3545` | 设置页「设备管理」子页（也可继续按 ◐ 预留不动） |

## 4. C/D 档清单（P0 = 方案 ✅ 但 C/D）

- **严格 C/D 整行：0 行**（无 `exposed=false` 死入口，无整行占位）。
- **子项 D：1 项** —— HTML 撰写（行 16）。

P0（按「方案 ✅ 但不可达/未实现」排序，含 B 档与子项缺口，共 6 条）：

| P0 | 行 | 档 | 现象 | 落点 |
|---|---|---|---|---|
| **P0-1** | 账户 / OAuth2 | B | 入口放开但无 token 获取链路，选该档必失败（「缺少 access token」） | 门面缺 `login_with_oauth`；`WizardScreen.kt:114-120` 无授权页 |
| **P0-2** | 同步 / 仅头优先按需下载正文 | B | 打开 header_only 邮件正文空白，用户看到「无内容」 | `ReadScreen.kt:197-204` 未调 `get_message_body`（`lib.rs:4345`） |
| **P0-3** | 撰写 / HTML 撰写 | **D** | 只支持纯文本；core `ComposeInput` 无 HTML 入参 | `records.rs:235-250`；`ComposeScreen.kt:517-523` |
| **P0-4** | 同步 / 厂商推送 | 子项缺 | 无 FCM/厂商通道，硬指标「Play 版 FCM ≤1 分钟」不成立 | `grep firebase\|FCM\|hms\|mipush` 于 android/ = 0 命中 |
| **P0-5** | 阅读 / 账户色标 | 子项 B | 头像色按行序号（index%3），多账户无法按色区分 | `JmailThreadRow.kt:85` + `MailboxScreen.kt:862-865`；core 字段 `records.rs:106` 未用 |
| **P0-6** | 账户 / 免费账户数 | B | 用户不知道还剩几个免费额度，只在添加第 6 个账户时被硬拒 | 硬拒：`lib.rs:1285-1289`；门面 `lib.rs:2823`；`freeAccountLimit` 无 UI 调用点 |

## 5. A 档但带缺口（A※，不计入 B/C/D，但建议排期）

| 行 | 缺口 | 证据 |
|---|---|---|
| 同步 / 后台收信 | 厂商推送 / FCM 未接（前台服务 + WorkManager 周期已可用） | `IdleForegroundService.kt:145`、`SyncScheduler.kt:46` vs `grep firebase` = 0 命中 |
| 阅读 / 聚合收件箱·会话·色标 | 账户色标未用 `account.color`；抽屉未读数恒 null（`folder_unread_counts_json` 零调用） | `JmailThreadRow.kt:85`、`JmailDrawer.kt:119`、`lib.rs:3872` |
| 撰写 / 附件·定时 | HTML 撰写缺失（附件/定时均可用） | `ComposeScreen.kt:530,662` vs `records.rs:235-250` |

## 6. 复现方式（本次核查用到的命令）

```bash
# 逐行取 M2 列（第 61-90 行）
grep -n "^### 2\.[12]" docs/01-产品方案.md          # → 60 / 92

# UI 调用点
grep -rn "freeAccountLimit\|deleteAccount\|createFolder\|updateAccountSecret" android/app/src/main/kotlin/com/jmail/app   # = 0 命中（仅 JmailDrawer.kt:119 注释）
grep -rn "getMessageBody\|补拉\|headerOnly" android/app/src/main/kotlin/com/jmail/app                                    # = 0 命中
grep -rn "firebase\|FCM\|hms\|mipush" android/app/src/main/kotlin/com/jmail/app                                         # = 0 命中（仅导航 push()）
grep -rn "updateRule\|markFolderUnread" android/app/src/main/kotlin/com/jmail/app                                        # = 0 命中
grep -rn "激活\|license\|registerDevice" android/app/src/main/kotlin/com/jmail/app                                       # = 0 命中
grep -rn "html" android/app/src/main/kotlin/com/jmail/app/ui/compose/ComposeScreen.kt                                    # = 0 命中

# core 门面
grep -n "pub async fn" core/crates/jmail-api/src/lib.rs          # 102 个门面方法
grep -n "login_with_oauth" -r core                              # 仅 jmail-sync/engine.rs（门面无）
grep -n "oauth2::" core/crates/jmail-api/src/lib.rs              # = 0 命中
grep -rn "HeaderOnly" core/crates                                # engine.rs:1292 写入点 / lib.rs:4349 补拉点
```

## 7. 复检提示（下次审计前先跑）

- 若 `DraftBridge.kt` 被删除（草稿改直连门面），`MailRepository.listDrafts/updateDraft/deleteDraft`（`MailRepository.kt:662-708`）的反射绑定可退化为直调 —— 当前为 B 级兜底（绑定缺失时草稿箱返回空清单 + 诊断留痕），不影响本次判定。
- `WizardScreen.kt:89` 的 `exposed` 开关仍在，未来若重新收窄 POP3/OAuth2 档，行 1~3 的判定需重跑。
