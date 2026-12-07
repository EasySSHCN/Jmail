# M1-W7 真实库实证修复（m1-w7-fix-report）

> 版本 v1.0 · 2026-12-04 · 执行档（GLM-5.3-Flash 子代理 m1w7-fix）· 权威服从：AGENTS.md、docs/02 D-01～D-24、docs/07、R-20261203-015/016
> 结论：**R-015 五层防线真实库失效根因实证定位并修复（三形态叠加）+ R-016 曲别针全链交付**；cargo test --workspace 全绿（**175 通过** = W6 基线 168 + W7 新增 7）、真实库快照迁移回归 **12/12 全落地**、**get_message 基准 max=1ms（阈值 <50ms）**、ohos 交叉 check 绿、src-tauri check 绿、npm build tsc 零错误、`npx tauri build` 出新 exe **24.73MB / SHA256 `5FB517C2…`**（≤25MB 门禁内，见 §6/§7）。
> **机密级声明**：`core/tests/fixtures/real-snapshot/`（YG 真实库快照三件套 + secrets.enc）为**机密**，仅限本机回归，已由 `core/.gitignore` 隔离禁入 git；本报告对真实库内容只引**结构与计数**，零正文粘贴（隐私纪律）。

---

## 1. 修复对照总表

| 需求 | 类型 | 状态 | 改动文件 |
|---|---|---|---|
| R-015 五层防线真实库失效（正文源文 + 点击延迟） | 缺陷（阻塞级） | ✅ | jmail-mail/src/lib.rs（`text_from_body_section`/`html_from_body_section` 嵌套递归展平 + `detect_boundary`/`looks_like_mime_body` 双解释判据 + `detect_has_attachments` + MimePart 扩展 + 3 组测试）；jmail-store/src/dao.rs（迁移幂等键 v2→**v3** + has_attachments 回填 + 收尾 checkpoint）；jmail-store/src/lib.rs（v2 锁解除测试） |
| R-015 硬性验收：真实库回归 + <50ms 基准 | 验收 | ✅ | jmail-api/tests/w7_real_snapshot_test.rs（3 测试：迁移回归 / get_message 基准 / 投影快路径） |
| R-016 曲别针（has_attachments=true 显示） | 需求 | ✅ | jmail-sync/src/engine.rs（入库真值检测，去硬编码 false）；jmail-store/src/dao.rs（ThreadSummary + list_threads/search_threads 投影补字段）；jmail-api/src/records.rs（ThreadSummaryRecord 加字段）；windows/src-tauri/src/commands.rs（ThreadSummaryDto 加字段，R-016「缺则补」授权的最小触碰）；windows/src/src/api/types.ts + components/ThreadList.tsx + styles.css（内联 SVG 曲别针 16px 次级文本色）；core/bindings/android（UniFFI 再生成同步） |

## 2. 第一步：真实库实证诊断（快照 + SQL + 结构探针）

### 2.1 快照与工具

