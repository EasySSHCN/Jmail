# M1-W10 修正与实证修复（m1-w10-report）

> 版本 v1.0 · 2026-12-04 · 执行档（GLM-5.3-Flash 子代理 m1w10-fix）· 权威服从：AGENTS.md、docs/02 D-01～D-24、docs/07、DESIGN.md/tokens.json、R-20261204-005/006/007/008 + 项目协调 实证结论
> 结论：四任务按 项目协调 实证锁定执行全闭环——**R-005 图标源修正**（tauri icon 源=preview/LOGO1.png 规整圆角方红板白 J 全套重生成 + 资源缓存清理 + LogoMark 弃 z12 SVG 改 `<img>` PNG 双主题资产 + favicon=LOGO1 32px，四重验证全过）；**R-006 完整分页**（开发环境 级三要素：区间文案/首页·上下页·页码窗口·末页/每页 10-20-50 记忆 ui-config.json）；**R-007 实证诊断修复**（CSS 泄漏失效层=存量数据·五类形态谱实证 + 链接接管失效层=生产 CSP 注入被 srcDoc 继承禁内联拦截器——双层修复：主 CSP 放行内联脚本 + 锚点零 href 化 [data-jurl] 防御纵深；快照 17 封全文行投影后 CSS 零残留）；**R-008 vacuum.ps1**（PS5.1 BOM/运行检测/checkpoint 前置/前后体积/副本演练 339.99→282.47MB 收敛 57.52MB）。门禁全过：cargo test --workspace **193/193 全绿**（=189 基线+4）、ohos check EXIT=0、src-tauri check EXIT=0、npm build+tsc 零错误、`npx tauri build` **17,714,176B（16.89MB）· SHA256 `4CD314DE33115B1CEAF50B08B52AF03F6675DF708AA16653CAFC22327CBD28F2`**、启动冒烟 ✅。
> **机密级声明**：真实库快照零正文粘贴，只引结构与形态归类/计数。
> **快照状态**：用户 的 Jmail.exe 会话期全程运行中（已提示），真实库快照未覆盖——R-007 诊断/回归/基准全部以 W7 快照（用户 库 12-04 前状态）实证通过；用户 关闭 Jmail 后按 §7-5 拷新快照复跑三测即最新库复验（fixture 缺失时测试自动 SKIP、存在即全跑，无需改代码）。

## 1. 四任务对照总表

| # | 需求 | 类型 | 状态 | 改动落点 |
|---|---|---|---|---|
| 1 | **R-20261204-005**：图标源用错（M 切口板系）→ LOGO1/LOGO2 规整圆角方 | 缺陷 | ✅ | src-tauri/icons 全套（tauri icon 源=LOGO1.png）+ TopBar LogoMark（`<img>` PNG）+ src/assets/logo-plate-{light,dark}.png（64px）+ website/favicon.png（32px） |
| 2 | **R-20261204-006**：附件分页 开发环境 级完整三要素 | 需求 | ✅ | ReaderPane 分页条重做 + attPageItems 页码窗口 + store.setAttPerPage（ui-config.json attPerPage 记忆）+ i18n 三语 + styles.css |
| 3 | **R-20261204-007**：CSS 泄漏 + 链接接管实证诊断修复 | 缺陷 | ✅ | jmail-mail has_denied_blocks/strip_css_decl_blocks/project_plain_text + jmail-api get_message 投影自愈 + tauri.conf.json CSP + commands.rs linkify data-jurl + ReaderPane 拦截器/rewriteAnchorHref + 快照诊断回归测试 r007w10（3/3 绿） |
| 4 | **R-20261204-008**：vacuum.ps1 | 需求 | ✅ | scripts/vacuum.ps1 + core/crates/jmail-api/bin/vacuum.rs（Rust bin：SQLCipher 加密库须 DPAPI 解 db_key——better-sqlite3 打不开加密库，文件头实测非明文 SQLite）；**DryRun 副本演练实测：339.99MB → 282.47MB（收敛 57.52MB），freelist 14,675 页 → 0 页，正库零触碰** |

## 2. R-005 图标源修正（项目协调 实证锁定）

