# M1-W5 测试反馈修复（m1-w5-fix-report）

> 版本 v1.0 · 2026-12-03 · 执行档（GLM-5.3-Flash 子代理 m1w5-fix）· 权威服从：AGENTS.md（v0.6）、docs/02 D-01～D-24、docs/07、AGENTS.md 红线；UI 数值引用 design/tokens.json
> 结论：**YG 测试反馈六项修复（R-20261203-004/005/006/008/009/010）全部落地 + R-007 工程半项落地**；cargo test --workspace **151/151 全绿**（W3 基线 122 + 本轮新增 29）、前端 tsc 零错误、src-tauri cargo check 绿、`npx tauri build` 出新 exe（体积/SHA256 见 §7）。R-007 的 LOGO 设计已分流专职设计代理，工程化（tauri icon 应用）待 YG 择优后下一波执行。

---

## 1. 修复对照总表

| 需求 | 类型 | 状态 | 改动文件 |
|---|---|---|---|
| R-004 无边框窗口 + 主题统一 | 需求 | ✅ | windows/src-tauri/src/main.rs（decorations:false + shadow:true，动态建窗）；capabilities/default.json（start-dragging/minimize/toggle-maximize/close 显式授权）；windows/src/src/components/TopBar.tsx（拖拽区 + 窗口控制组）；styles.css（win-controls 样式） |
| R-005 SMTP AUTH 机制协商 + LOGIN | 缺陷 | ✅ | core/crates/jmail-protocol/src/smtp.rs（AuthMech/parse/negotiate/auth_login）；testmock.rs（机制可配 mock）；mock_tests.rs（5 新集成测试）；jmail-api/src/lib.rs（2 调用点切协商入口） |
| R-006 MIME 源文显示（RFC 2047 + 正文解析） | 缺陷 | ✅ | core/crates/jmail-mail/src/lib.rs（decode_rfc2047 + multipart 展平 + charset 转换）；jmail-sync/src/engine.rs（ENVELOPE 解码入库）；jmail-api/src/records.rs + lib.rs（读取兜底）；jmail-mail/Cargo.toml + core/Cargo.toml（+encoding_rs 0.8） |
| R-007 品牌规范（工程半项） | 需求 | ◐ 工程完成 | windows/src/src/i18n.ts（app.brand=Jmail 三语）；TopBar.tsx（品牌区「Jmail」+ LOGO 占位）；main.rs/tauri.conf title=Jmail；src-tauri Cargo.toml description、commands.rs/main.rs 注释与 panic 文案；website 七页 title/og/keywords/nav/footer 全部去「捷妹儿」（品牌故事段保留一句昵称叙述，lead 允许口径）。**LOGO 三变体设计已分流专职设计代理（design/logo/ 本轮零写入）；tauri icon 工程化待择优后下一波** |
| R-008 数据目录默认便携化 + 迁移 | 需求 | ✅ | core/crates/jmail-platform/src/data_dir.rs（新模块：判定链 + 迁移 + 9 单测）；jmail-platform/src/lib.rs（导出）；windows/src-tauri/src/main.rs + commands.rs（装配 + app_info 扩展）；前端 store/StatusBar/SettingsView（模式标注 + 迁移提示） |
| R-009 设置页返回入口 | 可用性 | ✅ | SettingsView.tsx（「← 返回邮件」头部主入口）；useHotkeys.ts（Esc 优先级：弹窗>设置>阅读窗）；TopBar.tsx（设置钮 toggle 高亮 + tooltip）；ThreadList.tsx（滚动位置保存/恢复） |
| R-010 Foxmail 式可自定义工具栏 | 需求 | ✅ | windows/src/src/components/Toolbar.tsx（新组件）+ composeInit.ts（预填共享）；store.ts（toolbar 配置 + markMessage/syncAllAccounts）；SettingsView.tsx（工具栏配置区）；src-tauri commands.rs（ui_config_get/set → data\ui-config.json）；types.ts/i18n.ts/styles.css |

## 2. R-005 SMTP AUTH（缺陷修复）

**根因**：smtp.rs EHLO 后硬编码 `AUTH PLAIN`，QQ smtp.qq.com:465 仅支持 LOGIN → 服务器拒绝。

