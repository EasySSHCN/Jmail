# Jmail Android 专项方案（05）

> 版本 v0.1 · 2026-12-03 · 专项档（GLM-5.3-Flash）· 上游：brief.md、01-产品方案.md、02-技术架构.md（选型权威）、03-foxmail-rea-analysis.md
> 本文服从 D-09、D-10、D-15、D-18（02 §9.1 约束），另引用 D-16/D-19/D-20/D-22/D-23/D-24。任何偏离登记于文末「与架构文档的差异」。

## 0. 结论先行

1. **选型确认**：Kotlin 2.x + Jetpack Compose（Material 3）+ UniFFI 绑定 Rust 核心（D-09）；Rust 核心是唯一数据真源，UI 层零协议、零 SQL；Room 仅作可丢弃 UI 投影缓存。否决项维持：Flutter（鸿蒙无官方支持）、KMP、React Native。
   > **工程实测口径（ADR v0.1e）**：AGP 9.4.0（移除 `kotlin-android` 插件写法，改用内置 android 插件）/ Kotlin 2.2.21 / Gradle 9.9.2（wrapper 自举实测）/ Compose BOM 2026.09.00；随 CI 升级，详见 docs/m04-mobile-skeleton-report.md。
2. **后台收信三级体系**（D-10）：WorkManager 周期（≥15 min，底座）→ 实时模式前台服务 `dataSync` 跑 IMAP IDLE（Android 15+ 6h/24h 限额，超限自动降级并提示）→ 厂商推送/FCM 仅作"唤醒信号"（D-18：opt-in 默认关、中继零邮件内容）。
3. **数据分工红线**：邮件/账户/会话/搜索全部在 Rust SQLite（`noBackupFilesDir/jmail/`）；Android 侧只读投影；Room `ui.db` 可随时删除重建，禁存正文与凭据（02 §3）。
4. **双 flavor 单核心**：`cn`（`cn.jmail.app`，华为/小米/OPPO/vivo/荣耀推送 SDK）与 `global`（`app.jmail.global`，FCM），Rust so 三端 ABI 一致（02 §3）。
5. **包体与性能门禁**：≤30MB/ABI（release，store 包）；中端机冷启动 ≤2s、搜索 P95 ≤200ms（对齐 01 §2.2 M2 硬指标）；崩溃率 <0.5%。
6. **里程碑**：M2 共 10 周，W1–W2 绑定流水线 → W3–W6 核心功能+后台 → W7–W8 打包合规 → W9–W10 性能收敛与提审；验收逐条对齐 01 §2.2 M2 硬指标。

## 1. 选型确认表（对齐 02 决策索引）

| 维度 | 选定 | D-ID | 落点 |
|---|---|---|---|
| 语言/UI | Kotlin 2.x + Compose + Navigation Compose + Coroutines/Flow | D-09 | §2 |
| Rust 绑定 | UniFFI proc-macro → 生成 Kotlin（提交仓库），async 导出 `suspend` | D-09 | §3 |
| 依赖注入 | Hilt；图片 Coil；分页 Paging3 | D-09 | §2 |
| 数据真源 | Rust SQLite + FTS5（`noBackupFilesDir`） | D-04/D-09 | §4 |
| UI 派生缓存 | Room `ui.db`（可丢弃）；偏好 DataStore(Preferences) | D-09 | §4 |
| 凭据 | Android Keystore AES-256-GCM，密文存 `noBackupFilesDir`，可选生物识别 | D-15 | §4/§7 |
| 后台收信 | WorkManager 底座 + dataSync 前台服务 IDLE + 厂商推送唤醒 | D-10 | §5 |
| TLS | rustls（核心内），预置 webpki-roots，支持导入企业 CA；无远程校验开关 | D-16 | §3 |
| 推送中继 | jmail.cn/push，opt-in 默认关，零邮件内容 | D-18 | §5 |
| 崩溃/统计 | 自建接收端 opt-in 默认关；禁国内第三方 SDK | D-19/D-22 | §7 |
| 签名 | Play App Signing（global）；cn 各商店正式签名密钥离线保管 | D-20 | §6 |
| 备份 | 同 `schema_version`，zip(db+blobs+manifest) 与 Win/鸿蒙互导 | D-23 | §4 |

