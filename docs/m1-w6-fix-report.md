# M1-W6 缺陷修复（m1-w6-fix-report）

> 版本 v1.0 · 2026-12-04 · 执行档（GLM-5.3-Flash 子代理 m1w6-fix）· 权威服从：AGENTS.md（v0.6）、docs/02 D-01～D-24、docs/07、AGENTS.md 红线
> 结论：**三缺陷返工/修复全部落地（R-006 返工 / R-014 / R-013 两项）+ LOGO F 形态四处生效**；cargo test --workspace 全绿（W5 基线 151 + W6 新增 17 = **168 通过**）、ohos 交叉 check 绿、src-tauri check 绿、`npx tauri build` 出新 exe **24.71MB / SHA256 A86E6503…**（≤25MB 门禁内，见 §7/§8）。

---

## 1. 修复对照总表

| 需求 | 类型 | 状态 | 改动文件 |
|---|---|---|---|
| R-006 返工（正文 MIME 二次解析真落地） | 缺陷返工 | ✅ | core/crates/jmail-mail/src/lib.rs（looks_like_mime_body 增强 + strip_outer_mime_headers + reparse_legacy_body + 4 组测试）；jmail-api/src/records.rs（message_record_from 投影兜底 body_text/snippet）；jmail-api/src/lib.rs（首启存量迁移接入 + get_message safe_html 源文防护 + sync 后 checkpoint）；jmail-store/src/dao.rs（migrate_legacy_bodies 首启一次性迁移 + repair_legacy_snippets）；jmail-store/src/lib.rs（2 测试）；jmail-sync/src/lib.rs（端到端入库测试）；jmail-model/src/lib.rs（Message derive Default） |
| R-014 modified UTF-7 文件夹名解码 | 缺陷 | ✅ | core/crates/jmail-mail/src/lib.rs（decode/encode_modified_utf7 + looks_like_modified_utf7 + 往返测试）；jmail-sync/src/engine.rs（full_sync display_name 解码入库）；jmail-api/src/records.rs（maybe_decode_folder_display 存量兜底）；jmail-sync/src/lib.rs（测试） |
| R-013 ① blobs 双层路径修正 | 缺陷 | ✅ | core/crates/jmail-store/src/lib.rs（blob_rel_path 去 `blobs/` 前缀 + WAL_CHECKPOINT_THRESHOLD 常量）；src/blobstore.rs（resolve_new/resolve_legacy 双路径 + read 惰性迁移 + write 旧路径搬移去重 + remove 双路径清理 + 3 测试） |
| R-013 ② db 体积诊断与修复 | 缺陷 | ✅ | core/crates/jmail-store/src/dao.rs（Store::open 32MB 阈值 checkpoint + checkpoint_wal_truncate + table_row_counts/fts_inflation_ratio/db_page_stats 诊断三件套）；tests/diag_fixture_test.rs（一次性诊断 fixture，数据见 §5）；jmail-api/src/lib.rs（sync_account 收尾主动 checkpoint） |
| LOGO F 形态应用（lead 追加，YG 定稿） | 需求 | ✅ | design/logo/preview/logo-f-1024.png（重渲染）；windows/src-tauri/icons/ 全套（tauri icon 重生成，icon.ico 11,572B）；windows/src-tauri/tauri.conf.json（bundle.icon 五件套）；windows/src/src/components/TopBar.tsx（LogoMark 换 F 内联 SVG）；website/favicon.png + favicon-light.png + 七页 head link + 七页品牌区 16px 内联 J |

## 2. R-006 返工：正文 MIME 二次解析真落地

**YG 实测回归根因（三点叠加）**：
1. **探测窗口过窄**：W5 的 `looks_like_mime_body` 只看前 3 行 delimiter 重复 + 段首 `Content-Type:`/`MIME-Version:` 开头——preamble 前导文本形态（boundary 行在第 4 行后）与「完整 RFC822 头误存」形态（`Received:` 开头）全部漏检 → get_message 兜底静默失效，阅读窗仍显示源文。
2. **snippet 零兜底**：W4 存量行的 snippet_text 是「derive_snippet(MIME 源文)」（boundary 源文空白折叠截取），W5 投影层只解码 subject/from_text，snippet 原样透传 → 列表摘要显示 boundary 源文（YG 截图现象②）。
3. **投影路径缺口**：W5 兜底只挂在 get_message 单点，list_messages / list_thread_messages 走 `message_record_from` 直透 body_text——前端任一非 get_message 路径显示正文即源文。

