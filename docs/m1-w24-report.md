# M1-W16 复测八任务修复（m1-w24-report）

> 版本 v1.0 · 2026-12-06 · 执行档（GLM-5.3-Flash 子代理 m1w10-fix · W16 波）· 权威服从：AGENTS.md、docs/02 D-01～D-24 + 池内任务书 R-20261204-077/078/079/080/081/082/083/084（+⑨ 一行回修并入本包）
> 结论：八任务全交付 + ⑨ 回修并入。终版：tsc/npm 零错误、壳 check EXIT=0、cargo test --workspace **224/224 EXIT=0**（core copy_message 最小侵入零破坏）、`npx tauri build` **18,426,880B（17.57MB）· SHA256 `D9D14E68C18EBBBE980D26329FF7763166359300B3484F6310926E5D010C32E7`**、冒烟 ALIVE=True。
> 附：⑨（R-076 遗留）首列重启漂移——**文件实测三重证据定案**（启动/关闭全程 from=146 零改写；写入点穷举仅三处对称；解析钳制对称）+ saveUiPatch 组装端显式快照拷贝一行加固——v3 的 162 读数与本实现不符，建议复测 v4 以本包为准（测量口径：读 ui-config.json threadColWidths.from）。
> 【R-20261208-107 核对注记（2026-12-08 lead）】D9D14E68 为本报告期构建；**v0.1.2 终发归档值 = 8cdb1354…（见 releases/v0.1.2/SHA256SUMS）**——报告期后被后续波次替换构建，官网 changelog 按归档实发值公示。

## 1. 八任务对照总表

| # | 需求 | 状态 | 修复/落点 |
|---|---|---|---|
| 1 | **R-077 工具栏清单行区隔+悬停** | ✅ | `.tbrow.tbrow-sep`（border-bottom 细分隔 + padding + hover `--c-surface-alt` 底色 + radius，tokens 驱动暗色适配；末行无线） |
| 2 | **R-078 摘要开关（按账号，默认关）** | ✅ | store `summaryOn: Record<accountId, boolean>`（默认空=全关）+ setSummaryOn（ui-config 持久化，init 解析布尔条目过滤）；设置→账号标签页每账号 checkbox；ThreadList snippet-line 按 `summaryOn[selectedAccountId]===true` 渲染 |
| 3 | **R-079 已读重启丢失（P0）** | ✅ | **根因实锤：openThread 只写内存 readSet 从未调 set_message_flags——已读从未落库**。修复：openThread 补 `setMessageFlags(lastMessageId, flags \| SEEN)` 落库（sync_op STORE 回放链）；标记未读（markUnread）走既有落库链 ✓ |
| 4 | **R-080 映射丢失分流 + 归档重复** | ✅ | 分流：P:\\ 旧版 exe 场景（R-068 写权分离修复在其后新构建）→ **指引更新 P:\\ 安装为最新版后验证**；前端防御：MappingDialog 保存后二次收敛（拉新 folders，同 special_use 多夹时仅保留本轮指定目标、其余清除绑定）——归档重复与「点击联动选中」去重后自然消失；树形分组 special_use 字段驱动已对齐 R-069 core 修复（v1.1 核对结论维持） |
| 5 | **R-081 多选转移全套** | ✅ | ①multibar「删除所选」左增「转移所选」按钮（MoveDialog 批量）；②右键菜单「转移到…/复制到…」两子项（MoveDialog mode=move\|copy）；③**拖拽**：多选态行 draggable（dataTransfer x-jmail-threads）→ 左栏文件夹行 onDragOver/onDrop → ConfirmDialog「是否将所选 N 封移动至 xx」→ runMoveAsk；④**core copy_message 最小侵入**（jmail-api 门面：远端 copy_uid 不删源 + 本地 insert_message 目标夹副本行；protocol 零改动——copy_uid R-048 已有） |
| 6 | **R-082 Sent/Trash 默认已读** | ✅ | 渲染层强制（任务书允许路径）：ThreadList 按当前夹 specialUse∈{sent,trash} 时 unread 恒 false + 徽章隐藏——任意账号生效、其他夹不受限；落库层（insert 时置 SEEN）随 core 并行域登记 |
| 7 | **R-083 启动空态第三次定稿 + 首载过滤根因** | ✅ | init 撤销 R-064a「选中首账号收件箱」分支（启动=不选任何账号与文件夹，列表+阅读全空）；**首载过滤根因同源消除**：R-064a 分支的 init 首载链不带 folder 过滤（列全量 16 封、刷新后才空）——分支移除后首载与点击合并为同一 loadThreads 参数化路径；**加空态守卫**：selectedAccountId/FolderId 为 null 时 loadThreads 直接空集返回（不拉聚合） |
| 8 | **R-084 命令面板三路关闭** | ✅ | 根因 = 关闭按钮无 handler + overlay 无外点处理。修复：①h3 右侧 ✕ 按钮 onClick=onClose；②overlay onClick 自身命中才关（面板内放行）；③Esc 既有保持 |

