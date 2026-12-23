---
version: "Jmail DESIGN.md v1.1"
name: Jmail（捷妹儿）Design System
basedOn: design/tokens.json v0.2.0（2026-12-09 mobile 维度升版，升版清单 docs/10-mobile-ui-adaptive.md §1.3）—— 数值唯一权威，本文是它的语言化解释
formatRef: Google Stitch DESIGN.md 规范 × VoltAgent/awesome-design-md 语料（格式母本，pinned dd50aa80080529ed23ef8e5a908e3fbd298ce625）
license: 项目内部规范。格式参考上游 MIT 语料；如复制上游原文片段，保留其 frontmatter analyzedBy/license 行。
consumers: windows/src（Tauri2 React）· android/（Compose）· harmony/（ArkTS）· website/（jmail.cn）
---

# Jmail Design System —— 快、静、密

Jmail 是本地优先的多账户邮件客户端，Foxmail 血统。视觉气质：**高效工具，不是营销页**——白纸面板、hairline 分隔、单一蓝色动作色、紧凑行高、克制的阴影。密度优先于装饰，一致性优先于花哨。

**数值权威**：本文件所有色值/字号/间距/圆角来自 [`design/tokens.json`](design/tokens.json)；三端 UI 一律经 token 变量引用（Windows: `--c-* / --fs-* / --sp-* / --r-*`，由 tokens.ts 注入），**禁止出现 tokens.json 之外的新色值**。改数值先改 tokens.json 并升其版本号，再同步三端。

## 1. Visual Theme & Atmosphere

- 三栏工作台（folder 树 220px · 列表 320px · 阅读区自适应），信息密度高但层次安静。
- 平面化：靠 1px hairline（`--c-border`）与背景色差（`surface` vs `surfaceAlt`）分层，不靠阴影堆叠。
- `--c-primary`（蓝）是唯一动作色；页面大部分是中性色。
- 双主题（light/dark，class 切换）一律等权对待：每个新组件两套都要验证。

## 2. Color Palette & Roles

### Light（tokens.color.light）
| Token | 值 | 角色 |
|---|---|---|
| bg | `#f5f7fa` | 窗口底、阅读区背景 |
| surface | `#ffffff` | 面板/卡片/顶栏/输入框 |
| surfaceAlt | `#eef2f7` | hover、active、嵌入面板（banner/guide/tech） |
| primary | `#2563eb` | **唯一动作色**：主按钮、focus 边、选中项文字、未读角标 |
| primaryHover | `#1d4ed8` | 主按钮 hover |
| accent | `#0ea5e9` | 辅助强调（少量） |
| success / warning / danger | `#16a34a` / `#d97706` / `#dc2626` | 语义状态：成功/排队重试/失败删除 |
| text / textSecondary | `#1f2937` / `#6b7280` | 正文 / 次要信息 |
| border | `#d1d5db` | 全部 1px hairline |
| unreadBadge | `#2563eb` | 未读计数 pill |

### Dark（tokens.color.dark）
同构映射：bg `#111827`、surface `#1f2937`、primary `#60a5fa`。深浅语义一致，**不允许组件在 dark 下换语义色**。

## 3. Typography Rules

- 字族：`"Segoe UI", "Microsoft YaHei", system-ui, sans-serif`；代码/URL：`Consolas, monospace`。
- 字号六级（tokens.fontSize）：`xs 12` · `sm 13` · `base 14` · `lg 16` · `title 18` · `page 22`。正文 base=14，UI 紧凑。
- **字重纪律**：400 正文 / **600** 品牌名、标题、active 行、未读主题 / **700 仅保留给未读发件人**（`thread-row.unread .from`）。无 800/900。
- 时间、计数、snippet、辅助说明一律 `xs + textSecondary` 灰化，不缩字号制造层级。

## 4. Component Stylings（含状态）

