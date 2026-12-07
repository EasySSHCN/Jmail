# M1-W14 复测 10 项修复 + Foxmail 对标 + m1w19 双缺陷 + R-057 列式表格（m1-w14-report）

> 版本 v1.2 · 2026-12-05 · 执行档（GLM-5.3-Flash 子代理 m1w10-fix · W14 波）· 权威服从：AGENTS.md、docs/02 D-01～D-24、docs/07、DESIGN.md/tokens.json + 池内任务书 R-20261204-036/037/038/039/040/041/042/043/044/045/046/047/048/057 + R-20261203-011/020 关联项 + R-20261204-053/054（m1w19 部署实测双缺陷）
> 结论：YG W13 终版复测 15 条反馈归并 10 项 + Foxmail 对标 2 项（工具栏扩充/左栏树形）+ m1w19 部署实测双缺陷（R-053/R-054）+ R-057 列式表格重构全部交付。终版：cargo test --workspace **208/208 全绿**（EXIT=0）、ohos EXIT=0、壳 check/test EXIT=0（11/11）、tsc/npm 零错误、`npx tauri build` **18,357,248B（17.51MB）· SHA256 `4B6B73DDD2B6B1D9B8968EED2EC59B6587F8EAB2329367C9DBD261FA6EED02CC`**、冒烟 ALIVE=True。
> 机密纪律：真实库快照零正文粘贴（模式匹配断言）。

## 0a. v1.2 补记（R-20261204-057 邮件列表真列式表格）

- **重构**：thread-row 由复合卡片布局（l1/l2/l3 flex 三行）改 **CSS Grid 列式**——`[checkbox][发件人 minmax(140, w)][主题 minmax(240, 1fr)][时间 w][大小 w]`；主题列内堆叠主题行+snippet 行（badges/📎 归主题行）；时间/大小列**右对齐**。
- **严格纵对齐**：列头行与数据行**同一 grid-template-columns**（inline style 共用 colTemplate() 产物）。
- **列宽拖拽**：列头发件人/时间/大小格右缘 col-resize 把手（pointer events 实时调整；clamp：from 140~480/time 72~320/size 56~240）；pointerup 记忆 ui-config `threadColWidths`；**双击把手 = 重置默认**（170/110/84）。
- **窄窗降级**：minmax 下限保列最小宽 + `.list-scroll { overflow-x:auto }` + 内容 `min-width:560px`——列不挤压、出横向滚动条（方案：横向滚动，非紧凑模式，报告说明）。
- **虚拟滚动兼容**：行仍绝对定位 + measureElement 动态测量（grid 不改变行盒模型）。
- **暗色适配**：色值全部走既有 tokens 变量（--c-text-secondary 等），零新硬编码。

## 0. v1.1 补记（m1w19 部署实测双缺陷）

### R-053（P0）EML 导入全量失败
- **根因**：insert_imported_eml 手写 INSERT 缺 thread_id 列——`thread_id INTEGER NOT NULL`（V1 DDL 即有，非 W13 v3 加严——归因修正）→ 约束必败全量失败。
- **修复**：重写为走 **insert_message 统一入口**（NewMessage 投影：thread_for 会话归并/derive_snippet/fts_tokens 全自动派生；导入即已读 SEEN；received_at 保留 EML Date 头）——与同步落库同链，杜绝旁路 SQL 二次漂移。重复导入走 DedupFlagsUpdated 去重路径。
- **测试**：r053w14_eml_import_creates_thread_and_message（store 层：自制 RFC822 → thread_id>0 核心断言 + list_threads 可见 + snippet 派生 + 重复导入不崩）。

### R-054（P0）暗色纯文本正文不可见
- **根因**：壳侧 text_to_safe_html 内联 `<style>body{...color:#1f2937...}` **在 前端注入 `html,body{color:#e5e7eb}` 之后解析**——同特异性后者胜，暗色注入被覆盖回深字 → 暗底深字不可见（亮色 #1f2937 恰可读故浅色正常）。
- **修复**：壳侧 style **移除硬编码 color/background**（保留字体/字号/边距/行距）——前端 themeStyleFor 注入成为唯一颜色源（tokens 驱动亮暗双态，红线 4「壳侧零硬编码色值」正解落地）。
- **回归矩阵**：HTML 视图（safeDocPrefix 注入）+ 纯文本视图（withLinkIntercept 注入）× 亮/暗 全链由 tokens 单源驱动；浅色默认黑字不受影响（无声明 → Chromium 默认 + 注入 #1f2937 同值）。

