# Jmail 移动端（Android / 鸿蒙）UI 适应性设计方案（10）

> 版本 v1.1 · 2026-12-09 · 专项档（项目协调 撰写，GLM-5.4 终审"附条件可发布"→ A 类条件已全部闭合于本版）
> 上游约束：docs/01 §3.5（移动端 IA）· docs/02（选型权威 D-01～D-24）· docs/05（Android 工程方案）· docs/06（鸿蒙工程方案）· DESIGN.md v1.1 + design/tokens.json（视觉权威）
> 本文定位：**05/06 回答"怎么建工程、怎么接核心、怎么进后台"，本文回答"UI 在手机上长什么样、怎么适应各形态"**——填补 01 §3.5 六行要点与 DESIGN.md §8 单栏折叠原则之间的专项设计空白。
> 生效声明：本文经逐条核对与 05/06 零冲突，属 01 §3.5 与 DESIGN.md §8 的**细化**而非偏离（§14 留痕）；实施期若发现与 05/06 或上游文档冲突，按 AGENTS.md 红线 1 停手走 ADR 流程（02 §9.2），并同步回写 05/06/10 三文，禁止静默偏离。

## 0. 结论先行（一页纸）

1. **一个 token 源、四种形态、一套组件语义**：所有色值/字号/间距/圆角沿用 `design/tokens.json`（升版 v0.2.0 新增 mobile 维度，§1.3），不新增游离色值；断点 compact/medium/expanded/desktop-eq 四形态复用同一组页面组件，"三栏是同一组页面的三种摆放"（06 §3.1 原则，两端通用）。
2. **手机端（compact/medium）导航骨架 = 底部三 Tab + 抽屉 + 推栈**（01 §3.5 定案）：邮箱/搜索/设置底部导航；账户与文件夹树入侧滑抽屉；阅读/撰写经页面栈推入全屏。**expanded（平板三栏）退役底部导航**，改侧栏 + 顶部栏（A2 裁决）；desktop-eq 仅在 M4 后恢复键盘功能（A3 裁决）。
3. **组件映射总表（§4）是实施基准**：Windows 每个界面元素在各形态下的归宿一一对应，实施逐行核销；弹层三级降级（§6）：居中 dialog（L1）→ bottom sheet（L2 轻选择）→ 全屏页（L3 表单/多步）。
4. **触控与可读性基线**：一切可点目标 ≥44px；会话行手机端升 72px；阅读正文 16 级 + 跟随系统字体缩放（1.3x 不破版）；手势避让系统边缘 24px 起算（§5.1/B3）。
5. **净化渲染与安全红线原样平移**：正文一律核心净化 + 平台容器禁 JS + 远程图片代理；UI 层零协议零 SQL（D-01/D-02）。
6. **实施切分（E1 裁决）**：Android M2 交付至 **medium 双栏**为止（折叠屏主流场景），expanded 三栏与 desktop-eq 登记需求池候选随 M4；鸿蒙 M3 按 06 §10 原范围交付 sm/md/lg 三态。UI 波次按 §12 U 系列清单核销。

## 1. 设计总纲：一个 token 源、四种形态、一套语义

### 1.1 形态矩阵

| 形态 | 宽度断点 | 典型设备 | 布局 | 导航 |
|---|---|---|---|---|
| compact | <600dp | 手机竖屏、折叠屏折叠态 | 单栏推栈 | 底部三 Tab + 抽屉 |
| medium | 600–840dp | 折叠屏展开态、平板竖屏、手机横屏（600–840） | 双栏：列表 + 阅读（树仍在抽屉） | 底部三 Tab + 抽屉 |
| expanded | ≥840dp | 平板横屏、折叠屏大屏展开 | 三栏：左树 + 列表 + 阅读 | 侧栏常驻 + 顶部栏（**无底部导航**，A2） |
| desktop-eq | expanded + 物理键盘/2in1 | 鸿蒙 2in1、Android 桌面窗口（PC 投屏 / DeX 类，C8） | 同 expanded | 同 expanded；快捷键/命令面板为 **UI 预留位，功能开放随 01 §2.1 M4 范围**（A3） |

- 断点数值沿用 06 §3.1（<600 / 600–840 / ≥840，vp/dp 语义一致）；两端实现各自映射（Android `WindowWidthSizeClass`，鸿蒙断点监听）。
- **形态切换不重启页面、不丢状态**：选中会话、滚动位置、抽屉开合、撰写草稿缓冲全部保活（验收 UC-1）。
- 折叠屏铰链：折叠态=compact、展开态按展开宽度归 medium/expanded。**遮挡区处理（C3）**：Android 用 `WindowInfoTracker` foldingFeature bounds 做精确避让；鸿蒙公共 API 仅提供 foldStatus/foldDisplayMode，无遮挡矩形，降级为"**按折叠轴方向整边避让**"（不放置触控目标），两端行为差异登记 §14。

### 1.2 语义不变式（跨形态恒真）

1. **未读** = 发件人 700 字重 + 主题 600 + primary 色 unreadBadge pill（min-width 18px）。
2. **选中**：medium/expanded = 左侧 3px primary 内嵌条（DESIGN.md §4 原语义）；**compact = 整行 surfaceAlt 底 + primary 文字**——已升版 DESIGN.md v1.1「列表节 compact 选中态变体」承接（B8），本文仅引用。
3. **动作色** = primary 唯一；一屏最多一个 primary 底主按钮；danger 仅失败/删除/关闭语义。
4. **弹层阴影只存在于 modal 与 toast**（DESIGN.md §6）——compact 的 bottom sheet 用顶部 1px border + 把手替代阴影，不新增阴影层级。
5. **净化渲染红线**：任何形态的邮件正文都必须经核心净化后渲染，禁 JS。
6. **品牌区红线（AGENTS.md 红线 8）**：浅色 logo-light.png +「J」#ef5350 +「mail」正文色；暗色 logo-dark.png +「J」#ffffff +「mail」#ef5350；移动端品牌字符同样拆双元素（Compose 双 Text / ArkTS 双 Text，等效 bw-j/bw-mail 拆分纪律）。

