# M3 鸿蒙列 实现状态核查（docs/01-产品方案.md §2.1）

> 核查对象：`docs/01-产品方案.md:60-90` §2.1 功能矩阵「M3 鸿蒙」列。
> 方法：**只读静态分析**（未跑 hvigor/gradle，未连真机）。证据均为 `路径:行号` 或「grep 关键词 = 0 命中」；§7 给出复现指令，§8 给出核查边界。
> 代码基线：bundleName `com.jmail.app`、versionName `0.8.0`（`harmony/AppScope/app.json5:3-6`）。
> 产出时间：2026-12-11。

## 1. 判定口径

| 档 | 含义 | 判定条件 |
|---|---|---|
| **A** | 已实现可用 | NAPI 有导出 **且** ArkTS 真实调用（`JmailRepository.*` 有调用点）并渲染结果 |
| **B** | core(NAPI) 有实现，UI 无调用 | NAPI/`api.rs` 导出存在，ArkTS 侧 0 调用（或仅注释/仅包装层声明） |
| **C** | 仅占位或隐藏 | 只有解释弹窗 / 枚举占位 / 替代实现但口径不符 |
| **D** | 都找不到 | NAPI 与 UI 双侧均无 |

「M3 要求」列原样抄自方案（✅ 交付 / ◐ 部分·预置 / — 不做 / 其他原值）。

## 2. 功能矩阵核查表