### 合并终版
**18,357,248B（17.51MB）· SHA256 `AEFFBE71162D2650004C541547A3FA66204BBD34ABBA72F6CEEDDBE6FC481D7E`**（BUILD_EXIT=0，冒烟 ALIVE=True）；core **208/208**（+r053w14）、壳 11/11、ohos EXIT=0。

## 1. 十二项对照总表

| # | 需求 | 状态 | 修复/落点 |
|---|---|---|---|
| 1 | **R-036 文件夹过滤未生效（P0）** | ✅ | core list_threads/count_threads 增 folder_id 参数（EXISTS 子查询 thread 含该夹邮件；None=账号全量）→门面→壳→client→store.loadThreads 按 selectedFolderId 组装；账号行=全量（selectedFolderId 恒 null，撤销 W12 INBOX 锚定）；store 测试 r013w11 扩双夹过滤断言 |
| 2 | **R-037 CSS 泄漏三轮根治（P0）** | ✅ | lead 实证注入采纳：①has_denied_blocks 检测扩展（粘连形态 `:root`/`a:link`/`a:hover`/`text-decoration:`/`background-color:` 等 13 特征）；②**strip_css_decl_blocks 连选择器段整体删除**（`:rootbody,a:link` 粘连实证——块删后选择器名残字，truncate 吞选择器段）；③**migrate_css_residue 一次性清洗回写**（meta 锁 css_residue=v1 幂等，门面启动迁移链挂载）+ repair_legacy_snippets CSS 兜底（snippet 从清洗后 body_text 重派生并回写）；④测试 r037w14（粘连 fixture→零残留+幂等） |
| 3 | **R-038 多选 Shift/Ctrl 无效（P0）** | ✅ | 断点 = ThreadRowView onClick 按 multiMode 二选一绑定——multiMode=false 时 onClick=onOpen，首条 Ctrl/Shift 永远落到打开分支（多选永不可进入）。修复：onClick 恒绑 rowClick 统一分派（Ctrl=toggle/Shift=区间/plain=清多选并打开），分派语义内部化 |
| 4 | **R-039 暗色正文（走读确认）** | ✅ | safeDocPrefix/themeStyleFor 暗色分支 tokens 驱动核实（c.text=#e5e7eb/bg transparent，注入顺序后于文档自身样式）；#310 白屏根因已在 W13 hooks 前移修复覆盖（本次事故恢复版 hooks 全部前置于条件 return，逐分支 11=11=11 清点一致）；待 YG 复测确认 |
| 5 | **R-040 进度小窗四缺陷** | ✅ | ①**根因 = capability `"windows":["main"]` 未含子窗**——syncwin/splash 全部 invoke/window API 被拒（最小化/取消/关闭链全断）；windows 列表补 syncwin/splash 后全通；②主题联动：子窗读 localStorage jmail.theme + storage 事件 + 主窗 setTheme emit sync-theme 双通道；③overflow hidden + box-sizing（滚动条消除）；④取消即时反馈「取消中…」（disabled 态）+ 已拉取计数改 MessageFetched 事件逐条驱动（不依赖 detail 解析） |
| 6 | **R-041 bottom 附件区溢出** | ✅ | `.main-bottom .reader-wrap .reader { overflow-y: auto }`（固定高 reader 内容纵向滚动；右侧模式 flex:1 不受影响） |
| 7 | **R-042 列表右键菜单点外不消失** | ✅ | ThreadContextMenu 关闭通道改 **document capture 阶段** pointerdown/click/wheel/scroll/contextmenu 五通道（菜单自身命中 ref.contains 放行）+ Esc；原 window 冒泡 click 被行 onClick 分派吞掉 |
| 8 | **R-043 列名行 → R-057 真列式表格（v1.2 重构）** | ✅ | thread-row 改 CSS Grid 列式（checkbox/发件人/主题 1fr/时间/大小；主题+snippet 堆叠归主题列）；列头行同模板严格纵对齐；列边界 col-resize 把手实时调宽（clamp）+ 双击重置；threadColWidths ui-config 记忆；时间/大小右对齐；窄窗降级 = minmax 下限+横向滚动；虚拟滚动兼容 |
| 8a | **R-20261204-057 真列式表格 + 拖拽调宽 + 记忆（v1.2）** | ✅ | 同上（R-043 的真化延伸：R-043 视觉列头 → R-057 真列式） |
| 9 | **R-044 搜索增强** | ✅* | 多词 AND（compile 已有确认）；全字段：FTS 六列已含主题/发件人/收件人/正文（build_fts_tokens），**附件名命中流并入**（attachment_name_hits：match_expr 反拆词 filename LIKE OR，search/count 双函数 union）；时间/大小语法（>1MB/2026-12）出局 M2（报告 §5 登记） |
| 10 | **R-045 bottom 头部单行压缩** | ✅ | `.main-bottom .meta-grid { flex-direction: row; flex-wrap: wrap; gap: 2px 18px; padding: 4px 12px }` + meta-value 单行省略 + meta-flags 隐藏（右侧模式四行不变） |
| 11 | **R-046 命令面板** | ✅ | CommandPalette 组件（输入过滤/↑↓/Enter/Esc；动作清单：写邮件/收取全部/按账号收取/搜索聚焦/设置/主题切换/布局三模式）；入口 = 顶栏 Ctrl+K 按钮（原占位）——键盘 Ctrl+K 保持搜索聚焦（R-022 定格） |
| 12 | **R-047 左栏文件夹树三缺陷** | ✅ | ①树形：「其他文件夹」父组节点（special_use 无主文件夹聚拢）展开含全部子夹缩进；②默认夹 Foxmail 顺序 inbox→drafts→sent→trash→junk→archive→其他组；③映射中文联动：set_folder_special_use/display_name 参数（dao→门面→壳→client）+ MappingDialog 保存传中文（收件箱/草稿箱/已发送邮件/已删除邮件/垃圾邮件）+ Sidebar 显示层 special_use→SPECIAL_CN 解析优先 |
| 13 | **R-048 工具栏 Foxmail 对标（立即 3 项）** | ✅ | TOOLBAR_POOL 扩 send/print/moveTo（显隐/排序复用）；①发送 = 逐账号 process_outbox(100)；②打印 = 隐藏 iframe 打印视图（头部 meta 表+正文 safeHtml/plainHtml+print()）；③转移 = provider copy_uid+expunge_folder(CLOSE) 新增、门面 move_message（远端先行+同账号校验+本地迁移）、MoveDialog 选目标文件夹；Icon 三枚内联 SVG |
| — | **R-048 待办便签定稿转记（W15 波）** | 📋 | lead 精化已记录：日期分组下拉+右侧新便签输入框回车新增+checkbox 完成态+可切换显示已完成+条目删除；本地 todo 存储（表迁移或 JSON）W15 实现自定报告说明——本波不含 |

