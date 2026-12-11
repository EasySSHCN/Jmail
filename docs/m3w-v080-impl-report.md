# M3-W5 移动端能力补齐实现报告（v0.8.0 候选 · 22 条需求闭环）

> 会话：14:00 定时发布会话 `session-68ae28c2`（schedule-d525082f）
> 窗口：2026-12-11 14:00–16:30（工作树封板前）
> 发版归属：按外部并发裁定，tag / GitHub·Gitee Release / latest.json / 官网部署**未执行**，成果与产物就地交接给 6760969b
> 版本口径：`release-request.json` 的 nextVersion=0.7.1 **未采用**；按「22 条含移动端能力新增（minor）+ 需求池 05:40 注记『随 v0.8.0 发布』+ lead 裁定」统一为 **0.8.0**（四处版本 PASS）

## 0. 结论先行

| 维度 | 结果 |
|---|---|
| 22 条 pendingIds | **19 条代码级闭环**；3 条带明确残留（R-021 POP3/OAuth2 门面接线、R-022 鸿蒙包名待 AGC 重签、R-020 跨端互导按 ADR v0.3a 收窄） |
| core 测试 | `cargo test --workspace --no-fail-fast` → **407 passed / 0 failed / 2 ignored**（15:44 工作树） |
| Android | `assembleCnDebug` + 51 项 JVM 单测全绿；`assembleCnRelease` per-ABI **25.01MB / 19.87MB**（≤30MB 门禁） |
| 鸿蒙 | clean `assembleHap` BUILD SUCCESSFUL；signed HAP 约 40MB；`compatible=12`、`versionCode=9`、`versionName=0.8.0` |
| 发布门禁 | `verify-mobile-matrix.ps1` 重写为 **39 项**（注释剔除防假绿 + per-ABI 体积/结构断言），PASS 39 / FAIL 0；已接入构建与发布脚本、`release.yml` |
| 绑定 | UniFFI Kotlin 绑定再生成，`jmail_api.kt` sha256 `17cecec6…`（`RestoreReport` 补 3 字段、新增 `DraftRecord`/`listDrafts`/`deleteDraft`/`updateDraft`） |

## 1. 审计先行（三路只读审计，15:00 前完成）

| 审计 | 关键发现（改造前） |
|---|---|
| 鸿蒙 | 设置页四子页与 ⋯ 菜单已真实接线（旧缺口已修）；**凭据完全未持久化**（三处 `init(dataDir)` 单参 → core 走 EphemeralStore + 内存库，冷启丢全部数据）；反钓鱼横幅仅二态；保存附件后无系统打开；关闭实时收信不释放 IDLE；通知按账户折叠；无诊断包；无隐私门/应用锁 |
| Android | 主密码 KEK 已入 AndroidKeyStore（master.pass 退役为迁移源 + 擦除 + release fail-closed）；**图片代理未接线（放行即直连发件服务器，追踪像素可回连）**；**同意前联网无硬门禁**；**草稿箱读 IMAP DRAFTS 会话而非 core 草稿表 + 每次防抖纯 INSERT 堆行**；规则零 UI、标签/稍后默认不可达；通知缺 Action 且 3 渠道空转 |
| core/门禁 | 12 项 core-cap 能力真实且两端导出齐；**搜索字段语法编译到行级谓词（非 FTS 列，有 ADR v0.1d/f 依据）**；risk_flags 真算；**绑定字段漂移**（`RestoreReport` 缺 3 字段）而 CI 指纹恰 pin 漂移产物；**矩阵脚本无人调用 + 断言打在注释上**；ci-core integration job 结构不可运行；D-23 跨端互导与实现冲突且未登记 ADR |

## 2. 逐条交付（22 条）

### 2.1 鸿蒙（R-001~004、008~013、016~022 鸿蒙侧）