1. **机制解析**：EHLO 250 扩展行 `AUTH`/`AUTH=`（旧式 Courier）双形态解析 → `SmtpCaps.auth_mechs: Vec<AuthMech>`（PLAIN/LOGIN/XOAUTH2/CRAM-MD5 识别；未识别忽略；去重保序）；`ehlo_extensions` 保留原文供错误信息。
2. **AUTH LOGIN 状态机**（`auth_login`）：`AUTH LOGIN` → 334（裸提示/base64 "VXNlcm5hbWU6" 均接受，不依赖提示文本）→ base64(完整邮箱) → 334 → base64(授权码) → 235；每步非预期码即 `ProtocolError::Auth` 且带服务器原文（Reply Display）。
3. **机制选择**（`negotiate_auth_mech` 纯函数）：交集中 **LOGIN 优先于 PLAIN**；XOAUTH2/CRAM-MD5-only → `Unsupported`（XOAUTH2 分支预留 M1.5 OAuth）；未宣告任何 AUTH → `Auth` 结构化错误「服务器未宣告 AUTH 机制（EHLO 扩展清单：…）」。
4. **465 隐式 TLS 核查**：`connect()` 中 `Security::Tls` 先 TLS 握手再读 220 问候再 EHLO ✓（隐式 TLS 口径正确，本轮零改动）；STARTTLS 仅 `Security::Starttls` 明文 EHLO 探明能力后升级 + 二次 EHLO ✓。QQ 465（ssl）路径无需改动，报告确认。
5. **测试**（mock fixture `spawn_mini_smtp_with_mechs`，三场景 + 附加）：仅 LOGIN（QQ 式，断言 AUTH LOGIN 全序列含两段 base64、旧 auth_plain 路径必失败、错授权码 535 服务器原文回传）✅；仅 PLAIN（RFC 4616 单行构造不变，`auth()` 协商仍走 PLAIN）✅；无 AUTH 扩展（结构化错误含 8BITMIME/SMTPUTF8 清单）✅；LOGIN>PLAIN 并存优先 ✅；XOAUTH2-only → Unsupported ✅；smtp.rs 8 个纯函数单测（解析/协商/wire shape/RFC4616 回归）✅。
6. **门面**：send_mail（attempt_send）与 test_connection 的 SMTP 分探均切 `c.auth(...)` 协商入口——YG 复测 QQ 账户「测试连接 SMTP ✓ / 发送 ✓」。

## 3. R-006 MIME 源文显示（缺陷修复）

**根因**：① IMAP ENVELOPE 回传未解码 encoded-word（列表/阅读显示 `=?utf-8?B?…?= <info8@qq.com>`）；② BODY[TEXT] 段在 W3 §6-5「裸正文段」判定下把 multipart 源文（boundary + CTE 头 + base64 块）整段当纯文本入库（阅读窗显示 MIME 全文）。

1. **RFC 2047 解码器**（jmail-mail::decode_rfc2047，零正则手写状态机）：B/Q 编码；Q 编码 `_`=空格 + `=XX`；charset 经 **encoding_rs**（utf-8/gb18030/gbk/big5/iso-8859 系列/windows-xxxx，for_label 未识别 → UTF-8 lossy 兜底）；**多段 encoded-word 相邻空白折叠**（RFC 2047 §6.2，含 CRLF 折行形态）；普通文本恒等通过。
2. **正文入库真解析**（替换 text_from_body_section/html_from_body_section）：自有 delimiter 状态机展平 multipart（探测重复 `--boundary` 行，兼容 RFC 2046 preamble）→ text/plain 部件：传输解码（base64/QP）+ charset→UTF-8 → body_text；text/html 部件：同样解码 → blobs(body_html_ref)（sanitize 仍在 get_message 读取时统一做，W3 管线不变）；单部件带 mini 头同样处理；html-only 邮件 body_text 兜底去标签；裸文本路径保持。**W3 §6-5 误判修复**：真实 multipart 邮件不再把 TEXT 段原文当纯文本。
3. **存量兼容（最小可靠方案 = 读取兜底，一次性迁移不做）**：api 投影层 `maybe_decode_legacy`（含 `=?x?B/Q?…?=` 骨架才解码，新数据幂等）应用于 subject/from_text/recipients；get_message 对 `looks_like_mime_body` 命中的 body_text 二次展平。库内数据零改动、可随时回滚；随 re-sync 自然刷新。理由：一次性迁移需写库且不可逆，读取兜底同样达成「列表/阅读显示正常中文」验收。
4. **测试（YG 截图真实结构 fixture）**：boundary `NextPart_62ED1830_124192C8_3B325958` + text/plain & text/html charset="gb18030" + CTE base64 → 展平+解码 ✅（jmail-mail + jmail-sync 双层）；多段 encoded-word subject（B 编码两段折叠）+ encoded-word 发件人显示名 ✅；纯 ASCII/裸 UTF-8 简单邮件回归不劣化 ✅；QP 软换行 ✅；api 投影幂等 ✅。
5. **体积影响**：+encoding_rs 0.8（≈+1.1MB 静态库，见 §7 对比）。