### 1.3 tokens.json v0.2.0 移动端扩展清单（新增不修改既有值）

| 新 token | 值 | 用途 |
|---|---|---|
| `mobile.threadRowHeight` | 72px | 触控会话行高（桌面 64px 保留） |
| `mobile.drawerRowHeight` | 44px | 抽屉内账户/文件夹行高（= `spacing.listRowHeight` 语义复用） |
| `mobile.bottomNavHeight` | 80px | 底部导航高度（对齐 Material3 `NavigationBar` 默认 80dp；B6 裁决：不自定义组件高度，token 与平台默认一致保权威） |
| `mobile.topBarHeight` | 56px | 手机顶栏/阅读线程条高度（B1 收编） |
| `mobile.actionBarHeight` | 56px | 阅读页底部动作栏高度（B5/B1：48→56） |
| `mobile.settingRowHeight` | 56px | 设置分组列表行高（B1 收编） |
| `mobile.avatarSize` | 40px | 列表头像尺寸（B1 收编） |
| `mobile.fabSize` | 56px | 撰写 FAB |
| `mobile.touchTargetMin` | 44px | 全局最小触控目标（DESIGN.md §8 既有约定 token 化） |
| `mobile.gutterEdge` | 24px | 列表项与屏幕边缘间距（兼作手势起算边距；16→24px，B3：覆盖系统边缘手势区） |
| `mobile.syncChipHeight` | 20px | 顶栏下方同步状态芯片行高度（§4-12 引用对齐） |
| `readerBodySize` | 16px | 阅读正文基准字号（C1 注：与既有 `fontSize.lg=16px` 同值但语义独立演化，允许日后分离，消费方一律引用本 token） |
| `readerGutter` | 10% | 阅读正文容器水平留白比例（compact；medium+ 固定 24px 用 `--sp-xl`）（B1 收编） |
| `breakpoint.medium` | 600px | medium 下限 |
| `breakpoint.expanded` | 840px | expanded 下限 |

- 升版流程按 DESIGN.md 头部纪律：M2 骨架周先改 tokens.json 升 v0.2.0，再同步三端（Windows tokens.ts 重导出、Android Theme、ArkUI Resource），Windows 现值零变化；DESIGN.md 头部锚定行已预留升版口径。
- `mobile.actionBarHeight`/`mobile.topBarHeight` 消费处见 §4/§5.3；`readerGutter` 见 §7-2。

## 2. 信息架构与导航（compact 基线）

### 2.1 底部导航（三 Tab）

```
┌────────────────────────────────────┐
│ [☰] 聚合收件箱 ▾          [🔍] [⋯] │  ← 顶栏 56px（mobile.topBarHeight）：抽屉/位置标题/搜索/更多
├────────────────────────────────────┤
│ ◉ 张三  Re: 合同评审第3稿      14:02 │  ← 会话列表（72px 行，下拉刷新）
│   合同要点已按你意见修改，详见附…      │
│ ◉ 李四  【通知】系统备份完成    昨天  │
│ ● 王五  周报 w49               周一  │
│ …          （虚拟列表 + 核心分页）    │
│                        [✏️ FAB 56px] │
├────────────────────────────────────┤
│   📬 邮箱    🔍 搜索    ⚙️ 设置      │  ← 底部导航 80px（mobile.bottomNavHeight，选中=primary）
└────────────────────────────────────┘
```

- **邮箱 Tab**：聚合收件箱默认；顶栏 ☰ 开抽屉；标题显示当前位置（聚合收件箱/账户名/文件夹名）。
- **搜索 Tab**：全库搜索页（§5.4）。compact 下 Windows 顶栏搜索框收纳为 Tab；medium+ 恢复顶栏常驻搜索框。
- **设置 Tab**：设置中心（§4 #13）。
- 顶栏 `[⋯]` 更多菜单：当前位置次级动作（刷新/全部已读/文件夹设置）。桌面 toolbar 30px 在 compact **整行退役**，动作分散到顶栏菜单、下拉刷新与批量操作条。
- FAB（撰写）只在邮箱 Tab 与搜索结果页出现；阅读页不出现（回复在底部动作栏）。

### 2.2 抽屉（承接 Windows 左栏）

- 内容自上而下：品牌区（logo + Jmail 双元素，高 `mobile.topBarHeight`）/ 聚合收件箱（默认选中）/ 账户 1..N（账户头 600 字重 + 色标 8px 竖条）/ 文件夹树（缩进 `2×lg`、count 右侧灰字 xs）/ 底部固定项：标签、稍后、规则入口、设置入口。
- 行高全部 44px（`mobile.drawerRowHeight`）；选中行 = surfaceAlt 底 + primary 文字 + 600。
- **compact：ModalNavigationDrawer（Android）/ SideBarContainer overlay（鸿蒙），遮罩关闭。medium：抽屉形态不变**（overlay，树不升常驻栏，双栏空间留给列表+阅读，B4 修正）。**expanded：树提升为常驻左栏（220px token 复用），抽屉退役**。
- 长按账户/文件夹 → 对应动作菜单（桌面右键菜单触控降级为长按）。

### 2.3 页面栈（compact）