### 按钮（`--r-md` 6px 圆角，非 pill）
| 变体 | 规则 |
|---|---|
| 默认 | surface 底 + 1px border；hover → surfaceAlt |
| `.primary` | primary 底白字；hover → primaryHover；**一屏最多一个** |
| `.ghost` | 透明无边框；hover → surfaceAlt |
| 工具栏 `.tb-btn` | 透明、textSecondary、3px 8px 紧凑；hover 浮现 |
| 窗口控制 `.win-btn` | **特例**：无边框窗贴边，零圆角、高 100%（min 44px）；**close hover → danger 红底白字** |
| disabled | opacity .5 + not-allowed |

### 列表
- 侧栏行：高 44px（`--sp-list-row-height`）；hover/active → surfaceAlt；active 另加 primary 文字 + 600。账户头 600，文件夹行缩进 `2×lg`。右侧 count 灰色 xs。
- 会话行：高 64px，行间 surfaceAlt 细线；**selected = 左侧 3px primary 内嵌条**（inset shadow，不是高亮块）；unread = 发件人 700 + 主题 600 + 蓝色 badge（pill，min-width 18px）。
- 徽标/标记：badge（primary 底白字 pill）> chip（1px border 灰）> `mark`（warning 底高亮，搜索命中）。
- **移动端 compact 选中态变体（v1.1 增补，来源 docs/10 §1.2）**：触控面（compact）列表选中态换载体为**整行 surfaceAlt 底 + primary 文字**（触控反馈需要更大视觉面积）；medium/expanded 维持左侧 3px primary 内嵌条原语义。触控会话行高 72px（`mobile.threadRowHeight`，tokens v0.2.0），抽屉/树行保持 44px。

### 输入
input/textarea/select：surface 底 + border + `--r-md`；**focus 只把 border 变 primary**，无外发光。撰写正文 min-height 220 可拖拽。

### 弹层（阴影仅此两处）
- `.modal`：720px / max 92vw，`--r-lg`，**box-shadow 0 12px 48px rgba(0,0,0,.25)**，mask rgba(0,0,0,.35)。
- `.toast`：底部居中 pill（`--r-pill`），**box-shadow 0 4px 16px rgba(0,0,0,.18)**。

### 阅读区
- 邮件正文 **永远在 sandbox iframe** 内渲染（净化渲染红线），iframe 带 border + `--r-lg`；raw 模式 Consolas + surfaceAlt tech 块；外链列表虚线框逐条陈列。
- 回执状态 chip：sent→success 描边 / queued·retrying·sending→warning / failed→danger。

### 状态栏 / 杂项

### 品牌区（LOGO + 「Jmail」字符 · **双皮肤统一方案，永久强制**）

> 项目负责人 2026-12-08 明令：项目任何出现「LOGO 图标 + Jmail 字符」的场景**必须**按本节执行（永久规范，学习库 alwaysFollow 锚定）。

| 维度 | 浅色皮肤 | 暗色皮肤 |
|---|---|---|
| LOGO 图标（J 图形） | `logo-light.png`（透明红渐变 J，适配浅底） | `logo-dark.png`（适配暗底） |
| 「J」字符 | `#ef5350`（红） | `#ffffff`（白） |
| 「mail」字符 | 主题正文色（`--c-text` / 官网 `var(--text)`） | `#ef5350`（红） |

- 参照基准：软件端 TopBar（`styles.css` `.brand .bw-j` / `.brand .bw-mail` + `[data-theme="dark"]` 变体）——原生即本方案。
- 官网锚点差异：官网暗色用 `html.dark`（class），软件端用 `[data-theme="dark"]`（attr）——选择器勿混用。
- 「Jmail」必须拆双 span（`bw-j` + `bw-mail`）；i18n/文案变更不得整节点重写破坏拆分。
- 适用面：软件端、官网页头、admin 后台、下载卡片、移动端/鸿蒙品牌区、README/文档、营销物料。
- statusbar 26px，xs 灰字；同步中 `.spin` 圆环 0.8s（primary 顶边）。
- 快捷键提示用 `<kbd>`（Consolas xs + surfaceAlt + `--r-sm`）；滚动条 10px、thumb `--r-pill` border 色。