**修复（五层防线）**：
1. **探测增强**（jmail-mail::looks_like_mime_body）：① 头特征扩到前 20 行——Content-Type 含 `boundary=` 参数（multipart 权威特征）、或 Content-Type + Content-Transfer-Encoding 头并存（裸 base64/QP 段；CTE 字样单独出现不误判）；② delimiter 重复候选窗口 3→8 行（兼容 preamble）；③ 折叠单行形态判据——MIME 头字样与 closing delimiter（`--token--`，token 无空白）共存即判源文（覆盖 W4 存量 snippet「空白折叠挤成一行」形态，普通正文不误伤）。
2. **完整二次解析**（jmail-mail::reparse_legacy_body）：① `strip_outer_mime_headers`——仅当首行是头形态（`Name:`）而非 delimiter 且头块含 MIME 头时剥掉外层头块（W4 误存整封 RFC822 场景；`--boundary` 开头的 TEXT 段源文不剥，防吃掉 opening delimiter 破坏 multipart 结构——返工实测踩过并已防死）；② 复用 W5 multipart 展平（delimiter 状态机）→ text/plain 与 text/html 双提取；③ base64/QP 传输解码 + charset（gb18030 等）转 UTF-8；④ 纯文本恒等（幂等，零变形）。
3. **投影统一兜底**（jmail-api::records）：`message_record_from` 单点挂 `maybe_reparse_body`（body_text）+ `maybe_repair_snippet`（snippet 命中源文 → 从已解析正文重派生）——get_message / list_messages / list_thread_messages 三条投影路径全覆盖。
4. **存量迁移（首启一次性）**（jmail-store::migrate_legacy_bodies + JmailCore::new 接入）：全库扫描 `fetch_state='full'` 且 body_text≥64B 的行，命中探测 → reparse → `update_message_body` 重写正文并重算 snippet/fts_tokens（FTS UPDATE 触发器自动重索引）；meta 键 `legacy_body_reparse=v2` 幂等；只在解析结果确除源文特征时才重写（防误伤）；失败不阻塞启动（投影兜底仍覆盖）。snippet 重算同轮完成。
5. **列表 snippet DAO 层修复**（jmail-store::repair_legacy_snippets）：list_threads / search_threads 投影收尾逐条检查——snippet 命中源文 → 回 `last_message` 原文 body_text 二次解析后重派生（折叠单行 snippet 自身无法解析，必须回原文恢复；未跑迁移的场景由此兜住）。
6. **入库路径复核 + 端到端锁定**：引擎 to_new_message/update_message_body 已走 text_from_body_section（W5 既有，本轮复核确认无回退路径）——新增 mock 全链端到端测试：真实 base64 multipart EML（YG 同构 boundary + gb18030 base64 + 多段 encoded-word subject/from）→ full_sync → 断言库内 body_text 无 boundary/CTE 且正文可读、snippet 无 boundary（防回归真锁）。

**测试（新增 8 个，全绿）**：① YG 截图同构 fixture（base64 utf-8 multipart/alternative、boundary 含下划线数字，含完整 RFC822 剥头形态）存量二次解析 ✅；② gb18030 QP 变体 ✅；③ 纯文本/分段正文/引用 CTE 字样/已解析正文四场景不误伤 ✅；④ snippet 无 boundary 断言（折叠源文探测 + 从解析正文重截取）✅；⑤ records 投影兜底（body/snippet 双修复 + 干净数据幂等）✅；⑥ DAO 首启迁移（迁移行数/幂等/干净邮件零变形）✅；⑦ DAO list_threads 存量源文 snippet 修复 ✅；⑧ sync 端到端入库无 MIME 源文 ✅。

## 3. R-014：modified UTF-7 文件夹名解码