## 4. R-008 数据目录默认便携化（产品决策，ADR 建议 v0.1o）

**判定链**（jmail-platform::data_dir::resolve，纯 std）：① `--data-dir=` 参数 > ② `JmailData` 环境变量 > ③ exe 旁 `data\`（**无条件默认，不再判盘类型**）> ④ exe 旁 data\ 不存在且旧 `%APPDATA%\Jmail\jmail.db` 存在 → **整体迁移**（copy-first → jmail.db 完整性校验 → 清旧目录；失败回退 AppData 且旧数据零损伤）> ⑤ exe 目录不可写（真实写探针判定）→ 回退 `%APPDATA%\Jmail`（回退态标注）。

- **DPAPI 连续性验证**：单测用真实 CryptProtectData/CryptUnprotectData——protect → 迁移 → 从新目录读回 → unprotect 还原 ✅（DPAPI 绑定用户不绑定路径，同机同用户迁移可解密）。
- **五分支 + 迁移单测**（data_dir.rs 9 个测试）：①参数优先 ✅ ②环境变量 ✅ ③既有便携目录 ✅ ④迁移+旧目录清理+嵌套 blobs/webview2 完整 ✅ ④失败回退（exe_dir 为文件模拟不可建）✅ ⑤不可写回退 ✅ 全新安装便携 ✅ DPAPI ✅。
- **UI**：状态栏回退态显示「回退模式（exe 目录不可写）」（warning 色）；迁移完成显示「已迁移至便携目录」；设置页关于区数据目录行显示真实路径 + 模式 + 迁移来源。config/缓存类（accounts.json、webview2\、ui-config.json）均在 data\ 内，自然随目录走。
- **ADR 建议 v0.1o（供 lead 登记 docs/02 §9.2）**：*D-07 数据根默认判定顺序变更——绿色版定位「数据跟着 exe 走」是核心卖点，exe 旁 data\ 升为无条件默认（原「可移动盘才自动便携」废除）；%APPDATA% 降级为不可写兜底 + 旧数据一次性自动迁移源。理由：YG 实测状态栏显示 AppData 路径不符合绿色版心智；迁移成本一次性且可自动完成；DPAPI 同机同用户可迁移，跨机场景仍由 D-15 便携主密码覆盖。影响面：04 §4.1 判定树重画、07 §9 无变化、05/06 移动端无影响。*

## 5. R-009 设置页返回入口

1. 设置页头部行右侧「← 返回邮件」主视觉按钮 ✅。
2. Esc 全局栈优先级：**弹窗（compose/wizard 各自处理）> 设置页返回 > 阅读窗关闭** ✅（useHotkeys Escape 分支重构）。
3. 顶栏设置按钮 toggle 语义：设置态高亮（.active 主色），tooltip 显示「Ctrl+, · 返回邮件/设置」✅。
4. 返回后列表滚动位置/选中态保持：unmount 前 scrollTop 存 store，remount 后 rAF 恢复；选中线程与数据常驻 store，不触发重同步 ✅。

## 6. R-010 Foxmail 式可自定义工具栏

1. **按钮池**（TOOLBAR_POOL 9 项）：收取（当前账户）/收取全部（list_accounts 顺序循环 sync_account）/写邮件/回复/回复全部/转发/删除/标记垃圾/搜索聚焦；**默认显示集**：收取全部/写邮件/回复/转发/删除/标记垃圾。
2. **回复/转发预填**：复用阅读窗口径抽出的 composeInit.ts（Re:/Fw: 主题、净文本引用块分隔线上方引用）；回复全部 = From+To/Cc 去重剔除本账户地址；无选中邮件**置灰** ✅（收取全部在无账户/同步中置灰）。
3. **删除/垃圾诚实行为**：走 W3 `set_message_flags` 同模式——本地即时生效（阅读窗关闭+列表刷新）+ sync_op STORE 入队；服务端回放是 W4 项，toast 明示「服务端 STORE 回放 W4 生效」，无假成功。
4. **设置页「工具栏」区块**：每按钮显隐开关 + 上移/下移排序 + 恢复默认；**持久化 data\ui-config.json**（壳侧 ui_config_get/set，tmp+rename 原子写；数据根便携化后自然随目录走）；改动立即生效 ✅。
5. 图标：内联 SVG 统一 stroke currentColor 16 viewBox，紧凑 30px 行高不挤压品牌行；顶栏/工具栏间距经 1280×800 与 940×600 最小尺寸复核。

## 7. 验收门禁结果（全部真实执行）

| 门禁 | 命令 | 结果 |
|---|---|---|
| ① protocol 专项 | `cargo test -p jmail-protocol` | ✅ 35/35（22 基线 + R-005 新增 13） |
| ② workspace 回归 | `cargo test --workspace`（core） | ✅ **151/151 全绿 EXIT=0**（W3 基线 122 + 新增 29：R-005 13 + R-006 mail 6/sync 1/api 2 + R-008 platform 9；含 api_flow 5、SQLCipher/FTS5 18、mock 全链 35） |
| ③ 前端 | `npm run build` + `npx tsc --noEmit` | ✅ BUILD_EXIT=0（63 modules，dist JS 339.02KB gzip 104.20KB + CSS 12.02KB）+ TSC_EXIT=0 |
| ④ 壳编译 | `cargo check`（src-tauri） | ✅ CHECK_EXIT=0（14s；jmail-platform 依赖接入） |
| ⑤ 出包 | `tauri build`（windows/ 起跑） | ✅ 见 §8（体积/SHA256/路径） |
| ⑥ grep 捷妹儿=0 | windows/src（含 dist 重建后）、tauri.conf.json | ✅ **0 命中**；website 仅品牌故事段 1 句昵称叙述（lead 允许口径） |

**环境坑实录（复现配方）**：
- W2 坑同源再现：src-tauri 与 core 均需 perl（openssl-sys 源码编译）——便携 Strawberry Perl `%TEMP%\sp-perl\perl\bin` + `c\bin` 前置 PATH 后全绿（本轮 core 侧 debug openssl 全量重编一次）。
- `tauri build` 工作目录必须为 `windows/`（CLI 自 cwd 向下找 src-tauri；从 windows/src 起跑报 "Couldn't recognize the current folder as a Tauri project"）。W2 报告未记录此点，本报告补记。
- tauri-build 硬性要求 `icons/icon.ico`（Windows 资源编译），缺失即失败；R-007 图标延后期间以**既有终版 exe 抽取的中性默认图标**占位（`[System.Drawing.Icon]::ExtractAssociatedIcon`），未引入任何 LOGO 设计产物。
- encoding_rs 为 workspace 级新增依赖（R-006）；esbuild 对 CSS 注释内 `--c-*/` 提前闭合的老警告一并清除。

## 8. 产物

| 产物 | 路径 | 规格 |
|---|---|---|
| Jmail.exe（M1-W5） | `windows/src-tauri/target/release/Jmail.exe` | **25,844,736 B（24.65MB，≤25MB 门禁内；基线 24.34MB → +0.31MB = encoding_rs + 工具栏/窗口控制前端增量）** · SHA256 `31B5E6C05825FF1EC9DEF88D0417156814F9CD42177734000F3AD3EE19D31FDC` · 未签名（EV 证书位不变） · 构建用时 5m01s（LNK4099 为静态 OpenSSL 无 PDB 已知噪音） |
| 前端 dist | `windows/src/dist/` | index.html 0.39KB + JS 339.02KB + CSS 12.02KB |
| 本报告 | `docs/m1-w5-fix-report.md` | v1.0 |

**真实迁移场景验证（R-008 验收项，真机执行 ✅）**：临时目录构造 `%APPDATA%\Jmail` 旧数据（jmail.db/secrets.enc/blobs\1\a.bin/webview2）→ 以覆盖 `APPDATA` 环境变量的方式**运行新 exe**（真机、真 DPAPI、真判定链）→ 断言全过：exe 旁 `data\` 生成、jmail.db/blobs 嵌套结构整体迁移到位、旧 Jmail 目录已清理、stderr 输出「已迁移」诊断。进程随后以 EXIT=1 退出为预期（假 DB 字节非 SQLCipher 库，core 初始化失败发生在迁移完成之后）。字节级一致性由 data_dir 单测锁定（fs::read == 原字节）。DPAPI 可解密性由 Windows 真实 CryptProtectData/CryptUnprotectData 单测覆盖（protect → 迁移 → unprotect 还原 ✅）。YG 复测请用 §9.4 步骤（其 jmail.db 为真实库，core 正常打开）。

## 9. YG 复测要点清单

1. **SMTP（R-005）**：QQ 账户（smtp.qq.com:465 SSL）向导「测试连接」→ IMAP ✓ / SMTP ✓；Ctrl+N 发信 → outbox「已发送」；163 账户回归（PLAIN）不受影响。错误授权码 → 失败详情含服务器原文（535…）。
2. **中文显示（R-006）**：QQ 收件箱列表主题/发件人显示正常中文（非 `=?utf-8?B?…?=`）；阅读窗显示正文（非 MIME 源文）；gb18030 邮件无乱码；存量旧邮件（W4 版本前入库）重进阅读窗后正文已展平、主题已解码（读取兜底），列表 snippet 若残留旧乱码以重同步为准。
3. **无边框窗口（R-004）**：顶栏空白区拖拽移动窗口；双击顶栏空白区最大化/还原；右端 ─/□/✕ 三钮（最大化后图标变 ❐ 还原态）；✕ hover 变红；窗口边缘可缩放（940×600 下限）；Esc 关弹窗、Ctrl+K 提示照旧；深色主题顶栏无系统残留色。
4. **数据目录（R-008）**：把旧 `%APPDATA%\Jmail` 保留原样 → 双击新 exe → 首启后 exe 旁出现 `data\`（含 jmail.db/blobs/webview2），状态栏「便携模式 · 已迁移至便携目录」；账户/邮件/已读标记完整可见；**账户凭据可解密（DPAPI 同机同用户）→ 任一账户「立即同步」成功**；旧 %APPDATA%\Jmail 已被清理。若 exe 放在不可写目录（如 Program Files）→ 状态栏「回退模式（exe 目录不可写）」。
5. **设置页返回（R-009）**：三入口均可返回——「← 返回邮件」按钮 / Esc / 顶栏设置钮再点；返回后列表滚动位置与选中态保持、无自动重同步。
6. **工具栏（R-010）**：默认六钮可见；选中邮件后回复/回复全部/转发/删除/标记垃圾可用（无选中置灰）；删除/垃圾 toast 注明 W4 服务端回放；设置页工具栏区开关显隐、↑↓ 排序、恢复默认，改完立即生效且重启保持（data\ui-config.json）；收取全部逐账户顺序同步（状态条转圈）。
7. **品牌（R-007）**：顶栏/窗口标题/官网均显示「Jmail」；**请从设计代理产出的三方案中择优 LOGO**（本报告 R-007 行为占位，择优后下一波 tauri icon 应用到 exe 资源与官网 favicon）。

## 10. 遵循声明

- 选型权威未推翻；**ADR 建议 v0.1o（R-008 D-07 默认判定变更）已按 02 §9.2 流程给出文本（§4），待 lead 登记**；SMTP 机制选择策略（LOGIN>PLAIN）作为实现级决策一并建议登记。
- 依赖新增：encoding_rs 0.8（R-006 charset 转换，02 §1.1 依赖底座建议补记）；无其他新依赖。
- 占位符纪律保持；禁 git commit/push；UTF-8 中文源码全部经 read/edit 工具修改（W3 坑 9）。
- R-007 LOGO 环节已按 lead 指令分流专职设计代理：design/logo/ 本轮零写入、tauri icon 延后、图标占位用中性默认（见 §7 坑实录）；工程半项（文案/占位）已交付。

——报告完（v1.0 · 2026-12-03 · m1w5-fix）
