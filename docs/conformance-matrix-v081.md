# Jmail v0.8.1 方案逐条对照表

> 依据：`docs/01-产品方案.md` §2.1 功能矩阵（`:61` 表头起）与 §2.2 硬指标
> 口径（LEAD 裁定）：分母含厂商推送/Push Kit（M2=26 / M3=27）；B 档须能说出"只差哪一项"否则降 C
> 审计来源：`docs/audit-android-m2-v2.md`、`docs/audit-harmony-m3-v2.md`（第三方子代理产出，非实现方自述）

## 一、完成率（两数并报）

```
A 完成率        M2  23/26 = 88.5%       M3  21/27 = 77.8%
A+B 可用率      M2  25/26 = 96.2%       M3  22/27 = 81.5%
```

| 端 | A | B | C | D | 分母 |
|---|---|---|---|---|---|
| M2 Android | 23 | 2 | 0 | 1 | 26 |
| M3 鸿蒙 | 21 | 1 | 2 | 3 | 27 |

## 二、M2 未达标项（B/C/D）

| 档 | 项 | 具体缺什么 | 影响面 |
|---|---|---|---|
| **B** | OAuth2 授权登录（Gmail/Outlook） | ①门面导出（我方，1–2 天）②**Google/Microsoft CLIENT_ID + SECRET** | 用户不能用 OAuth2 登录；IMAP/POP3 + 应用专用密码可用 |
| **B** | Pro 账号/激活码/许可 | ①激活码校验服务端 ②UI 面（方案允许 ◐ 预留） | Pro 功能未启用；免费版 5 账户限制已可见 |
| **D** | 厂商推送（华为/小米/OPPO/vivo） | **零代码**（grep 0 命中）+ 四家凭据与签名指纹登记 | 进程被回收后靠周期同步（最短 15 分钟），达不到「新信 ≤5 分钟」 |

## 三、M3 未达标项（B/C/D）

| 档 | 项 | 具体缺什么 | 影响面 |
|---|---|---|---|
| **B** | OAuth2（鸿蒙） | 同 M2 + 浏览器授权页与回调 scheme 回填 | 同上 |
| **C** | JMAP 预留 | 仅到枚举层（`dto.rs`），无门面 | 方案标 ◐，符合预留口径 |
| **C** | 应用锁/生物识别 | 仅弹「本期挂起」说明（`TabPanes.ets`） | 鸿蒙侧无应用锁 |
| **D** | 自更新 | 方案标「商店」，未上架 | 无 |
| **D** | Pro 账号 | 三侧皆无 | 无 |
| **D** | Push Kit | **零代码** + AGC 推送服务未开通 | 同 M2 推送 |

## 四、§2.2 硬指标实测

| 端 | 指标 | 要求 | 实测/状态 | 证据 |
|---|---|---|---|---|
| M2 | 功能对齐 M1 | ≥95% | 88.5%（A）/ 96.2%（A+B） | 本表 §一 |
| M2 | 冷启动 | ≤2s | **343–498ms**（历史多轮真机值；本次 12-12 03:40 构建**未重测**） | 历史实测，非本版构建 |
| M2 | 搜索延迟 | ≤200ms | **p95=23–53ms**（不同负载下；1 万封库） | `r028_search_perf_test` |
| M2 | 包体 | ≤30MB/ABI | arm64 **25.7MB** / armv7 **20.4MB** | `build-manifest-v0.8.1.json` |
| M2 | 国内通道新信 ≤5 分钟 | — | **未达标**（厂商推送 S-01 为 D 档） | 见 §二 |
| M2 | 离线可读/可搜/可写草稿 | — | ✅ | SQLCipher 本地库 + 草稿表 |
| M2 | 五大商店 + Google Play | — | **未上架**（缺开发者账号与资质） | 外部条件清单 |
| M3 | 功能对齐 Android | ≥90% | 77.8%（A）/ 81.5%（A+B） | 本表 §一 |
| M3 | 冷启动 | ≤2s | ✅ **本版 2e8c32c3 冷启无 panic**（`hilog` 0 命中，进程存活）；启动耗时未单独计时 | `docs/evidence/v081-harmony-coldstart-hilog.txt` + `.jpeg` |
| M3 | 长时任务 IDLE 保活 ≥4h | — | **未实测** | 需 4 小时窗口 |
| M3 | 备份包互导（同 schema） | — | ✅ 实现 + 2 项端到端测试 | `r027_cross_device_backup_test` |
| M3 | API 12 基线下 HAP sideload | — | ✅ **本版 2e8c32c3 已装机并冷启通过**（CH-B 04:43–04:49） | `docs/evidence/v081-harmony-coldstart.jpeg` + manifest.deviceColdStart |
| M3 | HarmonyOS NEXT 应用市场上架 | — | **未上架** | 外部条件 |

## 五、已验证 vs 未取证（诚实分层）

