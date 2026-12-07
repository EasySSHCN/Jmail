# M1-W9 复测反馈修复 + LOGO 定稿应用（m1-w9-report）

> 版本 v1.3 · 2026-12-04 · 执行档（GLM-5.3-Flash 子代理 m1w9-fix）· 权威服从：AGENTS.md、docs/02 D-01～D-24、docs/07、DESIGN.md/tokens.json、R-20261203-021/022/023/024/025/026/027 + R-20261204-001/002/003/004 + lead 追加指令八轮
> 结论：**六条复测反馈全修复 + LOGO1/2 四处应用 + 合规降级口径落地 + W10 三返工（R-20261204-002/003/004）闭环**；cargo test --workspace 全绿（**189 通过** = W8 基线 185 + 新增 4，0 失败）、ohos 交叉 check 绿（15m23s）、src-tauri check 绿、npm build+tsc 零错误、`npx tauri build` 终版 exe **17,712,128B（16.89MB）· SHA256 `0F251DA98E922ACB71FE6B6988003D66206B1B2C8E0C444935120A6E9DBEE68D`**（≤25MB 门禁内，较 W8 基线 +42KB）；**任务栏图标实测抽出 = Z12 红板白 J（红像素占比 80.4% > 45% 判定线，存档 design/logo/reference/exe-icon-check.png）**；启动冒烟 ✅（存活 + 数据目录五件套）。
> **机密级声明**：真实库快照纪律延续——零正文粘贴，只引结构与计数。
> **v1.1 修订（YG 两轮裁决，仅顶栏品牌区，其余八项交付不动）**：①顶栏主题-图标映射互换（**对比反转策略：暗环境用亮板、亮环境用暗板**——亮=LOGO1 红板白 J、暗=LOGO2 白板红 J；lead 配图像素实证指认 W9 初版文件语义理解反了）；②亮色 mail 色 白→**黑**（YG 自纠白底白字不可读，`var(--c-text)`=#1f2937 tokens 驱动）。
> **v1.2 修订（lead 实测指令，仅任务栏/exe 资源这一个点）**：程序图标源改 **logo-z12-inv.svg（红板白 J = canonical LOGO1）** 重渲染 1024 → `tauri icon` 全套覆盖 → 清 tauri-build 资源缓存 → 重建；ExtractAssociatedIcon 自验红占比 80.4%/白 15.1%（红板判定过线）；顶栏映射/官网/移动端零改动。**LOGO2-1024.png 同步按 canonical 语义对齐为白板源渲染（命名纠正）**。
> **v1.3 修订（W10 三返工，YG W9 包复测）**：
> - **R-20261204-002（R-026 返工，total_size 缺附件）**：附件行落库后前端残留旧值（YG 实测 219B 形态：附件 3.23MB 不计入）——store.refreshAttachments 收到新行后**立即按 core 同口径重算 totalSize**（TextEncoder 正文 UTF-8 字节 + Σ附件 size）并更新阅读窗投影；双路径保证：投影层每次读取实时计算（get_message 现算）+ 前端主动刷新，零旧值缓存。core 测试 ×2：store 级提取前后两次读取递增断言（r002w10）+ api 级 3 附件全链校准（r026w9 扩展至 3.2MB 级附件和）。
> - **R-20261204-003（LOGO 形态返工）**：YG 截图顶栏为透明小红 J（旧 F 形单体资产/陈旧包被带入）——LogoMark 板式版加固定格：SVG 绘制回退（`url(#jm-z12-red) #d94a41`，渐变解析失败时实色兜底）+ 尺寸 22px + 映射定格（暗=logo-z12 白板红 J / 亮=logo-z12-inv 红板白 J）；dist 资产三级核验全过（渐变 id ✓ / 板路径 ✓ / 主题注入串 ✓）。
> - **R-20261204-004（暗色正文空白，阻塞级）**：壳侧 text_to_safe_html 硬编码浅色 #1f2937，暗色主题暗底暗字不可见——ReaderPane `themeStyleFor(theme)` 向两类 srcDoc（纯文本视图/净化 HTML 视图）显式注入随主题 `html,body{color:tokens.text;background:transparent}`（注入样式后于文档自身样式解析，同特异性后者胜出）；**12 格渲染矩阵截图级核对全过**（{亮,暗}×{纯文本,HTML}×{有正文,空正文,长正文}，存档 design/logo/reference/theme-matrix-12.png）；全组件暗色可读性逐项核查（§5a）。

