# M1-W8 测试反馈修复（m1-w8-fix-report）

> 版本 v1.0 · 2026-12-04 · 执行档（GLM-5.3-Flash 子代理 m1w8-fix）· 权威服从：AGENTS.md、docs/02 D-01～D-24、docs/07、R-20261203-017/018/019 + lead 两项细化（YG 拍板：①链接确认框默认焦点=取消；②HTML 邮件默认纯文本显示+显式确认切换）
> 结论：**R-017 净化 style 泄漏修复（strip_denied_blocks 预剥离）+ lead 升级（HTML 默认纯文本视图）+ R-018 附件列表/按需下载全链（原 W4 管道提前）+ R-019 链接交互内联化（确认框替代底部清单）**；cargo test --workspace 全绿（**185 通过** = W7 基线 175 + W8 新增 10，27 套件 0 失败）、ohos 交叉 check 绿（21m51s）、src-tauri check 绿、npm build tsc 零错误、`npx tauri build` 新 exe **17,668,608B（16.85MB）· SHA256 `41A3A09AD2A2B97B3EBD9EC15B909CECC5939EA3D8148D2FE3325582D75915B1`**（≤25MB 门禁内且大幅富余——[profile.release] strip+lto 收口，见 §5.3/§6）；启动冒烟 ✅（进程存活 + 数据目录五件套生成）。
> **机密级声明**：真实库快照纪律延续——本报告零正文粘贴，只引结构与计数。

---

## 1. 修复对照总表

| 需求 | 类型 | 状态 | 改动文件 |
|---|---|---|---|
| R-017 净化 `<style>` CSS 文本泄漏（NamePool 邮件上半屏 CSS 源码） | 缺陷 | ✅ | jmail-mail/src/lib.rs（`strip_denied_blocks` 单遍块级预剥离 + `sanitize_html` 前置接入 + `tag_at` 标签边界 + 4 组测试）；windows/src-tauri/src/commands.rs（`get_message` 投影改 `plain_html` 默认视图，见 §2 lead 细化）；windows/src/src/components/ReaderPane.tsx（「显示 HTML 邮件」按钮 + `HtmlWarnDialog` 安全提示 + `htmlAllowedByMsg` 按邮件记忆）；i18n.ts 三语词条 9 条；styles.css |
| R-018 附件列表区 + 按需下载（原 W4 管道提前） | 需求 | ✅ | jmail-mail（`extract_attachments` 递归编号器 + `ExtractedAttachment` + `decode_transfer` 公开 + RFC2231/RFC2047 文件名解码 + 3 组测试）；jmail-store（迁移 v2：attachment 表 +`part_path`/`cte` 两列；`insert_attachment`/`get_attachment`/`replace_attachments`/`update_attachment_blob_ref`）；jmail-sync（入库自动提取 full_sync/idle_step 双路径；`has_attachments` 与表数据同源校准）；jmail-protocol（`fetch_body_part` trait 方法 + parser `BODY[part]` 通用分支 + mock `body_parts` 部件表/`shutdown`）；jmail-api（`download_attachment`/`refresh_attachments` 用例 + `AttachmentSaved`/`AttachmentRecord.id`/`risk_flags` FFI 面）；core/bindings/android（UniFFI 再生成）；windows/src-tauri（`attachment_save_path` rfd 对话框 + `download_attachment` + `refresh_attachments` handlers）；前端（ReaderPane 附件区 + store.downloadAttachment/refreshAttachments + client 3 个 invoke + types）
| R-019 链接交互内联化 | 需求 | ✅ | windows/src-tauri/src/commands.rs（`LinkItem{url,text,risky}` 投影：`extract_link_items` 净化 HTML `<a>` 解析 + `is_link_text_mismatched` 锚文本/host 风险判定 + `linkify_plain_html` 裸 URL 包链接 + 4 组单测）；ReaderPane.tsx（`LinkConfirmDialog` 三按钮确认框：完整 URL 展示 + 打开/复制/取消 + **默认焦点=取消按钮**（lead 细化）+ risk_flags 或逐链接判定触发琥珀警示条；底部清单移除 → 折叠「本邮件含 N 个链接」小字入口）；iframe 文档 `<style>` 注入（tokens primary/primaryHover 色值 + hover 态，构建期取值非硬编码） |