| ID | 交付 | 落点 |
|---|---|---|
| R-001 | 设置页九行全部接线（含账户管理/外观/发件箱/关于四子页）、列表 ⋯ 六动作真调 core | `components/TabPanes.ets`、`pages/Index.ets` |
| R-002 | 阅读页五动作：回复/全部回复/转发按原邮件预填收件人+`Re:`/`Fwd:` 去重+引用 200 字；归档/删除走 core move + 撤销条 5s + 回列表 | `pages/Index.ets` |
| R-003 | 断点顶层双源（`windowSizeChange` + 根容器 `onAreaChange`），sm/md/lg 三态可切换且不重建 | `pages/Index.ets` |
| R-004 | **新增 `CredentialVault`（Asset Store + Preferences 降级）**，三处 `init(dataDir, pw)`；About 显示 `keystoreKind` 实值 | `commons/CredentialVault.ets`（新）、`EntryAbility.ets`、`Index.ets`、`SyncWorkAbility.ets` |
| R-008 | 草稿箱读写齐（saveDraft/续写/删除）；`updateDraft` wrapper 补齐 | `SettingsSubPanes.ets`、`Index.ets`、`JmailRepository.ets` |
| R-009 | 附件全链：选取（10MB/20MB/9 个上限）→ 发送 → 阅读页附件条 → 保存 + **系统 ACTION_VIEW 打开** | `FilePickers.ets`、`ReadPanes.ets`、`Index.ets` |
| R-010 | 关闭实时收信逐账户 `stopIdle`；冷启按偏好恢复 IDLE（失败降级 60s 轮询）；长时任务 + workScheduler 已注册 | `NotifyPane.ets`、`Index.ets`、`BackgroundSync.ets` |
| R-011 | 通知 id 改 **按 threadId**（同会话复写、跨会话并存），打开会话即撤销 | `commons/Notifier.ets`、`Index.ets` |
| R-012 | 默认阻断三层（`onlineImageAccess(false)` + CSP + onLoadIntercept），放行经 core 代理内联 | `ReadPanes.ets`、`Index.ets` |
| R-013 | 反钓鱼**三态**横幅（危险/可疑/提示，按 riskFlags 位聚合 + 可展开命中项，四语） | `ReadPanes.ets` |
| R-016 | `LazyForEach` + 触底加载更多 + 下拉 `Refresh`，offset 递增、过期结果丢弃 | `ThreadListPane.ets`、`Index.ets` |
| R-017 | 聚合收件箱跨账户合并（按 lastAt 倒序 + 分页）+ 行内账户色标 | `Index.ets`、`ThreadListPane.ets` |
| R-018 | 手势四件套（左滑归档/右滑删除）、长按多选 + 批量条、撤销 5s、离线横幅（NetWatcher） | `ThreadListPane.ets`、`Index.ets` |
| R-019 | 规则 CRUD/启停、标签 CRUD、稍后处理入口与操作 | `RulesPane.ets`、`DataPanes.ets`、`Index.ets` |
| R-020 | 备份/恢复（含 rolledBack 提示）、EML/MBOX 导出、**新增诊断包（邮箱打码）** | `DataPanes.ets`、`DiagnosticsPane.ets`（新） |
| R-021 | 定时发送、身份选择、大附件硬上限提示；向导三档（IMAP/POP3/OAuth2），**POP3 档按 lead 裁定「收窄不迁移」隐藏**（缺 pop3_host/port 列，v8 迁移后再放开） | `Index.ets`、`SettingsSubPanes.ets`、`WizardScreen.kt` |
| R-022 | **首启隐私门（同意前零 init/零联网）**、应用锁行显式挂起、主题入口三态持久、冲突提示；`compatibleSdkVersion=5.0.0(12)` 生效 | `PrivacyGate.ets`（新）、`TabPanes.ets`、`build-profile.json5` |

### 2.2 Android（R-005~013、019~022 Android 侧）

