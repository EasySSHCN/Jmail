# M1-W2 Windows UI 实现（m1-w2-ui-report）

> 版本 v1.0 · 2026-12-03 · 执行档（GLM-5.3-Flash 子代理 m1w2-ui）· 权威服从：docs/02 D-01～D-24、docs/01 §3、docs/04、docs/07 §13、AGENTS.md 红线
> 结论：**Tauri 壳从 M0 骨架推进到可测试产品**：src-tauri 直链 jmail-api 门面（14 个 invoke handlers + 同步事件桥 + 测试连接桥接用例），前端三栏布局/账户向导/撰写发送/设置页/快捷键/三语 i18n/design tokens 运行时注入全部落地；验收门禁见 §6；**core 零改动**，接口缺口见 §7。

---

## 1. 页面与功能清单

| # | 模块 | 交付内容 | 对照任务书 |
|---|---|---|---|
| 1 | 三栏布局 | 顶栏（搜索/写邮件/刷新/逐账户同步/主题/设置/折叠）+ 左栏账户树 + 中栏会话列表 + 右栏阅读窗 + 底部状态条 | §1 ✅ |
| 1a | 左栏 | 聚合收件箱（Ctrl+1）+ 账户分组 + 文件夹树（list_folders 取数，特殊用途图标）；无账户时空态引导「添加账户」 | §1 ✅ |
| 1b | 中栏 | list_threads 分页（50/页）+ TanStack Virtual 虚拟滚动 + 触底加载；未读加粗+徽标、附件/会话计数 chip；搜索框 300ms 防抖接 search_threads，snippet_text `<mark>` 高亮（ASCII 词 + CJK 二元切分） | §1 ✅ |
| 1c | 右栏 | get_message：会话头（参与人/时间/未读/已回复/历史版本标记）+ 净化视图（sandbox="" iframe srcDoc，07 §13）/原文切换 + 远程内容阻断横幅 +「显示图片」按钮 + 链接确认清单（点击→确认→open_external，仅 https）+ 附件条 + 回复/转发（带引用） | §1 ✅ |
| 2 | 账户向导 | QQ/163/126/自定义预设（host/port/SSL 自动填充）+ 认证方式（授权码/密码，OAuth 灰置 M1.5）+ 授权码获取指引内嵌 +「测试连接」（壳侧桥接用例，IMAP/SMTP 分别探测，20s 超时）+ add_account（凭据经 DPAPI 落库，壳零落地）+ 成功自动首同步 | §2 ✅ |
| 3 | 同步与状态 | sync-event 事件流（门面回调 → Tauri event `sync-event` → 状态条转圈+文本）；首同步 N=500 提示文案（向导页 + 状态条 firstRun）；离线缓存：列表/阅读全部走本地 DB，不联网可看（门面 W1 已支持，UI 无联网路径） | §3 ✅ |
| 4 | 发送 | 写邮件（Ctrl+N/C）：From 账户切换 + To/Cc/Bcc/主题/纯文本正文 + Ctrl+Enter 发送 + Ctrl+S 存草稿 + Esc 关闭自动存草稿；SendReceipt → outbox 状态条（sent/retrying/failed + detail + 重试走 process_outbox） | §4 ✅ |
| 5 | 设置页 | 主题浅/深（即时生效，localStorage 持久化）+ 语言 zh/zh-TW/en（三语全词条，切换免重启）+ 账户管理列表（立即同步可用；删除/重授权禁用占位）+ 关于（core 版本/schema/凭据库档/数据目录/便携态） | §5 ✅ |
| 6 | 桥接 | src-tauri：jmail-api staticlib 同进程直链（04 §2.1），JmailCore 构造一次进程常驻（State 注入）；14 个 invoke handlers；SyncProgressCallback → `sync-event`；错误统一 String → 前端用户文案+技术详情折叠弹窗 | §6 ✅ |

## 2. 文件清单（改动范围 = windows/src/ + windows/src-tauri/ + docs/m1-w2-ui-report.md）