## 2. 工程结构与模块划分

```
jmail-android/
├─ app/                        # 壳工程：Activity、导航、flavor 差异
├─ core/                       # UniFFI 生成的 Kotlin 绑定 + KeyStore 桥（§3）
├─ data/                       # Repository 层：core 事件流 → StateFlow；Room 投影缓存
├─ feature/                    # UI 模块
│  ├─ mailbox/                 # 聚合收件箱/文件夹/列表（Paging3 + 会话线程）
│  ├─ reader/                  # 阅读器：邮件卡堆叠、附件、反钓鱼横幅、图片代理开关
│  ├─ compose/                 # 撰写：身份/签名切换、附件、定时发送、草稿缓冲
│  ├─ search/                  # 全文搜索（核心 FTS5，结果流式）
│  ├─ settings/                # 账户管理、通知、免打扰、诊断导出、备份
│  └─ onboarding/              # 账户向导（QQ/163 授权码、Gmail/Outlook OAuth）、隐私弹窗
├─ push/                       # 推送抽象
│  ├─ push-api/                # PushTransport 接口 + 中继注册协议（§5.3）
│  ├─ push-huawei/ push-xiaomi/ push-oppo/ push-vivo/ push-honor/  # 仅 cn flavor 依赖
│  └─ push-fcm/                # 仅 global flavor 依赖
├─ service/                    # IdleForegroundService（dataSync）、WorkManager 调度器
└─ design/                     # design/tokens.json 生成的 Compose Theme（三端一致，01 §3.5）
```

- 模块规则：`feature/*` 只依赖 `data/`；`data/` 只依赖 `core/` + `push-api/`；`app/` 按 flavor 装配 `push-*` 实现（Hilt multi-bindings）。UI 层零协议、零 SQL（D-01/D-02）。
- `minSdk = 29`（Android 10；与 08 §5.2 兼容矩阵 10/12/14/15 对齐——8/9 份额极低且通知/后台限制差异大，不再覆盖）；`targetSdk` 随当期 Play 要求（API 35）。
- 网络安全配置：`networkSecurityConfig` 禁明文；`allowBackup=false`、`dataExtractionRules` 排除凭据与 jmail.db（02 §3）。
- i18n：交付简中/繁中/英三语资源（values、values-zh-rTW、values-en），验收标准含三语界面截图核对（对齐 01 §2.1 外观项）。

## 3. Rust 核心 UniFFI/JNI 接入清单

### 3.1 绑定流水线
- 目标三元组：`aarch64-linux-android`、`armv7-linux-androideabi`、`x86_64-linux-android`（x86_64 仅 debug 与模拟器）；`cargo-ndk` 出 `libjmail_core.so` 放 `core/src/main/jniLibs/<abi>/`；release 全量 `strip` + `lto="fat"` + `panic="abort"`。
- 生成：`cargo run -p jmail-api -- uniffi-bindgen generate --library target/<abi>/release/libjmail_core.so --language kotlin --out-dir core/src/main/java`；生成代码**提交仓库**（code review 可见、CI 不必装 NDK 也能编译 Kotlin 层）。
- 版本防错配：so 内嵌 `core_version` + `schema_version`（D-23），`core/` 启动时校验，不匹配即 fail-fast 并提示重装（防 so 与生成代码不同 commit）。