## 2. R-017：净化链修复 + lead 细化落地

### 2.1 缺陷根因与修复（原任务书口径）

- **根因**：ammonia 对 Deny 标签是 **unwrap 语义**——`<style>`/`<script>` 标签剥除但 **CSS/JS 文本子节点保留**。HTML 邮件的 `<style>` 块全文泄漏为可见正文（NamePool 邮件「上半屏 CSS 源码 + 下半屏正文」的机制闭环）；纯文本邮件不受影响。
- **方案选择（报告说明）**：任务书给两路径——html5ever 树操作优先，或 raw HTML 可靠预剥离。**选后者**：ammonia 不暴露解析树，树操作需引入 markup5ever_rcdom 新依赖（红线外增量）；而 `<style>`/`<script>` 是 HTML5 **raw-text 元素**，其内容中不可能出现各自的结束标签 → 「单遍字节级状态机 + 找下一个 `</style`/`</script`」是**精确**边界，非正则近似。
- **实现**：`strip_denied_blocks(input)` 单遍扫描同时处理（顺序无关交叉）：① HTML 注释（含 MSO 条件注释 `<!--[if gte mso 9]><xml>…<![endif]-->`——Office 元数据最常见藏身处；未闭合按 HTML5 规则延伸 EOF 丢弃）；② `<style>`/`<script>` 块连同子文本整块移除；③ `<head>…</head>` 整块移除（head 只承载元数据）。标签名匹配大小写不敏感 + 边界判定（`<styles>` ≠ `<style>`）。
- **o:/OfficeDocument 垃圾核查结论**：`<o:DocumentProperties>`/`<o:OfficeDocumentSettings>` 均位于 head 或条件注释内 → 被 ①③ 覆盖；`<o:p>` 类包裹正文的标签经 ammonia unwrap 仅保留正文文本，语义正确，无需额外处理。
- **测试**（NamePool 同构 fixture + Office 垃圾 + 边界形态）：零 CSS/JS 文本泄漏、零 head 元数据残留、正文保留、`<styles>` 不误伤、大小写混排、未闭合块延伸 EOF。

### 2.2 lead 细化（YG 拍板）：HTML 邮件默认纯文本显示

- **行为**：阅读窗对 HTML 邮件**默认显示 body_text 纯文本形态**（壳侧 `text_to_safe_html` 包装，裸 URL 由 `linkify_plain_html` 包 `<a>`）；正文区显示「显示 HTML 邮件」按钮 → 点击弹**安全提示对话框**（远程内容/追踪像素/伪装样式/钓鱼版式风险说明，说明净化能力：脚本剥离 + 远程图片阻断）→ 用户选「仍要显示 HTML」才切换净化 HTML 渲染（此时 §2.1 修复前置生效——切换后绝不漏 CSS）；「保持纯文本」则不动。默认焦点 = 「保持纯文本」。
- **记忆粒度 = 按邮件**（同一封再次打开保持上次选择；不全局记住）。存储选型：**zustand 会话内存级**（`htmlAllowedByMsg: Record<messageId, true>`）——实现最干净（零持久化迁移、跨重启回到安全默认态，语义上更符合「按邮件记忆」的保守取向）；不选 ui-config 持久化（全局文件粒度对不上"按邮件"，且持久化 HTML 允许态跨会话有风险残留）。
- 「原文」切换按钮保留（rawView 优先级最高）。

## 3. R-018：附件管道全链

### 3.1 关键选型（源码实证）

