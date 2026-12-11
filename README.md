# Jmail（捷妹儿）

多账户聚合、本地优先的邮件客户端。Windows 单文件绿色版 → Android → 鸿蒙（HarmonyOS NEXT）。官网：[jmail.cn](https://jmail.cn) · 镜像 [jmail.vip](https://jmail.vip)。

- 三栏界面（账户 / 文件夹 / 列表+阅读窗），多账户聚合收发
- 本地优先：SQLCipher 加密库 + FTS 全文检索，增量同步，离线先行操作
- 自建 IMAP/SMTP 协议栈（rustls），代理全链支持（SOCKS5/HTTP，含订阅与分流）
- PGP 端到端加密、规则引擎、定时发送、智能通知、追踪像素防护
- 在线自更新（latest.json 契约），官网 [changelog](https://jmail.cn/changelog.html) 逐版公示 SHA256

## 发布记录

### v0.8.0（2026-12-11 · 移动端能力补齐：收信/通知/附件/草稿/安全/运维 22 条）

三端同步升版（版本四处一致 PASS），本波按 LB「逐条核实手机版」指令把移动端从骨架推到可用：

- **鸿蒙凭据持久化贯通**：新增 `CredentialVault`（Asset Store 存主密码 + Preferences 降级链），冷启不再退化成内存库；设置→关于显示 `keystoreKind` 实值，术语真值可见
- **鸿蒙全链互动补齐**：设置页九行（账户管理/外观/发件箱/关于/语言/通知/标签/规则/备份诊断）、列表 ⋯ 六动作、阅读页五动作（回复预填+`Re:`/`Fwd:` 去重+引用）、断点 sm/md/lg 顶层三态、LazyForEach+下拉刷新+触底加载、聚合收件箱跨账户+账户色标、手势四件套/长按多选/批量条/撤销 5s/离线横幅
- **反钓鱼三态横幅（双端）**：core `risk_flags` 五信号真算真下发（显示名与域名仿冒/Reply-To 不一致/认证失败/链接文字不符/危险附件），移动端按危险·可疑·提示三档呈现并可展开命中项
- **双端安全收口**：图片代理接线（放行后经 core 取字节内联 `data:`，`blockNetworkImage` 恒开、CSP 只放 data、`shouldInterceptRequest` 兜底，取不到一律清空 URL）；鸿蒙/Android 首启隐私门（同意前零 init 零联网零调度）；Android 主密码 KEK 入 AndroidKeyStore、`master.pass` 退役并覆写擦除、release 明文残留 fail-closed；应用锁 + FLAG_SECURE
- **收信与通知**：Android 三级后台收信（WorkManager + dataSync 前台服务 + Android 15 `onTimeout` 降级）+ 五渠道通知 + 按会话折叠 + 深链 + Action（标记已读/归档）；鸿蒙长时任务 + workScheduler + 通知按 threadId 并存、关闭实时收信释放 IDLE、冷启恢复
- **附件与草稿**：双端选取→发送→阅读页附件条→保存→**系统打开**全链；草稿箱改读 core 草稿表（首存 INSERT、后续 `update_draft`，不再堆重复行），支持续写与删除
- **整理与运维**：规则 CRUD 页（Android 新增）、标签/稍后在默认手势配置下可达、稍后处理（snooze）三档；备份/恢复（含回滚提示）、EML/MBOX 导出、**诊断包（邮箱地址打码，零凭据）**
- **core 能力面**：草稿 FFI（`list_drafts`/`delete_draft`）、收信窗口 `sync_window_days` 真正生效（`UID SEARCH SINCE` + 封数窗口取交集，增量不裁剪）、SMTP 无 SIZE 扩展时 25MB 本地预警、标签账号归属校验；**新增 POP3 客户端与同步引擎**（隐式 TLS/STLS、UIDL/TOP/RETR、dot-unstuffing）与 **OAuth2 授权码+PKCE**、SMTP/IMAP **XOAUTH2**
- **发布门禁真实化**：`verify-mobile-matrix.ps1` 重写为 39 项（剔除注释防假绿、per-ABI APK ≤30MB、禁 universal、搜索语法断言指向真实符号），接入构建与发布链；Android 绑定再生成（`RestoreReport` 补 3 字段、新增 `DraftRecord`）并以「生成物 sha256 + 输入摘要」双签 fail-closed；ci-core integration job 停用并写明恢复条件
- **合规**：隐私政策 v1.1（新增「应用锁/生物识别」「本机备份包」两行数据清单）；D-22 第三方 SDK 集合零变化（仅 AndroidX 官方基础库）；跨端备份口径按 **ADR v0.3a** 收窄为「同设备可互导 + 跨端待备份口令方案」

产物：`Jmail-0.8.0.exe`（Windows 单文件）· `Jmail-0.8.0-cn-arm64.apk`（25.01MB）· `Jmail-0.8.0-cn-armv7.apk`（19.87MB）· `Jmail-0.8.0-harmony-signed.hap`（`versionCode=9`，最低兼容 API 12）· SHA256 见 `SHA256SUMS.txt`；归档 `releases/v0.8.0/`

### v0.7.0（2026-12-10 · 需求池全量收口版）

工程里程碑：需求池 165 条全量清零（完成发布 149 / 已关闭 16 / 非终态 0），jmail.vip 站点样式统一：

- **需求池 15 条处置闭环**：R-20261203-012（在线升级）/ R-20261209-004（D-08 updater 六模块）/ R-20261209-017（鸿蒙 NAPI init）核对回写「完成发布」；R-20261204-073（jmail.vip 右上角按钮样式统一）实修达成（首修选择器未命中经复审抓出→二修 `.header-inner .theme-btn`+缓存戳 20261210b 生效）；R-20261207-104（QQ 两层映射，ADR v0.2c 已采纳）/ R-20261207-105（未读徽章口径，维持 thread 聚合）/ R-20261208-107（波次报告哈希核对，lead 已补注记）关闭；8 条历史记录核对无待办后收口
- **jmail.vip 按钮样式统一**：根因 `.theme-btn`（EN/🌙 深色两按钮）无 CSS 定义（浏览器裸默认样式）→ 补 `.site-nav .theme-btn` 规范（padding/圆角/hover 与导航链接全等 + focus-visible）并部署上线（缓存戳 v=20261210，线上终验 PASS）
- **工程收口**：新增 `scripts/pool-status-update.ps1` 受控状态回写工具（备份/幂等/读回校验），补上池治理缺失的回写入口

产物：`Jmail-0.7.0.exe` · `Jmail-0.7.0-cn.apk` · `Jmail-0.7.0.hap` · SHA256 见 `SHA256SUMS.txt`；归档 `releases/v0.7.0/`

### v0.6.0（2026-12-10 · 移动端四语言 + 品牌区双态对齐）

移动端两需求交付（LB 指令 + 全自主内测发布闭环）：

- **四语言支持（Android / 鸿蒙）**：简体中文 / 繁體中文 / English / 한국어 全量 UI 文案（Android 157 键 ×4 · 鸿蒙 entry 63 键 ×4 + AppScope label），应用内「设置→语言」即时切换（Android recreate / 鸿蒙 `setAppPreferredLanguage` + 页面重建），重启语言保持，默认跟随系统
- **英韩文长度适配**：设置行摘要、批量条、抽屉、向导字段全量单行省略与弹性布局，长语言不撑破既有行高 token
- **品牌区与 Windows 端完全对齐（AGENTS.md 红线 8）**：logo-plate 双态切图（浅 LOGO1 红板白 J / 暗 LOGO2 白板红 J，`drawable-night` / `dark·media` 限定符自动切换）+「Jmail」拆字双 Text 双皮肤四色（浅 J 红 mail 正文 / 暗 J 白 mail 红）
- **无账户空态修正（鸿蒙）**：未添加账户不再显示「已同步」绿点（对齐 Windows「完成消失」口径）
- **鸿蒙账户向导国际化**：预设 chips / 字段标签 / 测试连接结果 / 同步进度四语全量
- **评审闭环**：simplify-review 三视角 11 项裁决修复 10 + GLM-5.4 独立终审 3 必改全落地 + 双真机内测（Android 7 项 / 鸿蒙 10 项全 PASS；繁體 zh-Hant→zh_TW 资源命中实机实证）

产物：`Jmail-0.6.0.exe` · `Jmail-0.6.0-cn.apk` · `Jmail-0.6.0.hap` · SHA256 见 `SHA256SUMS.txt`；归档 `releases/v0.6.0/`

### v0.5.0（2026-12-09 · 移动端首发：Android 版上线）

Jmail 首个移动端版本（M2 十周方案 docs/10 压缩交付 + LB 全权授权自主推进）：

- **Android 版首发（cn APK 官网直下）**：Kotlin + Compose + 共享 Rust 核心（UniFFI/JNA），多账户聚合收发/会话视图/全文搜索/离线先行与 Windows 端同一核心同一库
- **移动端 UI 适应性设计全量**（docs/10 方案落地）：四形态断点（手机单栏 / 折叠屏平板双栏 / 平板横屏三栏 / 桌面窗口键鼠形态）· 底部三 Tab + 账户抽屉 · 手势四件套（下拉刷新/左滑归档/右滑删除/长按多选）· 批量操作条 · 撤销提示条（5 秒内可撤销归档/删除/移动）· 阅读页邮件卡堆叠 + 上下封切换 + 单封动作 · 全屏撰写（定时发送）· 搜索页语法 chips · 离线态横幅 · 账户向导（测试连接→添加→首同步）· 深浅双主题三语
- **桌面窗口键鼠形态**：物理键盘接入自动恢复快捷键四套预设（C 撰写/E 归档/# 删除/S 星标/R 回复/J·K 导航/F5 同步）与 Ctrl+K 命令面板
- **core Tokio runtime P0 修复**：移动端 FFI 线程模型下 6 处裸跑网络函数包入 runtime（Android 原生崩溃根除，17 触点全量审计，桌面行为零变化 311 测试持平）
- **Android 自建发布签名**（商店正式签名随商店接入切换）；鸿蒙 HAP 已构建（AGC 签名接入后随应用市场上架）

产物：`Jmail-0.5.0.exe`（20.7MB）· `Jmail-0.5.0-cn.apk`（57.1MB）· SHA256 见 `SHA256SUMS.txt`；归档 `releases/v0.5.0/`

### v0.4.0（2026-12-08 · 托盘三语 + 失败气泡通知 + 构建脱敏）

托盘体验收口三合一（W41）：

- **托盘菜单 i18n 三语**：托盘七项菜单跟随软件界面语言（简体中文 / 繁體中文 / English）
- **托盘失败气泡通知**：后台隐藏态下收取/发送失败弹 Windows 气泡通知（含错误原文摘要，勿扰模式由系统控制）
- **构建脱敏（exe 路径 remap）**：编译期 `--remap-path-prefix` + 产物层等长替换双保险，发布包零本机路径残留（构建机用户名/工作区路径不入包），内置复扫自校验

Windows 单文件：`Jmail.exe` · SHA256 `ebaf04aa18b3aca0e63c25465585a94ad484a30a40b246937e32a9872419d15e`（脱敏后终值）

归档：`releases/v0.4.0/`（Jmail.exe + SHA256SUMS）

### v0.3.0（2026-12-08 · 系统托盘上线）

对标 Foxmail 的系统托盘能力正式上线（W40）：

- **托盘右键菜单七项**（Foxmail 参照）：显示主窗口(S) / 最小化到托盘(M) / ─ / 收取所有邮箱的邮件(C) / 收取新邮件(G) / 写新邮件(N) / ─ / 退出(X)
- **左键单击托盘图标**：主窗显示 ⇄ 隐藏
- **✕ 关闭语义变更**：主窗关闭按钮 = 隐藏到托盘后台常驻（收邮件不断），托盘「退出(X)」才是真退出——升级用户留意
- **托盘图标**：红底白 J（设计线 LOGO1 正源缩放）
- **左键单击 toggle**：主窗显示 ⇄ 隐藏，与任务栏行为一致
- **X 关闭语义变更（重点）**：点窗口 ✕ 不再退出，而是隐藏到托盘后台常驻（保持收信/通知）；**托盘菜单「退出」才是真退出**——升级用户请留意此行为变化
- **托盘图标**：红底白 J 品牌标识（与 LOGO 双形态规范一致）

Windows 单文件：`Jmail.exe` · SHA256 `62132884a57e18ce6ef72215cfe369ad288a8359c1f42a85bc195b69aa088aab`

归档：`releases/v0.3.0/`（Jmail.exe + SHA256SUMS）

### v0.2.0（2026-12-08 · Stable 公测转正）

公测两轮收官（v0.1.5 发布 + v0.1.5 hotfix 浅色底色换发），正式转 Stable。

特性摘要：

- **代理全链**：SOCKS5/HTTP 代理全量支持（收发/同步/头像/图片代理全覆盖）
- **未读徽章**：文件夹未读计数徽章（folder-badge / folderUnreadCounts）
- **子文件夹离线先行**：rename/delete/move 离线容错 + sync_op STORE 回放（ADR v0.2b）
- **反馈链闭环**：官网反馈表单 → API → 后台 → geo 白名单门禁全链（W36）
- **官网全站改版**：JSON-LD / 版本徽章 / 逐版 changelog SHA 公示 / Pro 定价页 / 8 缺失页面补齐（W37/W38）
- **浅色皮肤底色修复**：邮件列表底色随主题注入（--c-bg-deep），浅暗双态一致

Windows 单文件：`Jmail.exe` · SHA256 `724ce0e53783b16295b43f77fe178796e3f548c3ff92b6d8564ba00efcde8ebe`

归档：`releases/v0.2.0/`（Jmail.exe + SHA256SUMS） · 下载：[jmail.cn/download.html](https://jmail.cn/download.html)
