# M1-W11 界面特性五任务（m1-w11-report）

> 版本 v1.3 · 2026-12-04 · 执行档（GLM-5.3-Flash 子代理 m1w10-fix · W11 追加波）· 权威服从：AGENTS.md、docs/02 D-01～D-24、DESIGN.md/tokens.json、R-20261204-009/010/011/012/013/014
> **v1.3 修订（W11 包复测返工 R-20261204-014，布局状态机双缺陷修复）**：
> - **缺陷 A（底部模式列表未满宽）**：根因 = W2 遗产 CSS `.threadlist { width/min-width: var(--sp-thread-list-width) }` 固定宽——column 模式下列表不满宽右侧空白。修复 = `.main-area .threadlist { flex: 1 1 auto; width: auto; min-width: 0 }`（列表自适应占余宽：row 模式随内容区调宽伸缩、bottom 模式横向满宽）。
> - **缺陷 B①（把手错放右缘）**：ReaderResizer 原在 wrap 内末尾（内容区右缘）——移至 wrap 首位（列表与内容区之间）；resizer-v 边框改 border-right（贴内容区一侧）。resizer-h（底部上缘条）absolute 定位不受顺序影响。
> - **缺陷 B②（内容区右侧空白）**：同根因——threadlist 固定宽 + wrap 固定 460 = 总宽 < 容器 → 右侧空隙。threadlist flex:1 自适应后：row 模式 = sidebar + 列表(余宽) + 把手 + 内容区(readerWidth) 贴右缘零空白；`.reader-wrap .reader` 补 `width: auto` 防百分比残留。
> - 终版：cargo test --workspace **194/194 全绿**（TEST_EXIT=0）、tsc 零错误、`npx tauri build` **17,774,080B（16.95MB）· SHA256 `7CE112B993AEB0DC51BA09027D08E1F70D662DFB0B0195258B07367EE77A0B05`**（BUILD_EXIT=0；与 v1.0 同体积、不同哈希 = 纯 CSS/JSX 顺序修正）。
> 结论：五任务全闭环——**R-009 附件批量选择与批量下载**（≥2 显示全选框+批量下载；选目录一次+重名加序号+进度 x/N）、**R-010 列表多选+批量删除**（Ctrl 点选/Shift 区间；确认框 N 封软删；多选态内容区自动缩回+右缘边缘条展开）、**R-011 左栏改造**（右缘缩放边条拖拽调宽记忆+点击收起；移除聚合收件箱；账号行手风琴默认首账号展开）、**R-012 布局三模式**（设置→外观单选即时生效记忆；右侧左缘拖宽/底部上缘拖高+点击收起；与多选缩回共用布局状态机）、**R-013 列表本体完整分页**（默认 20 封，20/50/100 记忆；开发环境 三要素；core 新增 count 用例 ×2）。
> **布局状态机（R-010/R-012 统一设计）**：生效渲染 = `multiSelectedIds.length > 0 ? hidden : (readerLayout === 'list' || readerCollapsed) ? hidden : right|bottom`——多选缩回是隐藏态的触发之一，边缘条点击展开时多选态清多选、收起态清 collapsed；宽度/高度/收起态/布局模式全部 ui-config.json 记忆。

## 1. 五任务对照总表

| # | 需求 | 状态 | 落点 |
|---|---|---|---|
| 1 | **R-20261204-009** 附件批量选择与批量下载 | ✅ | ReaderPane（全选框 indeterminate/行选择框/批量按钮/进度 x/N）+ 壳侧 `directory_pick_path`（rfd pick_folder）+ `resolve_unique_path`（重名 stem-1.ext… 实况探测）+ client ×2 |
| 2 | **R-20261204-010** 列表多选+批量删除+多选缩回 | ✅ | ThreadList（Ctrl/Shift/plain 语义+multi-checked 高亮+操作条）+ Toolbar delete 多选分支 + ConfirmDialog（通用确认框）+ store.batchDeleteSelected（循环既有 set_message_flags 软删 sync_op）+ App 布局状态机 |
| 3 | **R-20261204-011** 左栏改造 | ✅ | Sidebar 重写（手风琴 expandedAccountId 默认首账号/聚合收件箱移除/右缘 sidebar-handle 拖拽 160~480 记忆+点击收起记忆） |
| 4 | **R-20261204-012** 布局三模式 | ✅ | SettingsView 外观单选（bottom/right/list 即时生效记忆）+ App main-area/main-bottom 容器 + ReaderResizer（右侧左缘拖宽 320~900/底部上缘拖高 180~720 + 点击收起）+ ReaderEdge 隐藏态边缘条 |
| 5 | **R-20261204-013** 列表本体完整分页 | ✅ | store 分页语义（threadPage/threadPerPage/threadsTotal 替换触底增量加载）+ PagerBar 共享组件（附件分页同源复用）+ core `count_threads`/`count_search_threads` + 门面/壳/client 全链 |