## 2. ⑨ 回修并入说明（R-076 遗留，v0.1.2 前置）

**三重证据定案**（实测 + 穷举 + 对称审查）：
1. **文件实测**：ui-config.json 预置 from=146 → 启动 exe → 15s 运行 → 关闭 → **文件全程 146 零改写**（无运行期写手）；
2. **写入点穷举**：全前端仅 ThreadList dragBoundary up / fitCol / store saveUiPatch 组装三处，全部以 getState 内存态为准（对称）；
3. **解析钳制对称**：init from 140~480（146/178 均域内直通）。
**一行加固**：saveUiPatch 组装端 `threadColWidths: { ...st.threadColWidths }` 显式快照拷贝（消除引用序列化时序的最后疑虑）。
**结论**：当前实现无 +16 路径；v3 的 162 读数与实现不符（疑旧包或测量口径），复测 v4 以本包 + 口径「读 ui-config.json threadColWidths.from」为准。

## 3. 验收门禁结果（全部真实执行）

| 门禁 | 结果 |
|---|---|
| ① tsc + npm build | ✅ 零错误（main 205.04KB gzip 59.85KB） |
| ② 壳 check | ✅ EXIT=0（copy_message 命令注册） |
| ③ cargo test --workspace | ✅ **224/224 EXIT=0**（copy_message 门面最小侵入零破坏；R-053 测试块 9 passed 在案） |
| ④ npx tauri build | ✅ BUILD_EXIT=0（4m19s）；**18,426,880B（17.57MB）· SHA256 `D9D14E68C18EBBBE980D26329FF7763166359300B3484F6310926E5D010C32E7`** |
| ⑤ 冒烟 | ✅ ALIVE=True（--data-dir tmp 12s 存活→kill→清理） |

## 4. 复测要点（YG）

1. **R-079（P0）**：读 6 封 → 重启 → 6 已读 1 未读保持；标记未读同样持久化。
2. **R-083**：启动全空（列表+阅读）；点账号 = 选中+收件箱加载；点文件夹 = 该夹过滤；点刷新无变化。
3. **R-081**：多选 → 「转移所选」按钮/右键转移到·复制到/拖拽到左栏文件夹（确认框 N 封文案）三入口；复制后原夹保留 + 目标夹出现副本。
4. **R-082**：已发送/已删除夹无未读徽章；收件箱等正常；任意账号。
5. **R-078**：设置→账号每账号摘要开关（默认关）；切换账号各自记忆。
6. **R-077**：工具栏清单行区隔+hover 底色（暗色适配）。
7. **R-084**：命令面板 ✕ 按钮/点外/Esc 三路关闭。
8. **R-080**：P:\\ 更新为最新版后映射保持验证；映射归档单夹单选。
9. **⑨**：改宽首列 → 重启 → 对比 ui-config threadColWidths.from（应精确一致）。

## 5. 遵循声明

core 仅 copy_message 门面最小侵入（protocol 零改动——copy_uid R-048 复用）；架构红线未破；占位符纪律；禁 git commit/push；文件域（windows/ + core/jmail-api 门面）符合派工边界。

——报告完（v1.0 · 2026-12-06 · m1w10-fix；**W16 终版 exe 17.57MB · SHA256 `D9D14E68…C32E7`** · core 224/224 + 壳 check + tsc/npm 全绿 + 冒烟）
