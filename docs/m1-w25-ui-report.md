# M1-W25 前端域能力补全报告（R-20261204-052 Pro roadmap·前端侧全量）

> 波次：M1-W25 · 执行：m1w25-ui-features（GLM-5.3-Flash 执行档）· 日期：2026-12-06
> 范围：`windows/src/src/` 全部 + `docs/m1-w25-ui-report.md`（本报告）；core/、src-tauri/ 零改动（并行 core 代理在改 core，本波纯前端）。

## 1. 门禁证据（全绿）

| 门禁项 | 结果 | 证据 |
|---|---|---|
| tsc 零错误 | ✅ | `npm run build`（tsc && vite build）退出码 0，零 error |
| vite 构建通过 | ✅ | 82 modules transformed，`main-D_JdxLKC.js 226.67KB (gzip 66.03KB)`，构建零警告 |
| dist 冒烟断言 | ✅ 21/21 | 六任务标记（三语词条/常量/类名/URL/API 名）在产物中逐一命中；main bundle SHA256 `7FE9BC17085CE1F25F3A988E1DCA4BB220815825CCFB76CFE8FD4EC2885D4F11` |
| 静态服务探针 | ✅ 3/3 | http.server 驱动 dist：`/`=200 · `/unlock.html`=200 · `/assets/main-D_JdxLKC.js`=200 |
| i18n 三语 | ✅ | zh / zh-TW / en 三字典各补 64 条 W25 词条（尾部 W25 块，注释分隔） |
| 暗色适配 | ✅ | 新增样式全部走 `var(--c-*)` 变量（`.rule-form` 背景=surface-alt 等），零新硬编码色值 |
| tokens 纪律 | ✅ | 预设色板 = `accountColorPalette` 同源 6 色（零新色值）；自定义色为用户选值（运行时注入，属 tokens 机制内的用户数据通道） |

附带修复（同文件域既有缺陷）：`styles.css` `.main-bottom .meta-value` 的 `textOverflow` 笔误 → `text-overflow`（W14 遗留，构建期 esbuild 警告消除）。

## 2. 六任务对照

### T1 过滤规则设置页 ✅（管理面完整；执行引擎待 core 接线）

- **入口**：设置中心新增「过滤规则」Tab（七 Tab：常用/账号/**过滤规则**/写邮件/网络/**安全**/高级）。
- **列表**：每条规则 = 启用 checkbox（即时生效+落盘）· 名称（未命名回退）· 条件摘要（`且` 连接）· `→` 动作摘要（文件夹名实时解析）· 编辑 · 删除（两击确认，防误删）。
- **表单**：多条件 AND（发件人包含/主题包含/有附件 三类；有附件类免关键字）；条件可增删（≥1）；动作单选 = 移动到文件夹（下拉）/标记已读/标记星标/删除；「移动」动作强制选目标夹（校验 `rules.needFolder`）；名称可选。
- **模型**：`api/types.ts` 新增 `MailRule / RuleCondition / RuleCondField / RuleActionKind`（含注释对齐说明：core 门面交付后换 `rules_*` invoke、字段对齐门面 DTO）。
- **持久化**：`store.rules` + CRUD（`addRule/updateRule/removeRule`）→ `ui-config.json rules` 字段（随数据目录便携）；载入时逐条形状校验（action 枚举/conditions 数组/hasAttachment 归一化），损坏条目静默丢弃。
- **mock 占位标注**：`rules.pendingCore` 词条在页内显式提示「执行引擎待 core 门面接线后生效」；core 侧 `jmail-rules` 引擎已存在但壳侧无 `rules_*` 命令（本轮 grep src-tauri 证实零匹配），故 CRUD 为前端本地闭环。

### T2 账户数 5 上限 ✅

- `AccountWizard`：`overLimit`（accounts ≥ `FREE_ACCOUNT_LIMIT=5`）时**表单整体替换为拦截态**（原仅禁用按钮+提示条，本轮升级为强拦截）：🚫 提示「免费版最多 5 个账户，Pro 不限。」+ 说明 + **⭐「前往 jmail.vip 了解 Pro」**按钮（`api.openExternal("https://jmail.vip")` 走壳侧系统浏览器）。
- 文案三语全补；原 `wizard.accountLimit` 词条就地升级为新口径（三处旧文案替换，W25 块内不重复定义）。
- 既有 `m-foot` 添加按钮 `disabled={adding || overLimit}` 双保险保留。