### 3.2 接口面（`jmail-api` 门面，Android 视角）
> **M1-W1 已落地（2026-12-03）**：`JmailCore`：`new / add_account / sync_account / list_threads / list_folders / list_messages / get_message / search_threads / save_draft / send_mail / process_outbox / append_sent_copy / folder_sync_state / keystore_kind` + 同步进度回调（完整签名见 docs/m1-core-report.md §3，Kotlin 绑定已入库）。下图草图为 **M2 目标面**（backup 互导、subscribe_events→Flow 等为 M2 增量；方法名以实际导出为准，本节为 Android 视角的意图表达）。
```rust
#[uniffi::export]
impl JmailApi {
    pub async fn list_threads(&self, q: ThreadQuery) -> Result<ThreadPage, JmailError>; // 会话列表统一命名 thread（D-24，禁 sessions 撞名）
    pub async fn get_message_body(&self, id: i64) -> Result<SanitizedBody, JmailError>; // 已净化 HTML + 图片策略
    pub async fn search(&self, syntax: String, limit: u32) -> Result<Vec<SearchHit>, JmailError>;
    pub async fn send(&self, draft: DraftInput) -> Result<i64, JmailError>;      // 入 outbox 队列
    pub async fn sync_now(&self, account_id: Option<i64>) -> Result<SyncReport, JmailError>;
    pub fn subscribe_events(&self, l: Box<dyn CoreEventListener>);                 // 变更事件流
    pub async fn backup(&self, dir: String) -> Result<String, JmailError>;        // D-23 互导
}
#[uniffi::export(callback_interface)]
pub trait CoreEventListener { fn on_change(&self, ev: CoreEvent); }               // → Kotlin Flow
#[uniffi::export(callback_interface)]
pub trait KeyStoreBridge {                                                        // D-15 注入点
    fn get(&self, cred_ref: String) -> Option<Vec<u8>>;
    fn put(&self, cred_ref: String, blob: Vec<u8>) -> bool;
    fn delete(&self, cred_ref: String) -> bool;
}
```
- Kotlin 侧约定：所有调用固定 `Dispatchers.IO`（核心内部 tokio 自管，UI 线程零阻塞）；事件经 `callbackFlow` → `SharedFlow`，由 `data/` 去重后驱动 Room 失效与列表刷新。
- `AndroidKeyStoreBridge`：Keystore 生成不可导出 AES-256-GCM 密钥（`setUserAuthenticationRequired` 可选绑生物识别，Pro），密文落 `noBackupFilesDir`；密钥材料 `zeroize`（D-15/02 §6.1）。
- UniFFI 回调仅单线程调用：`CoreEventListener` 实现内立即 post 到协程，不在回调内做重活。

## 4. 数据层分工：Room 与共享库边界（D-09 表格落地）

| 数据 | 权威存储 | Android 侧形态 |
|---|---|---|
| 账户/文件夹/邮件/会话/规则/标签/FTS | Rust SQLite `noBackupFilesDir/jmail/` | 只读投影：Paging3 `PagingSource` 包装 UniFFI 分页查询 |
| 凭据/OAuth token | Keystore 密文 | Rust 经 `KeyStoreBridge` 回调读取；DB 只存 `cred_ref` |
| UI 偏好（主题/通知/手势） | DataStore(Preferences) | Room 不参与 |
| 草稿自动保存 | Rust drafts 表 + outbox draft 态（02 §5.1） | Compose 内存缓冲 + 5s 防抖落核心 |
| 列表投影缓存/滚动位置/头像索引 | Room `ui.db` | **可随时删除**；核心事件驱动失效；损坏即重建 |
| 推送 token / 同步调度状态 | Rust `sync_state` + WorkManager | — |

- 红线：Room 不存正文、不存凭据（02 §3）；接受双 SQLite（Room 系统 SQLite + 核心 bundled）并保留文档化决策；若维护成本超阈值，投影缓存下沉 Rust、Room 退役（02 §3 已预留该出口）。
- 备份/迁移：备份包 = zip(`jmail.db` + `blobs/` + `manifest.json`)，与 Windows/鸿蒙互导（D-23）；恢复时 Room 投影全量重建。
- 本地数据分级加密（D-04a）：`jmail.db` 走 SQLCipher，`blobs/`（raw MIME）逐文件 AEAD（XChaCha20-Poly1305），密钥由 KEK 派生；默认开启，性能敏感设备可整体降级关闭（降级时首启强提示）——与 Windows/鸿蒙同口径。

