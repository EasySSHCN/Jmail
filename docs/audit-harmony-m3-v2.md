# M3 鸿蒙列实现状态核查 v2（v0.8.1 重跑）

- 核查对象：`docs/01-产品方案.md:61-90` §2.1 功能矩阵 **M3 鸿蒙** 列（28 行）
- 基线：`docs/audit-harmony-m3.md`（2026-12-11，A=20/B=1/C=3/D=2，分母 26，76.9%）
- 分母依据：`docs/scope-rebaseline-v081.md` §二（鸿蒙 Push Kit = S-02，未完成的范围内项，计入分母 D 档）
- 方式：**只读静态复核**（未跑 hvigor、未连真机）；所有行号本轮重新定位，未沿用基线行号
- 重跑时间：2026-12-12
- 代码基线：`harmony/AppScope/app.json5:3-6`（bundleName `com.jmail.app`、versionName 0.8.0）
- 路径缩写：`H/` = `harmony/entry/src/main/ets/`；`N/` = `harmony/rust/jmail-core-ohos/src/`；`C/` = `core/crates/`

## 0. 判定口径

| 档 | 定义 |
|---|---|
| **A** | NAPI 有导出 **且** ArkTS 真实调用并渲染（用户可完成该动作） |
| **B** | NAPI/core 有实现，UI 无可用路径；**必须能指名缺的那一项外部件**，指不出的降 C |
| **C** | 仅占位/说明弹窗，或替代实现但口径不符 |
| **D** | 两侧都找不到（零代码） |
| **N/A** | 方案 M3 列标 `—` 的行，不计入分母 |

> **判定严格性说明（本轮新增）**：ArkTS 里存在控件/常量但**提交路径被显式拦截**的，不算 A——因为用户拿不到该能力。本轮 OAuth2 即按此判（见 §3）。

分母 = 基线 26 行 + **Push Kit 1 行 = 27**（项目协调 固定口径）。

## 1. 功能矩阵核查表