### T3 自定义主题色 ✅

- **入口**：设置→常用→外观（主题/语言/布局之下）新增「自定义主题色」卡。
- **色板**：预设 6 色（`primaryPalette` = `accountColorPalette` 同源）+ 原生 `<input type="color">` 自定义 picker + 「恢复默认」。
- **生效机制**：`tokens.ts` 新增 `setCustomPrimary/getCustomPrimary/shadeHex`；`applyTokensToDom` 在全量注入后覆盖 `--c-primary` / `--c-primary-hover`（shadeHex 派生：亮色主题暗化 16%、暗色主题亮化 18%——与 tokens 原生 hover 方向一致）/ `--c-unread-badge`。
- **持久化**：`localStorage "jmail.customPrimary"`（HEX6 校验）；主题切换（`applyTokensToDom(s.theme)` 每次重注入）后覆盖保持——深浅两主题即时适配。
- **即时预览**：选择即重调 `applyTokensToDom(s.theme)`，按钮/链接/焦点边框/选中态/未读徽章全站即时变色。

### T4 智能通知 ✅（前端 Notification API 正式兜底）

- **触发链**：`store.syncAccount` / `syncAllAccounts` 起始记录 `syncEvents` 基线下标 → 同步完成切片统计 `MessageFetched` 事件数 > 0 且开关开 → `fireNewMailNotification(n)`。
- **通知通道**：浏览器 `Notification` API（WebView2 支持；**Tauri notification plugin 属 M2 出局项，本轮以 Notification API 为正式兜底通道**——探测 `'Notification' in window`，权限 `default` 时首次触发即请求）。
- **点击聚焦**：`note.onclick` → `@tauri-apps/api/window getCurrentWindow().show() + setFocus()`（非 Tauri 环境静默）。
- **开关**：设置→常用→「智能通知」卡（默认**开**；`ui-config notifyOn` 持久化；首开即预请求权限，避免首轮同步才弹授权）。
- **状态提示**：不支持 / 权限被拒 / 就绪三态文案。
- **口径注**：壳侧 `sync-event` 流无 pulledNew 汇总字段，n = 本轮 `MessageFetched` 事件计数（近似新邮件数，报告如实标注）。

### T5 追踪像素报告 ✅（最小版：阅读窗标注）

- **统计**：`ReaderPane.countTrackers(safeHtml)` 纯静态分析净化 HTML（零执行）：`remote` = 携带 `data-jurl` 的 `<img>` 总数；`pixel` = 具 1x1 特征子集（width/height 属性或内联样式为 0/1px）。
- **标注**：阅读窗 actions 行 `⚠ 此邮件含 {n} 个追踪像素` chip（`tracker-chip` 警示色走 `--c-warning`）+ title 详解（含「远程图片默认已阻断」提示）。
- **hooks 纪律**：`useMemo` 前移至条件 return 之前（React #310 一致性，沿用 W15 注记口径）。

### T6 生物识别前端预留 ✅

- **设置→安全 Tab**（新增第七 Tab）：「Windows Hello 解锁」卡——WebAuthn `isUserVerifyingPlatformAuthenticatorAvailable()` 探测；不可用时开关灰化 + unavailable 文案；开启 = `localStorage "jmail.helloUnlock"` + `ui-config helloUnlock` 双落盘 + toast 确认。
- **解锁窗接入点**：`src-unlock/unlock.tsx` 新增 Hello 按钮（**偏好开 + 平台认证器可用双条件才显示**）——点击 `invoke("hello_unlock")`（约定命令名，**实际认证调用待壳侧 plugin/W24 协调交付**；命令缺席时 catch 内显示协调提示，不崩窗）。偏好读取走既有 `ui_config_get`（解锁前可用，零新命令）。

## 3. 依赖 core/壳侧项清单（待接线）

