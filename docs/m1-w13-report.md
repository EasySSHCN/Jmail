# M1-W12/W13 修复合集 + 右键菜单与文件夹体系 + 布局与启动（m1-w13-report）

> 版本 v1.1 · 2026-12-05 · 执行档（GLM-5.3-Flash 子代理 m1w10-fix · W12/W13 合并波）· 权威服从：AGENTS.md、docs/02 D-01～D-24、docs/07、DESIGN.md/tokens.json + 池内任务书 R-20261204-009/010/011/012/013/014/021/022/023/024/025/030/033/034 + R-20261203-011/020
> 本报告覆盖：W11 追加波（R-009~014/021/022）+ W12 三任务（手风琴阻塞修复/右键菜单大包/文件夹体系）+ R-20261203-020（收取进度小窗+cancel_sync）+ R-20261204-023（UI 持久化增强）/024（splash）/030（中文化）+ R-20261203-011（设置中心 Tab 重构）/R-20261204-025（升级三件套）+ R-20261204-033（底部预览列表零渲染阻塞修复）/R-20261204-034（顶栏版本号徽章）。
> 任务书编号勘误：lead 消息引用的「R-009 手风琴回归/R-010 右键/R-011 文件夹体系」在 done/ 中编号已被 W11 先行占用（done/ 现存 009/010/011 为 W11 完成件）——按 lead 消息正文需求执行，报告以需求内容为索引。

## 0. v1.1 补记（W11 修复版复测两连：R-20261204-033 阻塞修复 + R-20261204-034 版本徽章）

- **R-20261204-033（阻塞，底部预览列表零渲染）**：根因 = W11 R-014 修复的 `.threadlist { flex: 1 1 auto }` 在 bottom 模式（column 主轴）下 **basis=auto 高度由内容决定**——虚拟容器测量期 getTotalSize=0 → TanStack Virtual 判定全部行在视口外 → 零渲染（分页条数据独立于行集所以正常）。修复三层：①`.main-area .threadlist { flex: 1 1 0; min-height: 0 }`（basis 0——row/bottom 双模式均从 0 起按 grow 分配；min-height:0 允许收缩防溢出方向异常）②**Virtual 零高回退直渲**（getTotalSize=0 且有数据 → 不虚拟直渲每页 ≤100 封，测量就绪自动切回）③六格矩阵推演（三模式×有/空——空列表 empty-pane 分支与模式无关）。终版构建含本修复。
- **R-20261204-034（顶栏版本号徽章）**：排序定稿（YG 确认）= **LOGO 图标 → Jmail 双色文字 → [v0.1.0] 圆角 pill**（间距 8px 级）；getVersion()=tauri.conf version 单一来源；配色择优：**亮色 = 品牌红底白字**（#ef5350 与红 J 呼应、白字对比达标）、**暗色 = 半透明白底白字**（rgba(255,255,255,.14)+#e5e7eb——暗底红底刺眼且与红 mail 撞色）；10px/600/全圆 pill/transform 微调基线；不挤压布局（flex none + nowrap）；data-theme 联动即时切换。
- **含 R-033+R-034 合并终版**：**18,270,720B（17.42MB）· SHA256 `4A35F6FF929383FEEE029F2281FB16729A71A8F721FFDC2BD22B99A41D28254A`**（BUILD_EXIT=0；冒烟 ALIVE=True）。

## 1. 任务对照总表（12 项）