## 2. 实现取舍说明（项目协调 提示项逐条）

1. **批量删除 = 循环既有 set_message_flags**（选择说明）：单封口径已含 sync_op 入队与本地即时；本轮列表规模（单文件夹 < 数百封）逐封 await 足够（<1s 量级），core 批量用例不引入（避免门面面扩大；若未来万封级需求再加 `set_messages_flags` 批量用例）。部分失败计数 → toast「部分删除失败」诚实口径。
2. **批量下载 = 选目录逐个保存**（zip 备选未采用）：逐个落盘保留原始文件名、可单独打开/转发；完全复用既有 `download_attachment` 链（含 blob 直读/联网提取）零新 core 面；重名经壳侧 `resolve_unique_path` 基于文件系统实况递增（前一附件落盘后下一附件探测自然 -1/-2 递增）。zip 打包需新 core 归档面且失去单独文件语义——不采。
3. **虚拟滚动与分页取舍**（R-013）：**保留 TanStack Virtual**——每页 20/50/100 封有限集下虚拟滚动仍消除长列表 DOM 压力（100 封 × 复杂行 = 百级 DOM 节点节省），且改造零侵入（数据源换当前页，虚拟器无感）；纯分页直渲的收益仅是移除依赖，不值得回归风险。分页语义替换触底增量加载（两者互斥）。
4. **多选跨页行为**（R-013 协同口径）：**翻页清空多选集**（`setThreadPage`/`setThreadPerPage` 内 `multiSelectedIds: []`）——跨页 Shift 区间依赖同页索引，跨页保留易产生隐性误删；每页条数切换同样清空（视图语义重置）。
5. **搜索计数口径**：`count_search_threads` 与 search_threads 同构（FTS 命中上限 5000 + 会话去重 + 账户过滤）——搜索分页总数上限 5000（防失控保护，列表页数以 5000 封顶）。

## 3. 布局状态机设计说明

```
store 状态（全部 ui-config.json 记忆，init 合法值域校验）：
  readerLayout:   'right'(默认) | 'bottom' | 'list'
  readerCollapsed: boolean（边缘条/缩放条收起）
  readerWidth:  number（右侧模式内容区宽度，320~900，默认 460）
  readerHeight: number（底部模式内容区高度，180~720，默认 300）
  sidebarWidth: number（左栏宽度，160~480，默认 232）
  sidebarCollapsed: boolean（左栏收起）
  multiSelectedIds: number[]（多选集，会话态不持久化）

生效渲染（App.tsx 派生）：
  readerShown = !multiMode && layout !== 'list' && !readerCollapsed
  edgeShown   = multiMode || (layout !== 'list' && readerCollapsed)
  方向        = layout === 'bottom' ? column : row

边缘条语义（ReaderEdge 点击）：
  多选态 → clearMultiSelect()（展开回阅读窗）
  收起态 → readerCollapsed=false
缩放条语义（ReaderResizer）：
  拖拽（>3px）→ readerWidth/readerHeight clamp 更新 + mouseup 落盘
  单击 → readerCollapsed=true + 落盘
```

## 4. 验收门禁结果（全部真实执行）