| # | 依赖项 | 前端现状 | 接线点 | 依赖方 |
|---|---|---|---|---|
| 1 | 规则 CRUD 门面用例（`rules_list/create/update/delete`） | 本地 ui-config 闭环 + 页内 `rules.pendingCore` 标注 | `api/client.ts` 增 `rules_*` invoke → `store` CRUD 换门面调用；`MailRule` 字段对齐门面 DTO | core 并行代理（jmail-rules 用例）+ 壳侧命令 |
| 2 | 规则执行引擎挂接（收信链应用规则） | 仅管理面；引擎存在但未挂收信链 | core 收信流程按规则求值（前端零改动，动作语义：moveTo/markRead/star/delete 已与模型对齐） | core 并行代理 |
| 3 | Tauri notification plugin（M2 出局项） | Notification API 兜底已全功能 | 可选：plugin 就绪后替换通道获得托盘级通知 | 壳侧 M2 |
| 4 | `hello_unlock` 壳命令 + Windows Security API | unlock 窗按钮 + invoke 接入点（命令缺席有提示） | 壳侧实现命令 → 前端零改动生效 | 壳侧 plugin / W24 协调 |
| 5 | 智能通知精确计数（pulledNew） | MessageFetched 事件计数近似 | 壳侧事件流透传 SyncReportDto.pulledNew 后改精确口径 | 壳侧 |

## 4. 改动清单（14 文件，全部在授权文件域内）

| 文件 | 改动 |
|---|---|
| `src/tokens.ts` | 自定义主题色：setCustomPrimary/getCustomPrimary/shadeHex/primaryPalette + applyTokensToDom 覆盖注入 |
| `src/api/types.ts` | MailRule/RuleCondition/RuleCondField/RuleActionKind（MsgFlags 镜像值零改动） |
| `src/store.ts` | rules/notifyOn 状态 + CRUD + init 载入校验 + saveUiPatch 组装扩充 + 同步链通知钩子 + fireNewMailNotification |
| `src/components/RulesView.tsx` | **新增**：规则列表 + 新建/编辑表单 |
| `src/components/SettingsView.tsx` | 七 Tab 扩展 + CustomColorCard/NotifyCard/SecurityCard 三新卡 + rules/security Tab 渲染 |
| `src/components/ReaderPane.tsx` | countTrackers + trackers useMemo + actions 行标注 chip |
| `src/components/AccountWizard.tsx` | overLimit 拦截态 + jmail.vip 升级引导 |
| `src/src-unlock/unlock.tsx` | Hello 按钮 + 偏好/可用性探测 + hello_unlock 接入点（任务书 T6 点名 unlock.html，源文件在此） |
| `src/i18n.ts` | 三语各补 ~64 条 W25 词条（含 wizard.accountLimit 三处口径升级） |
| `src/styles.css` | color-swatch*/rule-*/tracker-chip/wizard-limit 样式 + textOverflow 笔误修复 |
| `dist/*`（构建产物） | 本次 `npm run build` 输出（非手改） |

## 5. 遗留与建议

1. **规则执行端到端**：待 core 并行代理交付门面用例后接线（§3#1/#2），接线后本波 CRUD 无需改 UI。
2. **独立追踪像素统计入口**（设置或工具区汇总页）：任务书允许最小版，本轮交付阅读窗标注；汇总入口列 M2 随隐私报告页一并做。
3. **账户上限 Pro 态**：`FREE_ACCOUNT_LIMIT` 前端常量口径；VIP 会话态接入后（R-050 VIP 体系）可按会员态放行（预留点 = AccountWizard `overLimit` 判定处）。
4. **unlock 窗三语**：该页沿用 W15 中文内联视觉族口径（非 i18n 管辖），Hello 按钮文案同族；如后续统一三语再迁。
5. **git**：按约束零 commit/push。

## 6. 结论

R-052 前端侧六任务全量交付：管理面/拦截/主题色/通知/像素标注/Hello 预留全部可用且三语完整、暗色适配、tokens 纪律零违反；core 依赖项全部显式占位并留接线点，前端门禁全绿（tsc 0 错误 + 构建零警告 + 冒烟 21/21 + 服务探针 3/3）。