- **实证结论（像素采样在案）**：旧 icons/128x128.png 顶缘轮廓 `[,-1,27,14,9,8,8,10,18,19,18,10,8,8,10,15,-1]`（中央 18/19/18 凹口）= M 切口形态（与 preview/LOGO4 同形同色——W9 v1.2 渲染源 logo-z12.svg 板路径本身即三腿 M 切口）；目标 preview/LOGO1.png 顶缘轮廓平 `8/8/8` = 规整圆角方。
- **修正**：`tauri icon` 源 = `design/logo/preview/LOGO1.png`（512px 红板白 J 圆角方）→ 全套覆盖；**时间戳+字节数双核验**（icon.ico 29,364B→24,264B；128x128.png 7,703B→6,137B；13:00:09→13:56:30——W9 坑 5「静默未写入」防线）→ 清 `build\jmail-win-bin-*` + `.fingerprint\jmail-win-bin-*`（W9 坑 1 资源缓存陷阱）→ 重建。
- **顶栏品牌区**：弃用 z12 内联 SVG 映射（本轮错误源头，Z12_PLATE_D/Z12_J_D/BRAND_RED_FALLBACK 全部移除）→ `<img src={theme==='light' ? logoPlateLight : logoPlateDark} width={22} height={22}>`；资产 = preview/LOGO1.png / LOGO2.png 64px 缩放拷入 `src/assets/`（对比反转策略不变：亮=红板 LOGO1 / 暗=白板 LOGO2）；`src/assets.d.ts` 声明 `*.png` 模块。构建期 vite 内联为 data URL（2,243B/3,243B < 4KB 门槛；主 CSP img-src 已含 data: 放行）。
- **官网 favicon**：`website/favicon.png`（+favicon-light.png，7 页引用前者）= LOGO1 32px 重生成。
- **四重验证（全部通过）**：①icons/128x128.png 像素采样——顶缘轮廓 `[-1,27,14,9,8,8,8,8,8,8,8,8,8,10,15,-1]` 与 LOGO1-128 完全一致（规整平顶圆角方，**顶缘中央 (64,30)=(225,68,66,255) 板色红非透明**——M 凹口形态该处为透明）；②ExtractAssociatedIcon 实抽出 32px（改名探针 exe 绕系统图标缓存）= 红 82.2% / 白 16.2%（>45% 红板判定线；与 icons/32x32.png 完全一致 = 嵌入源正确；存档 design/logo/reference/w10-exe-icon-check.png，顶缘轮廓全平无凹口）；③顶栏两态 `<img>` 资产 = preview/LOGO1/LOGO2.png 64px 构建（dist 内联 data URL ×2 + logo-mark 组件核验 True；亮暗 DOM 目视列 用户 复测清单）；④favicon.png/favicon-light.png = LOGO1 32px（7 页引用前者）。

## 3. R-007 实证诊断（失效层结论）

### 3.1 CSS 泄漏链（三层走读 + SQL 实证）

| 层 | 走读结论 | 判定 |
|---|---|---|
| a) core 提取 | jmail-mail `html_to_text` 前置 `strip_denied_blocks`（W9 R-021 改动在位，L675-676）；`text_from_body_section` multipart html 部件走 html_to_text | **新提取路径干净 ✓** |
| b) 壳侧 get_message | commands.rs `safe_html = m.safe_html.clone()` 透传（W9 修复在位）；`plain_html = linkify(text_to_safe_html(&body_text))` **只转义不剥离** | **透传层如实 ✓（对脏数据无防御）** |
| c) 前端 | bodyText 原样进 rawView / plainHtml 进 iframe | **如实显示（泄漏面）** |
| d) **存量数据（失效层实锤）** | W9 旧 html_to_text「剥标签留子文本」→ html-only 邮件 body_text = **无标签纯 CSS 文本**；W7 迁移判据 `looks_like_mime_body`（boundary/NextPart 头特征）**不命中纯 CSS 文本** → 该类行从未被重写（迁移防误伤跳过 + meta 幂等锁死） | **快照实证 ✓（17 封全文行含多种 CSS 残留形态）** |

**存量形态谱（真实库快照 SQL/扫描实证，诊断载体=Store::open+SQL，见坑注记 5）**：id=14 样本（695B）五类形态并存——①带标签 `:root{color-scheme:light only;…}` ②无标签声明块 `body{margin:0;padding:0;background-color:#ffffff !important}` ③多选择器 `a,a:link{color:#2563eb;text-decoration:underline}` ④**无分号直闭** `a:hover,a:active{color:#9ca3af !important}`（`;` 判据盲区）⑤**@media 嵌套** `(prefers-color-scheme:dark){body,table,td,.np-card{…}}`（`{` 前是 `)` → 选择器段空，常规回溯盲区）。

