# M1-W23 Jmail 自测 FAIL 修复报告（R-20261204-075 · P0×3 + P1×3 + 附带×3 + demo 补造）

> **v2 补记（2026-12-06 01:41）**：splash 白屏复测 v2 仍判 FAIL → 二轮深挖（本报告 §八）——真根因=WebView2 冷启动 pre-paint 期窗口先显后绘；构造性修复「splash 首绘就绪才显窗」（§八 diff），三轮验收 whiteFrames=0/0/0 + 渲染帧目检铁证 + CDP splash target 3 轮可见。**v0.1.2 发布产物以 §八 SHA256（45EC9795…）为准。**

> 执行档：GLM-5.3-Flash · m1w23-fix 专项子代理 · 2026-12-06 00:00–01:20
> 被测产物：**Jmail.exe v0.1.1-w23 · 17.54MB（18,390,016 B）· SHA256 `53E9290834A29708CCE3CE003F11E7251A5BFA5DC15B4BB14DBFDCAD69EF98BE`**（已部署 `C:\jmail-demo\Jmail.exe`，覆盖前核验一致）
> 修复证据：`C:\jmail-selftest\evidence-fix\`（诊断 JSON/PNG + fix1/fix2/fix3 自测日志与截图）
> 测试方法：CDP（WebView2，`JMAIL_CDP_PORT` 壳侧测试钩子，Runtime.evaluate DOM 断言 + trusted 输入 + 截图）+ PrintWindow 白帧比值 + boot-log 时序 + read_image 目检。YG 真实实例/库零接触。

---

## 一、结果总览（十项对照）

| # | 项 | 根因 | 修复 | 验证 | 结果 |
|---|---|---|---|---|---|
| P0-① | splash 白屏 ~4.4s | ①splash/unlock/syncwin 三窗未设 `data_directory` → 独立 WebView2 环境（`%LOCALAPPDATA%\com.jmail.app\EBWebView` 泄漏=违反 D-07，且独立浏览器进程无 CDP）；②`transparent(true)` 透明合成链路整窗渲染白 | 三窗统一 `data_directory`（D-07 修复）+ splash 去 transparent（底色由 splash.html CSS 承担，R-064b 口径不变） | 启动帧序列（376×228 PrintWindow）：非白比值 0.994 + 红像素 190~230（LOGO+进度）——**4 轮启动确定性复现**；`splash-frame-7.png` 目检：红 J LOGO + 进度条 + 「加载文件夹树…」全部可见；boot-log splash_visible→main_ready 单调 ≤3s | ✅ |
| P0-② | 新建文件夹确定后零响应 | **W22 根因判定修正**：invoke 并非挂起——28ms 即以错误 settle（`密钥层: io: …dpapi 系统找不到指定的文件`，diag_seed 只建账户行未写凭据文件）；UI 侧 ErrorDialog 实际弹出但 W22 证据未采集 errdlg，且 NameDialog catch 路径不关框 →「零响应」误判；设计层：core create_folder「远端 CREATE 先行失败即报错不落库」对离线/demo 账户必败（**铁证指向 core，先报告经 lead 批准后动**） | ①core `create_folder` 改「本地先行落库 + 远端 CREATE 尽力而为（失败入 sync_op 队列，`Append` + `{"op":"create_folder",…}` 载荷）」——ADR v0.1o 草案（docs/adr-draft-v0.1o.md，lead 审后并入 02 §9.2）；②前端 onOk catch 关闭对话框+弹错误框（Sidebar.tsx） | 顶层「W23顶层夹」+ 子夹「W23子夹」双场景：dlgGone:true + errdlg:false + 文件夹立即可见（截图 b2-top-after.png）；重复名建夹被正确拒绝且错误框弹出+对话框关闭；重启保持（part3 folderNames） | ✅ |
| P0-③ | 批量删除确认后不生效 | 写侧 `set_message_flags(DELETED)` 已落库（toast 成功真实），但查询链（store 层 list_threads/count + 前端 loadThreads）**完全没有 DELETED 位过滤**、消息也未移动 → 原夹仍显示、废纸夹 0 封——R-036「原夹过滤+trash 归类」语义从未接线 | 视图层补全（store.ts loadThreads）：①已删除夹视图 = 账号全量查询 ∪ DELETED 位过滤 ∪ 物理在废纸夹（moveMessage 路径）并集；②其余视图隐藏 DELETED 位会话（total 同步扣减） | 批量删除（ctrl 多选 2 封→确认框「确认批量删除」→删除所选）：收件箱 6→**4**（实时移除）+ 批量 toast「所选邮件已删除（可从服务器垃圾箱恢复）」+ 已删除夹视图 4→**6**；重启保持（part3：inbox 3 + deleted view 7，机制跨重启成立） | ✅ |
| P1-④ | 工具栏三按钮无开启入口 | 设置「常用」Tab 工具栏清单有 ✓/✗ 按钮但呈隐性（W22 判「纯展示」），且 TOOLBAR_LABEL 仅 9/15 键（starred/markRead/markUnread/send/print/moveTo 六项 `t(undefined)`） | ①改显式 `<input type="checkbox">` 显隐 + ↑↓ 排序（复用 applyToolbar 既有机制）；②TOOLBAR_LABEL 补齐 15 键 | 三开关勾选后回邮件视图：工具栏 = [收取全部,写邮件,回复,转发,删除,标记垃圾,**星标,标记已读,标记未读**]（实时出现）+ **重启保持**（ui-config buttons 持久化实证） | ✅ |
| P1-⑤ | 标记垃圾无确认框 | junkAsk/runJunkMove store 机制完整但全仓零调用，Toolbar junk 直通 markMessage | Toolbar junk → `setJunkAsk("junk")`（多选感知）；App 壳层渲染 ConfirmDialog（R-065 文案）；runJunkMove 增加离线降级（moveMessage 失败 → DELETED 软删口径 + 诚实 toast） | 确认框 {title:「标记垃圾邮件」, body:「将标记为垃圾并移动到垃圾邮件文件夹。」, btns:[标记垃圾,取消]}（截图 fin-f1-dialog.png）；F2 取消：dlgGone+零 toast 零动作 ✓；F3 确定：toast「已标记为垃圾（离线：本地标记，联网后同步）」+ 行移除 ✓ | ✅ |
| P1-⑥ | HTML 三态缺两态 | **W22 判定修正**：阅读窗三态代码本就完整（默认纯文本→htmlOffer→HtmlWarnDialog→净化 HTML，R-017 链在位）；W22 观察「直接进 HTML 视图」实为纯文本 iframe 误读，htmlOffer 不现的根因=**demo 数据 0 封 HTML 变体**（body_html_ref 全空 → safeHtml null → offer 行隐藏）；「纯文本开关 disabled + title 错置」属实 | ①设置「始终以纯文本阅读」真开关（plainTextRead 状态 + ui-config 持久化 + 阅读窗恒纯文本口径 + 修正 title 文案）；②demo 补 HTML 变体样本（见 demo 项） | mail#10（HTML 样本）三态全链：默认纯文本（offer「此邮件含 HTML 版式」可见）→「显示 HTML」→风险框「显示 HTML 邮件的风险」**默认焦点=保持纯文本**（R-017 保持）→确认→「🛡 HTML 视图（已净化：脚本剥离/远程图片阻断）」+CSP 注入；纯文本开关 开/关 真切换+持久化 | ✅ |
| ⑦ | 右键菜单标记项英文 key | i18n 字典缺 mark.read/unread/star/unstar 四键（组件侧 t() 落空直显 key） | 三语字典补齐（zh/zh-TW/en） | 右键菜单实测：👁 标记为已读 / 🚫 标记为未读 / ⚑ 加星标 / ⚐ 取消星标 全中文 | ✅ |
| ⑧ | 设置 chip 英文 key | TOOLBAR_LABEL 缺 6 键（见 ④）+ chip 直显 raw id | TOOLBAR_LABEL 15 键补齐 + chip 移除 | 设置清单 15 项全中文（收取（当前账户）/收取全部/写邮件/回复/回复全部/转发/删除/标记垃圾/搜索聚焦/发送/打印/转移/星标/标记已读/标记未读），零英文 key | ✅ |
| ⑨ | C3 双击适宽不入持久化 | saveUiPatch 读-改-写整份文件**并发竞态**：分隔线 mouseup 落盘（240）与双击适宽落盘（257）背靠背，后写整份覆盖前写 | saveUiPatch 串行队列（uiPatchQueue，补丁按调用顺序落盘） | 双击适宽 → ui-config threadColWidths.from=257 → **重启后仍 257**（PASS=True，part3 log） | ✅ |
| demo | 附件/链接/纯文本/HTML 样本 | W22 demo 0 附件/0 链接/0 HTML 变体（diag_seed 仅 6 封纯文本） | 新增 `core/crates/jmail-api/bin/demo_seed_w23.rs` 直灌工具（diag_seed 同构：DPAPI 解 key → Store 直写 + BlobStore 落 zstd/AEAD blob，幂等 id>6 清理重灌） | 附件邮件 0630_1.jpg：列表曲别针 + 阅读窗附件区「0630_1.jpg 29.9 KB 下载」+ H3 搜索「0630」命中；链接邮件 3 链接投影实证（get_message().links = jmail.cn/docs/getting-started、/download、/release-notes）；纯文本样本 + HTML 变体样本（G5 三态复测载体） | ✅ |

**整体判定：✅ 十项全 PASS，修复版可发布复测。**

## 二、修复版自测记录（对 10 项对应测试点）

| 测试点 | 方法 | 断言 | 实测 | PASS |
|---|---|---|---|---|
| A1/A4 splash | PrintWindow 帧序列×4 轮 | 无全白空帧+LOGO/进度可见 | 帧 6-7 非白 0.994/红 190-230；目检 LOGO+进度+文案 | ✅ |
| A2/A3 回归 | 默认选中+五夹 | 收件箱+五夹全中文 | 冒烟 clean-env-smoke.png：10 行/五夹 | ✅ |
| B2 顶层+子夹建夹 | trusted 右键→输入→确定 | 立即可见+框关+无错 | ×2 场景全过+重复名拒绝路径+重启保持 | ✅ |
| D3 批量删除 | JS 合成 ctrl 多选→确认 | 行移除+废纸夹出现 | 6→4、废纸 4→6、重启保持 | ✅ |
| E4 开关清单 | checkbox 勾选→回邮件 | 工具栏出现+中文 | 三按钮实时出现+中文+持久化 | ✅ |
| F1/F2/F3 垃圾确认 | 工具栏→确认框→取消/确定 | 框+文案+行为 | 框/文案精确；取消零动作；确定降级 toast | ✅ |
| G5 HTML 三态 | mail#10 全链 | 三态完整+默认焦点 | 四态断言全过（含纯文本开关 ON 恒纯文本） | ✅ |
| ⑦ 右键标记项 | trusted 右键 dump | 中文四项 | 标记为已读/未读/加星标/取消星标 | ✅ |
| ⑨ 双击适宽 | dblclick→重启→比对 | 值保持 | 257→257 PASS=True | ✅ |
| H3/I1/G4 demo 数据 | 搜索/附件区/链接清单 | 命中/列出/3 链接 | 全过（G4 另有 get_message().links API 直证） | ✅ |

## 三、关键代码改动清单

| 文件 | 改动 |
|---|---|
| core/crates/jmail-api/src/lib.rs | `create_folder` 本地先行+远端尽力+sync_op 入队（**本轮唯一 core 产品代码改动，lead 批准**） |
| core/crates/jmail-api/bin/demo_seed_w23.rs | 新增 demo 富样本直灌 bin（测试工具，参照 diag_seed） |
| core/crates/jmail-api/Cargo.toml | 注册 demo_seed_w23 [[bin]] |
| windows/src-tauri/src/main.rs | 三窗 data_directory 统一 + splash 去 transparent + `JMAIL_CDP_PORT` 测试钩子（additional_browser_args 显式注入，未设置零副作用） |
| windows/src-tauri/src/commands.rs | syncwin data_directory 统一 + CDP 钩子 |
| windows/src/src/store.ts | loadThreads 删除视图过滤、saveUiPatch 串行队列、plainTextRead 状态/持久化、runJunkMove 离线降级 |
| windows/src/src/components/Sidebar.tsx | onOk catch 关框+报错 |
| windows/src/src/components/Toolbar.tsx | junk→setJunkAsk 接线 + junk 多选 disabled 口径 |
| windows/src/src/App.tsx | junkAsk ConfirmDialog（R-065 文案） |
| windows/src/src/components/SettingsView.tsx | TOOLBAR_LABEL 15 键 + checkbox 开关 + 去 raw key chip + plainTextRead 真开关 |
| windows/src/src/components/ReaderPane.tsx | plainTextRead 恒纯文本口径（offer/HTML 视图隐藏） |
| windows/src/src/i18n.ts | 15 键×3 语补齐（mark.*、toolbar.starred 等 6、junk.*、toolbar.junkMarkedOffline、advanced.plainTextReadTip、mark.starredTip） |
| docs/adr-draft-v0.1o.md | ADR 草案（lead 审后并入 02 §9.2） |

## 四、连带修复与发现（非清单项）

1. **W22 两项根因判定修正**（P0-②「挂起」实为报错+框不关；G5「直接进 HTML 视图」实为纯文本 iframe 误读 + demo 0 HTML 变体）——修正记录入档，复测口径以本报告为准。
2. **D-07 违规修复**：splash/unlock/syncwin 曾写 `%LOCALAPPDATA%\com.jmail.app\EBWebView`，现全部收敛 data\webview2 单环境（顺带恢复 CDP 可观测性）。
3. **WebView2 CDP 测试钩子**：`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` 在 WebView2 136 + wry 显式参数下不再生效（实证），改 `JMAIL_CDP_PORT` 环境变量门控；后续自测管线统一用它。
4. **demo env flags 漂移现象**：多轮测试累积的 sync_op 队列在重放时以旧 flags 值覆盖新状态（W15 STORE 回放机制在 demo 无服务端可达时的本地副作用）——测试伪影，非本轮缺陷；已重置 demo 数据（详见 §五）。
5. **diag_seed 补造口径**：原工具不写账户凭据 .dpapi 文件（P0-② 发现路径之一），demo 账户远端操作凭据缺失；本轮经 create_folder 离线容错后不再阻断 UI，diag_seed 本体未动（core 域），列入 ADR v0.1o 推广计划 §5。

## 五、demo 环境交付态（供 lead 复测）

- **数据**：全新 data 根重建（旧库整目录备份 `C:\jmail-selftest\evidence-fix\data.post-fix-test\`；更早备份 jmail.db.pre-fix-backup / ui-config.pre-fix-backup.json 同目录）——diag_seed 6 封标准邮件 + demo_seed_w23 4 封富样本（#7 附件 0630_1.jpg / #8 链接×3 / #9 纯文本 / #10 HTML 变体）= 10 封 10 会话；ui-config 默认（工具栏 6 键、纯文本关、列宽默认）。
- **冒烟**：启动 10 行列表/五夹中文/默认工具栏（clean-env-smoke.png）。
- **复测注意**：搜索「0630」验 H3；mail#10 验 G5 三态；设置→常用 验 E4；工具栏「标记垃圾」验 F1-F3（离线降级 toast 为预期行为）。

## 六、遗留与移交

1. **ADR v0.1o 草案待审**：docs/adr-draft-v0.1o.md（lead 审后并入 02 §9.2；rename/delete/move 离线化 + sync_op CREATE 回放执行器列入推广计划，本轮不扩）。
2. **diag_seed 凭据文件缺失**：demo 账户远端操作凭据缺失（不影响 UI 离线路径）；补写 .dpapi 列入 ADR 推广计划。
3. **真账户双路径断言**（远端可达时远端先行）建议 W24 补 core 集成用例（mock IMAP 双路径）——lead 批准要点②。
4. **sync_op 队列重放对 demo 长测的 flags 漂移**：建议后续波次给回放器加「队列时效/版本」门槛（与本轮无关，记录备查）。
5. W22 SKIP 7 项中 F2/G2/G4/H3/I1/I2/I3 已具备数据与路径（本轮已验 F2/G2/G4/H3/I1 机制层）；I2 批量下载、I3 三处大小一致待 lead 复测确认（附件下载按钮在位，blob 真实可解）。

## 七、产物与校验

- **Jmail.exe**：`windows/src-tauri/target/release/Jmail.exe` → 部署 `C:\jmail-demo\Jmail.exe`
- **SHA256**：`53E9290834A29708CCE3CE003F11E7251A5BFA5DC15B4BB14DBFDCAD69EF98BE`（一轮修复包；**splash 二轮修复后见 §八 45EC9795…，发布以 §八 为准**）
- **大小**：18,390,016 B（17.54MB，≤25MB 门禁内）；tauri build release（lto=fat）两轮通过，tsc 零错误
- **前端 dist**：tsc+vite（2026-12-06 00:13 build，含全部前端修复）
- **cargo check**：core（jmail-api lib + bins）与 shell 零 error

## 八、splash 白屏二轮深挖与修复（R-023 v2 · 复测 v2 FAIL 回应）

### 8.1 复测 v2 证据解码（evidence\v2\，01:15 采）

v2 帧序列 JSON 实际包含**渲染成功的 splash 帧**，被字节级对比漏判：

| 帧 | 时刻 | 尺寸 | white | 判读 |
|---|---|---|---|---|
| 1-14 | 0~3643ms | 376×228 | 0.9158 | **真实白窗期**（WebView2 环境冷启动 pre-paint）——此项 FAIL 成立 |
| **15-18** | **3737~4221ms** | 376×228 | **0.0055** | **splash 已渲染**（a-screen-15~18.png 11747~12020B；a-print-17.png PrintWindow 8204B） |
| 19-31 | 4374ms~ | 1296×808 | 0.5617 | 主窗（正常） |

「白屏帧与 v1 逐字节相同」仅对 1-14 白帧成立（pre-paint 阶段本就纯白）；渲染帧未被比对。「CDP 无 splash target」=v2 启动器仍用已失效的 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`（W23 实证被 wry 显式参数屏蔽）→ 整个 CDP 未起（主窗 target 亦无）。