| 功能域 | 功能 | M3 要求 | 判定 | 证据(路径:行) | 差距/备注 |
|---|---|---|---|---|---|
| 账户 | IMAP/POP3/SMTP 多账户 | ✅ | **A** | `harmony/entry/src/main/ets/components/AccountWizardPane.ets:149`（addAccount→首同步）、`harmony/entry/src/main/ets/commons/core/JmailRepository.ets:226`、`harmony/rust/jmail-core-ohos/src/api.rs:83`（`add_account_impl`）、`harmony/rust/jmail-core-ohos/src/dto.rs:21`（provider 允许 imap/pop3/gmail/jmap）、`harmony/entry/src/main/ets/pages/Index.ets:691`（按账户列会话） | 多账户真实可用；**POP3 无向导入口**：`harmony/entry/src/main/ets/components/AccountWizardPane.ets:104`（`provider:'imap'` 硬编），POP3 仅 core 侧支持 |
| | OAuth2：Gmail、Outlook | ✅ | **B** | core 全链路有：`core/crates/jmail-protocol/src/oauth2.rs:1`（授权码+PKCE+刷新）、`core/crates/jmail-sync/src/engine.rs:1801`（登录）、`:1811`（`login_xoauth2`）；NAPI 允许该档：`harmony/rust/jmail-core-ohos/src/dto.rs:27`、`harmony/entry/src/main/ets/commons/core/JmailDtos.ets:12`；UI 无入口：`harmony/entry/src/main/ets/components/AccountWizardPane.ets:105`（`authType:'app_password'` 硬编）、`:36-37`（预设仅 QQ/163）；`grep -i oauth`（ets 全量）命中 1 处且仅为注释 | 无 Gmail/Outlook 档位、无浏览器授权（PKCE code→token）跳转与回填、无 `CLIENT_ID` 注入位；用户无法在鸿蒙端完成 OAuth 授权（core 已给明确错误文案：`core/crates/jmail-api/src/lib.rs:1056`、`:1289-1293`） |
| | QQ/163/126/企业自建（授权码/密码向导） | ✅ | **A** | `harmony/entry/src/main/ets/components/AccountWizardPane.ets:36`（QQ 预设）、`:37`（163 预设）、`:328-331`（手填 IMAP/SMTP + 端口）、`:129`（testConnection 分探）、`:133-136`（IMAP/SMTP 结果分行展示） | 126 无预设、企业自建走手填（已覆盖） |
| | JMAP 预留接口（feature gate，UI 不露出） | ◐ | **C** | 占位仅枚举/注释：`harmony/rust/jmail-core-ohos/src/dto.rs:21`、`harmony/entry/src/main/ets/commons/core/JmailDtos.ets:11`；无适配器：`core/crates/jmail-protocol/src/lib.rs:8`「Gmail API/JMAP 为后续里程碑」 | 只到 provider 字符串层，无 feature gate 开关与门禁测试；UI 确实不露出（与 ◐ 意图相符） |
| | 别名与身份切换、签名 | ✅ | **A** | 切换：`harmony/entry/src/main/ets/pages/Index.ets:2264`（撰写页身份选择器）、`:1551-1553`（identityId 落参）、`:1456`（listIdentities）；签名：`core/crates/jmail-api/src/lib.rs:2224`（发信正文拼签名）；NAPI `harmony/rust/jmail-core-ohos/src/api.rs:692,704` | **别名增/改/删无 UI**：`upsertIdentity`、`deleteIdentity` 在 ets 中 0 调用；签名只能沿用核心已有身份，鸿蒙端无法编辑 |
| | 免费账户数 / Pro 不限 | 同 | **A** | 限额由 core 强制：`core/crates/jmail-api/src/lib.rs:56`（`FREE_ACCOUNT_LIMIT=5`）、`:1296-1298`（超限拒绝）；NAPI `harmony/rust/jmail-core-ohos/src/api.rs:60`；包装层 `harmony/entry/src/main/ets/commons/core/JmailRepository.ets:205` | 第 6 个账户会被 core 拒绝（功能生效）；但 UI **不展示剩余额度**（`freeAccountLimit` 在 ets 业务代码 0 调用） |
| 同步 | 首次同步（近 90 天可选全量）、IDLE、增量 | ✅ | **A** | 首同步：`harmony/entry/src/main/ets/components/AccountWizardPane.ets:151` → `harmony/entry/src/main/ets/commons/core/JmailRepository.ets:389`（syncAccount + 进度回调）；IDLE：`harmony/entry/src/main/ets/pages/Index.ets:593`、`:796`、`harmony/entry/src/main/ets/commons/core/JmailRepository.ets:436`（失败降级 60s 轮询 `:448`）；增量/裁剪口径：`core/crates/jmail-api/src/lib.rs:1462` | **无「近 90 天 / 全量」选择器**：`syncWindowDays:30` 硬编（`harmony/entry/src/main/ets/components/AccountWizardPane.ets:115`）；**无取消同步 UI**：`cancelSync`/`isSyncing` ets 0 调用 |
| | 后台收信 | ✅ 长时任务+周期+Push Kit | **A** | 长时任务：`harmony/entry/src/main/module.json5:56`（`backgroundModes:["dataTransfer"]`）+ `harmony/entry/src/main/ets/commons/BackgroundSync.ets:55`（startBackgroundRunning）+ `harmony/entry/src/main/ets/pages/Index.ets:586`；周期：`harmony/entry/src/main/module.json5:65-76`（extensionAbilities `SyncWorkAbility`）+ `harmony/entry/src/main/ets/commons/BackgroundSync.ets:93`（workScheduler.startWork）+ `harmony/entry/src/main/ets/pages/Index.ets:585`；执行体：`harmony/entry/src/main/ets/workability/SyncWorkAbility.ets:27,54` | 三层已落两层半；**Push Kit 0 命中**（`@kit.PushKit` / `pushService` grep = 0），见 §6 |
| | 离线缓存、仅头优先按需下载正文 | ✅ | **A** | 仅头补齐：`harmony/entry/src/main/ets/pages/Index.ets:913`（`fetchState!=='header_only'` 判定）→ `:918`（`getMessageBody`）、NAPI `harmony/rust/jmail-core-ohos/src/api.rs:455`；离线判定：`harmony/entry/src/main/module.json5:36`（GET_NETWORK_INFO）+ `harmony/entry/src/main/ets/commons/NetWatcher.ets`；离线拦截提示 `harmony/entry/src/main/ets/pages/Index.ets:411` | 缓存为本地 SQLite（core）；离线只挡联网动作，不挡读已缓存 |
| | 多端同步冲突提示 | ✅ | **A** | `harmony/entry/src/main/ets/pages/Index.ets:1056`（loadConflicts）、`:1066-1076`（resolveConflict + 重载）、`:718`（列表就绪即拉冲突）；NAPI `harmony/rust/jmail-core-ohos/src/api.rs:667,677` | 页内块 + 弹条提示，无系统通知 |
| 阅读与整理 | 聚合收件箱、会话视图、账户色标 | ✅ | **A** | 聚合：`harmony/entry/src/main/ets/pages/Index.ets:650`（多账户 listThreads 归并按时序）、`:689`；色标：`:118-124`（优先 `AccountDto.color`）；会话视图：`:875`（listThreadMessages）+ `harmony/entry/src/main/ets/components/ReadPanes.ets:501` | — |
| | 全文搜索（FTS5）+ 搜索语法 | ✅ | **A** | UI：`harmony/entry/src/main/ets/components/TabPanes.ets:57`（searchThreads）、`:172`（语法 chips `from:/to:/subject:/has:attachment`）；NAPI `harmony/rust/jmail-core-ohos/src/api.rs:181`；FTS5 引擎 `core/crates/jmail-search/src/lib.rs:3` | `searchThreadsCount` ets 0 调用（无结果总数）；`:57` 固定 50 条无分页 |
| | 快捷键 + 命令面板 | — | **不适用** | 方案 M3 列即为「—」 | — |
| | 过滤器与规则（条件/动作/顺序） | ✅ | **A** | `harmony/entry/src/main/ets/components/RulesPane.ets:99`（list）、`:234`（update）、`:236`（create）、`:252`（delete）、`:280`（启停）；NAPI `harmony/rust/jmail-core-ohos/src/api.rs:791,844`；包装层 `harmony/entry/src/main/ets/commons/core/JmailRepository.ets:764` | 高级（正则/多动作）属 M4，与方案一致 |
| | 标签、稍后处理、批量操作 | ✅ | **A** | 标签：`harmony/entry/src/main/ets/components/DataPanes.ets:79,94,107`（CRUD）+ `harmony/entry/src/main/ets/pages/Index.ets:998,1019`（挂载）；稍后：`harmony/entry/src/main/ets/pages/Index.ets:1044`（snoozeThread）；批量：`harmony/entry/src/main/ets/components/ThreadListPane.ets:243`（batchBar）+ `harmony/entry/src/main/ets/pages/Index.ets:1278`（onBatchAction） | **稍后处理单向**：`listSnoozed`/`unsnoozeThread` ets 0 调用 → 无「已稍后」清单与恢复入口；`listMessagesByLabel` 0 调用 → 标签只能挂/建，不能按标签浏览 |
| 撰写 | HTML/纯文本、附件拖放、定时发送 | ✅ | **A** | 纯文本发送：`harmony/entry/src/main/ets/pages/Index.ets:1549`（bodyText）→ `:1566`（sendMail）+ `:1567`（processOutbox）；附件：`:1487`（pickFiles）→ `:1506-1508`；定时：`:1605`（scheduleSend）+ `harmony/entry/src/main/ets/components/SettingsSubPanes.ets:562,590`（清单/撤销）；草稿：`:1626` | **无 HTML 撰写**（`ComposeInput` 仅 `bodyText`：`harmony/entry/src/main/ets/commons/core/JmailDtos.ets:141`，核心侧 `ComposeInput` 亦无 html 字段）；**无拖放**（`onDrop`/`draggable`/`allowDrop` grep = 0，附件只能走系统选择器）；草稿箱走 `listThreads(DRAFTS)` 曲线（`harmony/entry/src/main/ets/components/SettingsSubPanes.ets:579`），`listDrafts`/`updateDraft`/`deleteDraft` 0 调用 |
| | 大附件提示（>服务器限额） | ✅ | **C** | 只有客户端上限：`harmony/entry/src/main/ets/pages/Index.ets:72-74`（10MB/20MB/9 个）、`:1496-1503`（超限提示文案）；服务器配额信号 0 命中：`serverLimit`/`smtpLimit`/`maxSize` grep = 0 | 替代实现、口径不符：提示的是「超过 App 客户端上限」，不是「超过该服务器/账号配额」；163(20MB)/Gmail(25MB) 这类差异无预警，超限只能在发送阶段失败 |
| 安全 | TLS 强校验（不可远程关闭） | ✅ | **A** | UI 硬编 TLS 且无降级开关：`harmony/entry/src/main/ets/components/AccountWizardPane.ets:111,114`；core 闸门：`core/crates/jmail-api/src/lib.rs:1044`（调用 `plaintext_allowed`）、`core/crates/jmail-protocol/src/lib.rs:690`（定义）、`:693`（`Security::None => !is_oauth` 明文仅对非 OAuth 放行） | 鸿蒙端无「关闭校验」入口；若账户配置由导入带入 `security=none`，core 对非 OAuth 账户放行（非本端 UI 可达） |
| | 凭据系统级加密（Asset Store） | ✅ | **A** | `harmony/entry/src/main/ets/commons/CredentialVault.ets:31`（@kit.AssetStoreKit）、`:46`（alias）、`:288`（`ACCESSIBILITY=DEVICE_FIRST_UNLOCKED`）、降级路径 `:12-14,53-54`；来源如实上屏 `harmony/entry/src/main/ets/components/DiagnosticsPane.ets:93-95` | Asset 不可用时降级 Preferences 并在诊断包标注，非静默 |
| | 反钓鱼提示（显示名/域名仿冒、Reply-To、认证结果头、危险附件） | ✅ | **A** | 计算在 core 侧、经 DTO 出 FFI：`harmony/rust/jmail-core-ohos/src/dto.rs:194`（`risk_flags`）；渲染：`harmony/entry/src/main/ets/components/ReadPanes.ets:59`（RiskBanner）、`:26-31`（5 位掩码）、`:501-504`（riskFlags≠0 才出横幅）；DTO `harmony/entry/src/main/ets/commons/core/JmailDtos.ets:66` | 位掩码与 core 常量逐位对齐；无「验证详情」（原始 Authentication-Results 头）展示入口 |
| | 远程图片默认不加载，图片代理 | ✅ | **A** | 默认全拦：`harmony/entry/src/main/ets/components/ReadPanes.ets:280-290`（src 换 `jmail-blocked://image`）；代理取图：`:308`（fetchRemoteImage）；NAPI `harmony/rust/jmail-core-ohos/src/api.rs:468`；会话级记忆 `harmony/entry/src/main/ets/pages/Index.ets:871,979` | 代理限 http/https、10MB、15s（core 侧）；失败只计数提示（`:318-320`） |
| | E2E 加密（OpenPGP + Autocrypt） | — | **不适用** | 方案 M3 列即为「—」（M4 Pro） | — |
| | 应用锁/生物识别锁 | ◐ | **C** | 仅说明弹窗：`harmony/entry/src/main/ets/components/TabPanes.ets:327`（showAppLockNote）、入口行 `:520`；文案键 `applock_suspended_note`（「本期能力显式挂起」）；`biometric`/`指纹`/`人脸` grep = 0 | 无锁屏口令、无生物识别、无解锁页；与方案 ◐ 相符，但 M4 前须补齐 |
| 外观 | 简中/繁中/英文；深色模式；主题 | ✅ | **A** | 语言：`harmony/entry/src/main/ets/commons/LocalePrefs.ets:33`（五档：system/zh-Hans/zh-Hant/en/ko）、`:63`（setAppPreferredLanguage）、面板 `harmony/entry/src/main/ets/components/TabPanes.ets:358`、资源目录 `harmony/entry/src/main/resources/{base,zh_TW,en_US,ko_KR,dark}`；主题/深色/字体：`harmony/entry/src/main/ets/commons/ThemePrefs.ets:46-49`（system/light/dark）、`:52`（字号）、应用点 `harmony/entry/src/main/ets/pages/Index.ets:399` | 实际四语（+韩文），超出 M3 要求；主题包属 M4 |
| 运维 | 自更新（签名校验 + 回滚） | 商店 | **D** | 无更新代码：`UpdateManager`/`updateManager` grep = 0；bundleName 仍 `com.jmail.app`（`harmony/AppScope/app.json5:3`），未重签 | 按「商店分发」口径本不需自更新代码，但**商店侧证据（上架/签名/AGC）为 0**，见 §6 |
| | 子系统日志（脱敏）、导出诊断包 | ✅ | **A** | 脱敏：`harmony/entry/src/main/ets/components/DiagnosticsPane.ets:34`（maskEmail）；报文组装 `:144`（不含密码/完整地址）；导出 `:181`；入口 `harmony/entry/src/main/ets/components/TabPanes.ets:514` → `harmony/entry/src/main/ets/pages/Index.ets:2490` | 诊断包为单个 `.txt`（`:189`），非打包 zip；日志走 hilog 域 0x0000，无落盘轮转 |
| | 数据导出（EML/MBOX）与备份/恢复 | ✅ | **A** | 备份 `harmony/entry/src/main/ets/components/DataPanes.ets:295`、恢复 `:337`、MBOX `:370`、EML `:399`；NAPI `harmony/rust/jmail-core-ohos/src/api.rs:483,495,508,525`；入口 `harmony/entry/src/main/ets/components/TabPanes.ets:506` → `harmony/entry/src/main/ets/pages/Index.ets:2535` | 跨端（Android↔鸿蒙）备份包互导依赖同 schema 版本（§2.2 硬指标），本仓未见互导实测用例 |
| 商业 | Pro 账号、激活码、许可管理 | ◐ | **D** | UI 无：Pro/激活码/license **业务**字样 0 命中（`about_license` = 「开源许可 MIT」，`harmony/entry/src/main/ets/components/SettingsSubPanes.ets:1021`）；NAPI 无：`harmony/rust/jmail-core-ohos/src/api.rs` 无 license/activation 符号；core 无对应门面 | 与方案 ◐「预留」相符，但连预留位都没有；M4 需从 0 起 |