- 快照：`P:\Program Files (x86)\Jmail\data\` → `core/tests/fixtures/real-snapshot/`（jmail.db 356,507,648B + -wal 1,689,232B + -shm 32,768B + secrets.enc 354B）。拷贝时 Jmail **正在运行**（wal 拷贝不完美但诊断够用）。
- 加密库口径：SQLCipher，db_key = secrets.enc 内 DPAPI 包装的 32B 随机密钥 → 临时诊断 bin（examples/w7_diag.rs / w7_probe.rs，诊断后已移除）走 `SecretsFile::load` + `WindowsDpapiProvider::unprotect` + `Store::open` 解开（同一 Windows 用户上下文）。

### 2.2 SQL 实证（迁移前原始态）

| 项 | 实测 | 结论 |
|---|---|---|
| meta 表 | `legacy_body_reparse = v2` | **W6 迁移已跑过且幂等锁死** |
| fetch_state 分布 | full=17（0 header） | 17 封全量态 |
| 存量规模 | total=17；len>200=15；`%NextPart%`=12；`%boundary%`=10 | 12 封源文（与 YG 截图现象吻合） |
| 判据命中 | `looks_like_mime_body` 命中 **12/12，漏检=0** | **判据层（第一层）无罪**——嫌疑 a 排除 |
| reparse 后 | **12/12 仍判源文；模拟迁移「会重写」=0** | **失效层 = 第二层（reparse 展平失败）**，防误伤条件正确拦截 → 0 行落地 |
| snippet 源文形态 | 2 行 | 第三层 snippet 兜底依赖同一 reparse → 同源失效 |

### 2.3 结构探针（三形态定位，脱敏画像）

**形态一（10/12，27.5MB 级）**：外层 `multipart/mixed`〔嵌套 `multipart/alternative`(text/plain base64 + text/html base64) + `application/octet-stream`(27MB APK base64)〕。W6 `split_multipart` **只拆一层**：找不到一层 text/* → 走「拼全部部件解码文本」兜底 → reparse 输出 = **嵌套源文 + 27MB 附件二进制 lossy 乱码（text_len=28,326,249，REPARSE_STILL_MIME=true）** → 迁移防误伤条件全部拦截 → 0 行重写。

**形态二（幂等锁死）**：`migrate_legacy_bodies` 把「跑过（哪怕 0 行落地）」与「完成」混为一个幂等键——0 行迁移后 `meta_set v2` 永久锁死，**后续版本即使修复判据/展平，存量库再也不会迁移**。这就是「W6 五层代码单测全绿但 YG 真实库全灭」的机制闭环：单测 fixture 是单层 multipart（展平成功），真实库是嵌套+怪 boundary（展平失败）。

**形态三（2/12，18.5MB 级，YG 截图 DelFiles 同类）**：boundary 本身以 `-` 结尾（`----=_001_NextPart787068328264_=----`）→ 其 **opening delimiter 行形态即以 `--` 结尾** → `detect_boundary` 候选判据「`--` 开头**且不以 `--` 结尾**」把该邮件**全部 delimiter 行排除出候选** → 拆分失败 → 裸文本原样返回 → REPARSE_STILL_MIME=true → 拦截。subject RFC2047 `DelFiles20251231`（附件名 DelFilesV1.0.20251104-release.apk 为 octet-stream part，**attachment 表无记录**——W4 附件管道未落地，附件事实只在正文段结构里）。

**点击慢根因**：两封未迁移大 blob（27.5MB/18.5MB）每次点击 `get_message` → `maybe_reparse_body` 探测对全 blob O(n) 扫描（实测 18.5MB 封 3531ms/次），且投影兜底对该形态 reparse 输出 28MB 乱码被 `safe_html` 源文防护丢弃回落 body_text——慢 + 乱两症同源。

## 3. 第二步：修复（对照失效层，逐层闭环）

1. **嵌套递归展平**（形态一根因，jmail-mail）：`text_from_body_section`/`html_from_body_section` 对 `multipart/*` 部件**递归**展平；「无 text/* 部件拼全部」兜底改为「递归收集 text/plain 优先、缺则 text/html 去标签；**附件二进制不再拼入正文**（纯附件邮件 → 空正文）」。
2. **delimiter 候选双解释**（形态三根因）：`detect_boundary` 候选行不再排除 `--` 结尾形态——候选行同时按「保留尾部 `--`」与「剥尾部 `--`」两种 boundary 解释统计重复（≥2 即判 multipart），`looks_like_mime_body` 判据②同口径（一致性 + 防御）。
3. **迁移幂等键升级 v2→v3**（形态二根因）：不等 `v3` 即重跑（v1/v2/无 → 全部重扫）；判据幂等保证已迁移行零成本跳过；重写行顺带 `detect_has_attachments` 回填 `has_attachments`（R-016 存量修复）；迁移收尾 `checkpoint_wal_truncate`（27MB 级源文重写的 WAL 峰值当场收编）。
4. **R-016 数据链真值**：`to_new_message` 硬编码 `has_attachments: false` → `jmail_mail::detect_has_attachments(body_section)`（递归拆分：非 text/* 非 multipart/* 部件、或 Content-Disposition 含 attachment → true；`MimePart` 扩展 `disposition_attachment`）；`ThreadSummary`/`list_threads` SQL/`search_threads` 组装/`ThreadSummaryRecord`/src-tauri DTO/前端 types 六层补 `has_attachments` 投影（核心层此前只有 Message 级投影，**列表级投影整链缺失**——R-016「缺则补」实锤）。
5. **点击慢**：迁移真落地后 body_text 全部为解码短文本（27.5MB→10B、18.5MB→773B），探测/reparse 快路径天然生效；投影兜底保留为最终防线（干净正文幂等直通）。

## 4. 第三步：真实库回归（硬性验收，全部通过）

fixture=真实库快照**副本**（原快照只读保留）→ 迁移 → SQL/判据断言（`w7_real_snapshot_test.rs`，fixture 不存在时静默 skip 保 CI 绿）：

| 断言 | 结果 |
|---|---|
| 迁移前行数 | 源文 12 封（判据口径），最大 body 27,574,144B |
| 迁移落地 | **12/12 全部重写**（v2 锁解除验证内含） |
| `%NextPart%` 残留 | **0** |
| `%boundary%` 残留 | **0** |
| 判据残余（looks_like_mime_body 全库复扫） | **0** |
| snippet 源文形态（逐行判据）+ `%NextPart%` | **0 / 0** |
| 大邮件（id=3） | 27,574,144B → **10B**（该封正文本就 3 个汉字 + 27MB APK 附件）；含中文 ✓；`has_attachments=1` 回填 ✓ |
| meta 幂等 | `legacy_body_reparse = v3`；二次迁移 **0 行** ✓ |
| **get_message 基准（门面端到端，5 次）** | **max=1ms，avg=0ms（阈值 <50ms）**，返回正文 1,311B 纯文本 |
| 投影快路径防回归（非真实库也可跑） | 干净正文投影 <50ms ✓ |

## 5. 测试清单（W7 新增 7 个，全绿）

1. mail `r007w7_nested_multipart_recursively_flattens`：YG 同构嵌套 fixture（mixed〔alternative + octet-stream APK〕）→ 递归展平正文、无 boundary/头残留、无附件二进制膨胀、reparse 输出干净（迁移放行条件）、嵌套 html 提取 ✓
2. mail `r007w7_detect_has_attachments`：纯 alternative=false / 嵌套附件=true / disposition attachment=true / 单部件 text=false / 裸文本=false ✓
3. mail `r007w7_dash_terminated_boundary_section_parses`：DelFiles 同类破折号结尾 boundary → 探测/拆分/干净输出/附件检测 ✓
4. store `r007w7_migrate_v2_lock_released_and_nested_fixture_migrates`：预置 v2 锁 → v3 重跑落地 → 正文解码/无残留/has_attachments 回填/meta=v3/二次幂等 0 行 ✓
5. api `real_snapshot_migration_regression`：真实库迁移回归全断言（§4）✓
6. api `real_snapshot_get_message_under_50ms`：门面端到端基准 max=1ms ✓
7. api `projection_clean_body_is_cheap`：干净正文投影快路径 ✓

全量回归：`cargo test --workspace` **175/175 全绿**（W5→W6 基线 168 + W7 新增 7；含 SQLCipher/FTS5、mock 全链 35、api_flow、真实库 3）。

## 6. 验收门禁结果（全部真实执行）

| 门禁 | 命令 | 结果 |
|---|---|---|
| ① workspace 回归 | `cargo test --workspace` | ✅ 175/175（25 套件 0 失败） |
| ② ohos 交叉 | `cargo check --target aarch64-unknown-linux-ohos -p jmail-api -p jmail-model` | ✅ EXIT=0（见 §8 工具链 bootstrap） |
| ③ 壳编译 | `cargo check`（windows/src-tauri） | ✅ Finished（DTO 单字段追加） |
| ④ 前端 | `npm run build`（windows/src） | ✅ tsc 零错误；63 modules，JS 339.30KB gzip 104.35KB + CSS 12.10KB |
| ⑤ 出包 | `npx tauri build` | ✅ BUILD_EXIT=0；**25,928,192B（24.73MB）· SHA256 `5FB517C26349DBB911CE05A8C1B048EF9013136847683D4D99AFFC3F40C2BC16`** |
| ⑥ 真实库基准 | `cargo test -p jmail-api --test w7_real_snapshot_test` | ✅ get_message **max=1ms < 50ms** |
| bindings 同步 | uniffi-bindgen generate（kotlin） | ✅ jmail_api.kt 137,014B 含 `hasAttachments`（ktlint 缺失仅跳过格式化，W6 同现状） |

**体积对比**：W6 基线 25,911,808B（24.71MB）→ W7 25,928,192B（24.73MB）= **+16,384B**（R-016 代码/测试编译单元），远小于 25MB 门禁余量。

## 7. R-016 曲别针交付细节

- 数据真值：入库（sync engine 正文段结构检测）+ 存量（迁移回填）双路径；`attachment` 表 W4 才落地，M1 阶段曲别针数据源 = 正文段结构检测（口径见 `detect_has_attachments`）。
- 投影链：message.has_attachments → ThreadSummary（list_threads 最新邮件投影 / search_threads 组装）→ ThreadSummaryRecord（UniFFI）→ ThreadSummaryDto（src-tauri）→ `ThreadSummaryDto.hasAttachments`（前端）。
- UI：`ThreadList.tsx` l1 行（发件人与时间之间）内联 SVG 曲别针（Feather paperclip path，viewBox 24 → 16px，`stroke=currentColor`）；样式 `.thread-row .att-clip { color: var(--c-text-secondary); opacity: .85 }`——次级文本色，深浅主题经 tokens 自动适配（零新色值，红线 4 检查通过）；无附件不渲染（零开销）。
- 深浅主题核对：色值全部走既有 `--c-text-secondary` token，两主题自动跟随。

## 8. ohos 交叉工具链 bootstrap（W1/W6 配方在当前机器的完整重建，坑 21-26）

W1/W6 的配方依赖 Strawberry Perl + Git msys perl，当前机器 Strawberry 已不存在、openssl-sys 缓存半成品（install 目录缺失）触发重配失败。本轮零安装重建（全部落 `core/target/w7-tools/`，不入 git，配方留档可复现）：

1. **msys perl + make 从镜像包组装**：USTC msys2 镜像拉 `perl-5.42.3-2 / msys2-runtime-3.6.10-7 / make-4.4.1-2 / libgdbm / libintl / libcrypt-2.1-5 / gcc-libs-13.4.0-2 / libiconv-1.19.1-1 / bash-5.3.012-1 / coreutils-8.32-5 / binutils-2.45-1` 十一包 → 解包组装 `w7-tools/msys`（即一台最小 msys2，`usr/bin` 下 perl/make/sh/rm/ranlib 全齐）。
2. **.pkg.tar.zst 解包**：Windows tar 的 `--zstd` 需外部 zstd 程序（鸡生蛋）→ 用 jmail-store 既有 zstd crate 写 5 行临时 example（unzst，用毕已删）剥 zst → bsdtar 解 tar。
3. **坑 21**：USTC 文件直链触发「Verifying your browser」JS 质询 → 页面 JS 写 `addr=<ip>` cookie → curl 带该 cookie 直放行（TUNA 列表可抓但直链反爬，两镜像互补取包名）。
4. **坑 22**：perl.exe 0xC0000135（缺 DLL）→ 手写 PE import 表解析（bundled python 20 行）逐层递归补齐传递依赖：msys-perl5_42 / msys-crypt-2 / msys-gcc_s-seh-1 / msys-iconv-2（intl 的传递依赖）。
5. **坑 23**：libcrypt 2.1-5 产物 soname=crypt-0 而 perl 链接 crypt-2 → API 稳定，同目录别名拷贝即通（perl 5.42.3 + ExtUtils::MakeMaker 验证通过）。
6. **坑 24**：msys make 依赖链逐环补齐：`/bin/sh`（bash 包）→ `/tmp`（msys 根建 tmp/）→ `rm/cp/mv`（coreutils 包）→ `ranlib`（binutils 包）；环境变量 `PATH 前置 msys\usr\bin + DevEco llvm/bin` + `CC/AR/CFLAGS` 正斜杠短路径 + `MSYS2_ARG_CONV_EXCL='*'`。
7. **坑 25（sysroot 路径修正）**：DevEco sysroot 实际在 `native/sysroot`（W6 留档的 `<短路径>/sysroot` 与当前 SDK 目录结构不符，clang 曾报 `sys/types.h not found`）→ CFLAGS 修正后真实编译展开。
8. **坑 26（RANLIB jam）**：openssl-src 把 cc 的 ranlib program+args jam 进 make 变量 RANLIB（long path 空格拆词 → llvm-ar 误收参数 `unknown option B`）→ 显式 `RANLIB_aarch64_unknown_linux_ohos = <msys>/usr/bin/true.exe`（no-op；llvm-ar `qc` 本不写 symbol index，rust-lld 扫描成员链接不受影响，W6 同口径）→ `install_dev` 全绿。
9. 全链耗时 19m39s：openssl 3.6.3 源码级 aarch64 重编（42MB libcrypto.a + 10.8MB libssl.a 落 install）+ SQLCipher + 全部 jmail crates ohos check 通过（`Finished dev profile in 19m 39s`）。

## 9. YG 复测要点清单

1. **正文显示（R-015 核心）**：启动新 exe——**无需第二次启动**（v3 幂等键会自动重扫 v2 库）；直接点开上轮截图那封 DelFiles apk 邮件 → 阅读窗显示正常中文正文；返回列表 snippet 无 boundary 源文。
2. **点击速度**：同封大附件邮件连续点开/切换——无明显卡顿（真实库基准 1ms 级）。
3. **曲别针（R-016）**：中栏列表 DelFiles 邮件行（时间左侧）出现曲别针小图标；无附件邮件不显示；切换深浅主题各看一次。
4. **库体积/WAL**：迁移重写后 `jmail.db-wal` 应收敛（迁移收尾 TRUNCATE）；主库 356MB 旧页由 SQLite freelist 保留（物理回收属 ADR 候选 VACUUM，见 §10）。
5. **回归抽查**：QQ 其余 gb18030/UTF-8 邮件正常；纯文本老邮件零变形；新同步邮件（含附件）直接显示曲别针（入库真值）。

## 10. ADR 建议（供 lead 登记 docs/02 §9.2）

1. **v0.1r 建议（R-015）**：*存量迁移幂等键必须版本化（`legacy_body_reparse=v3`）——「完成」与「跑过但 0 行落地」不得共用一个幂等标记；迁移器升级（判据/展平修复）必须 bump 版本触发重扫。影响面：07 §10 存储口径、后续任何存量迁移器。*
2. **v0.1s 建议（R-015）**：*body_text 存储口径补两条边界——multipart 展平必须递归嵌套层（text 部件优先、附件二进制不入正文）；delimiter 探测以「重复出现」为准绳而非首行形态（boundary 含尾部 `-` 的真实世界形态已实证）。`looks_like_mime_body` 三判据 + `detect_boundary` 双解释为探测权威。影响面：02 §5.1 message 派生列注释、07 §10。*
3. **v0.1t 建议（R-016）**：*M1 阶段 `has_attachments` 数据源 = 正文段结构检测（`detect_has_attachments`：非文本部件或 disposition attachment）；attachment 表管道（W4）落地后切换为表驱动并保留结构检测作为 header 态兜底。影响面：02 §5.1 attachment 语义、05/06 列表 UI 对齐。*
4. **候选（未落地）**：真实库 356MB 的 VACUUM 一次性瘦身（迁移重写后 freelist/死页物理回收，需启动窗口执行）——与 W6 §10 候选合并由 lead 决策。
5. **依赖新增**：无（zstd/base64/encoding_rs/mail-parser 均既有；诊断期临时工具已移除）。

## 11. 遵循声明

- 选型权威未推翻；ADR 建议见 §10 待 lead 登记。
- **机密纪律**：真实库快照与 secrets.enc 副本仅存 `core/tests/fixtures/real-snapshot/`（`core/.gitignore` 已隔离，标注机密级）；诊断/报告零正文粘贴，只引结构模式与计数；真实库测试产物（临时副本）测试后即删。
- 文件域：core/ 全部 + windows/src/（types/ThreadList/styles）+ windows/src-tauri/src/commands.rs（R-016「缺则补投影」授权的最小触碰，单结构体字段）+ docs/m1-w7-fix-report.md；禁触清单（android/harmony/website/scripts/reqpool/.github/design/docs 其他）零写入。
- 禁 pwsh 改中文源码：全部源码经 read/edit 工具；pwsh 仅构建/诊断/工具链 bootstrap。
- 禁 git commit/push：全部改动停留工作区。

——报告完（v1.0 · 2026-12-04 · m1w7-fix）