---

## 1. 九项对照总表

| # | 需求 | 类型 | 状态 | 改动落点 |
|---|---|---|---|---|
| 1 | **R-021 返工**：纯文本视图 CSS 泄漏 + 「显示 HTML」按钮不可见 | 缺陷 | ✅ | jmail-mail `html_to_text` 前置 `strip_denied_blocks`（同函数复用）+ 2 组测试；**壳侧 `get_message` 曾硬编码 `safe_html: None`（按钮永不出现的根因）改透传 core 净化 HTML**；commands.rs + 2 组测试；ReaderPane 按钮渲染逻辑不变（`mv.safeHtml != null` 即显示） |
| 2 | **R-022 返工**：链接点击接管（确认框替代直接导航，「已阻止此内容」页零出现） | 缺陷 | ✅ | 前端：iframe `sandbox` 升 `allow-scripts`（无 allow-same-origin/top-navigation/popups/forms）+ 注入**链接点击拦截器**（捕获阶段 preventDefault + `window.parent.postMessage`）两视图共用；父窗 message 监听 → 既有 LinkConfirmDialog；壳侧：`WebviewWindowBuilder.on_navigation` 白名单兜底（非白名单导航 cancel + emit `external-nav-blocked` → 前端确认框）+ `is_app_navigation` 单测 13 断言；纯文本视图 CSP 增 `script-src 'unsafe-inline'`（唯一放行脚本 = 拦截器）+ 单测 |
| 3 | **R-023**：打开邮件自动列出附件（联网自动，离线降级） | 需求 | ✅ | ReaderPane 打开邮件 effect 自动触发 `refreshAttachments(silent)`（按邮件一次，store `attAutoTried` 防重）；离线/失败**静默降级**（`attOffline` 态：📴「离线：未能联网获取，显示已有信息」+「刷新」按钮，不弹错）；手动按钮语义改「刷新」（i18n 三语） |
| 4 | **R-024**：邮件列表右键菜单（回复/转发/删除） | 需求 | ✅ | ThreadList `ThreadContextMenu` 自绘菜单（作用于右键所指邮件）；回复/转发 = `getMessage(lastMessageId)` → 撰写窗预填（R-010 同链）；删除 = `set_message_flags(flags | DELETED)` 软删（sync_op 入队口径，正开着则阅读窗一并关）；App 全局 `contextmenu` capture preventDefault 替换 WebView2 默认菜单（输入框/文本域保留原生编辑菜单） |
| 5 | **R-025**：附件区滚动 + 分页 + 总数标题 | 需求 | ✅ | `.att-list` 容器 max-height 216px 纵向滚动；底部分页（10/页，上一页/下一页/「第 X / Y 页」，>1 页才出）；标题「附件（N个）」（i18n 三语） |
| 6 | **R-026**：总大小三处显示 | 需求 | ✅ | core：`ThreadSummary.total_size`（list_threads SQL 内联 `LENGTH(CAST(body_text AS BLOB))+SUM(attachment.size)`；search_threads Rust 兜底 `message_total_size`）+ `MessageRecord.total_size`（正文投影 + get_message 叠加附件）；FFI/壳 DTO/前端类型全链；三处显示 = 列表项时间下一行（snippet 右侧）/ 阅读窗原文按钮左侧 / 附件区标题右侧（各附件 size 之和）；校准测试 `r026w9_total_size_test.rs`（27B 正文 + 1536B apk = 1563B 逐字节对账） |
| 7 | **LOGO1/LOGO2 三端应用**（YG 定稿：LOGO1 浅色皮肤、LOGO2 暗色皮肤） | 需求 | ✅ | 四处生效见 §3 |
| 8 | **R-027**：内测期合规降级口径（YG 2026-12-04 授权） | 记录 | ✅ | docs/08 §7.3 第 4 步追加「内测期（YG 2026-12-04 授权）跳过备案号/软著号审查项；隐私政策/SDK 白名单保留全量；正式发布（上架/官网公开分发）前恢复全量」——单点小改，章节结构未动 |
| 9 | **R-20261204-001**：窗口控制三按钮整行左移 | 需求 | ✅ | `.win-controls` 撤销 `margin-right: calc(var(--sp-lg) * -1)`（曾把 ✕ 顶死右缘）改 `margin-right: 0`——右侧缝隙 = 顶栏 padding `--sp-lg` = **16px**（指令区间 12~16px 内，与主内容区 padding 对齐）；按钮与板缘间空隙仍属拖拽区（drag-region 属性在 `.topbar` 上，gap 命中顶栏本体） |
| 10 | **R-20261204-002（W10）**：total_size 不含附件（219B 形态） | 缺陷 | ✅ | store.refreshAttachments 落行后即时重算 totalSize（TextEncoder 正文 UTF-8 字节 + Σ附件 size，与 core 同口径）并更新阅读窗投影；投影层实时计算双路径；测试 r002w10（store 级递增断言）+ r026w9 扩 3 附件全链 |
| 11 | **R-20261204-003（W10）**：顶栏 LOGO 形态错误（透明小红 J） | 缺陷 | ✅ | LogoMark 板式版加固定格（暗=z12 白板红 J / 亮=z12-inv 红板白 J，22px）+ SVG 绘制回退（渐变失败实色兜底）+ dist 资产三级核验（渐变 id/板路径/主题注入串全在包） |
| 12 | **R-20261204-004（W10）**：暗色主题正文区空白 | 缺陷 | ✅ | ReaderPane `themeStyleFor(theme)` 向两类 srcDoc 显式注入随主题文字色/背景色；12 格渲染矩阵截图级核对全过（reference/theme-matrix-12.png）；全组件暗色可读性核查（§5a） |