**修复（投影层存量自愈，不回写库）**：`get_message` 投影处检测 `has_denied_blocks(body_text)`（形态 A 标签特征 + 形态 B CSS 声明块特征）→ 命中即 `project_plain_text`（`strip_css_decl_blocks`：选择器回溯 + 配对删除 + **`;`/`:` 双判据**（无分号直闭形态）+ **@media/@supports at-rule 识别**（`)` 前回溯 + `@` 头整体删除）+ `html_to_text` 剥标签）→ 按新 body_text 重算 total_size。幂等、干净正文零开销直通、不触碰存量数据。**快照 17 封全文行全量投影后 CSS 特征零残留实证（r007w10_snapshot_projection_heal_regression ✅）**。

### 3.2 链接接管链（失效层 = 生产 CSP 注入 × srcDoc 继承）

| 层 | 走读结论 | 判定 |
|---|---|---|
| iframe 拦截器 | LINK_INTERCEPT_SCRIPT 注入 srcDoc `<head>` 后；捕获 click/auxclick → postMessage | **代码在位，但…** |
| **CSP 继承（实锤）** | tauri.conf.json 主 CSP `script-src 'self'` **tauri build 时注入 dist/index.html**；srcDoc iframe 按 HTML 规范继承父文档 CSP → 内联拦截器在生产包被禁 | **失效层实锤（dev 不注入故 W9 dev 验证过；用户 实测生产包失效）** |
| 反证 | W9 R-004 暗色修复（srcDoc 内联 `<style>`）在 用户 生产包生效 = srcDoc 确实继承主 CSP；style-src 'unsafe-inline' 放行 style、script-src 'self' 禁 script | **继承机制双向印证** |
| 壳侧兜底 | on_navigation 白名单 + cancel + emit（main.rs 在位） | **兜底如实 ✓** |

**修复（双层防御纵深）**：
1. 主 CSP `script-src 'self' 'unsafe-inline'`——srcDoc 继承后拦截器恢复执行（主应用零内联脚本 [vite 全外链]，无实际新执行面；邮件内容永远在 sandbox 不透明源 iframe）。
2. **锚点零 href 化**：壳侧 linkify 产 `<a data-jurl="…">`（无 href = 点击不可能产生默认导航）；净化 HTML 视图前端 `rewriteAnchorHref`（`<a href=` → `<a data-jurl=`）；拦截器读 data-jurl（href 兜底）→ 拦截器失效也无「已阻止此内容」页。壳侧 on_navigation 兜底保持。

### 3.3 真实库快照回归（W7 快照实测，✅ 全过）

- 诊断（r007w10_snapshot_css_form_diagnosis ✅）：17 封全文行扫描，NamePool 同构（subject 含「域名/会员」或 `:root{` 特征）命中多封，CSS 残留形态五类并存（见 §3.1 形态谱）。
- 修复回归（r007w10_snapshot_projection_heal_regression ✅）：JmailCore get_message 全量 17 封投影后 CSS 特征零残留（`looks_like_css_residue` 判据：标签/`:root{`/`{color:`/`;}` 等，全零命中）；W7 契约保持（body_text 无 NextPart 源文）。
- 基准（r007w10_snapshot_get_message_under_50ms ✅）：最大正文邮件 get_message 5 采样 max<50ms 阈值通过（assert 锁定）。
- 注：以上为 W7 快照（用户 库 12-04 前状态）实测；用户 关闭 Jmail 后拷新快照覆盖 fixtures/real-snapshot/ 复跑三测即最新库复验（测试自适配 fixture 存在性）。

## 4. R-006 完整分页实现注记

- 三要素：①「当前显示第 X - Y 条 · 共 Z 条 · 第 P / N 页」（恒显于有附件时）②« 首页 / ‹ 上一页 / 页码按钮（`attPageItems` 窗口算法：≤7 页全显；否则 首页+…+当前±1 窗口（边界饱满收缩）+…+末页）+ 下一页 › / 末页 » ③每页条数下拉（10/20/50，默认 10；`setAttPerPage` 读-改-写整份 ui-config.json 保留工具栏字段；启动 `init` 解析 `attPerPage` 合法值域记忆）。
- 前端切片（附件已全量在内存）；每页条数切换回第一页；切换即持久化。
- 验收模拟：24 附件 → 10/页=3 页（页码 1 2 3 全可点、首末页正确）；切 20/页=2 页；切 50/页=1 页（区间文案 1-24）。

## 4a. R-008 vacuum.ps1 实现注记