1. **编解码实现**（jmail-mail，RFC 3501 §5.1.3）：`decode_modified_utf7`（`&`-`-` 转义字面 &、`&<modified base64>-` 段解码；modified base64 = UTF-16BE 变体 `,` 代 `/` 无 padding；代理对重组；非法段长度 %4==1 / 非字母数字 / 孤立 & 全部原样保留不炸）；`encode_modified_utf7`（解码往返用；INBOX 永不编码）；`looks_like_modified_utf7`（存量 display_name 兜底判据，宽松无害——解码幂等）。
2. **存储策略**：remote_name 保留服务器原编码（LIST 原样入库，SELECT/EXAMINE/UID FETCH 协议操作全部继续用 remote_name，零影响）；display_name 入库时解码（engine full_sync：special_use 有值 → 权威中文映射收件箱/已发送/…不变；无值 → decode_modified_utf7）。
3. **存量兜底**：api list_folders 投影 display_name 命中编码形态 → 读取时解码（remote_name 永不改动）。
4. **测试**：YG 截图同款 `&UXZO1mWHTvZZOQ-` → 「其他文件夹」✅；`&-` 转义 → & ✅；非法段原样 ✅；纯 ASCII / INBOX 不变 ✅；解码-重编码往返一致（含 `[Gmail]/所有邮件`、emoji 代理对、中文）✅；remote_name 保留原编码 + display_name 解码落库（store 直驱断言）✅；mock 全链回归 ✅。

## 4. R-013 ①：blobs 双层路径修正

**根因**：`blob_rel_path` 产 `blobs/<acc>/<aa>/<bb>/<sha>.zst`（带 `blobs/` 前缀），BlobStore 根已是 `data\blobs` 又 join 前缀 → 落盘 `data\blobs\blobs\1\…` 双层（02 §2.4 目录规范 violation；功能自洽但 D-23 备份打包结构不符）。

1. **规范路径**：`blob_rel_path` 改产 `<acc>/<aa>/<bb>/<sha>.zst`（相对 BlobStore 根，无前缀）→ 新写入单层 `data\blobs\<acc>\<aa>\<bb>\<sha>.zst`。
2. **读兼容 + 惰性迁移**：`read` 新路径（存量 ref 自动剥 `blobs/` 前缀）优先；miss 且带前缀 → 回退旧双层路径 `data\blobs\blobs\…`，读到即 `migrate_legacy_to_new`（rename 搬新路径，旧文件消失）——随读随迁，零一次性迁移成本。`exists` 双路径探测；`remove` 双路径清理（purge 级联不残留）。
3. **写入去重**：`write` 新路径 miss 且旧双层存在 → 直接搬移（本次写入即完成迁移 + 内容寻址去重语义不变）。
4. **测试**：写入落盘无双层 ✅；旧双层文件读兼容 + 迁移后旧文件消失 + 再读走新路径 ✅；无前缀 ref 直读 + remove 双路径清理 ✅；篡改认证/去重/zstd/明文回退存量测试回归 ✅。

## 5. R-013 ②：db 体积诊断与修复

**一次性诊断**（`cargo test -p jmail-store --test diag_fixture_test -- --nocapture`，真实库不可在测试环境打开 → 同构 fixture 库模拟真实同步写模式「INSERT 头部态 + 正文补抓 UPDATE 重索引」）：

| 指标 | fixture 实测 | 结论 |
|---|---|---|
| 各表行数（17 封 × INSERT+UPDATE） | message/thread 各 17、folder 1、meta 2、其余 0 | 行数口径正常 |
| **fts_tokens 膨胀比** | **30222B / 8556B = 3.53x**（jieba 词 + bigram 双路索引） | CJK 正文 token 串 ≈3.5 倍正文——340MB 库的主要放大器之一（02 §5.1 预决策已知取舍） |
| 主库页占用 | 70 页 × 4096 = 280KB；freelist_count 3 | 重索引死页少量（可 VACUUM 回收，见建议） |
| **WAL 演化** | 17 封×2 写后 1.9MB → +60 封批量后 **4.2MB 无收敛** | 默认 wal_autocheckpoint=1000 页（4MB）在持续写会话下被动 checkpoint 反复失败/推迟——**YG 实测 WAL 131MB 积压与之同源**（长会话多文件夹全量同步 + 无主动收编） |