| 门禁 | 命令 | 结果 |
|---|---|---|
| ① workspace 回归 | `cargo test --workspace` | ✅ **194/194 全绿（TEST_EXIT=0）** = W10 基线 193 + r013w11_count_threads_and_search 1（jmail-store 24→25） |
| ② ohos 交叉 | `cargo check --target aarch64-unknown-linux-ohos -p jmail-api -p jmail-model`（W7 全配方） | ✅ EXIT=0（count 用例 ×2 交叉编译通过） |
| ③ 壳编译 | `cargo check`（windows/src-tauri） | ✅ EXIT=0（directory_pick_path/resolve_unique_path + 两个 count 命令） |
| ④ 前端 | `npm run build`（tsc && vite） | ✅ tsc 零错误；JS 378.48KB gzip 120.64KB + CSS 19.68KB |
| ⑤ 出包 | `npx tauri build` | ✅ BUILD_EXIT=0（4m23s）；**17,774,080B（16.95MB）· SHA256 `457B144F0A100247343DE69F9AEDCBE5F0CBFEA1614E4969CB05F3FFF03F7D91`**（W10 基线 16.89MB → +60KB：W11 功能码；≤25MB 门禁内） |
| ⑤a 启动冒烟 | 新 exe `--data-dir=<tmp>` → 7s 存活 → kill | ✅ ALIVE=True（WorkingSet 64.0MB）；数据目录五件套生成 |

## 5. 用户 复测要点清单

0. **布局双缺陷修复（v1.3 R-20261204-014）**：①底部模式列表横向满宽（右侧零空白）+ 预览区底部全宽；②右侧模式缩放把手位于**列表与内容区之间**（内容区左缘，border-right 朝内容区）+ 内容区右贴窗口右缘零空白；③两模式拖拽调宽/高不回归（右侧向左拖加宽、底部向上拖加高）。

1. **附件批量（R-009）**：≥2 附件邮件 → 标题行全选框（部分选中半态）+「下载所选 (N)」→ 选目录一次 → 进度 x/N → 重名自动 -1/-2 后缀；单附件行单选框；单附件下载按钮不变。
2. **列表多选（R-010）**：Ctrl 点选累加/移除、Shift 区间连选、plain 点击打开并清多选；多选态内容区**整个缩到最右**，右缘边缘条点击展开（多选清除）；Toolbar 删除按钮 → 确认框「你确认要删除这 N 封邮件吗？」→ 确认后列表移除（软删 sync_op，服务端回放 W4 口径）。
3. **左栏（R-011）**：无「聚合收件箱」；点击账号行手风琴展开/收起文件夹树（默认首账号展开）；右缘边条拖拽调宽（重启保持）+ 点击收起/展开（重启保持）。
4. **布局三模式（R-012）**：设置→外观→界面布局：底部预览（列表上/内容下横排）· 右侧预览（现状）· 仅列表（无内容区）——切换即时生效重启保持；右侧模式内容区左缘拖宽+点击收起；底部模式上缘拖高+点击收起；隐藏态边缘条点击展开。
5. **列表分页（R-013）**：≥2 封显示分页条（三要素）；默认 20 封/页；翻页正确且**清空多选**；20/50/100 切换记忆；搜索态分页同构。
6. **回归抽查**：W10 附件分页（10/20/50）不受影响（共享 PagerBar）；链接确认框/暗色主题/图标四处无回归。

## 6. 工程坑注记

1. **ui-config 自由 JSON 化**：W11 起 ui-config.json 承载多键（buttons/attPerPage/threadPerPage/sidebarWidth/sidebarCollapsed/readerLayout/readerCollapsed/readerWidth/readerHeight）——store 统一 `saveUiPatch`（读-改-写 + Object.assign）替代逐键覆盖；init 解析逐键合法值域校验（非法值安全回落默认）。
2. **.sidebar CSS min-width 陷阱**：既有 CSS `min-width: var(--sp-sidebar-width)` 顶住 inline width——拖拽调宽须 inline 同时覆盖 minWidth 且 `transition: none`（0.15s width 过渡会让拖拽发涩）。

## 7. 遵循声明

- 选型权威未推翻（zustand/TanStack Virtual/rfd 沿用）；core 仅新增两个只读 count 用例（D-01 门面口径）；架构红线未破（UI → 门面单向）。
- 禁 pwsh 改中文源码（全经 read/edit）；禁 git commit/push；文件域同 W10（reqpool/.github/design 其他/android/harmony/docs 其他零写入）。

——报告完（v1.0 · 2026-12-04 · m1w10-fix；W11 终版 SHA256 `457B144F…F7D91` · 194/194 测试绿）