| ID | 交付 |
|---|---|
| R-005 | KEK 入 AndroidKeyStore（AES-256-GCM 包裹 `master.enc`）、`master.pass` 仅迁移源 + 同长随机覆写擦除、release 明文残留 fail-closed、10 项策略单测 |
| R-006 | 撰写/回复身份：回复沿用收件账户、新写可选账户与身份、`identityId` 随草稿/发件落库 |
| R-007 | 「添加并同步」真触发首同步 + 进度；30/90/全量三档可选且持久化（core 侧窗口本轮接通生效） |
| R-008 | 草稿箱改读 **core 草稿表**（`listDrafts/deleteDraft/updateDraft`），首存记 draftId 后续走 update，提供删除；绑定待再生期由 `DraftBridge` 探测降级（**宁可不更新也不堆重复行**） |
| R-009 | 附件：SAF 选择 → multipart 发送 → 阅读页附件区 → 下载 → FileProvider `ACTION_VIEW` → 另存 |
| R-010 | 三级后台收信：WorkManager 周期 + dataSync 前台服务跑 IDLE + Android 15 `onTimeout` 降级；Manifest 真注册 |
| R-011 | 五渠道真建、按会话折叠、深链、运行时权限；**新增 Action（标记已读/归档）** + `send_failed`/`security` 真生产；`mail_important` 空转渠道移除 |
| R-012 | **图片代理接线**：放行后经 core `fetchRemoteImage` 取字节内联 `data:`，`blockNetworkImage` 恒 true、CSP 只放 `data:`、`shouldInterceptRequest` 兜底；取不到一律清空 URL |
| R-013 | 三态横幅（NONE/LOW/HIGH + 逐项明细） |
| R-019 | 新增规则页（list/create/delete/enable）；标签/稍后提升为长按菜单项（手势开启时也达）+ 多选入口 |
| R-020 | 备份/恢复、EML/MBOX 导出、诊断包（打码日志环形缓冲）、`allowBackup=false` + 云备份/迁移全排除 |
| R-021 | 身份/签名 CRUD（`IdentitySettingsScreen`）、签名由 core 自动拼接（UI 不重复拼）、向导三档（IMAP/POP3/OAuth2）、大附件 25MB 经验提示 |
| R-022 | 应用锁（BiometricPrompt）+ `FLAG_SECURE`、冲突提示、主题三选可达且持久、**隐私门禁四道**（不注册 Worker/不起前台服务/拦向导/门面短路），同意后立即补调度 |

### 2.3 core / 协议 / 门禁

| 项 | 交付 |
|---|---|
| 草稿 FFI | `DraftRecord` + `list_drafts`/`delete_draft`（幂等）+ NAPI 与 Kotlin 绑定同步 |
| 收信窗口 | `sync_window_days` 进引擎（`UID SEARCH SINCE`，与封数窗口取交集；增量永不裁剪）；**顺带修复 `first_uid_since` trait 转发缺失**（此前窗口在真实 IMAP 路径恒静默回退） |
| 反钓鱼 | `risk_flags` 五信号真算 + 入库单调累积 + 双端三态呈现 |
| 标签 | `add_label` 真写 + **账号归属校验**（失败不留半写） |
| SMTP | 无 SIZE 扩展时 >25MB 本地拦截（早于 MAIL FROM，零字节上线）；**XOAUTH2** 认证实装 |
| POP3 | **新客户端**（隐式 TLS/STLS、UIDL/TOP/RETR、dot-unstuffing、UIDL→稳定 uid）+ **同步引擎**（TOP 0 预检 Message-ID 去重、`Date:` 窗口、复用入库管线与事件） |
| OAuth2 | 授权码 + PKCE S256（RFC 7636 向量命中）、token 交换/刷新、5 分钟提前刷新、token 全字段 Debug 打码；IMAP `login_with_oauth` + refresh token 滚动回写（meta 键，迁移建议留痕） |
| 门禁 | 矩阵脚本 39 项（注释剔除、per-ABI ≤30MB、禁 universal、搜索语法断言指向真实符号、鸿蒙断言指向真实传参）；接入 `build-android`/`push-release`/`release.yml`；ci-android 绑双签 fail-closed；ci-core integration job 改 `if:false` 并写明恢复条件 |