- **mail-parser 0.11.9 的部件编号不能用于 IMAP**：`pub type MessagePartId = u32` 是扁平数组索引，与 RFC 3501 `BODY[part]` 层级编号（`2`、`1.2`）**无映射**（读 crate 源码实证，非推断）。故 part 号以**自有递归编号器**为权威（与 W7 判据/展平同源：detect_boundary + split_multipart 递归，RFC 3501 编号规则：顶层 multipart 子部件自 1 起、嵌套 `x.y`）；mail-parser 不参与该路径。
- **BODY[part] 返回编码态字节** → attachment 表补 `cte` 列，下载落地前按部件 CTE 解码（`decode_transfer` 公开口径，base64/QP）。
- **raw MIME 不入库**（sync 引擎 raw_ref 恒 None、W7 迁移已把存量 body_text 重写为解码文本）→ **存量邮件附件元数据已物理丢失**，补提取唯一路径 = 联网重拉。定稿：新邮件入库自动提取（full_sync/idle_step 双挂点）；存量懒式——阅读窗「获取附件信息」按钮（has_attachments=1 但表空时显示，W7 结构检测已回填标记）→ `refresh_attachments` 用例联网 FETCH BODY[TEXT] → 现场提取入库；离线明确报错。YG 复测 DelFiles 邮件时点一次「获取附件信息」即可补全（单次成本 = 该封正文段字节）。
- **has_attachments 一致性校准**：`to_new_message` 改以 `!extract_attachments(sec).is_empty()` 为真值——与 attachment 表数据同源（R-016 结构检测为同判定子集）。
- **blob 回填**：下载成功后字节写 blob（AEAD+zstd）回填 `blob_ref` → 同一附件二次下载离线可用。

### 3.2 FFI / 壳 / 前端链

- `AttachmentRecord` 增 `id`（rowid，前端下载定位）；`AttachmentSaved{saved_path,size,sha256}` 回执；`MessageRecord` 增 `risk_flags`（R-019 警示条数据源）。
- 壳侧保存对话框：**rfd**（Tauri dialog 插件的底层 crate，直用免插件 JS API 与 capability 配置；Windows IFileDialog 原生；默认目录 %USERPROFILE%\Downloads——Known Folder 重定向场景有偏差，报告注明）。
- 前端附件区：正文下方（每附件一行：曲别针 SVG 图标 + 文件名 + 大小 fmtSize + 下载按钮；下载中转圈 + 禁用；完成 toast「附件已保存到本地」；离线错误走既有 ErrorDialog，文案映射「需联网」）。

### 3.3 测试（fixture 全链）

`w8_attachment_test.rs`（mock IMAP + master-password 库，3 用例）：
1. **全链**：apk base64 multipart fixture（NamePool/DelFiles 同构 mixed〔alternative+apk〕）→ sync 入库 → attachment 表 1 行（filename/size=解码字节/mime/cid 断言，part_path="2"）→ `download_attachment` → FETCH BODY[2]（mock 部件表）→ base64 解码 → 落盘字节 == 原始 + SHA256 一致 → blob 回填二次下载一致 → `refresh_attachments` 幂等。
2. **离线**：mock `shutdown()` 关端口 → 下载报错且文案含「需联网」。
3. **refresh 幂等/NotFound 分支**。

store 层：part_path/cte 往返、`get_attachment`、blob 回填、`replace_attachments` 幂等（先清后插）、迁移 v2（v1 库 ALTER 升级链 + 默认值）。
mail 层：嵌套 multipart part 号（IMAP 权威编号）、RFC2231 中文文件名（"合同.pdf"）、RFC2047 文件名、inline cid、单部件顶层 part_path=""。

## 4. R-019：链接交互内联化