| **R-004 会话行多选**（长按 → 菜单 → 多选） | `r4-menu-dump.xml`（菜单 7 项）+ `r4-batchbar-dump.xml`（**`已选 1`**）+ `v081-r4-success-r5-fail.log` |
| **R-005 附件条**（附件 · 1 / mock-attachment.txt / 512 B / 另存为 + 点击有响应） | `v081-r5-attachment-bar.png`（115,421B）+ `r5-attachment-bar-dump.xml`（17,737B）+ `r5-save-response-dump.xml`（18,183B） |
| **通知项真机取证**（`security` 通道，设计如此） | `v081-notification-verified.log`（3,841B）+ `notification-dump.txt`（11,400B）+ `notification-shade.png`（678,657B）。dumpsys 原文：`pkg=cn.jmail.app.debug id=2301 channel=security` / `android.title=疑似仿冒邮件` / `android.text=「Mock Mail Four - with attachment」未通过发件域验证…` / `when=1797042596937`（= 10:29:56，与同步入库 10:29:53 相差 **4 秒**）。权限双重确认 `granted=true` + `appops: allow`。**`mail_new`（新邮件）通道未单独验证**——mock 发件域 `sender4@example.invalid` 被 `analyze_risk()` 判为仿冒，`security` 通道优先发出（设计如此，非缺陷） |
| **R-006 IDLE 机制**（①②③ 已验证） | `v081-r006-idle-29min-VERIFIED.log` + `idle-29min-mock-sequence.log`。`A0007 IDLE` @13:54:34 建立 → 保持 **29 分 42 秒** → 14:24:16 客户端主动 `DONE` + 立即 `A0008 IDLE` 续期；期间 `idleSessions=0`（零重连）、`pidChanges=0`（pid=31624）、`failures` 保持 0。**④ 4h 持续稳定性未验证**（需长驻窗，留 v0.8.2） |
### 5.1 已真机验证（**有可复算的证据文件**）

| 项 | 证据文件 |
|---|---|
| 向导三档可见（IMAP/POP3/OAuth2） | `docs/evidence/r026-wizard-pop3.png` |
| POP3 档文案「POP3 服务器」 | `docs/evidence/r029-pop3-label.png` |
| 鸿蒙本版 2e8c32c3 冷启无 panic | `docs/evidence/v081-harmony-coldstart-hilog.txt`（0 行）+ `v081-harmony-coldstart.jpeg` |
| 无障碍：底部 Tab desc 节点非零 bounds + 能点进设置页 | `docs/evidence/pending-merge/v081-android-regression.log`（含 dump 原文） |
| 免费额度 UI「账户管理 → 0/5」 | `docs/evidence/pending-merge/v081-android-settings.png` |
| **IMAP 读链路端到端**（同步 3 封 → 列表 → 详情渲染） | `docs/evidence/pending-merge/v081-five-actions-window9-read-path-verified.log` + `window10-*.log`（**两次稳定复现**）；mock 侧完整命令序列 `CAPABILITY → LOGIN → LIST → SELECT → UID SEARCH → UID FETCH(ENVELOPE+HEADER) → UID FETCH(TEXT)` |
| **R-20261212-007 明文开关修复** | `docs/evidence/pending-merge/v081-five-actions-window8-R007-verified.log`：mock 收到 `[mock-imap] LOGIN OK user=test@test.com`（修复前为 `tls: received corrupt message`） |

### 5.1b 真机观测但**未落盘**（如实标注，不计为已取证）


| 项 | 说明 |
|---|---|
| R-032 `imapHost=null` | CH-A 21:26–21:36 窗打出该日志，**但未存为证据文件** |
| F-28 「添加并同步」按钮可点 | 同窗观测 `bounds=[740,2173][935,2219]` 点击后保存成功，**截图未落盘** |

### 5.2b 疑似缺陷 → 已定性为**非缺陷**


| 项 | 定性证据 |
|---|---|
| 隐私门"点不动" | `docs/evidence/pending-merge/v081-android-gate-diagnosis.log`：`TextView clickable=false` / 父 `View clickable=true`，点父容器 (842,1476) **成功过门**。属 TextButton 标准结构 + 我的脚本点错节点，非产品缺陷 |

### 5.3 仅代码级（发版口径：LEAD 2026-12-12 裁定）

| 项 | 证据 |
|---|---|
| 正文按需补拉 | `ReadScreen.kt` 接线 + `MailRepository.messageBody`；真机验需 mock IMAP（>30min，按裁定退 B） |
| HTML 撰写 | `r034_html_compose_test` 断言发出 `multipart/alternative` 含 `text/html` |
| F-37 语言菜单连开两次 | `bindSheet($$…)` 双向绑定；hvigor BUILD SUCCESSFUL |
| F-38 通知开关椭圆滑拨 | `.width(40).height(22)` 四处；hvigor BUILD SUCCESSFUL |
| **阅读页五动作**（回复/转发/星标/标未读/删除） | `ReadScreen.kt` 按钮 → `MailRepository` 调用链 + 单测覆盖状态变更；**真机未取证**（连续 3 窗因干净设备无邮件无法驱动列表） |
| **会话行手势滑动批量选择** | `JmailBatchBar` + 手势回调已接线；**真机未取证**（同上） |
| **附件打开/保存** | 附件条 + 系统打开意图已接线；**真机未取证**（同上） |