## 3. 计数与完成率

分母口径：§2.1 共 28 行，M3 列**非「—」** = **26 行**（剔除「快捷键+命令面板」「E2E 加密」两行不做项）。

| 档 | 行数 | 占比（/26） |
|---|---|---|
| A 已实现可用 | **20** | 76.9% |
| B core 有、UI 无调用 | **1** | 3.8% |
| C 仅占位/替代实现 | **3** | 11.5% |
| D 双侧缺失 | **2** | 7.7% |
| 不适用（—） | 2 | 不计分母 |

- **M3 严格完成率（A 口径）= 20/26 = 76.9%**
- **可用率（A+B，B 只差接线）= 21/26 = 80.8%**
- 对照 §2.2「M3 硬指标：功能对齐 Android ≥90%」：**未达标，差 ≥9.2 个百分点**。

## 4. B 档清单（core 已有实现，只差 UI 接线）

| # | 功能 | core / NAPI 实现位 | UI 缺什么 |
|---|---|---|---|
| B1 | OAuth2：Gmail、Outlook | `core/crates/jmail-protocol/src/oauth2.rs:1`（授权码+PKCE+刷新）、`core/crates/jmail-sync/src/engine.rs:1801,1811`（XOAUTH2 登录）、NAPI 允许 `authType=oauth2`（`harmony/rust/jmail-core-ohos/src/dto.rs:27`）、错误语义已就绪（`core/crates/jmail-api/src/lib.rs:1056`、`:1289-1293`） | 向导加 Gmail/Outlook 两档 → `authType:'oauth2'`；浏览器授权页（PKCE）跳转与 code→token 回填；`CLIENT_ID` 注入位 |