```
列表页（Tab 宿主）
 ├→ 阅读页（push，全屏）         返回 = 系统返回/左缘滑入
 ├→ 撰写页（push，全屏）         发送后 popBack + toast「已加入发件箱」
 ├→ 搜索页（Tab 切换，非 push）
 └→ 设置（Tab 切换）→ 子页 push
```

- 阅读页返回后列表滚动位置与选中态保持；未读清零即时反映（核心事件驱动）。
- Android 预测性返回与鸿蒙左侧滑返回均支持；页内手势与系统边缘手势按 24px 起算互斥（§5.1）。

## 3. 断点自适应行为细则（重点）

| 变化 | 触发 | 行为 |
|---|---|---|
| compact → medium（折叠屏展开/平板竖屏/手机横屏 600–840） | 宽度 ≥600 | 列表收窄为左栏（320px token `threadListWidth`），右侧阅读窗格接管当前选中会话；已推入的阅读页自动回栈；撰写草稿缓冲不中断；**树仍在抽屉（B4）** |
| medium → expanded | ≥840 | **抽屉中的树提升为常驻左栏（220px），抽屉退役；底部导航退役（A2），顶部栏接管**（品牌区全量 + 常驻搜索框 + 主题切换 + 设置） |
| 手机横屏 | 旋转 | 按断点**连续映射**（B2）：600–840 进 medium 双栏；≥840 进 expanded 三栏；<600 保持 compact 但列表行降 64px 增大列宽利用 |
| desktop-eq | expanded + 键盘接入 | 布局同 expanded；快捷键/命令面板为 UI 预留位，功能随 M4（A3） |
| 窗口自由拉伸（2in1/分屏） | 连续变化 | 断点连续跟随；栏宽拖拽记忆入偏好（键名与 Android DataStore 同名，06 §3.3） |

- **medium 双栏阅读窗格空态**：未选中时显示品牌 logo 灰阶 + "选择一封邮件阅读"。
- 双栏下打开新会话：右窗格就地替换（不推栈）；点返回箭头（仅 medium 显示）清空右窗格回单栏视觉。
- **折叠态回收**（06 §3.3）：折叠后仅保列表页可见，阅读窗格保留实例挂起渲染；展开后状态完整还原。
- **范围注（E1）**：Android M2 实施到 medium 为止（UC-13）；expanded 三栏与 desktop-eq 属 M4 候选（§14 登记）；鸿蒙按 06 §10 全三态实施。

## 4. 组件映射总表（Windows → 移动端实施基准）

> 逐行核销表：左列 Windows 现有元素（windows/src 实测），中列 compact 归宿，右列 medium/expanded 归宿。实施与验收（§12）均以此表为准。

| # | Windows 元素 | compact（手机） | medium / expanded |
|---|---|---|---|
| 1 | topbar 44px（品牌/搜索/窗口控制） | 顶栏 56px：仅 LOGO + 当前位置；搜索图标；窗口控制退役 | expanded：完整顶栏（品牌区全量 + 常驻搜索框 + 主题切换 + 设置） |
| 2 | toolbar 30px（刷新/排序/过滤器） | 整行退役；动作入 `[⋯]` 菜单 + 下拉刷新 + 批量条 | expanded：toolbar 恢复，置于列表栏顶部 |
| 3 | 左栏 220px 账户/文件夹树 | 抽屉（§2.2） | medium：抽屉形态不变；expanded：树升常驻左栏 220px |
| 4 | 会话行 64px | 72px（`mobile.threadRowHeight`）：结构不变，摘要 1 行省略；头像 40px（`mobile.avatarSize`） | 64px 原样；expanded 双栏并排时摘要 2 行 |
| 5 | 未读样式（700+600+badge） | 语义不变（§1.2-1）；badge 行内右上 | 原样 |
| 6 | 选中 = 3px primary 内嵌条 | 整行 surfaceAlt + primary 文字（DESIGN.md v1.1 compact 变体，§1.2-2） | expanded 恢复 3px 内嵌条 |
| 7 | 批量操作条 | 长按多选 → 底部吸附操作条（`mobile.touchTargetMin` 命中区；**默认固定 5 动作 + 更多，横滑溢出仅兜底**，C10） | expanded：列表栏顶部操作条（桌面形态） |
| 8 | 阅读区（会话头/邮件卡堆叠/引用折叠/附件条/回复转发更多） | 全屏阅读页（§5.3）：顶部线程条 56px → 滚动邮件卡 → 底部动作栏 56px | medium：右窗格原样渲染（顶部动作条）；expanded 同桌面 |
| 9 | 撰写（居中浮层→可全屏） | **全屏推栈**（§5.5） | **medium 同为全屏推栈**（A1 裁决：文本输入最重表单按 §6 判定规则走 L3，不出半模态）；expanded：居中浮层 720px 原样 |
| 10 | 命令面板 Ctrl+K | 退役；compact/medium 无输入面 | desktop-eq **UI 预留位，功能随 01 §2.1 M4**（A3） |
| 11 | 快捷键四套预设 | 退役 | desktop-eq **UI 预留位，功能随 M4**（A3） |
| 12 | statusbar 26px（同步状态） | 顶栏下方 20px 同步芯片行（高度并入 tokens v0.2.0 `mobile.syncChipHeight 20px`）：同步中旋转圆环+账户名，完成消失；失败常驻 warning 芯片点击开详情 | expanded：statusbar 原样（列表栏底部） |
| 13 | 设置中心（card 860px 分组） | 设置 Tab：分组列表（行 56px `mobile.settingRowHeight`，分组头 600）；子页推栈；全宽 | expanded：两栏设置（左分组导航 + 右 card 860px 原样） |
| 14 | 全局搜索 | 搜索 Tab 全屏页（§5.4） | expanded：顶栏框 + 结果浮层（桌面形态） |
| 15 | 附件批选/多选 | 阅读页附件条横滑 chips；长按多选；下载走系统分享/文件 picker | 原样 |
| 16 | toast（底部居中 pill） | 底部居中 pill（导航条上方 8px，避手势区）；**撤销类提示条见 §5.6（独立于 toast）** | 原样 |
| 17 | 弹窗确认 | 居中小卡 dialog（≤min(92vw,400px)，`--r-lg`）；级联 §6 | 原样 modal |
| 18 | 外链确认 | 确认后**系统浏览器打开**（对齐 05 §4.1 原口径，C5：不引入 Custom Tab 新依赖） | 原样 |
| 19 | 图片代理（jmail-img:// 等效） | 远程图片默认走核心代理；"显示图片"按钮位于邮件卡头部（会话级记忆） | 原样 |
| 20 | 通知（桌面托盘气泡） | 系统 push 通知体系（05 §6 / 06 §5 渠道）；UI 落点见 §5.9 | 同左 |
| 21 | ——（移动端新增） | **空态体系（用例4）**：文件夹空 / 搜索无结果 / 无账户 / 无网络四类，复用 06 `commons/ui` `EmptyState` 组件语义（Android 端同语义自绘），插画位 = 品牌 logo 灰阶 + 引导按钮（无账户→添加账户 primary；无网络→重试） | medium/expanded 空态占位于阅读窗格（§3） |
| 22 | ——（移动端新增） | **发件箱子页（用例10）**：设置 Tab 下"发件箱"子页（L3 推栈）——outbox 队列列表 + 每条重试/编辑/删除；`send_failed` 通知点击直达 | expanded：outbox 独立页（桌面 W15 形态） |