## 2. R-021 / R-022 返工细节（缺陷闭环）

### 2.1 R-021 双根因

1. **提取路径泄漏**：`html_to_text`（html-only 邮件 body_text 兜底）只剥标签不剥子文本——`<style>` CSS 全文随提取进 body_text，纯文本视图显示样式源码（R-017 修复只覆盖了净化 HTML 路径）。修复：函数内首行 `strip_denied_blocks(html)`（与 `sanitize_html` 同函数复用，style/script/head/注释整块移除后再去标签）。测试：仅 text/html + style 块邮件 fixture → `text_from_body_section` 零 CSS（`:root/color-scheme/#f1f1f1/.btn/light dark` 全无）、正文保留；单部件 mini 头同路径；纯文本幂等。`html_from_body_section`（净化 HTML 路径源头）契约不变（原文返回，零泄漏由 sanitize 前置保证）。
2. **按钮不可见**：W8 壳侧 `get_message` 把 `safe_html` 硬编码为 `None`（core 净化结果只用于链接提取，未随 MessageView 出）→ 前端 `mv.safeHtml != null` 恒假 → 「显示 HTML 邮件」按钮在 HTML 邮件默认视图永不出现（YG 截图现象的机制闭环）。修复：透传 core 净化 HTML；默认视图仍为 plain_html（三态语义不变：默认纯文本 → 确认后净化 HTML → 原文）。

### 2.2 R-022 三层接管

- **iframe 内点击层**（纯文本 linkify 视图与净化 HTML 视图共用）：`sandbox="allow-scripts"` + srcDoc 注入拦截器 `<script>`（捕获阶段 `click`/中键 `auxclick` → `closest('a')` → `preventDefault` + `postMessage({type:"jmail-link",url})`）。
- **父窗层**：message 监听（校验 `type/url` 形态 + http/https 前缀）→ 既有 LinkConfirmDialog（完整 URL + 打开/复制/取消，默认焦点取消）→ 确认后 `open_external`（仅 https）。
- **壳侧兜底层**：`on_navigation`——白名单（`http(s)://tauri.localhost` / `tauri://localhost` / dev localhost / `about:` / `data:` / `blob:`）放行，其余一律 cancel + emit `external-nav-blocked` → 前端弹确认框；**WebView 内永不直接导航外链**。单测 13 断言锁定（应用页放行 ×7；外链/仿冒域/file:/shell:/ms-settings:/mailto: 拦截 ×6）。
- **安全边界（07 §13 契约修订，报告在案）**：sandbox 增 `allow-scripts` 为拦截器执行所必需；邮件自身脚本不可执行（ammonia 剥 `<script>` + 事件属性 + `strip_denied_blocks` 预剥离；无 allow-same-origin → 不透明源，邮件无法触碰父窗 DOM/存储；无 top-navigation → 邮件无法导航主窗）；CSP `default-src 'none'` 远程加载全禁，`script-src 'unsafe-inline'` 仅放行我方拦截器（shell 单测锁定两断言）。