**修复项**：
1. **打开时阈值 checkpoint**（Store::open）：`<db>-wal` > 32MB（`WAL_CHECKPOINT_THRESHOLD`）→ `PRAGMA wal_checkpoint(TRUNCATE)`——上次会话退出未合并的 WAL 立即收编。
2. **同步收尾主动 checkpoint**（api::sync_account）：同步是写密集段，`full_sync` 完成后主动 TRUNCATE——本轮 WAL 当场归零（诊断测试断言 WAL 回 0 通过）。
3. **同步窗口复核说明**：full_sync 对**每个文件夹**独立拉最近 N=500 封窗口（02 §5.2 口径）——QQ 类账户几十个文件夹 × 500 = 万级邮件入库是「体积与 INBOX pull=17 封不成比例」的另一主因（INBOX 只是其中一个文件夹）；行为符合设计（02 §5.2），不属缺陷，报告留档。若需收口（如只同步 special-use + 用户订阅文件夹）属产品决策，留 ADR 候选。
4. **诊断三件套入库可复用**：`table_row_counts`（sqlite_master 全业务表行数）/ `fts_inflation_ratio`（fts_tokens 总字节 ÷ body_text 总字节）/ `db_page_stats`（page_count × page_size，pragma_page_size 表值列 TEXT 怪癖已 CAST）——后续体积问题直接开库取数。

## 6. LOGO F 形态应用（lead 追加 · YG 定稿「透明底红渐变 J 单体」）

1. **渲染**：design/logo/.tools + @resvg/resvg-js → logo-f.svg 渲染 `preview/logo-f-1024.png`（1024×1024）+ `logo-f-32.png` / `logo-f-32-light.png`（白底衬垫备选）。
2. **exe/任务栏/窗口图标**：`npx tauri icon logo-f-1024.png` → windows/src-tauri/icons/ 全套重生成（ico/icns/各尺寸 png/Android+iOS mipmap）；tauri.conf.json `bundle.icon` 从空 `[]` 补齐五件套（32x32/128x128/128x128@2x/icon.png/icon.ico）——tauri-build 将 icon.ico 嵌入 exe 资源，任务栏/窗口标题随资源生效（Tauri2 默认链路，无需显式 set_icon）。
3. **前端顶栏品牌区**：TopBar.tsx LogoMark 占位方块（渐变圆角底+白 J）→ logo-f 等比内联 SVG（viewBox 512 → 20px，红渐变 #EF5350→#C62828 stroke 56 圆头 J 单体；透明底深浅主题通用）；`npm run build` tsc 零错误。
4. **官网**：favicon.png（透明 32px）+ favicon-light.png（白底衬垫，浅色页面备选）落 website/；七页（index/download/docs/feedback/pro/privacy/404）head 统一 `<link rel="icon" type="image/png" href="favicon.png">`；七页品牌区 `<a class="brand">` 前插 16px 内联红 J（vertical-align 对齐）。
5. 后续换 h/i/f1… 任一形态：重跑渲染 + tauri icon + TopBar/brand 三处替换即换（流程完全可逆）。

## 7. 验收门禁结果（全部真实执行）

| 门禁 | 命令 | 结果 |
|---|---|---|
| ① workspace 回归 | `cargo test --workspace`（core） | ✅ **168/168 全绿 EXIT=0**（25 套件；W5 基线 151 + W6 新增 17：mail 6〔r006w6×4 + r014×2〕+ api 3 + store lib 5〔迁移/列表修复/诊断三件套/blobstore 双路径×2〕+ sync 2〔端到端入库 + 文件夹 display〕+ diag_fixture 1；含 SQLCipher/FTS5、mock 全链 35、api_flow 全链） |
| ② ohos 交叉 | `cargo check --target aarch64-unknown-linux-ohos -p jmail-api -p jmail-model` | ✅ EXIT=0（31m00s 全量交叉编译：openssl/sqlite 源码级经 DevEco NDK llvm → 全部 jmail crates ohos check 通过；W1 配方复现 + 坑 17 再现并复解，见下） |
| ③ 壳编译 | `cargo check`（windows/src-tauri） | ✅ CHECK_EXIT=0（壳侧仅 tauri.conf bundle.icon + 前端 TopBar 变更，Rust 零改动） |
| ④ 出包 | `npx tauri build`（windows/ 起跑） | ✅ 见 §8（BUILD_EXIT=0；体积/SHA256） |
| 前端 | `npm run build`（windows/src） | ✅ BUILD_EXIT=0（tsc 零错误；63 modules，JS 338.94KB gzip 104.17KB + CSS 12.02KB） |