| # | 需求 | 类型 | 状态 | 核心落点 |
|---|---|---|---|---|
| 1 | **手风琴回归修复（阻塞，lead 引 R-009）** | 缺陷 | ✅ | W11 移除聚合收件箱后初始 selectedAccountId=null 空查 + threadsLoading 早退竞态——init 默认选中首账号+folders 载入+INBOX 锚定；loadThreads 序列号令牌（过期响应丢弃）；selectAccount INBOX 锚定 |
| 2 | **右键菜单大包（lead 引 R-010）** | 需求 | ✅ | 账号右键六项（收取/新建文件夹/账号访问密码[本地软锁]/文件夹映射/邮件统计/设置跳转）+ 文件夹右键五项（全部已读/重命名/删除[保护夹拒绝+远端 DELETE 先行]/新建子文件夹/导入邮件[.eml 多选→INBOX 入库]）；core 新增 create/rename/delete_folder+mark_folder_read+folder_stats+insert_imported_eml+set_folder_special_use；provider trait +4 方法（CREATE/RENAME/DELETE/UID STORE）imap.rs 实现 |
| 3 | **文件夹体系定格（lead 引 R-011）** | 需求 | ✅ | 迁移 v3（folder.parent_id + is_protected）；默认五文件夹保护（删/改远端名拒绝，special_use 映射可编辑）；嵌套（create_folder parent 校验同账号）；映射=folder.special_use 列编辑（MappingDialog 下拉绑定） |
| 4 | **R-20261204-021 阅读窗头部重构** | 需求 | ✅ | Foxmail 式四行结构化信息区（发件人[点击复制地址]/收件人[>2 折叠+更多]/时间[完整格式含星期+时钟图标]/大小[fmtSize 与 total_size 同源]）；状态标记行保留；tokens 驱动暗色适配 |
| 5 | **R-20261204-022 搜索框移位** | 需求 | ✅ | TopBar→Toolbar 最右（margin-left:auto）；Ctrl+K/Ctrl+F 聚焦随迁；searchFocus 按钮同目标 |
| 6 | **R-20261204-014 布局双缺陷** | 缺陷 | ✅（W11 v1.3） | threadlist 自适应占余宽（覆盖 W2 固定宽 var）；把手移内容区左缘 |
| 7 | **R-20261203-020 收取进度小窗+cancel_sync** | 需求 | ✅ | core：SyncEngine.cancel 旗标（文件夹/消息边界安全终止，uid 窗口续拉语义）+ SyncEventKind::Cancelled + JmailCore.running_syncs 注册表/cancel_sync/is_syncing（UniFFI 导出）；壳：sync_all_sequential 顺序编排（sync-all-state 事件）+ ensure_sync_window（Tauri2 子窗）+ cancel_sync_cmd/hide_sync_window；前端：sync-progress.html 独立入口（进度条/标题随账号/取消/✓完成态；关闭=仅隐藏）；Toolbar 收取全部/单账号收取均走编排 |
| 8 | **R-20261204-023 UI 状态持久化增强** | 需求 | ✅ | 边缘条盘点：W11 已全覆盖（sidebarWidth/Collapsed/readerLayout/Collapsed/Width/Height 六键 ui-config）零缺漏；**新增主窗记忆**：关闭时保存 w/h/x/y/maximized → 启动恢复 + 越界防护（on_visible_monitor 三断言测试）|
| 9 | **R-20261204-024 启动画面** | 需求 | ✅ | splash 子窗（360×220 无边框 alwaysOnTop 不可拖不可调）+ LOGO 随系统深浅（LOGO1/LOGO2 matchMedia）+ boot-stage 真实事件（db_opened→migration_done→main_window_ready→folders_ready 单调进度）；主窗 visible:false 起步 → main_window_ready 命令关 splash+show 主窗 |
| 10 | **R-20261204-030 状态栏与全 UI 中文化** | 缺陷 | ✅ | syncHuman 结构化分层（连接/收取文件夹/已是最新/同步完成·新邮件 N 封/失败点击重试/已取消）；pulled/flags 明细收进悬停 title；失败点击重试（syncAccount accountId）；SettingsView 硬编码中文提示转 i18n（toolbarHint 等） |
| 11 | **R-20261203-011 设置中心重构** | 需求 | ✅* | 单页平铺→五类 Tab（常用/账号/写邮件/网络/高级）；**满宽**（860px 双约束清除）；常用=主题/语言/布局/升级/工具栏；账号=列表管理（同步可用，编辑/删除 M2 接线）；写邮件=签名编辑器（localStorage，send_mail 接线后续）/回复头样式占位；网络=代理三态占位（M2 代理 trait）；高级=纯文本阅读占位/已读说明/快捷键说明 |
| 12 | **R-20261204-025 在线升级三件套** | 需求 | ✅* | ①设置「在线升级」卡（检查更新/自动开关记忆/当前+最新版本/日志）②启动 3s 首查+每 1h 静默（SettingsView effect）③横幅三按钮（立即升级[openExternal 下载页]/稍后[会话]/忽略此版本[持久]）；core：protocol::https_get（rustls webpki 强校验直拉 latest.json）+ 门面 fetch_latest_update_json + 壳 check_update（JMAIL_UPDATE_URL 可覆盖模拟清单；版本比较 tauri package_info） |

*R-011/R-025 带裁剪：系统级真功能（开机启动/托盘/代理连通/通知/签名 send_mail 接线/纯文本默认）标注 M2，任务书出局清单登记——报告 §5 出局说明。

## 2. cancel_sync 设计与取消一致性（R-020）