## 3. 明确残留（交接必读）

1. **POP3 账户链路未通（已按 lead 裁定「收窄不迁移」处理）**：协议客户端 + 同步引擎已就绪且 39 项测试绿，但 `jmail-model::Account` **没有 pop3_host/pop3_port/pop3_security 列**（需 schema v8 迁移，本版不做），门面 `sync_account` 也仍只构造 IMAP 引擎。**处置：Android 向导的 POP3 档已隐藏**（`WizardPreset.exposed=false` + `entries.filter { it.exposed }`，注释写明依据），core 侧 POP3/OAuth2 代码与测试保留不回滚；v8 迁移落地后把 `exposed` 置回 true 即可放开。
2. **OAuth2 门面未接线**：`login_with_oauth`/`OAuth2Refresher` 已在 engine 层可用，`sync_account`/SMTP 仍走旧登录分支；真授权还需 Gmail/Outlook CLIENT_ID（占位符纪律）。
3. **鸿蒙 bundleName 未切 `cn.jmail.app`**：本机调试 profile 绑 `com.jmail.app`，切换会 SignHap `00303074` 阻断 → 本波回退并留注释；待 AGC 重签 profile 时一次性切换（同时改 `Notifier.ets`/`BackgroundSync.ets` 常量与通知 wantAgent）。
4. **API 12 运行时未验**：`compatibleSdkVersion=5.0.0(12)` 已被 hvigor 接受、产物 `minAPIVersion=50000012`，但无 API 12 设备/镜像（禁 adb/hdc）。
5. **跨端备份互导**：按 **ADR v0.3a**（docs/02 §9.2 已登记）收窄 D-23 口径为「同设备可互导 + 跨端待备份口令（Argon2id 重加密）方案」，M3 备份互导门禁前须落地。
6. **真机项未验**（本会话无通道授权）：鸿蒙 Asset Store 真实读写/锁屏取密/ACTION_VIEW/通知并存/后台时延；Android 通知 Action 落库、图片内联大图耗时、隐私门禁四道可视路径；三端冷启与后台收信时延。
7. **`mail_important` 渠道移除**：老安装需卸载重装或由代码 `deleteNotificationChannel` 清理（已实现清理路径）。

## 4. 构建与产物

| 产物 | 大小 | 备注 |
|---|---|---|
| `Jmail-0.8.0.exe` | 见 `releases/v0.8.0/SHA256SUMS.txt` | 产物层脱敏复扫 + 启动冒烟见构建日志 |
| `Jmail-0.8.0-cn-arm64-v8a.apk` | 25,014,334 B | per-ABI，≤30MB 门禁 |
| `Jmail-0.8.0-cn-armeabi-v7a.apk` | 19,873,036 B | per-ABI |
| `Jmail-0.8.0-harmony-signed.hap` | 见归档 | `versionCode=9`、`compatible=12` |

## 5. 纪律与偏离记录

- 未执行：git tag、GitHub/Gitee Release、`website/update/latest.json`、官网 fleet SSH 部署、需求池状态回写（发版权在 6760969b）。
- 已执行且留痕：`docs/02 §9.2` 新增 **ADR v0.3a**；`website/privacy.html` + `assets/i18n.js` 隐私政策 v1.1（新增两行数据清单）；`releases/v0.8.0/COMPLIANCE-CHECK.md` 合规自检（①②④ 通过、③ 挂账）。
- 版本偏离：`release-request.json` nextVersion 0.7.1 → 实际 0.8.0（理由见文首）。
- 绑定：`core/bindings/android/uniffi/jmail_api/jmail_api.kt` 再生成后 sha256 = `17cecec6b5e02445b38d214ff5ba2bce40d856938b9cd492de59c9f560e425b7`，`ci-android.yml` 指认值已同步（model 未变 `3c8be2f7…`）。
