# M1-W32 项目负责人 真实库副本 13 项修复波（m1-w32-report）

> 版本 v1.0 · 2026-12-07 · 执行档（GLM-5.3-Flash 子代理 m1w32-fix · W32 波 R-20261204-100 + 项目协调 追加第 13 项）· 权威服从：AGENTS.md + 池内任务书 R-20261204-100（项目负责人 v0.1.4 W31 终版实测 12 项台账）+ 项目协调 追加 13（双击独立阅读窗）。
> **本轮唯一裁判 = 项目负责人 真实库副本（<DATA_DIR>\data-copy，386MB 真实 QQ 邮箱数据）复现 + 修复 + 行为实测**（CDP 9223 trusted 键鼠/双击合成/门面 invoke/DOM 断言/PrintWindow 截图，正文区打码）。代码 grep 不算修复——13 项全部给出行为实测证据。
> 结论：**12 项实修全部 PASS；③错误弹窗居中复现实证"已居中于主窗"零改动达标；13 项（新窗）全新功能交付全链实测 PASS。**

## 1. 复现环境（项目协调 就绪 / 本波实证）

- 隔离实例：`P:\Program Files (x86)\Jmail\Jmail.exe --data-dir=<DATA_DIR>\data-copy`（v0.1.4 · SHA256 `D6037110…` = 项目负责人 实测版）做基线复现；修复实测换 debug 裁判包（`src-tauri\target\debug\jmail-win-bin.exe`，同 data-copy 副本 + CDP 9223）。
- 副本现势探查先行：333 本地仍在/远端无（NONEXISTENT 前提成立）；垃圾夹已有 7 封历史邮件（项目负责人 前期测试残留）；ui-config {hour:6,day:2,from:274}。
- 行为实测工具：`core\.tools\w27-cdp.mjs`（eval/click/key trusted 输入）+ 本波新增 `w32-dblclick.mjs`（CDP clickCount=2 合成真双击）+ 门面 invoke（list_folders/list_messages/move_message/import_emls）+ PrintWindow 截图（正文区裁切打码）。

## 2. 十三项对照总表（行为实测证据 = <DATA_DIR>\evidence-w32\）