### 4.1 正文渲染

- Android 端邮件正文用系统 **WebView** 渲染：**禁 JS**，`sandbox` 等效配置（`javaScriptEnabled=false`、`allowFileAccess=false`、`allowContentAccess=false`、`mediaPlaybackRequiresUserGesture=true`），与 02 §2.2 sandbox iframe 同一安全语义。
- 加载方式：**WebViewAssetLoader** 本地协议（`https://appassets.androidplatform.net/...`）加载核心净化后的 HTML，不经文件路径、不落临时明文文件；链接拦截（`shouldOverrideUrlLoading`）→ 用户确认后系统浏览器打开。
- 净化链复用 07 §13（ammonia 白名单 + 相对化链接 + 图片代理），Android 侧不重复实现；净化 HTML 由核心 `get_message_body` 下发（§3.2）。
- 口径与 06 §8 一致：两端均为「核心净化 + 本地协议加载 + 禁 JS/无脚本执行」。
- 03 文档借鉴落地：同步变更先落 `sync_op` 再上推（03⑦-6）已由核心实现，Android 只消费结果事件；子系统日志（imap/sync/smtp 分文件、地址脱敏）经核心日志导出到诊断包（03⑦-11）。

## 5. 后台收信策略（D-10 三级体系）

### 5.1 第 1 级：WorkManager 周期（底座，永远在）
- `PeriodicWorkRequest<SyncWorker>(15, MINUTES, flexInterval 5min)`，默认 15 min，设置页可选 15/30/60 min；约束默认不限电量（用户可选"仅 Wi-Fi/充电时"）；`ExistingPeriodicWorkPolicy.UPDATE` 防重复。
- `SyncWorker` 调 `core.sync_now()`，指数退避（5min→30min→2h）由核心 `sync_state` 记录；Doze 下 WorkManager 会被推迟，属预期行为，由第 2/3 级补实时性。
- 账户级互斥由核心保证（每账户单飞行，02 §5.2），Worker 无需自身加锁。

### 5.2 第 2 级：实时模式（前台服务 IDLE）
- `IdleForegroundService`，`foregroundServiceType="dataSync"`；常驻低调通知（渠道 `sync_status`，`IMPORTANCE_MIN`）；服务内循环：per-account IMAP IDLE → EXISTS/FLAGS/EXPUNGE 事件 → 核心 → 通知（§6）。
- Android 14+ 需声明 `FOREGROUND_SERVICE_DATA_SYNC` + `POST_NOTIFICATIONS`；**Android 15（API 35）dataSync 6h/24h 限额**：实现 `onTimeout()` → 保存 IDLE 状态 → `stopSelf` → 自动切换第 1 级并发一次通知"实时模式今日额度已用完，已切到周期同步"（D-10 约定）；次日重置自动恢复。
- 开关：设置页"实时收信"默认开（前台服务模式合规、无配额前无害）；用户关闭则仅剩 1+3 级。
- 国内 ROM（MIUI/HyperOS、ColorOS、OriginOS、EMUI/HarmonyOS 非 NEXT）杀后台：首启引导页按机型给出自启动 + 电池优化白名单设置路径（跳系统页，不静默申请）；`REQUEST_IGNORE_BATTERY_OPTIMIZATIONS` 仅在用户点击"开启实时收信"时定向弹一次（Play 政策允许邮件同步类申报该理由，需在 Play Console 声明核心功能）。