## 5. 手机端关键交互设计（重点）

### 5.1 列表手势体系

| 手势 | 动作 | 约束 |
|---|---|---|
| 下拉 | 刷新当前文件夹 | 顶部 overscroll，阈值 64px |
| 行左滑 | 归档（success 绿底白图标） | 全滑=执行；半滑回弹露按钮 |
| 行右滑 | 删除（danger 红底白图标） | **滑动删除统一走撤销模式（§5.6）：执行后撤档提示条可撤销，不再弹确认卡**（用例1 收敛） |
| 长按（`LongPressGesture`，C8） | 进入多选（震动 10ms；进入后点击=多选，批量条出现） | 350ms |
| 顶栏刷新钮 | 强制全量同步（C7：双指下拉非标手势已删，顶栏钮为主路径） | 低频 |
| 边缘横滑 | 交还系统返回 | **行内横滑从 24px 起算（`mobile.gutterEdge`）避让系统边缘手势区；列表区按平台申请手势排除区（Android `setSystemGestureExclusionRects`，每边 ≤200dp 平台上限），排除失败自动回退为"仅 24px 内侧起算"，两端实测进 UC-4（B3）** |

- 两端实现：Android `SwipeToDismissBox` + `combinedClickable`；鸿蒙 `ListItem` `swipeAction` + `LongPressGesture`。
- 手势可在设置关闭（"列表手势"开关默认开）；每个滑动手势动作在长按菜单有等价项（无障碍冗余）。

### 5.2 多选与批量操作

- 进入：长按任意行；全选入口在批量条左端（全选本页/本文件夹两级，语义对齐桌面 Ctrl+A）。
- 批量条固定动作：已读/未读、星标、归档、删除、移动；第六槽"更多"（标签/垃圾）。
- 批量条视觉：surface 底 + 1px border 顶描边 + 安全区 padding；"已选 3"计数左端 xs；动作横排（C10：默认不横滑）。

### 5.3 阅读页设计

```
┌────────────────────────────────┐
│ ←  [●●● 5 封 · 张三等 3 人] ‹ › [⋯]│  ← 线程条 56px：返回/参与者堆叠头像/上下封切换(用例5)/更多
├────────────────────────────────┤
│ ┌ 邮件卡 1（已读，折叠为头行）[⋯]┐  │  ← 卡头右侧单封菜单(用例3)
│ ┌ 邮件卡 2 …                  ┐   │
│ ┌ 邮件卡 N（展开态）           ┐   │  ← 最新在下（01 §3.2）
│ │  发件人 600 · 时间 xs 灰     │   │
│ │  [显示图片]（远程图片默认关） │   │
│ │  正文 16px 段落 · 行距 1.6   │   │
│ │  附件条：横滑 chips          │   │
│ └─────────────────────────────┘  │
├────────────────────────────────┤
│  ↩    ↩↩    ↪    📥    ⋯        │  ← 底部动作栏 56px（mobile.actionBarHeight）：
└────────────────────────────────┘     回复/回复全部/转发/归档/更多，纯图标 24px +
                                        contentDescription 语义（B5：不放文字标签）
```

- 打开即整会话标记已读（延迟 1s 滚动稳定后执行）；线程条显示"N 封未读 M"直到全部已读。
- **单封动作（用例3）**：邮件卡头 `[⋯]` 菜单——回复此封/转发此封/星标/未读此封/删除此封/查看原始邮件；多封会话因此可操作单封。
- **上下封导航（用例5）**：线程条 ‹ › 在**列表序列**内切换前后会话（保持阅读页实例，仅换数据）；到头置灰。
- 自己发送的邮件折叠为一行头（点击展开）；引用 >2 层折叠为"引用 N 层"chip。
- 反钓鱼横幅：危险特征时邮件卡顶部 warning 横幅（桌面语义平移，三语）。
- 底部动作栏（B5 裁决）：56px 高、纯图标 + 语义标签走无障碍 `contentDescription`/`accessibilityText`（§8-2 衔接）；6 槽位在 360dp 宽屏放得下（44px 命中区 ×6 + 间距）。