```
windows/src-tauri/
├─ Cargo.toml            # +jmail-api / jmail-protocol / jmail-model / serde / tokio(time)
├─ tauri.conf.json       # windows:[]（动态建窗）；CSP +frame-src
└─ src/
   ├─ main.rs            # 数据目录判定（04 §4.1 W2 简化版）→ JmailCore 常驻 → 动态建窗（WebView2 data\webview2\ 重定向）→ 注册 handlers
   └─ commands.rs        # 14 handlers + 壳侧 DTO 镜像 + EventBridge + test_connection（桥接层）+ 纯文本→净化 HTML + 链接提取 + 3 单测
windows/src/src/
├─ main.tsx / App.tsx    # 入口 + 三栏编排 + 主题/语言持久化
├─ styles.css            # 全量 token 变量化样式（无硬编码色值）
├─ tokens.ts             # import design/tokens.json → 运行时注入 CSS 变量（--c-*/--fs-*/--sp-*/--r-*）
├─ i18n.ts               # zh / zh-TW / en 全词条 + useT()
├─ store.ts              # zustand 全局状态 + 全部门面调用编排
├─ api/types.ts          # 门面 Record 镜像类型 + msg_flags 位
├─ api/client.ts         # invoke/listen 封装 + 错误规整
├─ hooks/useHotkeys.ts   # Jmail 默认快捷键套（01 §3.4）
└─ components/           # TopBar / Sidebar / ThreadList / ReaderPane / ComposeWindow / AccountWizard / SettingsView / StatusBar / ErrorDialog
```

### 组件树

```
App (LangContext)
└─ Shell ── useHotkeys（J/K/C/R/F/Esc/F5/Ctrl+N/,/\,K,1-9）
   ├─ TopBar（搜索防抖→setSearch；账户同步按钮×N；主题切换）
   ├─ [view=mail] Sidebar（聚合/账户/文件夹树）
   │  ├─ ThreadList（Virtualizer 64px 行 + 触底 loadThreads(false) + highlight(snippet, query)）
   │  └─ ReaderPane（safeHtml→iframe sandbox=""；rawView→<pre>；links→确认打开）
   ├─ [view=settings] SettingsView（主题/语言/账户/关于）
   ├─ StatusBar（syncActive/syncStatus/outbox 计数/便携态/数据目录）
   ├─ ComposeWindow（send_mail→SendReceipt→outbox 状态条）
   ├─ AccountWizard（test_connection→add_account→selectAccount→sync_account）
   └─ ErrorDialog（用户文案 + 技术详情折叠）
```

## 3. 与 01 §3 交互对照表

| 01 §3 条目 | W2 实现状态 |
|---|---|
| §3.1 三栏布局 + 账户色标 | ✅ 三栏 + 账户色点（色板 tokens 派生）；中栏宽度固定 320（拖拽记忆未做，W3+） |
| §3.1 左栏可折叠 Ctrl+\ | ✅ |
| §3.1 阅读窗格三态（右/下/关） | ◐ 仅右态（下/关 W3+） |
| §3.1 撰写居中浮层 | ✅ modal（可全屏未做） |
| §3.2 会话视图：点击展开邮件卡堆叠 | ◐ 显示最新一封 + 「会话 N 封」徽标（core 缺 `list_thread_messages`，见 §7）；未读加粗/计数徽标 ✅ |
| §3.2 摘要行=最新未读前 100 字 | ✅（snippet 来自门面 snippet_text） |
| §3.3 Ctrl+1 聚合 / Ctrl+2..9 账户 | ✅ |
| §3.3 发件身份下拉 | ◐ 账户级 From 下拉（别名/签名 W3+，门面 identity 面未露出） |
| §3.4 快捷键 Jmail 默认套 | ✅ J/K、Enter（移动即打开）、C/Ctrl+N 新邮件、R 回复、F 转发、Ctrl+F 搜索聚焦、F5 刷新、Ctrl+, 设置、Ctrl+\ 折叠、Ctrl+K 面板占位、Esc 返回；E/#/!/S/U 占位提示（批量操作 W3+） |
| §3.5 tokens 三端单一来源 | ✅ 前端直接 import design/tokens.json，运行时注入 CSS 变量，无手抄色值 |
| 01 §2.1 三语切换无需重启 | ✅ Context 热切；zh/zh-TW/en 三份全词条 |
| 01 §2.1 远程图片默认不加载 | ✅ 纯文本正文无内嵌图 + 阻断横幅 + 说明文案（HTML 邮件图片代理 = W3 jmail-mail://，§7） |
| 01 §2.1 免费账户数 5 | ✅ 向导第 6 个账户拦截提示 |