### 5.3 第 3 级：厂商推送/FCM = 唤醒信号（不是邮件通道）
- 抽象 `PushTransport { register(account): Token; onWake(accountId) }`；收到"账户 X 有变化"后**设备自行拉取**（触发 `sync_now`），消息体零邮件内容（D-18/02 §7.1）。
- 通道矩阵：`cn` → 华为 Push Kit / 小米 MiPush / OPPO Heytap / vivo vpush / 荣耀 Push（各 `push-*` 模块，Hilt 多绑定按品牌选择）；`global` → FCM。
- **默认策略（D-18 演绎）**：推送唤醒 opt-in，**默认关**；开启时需联网 jmail.cn/push 注册设备 token + watch 元数据（仅 Gmail/Outlook 等支持 watch 的提供方），弹窗单独同意并展示收集清单。默认路径 = 前台服务 IDLE + WorkManager，隐私弹窗同意前完全不联网（02 §7.2 §13）。
- 到达率：服务端按品牌分别投递，到达→拉取延迟埋点（opt-in）统计，作为 5.2 引导页文案依据。

### 5.4 到达时延预算（M2 硬指标分解）
| 场景 | 目标 | 依赖 |
|---|---|---|
| Play 版，FCM 醒着 | ≤1 分钟 | 3 级直拉 |
| 国内版，实时模式开 | ≤5 秒（IDLE 推送） | 2 级 |
| 国内版，仅周期 | ≤15 分钟（均值 ≤5 分钟需 2 级或 3 级） | 1 级 |

## 6. 通知与免打扰

- 渠道设计（Android 8+ NotificationChannel，均可单独关闭）：
  | 渠道 | 重要级 | 内容 |
  |---|---|---|
  | `mail_new` | HIGH（横幅+声音） | 新邮件；按账户聚合；正文预览可选隐藏 |
  | `mail_important`（Pro 智能通知） | HIGH | 仅核心规则判定为重要（发件人白名单/主题关键词/risk_flags 过滤） |
  | `send_failed` | DEFAULT | outbox 重试耗尽（D-14 failed 队列） |
  | `sync_status` | MIN | 前台服务常驻 |
  | `security` | DEFAULT | TOFU 证书变更、反钓鱼高危提示 |
- 交互：通知按会话折叠（`thread_id` 分组）；Action：已读/归档/快捷回复（回复走核心 send，通知直响后收起）；点击深链到对应会话。
- 免打扰：跟随系统 DND（`NotificationManager` 通道天然受控）之外，应用内提供：静音时段（如 22:00–8:00）、按账户静音、按会话静音（`thread.is_muted`，核心字段）；锁定屏隐私模板 `PublicVersion`（仅"新邮件 N 封"）可选。
- Android 13+ 运行时权限 `POST_NOTIFICATIONS`：首次同意隐私政策后弹一次，拒绝则引导到渠道设置；拒绝后通知降级为应用内红点。
- 应用锁：Keystore `setUserAuthenticationRequired` + `BiometricPrompt`，Pro 可选（D-15）；锁屏后 `jmail.db` 页面内容由 `FLAG_SECURE` 可选遮蔽（用户开启）。

## 7. 双轨打包、签名与商店审核要点

### 7.1 构建矩阵（双 flavor × 三 ABI）
```kotlin
android {
    flavorDimensions += "channel"
    productFlavors {
        create("cn")     { applicationId = "cn.jmail.app";   /* 厂商推送 SDK 依赖 */ }
        create("global") { applicationId = "app.jmail.global"; /* FCM 依赖 */ }
    }
    splits { abi { isEnable = true; reset()
        include("arm64-v8a", "armeabi-v7a", "x86_64"); isUniversalApk = false } }
    buildTypes { release { isMinifyEnabled = true; isShrinkResources = true } } // R8 fullMode
}
```
- 分发形态：`global` → Play **AAB**（Play App Signing，按设备分发 ABI）；`cn` → **APK per-ABI**（国内商店不认 AAB/AAB 自动拆分，手动出 `cn-arm64-v8a-release.apk` 等 2~3 个包，商店各传对应包；x86_64 仅官网直下/模拟器）。
- so 体积策略（≤30MB/ABI 门禁）：release `lto=fat + strip`；jieba 词典裁剪为高频词表放 assets（首启校验、随包；全量词典走官网下载包——若仍超标，回退 bigram-only，搜索质量由 01 指标兜底复测）；coil/webp 头像索引随 Room 删除即可。包体进 CI 门禁：每 PR 输出 per-ABI size diff。
- 版本：`versionCode = (major*1_000_000 + minor*1_000 + patch)*10 + channelIdx`，双轨各自递增互不影响。