## 2. R-037 migration 清洗方案（第三轮根治详解）

三轮失败链：W8 strip_denied_blocks（仅标签）→ W10 投影自愈（仅读取路径 body_text）→ 均未根治。W13 快照实证泄漏面 = **列表 snippet + plain_html 生成链不经过投影**。

本轮四层：
1. **检测扩展**：粘连形态（`:rootbody,a:link`——剥标签产物无 `{` 紧邻）补 13 特征命中；
2. **剥离升级**：strip_css_decl_blocks 连选择器段整体删除（truncate 吞 `j..i` 已 push 段）+ @media 头删除（前版已备）；
3. **一次性回写**：migrate_css_residue（meta css_residue=v1 幂等锁；门面 JmailCore::new 迁移链挂载、失败不阻塞启动）——存量脏行 body_text 回写 + update_message_body 同步重算 snippet/fts；
4. **读取兜底**：get_message 投影自愈（检测扩展后粘连形态命中）+ list_threads repair_legacy_snippets CSS 分支（snippet 重派生+回写）。

测试：r037w14（粘连 fixture → n=1 回写 → 零特征+正文保留+snippet 干净+幂等二次 0 行）。

## 3. hooks 规则自检（R-039/#310 关联）

ReaderPane 事故恢复版（bundle 反编译重建）逐分支清点：useState ×11（含 W15 imgBusy/htmlImgs）+ useEffect ×4 + useCallback ×1 = **16 hooks 全部位于 messageLoading/!mv 两个条件 return 之前**；三分支（loading/空/正常）hooks 数 16=16=16 一致。