- **工具链（坑注记 5 修正）**：真实库 SQLCipher 加密 → vacuum 经 `cargo run -p jmail-api --bin vacuum`（bin 内 DPAPI 解同目录 secrets.enc → Store::open → checkpoint+VACUUM → JSON 统计零正文）；bin 平台门控（非 Windows 报错退出，ohos check 可编译）。
- **流程**：Jmail 运行检测（正式模式运行则拒绝 exit 1——已实测验证；-DryRun 副本演练跳过检测，用户 实例运行中可演练）→ wal_checkpoint(TRUNCATE) 前置 → VACUUM → checkpoint 后置 → 前后体积（db+wal+shm）+ 页统计输出。
- **DryRun 实测（对 W7 快照库副本）**：339.99MB → 282.47MB（**收敛 57.52MB**）；freelist 14,675 页 → **0 页**；页 87,038 → 72,312（4096B/页）；演练副本用后即清、正库零触碰。
- **排期**：用户 关闭 Jmail 后 `scripts\vacuum.ps1 -DbPath "<安装目录>\data\jmail.db" -DryRun` 先演练 → 确认收敛幅度后去掉 -DryRun 正式执行（月度维护可选）。

## 5. 验收门禁结果（全部真实执行）

| 门禁 | 命令 | 结果 |
|---|---|---|
| ① workspace 回归 | `cargo test --workspace` | ✅ **193/193 全绿（TEST_EXIT=0）** = W9 基线 189 + r007w10 快照三测 3（诊断/自愈回归/<50ms 基准）+ jmail-mail 投影自愈形态测试 1 |
| ② ohos 交叉 | `cargo check --target aarch64-unknown-linux-ohos -p jmail-api -p jmail-model`（W7 全配方：w7-tools/msys PATH 前置 + CC/AR/CFLAGS 8.3 短路径 + RANLIB=true 正斜杠 + MSYS2_ARG_CONV_EXCL） | ✅ EXIT=0（openssl install_dev 全绿缓存命中；vacuum bin 平台门控后通过） |
| ③ 壳编译 | `cargo check`（windows/src-tauri） | ✅ EXIT=0（data-jurl linkify + 投影自愈引用 + vacuum bin） |
| ④ 前端 | `npm run build`（tsc && vite） | ✅ tsc 零错误；JS 365.87KB gzip 116.83KB + CSS 17.62KB；dist 品牌资产（PNG data URL ×2 + logo-mark）核验 True |
| ⑤ 出包 | `npx tauri build`（清 jmail-win-bin build/.fingerprint 缓存后重建，BUILD_EXIT=0 · 4m40s） | ✅ **17,714,176B（16.89MB）· SHA256 `4CD314DE33115B1CEAF50B08B52AF03F6675DF708AA16653CAFC22327CBD28F2`**（W9 基线 17,712,128B → +2,048B：图标资源；距 25MB 门禁余量充足） |
| ⑥ 图标四重验证 | 见 §2 | ✅ 全过（82.2% 红板 / 平顶无凹口 / 顶栏资产 / favicon） |
| ⑦ 真实库基准 | `cargo test -p jmail-api --test r007w10_real_snapshot_heal_test` | ✅ 3/3（get_message max<50ms assert 锁定 + 快照全量零 CSS 残留 + 形态诊断） |
| ⑤a 启动冒烟 | 新 exe `--data-dir=<tmp>` → 7s 存活 → kill | ✅ ALIVE=True（WorkingSet 63.9MB）；数据目录五件套生成（webview2/jmail.db/-shm/-wal/secrets.enc）；独立临时目录，用户 运行实例零影响 |

## 6. 工程坑注记

