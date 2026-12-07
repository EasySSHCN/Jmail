# M1-W20 专项报告：官网大图重制（修复版实例 + 虚构数据直灌 + 比例对齐截图）

> 执行：m1w20-screenshot（GLM-5.3-Flash）· 2026-12-05 · 状态：**已部署上线 + 双态线上验证通过**
> 任务来源：R-20261204-055（S3，YG 复测三合一：暗色正文空白 / 边缘未填满 / 裁切错位）
> 服务器：198.2.231.95 · 资产与 HTML 均已覆盖上线，本报告为全流程交付记录。
> **v1.1 补记（同日复测返工 + 动图升级）**：见 §9——窗口按钮组缺失返工（v194）与 Animated WebP 真录屏动图（v195）。

## 1. 交付总览

| # | 任务链步骤 | 交付 | 状态 |
|---|---|---|---|
| 1 | demo 环境重建 | `C:\jmail-demo\`（AEFFBE71…481D7E 修复版 exe，18,357,248B）+ `--data-dir=C:\jmail-demo\data` 首启生成 jmail.db/secrets.enc/webview2 | ✅ |
| 2 | 数据直灌 bin | `core/crates/jmail-api/bin/diag_seed.rs`（新）+ Cargo.toml `[[bin]]` 段；DPAPI 解 key → Store::open → INSERT | ✅ |
| 3 | 种子数据 | account 1 / identity 1 / folder 5 / thread 6 / message 6 / unread 2，最新邮件在顶 | ✅ |
| 4 | 双态截图 | PrintWindow(PW_RENDERFULLCONTENT) 2113×1416（比例=容器 1161:778），亮/暗各一张 | ✅ |
| 5 | 资产处理 | 1161×778 Lanczos 缩放；webp 29,956B/29,472B（q82，≤200KB）+ png fallback 150,800B/166,536B | ✅ |
| 6 | 暗色可读验证 | 源图目检 + 上线资产 2× 放大裁片目检，正文白字清晰锐利（R-054 修复实证） | ✅ |
| 7 | 部署 | 四资产 + 7 页 HTML（v192→v193 ×32 处，残留 0）scp 覆盖 | ✅ |
| 8 | 线上验证 | 四资产 200（字节/hash 与本地一致）；Edge headless 浅/暗实拍均正确 | ✅ |

## 2. 数据种子结构（diag_seed）

- **解 key 路径**（复用 vacuum bin 配方）：`SecretsFile::load(<data>\secrets.enc)` → `WindowsDpapiProvider::unprotect(wrapped_db_key)` → hex → `Store::open(db, key)`。
- **现场探列**：运行时 `PRAGMA table_info` 打印 account(20 列)/identity(8)/folder(13)/thread(11)/message(36)——INSERT 列清单与真实库一致（schema v3：含 folder.parent_id/is_protected、attachment part_path/cte）。
- **数据**（全部虚构，零真实信息）：
  - account：demo@outlook.com / Demo / `imap.example.com:993 tls`（虚构主机）/ cred_ref=`cred:demo-seed`（无对应凭据条目，仅展示用）。
  - folder：INBOX / Drafts / Sent Messages / Deleted Messages / Junk（special_use inbox/drafts/sent/trash/junk，is_protected=1）。
  - message：发件人 team/product/calendar/design/docs/security@**example.com**，收件人 Demo User <demo@outlook.com>；主题即 R-055 任务书六条（欢迎使用 Jmail——快速上手指南 等）；正文均带「（虚构示例，非真实邮件）」标注；received_at 递增（最新 8 分钟前，最旧 5 天前）；首封已读（选中展示），2/3 封未读（列表徽章）；fetch_state='full'、orphaned=0、thread 1:1 关联。
  - FTS：AFTER INSERT 触发器自动同步；fts_tokens 用内置简版分词（ASCII 词 + 中文 bigram），搜索可用性够用（截图不依赖）。
- **执行**：`diag_seed.exe C:\jmail-demo\data`（实例关闭状态）→ JSON 计数回读验证。

## 3. 截图流程（三次迭代的关键结论）

最终配方沉淀于 `core/.tools/m1w20-shot-ratio.ps1`（ASCII+UTF-8 BOM；含中文的 .ps1 必须 BOM，否则 PS 按 ANSI 解析炸语法）：

1. 启动 demo → 15s → `ShowWindow(SW_MAXIMIZE)` 预热（激活 WebView2 渲染 + UIA 树）。
2. `SetWindowPos(HWND_TOPMOST, 10,10, 2113,1416)`——**窗口外框直接做成容器比例**（2113/1416=1.49223 vs 目标 1161/778=1.49229，偏差 <0.01%），PrintWindow 全窗截图天然等于容器比例，**零裁剪、零 object-fit 依赖**。DPI 迭代收敛（量实际→修正 want，1 轮即中）。
3. **防遮挡**：小窗必须 TOPMOST——被其他窗口完全遮挡时 Chromium occlusion 检测会停合成器，PrintWindow 拿到黑帧、UIA 树也拿不到元素（踩坑实证）。结束后恢复 NOTOPMOST。
4. UIA 找首封邮件行（Name 精确/Contains 重试；WebView2 UIA 树懒构建，首次查询仅激活）→ `EnumChildWindows` 找 `Chrome_RenderWidgetHostHWND` → **PostMessage WM_LBUTTONDOWN/UP 后台点击**（零鼠标、零前台、不干扰操作者）打开欢迎邮件。
5. 主题切换走 **UIA InvokePattern**（TopBar 主题按钮 glyph ☾/☀）：setTheme 真实路径；glyph 翻转即状态自证。截图前按当前 glyph 强制归位 light，截 light → Invoke 切 dark（校验 ☀）→ 截 dark → 关进程。
6. **主题持久化机制（重要勘误）**：任务书预设「ui-config.json 预写 theme=dark」**不成立**——主题持久化在 **localStorage `jmail.theme`**（`App.tsx:219` getItem 启动恢复；`store.ts:404` setItem 写入），重启自动恢复上次主题。ui-config.json 实际管布局/工具栏（`readerLayout/readerCollapsed/readerWidth` 等），本专项用它做了两件事：`readerLayout:"bottom"` + `readerHeight:340`（见下）、截图布局确定性。

### 3.1 布局适配踩坑（右布局 → bottom 布局）

- 屏幕物理高 1440（最大化窗 1416）→ 比例约束下窗口宽 ≤2113（1690 逻辑 @125% DPI）。
- 右布局在 1690 逻辑宽时阅读窗被列表 flex 挤出视口（完全不可见）；加宽到 2320×1554 可显示，但底部 138px 超出屏幕——**Chromium 对超出屏幕区域不渲染（黑带）**。
- **解法**：`ui-config.json` 写 `{"readerLayout":"bottom","readerHeight":340,...}`（W11 官方三模式之一）——列表在上、阅读窗横跨底部，窄窗三区全显示，且布局本身是产品能力展示。

### 3.2 其他坑位记录

- `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=…`（CDP 注入路线）会让 demo 实例启动即退（boot-log 无 shell_up 行）——此路不通，UIA 路线替代。
- store.ts 源码 grep 漏了 `.tsx`（App.tsx 的 getItem 在 tsx）导致一度误判「主题不恢复」；前轮遗留的 dark localStorage 使一轮 light 截图实际截到暗色——已用 glyph 判态 + 双向 toggle 修正。

## 4. 资产参数

| 资产 | 尺寸 | 大小 | SHA256 |
|---|---|---|---|
| app-light.webp | 1161×778 | 29,956B（q82） | 8F94EF69DEE2CD575E72A8DD9AA2004784B35837D0CF9E0F880F6FD79D31CE88 |
| app-dark.webp | 1161×778 | 29,472B（q82） | 5C49E92312EB0AF15E013F3796BCF99C73622C2290FEB9305637675B703C7C31 |
| app-light.png | 1161×778 | 150,800B | 7C22D571C7E2E497104D03A18367734C823349BF4C2CD3D72007C9A972B6DA02 |
| app-dark.png | 1161×778 | 166,536B | 2544894C7A9B647170C600C1B71E23E34CF47681EDE3E12D6BD7261B3D2D1AB7 |

- 源图 2113×1416 → Lanczos 缩放 1161×778（比例已一致，纯缩放零裁剪）。
- 容器 `.shot { aspect-ratio: 1161/778 }` 与 `<picture>` 显隐规则（style.css v191 起在位）零改动；`object-fit: cover` 静止态无裁切（源=容器比例），Ken Burns 缩放动画保留（reduced-motion 降级）。
- index.html 大图 `width/height` 属性同步 1296/808 → 1161/778（×2 处）。

## 5. 隐私声明

- YG 真实实例（pid 40564，P:\…）全程零接触；demo 全隔离于 `C:\jmail-demo\`（进程按 PID 精确启停，无 taskkill /IM 误杀面）。
- 数据全部虚构（example.com 发件人 / demo@outlook.com / 虚构 imap.example.com 主机）；状态栏可见路径 `C:\jmail-demo\data` 无用户名。
- 成品截图逐张目检：零真实邮箱 / 零真实主题正文 / 零个人痕迹。

## 6. 部署与线上验证（2026-12-05 实测）

- 四资产 + 7 页 HTML scp 覆盖 `/www/wwwroot/jmail.cn/`；**线上 sha256sum 与本地 4/4 一致**（§4 表）。
- curl：四资产 200（Content-Length 与本地一致）+ `/`、`/download.html` 200。
- 线上 HTML：`v=193` ×9（首页）/ 全站 32 处，`v=192` 残留 0；大图 `app-dark.webp?v=193` 引用 1、`width="1161" height="778"` ×2。
- Edge headless 实拍：`https://jmail.cn/?theme=dark` 与 `https://jmail.cn/` 各一张——浅色=LOGO1 红板+浅 hero+浅色大图；暗色=LOGO2 白板+暗 tokens+暗色大图（阅读窗正文白字可见）。
- **R-054 暗色正文可读实证**：上线 `app-dark.png` 正文区 2× 放大裁片目检——「你好，Demo User！欢迎使用 Jmail。三步上手：…（虚构示例，非真实邮件）」白字清晰锐利；对照旧包暗色正文空白缺陷，修复生效且形象正确。