**环境坑实录（本轮新增）**：
- Rust 2021 edition 无 let-chains（`&& let` 语法）——blobstore/dao/mail 三处改为嵌套 if。
- `OsString + &str` 无 Add 实现 → `to_os_string()` + `push()` 拼 `-wal` 后缀。
- zstd `encode_all(b"old", 3)` 数组引用未实现 Read → `&b"old"[..]`。
- SQLCipher 构建无 `pragma_wal_checkpoint` 表值函数（裸 PRAGMA 可用）；`pragma_page_size()` 表值列是 TEXT（`InvalidColumnType`）→ 诊断 SQL 显式 CAST。
- `Message` 结构补 Default derive（records 测试构造用；NewMessage 既有 Default 口径一致）。
- ohos 交叉环境三轮定位：① 首跑 `cc not found`（无 CC 环境变量）→ W1 配方重建；② `make not found` → Strawberry gmake 桥拷 make.exe（c\bin DLL 在 PATH）；③ `make Error 127`（W1 坑 17 同源：CC 反斜杠被 sh 吃）→ **CC/AR/CFLAGS/PATH 全改正斜杠短路径**后全绿。8.3 短路径生成：`cmd /c for %I in (…) do @echo %~sI`（DEVECO~1/OPENHA~1）；`<path>-wal` 后缀不能 with_extension（会替换 .db）。

## 8. 产物

| 产物 | 路径 | 规格 |
|---|---|---|
| Jmail.exe（M1-W6） | `windows/src-tauri/target/release/Jmail.exe` | **25,911,808 B（24.71MB，≤25MB 门禁内）· SHA256 `A86E65037E49B310A0342D3E2118D57C2C4677B732CBF5C1C3E89AB1781C85FE` · 未签名（EV 证书位不变）· 构建用时 7m50s** |
| 图标资源 | windows/src-tauri/icons/ | tauri icon 全套（icon.ico 11,572B F 形态）+ tauri.conf bundle.icon 五件套；**exe 嵌入图标已验证**（ExtractAssociatedIcon 抽出 32×32 红渐变 J，`design/logo/preview/logo-f-exe-verify.png`） |
| 官网 favicon | website/favicon.png（透明 32px）/ favicon-light.png（白底衬垫） | 七页 head + 品牌区已挂 |
| 前端 dist | windows/src/dist/ | JS 338.94KB + CSS 12.02KB |
| 本报告 | docs/m1-w6-fix-report.md | v1.0 |

**体积对比**：W5 基线 24.65MB（25,844,736B）→ W6 24.71MB（25,911,808B）= **+67,072B（+0.06MB）**：tauri icon 真图标资源（icon.ico 0.7KB 占位 → 11.6KB 全套 + ico 内多尺寸位图）+ W6 core 代码/测试编译单元，远小于 25MB 门禁余量。

## 9. YG 复测要点清单