| # | 功能 | 判定 | 证据(路径:行) | 与基线变化 |
|---|---|---|---|---|
| 1 | 账户·IMAP/POP3/SMTP 多账户 | **A** | `H/components/AccountWizardPane.ets:35`（PRESETS）、`:194` addAccount → 首同步；`N/api.rs:83` add_account_impl | 不变（POP3 仍无向导入口，见 §5） |
| 2 | 账户·OAuth2（Gmail/Outlook） | **B** | 已就位：`H/components/AccountWizardPane.ets:56`（`AUTH_OAUTH2` 常量）、`:72` `@Local authType`、`:115`（`authType` 真实落入 `buildConfig()`）、`:288-330`（Radio 切档）；core 侧 `N/dto.rs:27`（允许 `authType=oauth2`）、`C/jmail-sync/src/engine.rs:1804` login_with_oauth | **B 保持**（"部分 A"不成立，见 §3/blk） |
| 3 | 账户·QQ/163/126/企业自建 | **A** | `H/components/AccountWizardPane.ets:35-37`（QQ/163 预设）、`:125`（手填窗口 30 天）、`:169` testConnection 分探 | 不变 |
| 4 | 账户·JMAP 预留（UI 不露出） | **C** | 仅枚举：`N/dto.rs:21`（provider 允许 `jmap`）、`H/commons/core/JmailDtos.ets:11`；无适配器、无 feature gate 开关 | 不变 |
| 5 | 账户·别名与身份切换、签名 | **A** | `H/pages/Index.ets:217` `composeIdentityId`、`:470-475` listIdentities 回填、`:1615-1616`（identityId 落参）；签名由 core `C/jmail-api/src/lib.rs:2251` 拼接 | 不变（别名增改删仍无 UI，见 §5） |
| 6 | 账户·免费账户数 / Pro 不限 | **A** | 限额强制：`C/jmail-api/src/lib.rs:56`、`:1289-1293`（超限拒绝）；NAPI `N/api.rs:60`；包装 `H/commons/core/JmailRepository.ets:205` | 不变（UI 仍不展示剩余额度，见 §5） |
| 7 | 同步·首次同步、IDLE、增量 | **A** | `H/pages/Index.ets:793`（syncAccount + 进度回调）、`:878` listThreadMessages；`N/api.rs:314` sync_account_impl | 不变（无 90 天/全量选择器，见 §5） |
| 8 | 同步·后台收信（长时任务 + 周期） | **A** | `harmony/entry/src/main/module.json5:56`（`backgroundModes:["dataTransfer"]`）、`:69-70`（`SyncWorkAbility`）；`H/commons/BackgroundSync.ets:55`（startBackgroundRunning）、`:93`（workScheduler.startWork） | **A※ → A**（Push Kit 已拆为独立行 #29，不再重复计分） |
| 9 | 同步·离线缓存、仅头优先按需下载正文 | **A** | `H/pages/Index.ets:905`（header_only 判定注释）、`:921` `JmailRepository.getMessageBody`；`N/api.rs:455`；离线判定 `H/commons/NetWatcher.ets:11,30` | 不变 |
| 10 | 同步·多端冲突提示 | **A** | `H/pages/Index.ets:1061` listConflicts、`:1075` resolveConflict | 不变 |
| 11 | 阅读·聚合收件箱、会话视图、账户色标 | **A** | `H/pages/Index.ets:110-123`（**优先取 `AccountDto.color`**，缺失才按索引兜底）、`:878` listThreadMessages；`H/components/ReadPanes.ets:531` | 不变（鸿蒙侧色标优于 Android，见 §5） |
| 12 | 阅读·全文搜索（FTS5）+ 语法 | **A** | `H/components/TabPanes.ets:57` searchThreads；`N/api.rs:181` | 不变（无结果总数/分页，见 §5） |
| 13 | 阅读·快捷键 + 命令面板 | **N/A** | 方案 M3 列 = `—` | 不计分母 |
| 14 | 阅读·过滤器与规则 | **A** | `H/components/RulesPane.ets:99`（list）、`:234`（update）、`:236`（create）、`:252`（delete）、`:280`（setRuleEnabled）；`N/api.rs:791,844` | 不变 |
| 15 | 阅读·标签、稍后处理、批量操作 | **A** | `H/components/DataPanes.ets:94`（createLabel）、`:107`（deleteLabel）；`H/pages/Index.ets:1047` snoozeThread、`:1281` onBatchAction；`H/components/ThreadListPane.ets:243`（batchBar）、`:517`（挂载） | 不变（无「已稍后」清单/按标签浏览，见 §5） |
| 16 | 撰写·HTML/纯文本、附件、定时发送 | **A** | `H/pages/Index.ets:1551` pickFiles、`:1613` bodyText、`:1637` sendMail、`:1638` processOutbox、`:1683` scheduleSend；定时清单 `H/components/SettingsSubPanes.ets:563` listScheduled、`:591` cancelScheduled；NAPI `N/api.rs:274,730` | 不变（**无 HTML 撰写、无拖放**，见 §5） |
| 17 | 撰写·大附件提示（>服务器限额） | **A** | `H/commons/SendQuota.ets:124` `resolveSendLimit`（min(客户端, 服务商)）+ `:98` `quotaForDomain` + `:138` `isProviderBound`；接入 8 处：`H/pages/Index.ets:56,73`（导入/口径注）、`:1495/1500`（perFile/total）、`:1505/1513/1522`（两分支文案）、`:1628`（发送闸）、`:1667`（定时闸）、`:2393`（撰写页常显配额说明） | **C → A**（P0-1 闭合） |
| 18 | 安全·TLS 强校验（不可远程关闭） | **A** | `H/components/AccountWizardPane.ets:121,124`（`imapSecurity/smtpSecurity` 固定 `'tls'`）；core 闸门 `C/jmail-api/src/lib.rs:1044` | 不变 |
| 19 | 安全·凭据系统级加密（Asset Store） | **A** | `H/commons/CredentialVault.ets:31`（@kit.AssetStoreKit）、`:46`（alias）、`:281`（`DEVICE_FIRST_UNLOCKED` 选型理由） | 不变 |
| 20 | 安全·反钓鱼提示 | **A** | `H/components/ReadPanes.ets:59`（RiskBanner）、`:501-502`（`riskFlags !== 0` 才出横幅）；DTO `N/dto.rs:194` | 不变 |
| 21 | 安全·远程图片默认不加载 + 代理 | **A** | `H/components/ReadPanes.ets:281`（src 换 `jmail-blocked://image`）、`:308` fetchRemoteImage；`N/api.rs:468` | 不变 |
| 22 | 安全·E2E（OpenPGP + Autocrypt） | **N/A** | 方案 M3 列 = `—` | 不计分母 |
| 23 | 安全·应用锁/生物识别锁 | **C** | 仅说明弹窗：`H/components/TabPanes.ets:327` showAppLockNote、入口 `:523`；`biometric`/`指纹`/`人脸` grep = 0 | 不变（方案 ◐，与要求相符但无实现） |
| 24 | 外观·简繁英 + 深色 + 主题 | **A** | `H/commons/LocalePrefs.ets:6`（system/zh-Hans/zh-Hant/en/ko）、`:12`（资源目录映射）；`H/commons/ThemePrefs.ets:7`（theme_mode 三态）、`:8`（font_scale）、`:12-13`（setColorMode 落地） | 不变 |
| 25 | 运维·自更新 | **D** | 无更新代码（`UpdateManager` grep = 0）；`harmony/AppScope/app.json5:3` 仍 `com.jmail.app`，未 AGC 重签 | 不变（**口径张力见 §2 注**） |
| 26 | 运维·子系统日志（脱敏）+ 诊断包 | **A** | `H/components/DiagnosticsPane.ets:34`（maskEmail）、`:143`（组装，无凭据/完整地址）、`:181`（exportReport） | 不变 |
| 27 | 运维·数据导出（EML/MBOX）+ 备份/恢复 | **A** | `H/components/DataPanes.ets:295`（backup）、`:337`（restore）、`:370`（exportMbox）、`:399`（exportEml）；`N/api.rs:483,495,508,525` | 不变（跨端互导仍无实测用例，见 §5） |
| 28 | 商业·Pro 账号/激活码/许可管理 | **D** | UI/NAPI/core 三侧均无（`N/api.rs` 无 license/activation 符号；Pro/激活码字样 0 命中） | 不变 |
| 29 | 通知·Push Kit | **D** | `grep -E 'PushKit\|pushService\|pushAgent\|agconnect'` 于 `harmony/entry/src` = **0 命中**；`module.json5` 无 push 能力声明 | **新增行（S-02，D 档）** |