### 5.4 搜索页（compact）

- 布局：顶部搜索框常驻（自动聚焦）→ 语法提示 chips 横滑（from:/to:/subject:/has:attachment，点击插入；**chips 预设须与 docs/07 核心搜索语法一致性核验后冻结**，C9）→ 历史记录（最近 10 条，可清）→ 结果列表（会话行 72px 复用）→ 底部"在结果中筛选"chip 行（时间/账户/附件）。
- 输入防抖 300ms 流式出结果（核心 FTS5，移动端 P95 ≤200ms 对齐 01 §2.2）。
- 结果页 FAB 保留；点结果推入阅读页，返回保持搜索状态。

### 5.5 撰写页（compact / medium 一致）

- **全屏推栈**（A1：medium 不出半模态）。结构：顶栏（关闭=自动存草稿+toast / 发件身份下拉 / 更多：定时发送、存草稿）→ 收件人/抄送/密送芯片输入（抄送密送默认折叠）→ 主题 → 正文（min-height 40%屏自动增高）→ 附件条 → 底部右下固定 primary「发送」。
- 草稿缓冲：内存即存 + 5s 防抖落核心 drafts（05 §4 口径）；关闭确认卡三选：保存草稿并退出/丢弃/继续编辑。
- 发送成功 → popBack + 撤销提示条（§5.6，outbox 队列期可撤回）。

### 5.6 撤销与回退体系（用例1 新增）

| 场景 | 形式 | 窗口 | 实现 |
|---|---|---|---|
| 删除/归档/移动（含滑动手势触发） | 底部撤销提示条（surfaceAlt 底 + "已归档 · 撤销" primary 文字按钮） | 5s 自动消失 | 本地先行（ADR v0.2b 模式天然支撑反向 op）：UI 先回滚视觉，5s 内撤销=反向 op 取消上推；超时=原 op 照常上推 |
| 发送撤回 | 同上提示条「已加入发件箱 · 撤回」 | outbox 队列期（未出站前任意时长） | 调核心 outbox 删除队列项 |
| 已读/星标等标志类 | 不做撤销条（低破坏性；长按菜单可改回） | — | — |

- 撤销提示条与 toast 互斥：同一时刻底部只显示一个（提示条优先）；提示条存在时 FAB 上移避让。
- **前置核对**：核心 outbox 删除队列项与反向 op 能力在 M2 W3–W4 波核验，缺失则该场景降级为"无撤销 + 删除确认卡"（不阻断其余）。

### 5.7 离线与弱网态（用例2 新增）

- **离线横幅**：无网络时顶栏下方常驻 warning 芯片「离线 · 邮件缓存可读」；点击开解释卡（哪些可用/哪些排队）。
- **离线可用范围**：已缓存邮件可读可搜（核心 FTS5 本地库）、可写草稿可进 outbox 队列；刷新/同步类动作点击后 toast「当前离线 · 已恢复网络后自动同步」且排队（复用核心 sync 引擎）。
- **弱网**：同步超时/失败 → 同步芯片转 warning「同步失败 · 点击重试」（§4 #12）；下拉刷新失败 → toast 原文摘要（对齐桌面 F8 错误浮出链路语义）。
- 验收 UC-18（断网/弱网两场景）。

### 5.8 首启流与账户向导（用例7/用例8 新增）

- 页序（compact 全屏推栈流）：**隐私弹窗（同意前零联网，02 §7.2）→ 向导欢迎页 → 账户类型选择（QQ/163 授权码表单 | Gmail/Outlook OAuth 跳转 | 其他 IMAP 手填）→ 连接进度页（分步状态：验证凭据→拉取文件夹→首同步）→ 失败态（错误原文 + 重试/返回改配置）→ 完成页（进主界面）**。
- 表单页一律 L3 全屏（§6 判定：文本输入+多步骤）；OAuth 跳转失败回表单页保留已填项。
- 权限降级形态（用例8）：通知权限拒绝后，设置"通知"入口挂 danger 小圆点 badge；机型自启动引导 = 首启第 4 步前插入"实时收信保障"说明页（按机型给系统设置路径，05 §5.2 口径），可跳过。

### 5.9 系统衔接（用例6 新增）

- **通知深链**：点击通知 → 邮箱 Tab 宿主上推阅读页直达该会话；返回落邮箱列表并滚动定位到该会话（高亮 1 次 surfaceAlt 闪烁）。
- **通知快捷操作**：已读/归档/快捷回复（05 §6 渠道 Action）执行后通知收起；快捷回复成功 → 下次进应用 toast「已回复 · 撤回」（§5.6 发送撤回同通道）。
- 分享入口：阅读页"更多"→ 系统分享（纯文本摘要 + 附件逐个）；外部"分享到 Jmail"暂不做（M4 候选）。

## 6. 弹层三级降级体系（重点）

| 级 | 形态 | 适用 | 实现 |
|---|---|---|---|
| L1 居中 dialog | 小卡 ≤min(92vw,400px)，`--r-lg` | 确认类（外链确认/丢弃草稿）、单一选择 | Android `AlertDialog`；鸿蒙 `AlertDialog` |
| L2 bottom sheet / 半模态 | ≤70% 屏高，顶圆角 16px（=2×`--r-lg`），拖拽把手 | 文件夹移动选择、发件身份切换、快捷筛选、账户切换快滑 | Android `ModalBottomSheet`；鸿蒙 `bindSheet` |
| L3 全屏页 | 页面栈推入 | 撰写（compact/medium 一律，A1）、设置子页、账户向导、文件夹管理、图片查看器（用例9）、发件箱（用例10） | 两端 Navigation push |