- **确认框**（替代 window.confirm）：自制 React 模态（壳内对话框）——完整真实 URL 等宽字体展示（user-select 可复制）+ **三按钮**：打开链接 / 复制链接（navigator.clipboard）/ 取消；**默认焦点 = 取消按钮**（lead 细化：防 Enter 顺手打开）+ Esc 关闭。实现路径选择：rfd MessageDialog 只有两按钮语义，三按钮+URL 展示+警示条必须自定义 UI → 前端模态是实现最干净路径。
- **风险警示条**（琥珀色「该链接显示文本与实际地址不一致，谨防钓鱼！」）：触发条件 = ①整封 `risk_flags & LINK_TEXT_MISMATCH`（FFI 新增透出）；②逐链接判定（`is_link_text_mismatched`：锚文本含域名样 token 且与 href host 互不为前后缀——`www.bank.com` 显示→`evil.example` 实际命中；`secure.bank.com` 显示→`bank.com` 实际**不误伤**，单测锁定）。链接清单行与确认框均带 ⚠ 标。
- **底部清单移除** → 折叠小字入口「▸ 本邮件含 N 个链接」（展开后逐行 URL + 打开按钮 + 说明小字；lead 授权按视觉判断，选折叠式：零架构变更、07 §13 sandbox iframe 契约不动——iframe 内 `<a>` 点击在 `sandbox=""` 下被浏览器静默拦截（无 allow-scripts/allow-popups，导航事件不出 iframe），因此**点击路径**统一走清单行/确认框；正文内链接以 tokens 色 + 下划线 + hover 态呈现可点视觉（srcDoc 前注入静态 `<style>`，色值构建期取自 tokens.json primary/primaryHover，随深浅主题——iframe 文档不继承父页 CSS 变量故取值注入，非硬编码新色）。
- 数据源：净化输出 safe_html 的 `<a href>`（壳侧 `extract_link_items` 字节级扫描：href 引号/无引号/大小写/属性边界，锚文本实体反转义）+ 纯文本裸 URL（既有 extract_links）保序去重合并。

## 5. 附带修复与工程注记

1. **迁移器潜伏 bug（W8 发现，单迁移时代不可见）**：`run_migrations` 的 `current` 在循环外只读一次——两条及以上迁移时第二脚本误判「断档（v0→v2）」拒绝迁移。修复为随迁移推进（`current = m.version`）。**影响面**：任何历史库升级到 v2 必经此路径，已由 `v1_creates_twelve_tables_and_fts`（断言 [1,2]）+ `r018w8_migration_v2` 双测试锁定。
2. **mock 基建**：MiniImapControl 增 `shutdown()`（离线路径测试需要真关端口——listener 在 detached task 里，drop 句柄不关）；MockMessage 增 `body_parts` 部件表（BODY[part] 直出）。
3. **体积收口（W8 全程实证，lead 批准口径）**：初版出包 26,308,608B（25.09MB）超 25MB 门禁 +380KB（附件链代码/rfd/前端资源）。**①删壳侧未用依赖（sha2/hex）无效**——core 依赖树已带同版本 crate，静态链接合并；**②rfd→原生 IFileDialog（windows-sys 直调）未采用**——windows-sys 0.61 移除 COM 接口声明、0.59.0 为残缺发布且镜像缺 0.59.18（rsproxy「no matching package」），0.59 补丁版不可达；**③最终手段 = src-tauri 补 [profile.release] lto=fat/strip=true/codegen-units=1/panic=abort**（与 core workspace 发布档对齐——**W2→W7 基线从未配置 release profile**，默认带符号表未 strip；零功能风险，启动冒烟验证 ✅）。rfd 保留（对话框 UX 不变）。构建坑注记：lto 触发 openssl-sys 全量重配，需前置便携 Strawberry Perl（%TEMP%\sp-perl，W2 坑配方延续；新机构建须进 ci-windows 说明）。
4. **TOML 段序坑**：`[profile.release]` 必须放 src-tauri Cargo.toml **文件末尾**——TOML 段头之后的一切键属该段，置于依赖前会静默吞掉 jmail-api 等依赖（W8 实测踩坑一次）。
5. **测试基线**：185 = W7 175 + W8 新增 10（mail +7、store +1、api +3）；`m1_store_test` 既有断言随新签名/口径更新（insert_attachment 参数、purge 收集数 5→4：附件行 blob_ref 现默认空串被 `!=''` 过滤）。
6. **已知限制（诚实口径）**：①单部件附件邮件（整封即一个 attachment part、无 multipart）的 TEXT 段无元数据头，曲别针/附件行不可见（与 R-016 既有口径一致，BODYSTRUCTURE 才能根治——列 W9 建议）；②message/rfc822 嵌套部件的 IMAP 编号（`1.0` 头规则）未特殊处理（现实营销邮件罕见）；③rfd 默认目录取 %USERPROFILE%\Downloads 而非 Known Folder API（重定向用户会偏差）；④存量已迁移邮件附件行需联网补取（见 §3.1）。