## 2. 计数与两个百分比

| 档 | 行数 | 行号 |
|---|---|---|
| **A** | **21** | 1,3,5,6,7,8,9,10,11,12,14,15,16,17,18,19,20,21,24,26,27 |
| **B** | **1** | 2（OAuth2） |
| **C** | **2** | 4（JMAP）、23（应用锁） |
| **D** | **3** | 25（自更新）、28（Pro）、29（Push Kit，新增） |
| N/A（不计分母） | 2 | 13、22 |
| **判定行合计（分母）** | **27** | 21+1+2+3 |

```
A 完成率   = A / 27 = 21 / 27 = 77.8%
A+B 可用率 = (A+B) / 27 = 22 / 27 = 81.5%
```

对照 `docs/01-产品方案.md:111`「M3 硬指标：功能对齐 Android ≥90%」：
- A 口径 77.8% → **未达**（差 12.2 个百分点；基线差 ≥13.1）
- A+B 口径 81.5% → **未达**（差 8.5 个百分点）

> **口径张力（请 项目协调 定夺，本轮按指令仍报 /27）**：第 25 行「自更新」在方案 M3 列标的是「商店」，按「`—`/商店不计分母」本应剔出；但 项目协调 固定分母 27 = 基线 26 行（其中含该行）+ Push Kit。若严格剔除该行：分母 26 → **A = 21/26 = 80.8%**、**A+B = 22/26 = 84.6%**。两个数并列，供评审结论；正文主口径用 27。

## 3. 与基线的判定变化（逐处）