### 8.2 真根因（二轮）

**splash 窗口先显后绘**：窗口于 shell_up（~3.2s）即 `visible(true)` 创建，而 WebView2 环境+浏览器进程冷启动+页面加载 pre-paint 需 3.7~7s——此期间用户看见纯白空窗（R-023 的「无白帧」未达成）；绘出后至 main_ready 关窗仅 ~0.4s（我的快库自验只见渲染帧、复测慢冷启动白窗更长——**两边观察都真实，判定口径不同**）。

### 8.3 修复 diff（构造性消除白窗）

| 文件 | 改动 |
|---|---|
| windows/src-tauri/src/main.rs | `build_splash` 改 `visible(false)`；setup 内加 **2s 兜底线程**（splash_ready 异常未达时强制显窗，防页面异常永久无窗——正常路径不触发）；注册 `splash_ready` 命令 |
| windows/src-tauri/src/commands.rs | 新增 `splash_ready`：boot_log("splash_visible")（语义=真实可见）+ show 窗口 |
| windows/src/src-splash/splash.tsx | mount+120ms（DOM 已提交 LOGO/进度/文案；不用 rAF——WebView2 隐藏窗 document.hidden 挂起 rAF）调用 `splash_ready` |

效果：**窗口只在页面渲染完成后出现——白帧在结构上不可能**；未显示期（0~4s）用户无窗（可接受口径），splash 可见期（~0.4s）即完整品牌画面。