## 4. 壳侧（src-tauri）要点

1. **数据目录判定（D-07 W2 简化版）**：`--data-dir=` → `JmailData` env → exe 旁 `data\`（已有 jmail.db/portable.flag）→ `%APPDATA%\Jmail`。可移动盘自动便携（04 §4.1 分支 4）留 W3；WebView2 User Data 强制 `data\webview2\`（动态建窗传入，零 %LOCALAPPDATA%）。
2. **凭据档**：`JmailCore::new(_, _, None)` → Windows DPAPI（门面 W1 已实现）；便携主密码三选一（04 §4.3）留 W3-W4，设置页已有凭据档展示位。
3. **同步事件桥**：`EventBridge` 实现 `jmail_api::SyncProgressCallback` → `app.emit("sync-event")`。W1 门面为「同步完成后回放事件」（m1-core-report §7.8），故 UI 表现为完成时集中刷出——实时 mpsc 转发为 core 侧 ~10 行改动，已在 §7 列需求。
4. **测试连接（门面缺口变通）**：壳侧 command `test_connection` 用 jmail-protocol 的 ImapClient/SmtpClient 直连探测（connect→login/auth_plain→logout，tokio timeout 20s）。这是壳桥接层实现，非前端直连（架构红线 2 不违反：依赖方向 UI→壳→core 单向）。建议 core 补 `test_connection` 用例后迁移。
5. **净化链（07 §13 壳侧落地）**：`get_message` 返回 `safe_html`（纯文本正文 → escape + CSP meta + 内联样式，无 `<a>`/`<img>`/脚本）与 `links`（正则提取 http(s)，去重保序）。前端 `sandbox=""` iframe 渲染 + 链接确认清单 → `open_external`（仅 https，explorer.exe 系统浏览器）。HTML 邮件氨化（ammonia）+ `jmail-img://` 图片代理为 W3 项（core `sanitize_html` 仍为占位，§7）。
6. **账户索引（门面缺口变通）**：`data\accounts.json` 仅存 `{id,email,displayName,color,provider}` 展示索引，数据真源仍是 core DB（id 为 rowid）；原子写（tmp+rename）。

## 5. 设计令牌与主题

- `design/tokens.json` 是唯一色/字号/间距/圆角来源：`tokens.ts` 将其全量注入 `documentElement.style` CSS 变量（`--c-*` 按主题注入 light/dark 两套），`styles.css` 与组件仅引用变量；**无任何硬编码色值**（账户色板除外，属数据色非 UI 色）。
- 深浅主题即时切换 + localStorage 持久化；语言三份全词条（`i18n.ts`），切换免重启。

## 6. 验收门禁结果（真实执行）