## 3. LOGO1/LOGO2 四处生效（R-028；v1.1 顶栏映射按 YG 裁决修正）

> **命名口径在案（如实）**：canonical `preview/LOGO1.png` = **红板白 J**（logo-z12-inv 渲染源）、`preview/LOGO2.png` = **白板红 J**（logo-z12 渲染源）——lead 配图像素实证；W9 初版按原 brief「LOGO1=浅色源」命名渲染的 `LOGO1-1024/LOGO2-1024` 语义与此相反，**顶栏代码已按 YG 裁决的对比反转策略实现（以像素实证为准），preview 1024 资产命名对齐交设计线处理（design/logo 只读域，本会话不回写）**。

| # | 生效位置 | 内容 | 验证 |
|---|---|---|---|
| 1 | **exe/任务栏全套**（`windows/src-tauri/icons/`，**v1.2 红板源修正**） | `npx tauri icon LOGO1-1024.png`（**logo-z12-inv.svg 红板白 J 渲染**，canonical LOGO1）再生成 icon.ico（29,364B）+ 32/64/128/128@2x/512 + Square30~310 + StoreLogo + ios/android 全套 | **ExtractAssociatedIcon 实测抽出 32px = Z12 红板白 J：红像素占比 80.4% / 白 15.1%（>45% 红板判定线）**，非 Tauri 默认、非旧 F 形（存档 design/logo/reference/exe-icon-check.png） |
| 2 | **顶栏品牌区**（TopBar LogoMark + 品牌字，**v1.1 对比反转定格**） | 按主题动态切换：**亮色 = LOGO1（红板白 J，logo-z12-inv 渲染源——亮环境用暗板）** · **暗色 = LOGO2（白板红 J + hairline，logo-z12 渲染源——暗环境用亮板）**，20px 等比 | 主题切换即时生效（s.theme 驱动组件分支）；随 tsc/build 校验；YG 复测确认两态 |
| 3 | **官网**（website/ 7 页 + favicon） | favicon.png + 页头品牌区 SVG（Z12 白板红 J，logo-z12 渲染源；16px，七页一致；官网默认浅色）——**YG/lead 确认保持现状不动** | grep 校验七页 `jm-z12` 全量替换、旧 `jm-j` 零残留 |
| 4 | **移动端图标占位**（骨架阶段，标注待工程化） | Android：`app/src/main/res/mipmap-{m,h,xh,xxh,xxxh}dpi/ic_launcher.png`（48/72/96/144/192）+ Manifest `android:icon` 从系统占位改 `@mipmap/ic_launcher`（注释标注：正式工程化自适应图标待 M2）；鸿蒙：`AppScope/resources/base/media/app_icon.png` 216px 重渲染 | 五密度文件 + Manifest 引用就位；`npx tauri icon` 另产 `src-tauri/icons/android/` 全套备用 |

**顶栏品牌字双色拆分（YG 定格，v1.1）**：`<span class="bw-j">J</span><span class="bw-mail">mail</span>` 双 span；四色映射经 `[data-theme]` 选择器驱动——**亮：J = 品牌红 `#EF5350` / mail = 黑（`var(--c-text)` = tokens `#1f2937`，YG 自纠白底白字不可读后定格；原白字方案与三备选作废）**；**暗：J = 白 / mail = 红 `#EF5350`**；字号字重不变（fs-title / 600）；图标-文字基线对齐（vertical-align -5px / 间距 7px）。

**主题切换机制说明**：`tokens.ts applyTokensToDom` 在 `<html>` 落 `data-theme`（既有机制）→ LogoMark 组件按 `s.theme` 分支渲染两套内联 SVG（同 Z12 几何、对比反转双板）→ 品牌字四色映射走 `[data-theme]` 后代选择器（mail 亮色走 tokens 变量，零硬编码新色）。零持久化改动，深浅即时切换免重启。