## 5. C / D 档清单与 P0

### 5.1 C 档（3）

| # | 功能 | 现状（证据） | 补齐动作 |
|---|---|---|---|
| C1 | **大附件提示（>服务器限额）** | 只有客户端 10MB/20MB 上限提示（`harmony/entry/src/main/ets/pages/Index.ets:72-74`、`:1496-1503`），无服务器配额比对 | core 暴露账户/服务商配额（或发送前 `SIZE`/EHLO 探测），UI 按真实配额预警 |
| C2 | 应用锁/生物识别锁（方案 ◐） | 点设置行弹「本期挂起」说明（`harmony/entry/src/main/ets/components/TabPanes.ets:327`、`:520`） | 口令/生物识别解锁页 + 冷启门；M4 前落地 |
| C3 | JMAP 预留接口（方案 ◐） | 仅 provider 枚举/注释占位（`harmony/rust/jmail-core-ohos/src/dto.rs:21`、`harmony/entry/src/main/ets/commons/core/JmailDtos.ets:11`） | 至少加 feature gate 开关（默认关）+「UI 不露出」门禁测试 |

### 5.2 D 档（2）

| # | 功能 | 现状 | 说明 |
|---|---|---|---|
| 用例1 | 自更新（M3=商店） | 无更新代码（`UpdateManager` 0 命中）；未上架 | 商店口径下不需自更新代码，但缺上架/签名证据（§6） |
| 用例2 | Pro 账号、激活码、许可管理（方案 ◐） | UI/NAPI/core 三侧均无 | M4 从 0 起 |