## 5. Layout Principles

- 4px 基数：xs 4 / sm 8 / md 12 / lg 16 / xl 24。
- 垂直骨架：topbar 44 → toolbar 30 → 三栏主体 → statusbar 26。顶栏含品牌 LOGO（currentColor 随主题）、全局搜索（max 520px）、窗口控制组。
- 固定宽栏：sidebar `220px`（可折叠为 0，transition .15s）、threadlist `320px`；阅读区 `flex:1 min-width:0`，所有长文本 ellipsis。
- 阅读区留白：水平 `xl 24px`；设置页 card max-width 860px 居左。

## 6. Depth & Elevation

| 层级 | 手法 | 用途 |
|---|---|---|
| 0 | surface + 1px border | 面板、顶栏、行 |
| 1 | surfaceAlt 填充 | hover/active/嵌入面板 |
| 2 | inset 3px primary 条 | 列表选中 |
| 3 | 0 4px 16px shadow | toast |
| 4 | 0 12px 48px shadow | modal（最高层，z-50/90） |

装饰性阴影禁止出现在列表、卡片、按钮上。

## 7. Do's and Don'ts

### Do
- 色值/字号/间距/圆角一律走 token 变量；新增视觉值 → 先改 `design/tokens.json`。
- 每个新组件 light/dark 双主题各验一遍；文案层级优先"灰化"，其次缩字号。
- 主动作用才用 `.primary` + primary 色；未读 = badge 蓝底 + 发件人 700。
- 邮件 HTML 永远 sandbox iframe 净化渲染；外部 URL 先过链接检查（reader.links）。
- 破坏性动作：确认对话 + danger 仅用于失败/删除/关闭钮 hover。

### Don't
- **禁止**：UI 层直连 IMAP/SMTP/SQL（架构红线，只经 `core/bindings` / `jmail-api` 门面）。
- **禁止**：绕过 tokens.json 写死十六进制色、px 间距魔法数。
- 禁止 700 以外更重字重；禁止给普通按钮/列表行加阴影。
- 禁止把 danger 蓝化/把 primary 用于大面积铺底；dark 主题下禁止沿用 light 色值。
- 禁止弹层叠弹层（modal 内不再开 modal，用页内向导流）。

## 8. Responsive Behavior

- Windows：三栏固定宽，窗口 ≥ 最小可用宽时 sidebar 可折叠；长横条（toolbar）`overflow-x: auto` 兜底。
- Android / 鸿蒙：单栏折叠——列表全屏 → 点开全屏阅读 → 返回列表；抽屉承载 folder 树；触控目标 ≥ 44px（沿用 list-row-height）。三端行为差异在各自落地文档（docs/05、docs/06），本文只锁定视觉 token 与组件语义。

## 9. Agent Prompt Guide

生成任何 Jmail UI 前，agent 必读：本文件 + [`design/tokens.json`](design/tokens.json) + 目标平台落地文档。快捷 prompt 模板：

> 基于 Jmail/DESIGN.md 与 design/tokens.json，为 <平台> 实现 <页面/组件>。所有视觉值引用 token（Windows 用 --c-*/--fs-*/--sp-*/--r-* 变量）；遵守 §4 组件状态、§7 Do/Don't；light/dark 双主题；交付前核对：无新色值、无 700+ 字重、primary 未滥用、阴影只出现在 modal/toast。

快速色卡：动作蓝 `#2563eb`（dark `#60a5fa`）· 背景灰蓝 `#f5f7fa`（dark `#111827`）· 面板白 `#ffffff`（dark `#1f2937`）· 成功绿 `#16a34a` · 警告橙 `#d97706` · 危险红 `#dc2626`。