### 7.2 签名（D-20）
| 轨 | 方案 |
|---|---|
| global/Play | 本地 keystore 作为 upload key → Play App Signing 托管正式签名；密钥离线保管 |
| cn 各商店 | 直接以正式签名 APK 提审（无托管机制）；正式 keystore 离线保管（D-20），CI 用托管机密中的 upload/内测签名 |
- 双包名（`cn.jmail.app` / `app.jmail.global`）各走各签名配置；升级证书从首版锁定，`minSdk` 内不做签名轮换计划。
- 内测：global 走 Play internal testing；cn 走 fir/蒲公英式自建分发（避免第三方统计 SDK，D-19）或商店内测通道（华为/小米均支持灰度）。

### 7.3 国内商店审核要点（华为/小米/OPPO/vivo/应用宝 五大必上；荣耀为拓展渠道，不在 M2 门禁内）
- 硬性前置：软著证书、ICP 备案 + **App 备案**（包名、签名 MD5、公钥、SDK 清单，02 §7.3）；隐私政策应用内首启弹窗（同意前零联网）、收集清单、第三方共享清单（厂商推送 SDK 逐家列出）。
- 高频退回点：① 未同意隐私政策即初始化推送 SDK → 推送 SDK 懒加载（首启同意后才 init，`ContentProvider` 自动初始化用 `tools:node="remove"` 全部关掉）；② 权限说明缺失 → 每权限用途文案进商店表单与应用内；③ 测试账号 → 提供双账户（QQ 授权码 + Gmail 测试模式）；④ 目标 API 与隐私检测项 → CI 前置自检（各商店检测工具 + 自建静态扫描）。
- 国内版禁内置任何统计/崩溃 SDK（D-19），崩溃采集用自建接收端 opt-in（默认关）。

### 7.4 Google Play 审核要点
- Data safety 表单：按 02 §7.1 逐项如实填报（邮件内容不收集；更新检查无标识；FCM token 属设备标识需申报用途）；IARC 内容评级；账号删除入口（Play 政策：若应用允许创建账户——Pro——须提供 Web 端删除链接 + 应用内入口）。
- 目标 API 以当期要求为准（API 35 起）；`REQUEST_IGNORE_BATTERY_OPTIMIZATIONS` 在 Console 申报"邮件核心功能"白名单理由，附演示视频，避免被下架。
- Gmail OAuth：内测 `testing` 模式 ≤100 用户；公测走 Gmail API 敏感范围验证（01 附录 B）。

## 8. 里程碑与验收标准（M2，10 周，01 §2.2）

| 周 | 交付 | 出口条件 |
|---|---|---|
| W1–2 | 工程骨架 + Hilt/Compose 脚手架；UniFFI 流水线三 ABI 出 so；账户列表/邮件列表 Paging3 通 | so 启动校验通过；列表 60fps 滚动（10 万封基准库） |
| W3–4 | 阅读/撰写/搜索接核心；Room 投影缓存 + 事件驱动失效；通知基础渠道 | 搜索 P95 ≤200ms（中端机实测）；离线可读可搜 |
| W5–6 | 后台三级收信全通；Doze/杀后台真机矩阵实测；通知折叠与 Action | IDLE 在线新信 ≤5s；WorkManager 周期可达；dataSync 超时降级演练通过 |
| W7 | 免打扰/静音/应用锁；诊断导出；备份互导（Win↔Android 同 schema） | `ui.db` 删除重建无感；备份互导通过 |
| W8 | 双 flavor 打包 + 签名流水线 + 商店素材；内测分发 | per-ABI ≤30MB；签名链校验通过；内测版可安装升级 |
| W9 | 性能冲刺（冷启动 ≤2s/搜索/包体）；崩溃收敛 <0.5%；适配 Android 15 | 硬指标全绿；无 P0/P1 |
| W10 | 五大商店 + Play 提审；Bugbash；RC | 商店隐私检测 0 高风险；提审材料齐（软著/备案/测试账号） |