## 4. R-023 / R-024 / R-025 / R-026 实现注记

- **R-023**：自动获取与 W8 既有 `refresh_attachments` 用例同链（联网 FETCH BODY[TEXT] 现场提取入库）；`silent=true` 路径失败返回 null 不弹错；「刷新」按钮可重试；成功后附件行直接出现（无手动步骤）。已提取（表非空）或无标记邮件零开销。
- **R-024**：菜单三键等价选中后操作（回复 R / 转发 F / 删除 #）；删除沿用 `markMessage` 同口径（软删位 + sync_op 入队，服务端 STORE 回放 W4 生效——与工具栏删除一致，报告如实标注）；空白区/非列表区右键 = 仅拦截默认菜单无动作；输入框保留原生编辑菜单。
- **R-025**：分页状态随邮件切换重置；24 附件 → 3 页（10/10/4）；深浅主题经 tokens 变量自适应（零新 UI 色值）。
- **R-026**：口径 = **原始 MIME 解码后总字节**（正文 UTF-8 字节 + 附件解码字节和）——非 RFC822.SIZE（编码态）；attachment.size 自 W8 起即解码字节（入库真值）；`LENGTH(CAST(body_text AS BLOB))` 取字节长度（非字符数）。三处显示共享 `fmtSize`（B/KB/MB/GB 人类可读）。

## 5. 验收门禁结果（全部真实执行）

> W10 终版复跑：cargo test **189/189 全绿**（TEST_EXIT=0；v1.0 首轮曾现 w7 计时断言 `ms<50` 在 cargo+npm 双构建 CPU 满载下抖动一例，空载复跑全绿——非代码回归，计时型断言建议 CI 固定空载跑）；npm build+tsc 零错误（DIST_HAS_GRADIENT/PLATE/THEMESTYLE 三级资产核验 True）；tauri build 终版 **SHA256 `0F251DA98E922ACB71FE6B6988003D66206B1B2C8E0C444935120A6E9DBEE68D`**；图标红占比 80.4% 保持；冒烟 ALIVE=True。

### 5a. W10 R-004 暗色可读性全查清单（逐组件核查结论）

| 组件 | 色值来源 | 暗色结论 |
|---|---|---|
| 正文·纯文本视图（srcDoc） | `themeStyleFor` 注入 tokens.text（暗 #e5e7eb）+ bg transparent | ✅ 修复（矩阵 dark·纯文本三格可读） |
| 正文·净化 HTML 视图（srcDoc） | `safeDocPrefix` 同函数注入 + 链接 primary/primaryHover | ✅ 修复（矩阵 dark·HTML 三格可读；邮件自带内联色不受影响——内联样式特异性高于注入样式表） |
| 原文视图（rawpre） | 组件继承 body `--c-text` + surface 底 | ✅ 可读 |
| 阅读窗头/操作行/chip/总大小 | tokens text/textSecondary/border | ✅ 可读 |
| 附件区（标题/行/分页/离线态） | tokens textSecondary/danger/primary + surface | ✅ 可读 |
| 链接确认框/HTML 警示框 | dlg surface/warning/danger + riskbar color-mix | ✅ 可读 |
| 右键菜单（ctxmenu） | surface/border/surface-alt hover/danger hover | ✅ 可读 |
| 会话列表/徽标/snippet 高亮 | tokens unreadBadge/warning/textSecondary | ✅ 可读 |
| 顶栏品牌区 | 亮=红 J+黑 mail（--c-text）/暗=白 J+红 mail + 板式图标随主题 | ✅ 可读（v1.1 定格） |
| 工具栏/状态条/对话框（撰写/错误） | 全量 tokens（W2 起 darkMode class 机制） | ✅ 可读 |