- 判定规则：**≤2 个动作且无文本输入 → L1/L2；含文本输入/多步骤/列表管理 → L3**。撰写是文本输入最重表单，恒 L3（A1 闭合：§4-9 已对齐本规则）。
- 半模态遮罩 rgba(0,0,0,.35)（桌面 mask 值平移）；半模态不用阴影（§1.2-4）。
- 键盘弹出时 L2 上移避让；L3 页面输入位于上半屏（正文例外，自动滚动到焦点）。
- **禁止 modal 内再开 modal**（DESIGN.md Don't）：L2 内需确认时先关 L2 再出 L1。

## 7. 正文渲染与阅读体验（重点）

1. **渲染管线两端一致**：核心 `get_message_body` 净化 HTML → Android `WebView`（`javaScriptEnabled=false` 等五禁，05 §4.1）+ `WebViewAssetLoader` 本地协议；鸿蒙 `Web` 组件（**等效禁用清单，C2**：`javaScriptAccess(false)`、`fileAccess(false)`、`databaseAccess(false)`、`mixedMode(MixedMode.None)`、`onLoadIntercept` 拦截外链跳转交确认流程）+ 白名单渲染。**任何形态（含平板三栏右窗格）同一条管线**。
2. **阅读字号**：正文段落 16px（`readerBodySize`）+ 行距 1.6；容器水平留白 compact 用 `readerGutter`(10%)、medium+ 用 24px（`--sp-xl`）。列表摘要不放大（xs/sm 灰化纪律不变）。
3. **字体缩放联动**：跟随系统 fontScale（Android `fontScale` / 鸿蒙 `fontSizeScale`）；**1.3x 全页不破版、不横向滚动、触控目标不缩水**（UC-8）；>1.3 平台自然缩放，不做自定义封顶。
4. **主题内正文**：净化 HTML 注入主题色变量（浅/暗两套 body 底与文字色与 tokens 同源），暗色外链色 dark.primary；WebView 关闭平台深色强制反转（forceDark）由注入变量自管（§13 风险 9）。
5. **长邮件（C6/E3 降级版）**：正文整体渲染 + 内嵌图片懒加载 + **>200KB 折叠展开**（"显示全文"按钮）；分段懒加载渲染移 M4。
6. **正文图片查看器（用例9 新增）**：点击正文内嵌图片 → L3 全屏查看器（双指缩放/双击放大/保存到相册/系统分享）；代理关闭态图片不可点（先"显示图片"）。
7. **横竖屏**：阅读页横屏 compact 保持单栏全宽；medium 横屏进双栏（§3）。

## 8. 触控、无障碍与本地化（重点）

1. **触控目标**：全部可点元素 ≥44px（`mobile.touchTargetMin`）；图标按钮命中区扩到 44×44（视觉可小于命中区）；相邻可点目标间距 ≥8px（`--sp-sm`）。
2. **系统无障碍**：两端过 TalkBack/屏幕朗读全流程（列表行、抽屉、底部导航、批量条、动作栏逐元素语义标签；§5.3 纯图标动作栏依赖本项）；动态字体 1.3x、高对比度主题（surfaceAlt/border 提亮一档）。
3. **手势无障碍冗余**：滑动手势动作在长按菜单有等价项；"列表手势"可关（§5.1）。
4. **三语资源**：简中/繁中/英全量（Android values×3 / 鸿蒙 string.json×3），文案层级灰化优先于缩字号；验收含三语截图核对（UC-15）。
5. **反馈**：长按多选震动 10ms、滑动执行成功轻震动；**不引入自定义音效**（C8，走系统通知音体系）。

## 9. 品牌区与双主题落地（红线执行）

- 启动 splash：LOGO 居中 +「J」红「mail」正文双元素（≤3s）；暗色 splash 用 logo-dark.png + J 白 mail 红。
- 顶栏/抽屉品牌区：`logo-light.png`/`logo-dark.png` 随主题切换 + 双字符元素（双 Text，禁整串拼接）；浅色 J=#ef5350、暗色 J=#ffffff、mail 随正文色/暗色 mail=#ef5350（红线 8 逐字执行）。
- 主题机制：默认跟随系统，设置内三选（跟随系统/浅色/深色）；切换即时生效；每个新组件 light/dark 双验（DESIGN.md §1）。
- 双主题四基准截图（UC-9）：手机浅色列表、手机深色阅读、平板双栏浅色、折叠屏展开深色。

## 10. Android 实现要点（Compose + Material 3 Adaptive）