| 行 | 项 | 基线 | 本轮 | 依据 |
|---|---|---|---|---|
| 17 | 大附件提示（>服务器限额） | C | **A** | 新增 `H/commons/SendQuota.ets`（服务商配额表 gmail 25MB / 163·126·QQ·Foxmail·Outlook·Hotmail 20MB / 未识别域 25MB）+ `resolveSendLimit` 取 min 并**归因**（provider/client 两套文案），8 处接入发送与定时闸门及撰写页常显说明。基线判 C 的理由（"只有客户端 10MB/20MB 上限、服务商配额 0 信号"）已消失 |
| 8 | 后台收信 | A※（子项缺 Push Kit） | **A**（Push Kit 拆出） | 行内残余范围 = 长时任务 + workScheduler，均已落地；Push Kit 单列 #29，避免与 D 行重复计分 |
| 29 | Push Kit | （基线段内子项/§6 外部依赖） | **D（新增行，计分母）** | `scope-rebaseline-v081.md` §二评审结论；代码侧 0 命中 |
| 2 | OAuth2 授权流 | B | **B（不变）** | 本轮只到「向导加 Radio + `authType` 真正落到 `buildConfig()`」。**提交路径被显式拦死**：`AccountWizardPane.ets:161` `canSubmit()` 要求 `!this.isOauth2()`、`:186-189` `runAddAndSync()` 直接 `return` 并弹 `wizard_oauth2_hint`、`:473` 注释同口径。仍无浏览器授权页、无 code→token 回填、无 `CLIENT_ID` 注入位 → 能力不可达，按 §0 严格性说明判 **B**，不计入可用率之外的新增 A |
| 2 | （对照 Android 行 2） | — | 两端一致为 B | 两端同因：`jmail-api` 门面对 oauth 的 `pub async fn` 仍 0 导出、`oauth2::` 引用 0 命中 |

> 其余 24 行判定与基线一致；本轮 `72d3dcb`（通知开关滑拨、语言菜单二次点无效）与 `4605621`（Android 三 Tab a11y）均属交互/a11y 修复，不改变任何档位。

## 4. B 档逐项：已就位证据 + 缺的具体外部件

| # | 项 | 已就位（本轮复核） | 只差哪一项外部件 |
|---|---|---|---|
| 1 | OAuth2：Gmail、Outlook（行 2） | 协议层 `C/jmail-protocol/src/oauth2.rs`（授权码 + PKCE + 刷新，`authorize_url`/`exchange_code`/`refresh_token`）；登录 `C/jmail-sync/src/engine.rs:1804,1811`（XOAUTH2）；NAPI/config 层已允许 `authType=oauth2`（`N/dto.rs:27`）；向导已有 Radio 切档与 `authType` 落参（`H/components/AccountWizardPane.ets:56,72,115,288-330`）；错误语义已就绪（`C/jmail-api/src/lib.rs:1056`、`:1289-1293`） | ① **门面导出**（我方代码，1–2 天）② **Google / Microsoft 的 CLIENT_ID（+SECRET）** ③ 浏览器授权页与回调 scheme 回填（我方代码，依赖 ②） |

> B 档仅此 1 项，其余无降 C 情形（C/D 各项均可指名缺失物，见 §5/§6）。

## 5. C / D 档明细与子项缺口

### 5.1 C 档（2）

| # | 功能 | 现状 | 补齐动作 |
|---|---|---|---|
| C1 | JMAP 预留（行 4） | 仅 provider 枚举/注释（`N/dto.rs:21`、`H/commons/core/JmailDtos.ets:11`） | 加 feature gate 开关（默认关）+「UI 不露出」门禁测试 |
| C2 | 应用锁/生物识别锁（行 23，方案 ◐） | 点设置行弹「本期能力显式挂起」（`H/components/TabPanes.ets:327,523`） | 口令/生物识别解锁页 + 冷启门；M4 前落地 |

### 5.2 D 档（3）

| # | 功能 | 现状 | 说明 |
|---|---|---|---|
| 用例1 | 自更新（行 25，方案「商店」） | 无更新代码 | 商店口径下不需自更新代码；缺上架/签名证据（§6） |
| 用例2 | Pro 账号/许可（行 28，方案 ◐） | UI/NAPI/core 三侧均无 | M4 从 0 起 |
| 用例3 | **Push Kit（行 29，新增）** | `harmony/entry/src` grep = 0；`module.json5` 无 push 能力 | 需 AGC 项目 + 开通推送服务（与 Android S-01 共用 AGC 项目） |

### 5.3 A 档但带子项缺口（计 A，单列在账）