## 4. 出局清单（登记路线图）

- R-044 时间/大小搜索语法（>1MB、2026-12、12月3日）：本轮实现附件名+AND+FTS 全字段；时间/大小结构化过滤 M2（search_threads ② 阶段数值过滤位已预留）。
- R-048 W15 三项（附件管理/邮件标签/模板管理）+ 产品决策三项（待办便签已定稿转 W15——交互定稿见池 R-048 上下文补记；企业微信默认不做建议）。
- R-039 暗色正文待 YG 复测确认（本轮走读核实，无代码变更）。

## 5. 验收门禁结果（全部真实执行）

| 门禁 | 结果 |
|---|---|
| ① cargo test --workspace | ✅ **208 passed / 0 failed**（EXIT=0；W13 基线 207 + r053w14 导入回归 1；测试文件 list_threads 签名批量补 None） |
| ② ohos check | ✅ EXIT=0（folder 过滤/统计全链交叉通过） |
| ③ 壳 check + test | ✅ EXIT=0 / 11/11（Strawberry perl env：OPENSSL_SRC_PERL+PATH 配方沿用） |
| ④ npm build + tsc | ✅ 零错误（main 190.77KB gzip 55.86KB） |
| ⑤ npx tauri build | ✅ BUILD_EXIT=0；**18,357,248B（17.51MB）· SHA256 `AEFFBE71162D2650004C541547A3FA66204BBD34ABBA72F6CEEDDBE6FC481D7E`**（W13 基线 17.42MB → +90KB；≤25MB 门禁余量充足） |
| ⑤a 冒烟 | ✅ ALIVE=True（--data-dir tmp 12s 存活→kill→清理） |
| ⑥ 设置页满宽 | ✅（R-011 `max-width:860px` 双清除已落——本轮无回归） |

## 6. 工程坑注记