| 主题 | 方案 |
|---|---|
| 断点 | `material3-window-size-class`（Compact/Medium/Expanded）映射 §1.1 四形态；desktop-eq 键盘检测 = `Configuration.hardKeyboardHidden != HARDKEYBOARDHIDDEN_YES` / `keyboard != KEYBOARD_NOKEYS`（C4） |
| 自适应骨架 | compact/medium 用 `NavigationSuiteScaffold` 并**显式强制 `NavigationSuiteType.NavigationBar`**（默认映射 medium→NavigationRail 与本文冲突，必须覆盖，B7）；expanded 不用该库，自行 GridRow/Row 三栏；页面组件不依赖骨架库 |
| 库版本（B7） | `material3-adaptive` 与 `adaptive-navigation-suite` 为独立版本线，**不随 Compose BOM 管理**，锁版进 gradle version catalog |
| 抽屉 | `ModalNavigationDrawer`；expanded 常驻栏自绘 Row（220px） |
| 列表 | `LazyColumn` + Paging3（05 §2）；`SwipeToDismissBox` 手势；`combinedClickable` 长按 |
| 刷新 | `PullToRefreshBox`（material3 1.3+） |
| 弹层 | `AlertDialog`（L1）/`ModalBottomSheet`（L2）/Navigation push（L3） |
| 底部导航 | `NavigationBar` 默认 80dp（与 `mobile.bottomNavHeight` 一致，不自定义高度，B6） |
| 预测返回 | `android:enableOnBackInvokedCallback=true`；阅读/撰写接 `OnBackInvokedCallback` |
| 折叠屏 | `androidx.window` `WindowInfoTracker`（foldingFeature bounds 精确避让，§1.1） |
| 手势排除区 | `View.setSystemGestureExclusionRects`（每边 ≤200dp 平台上限，§5.1） |
| 主题 | Theme.kt 从 tokens.json 生成（M0 骨架已有，按 §1.3 扩展）；布局 dp、正文 sp 跟随 fontScale |
| 正文 | `WebView` + `WebViewAssetLoader`（05 §4.1 全量平移） |

## 11. 鸿蒙实现要点（ArkTS Stage）

| 主题 | 方案 |
|---|---|
| 断点 | 窗口监听映射 <600/600–840/≥840 vp（06 §3.1 配方）；`@Local breakpoint` 驱动重建 |
| 自适应骨架 | `Navigation`（`NavigationMode.Stack` compact/medium 推栈语义）+ `GridRow/GridCol`（md 双栏/lg 三栏，06 §3.2 骨架扩展） |
| 底部导航 | `Tabs`+`TabContent`（barPosition=End），选中态 primary；expanded 退役改 GridRow 三栏 + 顶部栏 |
| 抽屉 | `SideBarContainer`（compact/medium overlay 自动隐藏；expanded embedded 常驻） |
| 列表 | `List`+`LazyForEach`（核心分页）+ `swipeAction` 手势 + `LongPressGesture` 长按（C8） |
| 刷新 | `Refresh` 组件 |
| 弹层 | `AlertDialog`（L1）/`bindSheet` 半模态（L2）/`NavPathStack.pushPath`（L3） |
| 阅读底部动作栏 | 页内 `Row` 固定底部（56px，`expandSafeArea` 安全区适配） |
| 主题 | `resources/dark/` 双资源（color.json 对齐 tokens）+ `ColorMode` 跟随系统 |
| 折叠屏 | `display` foldStatus/foldDisplayMode 监听 + 断点联动；**遮挡区按折叠轴方向整边避让**（公共 API 无遮挡矩形，§1.1/C3） |
| 正文 | `Web` 组件 + §7-1 禁用清单（javaScriptAccess(false) 等，C2）+ `onLoadIntercept` |

- 两端共享纪律：断点数值/手势语义/弹层分级/品牌区规则四处完全一致；实现差异（铰链避让方式、bindSheet 把手自绘、expanded 导航载体）登记 §14，新增差异先登记再动码。

## 12. 验收清单（U 系列）与波次建议

### 12.1 U 系列验收清单（进每日自测门禁）