| # | 项 | 状态 | 项目负责人 副本复现 → 根因 → 修复 → 实测 |
|---|---|---|---|
| ① | 阅读窗宽度统一 | ✅ | 基线实测：html-offer 条满宽 999px；meta 头部条 903、banner 951、iframe 951（水平 margin/padding 内缩不齐）。修复：`meta-grid margin→0`（style.css 上移合并，head 内 padding 用负 margin 抵消的方案改为 head padding 归零+盒内 padding 保留——最终落点 meta margin 0/banner margin 0/iframe-wrap 横向 padding 0）。实测（debug 包+红字测试邮件打开态）：**meta=banner=iframe=999px=reader=html基准** 四盒边缘对齐（w32-09 截图） |
| ② | 列宽拖拽无限制 | ✅ | 基线复现：分隔线2 拖左 60px 实际**反向右移 11px**（「拖左减宽」映射让线背离光标逃逸）+ 旧 colMax 硬上限域；项目负责人「三条分隔线都无法往左拖」真身。修复：`dragBoundary` 改**由鼠标位置反解列宽**（线恒在光标下：from=x-15 / time=paneR-size-15-x / size=paneR-5-x），`colMax` 整体移除，仅保留最小可读 140/72/56；`fitCol` 适宽上限钳制同步移除；store ui-config 载入上限校验同步移除（仅下限+有限数）。实测：线2 1093→985（拖左 120 跟随 −124）、线3 1187→1123（跟随）、线1 570→921（+351 无上限跟随）三线双向恒跟手 |
| ③ | 错误弹窗居中于主窗 | ✅（复现实证零改动） | 项目负责人 副本复现（333 删除报错弹窗）：`.errdlg` 几何中心 **(640,450) == 主窗视口中心 (640,450)**，截图目检居中（w32-03）。真身：HTML modal `position:fixed inset:0` 本就相对主窗视口居中；项目负责人 所见「屏幕正中」=窗最大化时窗心=屏心。本轮以几何断言+截图留证达标，弹窗实现零改动 |
| ④ | HTML 视图字体颜色丢失 | ✅ | 根因：`sanitize_html` 的 `tag_attributes` 整体替换语义只放行 img/a 白名单属性，**style 属性全剥**（项目负责人 红字测试邮件无颜色真身）。修复（core jmail-mail）：`style` 入 `generic_attributes` 白名单 + `attribute_filter` **声明级净化**——白名单 color/background-color/font-weight/font-style/font-size/font-family/text-align/text-decoration/line-height/text-transform，值黑名单（url(/expression/javascript:/@import/behavior/-moz-binding/attr(/image-set(/element(/position）整条丢弃；全非法→style 属性整体移除。测试：新增 r100w32 三用例（保留色/弃危险/全弃删属性）全绿。实测（项目负责人 真实邮件 id=19/20/21/26 新旧对照）：**safeHtml 1040→1640B，style=true、color=true**；HTML 视图 srcDoc 含 `color: rgb(96,165,250)` 等原色（w32-04） |
| ⑤ | 删夹 NONEXISTENT 幂等 | ✅ | 项目负责人 副本复现（333 删除）：弹「操作失败」+技术详情 **`DELETE 被拒: [NONEXISTENT] Folder not exist!`**（远端无此夹，远端先行失败 → 本地级联不执行 → 报错）。修复（core jmail-protocol `delete_folder`）：被拒文本含 NONEXISTENT/not exist/doesn't exist/does not exist/no such mailbox/no such folder → **视为删除成功（幂等语义）**返回 Ok，api 层继续本地事务级联+blob 清理。实测（debug 包）：右键 333→删除文件夹→确认 → **hasErr=false + 333 从侧栏消失**（本地级联完成），无任何弹错 |
| ⑥ | 右键菜单排序 | ✅ | 基线序：全部已读/重命名/删除文件夹/新建子文件夹/全部未读(仅子夹)/导入。修复（Sidebar.tsx）：**全部未读紧跟全部已读（且全部文件夹可用——默认夹也显示，取代 R-099⑨ 子夹判定口径）**；删除文件夹移到新建子文件夹之后；重命名保持在导入邮件之上。实测：333（自定义夹）菜单=[全部已读,全部未读,重命名,新建子文件夹,删除文件夹,导入邮件]；收件箱（默认夹）=[全部已读,**全部未读**,重命名,删除文件夹,导入邮件]（w32-06 截图） |
| ⑦ | 标记垃圾误报错 | ✅ | 复现+三层根因：①core `move_message` COPY 成功后的 \Deleted/EXPUNGE/本地迁移任一失败**整报错误**（邮件实际已转移 =「成功误报错」真身）；②右键垃圾链路取 `th.lastMessageId` 会**跨夹错移**（thread「来自qq.com的退信」收件箱/垃圾夹双副本，项目负责人 实测点收件箱行实动垃圾夹副本→QQ 拒 COPY）——W31⑩ 只修了 trash 夹，一般夹仍犯；③QQ 侧对已清邮件返回 `[NONEXISTENT] Mails not exist` 被整报。修复：core ①COPY=转移实质完成点，之后清理步骤尽力而为（失败 stderr 记录不反转结果）+本地迁移失败同样静默（同步收敛）；②**「所见即所移」推广到全部夹**（当前夹内 subject 等值定位该 thread 消息，无命中回落 lastMessageId）；③**目标夹新 UID 回写**（COPY 后经目标夹 UIDNEXT-1 推定，dao 新增 `set_message_uid`——不回写则后续取消垃圾/再转移按旧 uid 寻址必被 QQ 拒）；UI 侧 unjunk 方向禁用 DELETED 软删降级（跨夹移动不可降级，失败按具体失败点明示）。实测：收件箱右键标记垃圾→**hasErr=false + 邮件实际入垃圾夹 + 原夹消失**（真实 QQ COPY 成功）；unjunk 部分成功场景失败邮件明示 QQ 原文拒绝（只提示具体失败点） |
| ⑧ | 垃圾夹内右键「取消标记垃圾」 | ✅ | 基线：垃圾夹行右键显示「🚫 标记垃圾」（方向错误）。修复：ThreadList 菜单状态条件（curFolder.specialUse==='junk' → 「↩ 取消标记垃圾」→ `setJunkAsk("unjunk", threadId)`）+ App 补 unjunk 确认框（原只有 junk 方向）+ store `junkAskThreadId` 透传（确认框作用于右键所指行而非当前打开件）+ i18n 三语 unjunk 键组。实测：垃圾夹行右键→「↩ 取消标记垃圾」→确认框「将该邮件标记为非垃圾并移回收件箱」→确定 → **hasErr=false + 30/34 移回收件箱**（真实 QQ junk→inbox COPY）；余 5 封为 QQ 服务端已清的僵尸行按具体失败点明示（⑦ 语义，见 §6 边界） |
| ⑨ | HTML 版式条移位 | ✅ | 修复（ReaderPane.tsx）：`.html-offer`/`.htmlon-note` 两个独立整条**移除**，「此邮件含 HTML 版式 + 显示 HTML 邮件」（纯文本态）与「🛡 已显示 + 返回纯文本」（HTML 态）改为 `.actions-html-slot` **转发按钮右侧居中**行内件（flex:1 居中，高度省一行）。实测：打开 HTML 邮件 → slot 内联于回复/转发右侧（slotText=「此邮件含 HTML 版式显示 HTML 邮件」），正文区原两条不再渲染，阅读区整体上移一行（w32-09 截图） |
| ⑩ | 邮件列表下一层底色改最底暗黑色 | ✅ | 修复：tokens.ts 注入 `--c-bg-deep = tokens.color.dark.bg`（#111827，tokens 同源值零新色值，双主题恒定）；styles.css `.threadlist background: var(--c-bg-deep)` + 行本体显式 `var(--c-surface)`（hover/选中/w29 边线三处选择器补 `.threadlist` 前缀对齐特异性防吞）。实测 computed：**threadlist bg=rgb(17,24,39)=#111827、行 bg=rgb(255,255,255)**（白行浮于最底暗黑层；空区/行间透出暗黑）（w32-10 截图） |
| ⑪ | 在线升级卡重排 + 定时竞态 | ✅ | 基线：按钮+勾选同排、「（每 1 小时复查）」挂勾选文案、「当前每 {54} 小时复查一次」坏插值（双花括号模板）；**竞态**：effect [autoUpdate, intervalH] 每次 intervalH 变化（编辑复查时长失焦）/每次进出设置页都重置 3s 首查定时器 → 按钮多次自动切「正在检查更新…」。修复：①三块分隔排列（检查更新 / 启动时自动检查更新 / 复查间隔 各占一行）；②「（每 1 小时复查）」与坏提示整体移除（i18n zh/zh-TW/en 同步）；③小时输入非 0/6/12 提交弹提示「小时只能输入 6 或 12（0 = 不启用）」并归零（新增 updater.hourOnly）；④竞态根治：`checkingRef` 互斥（手动/定时/重复触发不并发）+ `lastCheckAt` localStorage 落盘（每次检查完成落时间戳）+ 复查计时锚定「上次检查时刻+间隔」（intervalH 变化只重排不立即触发；从未检查或已到期才 3s 首查）。实测：升级卡 DOM=[检查更新][启动时自动检查更新][复查间隔 五输入] 三行、无「每 1 小时」无坏提示；**输入 5 → toast「小时只能输入 6 或 12（0 = 不启用）」+ 值归 0**；往返设置页 8.5s/21 采样监听 **checkingFlips=0**（按钮不再自动翻转）（w32-11 截图） |
| ⑫ | 假开关改真 toggle + 标签页 sticky | ✅ | 基线：高级 Tab「阅读后立即标为已读」右侧是纯字符 `<span class="kv">开</span>`（非控件）。修复：store 新增 `markReadOnOpen`（默认 true，ui-config 持久化载入/落盘）+ `setMarkReadOnOpen`；`openThread` OFF 时**跳过 readSet 清除与 SEEN 落库**（打开阅读不置已读）；SettingsView 渲染真 `button.switch[role=switch]`（tokens 驱动 .switch/.knob CSS，aria-checked）；`.settings-tabs` sticky（top:0 + 底色 + z-index，滚过卡片不透底）。实测：开关元素 aria-checked=true→点击→false→**ui-config markReadOnOpen=false 落盘**；OFF 态打开未读退信 → **stillUnread=true**（不自动置已读）；恢复 ON 正常；滚动 800px 时 tabs 钉在容器顶（cardTop=-632 vs tabsTop=81）+ 截图目检（w32-12） |
| ⑬ | 双击弹独立阅读窗（项目协调 追加） | ✅ | 全新功能。实现（择优报告）：**Tauri WebviewWindow 新窗**（Rust `open_reader_window` 命令创建，label 固定 `reader-win`，URL `index.html#win=reader&mid=N` 复用主前端 bundle——main.tsx 按 hash 路由渲染新 `ReaderWindow.tsx`，同一净化/拦截链 safeDocPrefix/withLinkIntercept/rewriteAnchorHref 零分叉）；**单窗复用语义**（已开则 Rust `app.emit("reader-win-load")` 广播换载+聚焦——每封邮件一窗的 Tauri label 唯一性/窗口爆炸/竞态权衡后取复用）；**联动走 Rust 广播通道**（子窗回复/转发 → `reader_emit` 命令 → `Emitter::emit` 广播 → 主窗监听开撰写预填；子窗标记/转移/删除 → api 直调 + `jmail-reader-changed` 广播 → 主窗 loadThreads 刷新——JS 跨窗 emit 在 v2 target 语义下投递不稳，统一收口 Rust 命令，与 sync-event 同通道）；**尺寸记忆** = localStorage `jmail.readerWin.rect`（跨窗共享，域钳制，建窗参数传入+子窗 resize 去抖回写；不并入 ui-config 避免双窗整份覆写竞态）；子窗 data_directory 同主窗（D-07）+ CDP 钩子一致；capabilities 补 "reader-win"。实测全链：双击列表行（CDP clickCount=2 合成真双击）→ **独立窗弹出**（CDP 新 target `#win=reader&mid=25`，主题/头部 4 行/回复/转发/标记/星标/删除/转移到/附件下载全渲染）；再双击另一封 → Rust 日志「已存在→广播换载」+ 子窗探针 lastLoad=33 + **主题切换**；子窗回复 → 主窗探针 lastCompose + **composeOpen=true（预填打开）**；子窗加星标 → **主窗列表该行 ★ 图标即时出现**（联动刷新实证）；Win32 调窗 1050x760 → localStorage rect={1034,721} 落盘；关子窗 → CDP target 消失 + 主窗存活不受影响 |

## 3. 验收门禁（全部真实执行）

| 门禁 | 结果 |
|---|---|
| core 全量测试 | ✅ `cargo test --workspace` 40 套件全 `0 failed`（含新增 r100w32 净化白名单 3 用例） |
| tsc | ✅ `tsc --noEmit` 零错误 |
| vite build | ✅ 每轮构建绿（main 271.7KB gzip 78.39KB 终态） |
| cargo check（壳） | ✅ 零 error |
| debug 实测包 | ✅ cargo build ×5 轮（逐项行为实测裁判包，项目负责人 副本数据面） |
| 13 项行为实测 | ✅ 全 PASS（§2 逐项证据；trusted 键鼠/真双击合成/门面 invoke/DOM+computed 断言/截图） |
| 终版出包 | ✅ `node tauri.js build`（CI=true + Strawberry perl env 配方 W26 口径）BUILD_EXIT=0 · 构建日志 0 error |

## 4. 终版与部署

- 产物：`windows/src-tauri/target/release/Jmail.exe` · **21,041,152 B（20.06MB ≤25MB 门禁内）**
- SHA256：`F78B6B1640F80AF8EC7F6AA47492CB04C63D4639AE678ECEF5B190A3B9A9FF4F`
- 双部署：**C:\jmail-demo\Jmail.exe ✅（21,041,152B · SHA 复核一致）**；**P:\ ⚠ 受阻**——P:\Jmail.exe 被 项目负责人 真实运行实例锁定（PID 22916，1:01:19 启动、无 --data-dir 参数 = 项目负责人 真库活实例，按「项目负责人 真实实例零触碰」红线不强行终止）。**项目负责人 关闭 Jmail 后一行补齐**：
  `Copy-Item B:\...\Jmail\windows\src-tauri\target\release\Jmail.exe 'P:\Program Files (x86)\Jmail\Jmail.exe' -Force`
- 清理三步：✅ 测试实例进程清零（jmail-win-bin ×0）+ 本波无中间快照目录需删（data-copy 为持久 项目负责人 副本按配方保留）+ evidence-w32 证据保留（报告引用）

## 5. 证据文件清单（<DATA_DIR>\evidence-w32\）

w32-baseline.png（项目负责人 副本首启态）· w32-06-menu-baseline.png（⑥旧菜单序基线）· w32-03-errdlg-baseline.png（⑤NONEXISTENT 报错原文+③居中基线）· w32-09-htmlover-inline.png（⑨行内条+①四盒同宽+⑩暗黑层）· w32-04-html-color-full.png（④有色正文全窗）· w32-06-default-menu.png（⑥新菜单序）· w32-10-list-deep-bg.png（⑩暗黑底层）· w32-11-updater-card.png / w32-11-updater-card2.png（⑪三块+⑫sticky 视觉）· w32-12-switch-sticky.png（⑫开关页）· w32-stderr.log（⑬ Rust 换载广播日志）· w32-red-test.eml.b64.json / import-red.js（④测试输入）· w32-release-build.log（终版构建日志）

## 6. 遗留与边界（如实记录）

1. **⑧/⑦ 僵尸邮件明示拒绝**：垃圾夹 5 封（24/26/28/29/31/33/35 中滞留者）为**旧版遗留 stale-uid 行 + QQ 服务端已自动清理**（QQ junk 目录超期清空）——远端 COPY 必被 `[NONEXISTENT] Mails not exist` 拒，UI 按「具体失败点」明示原文。新版标记垃圾的邮件已带目标夹 UID 回写，取消垃圾链路自洽。
2. **③ 零改动达标**：错误弹窗几何上早已居中于主窗（复现实测 (640,450)==窗心）；若 项目负责人 复测仍见「屏幕中央」，请提供当时窗位与弹窗位截图深挖（现无法从代码面构造「屏幕居中」路径——HTML modal 不可能逃出视口）。
3. **⑬ 择优说明**：单窗复用（非每封一窗）——label 唯一性/窗口爆炸/竞态权衡；联动走 Rust 广播（JS 跨窗 emit 在 v2 不稳——实测数据支撑）；尺寸记忆用 localStorage（避免 ui-config 双窗整份覆写竞态）。
4. **导入 EML 无 HTML 部件**（W12 边界沿用）：insert_imported_eml 仅存 body_text——④ 的实测改用 项目负责人 真实 IMAP 邮件新旧对照（更有说服力）。本波经 import_emls 注入的 1 封测试邮件会在该副本下次同步时 APPEND 上行（sync_op 回放语义；项目负责人 真库不受影响）。
5. **测试副本状态变化**（项目负责人 复测知悉）：333 已删除（⑤ 修复实测）；垃圾夹 30/34 已移回收件箱；1 封「过滤规则jmail收邮件测试」加了星标（⑬ 联动实测）；W32 颜色测试邮件在收件箱（本地行+远端 APPEND 副本）；复查时长 hour=6→0（⑪ 小时校验实测）。
6. **探针基建**：主窗 `window.__jmailEventProbe` / 子窗 `__jmailReaderWinProbe`（事件注册/收发诊断全局量，体积极小保留——后续波可用）。
7. core 仅最小侵入：jmail-mail lib.rs（④净化白名单+3 测试）、jmail-protocol imap.rs（⑤幂等删除）、jmail-api lib.rs（⑦MOVE 静默+UID 回写）、jmail-store dao.rs（set_message_uid）；其余全在 windows/ 文件域 + core/.tools（w32-dblclick.mjs 测试工具）。

## 7. 遵循声明

项目负责人 真实实例/真实库零写入（全部取证/实测在 <DATA_DIR>\data-copy 副本 + 隔离实例；真实远端交互=QQ IMAP COPY/EXPUNGE/APPEND 均发生在**副本实例**连接的 项目负责人 测试账户内——与 W31 口径一致，项目负责人 账户即测试账户）；进程 22916（项目负责人 真实实例，无 --data-dir 参数）全程未触碰；需求池零触碰（禁外泄禁入库）；禁 git commit/push；UI 数值沿用 tokens/DESIGN.md 既有变量（--c-bg-deep 取 tokens.dark.bg 同源值，零新色值）；清理三步纳入交付 checklist（§4 回填）。

——报告完（v1.0 · 2026-12-07 · m1w32-fix；12 项实修 PASS + ③零改动达标 + ⑬新功能全链 PASS）