| 行 | 缺口 | 证据 |
|---|---|---|
| 1 | POP3 无向导入口 | `H/components/AccountWizardPane.ets:114`（`provider:'imap'` 硬编） |
| 6 | 不展示剩余免费额度 | `freeAccountLimit` 在 ets 业务代码 0 调用（`H/commons/core/JmailRepository.ets:205` 仅声明+包装） |
| 7 | 无「近 90 天/全量」选择（固定 30 天）；无取消同步 | `H/components/AccountWizardPane.ets:125` |
| 14/15 | 稍后单向（`listSnoozed`/`unsnoozeThread` ets 0 调用）、标签不能按标签浏览（`listMessagesByLabel` 0 调用） | 本轮 grep 复核仍 0 |
| 16 | **无 HTML 撰写**（`ComposeInput` 仅 `bodyText`）、无拖放 | `H/pages/Index.ets:1613`；`onDrop`/`draggable` grep = 0 |
| 12 | 无结果总数、固定 50 条无分页 | `H/components/TabPanes.ets:57` |
| 17 | 配额为**静态常量表**（非 EHLO `SIZE` 实测探测）；未识别域按 25MB 默认；且客户端单封 10MB 恒小于任一服务商配额 → 单封永远归因 `client`，`provider` 归因实际只在合计（20MB vs 163/QQ/Outlook 的 20MB、Gmail 25MB）时出现 | `H/commons/SendQuota.ets:66-76,124-135`；`H/pages/Index.ets:75-76,1495-1502` |
| 27 | 跨端（Android↔鸿蒙）备份包互导依赖同 schema 版本，本仓仍无互导实测用例 | §2.2 M3 硬指标 |

## 6. 外部条件依赖项（非代码可解）

| 依赖 | 现状 | 阻塞的功能 |
|---|---|---|
| **Push Kit** | `@kit.PushKit`/`pushService`/`agconnect` grep = 0；无 push 能力声明 | #29（新信秒级到达 / 后台被杀后实时） |
| **AGC 重签 / bundleName** | `harmony/AppScope/app.json5:3` 仍 `com.jmail.app` | 上架、通知深链、OAuth 回调 scheme、workScheduler 拉起 |
| **上架** | 无上架产物/证书证据 | 行 25（自更新）在「商店」口径下的成立、M3 硬指标首条 Go/No-Go |
| **OAuth2 客户端凭据** | 无 `CLIENT_ID` 注入位 | 行 2 接通后仍需真凭据 |

## 7. 复现命令（工作目录 = Jmail/，PowerShell；行号取行须按 LF 切分）

```powershell
$L = { param($p,$n) (([System.IO.File]::ReadAllText((Resolve-Path $p))) -split "`n")[$n-1] }

# ① 大附件 C→A：配额模块与接入点
Get-ChildItem harmony\entry\src -Recurse -Include *.ets | Select-String -Pattern 'SendQuota|resolveSendLimit|isProviderBound' |
  Select-Object Path,LineNumber
$L.Invoke('harmony\entry\src\main\ets\pages\Index.ets',1628)   # const quotaErr = this.sendQuotaError();

# ② OAuth2 仍为 B：提交路径被拦
$L.Invoke('harmony\entry\src\main\ets\components\AccountWizardPane.ets',161)  # ... && !this.isOauth2();
$L.Invoke('harmony\entry\src\main\ets\components\AccountWizardPane.ets',186)  # if (this.isOauth2()) { ... return; }
(Select-String core\crates\jmail-api\src\lib.rs -Pattern 'pub async fn[^\n]*oauth').Count   # 0
(Select-String core\crates\jmail-api\src\lib.rs -Pattern 'oauth2::').Count                 # 0

# ③ Push Kit 仍零实现
(Get-ChildItem harmony\entry\src -Recurse -Include *.ets,*.json5 |
  Select-String -Pattern 'PushKit|pushService|pushAgent|agconnect').Count                   # 0
```

## 8. 核查边界

- 只读静态分析：未跑 hvigor 构建、未连真机、未跑单测。`A` = 代码层接线完整，**不等同真机通过**（长时任务 4 小时保活、IDLE 送达时延属 §2.2 硬指标）。
- 行号为本轮 `Select-String`/LF 切分重新定位（基线行号已因 `72d3dcb` 等提交漂移，禁止复用）。
- 判定不含"radio/开关存在即算"：提交路径被显式拦截的一律不给 A（本轮 OAuth2 适用）。
- 本文件为新增产物，未改动任何业务代码、未提交 git。