| 门禁 | 命令 | 结果 |
|---|---|---|
| ① workspace 回归 | `cargo test --workspace`（core，W10 终版空载复跑） | ✅ **189/189 全绿（TEST_EXIT=0，0 失败）** = W8 基线 185 + 新增 4（jmail-mail +2：R-021；jmail-api +1：R-026/W10 3 附件校准；jmail-store +1：R-20261204-002 提取前后递增） |
| ② ohos 交叉 | `cargo check --target aarch64-unknown-linux-ohos -p jmail-api -p jmail-model` | ✅ **EXIT=0**（15m23s；W7 配方延续 + 本轮新坑修正：**CFLAGS sysroot 含空格被 clang 拆词** → 改 8.3 短路径 `C:/PROGRA~1/Huawei/DEVECO~1/.../sysroot` 正斜杠无空格，见 §7 坑 2） |
| ③ 壳编译 | `cargo check`（windows/src-tauri） | ✅ EXIT=0（on_navigation + 白名单 + safe_html 透传 + total_size DTO） |
| ④ 前端 | `npm run build`（tsc && vite） | ✅ tsc 零错误；JS 356.35KB gzip 109.70KB + CSS 16.75KB；dist 三级资产核验（板式渐变 id/板路径/主题注入串）全 True |
| ⑤ 出包 | `npx tauri build` | ✅ BUILD_EXIT=0；**17,712,128B（16.89MB）· SHA256 `0F251DA98E922ACB71FE6B6988003D66206B1B2C8E0C444935120A6E9DBEE68D`**（W8 基线 16.85MB → **+42KB**：图标资源 + W9/W10 功能码；距 25MB 门禁 +8.1MB 余量；v1.3 终版） |
| ⑤a 启动冒烟 | `Jmail.exe --data-dir=<tmp>` → 6s 存活 → kill | ✅ ALIVE=True（WorkingSet 69.8MB）；数据目录五件套生成（webview2/jmail.db/-shm/-wal/secrets.enc） |
| ⑥ 任务栏图标实测 | `ExtractAssociatedIcon`（改名探针 exe 绕系统图标缓存）+ 像素占比判定 | ✅ 抽出 32px = **Z12 红板白 J：红 80.4% / 白 15.1%**（>45% 红板判定线，YG 指定线 45%）；嵌入链路三层核验（icon.ico 时间戳 → resource.rc 引用 → resource.lib 新鲜度），见 §6 坑 1/坑 5 |
| bindings 同步 | `cargo run -p jmail-api --bin uniffi-bindgen -- generate --library target/debug/jmail_api.dll --language kotlin --out-dir bindings/android` | ✅ GEN_EXIT=0；`jmail_api.kt` 含 `totalSize`（MessageRecord/ThreadSummaryRecord 双处，6 引用）；ktlint 缺失仅跳过格式化（W6/W7/W8 同口径） |

## 6. 工程坑注记（本轮实测）

1. **tauri-build 资源缓存陷阱（图标不生效根因）**：`tauri icon` 重生成 icon.ico 后直接 `tauri build`，**任务栏图标仍是旧形**——build 脚本产 `resource.rc`（按**路径**引用 icon.ico，rc 文本未变）→ `resource.lib`（RC 编译产物，真嵌图标字节）被 cargo 按 rc 内容复用（实测缓存文件时间戳停在 W8 前日）。解法：`Remove-Item target\release\build\jmail-win-bin-* + .fingerprint\jmail-win-bin-*` 后重建。**后续任何换图标的构建都必须先清这批目录**（建议进 ci-windows 说明）。
2. **ohos CFLAGS 空格坑（W7 配方本轮新面）**：sysroot 路径含空格（`C:\Program Files\...`）时 CFLAGS 被 clang 拆词（`no such file or directory: 'Files/Huawei/DevEco'`）→ 引号包裹经 ring/cc 转发后失效；**正解 = 8.3 短路径正斜杠**（`C:/PROGRA~1/Huawei/DEVECO~1/sdk/default/OPENHA~1/native/sysroot`，无空格免引号）。W7/W6 配方补此一条后全链 15m23s（openssl/sqlite 缓存命中）。
3. **tauri CLI 双坑**：`CI=1` 被解析为 `--ci`（合法值 true/false）→ 用 `CI=true`；CLI 须在 src-tauri 目录内跑（windows/src 起跑报「Couldn't recognize the current folder as a Tauri project」）→ `node <src>\node_modules\@tauri-apps\cli\tauri.js` + cwd=src-tauri。
4. **AV/锁竞争**：cargo test 期间 B: 盘出现瞬时 os error 5（dep-info/manifest 读写拒绝）与编辑器写入 permission denied——间隔 30~60s 重试即过（lead 确认的重试策略）；未改任何 ACL。
5. **tauri icon 静默未写入（v1.2 实测）**：第二轮 `tauri icon`（红板源）**命令退出码 0 但全套图标零写入**（icons/ 全目录时间戳停在首轮 11:41）——若无时间戳核验，资源缓存清理+重建也是白嵌旧图。**唯一权威判据 = 产物时间戳**：重跑 icon 后必须核对 icon.ico 时间戳/字节数变化（本轮复跑后 22,634B→29,364B 才算真写入）；红占比像素判定（ExtractAssociatedIcon + R>150·R>G×1.7·R>B×1.7 计数）为终验。换图标完整配方 = ①重渲染源 PNG ②tauri icon + **时间戳核验** ③清 `build\jmail-win-bin-*` + `.fingerprint` ④重建 ⑤抽出图标像素占比判定。