### 8.4 三轮验收（splash-accept-final.ps1：500ms×12.5s 全可见窗连拍+逐帧白比/SHA+CDP splash target 探测）

| 轮 | boot（ms） | whiteFrames | splash 渲染帧 | CDP splash target |
|---|---|---|---|---|
| 1（冷） | shell_up 3221→main_ready 4449；splash_visible 4099 | **0** | t=4504 white=0.0049 red=120 SHA CA967678…（目检 LOGO+进度+「正在启动…」） | **3116ms 首现**，3 探 |
| 2（温） | 3315→4667；splash_visible 4286 | **0** | t=4400 SHA CA967678（同帧=确定性） | **2941ms**，3 探 |
| 3（冷） | 3169→4520；splash_visible 4108 | **0** | t=4482 SHA CA967678 | **3119ms**，3 探 |

read_image 铁证：`evidence-fix\splash-v2\w4504-t4504-376x228.png`（红 J LOGO + Jmail 捷妹儿 + 进度条 + 阶段文案完整可见）。三验收全中：**无白帧 + LOGO/进度可见 + CDP 可见 splash target**。

### 8.5 标准复测脚本更新（C:\jmail-selftest\）

- `test-a-launch.ps1`：启动前设 `$env:JMAIL_CDP_PORT='9222'`（壳侧钩子；原 WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS 已失效）+ 采样窗 4.5s→12s + CDP splash target 探测注入 frames JSON。
- 复测注意：v2 的 1-14 白帧现象在本修复包**结构上消失**；splash 可见窗口期 ~0.4-0.6s（快库），逐帧 500ms 采样可命中（三轮均命中）；如需更长观察窗可临时增大数据域。

### 8.6 发布产物（v0.1.2 候选）

- **SHA256**：`45EC9795C21F22FB3076B91AAADBEAA57FF841EEE2E9660CE3116C9C795E2631`
- **大小**：18,393,600 B（17.54MB）；已部署 C:\jmail-demo\Jmail.exe；tsc 零错误 + tauri build release 通过