### 5.3 P0（方案 ✅ 但落 C/D）

| 优先级 | 条目 | 依据 |
|---|---|---|
| **P0-1** | **大附件提示按「服务器限额」实现**（当前只按客户端 10MB/20MB，实际配额更小的服务商上用户无预警，只能在发送阶段失败） | `harmony/entry/src/main/ets/pages/Index.ets:72-74,1496-1503`；`serverLimit/maxSize` grep = 0 |

> 其余 C/D（应用锁/JMAP/自更新/Pro）在方案 M3 列本就标 ◐ 或「商店」，不属 P0。OAuth2 为 ✅ 但属 B 档 → **P1**（在 9.2 个百分点差距里权重最大的一项）。

### 5.4 子项缺口（行判 A 但缺子能力，不计入上表档位）

| 行 | 缺口 | 证据 |
|---|---|---|
| IMAP/POP3/SMTP 多账户 | POP3 无向导入口 | `harmony/entry/src/main/ets/components/AccountWizardPane.ets:104` |
| 首次同步/IDLE/增量 | 无「近 90 天 / 全量」选择（固定 30 天）；无取消同步 | `harmony/entry/src/main/ets/components/AccountWizardPane.ets:115`；`cancelSync`/`isSyncing` ets 0 调用 |
| 后台收信 | 无 Push Kit 通道 | `@kit.PushKit`/`pushService` grep = 0 |
| 免费账户数 | 不展示剩余额度 | `freeAccountLimit` ets 业务代码 0 调用 |
| 别名与身份切换、签名 | 别名增改删无 UI、签名不可编辑 | `upsertIdentity`/`deleteIdentity` ets 0 调用 |
| 标签、稍后、批量 | 无「已稍后」清单/恢复；不能按标签浏览 | `listSnoozed`/`unsnoozeThread`/`listMessagesByLabel` ets 0 调用 |
| HTML/纯文本、附件拖放、定时 | 无 HTML 撰写、无拖放、草稿箱非 listDrafts | `harmony/entry/src/main/ets/commons/core/JmailDtos.ets:141`；`onDrop`/`draggable` grep = 0；`listDrafts`/`updateDraft`/`deleteDraft` ets 0 调用 |
| 全文搜索 | 无结果总数、无分页 | `searchThreadsCount` ets 0 调用；`harmony/entry/src/main/ets/components/TabPanes.ets:57` 固定 50 |
| 日志/诊断包 | 单 txt，非打包 zip | `harmony/entry/src/main/ets/components/DiagnosticsPane.ets:189` |

