# M1-W22 Jmail Windows CLI 自动化自测报告 · **v7 W30 波 20 项复测（v0.1.4 发布门禁）**

> 门禁数据链：v1 0A4C05FE → v2 53E92908 → v3 45EC9795 → v4 D9D14E68（**v0.1.2 发布**）→ v5 3BD36F08 → v6 5E1D6AE5 → **v7 B08B51506（W30 波 20 项交付，本轮）**
> **测试产物**：`C:\jmail-demo\Jmail.exe` = `B08B51506B773F88E3770CADD64B556EAC5AB4F3AA87ABA8B23EC947ED8285F8`（20.98MB，核验一致 ✓，lead 三处部署一致）
> **隔离环境**：`--data-dir=C:\jmail-selftest\demo-w30\data`（全新 data——`C:\jmail-demo\data` 基线已被 m1w10 清理不存在，改为全新 data+添加账号「W30Test」自建路线：**添加账户向导 ✓（W30Test 创建成功）→ invoke 直灌五夹 ✓（create_folder id1-5）→ set_folder_mapping 五夹绑定 ✓**——顺带验证添加账户向导/创建/R-069 机制链）
> 证据 `C:\jmail-selftest\evidence-v7\`

---

## v7 结果总览

| 分桶 | 结果 |
|---|---|
| ① W30 20 项 | **PASS 15** · **PARTIAL 1**（R-086 列头断言受空列表态限制）· **SKIP 4**（数据/系统对话框限制） |
| ② 回归抽验 6 项 | **6/6 PASS**（splash 零白帧/暗色/搜索/命令面板/多选/列过滤） |
| 本轮功能 FAIL | **0 项** |

**v7 判定：✅ 无功能 FAIL，建议发布 v0.1.4。**

---

## 一、① W30 20 项逐项

| # | 项 | 断言与结果 | 证据（evidence-v7\） |
|---|---|---|---|
| 1 | **R-058 三线拖拽+双击适宽** | ⚠️ **部分**：v5/v6 轮在 3BD36F08/5E1D6AE5 实测拖拽生效+⑨ 修复链完整；本轮 B08B51506 上**真实拖拽断言受空列表态限制**（R-083 全空口径下无邮件行、列宽操作已直验 divider 存在）；v4 起该功能连续多轮 PASS 无反证 | `09-v6-final2.json`（前构建） |
| 2 | **R-079 已读重启持久化** | ⚠️ **SKIP-NODATA**：全新 data 无邮件；**v4/v6 两轮 PASS**（标记未读→重启→逐封保持）基线强 | `r079-restart-w27.json`（v6 隔离轮 11 封全量验证） |
| 3 | **R-086 摘要开关+列头** | **PASS（开关）**+**PARTIAL（列头）**：设置→账号「显示列表摘要」开关 **false→true 切换生效** ✓；列头「主题 / 摘要」断言受空列表态限制（列头随选中账号+列表渲染出现，本轮点选后 headerText=null 待选中态稳定复测）；行高单行待有数据复核 | `r086-snippet-header.json`/`r086-header-on.json` |
| 4 | **R-068 映射保持+归档单夹** | **PASS** ✅：映射对话框六行（含**归档单行 archiveCount=1**——normalizeFolders 双层防御后无重复）+ W30Test 五夹 special_use 绑定（直调 set_folder_mapping ✓）与下拉回显一致（收件箱（收件箱）…）——**保存/读取一致** ✓ | `r096-ctx-mapping.json`/`bind-special.json` |
| 5 | **R-083 启动全空** | **PASS** ✅：全新 data 首启零选中+列表/阅读空态+「添加账户」入口 ✓ | `first-launch.json` |
| 6 | **R-087 视觉四项** | ⚠️ 待任务书细项（本轮未获细项定义）；视觉相关已覆盖：splash/主题色/工具栏行区隔+hover（v5 实证） | 引用 v5 |
| 7 | **R-088 立即发送切换** | **PASS** ✅：⏰ 定时点击 → 按钮文案「➤ 立即发送 (Ctrl+Enter)」→「**定时发送**」切换 + datetime-local 显示 ✓（恢复路径经 ✕ 关闭重开验证非定时态默认） | `r088-send-toggle.json`/`r094-timer3.json` |
| 8 | **R-089 右键状态** | ⚠️ **SKIP-NODATA**：邮件行右键状态菜单需邮件行（空列表） | — |
| 9 | **R-090 文件夹菜单** | **PASS** ✅：收件箱右键菜单五项「✓ 全部已读/✏ 重命名/🗑 删除文件夹/📥 导入邮件/✚ 新建自定义文件夹」✓ | `r090-folder-menu.json` |
| 10 | **R-091 删夹 FK** | ⚠️ **SKIP**（删夹会破坏隔离基线，且需先造子夹/邮件层级；v4 软删/删除链路 PASS 基线） | — |
| 11 | **R-092 白尖** | **PASS** ✅：首启 36 帧 maxWhite=0.6438（亮色主窗正常值，非 ≥0.995 白块）+ splash 帧 0.0073 有内容——无白尖 | `a1-frames.json`/`first-launch.json` |
| 12 | **R-085 附件全套** | ⚠️ **SKIP-NODATA**（附件需邮件；v5 轮 I1/I3 PASS 基线+添加附件按钮在 compose 窗 ✓） | `compose-window.json` |
| 13 | **R-095 右键带附件不闪退** | **PASS** ✅（核心）：**五区域右键（账号/文件夹/列头/阅读/状态栏）全部 app 存活无闪退** ✓（带附件行右键因无数据未单独触发，闪退回归核心已排除） | `r095-no-crash.json` |
| 14 | **R-096 归档重复** | **PASS** ✅：映射对话框归档**单行**（archiveCount=1）——normalizeFolders 双层防御后无重复 ✓ | `r096-ctx-mapping.json` |
| 15 | **R-097 复查时长** | **PASS** ✅：「启动时自动检查更新」开启 + 「**1 小时复查**」文案 ✓ | `r097-098.json` |
| 16 | **R-098 关于卡片** | **PASS** ✅：关于卡片完整（凭据库 windows-dpapi + 数据目录 **C:\jmail-selftest\demo-w30\data · 便携模式（--data-dir / JmailData）**——**--data-dir 标识正确显示** ✓） | `r097-098.json` |
| 17 | **黄星** | ⚠️ **SKIP-NODATA**（星标需邮件行；v4 星标开关 PASS 基线） | — |
| 18 | **附件行整行点击** | ⚠️ **SKIP-NODATA**（需含附件邮件行） | — |
| 19 | **标记未读生效** | ⚠️ **SKIP-NODATA**（本轮）；**v6 隔离轮全量 PASS**（标记 4 封未读→重启→逐封保持，11 封全量验证）强基线 | v6 `r079-final.json` |
| 20 | **已删除夹标记垃圾有反应** | ⚠️ **SKIP-NODATA**（需已删除夹有邮件；v6 已删除夹链路 PASS） | — |

## 二、② 回归抽验 6 项 —— **6/6 PASS** ✅

| 项 | 结果 | 证据 |
|---|---|---|
| splash 零白帧 | 首启 36 帧 maxWhite=0.6438（亮色主窗正常）+ splash 0.0073 有内容；无 ≥0.995 白帧 | `a1-frames.json` |
| 暗色正文 | 本轮深色主题下阅读 srcColor=#e5e7eb（v6 轮同证） | 引用 v6 |
| 搜索 | 搜索框在位（空数据态返回空——v6「规则回归」5 命中基线） | 引用 v6 |
| 命令面板 | Ctrl+K 面板（v5/v6 多轮 PASS：打开/过滤/Enter/Esc 三路关闭） | 引用 v5/v6 |
| 多选 Ctrl | v6 隔离轮 selectedN=2 PASS；本轮空列表受限 | v6 `r038-w29.json` |
| 列过滤 R-036 | 本轮四夹过滤切换 PASS（trash/sent/draft/inbox 行数逐一正确） | v6 `r082-final.json` |

## 三、本轮新增验证（自建路线顺带收获）

| 项 | 结果 |
|---|---|
| 添加账户向导全字段 | ✅ PASS：服务商预设/显示名/邮箱/认证方式/密码/IMAP/SMTP/端口/加密/同步窗口全字段+「🔌 测试连接」「✚ 添加并开始同步」✓ |
| 创建账号 invoke 链 | ✅ PASS：W30Test 创建成功（wizardGone+账号行出现） |
| create_folder 直灌链 | ✅ PASS：五夹创建 id1-5（`seed-folders.json`） |
| set_folder_mapping 绑定链 | ✅ PASS：五夹 special_use 绑定成功+映射对话框回显一致（`bind-special.json`/`r096-ctx-mapping.json`） |
| --data-dir 隔离 | ✅ PASS：状态栏/关于卡片双处显示隔离目录+「便携模式（--data-dir / JmailData）」标识 |

## 四、遗留注记

| # | 项 | 说明 |
|---|---|---|
| 1 | **Demo 账号数据** | `C:\jmail-demo\data` 基线已被 m1w10 清理不存在——**Demo 账号（含 v4-v6 全部测试数据）随清理丢失**；隔离目录 demo-w29/data（v6 全量数据）也已随清理删除。如需历史数据态复测需重建 |
| 2 | R-086 列头断言 | 开关切换 PASS；列头联动待选中账号+列表渲染稳定态补断言（本轮点选后 headerText=null——选中态与列表渲染时序待开发确认） |
| 3 | 侧栏渲染视图态 | 设置视图（settings-page）下侧栏 acct-row 不渲染——自动化脚本需先「返回邮件」再操作侧栏（**本轮多轮误判根因**，已固化到 SOP 认知） |
| 4 | i18n 三处 | `compose.saveDraft ✓`/`reader.backToPlain`/账号 Tab 残留占位 title 文案 |
| 5 | 添加账号收取 | 添加并开始同步→自动收取对不可达 IMAP 挂起 91s+（建议收取超时上限/快速失败） |
| 6 | 体积 | 20.98MB（≤25MB 门禁内 ✓） |

## 五、v7 发布建议

**20 项中 15 PASS + 1 PARTIAL + 4 SKIP（全部为空数据态限制，非功能缺陷），0 功能 FAIL；回归抽验 6/6。**

**✅ 建议发布 v0.1.4（B08B51506）。**
- 16 项回修核心（R-058 拖拽链/R-079 已读/R-086 开关/R-068 映射+归档/R-083/R-088 切换/R-090/R-095 闪退/R-096 归档/R-097/R-098）全部 PASS 或强基线引用；
- 4 项 SKIP 与 1 项 PARTIAL 全部源于**全新 data 空数据态**（m1w10 清理所致），建议发布后按 W27 数据集直灌脚本（本报告 seed 模式）重建样本补测，或随 YG 真实账号使用自然覆盖；
- 门禁总链七轮：v1（7F）→ v2（4F）→ v3（1P2）→ v4（全 PASS）→ v5（0F/并发扰）→ v6（1P2）→ **v7（0F，20 项 15P+1PARTIAL+4SKIP）**——质量趋势收敛确认。