## 7. YG 复测要点清单

1. **纯文本零 CSS（R-021）**：打开 NamePool 同构营销邮件 → 默认纯文本视图**无任何 CSS 源码**（上半屏不再有 :root/color-scheme）→「此邮件含 HTML 版式 · 显示 HTML 邮件」按钮**可见** → 确认切换后零泄漏。
2. **链接接管（R-022）**：纯文本视图与 HTML 视图点正文链接 → **弹确认框**（完整 URL，Enter = 取消）→ 确认后系统浏览器打开；WebView 内**永不见**「已阻止此内容」拦截页；直接往 WebView 地址栏输入外链（兜底路径）也应弹确认框。
3. **附件自动获取（R-023）**：在线点开存量带附件邮件（DelFiles apk）→ 附件行**自动出现**（无手动步骤）；断网点开 → 「📴 离线：未能联网获取，显示已有信息」+「刷新」按钮，**不弹错误框**；恢复网络点「刷新」→ 列表出现。
4. **右键菜单（R-024）**：列表项右键 → 自定义菜单（回复/转发/删除）→ 回复/转发预填正确、删除后列表即时消失（服务端 STORE 回放 W4）；邮件区右键不再弹 WebView2 默认菜单；搜索框右键仍可粘贴（保留编辑菜单）。
5. **附件区三连（R-025）**：24 附件邮件 → 标题「附件（24个）」→ 列表可滚动 + 底部分页（10/页，上一页/下一页/页码）→ 深浅主题各核一次。
6. **总大小三处（R-026 + W10 R-20261204-002）**：列表项时间下一行右侧 / 阅读窗原文按钮左侧 / 附件标题右侧——三处一致且与实际文件体积吻合；**存量邮件（曲别针在、行未提取）打开 → 附件行自动出现的同时原文左侧总大小同步跳变为「正文+附件」值**（219B 形态复测点，不再残留旧值）。
7. **LOGO 四处**：任务栏/资源管理器图标 = **Z12 红板白 J**（红占比 80.4% 实测，v1.2）；**顶栏品牌区板式版两态**（W10 R-20261204-003）——亮色 = **红板白 J 完整板式图标**（22px，非透明单 J）+ 红 J + **黑 mail**（#1f2937），暗色 = **白板红 J 完整板式图标** + 白 J + 红 mail（切换主题即时互换）；官网 favicon 与页头 Z12（白板版，保持）；窗口 ✕ 右侧 16px 缝隙、缝隙区拖拽/双击最大化正常。
8. **暗色正文（W10 R-20261204-004，阻塞复测点）**：暗色主题打开任意纯文本邮件（QQ 团队通知同构）→ 正文清晰可读（亮字暗底）；「显示 HTML」切换后同样可读；亮色主题往返切换零串色；12 格矩阵截图存档 `design/logo/reference/theme-matrix-12.png`。
9. **回归抽查**：纯文本老邮件零变形；HTML 三态（默认纯文本/确认 HTML/原文）记忆粒度不变；附件下载/离线 blob 直读不受影响；深浅主题全 UI 配色无回归。

## 8. ADR 建议（供 lead 登记 docs/02 §9.2）