## 6. 外部条件依赖项（非代码可解）

| 依赖 | 现状（证据） | 阻塞的功能 | 需要的动作 |
|---|---|---|---|
| **Push Kit** | `@kit.PushKit` / `pushService` / `agconnect` grep = 0；`harmony/entry/src/main/module.json5` 无 push 能力声明 | 后台收信第三层（离线实时到达）、新信秒级提醒 | AGC 建项目 → 开 Push Kit → 取 client_id/证书 → 客户端接 push token 与 `RemoteNotification` 回调 |
| **AGC 重签 / bundleName** | `harmony/AppScope/app.json5:3` 仍 `com.jmail.app`；注释记「待 AGC 重签一并切换」（`harmony/entry/src/main/ets/commons/BackgroundSync.ets:21`、`harmony/entry/src/main/ets/commons/Notifier.ets:22`）；方案权威值为 `cn.jmail.app`（docs/06） | 上架、通知深链、workScheduler 拉起、OAuth 回调 scheme | AGC 建应用 + 重签 profile → 同步改 `app.json5`、`harmony/entry/src/main/ets/commons/BackgroundSync.ets:22`、`Notifier.ets` 内 bundleName |
| **上架（HarmonyOS NEXT 应用市场）** | 无上架产物/证书证据（`harmony/.sign` 为本地调试 profile） | 自更新（M3=商店）、§2.2 M3 硬指标首条 Go/No-Go | 隐私政策/软著/备案 → 提交审核 → 通过后才有「商店分发」事实 |
| OAuth2 客户端凭据 | 无 `CLIENT_ID` 注入（错误文案已预留：`core/crates/jmail-api/src/lib.rs:1056`、`:1289-1293`） | B1 接线后仍需真凭据才能授权 | GCP / Entra 注册公共客户端 + 回调 scheme |