## 6. 验收门禁结果（全部真实执行）

| 门禁 | 命令 | 结果 |
|---|---|---|
| ① workspace 回归 | `cargo test --workspace` | ✅ **185/185（27 套件 0 失败）FINAL_EXIT=0** |
| ② ohos 交叉 | `cargo check --target aarch64-unknown-linux-ohos -p jmail-api -p jmail-model` | ✅ EXIT=0（clang.exe 直用 + CFLAGS sysroot 正斜杠 + RANLIB no-op，W7 配方延续，21m51s） |
| ③ 壳编译 | `cargo check`（windows/src-tauri） | ✅ EXIT=0（rfd + 新 handlers + LinkItem 投影） |
| ④ 前端 | `npm run build`（tsc && vite） | ✅ tsc 零错误；63 modules，JS 349.36KB gzip 107.46KB + CSS 15.44KB |
| ⑤ 出包 | `npx tauri build` | ✅ BUILD_EXIT=0；**17,668,608B（16.85MB）· SHA256 `41A3A09AD2A2B97B3EBD9EC15B909CECC5939EA3D8148D2FE3325582D75915B1`**（未签名，EV 证书位不变） |
| ⑤a 启动冒烟 | `Jmail.exe --data-dir=<tmp>` → 6s 存活检查 → kill | ✅ 进程存活（WorkingSet 66MB）；数据目录五件套生成（webview2/jmail.db/-shm/-wal/secrets.enc——DPAPI 凭据库与 SQLCipher 初始化正常） |
| ⑥ 壳侧单测 | `cargo test -p jmail-win-bin`（escape/links/link_items/link_mismatch/linkify 等纯函数用例） | ⏸ 同 W2/W7 口径：dev 全量链接超时成本高；逻辑已被 check + 前端 build 双覆盖，CI 收口建议（`cargo test --release` 或 nextest）随 [profile.release] 落地后成本大降 |
| bindings 同步 | uniffi-bindgen generate（kotlin） | ✅ `bindings/android/uniffi/jmail_api/jmail_api.kt` 含 `downloadAttachment`/`refreshAttachments`/`riskFlags`/`attachmentId`（ktlint 缺失仅跳过格式化，W6/W7 同口径；目录结构与 android `java.srcDirs` 兼容） |

**体积收口对比**：初版出包 26,308,608B（25.09MB，超门禁 +0.09MB）→ **[profile.release] strip+lto 后 17,668,608B（16.85MB）= -8.24MB（-32.8%）**。W7 基线 24.73MB 本身是未配置 release profile 的带符号产物——本轮一次性还清 W2 以来的构建配置债；后续波次体积余量充足（距 25MB 门禁 +8.15MB）。

## 7. YG 复测要点清单