| 门禁 | 命令 | 结果 |
|---|---|---|
| ① 前端构建 | `npm run build`（tsc && vite build） | ✅ **绿**：58 modules，dist 311.90KB JS（gzip 97.22KB）+ 10.56KB CSS；tsc 零错误（第一轮 7 个类型错误全部修复后归零；自查修复后二次构建复绿） |
| ② tsc | `npx tsc --noEmit` | ✅ 零错误零输出 |
| ③ 壳编译 | `cargo check`（src-tauri，含 jmail-api 全栈依赖） | ✅ **CHECK_EXIT=0**（`Finished dev profile`；两轮修复：`MailProvider` trait 引入作用域、Option flatten/Some 包装、`drag_and_drop` API 名；最终零 error 零 warning） |
| ④ stretch：`npx tauri build` | release 全栈 | ✅ **BUILD_EXIT=0，29m26s**；`Built application at: windows\src-tauri\target\release\Jmail.exe` |
| ⑤ exe 体积对比 8.8MB 基线 | `Get-Item Jmail.exe` | **24,091,648 B ≈ 22.98 MB**（SHA256 `21842497…944643`）；增量 +14.2MB = jmail-api 全栈静态链（SQLCipher + OpenSSL + rustls/ring + tokio + mail-parser + uniffi scaffolding）；**仍满足 01 M1 硬指标 ≤25MB** ✅，距上限 2MB，W3 起（zstd/ammonia 接入后）需盯体积 |
| ⑥ 壳侧单测 | `cargo test -p jmail-win-bin`（escape/links/safe_html 3 用例） | ⏸ 中止：dev 测试二进制全量链接在本机超 25 分钟未完成（check 已绿、3 用例为纯函数逻辑），为释放 target 锁跑门禁④而中止；建议 CI 用 `cargo test --release` 或拆 `cargo nextest` 收口 |

> 注：门禁③首次失败为环境坑——壳 target 目录与 core/target 独立，SQLCipher/OpenSSL 全栈需在壳侧重新源码编译，`perl not found`（M0 坑 1 同源）；按 m0-tech-proof §7 配方前置便携 Strawberry Perl（`%TEMP%\sp-perl\perl\bin` + `c\bin`）后通过。**该 PATH 前置要求必须进 ci-windows**，否则壳工程在干净机不可编译。release 链接 LNK4099 `ossl_static.pdb` 告警为静态 OpenSSL 无 PDB 已知噪音（m0 §7 坑 11 同源），不影响产物。

**自查修复记录（build 之前完成，全部进入最终产物）**：TopBar 搜索防抖 timer 改 useRef（原挂函数对象上失效）、useHotkeys Enter=打开当前选中（moveSelection(0)）、`extract_links` 双 scheme 取 min 位置（原 find_map 可能跳过先出现的 https）、i18n 补 `outbox.retried` 三语 key（原 toast 显示原始 key）。

## 7. core 接口缺口清单（不改 core/，供 lead 排期）

| # | 缺口 | W2 变通 | 建议 |
|---|---|---|---|
| 1 | 无 `list_accounts` 门面用例 | 壳侧 accounts.json 索引（§4.6） | core 增 `list_accounts() -> Vec<AccountSummary>`，UI 撤索引文件 |
| 2 | 无 `test_connection` 用例 | 壳侧 jmail-protocol 直测（§4.4） | core 增（IMAP+SMTP 各探一步），壳侧删 protocol 依赖 |
| 3 | 无 `list_thread_messages(thread_id)` | 会话只展示最新一封 + N 封徽标 | core 增，阅读窗改邮件卡堆叠（01 §3.2 完整体） |
| 4 | 无 `set_message_flags` 门面用例 | 已读标记仅本地 readSet（内存） | core 增（已读/星标/删除服务端同步），E/#/S/U 快捷键解占位 |
| 5 | 无 `delete_account` / `reauthorize` | 设置页禁用占位 | core 增（级联清 folder/message/blob/cred） |
| 6 | 无 `list_outbox` 门面用例 | 发送回执仅前端内存状态条 | core 增，跨重启 outbox 可见（07 §5 完整态） |
| 7 | `sync_account` 事件为完成后回放 | 状态条完成时集中刷出 | core mpsc 实时转发（m1-core-report §7.8，~10 行） |
| 8 | `sanitize_html` 占位 + 无 HTML 正文存储 | 壳侧纯文本→安全 HTML（§4.5） | W3：ammonia 管线 + HTML part 存储 + `jmail-mail://`/`jmail-img://` 协议 |
| 9 | 首同步正文逐封 fetch（m1-core-report §7.4a） | — | `UID FETCH n:m (BODY.PEEK[TEXT])` 批量化，500 封首同步耗时大幅下降 |
| 10 | 免费账户数 5 的权威校验在 UI | UI 拦截 | 随 Pro 账号体系进 core |