1. **正文显示（R-006 返工核心）**：QQ 收件箱**直接点开 YG 上轮截图那封乱码邮件**——阅读窗显示正常中文正文（非 multipart boundary + base64 裸块）；返回列表——snippet 显示正文摘要（非 boundary 源文片段）；**重启 Jmail 再看**（首启存量迁移在第二次打开完成迁移，读取兜底双保险）。
2. **gb18030 兼容**：QQ 邮箱其余 gb18030/UTF-8 邮件正文无乱码；纯文本老邮件不受影响（不误伤）。
3. **文件夹树（R-014）**：左栏 `&UXZO1mWHTvZZOQ-` 类乱码 → 显示「其他文件夹」等中文；INBOX/Sent Messages 等不变；**点进中文文件夹邮件列表正常**（SELECT 走原编码，协议层零变化）。
4. **blobs 目录（R-013①）**：exe 旁 `data\blobs\` 下**不应再有 blobs\ 一层**（新写入单层 `blobs\<账户>\xx\xx\<sha>.zst`）；旧双层文件随读取自动搬移（发送过带 HTML 邮件或重同步后旧层逐步清空；不读不搬不影响功能）。
5. **db/WAL 体积（R-013②）**：同步完成后看 `data\jmail.db-wal` 体积——单轮同步后应收敛到 0 附近（TRUNCATE checkpoint）；下次启动时超 32MB 的存量 WAL 会被立即收编。340MB 存量库如需进一步瘦身，见 §10 ADR 建议（VACUUM 一次性回收，属可选操作）。
6. **图标四处**：任务栏/exe 文件图标显示红渐变 J；窗口标题栏图标同；应用内顶栏左侧 20px 红 J；浏览器打开 jmail.cn 标签页 favicon 红 J + 品牌区小 J。
7. **回归抽查**：SMTP 发送（QQ LOGIN）/工具栏/设置页返回/便携目录迁移（W5 各项）不受影响；搜索（FTS）对迁移后正文可搜（迁移重算 fts_tokens）。

## 10. ADR 建议（供 lead 登记 docs/02 §9.2，若有）

1. **v0.1p 建议（R-013②）**：*D-07/D-23 补充——WAL 生命周期策略：打开时 >32MB TRUNCATE + 每轮同步收尾 TRUNCATE（`jmail-store::WAL_CHECKPOINT_THRESHOLD`）；理由：被动 autocheckpoint 在长写会话下反复推迟，实测 WAL 无上界积压（131MB）。影响面：07 §10.2 打开序列补一行；三端共享 core 无平台差异。*
2. **v0.1q 建议（R-006 返工）**：*body_text/snippet 存储口径定格——入库必为「解析后 UTF-8 纯文本 + 纯正文摘要」，MIME 源文形态以 `looks_like_mime_body` 三判据为探测权威（头特征 / delimiter 重复 / 折叠单行），存量迁移 meta 键 `legacy_body_reparse=v2` 幂等；读取投影层保留兜底为最终防线。影响面：02 §5.1 message 表派生列语义注释、07 §10 存储口径。*
3. **候选（未落地，需产品决策）**：同步范围按文件夹收口（只拉 special-use + 订阅文件夹 vs 现行全文件夹 N=500）——340MB 库的多文件夹放大主因，属产品行为变更非缺陷修复；SQLCipher 库 VACUUM 一次性瘦身（340MB 存量回收 freelist/死页，需启动窗口执行、耗时与库大小线性）。
4. **依赖新增**：无新依赖（encoding_rs/base64/zstd/mail-parser 均为既有）。

## 11. 遵循声明

- 选型权威未推翻；ADR 建议见 §10（待 lead 登记）；`blob_rel_path` 路径语义变更属 R-013 修复口径（02 §2.4 目录规范回归），旧 ref 读兼容不破坏存量。
- 占位符纪律保持（fixture 全部 *.test/*.local 假域）；禁 git commit/push（全部改动停留工作区）。
- 文件域：core/ 全部 + docs/m1-w6-fix-report.md + lead 追加授权的 windows/src（TopBar.tsx）、windows/src-tauri/tauri.conf.json + icons/、website/favicon + 七页 head/brand、design/logo/preview 渲染产物——均为 lead 图标任务明确指定路径；禁触清单（android/harmony/scripts/reqpool/.github/design 其他）零写入。
- 禁 pwsh 改中文源码（坑 9）：全部源码经 read/edit 工具修改；pwsh 仅用于构建/诊断/图标资源生成与 website HTML 的 ASCII 模式注入（brand-mark SVG 无中文）。
- 测试计数口径：`cargo test --workspace` 全套件通过数合计 **168**（W5 基线 151 + W6 新增 17，明细见门禁①；25 套件 0 失败 EXIT=0）。

——报告完（v1.0 · 2026-12-04 · m1w6-fix）