| ID | 验收项 | 形态 |
|---|---|---|
| UC-1 | 四形态切换（折叠/展开/旋转/拉伸）不重启不丢状态 | 全形态 |
| UC-2 | 底部三 Tab + 抽屉全功能（聚合/账户/文件夹树切换） | compact |
| UC-3 | 会话行 72px、全部触控目标 ≥44px 实测（含图标命中区） | compact |
| UC-4 | 手势四件套 + **24px 起算 + 手势排除区申请/回退双态 + 小米/华为全面屏真机**（B3） | compact |
| UC-5 | 批量操作条固定 5+1 动作执行后列表与徽标即时刷新 | compact |
| UC-6 | 阅读页：线程条/邮件卡堆叠/引用折叠/附件条/动作栏 56px 纯图标/整会话已读延迟标记/**单封动作菜单/上下封切换** | compact |
| UC-7 | 撰写全屏页：身份切换/芯片输入/草稿缓冲/定时发送/**发送撤回** | compact+medium |
| UC-8 | fontScale 1.3 全页不破版不横向滚动、触控目标不缩水 | 全形态（**随各页交付即测**，E2） |
| UC-9 | 双主题四基准截图 + 品牌区红线逐元素核验 | 全形态 |
| UC-10 | 弹层三级判定正确（含撰写恒 L3），无 modal 叠 modal | 全形态 |
| UC-11 | 正文净化渲染：禁 JS 注入样本不执行（Android 五禁 + 鸿蒙禁用清单逐项）+ 图片代理默认关 | 全形态 |
| UC-12 | 搜索页：防抖/语法 chips（与 docs/07 核验）/历史/返回保持状态 | compact |
| UC-13 | medium 双栏：320px 列表 + 阅读窗格就地替换、空态占位、返回箭头（**Android M2 终点，鸿蒙随 M3**） | medium |
| UC-14 | expanded 三栏：左树 220px + toolbar 恢复 + **无底部导航**；desktop-eq 仅核验布局与 toolbar 占位（快捷键功能随 M4，A3） | expanded（Android M4 候选） |
| UC-15 | 三语界面截图核对 | 全形态（随各页交付即测，E2） |
| UC-16 | 列表滚动 60fps（10 万封基准库）+ 冷启动 ≤2s | compact |
| UC-17 | 撤销体系：滑动删除撤销条 5s/发送撤回/outbox 删除队列前置核验（用例1） | compact |
| UC-18 | 离线态：离线横幅/缓存可读可搜/草稿排队/断网刷新反馈（用例2） | compact |
| UC-19 | 空态四类 + 通知深链落点 + 发件箱子页（用例4/用例6/用例10） | compact |

### 12.2 波次建议（对齐既有里程碑；E1/E2 修订版）

- **Android（M2，05 §8 十周）**：W1–W2 骨架周并入 Theme v0.2.0 扩展 + 导航骨架（三 Tab+抽屉+推栈空页）；W3–W4 列表/阅读/撰写/搜索四页 compact 主力波（UC-2/3/6/7/12 + 各页即测 UC-8/15）；W5 后台收信主周**并行小量**插入 medium 双栏（仅 UC-13，折叠屏场景，E1：不再塞 expanded）；W6 手势与批量 + 撤销波（UC-4/5/17）；W7 免打扰/备份主周仅保 UC-9/10 终验（E2）；W9 性能冲刺含 UC-11/16/18/19 复测。expanded 三栏与 desktop-eq 登记 M4 候选（§14）。
- **鸿蒙（M3，06 §10 十周）**：W3–W4 既定"自适应壳 + 三态"周按本文断点细则实施（UC-13/14 原生在此）；W5–W6 四页 compact 随账户向导波（UC-2~7）；W7–W8 手势/弹层/撤销/离线随功能波（UC-4/5/10/17/18/19）；UC-8/15 随各页即测。
- U 清单合入 08 §8 发布流程自测门禁；波次内每页交付即跑对应项。

## 13. 风险与应对（UI 专项）

| # | 风险 | 概率/影响 | 应对 |
|---|---|---|---|
| 1 | fontScale 1.3 芯片输入/底部导航破版 | 中/中 | UC-8 随页即测；破版组件 min 高度钳制 + ellipsis 兜底 |
| 2 | 手势与系统边缘返回冲突 | 中/中 | 24px 起算 + 排除区申请（≤200dp 上限）+ 回退路径；UC-4 双真机实测 |
| 3 | 折叠屏断点切换丢状态 | 中/高 | 状态全量保活（06 R8 同源）；UC-1 折叠真机进波次出口 |
| 4 | Material3 Adaptive 库 API 变动 | 中/低 | 独立版本线锁版（B7）；骨架层隔离，页面组件零依赖 |
| 5 | 平板三栏性能 | 中/中 | 三栏同屏仍走核心分页+虚拟化；UC-16 平板复测（鸿蒙 M3 实测，Android M4 候选波） |
| 6 | 命令面板/快捷键缺失心智落差 | 高/低 | 高频动作入 Tab/长按/菜单；帮助页「桌面功能对照」一节；M4 desktop-eq 恢复 |
| 7 | 底部动作栏与系统手势条重叠 | 高/中 | 安全区 padding（`WindowInsets.navigationBars` / `expandSafeArea`）双端实测 |
| 8 | 鸿蒙 `bindSheet` 与 L2 规范差异（把手/圆角） | 中/低 | 自绘把手 + 统一圆角常量；差异登记 §14 |
| 9 | 正文注入色与 WebView 深色强制反转冲突 | 中/中 | 关闭 forceDark，注入变量自管（§7-4） |
| 10 | 72px 行高小屏密度过低 | 低/低 | 密度 bucket 实测；必要时"紧凑列表"开关（默认关，M4） |
| 11 | 鸿蒙折叠轴整边避让过保守（误伤可点区） | 中/低 | foldStatus 实测机型矩阵记录避让边宽度；不足再评估私有 API/需求池登记 |
| 12 | 撤销体系依赖核心反向 op/outbox 删除能力缺失 | 中/中 | §5.6 前置核对进 W3–W4；缺失降级"确认卡"模式并登记差异 |

## 14. 与既有文档的关系与差异登记

- **零推翻声明**：D-01～D-24、05/06 全部工程决策维持；本文为 01 §3.5 与 DESIGN.md §8 的专项细化。实施期发现冲突 → 停手走 ADR（02 §9.2）并回写三文（头部生效声明）。
- 差异/演绎登记（均不构成 D-ID 偏离）：
  1. **tokens.json 升版 v0.2.0**（§1.3，M2 骨架周执行）：新增 mobile/breakpoint/reader 三组 token，既有值零修改；DESIGN.md 头部锚定行已预留。
  2. **compact 选中态换载体**：**已升版 DESIGN.md v1.1 §4 列表节「compact 选中态变体」承接**（B8 闭合），本文 §1.2-2 仅引用，不再单方演绎。
  3. **命令面板/快捷键 desktop-eq 仅 UI 预留位**（A3 闭合）：功能开放随 01 §2.1 M4 范围，M2/M3 不实施；UC-14 相应降为布局核验。
  4. **expanded 退役底部导航**（A2 闭合）：三栏+顶部栏形态；medium 及以下保留底部导航。
  5. **Android expanded 三栏与 desktop-eq 移 M4 候选**（E1 闭合）：M2 交付至 medium；建议入需求池登记（登记动作随本文采纳后经 pool-add.ps1 执行）。
  6. **外链打开统一系统浏览器**（C5 闭合）：不引入 Custom Tab 依赖，对齐 05 §4.1 原口径。
  7. **长邮件渲染降级版**（C6/E3 闭合）：M2 交付"整体渲染 + 图片懒加载 + >200KB 折叠"；分段懒加载移 M4。
  8. **两端铰链避让差异**（C3）：Android foldingFeature bounds 精确避让 / 鸿蒙整边避让。
  9. **底部动作栏纯图标化**（B5 闭合）：文字标签改无障碍语义标签。
- 实施期新增偏离一律先登记本节再动码（对齐 02 §9.2 ADR 纪律）。