**M2 整体验收（Go/No-Go）**：功能对齐 M1 ≥95%；中端机冷启动 ≤2s、搜索 ≤200ms；包体 ≤30MB/ABI；国内通道新信平均 ≤5 分钟（实时模式开启）、Play FCM ≤1 分钟（非杀后台；前提为用户 opt-in 推送中继且账户支持 watch，§5.3）；离线可读/可搜/可写草稿；五商店 + Play 上架；崩溃率 <0.5%。

## 9. 风险与应对

| # | 风险 | 概率/影响 | 应对 |
|---|---|---|---|
| R1 | Android 15 dataSync 6h 限额致"实时"名不副实 | 高/中 | onTimeout 自动降级 + 明示文案；引导厂商推送（opt-in）；到达率埋点验证 |
| R2 | 国内 ROM 杀后台，纯 WorkManager 到达超 5 分钟 | 高/高 | 三级叠加 + 机型引导页 + `IGNORE_BATTERY_OPTIMIZATIONS` 定向申请；商店表单如实说明 |
| R3 | 厂商推送通道到达率/配额不稳（每家差异大） | 中/中 | 按品牌独立统计到达率；失败自动回退 1/2 级；通道能力探测 |
| R4 | 双 SQLite（Room+核心）一致性维护成本 | 中/中 | 投影只读 + 可重建兜底；成本超阈值即执行 02 §3 预留出口：下沉 Rust、Room 退役 |
| R5 | 包体超 30MB/ABI（so + FTS 词典） | 中/高 | LTO+strip、词典裁剪、R8；CI size 门禁；兜底 bigram-only 分词复测指标 |
| R6 | UniFFI so 与生成 Kotlin 版本错配 → 运行时崩溃 | 中/高 | so 内嵌版本号启动校验 fail-fast；so 与绑定同 commit 出包；冒烟用例进 CI |
| R7 | 未同意隐私政策即初始化推送 SDK，商店退回 | 高/中 | 懒加载 + 全量禁用自动初始化 ContentProvider；提审前自检清单 |
| R8 | `IGNORE_BATTERY_OPTIMIZATIONS` 被 Play 判滥用 | 低/高 | Console 申报核心功能 + 视频；仅用户主动开启实时收信时定向弹 |
| R9 | jieba 词典内存峰值影响冷启动 ≤2s | 中/中 | 懒加载于后台线程；词典裁剪；基准库冷启动进 CI |
| R10 | 国内合规周期（软著/App 备案）晚于 W10 | 中/高 | M1.5 即启动（02 §7.3）；W8 前备齐提审材料；若卡点先发官网直下灰度 |

## 与架构文档的差异

无推翻性差异，两处**演绎说明**（不改变 D-ID 结论，仅落地细化）：
1. **厂商推送默认关**（D-18 演绎）：D-10 允许厂商推送作唤醒信号，D-18 规定推送中继 opt-in 默认关、国内版默认无中继。本文将"厂商推送唤醒"整体定义为 opt-in 功能（需 jmail.cn/push 注册设备 token），默认路径 = 前台服务 IDLE + WorkManager。理由：国内厂商通道同样要求服务端持 token 调厂商 API，与中继同隐私性质，必须同受 §7.2 §13 单独同意约束。
2. **Room 退役触发条件量化**（02 §3 预留出口的具体化）：当投影缓存相关缺陷修复占 Android 迭代 >10% 或双库联调导致 M2 周计划连续 2 周延期时，触发"投影下沉 Rust、Room 退役"评审。理由：02 未给触发阈值，M2 周期紧，需要可执行的判据。