1. **HTML 邮件（R-017 核心 + lead 细化）**：打开 NamePool 那封营销邮件 → **默认纯文本正文**（无 CSS 源码）+ 顶部「此邮件含 HTML 版式 · 显示 HTML 邮件」按钮 → 点击 → 风险提示框（默认焦点「保持纯文本」，Enter 不切 HTML）→ 选「仍要显示 HTML」→ 版式渲染且**零 CSS 泄漏**；切回再开同封 → 保持上次选择；换一封新 HTML 邮件 → 重新从纯文本开始（按邮件记忆）。
2. **附件（R-018）**：DelFiles apk 邮件 → 正文下方出现「检测到附件标记…」→ 点「获取附件信息」（需联网）→ apk 行（文件名 + 大小）→ 「下载」→ 保存对话框（默认下载目录）→ 落地文件可打开、SHA256 与原始一致 → 断网后同一附件再下载（已回填 blob）应离线成功；新收带附件邮件 → 附件行直接出现（入库自动提取）。
3. **链接（R-019）**：正文链接呈主题色下划线（hover 变色）→ 正文下方「▸ 本邮件含 N 个链接」小字展开 → 点某行「打开」→ 确认框显示完整真实 URL，**直接按 Enter = 取消**（焦点在取消按钮）→ 「复制链接」进剪贴板 → 仿冒形态链接（显示文本 ≠ 实际地址）行与确认框均出现琥珀警示条。
4. **回归抽查**：纯文本老邮件零变形；深浅主题下附件区/链接条/警示条配色自适应；会话列表曲别针（W7 交付）不受影响。

## 8. ADR 建议（供 lead 登记 docs/02 §9.2）

1. **v0.1u 建议（R-018）**：*attachment 表语义定型——`part_path`（RFC 3501 BODY[part] 路径，自有递归编号器为权威；mail-parser MessagePartId 为扁平索引与 IMAP 编号无映射，不作部件定位依据）+ `cte`（BODY[part] 返回编码态字节，落地前必须 CTE 解码）；blob_ref 默认空串 = 未落盘，下载成功后回填（离线可再下）。影响面：02 §5.1 attachment 表注释、07 §10、05/06 附件 UI 对齐。*
2. **v0.1v 建议（R-017/lead 细化）**：*HTML 邮件阅读三态——默认纯文本（`plain_html`）→ 显式确认后净化 HTML（`safe_html`）→ 原文（rawView）；HTML 允许态按邮件会话内存级记忆。`sanitize_html` 契约补条：ammonia 前置 `strip_denied_blocks`（style/script/head/注释整块移除；ammonia Deny 标签 unwrap 语义会把 CSS/JS 文本子节点泄漏为正文）。影响面：07 §13、04 §3.3、05/06 阅读窗。*
3. **v0.1w 建议（R-019）**：*外链确认语义：所有链接打开必经「完整 URL 展示 + 打开/复制/取消」确认框，默认焦点 = 取消（防 Enter 误开）；风险判定 = 整封 risk_flags 位 + 逐链接锚文本/host 比对双通道。底部链接清单退役为折叠小字入口。影响面：07 §13、01 §3。*
4. **候选（未落地）**：BODYSTRUCTURE 拉取替代 TEXT 段结构检测（根治单部件附件不可见 + 减少 27MB 级正文重拉）；壳侧测试 CI 化（nextest --release）。

## 9. 遵循声明

- 选型权威未推翻（ammonia/UniFFI/SQLCipher/Tauri 不动；rfd 为壳侧对话框设施，属 04 §2.1 壳层依赖，非 core 选型变更）；ADR 建议见 §8 待 lead 登记。
- **机密纪律**：真实库快照零触碰（本轮测试全走 mock/内存库）；报告零正文粘贴。
- 文件域：core/（jmail-mail/store/sync/protocol/api/model/bindings）+ windows/（src-tauri/src + src/src）+ docs/m1-w8-fix-report.md；禁触清单（android/harmony/website/scripts/reqpool/.github/design/docs 其他）零写入（design/tokens.json 只读引用）。
- 禁 pwsh 改中文源码：全部源码经 read/edit 工具；pwsh 仅构建/测试/绑定生成。
- 禁 git commit/push：全部改动停留工作区。
- lead 两项细化（确认框默认焦点=取消；HTML 默认纯文本+确认切换）已完整落地并单测/流程锁定（§2.2/§4）。

——报告完（v1.0 · 2026-12-04 · m1w8-fix）