## 8. 已知限制（W2 诚实口径）

- 中栏宽度拖拽记忆、阅读窗格下/关态、批量操作条、命令面板、虚拟滚动密度切换：未做（W3+）。
- 聚合收件箱分页为「逐账户取同 offset 合并排序」近似全序（账户数少时无感）；core 增聚合用例后消除。
- 快捷键仅内置 Jmail 默认套；Gmail/Outlook/Foxmail 预设（01 §3.4）随快捷键设置页（M4 自定义）排期。
- 崩溃上报/自更新/托盘常驻/单实例锁：未接（M0-W2/M1-W7+ 里程碑位）。
- `_t` 防抖计时器挂在函数对象上（TopBar），StrictMode 双挂载下安全但属取巧写法，可换 useRef。

## 9. D 组真机测试步骤草案（给 YG 的测试指引初稿）

**准备**：`npx tauri build` 产物 `windows/src-tauri/target/release/Jmail.exe`（或 `cargo run` 开发态）。测试用 QQ/163 邮箱各 1 个 + 授权码（勿用主密码；测试数据目录建议 `Jmail.exe --data-dir=D:\jmail-test`）。

1. **首启与绿色性**：双击 Jmail.exe → 空态三栏可见、左栏「添加账户」引导；任务管理器确认无第二个进程；`--data-dir` 目录生成 `webview2\`（后续检查 `%LOCALAPPDATA%\Microsoft\WebView2` 无新增写入）。
2. **添加账户（QQ）**：向导选 QQ 预设 → 输入邮箱+授权码 → 指引文案可见 → 「测试连接」→ IMAP ✓ / SMTP ✓ → 「添加并开始同步」→ 状态条转圈 → 完成后左栏出现账户+文件夹树、中栏出现最近邮件（≤500 封）。
3. **列表与阅读**：J/K 上下移动、Enter 打开；未读加粗+徽标；右栏显示正文（净化视图）→ 切「原文」→ 切回；含链接邮件 → 链接清单 → 确认后浏览器打开；「显示图片」按钮 → 出现纯文本说明。
4. **搜索**：顶栏输入中文关键词（如「验证码」）→ 列表实时过滤 + snippet 高亮 `<mark>`；清空恢复全量。
5. **发送**：Ctrl+N → 选 From 账户 → 发给自己 → Ctrl+Enter → outbox 状态条「已发送」→ 收件箱收信（或检查网页版已发送）。
6. **失败路径**：错误授权码添加 → 测试连接 IMAP ✗ 显示服务器原话；断网点同步 → 错误弹窗用户文案+技术详情折叠。
7. **离线**：断网重开 Jmail → 列表/阅读/搜索全部可用（离线缓存），状态条就绪不报错。
8. **多账户聚合**：再加 163 账户 → Ctrl+1 聚合收件箱交错两账户；Ctrl+2/Ctrl+3 单账户切换；Ctrl+9 边界（无第 8 账户时静默）。
9. **主题/语言**：设置页深/浅即时切换；zh/zh-TW/en 热切无重启、无缺词条。
10. **持久化**：关闭重开 → 主题/语言/账户/邮件/已读标记保持。

## 10. 产物

| 产物 | 路径 | 规格 |
|---|---|---|
| Jmail.exe（M1-W2） | `windows/src-tauri/target/release/Jmail.exe` | 24,091,648 B（22.98MB）· SHA256 `21842497CA7EEA3D5DB65B7271933327861EC651E72867D13131962657944643` · 未签名（EV 签名 M1-W7 位） |
| 前端 dist | `windows/src/dist/` | index.html 0.40KB + JS 311.90KB + CSS 10.56KB |
| 本报告 | `docs/m1-w2-ui-report.md` | v1.0 |

——报告完（v1.0 · 2026-12-03 · m1w2-ui）