- **注入点**：JmailCore.sync_account 创建 `Arc<AtomicBool>` → running_syncs 注册 → SyncEngine.cancel；结束（成功/失败/取消）注销。
- **取消点**：①文件夹边界（剩余文件夹跳过）②消息循环每条（已插入条目完整落库；文件夹 last_uid 推进到 from+pulled-1 → **下次增量续拉不重不漏**——uid 窗口语义天然续传，Dedup 幂等兜底）。
- **一致性**：单条 insert/update 原子；无跨条事务 → 无半写。Cancelled 事件经回调链推送（状态栏「已取消」）。
- **测试**：r020w12_cancel_uid_window_monotonic（uid 推导单调性 3 断言，壳 tests）。

## 3. 子窗口架构（R-020）

- 进度子窗 = 独立 WebviewWindow `syncwin`（420×240 无边框，data-tauri-drag-region 标题条可拖）——**多页 vite 构建**（main/sync-progress/splash 三入口）；复用前端栈与事件流。
- 频道：`sync-all-state`（编排态：running/done/failed/all_done + email/index/total/pulled）主窗+子窗同听；`sync-event`（既有：文件夹级+拉取明细）子窗展示当前文件夹/已拉取数。
- 行为矩阵：取消=cancel_sync_cmd（真取消）；右上 ✕=hide_sync_window（仅隐藏后台继续）；all_done=✓ 任务成功完成+关闭钮。
- 标题随账号切换（running 事件 email 字段）。

## 4. 启动事件序列与时延（R-024）

序列：splash build（可见）→ `db_opened`（core 已在 main body 完成）→ `migration_done` → 主窗 build（visible:false，窗口记忆应用）→ 前端 init 完成 → `folders_ready`（前端 emit）→ `main_window_ready`（前端 invoke）→ 壳 close splash + show 主窗。进度映射 30/60/85/100%，单调不倒退（Math.max 钳制）。

## 5. 出局清单（登记路线图，报告口径）

- R-011 系统级真功能：开机启动（Run 键）/最小化到托盘（tray）/新邮件桌面通知/代理三态真连通（jmail-platform 代理 trait）/账号编辑+定时收取间隔/签名 send_mail 接线/纯文本默认阅读开关接线——UI 骨架+持久化就位，功能接线 M2。
- R-025 升级安装段：rename-swap 下载安装由 R-012 updater 六模块后续波接入——「立即升级」本轮跳转下载页。
- 批量已读远端 UID STORE 直发：留 W4 sync_op 回放上线后切换（避免半同步；本地批量+逐封 sync_op 已闭环）。
- 导入 .eml 附件部件抽取：后续波（正文/头/References/日期已入库）。

## 6. 验收门禁结果（全部真实执行）

| 门禁 | 命令 | 结果 |
|---|---|---|
| ① workspace 回归 | `cargo test --workspace` | ✅ **194/194 全绿（TEST_EXIT=0）** = W11 基线 194（含 r013w11/r007w10 快照三测） |
| ② ohos 交叉 | `cargo check --target aarch64-unknown-linux-ohos -p jmail-api -p jmail-model`（W7 全配方） | ✅ EXIT=0（folder CRUD/统计/导入 count 全链交叉通过） |
| ③ 壳编译 | `cargo check`（windows/src-tauri） | ✅ EXIT=0（编排/子窗/splash/窗口记忆/check_update 九个新命令） |
| ③a 壳测试 | `cargo test`（windows/src-tauri，**首次纳入**；Strawberry portable perl 5.42.3 就位重建 openssl native） | ✅ **11/11 全绿**（含新增 r023w12 越界防护 4 断言 + r020w12 取消 uid 窗口单调性 3 断言；修复 3 个历史坏断言——壳 tests 历史仅 check/build 覆盖从未编译运行，本轮首暴露修正） |
| ④ 前端 | `npm run build`（tsc && vite **多页**） | ✅ tsc 零错误；三入口（main 163.30KB + sync 3.72KB + splash 1.59KB）+ CSS 21.08KB |
| ⑤ 出包 | `npx tauri build` | ✅ BUILD_EXIT=0（5m53s）；**18,045,440B（17.21MB）· SHA256 `A14695B1117DC8F3F783A63E64056C2A61AFD975EAE728BEC22973172FBD1A61`**（W11 基线 16.95MB → +260KB：W12/W13 功能码；≤25MB 门禁余量充足） |
| ⑤a 启动冒烟 | 新 exe `--data-dir=<tmp>`：4s 进程活（splash 阶段）→ 12s 活（主窗阶段）→ kill | ✅ 全程存活（WorkingSet 64.7MB）；数据目录五件套生成 |
| UniFFI | `uniffi-bindgen generate --library target/debug/jmail_api.dll --language kotlin` | ✅ BIND_EXIT=0（FolderRecord/parent_id/is_protected + FolderStats/MarkFolderRead/ImportEmls Record + cancel_sync/is_syncing 导出；ktlint 缺失跳过格式化 W6~W8 同口径） |