1. **capability JSON BOM 坑**：WriteAllText UTF8Encoding($true) 写 capabilities/default.json 带 EF BB BF → tauri-build "failed to parse JSON: expected value at line 1 column 1" → 构建失败。**capabilities/*.json 必须无 BOM**（tauri JSON 解析不容 BOM）。已修（重写无 BOM）。
2. **子窗 capability 范围**：`"windows":["main"]` 默认 capability 不覆盖新建子窗——syncwin/splash 全部 invoke（含 core 命令与 window API）静默被拒，呈现为「按钮无效」。新建窗口必须同步补 windows 列表（R-040 根因）。
3. **flex column basis 陷阱**（R-033 延续）：column 容器内 `flex:1 1 auto` 高度由内容决定 → Virtual 测量期零高零渲染；统一 `1 1 0` + min-height:0。
4. **多选绑定断点**：onClick 按 multiMode 二选一绑定的写法使修饰键点击在 multiMode=false 时落入打开分支——事件分派必须统一入口内部分派。

## 7. 复测要点

0a. **R-057 列式表格（v1.2 复测）**：四列纵对齐（列头/数据行同模板）；发件人/时间/大小列边界拖拽实时调宽、重启记忆；双击把手重置默认（170/110/84）；时间/大小右对齐；主题列含 subject+snippet+badge+📎 堆叠；窄窗缩放出横向滚动不挤压；虚拟滚动翻页不串行；暗色适配。

1. **文件夹过滤**：点 INBOX/已发送/其他子夹 → 列表与计数按夹切换；账号行 → 全量。
2. **CSS 泄漏第三轮复测**：亮/暗两态打开 NamePool 同构邮件 → 纯文本零 CSS（含 `:rootbody` 粘连形态）；列表 snippet 零 CSS；重启后（迁移回写）列表直接干净。
3. **多选**：Ctrl 累加/Shift 区间/已选操作条/批量删除全链。
4. **进度小窗**：收取实时推进（文件夹名+已拉取数）；最小化/取消/关闭全通；底色随主题切换。
5. **bottom 模式**：列表满宽可滚、头部单行、附件区不溢出（分页可见）。
6. **列头行**：四列名显示与行分隔。
7. **搜索**：`域名 jmail` AND；按发件人/附件名命中。
8. **右键菜单**：点外即关（含滚轮/滚动/右键他处）。
9. **命令面板**：Ctrl+K 按钮 → 过滤/键盘导航/动作执行。
10. **左栏树形**：Foxmail 顺序+其他文件夹组展开缩进+映射中文显示。
11. **工具栏新三项**：发送（outbox 处理）/打印（打印视图含头部）/转移（选夹→远端+本地迁移）。
12. **版本徽章**：LOGO→Jmail→[v0.1.0] pill 亮暗联动。

## 8. 遵循声明

选型权威未推翻（Tauri2 capability/imap COPY|CLOSE/MOVE 为协议标准命令）；架构红线未破；UniFFI 绑定已再生成（BIND_EXIT=0；kt 佐证：`listThreads(accountId, folderId?, offset, limit)`/`listThreadsCount(…folderId?)`/`cancelSync`/`moveMessage` 全部在 jmail_api.kt）；迁移 v4 未新增（css_residue 走 meta 锁函数式迁移，user_version 保持 3）；禁 pwsh 改中文源码；禁 git commit/push；文件域不变。

——报告完（v1.3 · 2026-12-05 · m1w10-fix；**含 R-053/R-054/R-057/R-070/R-071 终版 exe 17.53MB · SHA256 `0A4C05FE…81EFD`** · core 224/224 + 壳 11/11 测试绿）

---

## 12. v1.3 补记（R-20261204-070 列分隔线重做 + R-20261204-071 bottom 正文保底 + m1w21 分组依据核对）

### R-070（列宽拖拽彻底重做）
- **三条列分隔线**（全高可拖，绝对定位于 .threadlist top0→bottom0，hover 品牌高亮 30%）：
  - ①发件人|主题分界（left = check+gap+from+5）——拖动调发件人列宽；
  - ②主题|时间分界（right = size+gap+time+5）——拖动调时间列宽（主题 1fr 反向补偿，单向调整模式）；
  - ③时间|大小分界（right = size+5）——拖动调大小列宽。
- **双击分隔线 = 对应列内容适宽**（fitCol canvas measureText 当前页数据 max+30 padding；分隔线1→from、分隔线2→time、分隔线3→size）——替代 R-058 双击重置默认（os error 2 已随 R-040 capability BOM 修复消失）。
- 旧 R-058 列头格把手方案全部移除（colHandles/L-058 把手 JSX 清算）。
- 列宽记忆保持（ui-config threadColWidths，init 合法值域钳制 140~480/72~320/56~240）。
- **模式说明**：分隔线2/3 拖动 = 单向调整右侧 fixed 列（主题 1fr 自动吸收）；分隔线1 拖动 = 发件人列单向调整（主题 1fr 吸收）——总宽守恒由主题列弹性实现。

### R-071（bottom 正文保底 + 附件区压缩）
- `.main-bottom .reader .iframe-wrap { min-height:72px; flex:1 1 72px }`——正文 ≥3 行保底（24 附件不再挤没）。
- `.main-bottom .att-list { max-height:110px }`——附件列表压缩滚动（216→110）。
- 拖拽调高下限 180→**240**（App.tsx ReaderResizer bottom 分支 + store readerHeight 钳制 240~720 同步）。

### m1w21 分组依据核对结论（R-069 对齐）
- **自查通过，前端零改动**：Sidebar 默认五夹识别 = **special_use 字段驱动**（`SPECIAL_ORDER.map(su => folders.find(f => f.specialUse === su))`），非 remote_name 名单——与 m1w21 core 修复（upsert COALESCE 保留 special_use 绑定 + repair 重建）完全对齐。
- 映射中文显示 = display_name 落库（MappingDialog 保存联动）+ special_use→SPECIAL_CN 中文表双保险；repair 重建的权威中文 display_name（收件箱/草稿箱/已发送邮件/已删除邮件/垃圾邮件）与前端 SPECIAL_CN 表逐项一致。
- 「其他文件夹」组头识别用 remote_name/display_name 命中组名——该组为**自定义夹聚合**（非默认夹），不受 R-069 默认夹修复影响。

### 合并终版（v1.3）
**18,382,848B（17.53MB）· SHA256 `0A4C05FEA72F2EABB6595E1E1DD8680D10B95CE4220AAE7E3353B41947C81EFD`**（BUILD_EXIT=0，冒烟 ALIVE=True）；tsc/npm 零错误；core 回归含并行代理交付 224 passed EXIT=0。