| **新邮件通知**（`NotifyHelper.newMail`） | 代码已接线且**仅在后台通道触发**：`IdleForegroundService.kt:212`（IDLE 实时）+ `SyncWorker.kt:81`（WorkManager 周期，默认 15min）；前台手动同步不弹通知（设计如此）。**真机未取证**——窗口均为前台操作，未走后台通道 |
| **后台周期同步**（`SyncWorker.doWork`） | 已读实现：隐私门禁 → core 初始化 → 遍历启用账户 syncAccount → 新邮件发通知；失败命中 TLS 关键词发安全提醒。**真机未取证**（需 ≥15min 后台窗口） |
| **凭据存储（Keystore）** | `KeystoreBridge.kt`：AES-256-GCM + AndroidKeyStore（KEK **不可导出**），落盘 `IV(12B)‖ciphertext‖tag`；`CoreRuntime.kt:20-21`：masterPassword 经 `MasterSecretStore` 封装为 `master.enc`，**旧版明文 `master.pass` 首次启动一次性迁移并删除**，release 无明文路径（Keystore 不可用即 fail-fast）。代码级已核；**真机未取证**（需装包后查私有目录确认 `master.pass` 不存在） |
| **键盘快捷键 / Ctrl+K 命令面板** | **M4 候选功能，不属 M2 范围**（`docs/10 §1.1` 标注 C4 口径；R-20261209-001/002 顺延线）。真机实测不生效，根因是 `DesktopEq.kt:19-23` 的 `desktopEq` 判定：仅当检测到**物理键盘/2in1** 才启用；`JmailApp.kt:346` 首道守卫 `if (!desktopEq) return@handler false` 会在手机上一律拒绝所有快捷键（含 F5 同步、Ctrl+K 面板）。**属设计行为，非缺陷** |
| **写动作服务端上推**（星标 → `UID STORE`） | ✅ **2026-12-12 09:17:55 真机取证成立**！mock 侧原文两条：`A0006 UID STORE 4 FLAGS.SILENT (\Seen)` + `A0007 UID STORE 4 FLAGS.SILENT (\Flagged)`；`A0001` 从 1→2 证明 WorkManager 触发第二轮 full_sync。证据 `docs/evidence/pending-merge/v081-write-action-VERIFIED.log` + `w17-mock-imap.log`。**前置失败记录**（供后人参考，均已排除）：`input swipe`×8 不触发 PullToRefreshBox / F5 与 Ctrl+K 因 `desktopEq=false` 代码级禁用 / 冷启动不触发同步 / 前三轮 WorkManager 等待因 reverse 被他人 `--remove-all` 清掉而作废。代码路径已核完整：`lib.rs:2997` 入队 `push_sync_op` → `engine.rs:413` `full_sync` 末尾调 `replay_pending_ops` → `:1008` 发 `store_flags`；若出现"有同步轮次但无 STORE"，用已备的 `cfg!(debug_assertions)` 探针定位 folder/uidvalidity |
> **方法论文档**：`docs/write-action-verification-method.md` —— 任何"本地操作需上推服务端"类验证的可复用手册（四要素：reverse 保活循环 / 切后台等 WorkManager / 权限弹窗双次处理 / 服务端协议原文判据；附四条死路与两个 mock 坑的实证）。
### 5.4 未取证（残余）


| 项 | 原因 |
|---|---|
| IDLE 保活 ≥4h | 需 4 小时无干扰窗口，本轮未排 |
| 鸿蒙 F-37/F-38 真机外观 | CH-B 窗口时间全给冷启判据 |
| F-28 按钮可点截图 / R-032 日志原录 | 当时未落盘（见 5.2） |

## 六、结论

- **代码与产物层面**：M2 88.5%/96.2%、M3 77.8%/81.5%，三端产物同源可证，core 全量测试：**55 targets 全绿（419 passed / 0 failed），2026-12-12 05:08 运行**。此前 `projection_clean_body_is_cheap` 因缺预热曾随机红（审核实跑 416ms / 0.00s / 0.01s 三次不一致，证实为进程内冷启开销），已加预热修复并三次连跑 PASS。日志 `.tmp/testlogs/cargo-test-workspace.log`
- **缺口性质**：2 个 B 档（OAuth2、Pro）均"只差外部件+薄接线"；3 个 D 档（厂商推送×2、Pro）为**未开工**
- **不夸大**：§5.2 两项是真机看过但无证据，§5.3 五项只有代码级，§5.4 四项未取证 —— 均不计入"已通过"