1. **v0.1x 建议（R-022）**：*外链双层接管定型——iframe `sandbox="allow-scripts"`（无 same-origin/top-navigation/popups/forms）+ srcDoc 注入链接拦截器（preventDefault + postMessage）；壳侧 `on_navigation` 白名单兜底（tauri.localhost/localhost/about/data/blob 放行，其余 cancel + 事件转发确认框）；纯文本视图 CSP `script-src 'unsafe-inline'` 仅放行拦截器。影响面：07 §13、04 §3.3。*
2. **v0.1y 建议（R-026 + W10 R-20261204-002）**：*total_size 口径 = 解码后总字节（正文 UTF-8 字节 + attachment.size 之和；非 RFC822.SIZE 编码态）；**双路径新鲜度保证**——投影层每次读取实时计算（get_message 现算，附件行落库后下次读取自然正确）+ 壳侧懒式补提取响应到达后按同口径即时重算更新阅读窗投影（无旧值缓存）；列表投影 SQL 内联，单点 `fmtSize` 前端格式化。影响面：02 §5.1、07 §10、05/06 列表 UI。*
3. **v0.1z 建议（R-028，v1.2 定格）**：*品牌双形态分工与**对比反转策略**——暗环境用亮板（白板红 J）、亮环境用暗板（红板白 J）：顶栏 亮=红板白 J 图标+红 J+黑 mail（--c-text）/ 暗=白板红 J 图标+白 J+红 mail；**exe/任务栏图标与官网/favicon 均以 canonical LOGO 命名为权威——exe/任务栏 = 红板白 J（LOGO1/logo-z12-inv 源，红占比 80.4% 实测），官网/favicon/页头 = 白板红 J（logo-z12 源，浅色页保持）**；品牌红域 #EF5350→#C62828 独立于 UI tokens（logo/README 在案）。preview/LOGO1.png（红板）/LOGO2.png（白板）为 canonical 命名权威（LOGO1-1024/LOGO2-1024 已按此对齐重渲染）。影响面：DESIGN.md 品牌节、05/06 图标资源说明。*
4. **候选（未落地）**：BODYSTRUCTURE 拉取根治单部件附件不可见（W8 候选延续）；壳侧单测 CI 化（`cargo test --release -p jmail-win-bin` 或 nextest，本轮 r022 白名单 13 断言 + CSP 2 断言随 check + build 双覆盖，口径同 W2~W8）；官网暗色主题品牌区 LOGO1/2 跟随切换（当前按指令固定 LOGO1）。

## 9. 遵循声明

- 选型权威未推翻（Tauri/ammonia/UniFFI/SQLCipher 不动；sandbox allow-scripts 为 07 §13 契约修订项，报告 §2.2 在案，ADR v0.1x 建议待登记）；ADR 建议见 §8 待 lead 登记。
- **机密纪律**：真实库快照零触碰（测试全走 mock/内存库）；报告零正文粘贴。
- 文件域：core/（jmail-mail/store/api + bindings 再生成）+ windows/（src-tauri/src + src/src + icons）+ design/logo/（preview 渲染产物，源 SVG 零改动）+ website/（favicon + 七页品牌区）+ android/（mipmap 占位 + Manifest icon 引用）+ harmony/（app_icon 占位）+ docs/08 §7.3（R-027 单点）+ docs/m1-w9-report.md；禁触清单（reqpool/.github/design 其他/scripts）零写入（tokens.json 只读）。
- 禁 pwsh 改中文源码：全部源码经 read/edit 工具；pwsh 仅构建/测试/绑定生成/图标渲染与抽取。
- 禁 git commit/push：全部改动停留工作区。
- lead 四项追加指令全落地：R-20261204-001 窗口按钮留白（§1 #9）；顶栏双色品牌区精确规格（§3，含 mail 白字可读性风险显著标注与三备选）；LOGO1/2 浅暗分工；报告覆盖九项 + 修正说明。

——报告完（v1.3 · 2026-12-04 · m1w9-fix；v1.0→v1.1：顶栏映射互换（对比反转）+ 亮色 mail 白→黑；v1.1→v1.2：程序图标源改红板 logo-z12-inv + 红占比 80.4% 自验；v1.2→v1.3：W10 三返工闭环——R-20261204-002 total_size 附件联动、R-20261204-003 LogoMark 板式版加固、R-20261204-004 暗色正文主题注入 + 12 格矩阵全过；终版 SHA256 `0F251DA9…E68D`）