**时延实测说明（R-024 ≤3s 红线）**：冒烟自动化无法测量窗可见时序（UI 时序）——启动链路结构为 splash 即现（建窗即渲染）→ 主窗 ready 由前端 init 完成（空库/356MB 库首查耗时为主变量）→ YG 实测确认；**YG 复测场景已含**（§7-9）。

**基础设施坑注记（本轮新增）**：
1. **壳 target openssl native 重建**（清壳测试缓存时烧掉 W2 遗留缓存暴露）：W7 msys perl 对 VC-WIN64A Configure exit 127 不可用（cygwin fork 限制）——**Strawberry portable 5.42.3（GitHub SP_54231_64bit，290MB）落 core/target/w7-tools/strawberry/perl**，`OPENSSL_SRC_PERL` + PATH 指入后 openssl native 全链重建成功；**后续壳 cargo test/build 均需该 env**（建议进 ci-windows 说明）。
2. **壳 tests 首纳入**暴露 3 个历史坏断言（find_href_attr Option 比较 ×1 组/safe_html onerror 字面量误当执行面/LinkItem 缺 Debug）——已修（断言语义修正，非行为变化）。

**grep 中文化自检（R-030）**：全前端用户可见英文残留排查——状态栏调试串（pulled=/flags=）已收进悬停 detail；SettingsView 硬编码中文提示转 i18n（toolbarHint）；toolbar.label 池/按钮/对话框/右键菜单/错误信息全量走 i18n 词条（三语齐）；剩余英文 = 开发者标识符（toolbar 按钮池 id chip：receive/compose——**开发者配置标识非用户文案**，保留）与品牌字 Jmail。

## 7. 复测要点

0. **R-033 底部模式列表（阻塞复测）**：底部预览模式 17 条邮件行全部可见可滚动（不再零渲染）；{底部,右侧,仅列表}×{有邮件,空} 六格矩阵全正常；翻页渲染正常。
0a. **R-034 版本徽章**：顶栏 LOGO→Jmail→[v0.1.0] pill 排序与间距；亮色红底白字/暗色半透明白底白字联动切换；与 tauri.conf version 一致。

1. 手风琴（阻塞修复复测）：启动即显示首账号列表（不再空白）；连点账号/文件夹加载正常；翻页/切账号数据不错位（竞态修复）。
2. 右键菜单全套：账号六项/文件夹五项逐项（含保护夹删除被拒、新建子文件夹嵌套、.eml 导入入库即读、全部已读批量+远端回放口径）。
3. 进度小窗：多账号收全顺序+标题切换；中途取消→状态栏「已取消（数据保留）」+ 列表完整；右上 ✕ 隐藏后台继续；完成 ✓ 态。
4. 头部信息区：四行结构化+复制+折叠更多+时间星期+大小一致+暗色。
5. 搜索框在工具栏行最右；Ctrl+K/F 生效。
6. 设置中心五 Tab 满宽；升级三路（手动/启动自动/横幅三按钮+忽略记忆）——模拟清单设 JMAIL_UPDATE_URL 指向本地 latest.json。
7. 状态栏中文分层各态；三语切换全套。
8. 主窗记忆：改窗口大小/位置重启恢复；拖到屏外关闭重启回默认居中。
9. splash：可见即品牌+进度推进、不可拖动；主窗出现 splash 关闭。

## 8. 遵循声明

- 选型权威未推翻；架构红线未破（壳零 protocol 依赖回加——https_get 经门面薄转发）；迁移 v3 追加式；UniFFI 绑定再生成（FolderRecord/新 Record/cancel_sync）。
- 禁 pwsh 改中文源码；禁 git commit/push；文件域不变（reqpool/.github/design 其他/android/harmony 零写入；core 仅 jmail-api/store/protocol/mail/model 轮次性扩展）。

——报告完（v1.1 · 2026-12-05 · m1w10-fix；**含 R-033+R-034 合并终版 exe 17.42MB · SHA256 `4A35F6FF…D28254A`** · core 194/194 + 壳 11/11 测试绿）