## 7. 复现指令（PowerShell，工作目录 = Jmail/）

```powershell
# 行号读取口径：一律按 LF 切分（Get-Content 在本仓库 .ets 上会吞行，勿用）
function L($p,$n){ (([System.IO.File]::ReadAllText((Resolve-Path $p))) -split "`n")[$n-1] }

# ① NAPI 门面导出面（判定 B 的「core 有实现」侧）
Select-String harmony\rust\jmail-core-ohos\src\api.rs -Pattern '_impl\(env: napi_env'

# ② UI 调用面（判定 A 的「有接线」侧）
$f=(Get-ChildItem harmony\entry\src\main\ets -Recurse -Filter *.ets).FullName
Select-String $f -Pattern 'JmailRepository\.(\w+)' | Group-Object { $_.Matches[0].Groups[1].Value } |
  Sort-Object Name | Format-Table Name,Count

# ③ B/C/D 判据：以下方法在 ets 里应为 0
foreach ($p in 'freeAccountLimit','cancelSync','isSyncing','updateDraft','listDrafts','deleteDraft',
  'upsertIdentity','deleteIdentity','listSnoozed','unsnoozeThread','listMessagesByLabel','searchThreadsCount') {
  '{0,-22} {1}' -f $p, (Select-String $f -Pattern "\b$p\b" | Measure-Object).Count }

# ④ 缺口/外部依赖关键词（期望 0 命中）
foreach ($p in '@kit.PushKit','pushService','agconnect','UpdateManager','serverLimit','onDrop','draggable') {
  '{0,-16} {1}' -f $p, (Select-String $f -Pattern ([regex]::Escape($p)) -SimpleMatch | Measure-Object).Count }

# ⑤ 抽样复核（任选一条）
L 'harmony\entry\src\main\ets\pages\Index.ets' 913   # if (m.fetchState !== 'header_only') {
L 'harmony\rust\jmail-core-ohos\src\api.rs' 468       # ...fn fetch_remote_image_impl...
```

## 8. 核查边界

- 只读静态分析：未运行 hvigor 构建、未连真机、未跑单测。「A」= 代码层接线完整，**不等同真机通过**（例如长时任务 4 小时保活、IDLE 送达时延需真机实测，属 §2.2 硬指标）。
- `harmony/entry/src/main/ets/commons/core/libjmail_core_ohos.d.ts` 为手写类型声明（非 hvigor 生成），已与 `harmony/entry/src/main/ets/commons/core/JmailRepository.ets:27-101` 手工核对一致；`jprobeRun`（`harmony/rust/jmail-core-ohos/src/api.rs:863`）为取证探针，不计入业务能力。
- core 侧（`core/crates/*`）证据仅用于佐证「NAPI 之下确有实现」；档位判定仍以鸿蒙侧 NAPI + ArkTS 为准。
- 本文件为唯一新增产物，未改动任何源码。