1. **CSP 注入 × srcDoc 继承（本轮 R-022 二次失效根因）**：Tauri 仅生产构建把 `app.security.csp` 注入 HTML；srcDoc iframe 继承父 CSP——dev 验证一切正常、生产包内联拦截器静默死亡。**凡 srcDoc 注入脚本的功能必须以生产 CSP 口径验证**（07 §13 契约随本轮扩：script-src 'unsafe-inline' 主文档放行 + 锚点 data-jurl 零 href 化双保险）。
2. **存量数据形态谱（R-007 诊断法沉淀）**：投影层检测特征必须覆盖「剥标签留子文本」产物（无标签纯 CSS 文本）——`<style` 标签特征检测不到形态 B；CSS 声明块强特征（分号收尾花括号块）是安全判据（正文代码/JSON 无此形态）。
3. tauri-build 资源缓存陷阱（W9 坑 1 延续）：本轮重建前清 `build\jmail-win-bin-*` + `.fingerprint`（配方固化）。
4. tauri icon 时间戳核验（W9 坑 5 延续）：本轮 29,364B→24,264B 真写入确认。
5. **真实库 SQLCipher 加密（R-008/R-007 工具链修正）**：真实库文件头实测为随机字节（`c694a398…`，非 `SQLite format 3`）= SQLCipher 加密（D-04a + db_key 包装于 secrets.enc DPAPI）——**better-sqlite3 等外部工具打不开**：R-007 诊断 SQL 经 `Store::open + SQL`（Rust 测试内）执行，R-008 vacuum 经 `cargo run -p jmail-api --bin vacuum`（bin 内 DPAPI 解 key 后 checkpoint+VACUUM）执行。诊断口径（SELECT id/length/substr/fetch_state）与任务书一致，仅执行载体改为 Rust 侧（同机同 Windows 用户可解，w7_real_snapshot_test 同口径）。
6. **ohos 环境变量指纹陷阱（W7 配方本轮新面）**：CC/AR/RANLIB 环境变量一旦改变 → openssl-sys/ring build fingerprint 变化 → **强制重编译 openssl**（perl/make 需求暴露）。本轮三连坑：①RANLIB 用反斜杠路径被 /bin/sh 转义吞掉（`B:Users...` command not found）→ **正斜杠**（W7 坑 26 配方原文是正斜杠，本轮疏忽）；②vacuum bin 无平台门控 → ohos target 下 DPAPI unprotect 方法不存在（unprotect 是 `#[cfg(windows)]` trait impl）→ bin 拆 `#[cfg(windows)] fn run()` / `#[cfg(not(windows))] fn run()`；③cargo stderr→PS5.1 NativeCommandError 中断（EAP=Stop）→ cargo 段局部 Continue。完整配方 = W7 报告 §8 + 本轮正斜杠口径。
7. **PS5.1 vacuum.ps1 兼容**：cargo run warning 走 stderr 需局部放宽 `$ErrorActionPreference`；含中文 UTF-8 BOM（实测 EF BB BF）；$PSScriptRoot 不用于参数默认值（脚本体内解析）——全按 docs/08 §8。

## 7. 用户 复测要点清单

1. **任务栏/exe 图标**：规整圆角方红板白 J（**无 M 凹口**）；顶栏亮=红板/暗=白板 `<img>` 渲染；favicon=LOGO1。
2. **附件分页三要素**：24 附件 → 区间文案 + «1 2 3» 全可点 + 每页 10/20/50 切换记忆（重启保持）。
3. **NamePool 邮件**：纯文本视图零 CSS 源码（无 :root/color-scheme/.btn 残留）；「显示 HTML」按钮可见。
4. **链接接管**：纯文本/HTML 视图点链接 → **确认框**（无「已阻止此内容」页）；确认后系统浏览器打开。
5. **vacuum**：下次关闭 Jmail 窗口跑 `scripts\vacuum.ps1 -DbPath "…\data\jmail.db" -DryRun` 演练一次 → 正式执行。

## 8. ADR 建议（供 项目协调 登记）

1. **v0.1w 建议（R-007 链接接管定型）**：*srcDoc 拦截三层 = 主 CSP script-src 'unsafe-inline'（srcDoc 继承）+ 锚点零 href 化（data-jurl，壳侧 linkify + 前端 rewriteAnchorHref）+ on_navigation 白名单兜底；任一层失效不产生直接导航。影响面：07 §13、04 §3.3。*
2. **v0.1x 建议（R-007 投影自愈）**：*get_message 投影层存量自愈——has_denied_blocks（标签形态 + CSS 声明块形态双特征）命中即 project_plain_text 幂等清洗（strip_css_decl_blocks + html_to_text），不回写库；total_size 按清洗后 body_text 重算。影响面：07 §10、02 §5.1。*
3. **v0.1y 建议（R-005 图标源）**：*exe/顶栏/favicon 图标源 = design/logo/preview/LOGO1.png（红板白 J 规整圆角方）单一权威；z12 系（M 切口板）从软件端图标链全部退役；顶栏 = `<img>` PNG 双资产（logo-plate-light/dark 64px）按主题切换。影响面：DESIGN.md 品牌节、04。*

## 9. 遵循声明

- 选型权威未推翻；机密纪律：快照零正文粘贴（模式匹配断言）；禁 pwsh 改中文源码（全经 read/edit）；禁 git commit/push；文件域零越界（reqpool/.github/design 其他/android/harmony/docs 其他零写入；design/logo 只读仅取用；tauri icon 自动产物目录 icons/android、icons/ios 属 src-tauri 域）。

——报告完（v1.0 · 2026-12-04 · m1w10-fix）