## 7. 工具沉淀（core/.tools/）

| 文件 | 用途 |
|---|---|
| `diag_seed.rs`（bin） | DPAPI 解 key + 虚构数据直灌（Cargo.toml 已挂 `[[bin]] diag_seed`） |
| `m1w20-shot-ratio.ps1` | 最终截图配方：TOPMOST + 比例窗口 + UIA 后台点击 + UIA 切主题 |
| `m1w20-shots.ps1` / `m1w20-shots-uia.ps1` / `m1w20-shot-open.ps1` | 迭代过程版（CDP 尝试/UIA 基础版/开邮件版），留档 |
| `m1w20-diag-childwin.ps1` / `m1w20-diag-small.ps1` | 子窗口类名枚举 / 窄窗黑帧诊断 |
| `m1w20-process.py` | resize 1161×778 + WebP(q 递降 ≤200KB) + PNG fallback |

## 8. 遗留与建议

1. **diag_seed 账户凭据**：account.cred_ref 指向不存在的凭据条目（展示用）；若未来 demo 实例要点「同步/写信」，需 SecretsFile::put_entry 补真实条目——当前截图场景无影响。
2. **demo 数据目录清理策略**：`C:\jmail-demo\` 保留（含 webview2 profile，主题=dark 遗留 localStorage），下次重制直接复用；如需重置亮色首屏，删 `data\webview2` 即可。
3. **CDP 路线替代研究**（可选）：WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS 崩溃未深究（疑与 Tauri/wry 版本组合）；UIA+PostMessage 已稳定，优先级低。
4. **HTML 版本参数**：下次全站 bump 建议 v194 起（本次 v192→v193）。
5. nginx `listen 443 ssl http2` deprecated 警告仍在（W19 §6.3 遗留，功能正常）——本任务未碰 nginx，与约束一致。

## v1.1 补记（2026-12-05 · 复测返工：窗口按钮组缺失修复 + Animated WebP 真录屏动图）

### a. 窗口按钮组缺失返工（ba15af2c 红框 → v194）

- **现象**：官网大图右上角缺窗口控制三按钮（最小化/最大化/关闭）。
- **根因（实证）**：`.win-controls`（─ □ ✕）是 WebView **内容自绘**（styles.css L67-75，R-20261203-004 无边框窗口），跟随内容视口；而截图脚本「先最大化预热 UIA → 再 SetWindowPos 缩窗」导致 **WebView 渲染 buffer 停留在最大化尺寸（2576 物理），缩窗后未重排**——右侧 ~460px 内容（含按钮组）被窗口物理边界裁掉。与 lead 初判的「超屏裁切」不同（实测屏 2560×1440 / 工作区 2560×1400，2113×1416 窗口并未超屏）——但「窗口尺寸必须保证内容视口完整重排」结论一致。
- **修正配方**（`core/.tools/m1w20-shot-ratio.ps1` v4，沉淀可复用）：
  1. `Screen.PrimaryScreen.WorkingArea` 实测工作区（2560×1400），按 1161:778 取**屏内最大内接** 2065×1384 居中（ratio 1.49205，目标 1.49229，缩放偏差 0.19px 零感知，无需微裁）；
  2. **不做最大化预热**，直接 TOPMOST + SetWindowPos → **宽度抖动**（-3px→回位）强制 WM_SIZE 链重排 → 等 8s；
  3. **UIA 硬校验**：「最小化」「关闭」按钮的 BoundingRectangle 必须落在窗口界内（CONTROLS_IN_BOUNDS OK）才继续截图；
  4. UIA/PostMessage 后台操作与主题切换照旧。
- **验收实证**：亮/暗两版右上角 ─□✕+☰+设置/发件箱裁片目检完整；状态栏路径、三栏+底部阅读窗、6 封列表全收。v194 部署（资产 webp 35,348/35,558B、png 177,954/196,075B），线上 headless 实拍暗色大图按钮组可见。

### b. Animated WebP 真录屏动图（YG 追问 XDownload 式动画 → v195）

- **空闲门控**：GetLastInputInfo 探测 282s（≥120s）开始，录制中每主题段前复探（314s/325s），全程无操作者干扰。
- **配方**（`core/.tools/m1w20-anim.ps1` + `m1w20-anim-build.py`）：demo 实例 2065×1384 居中 TOPMOST → 全程 **UIA/PostMessage 后台操作**（零鼠标零前台）：复位收件箱 → 截 f01 → 点开首封邮件 f02 → 点第三封（会议邀请）f03 → 点第二封（产品周报）f04 → 切草稿箱（空态演示）f05 → 回收件箱 f06 → 重开首封 f07——浅暗各 7 帧（暗色版同序列，主题经 ☾/☀ invoke 归位）。帧 2065×1384 PrintWindow → Lanczos 缩 1161×778。
- **合成**：**Pillow 直接输出 Animated WebP**（save_all duration=900 loop=0 q80 method=6）——零 ffmpeg 依赖（本机无 ffmpeg，免下载）。产出 app-light.webp 114,310B / app-dark.webp 110,786B，均 ≤1.5MB；Pillow 回读确认 7 帧/无限循环。
- **Ken Burns 移除（择优说明）**：动图帧间已是真实 UI 交互动效（邮件切换/文件夹切换/空态），叠加 CSS 缓放会让截图文字持续漂移伤可读性——style.css 删除 `.shot img` kenburns 动画与 keyframes（注释标注 W20 v195），静态语义保留（`prefers-reduced-motion` 规则随之失效删除）。
- **部署 v195**：双动图 + style.css + 7 页 HTML（v194→v195 ×32、残留 0）；线上 4 文件 200（webp 字节一致）；headless 实拍首页动图区正常渲染（f01 帧画面 + 按钮组 + LOGO1）。
- **遗留说明**：动图帧内时间戳为录制时刻相对时间（「59 分钟前」），随演示库时间自然漂移，属虚构数据语义，无隐私面。

### v1.1 坑注记（工程教训）

> **PrintWindow 截图窗口尺寸必须 ≤ 物理屏幕工作区，且 resize 后必须确认 WebView 内容视口已随窗口重排**——自查手段：UIA 查找窗口右上角自绘控件（如 .win-controls 按钮标题「最小化/关闭」）的 BoundingRectangle 是否在窗口界内，越界即 buffer 未重排，需抖动强制 WM_SIZE 后重试。另：含中文 .ps1 必须 UTF-8 BOM；`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` 注 CDP 端口会使 Tauri 应用启动即退（boot-log 无 shell_up）。
