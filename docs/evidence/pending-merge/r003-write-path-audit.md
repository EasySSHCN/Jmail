# R-003 写路径审计（口径已改：不做缺陷推定）

> 角色：离线代码审计子代理（r003-replay-audit）。只读核对，**未运行任何 cargo/gradle/hvigor 构建或测试，未使用 adb/hdc，未修改任何生产代码或文档**。
> 时点：2026-12-12 14:0x（Asia/Shanghai）。上游指令：LEAD 已核实写动作于 2026-12-12 09:17:55 真机取证成立，本报告转为「池条目回写 + 口径一致性核对」。
> 证据标注：**【观察】**= 直接读到文件/代码原文；**【推断】**= 由多处观察合成；**【未知】**= 本次无法证实。

---

## 0. 判定摘要

- **判定：写路径无缺陷。**【观察】+【推断】
  - 【观察】`docs/evidence/pending-merge/w17-mock-imap.log`（27 行 / 1,296 B）第 24 行与第 26 行原文：
    `A0006 UID STORE 4 FLAGS.SILENT (\Seen)`、`A0007 UID STORE 4 FLAGS.SILENT (\Flagged)`——星标（`\Flagged`）确实抵达服务端。
  - 【观察】同一文件两段会话的标签均为 `A0001`，第二轮从 `A0001` 重新计数；`v081-write-action-VERIFIED.log`（2,931 B）记录 `09:17:35 A0001=1 STORE=0` → `09:17:55 A0001=2 UID STORE=4`，**A0001 由 1→2 即第二轮 full_sync 已发生**，与"回放发生在 full_sync 收尾"的代码事实吻合。
- **代码链（精确行号；纠正 `conformance-matrix-v081.md:104` 的三处偏移）**【观察】：
  1. UI：`android/app/src/main/kotlin/com/jmail/app/ui/read/ReadScreen.kt:279-288`（卡片星标）、`:362`（「更多」菜单星标）
  2. 仓储：`android/.../data/MailRepository.kt:221-225`（`setMessageFlags` → `CoreRuntime.call { c.setMessageFlags(...) }`）
  3. 门面入队：`core/crates/jmail-api/src/lib.rs:2997`（函数入口）→ **`:3009-3015` 才是 `push_sync_op(..., SyncOpType::Flags, ...)`**
  4. 调度：`core/crates/jmail-sync/src/engine.rs:210` `full_sync`；**`:417` 才是 `self.replay_pending_ops()` 调用点**（`:411-414` 是 `cfg!(debug_assertions)` 探针 `[JMAIL-PROBE] replay-start`）
  5. 回放判据：`engine.rs:940-951`（attempts 预算）→ `:952-973`（payload 完整性）→ **`:974-1009`（folder 行存在 + `uidvalidity` 同代，否则 `Failed` 不重试）**→ `:1011-1014`（同夹只 SELECT 一次）→ **`:1015-1018` 组装 `FLAGS.SILENT (...)` 并 `store_flags`**（矩阵写 `:1008`，偏移 10 行）
  6. 协议：`core/crates/jmail-protocol/src/imap.rs:659-661` → 实际命令 `UID STORE {uid_set} {query}`。
- **为什么早期窗口"点星标后两轮同步都没有 UID STORE"在现有设计下**可解释**：回放只挂在 **full_sync 收尾**（`engine.rs:444-446` 注释明确"IDLE 增量轮不回放"），前台手动同步路径在该 debug 包被代码级禁用（F5/Ctrl+K 受 `desktopEq` 守卫、`input swipe` 不触发 PullToRefreshBox，见矩阵 `:104` 前置失败记录），因此必须等 WorkManager 周期轮——09:17:55 正是该轮。【观察】+【推断】

---

## 1. 五动作的服务端语义分层（依据：ADR v0.2b / docs/07 / 代码）

| 动作 | 入口 file:line | core 路径 | 是否必须下发 IMAP | 依据 |
|---|---|---|---|---|
| 回复 / 转发 | `ReadScreen.kt:277-278`、`:326-334` | ComposeScreen → `saveDraft`/`sendMailWithAttachments` → outbox → SMTP | **否**（IMAP 侧仅在发送成功后后台 `APPEND` 到 Sent，非 UID STORE） | docs/07 §5（`:120` "成功后后台 APPEND 副本到 Sent"） |
| 星标 | `ReadScreen.kt:279-288`、`:362` | `lib.rs:2997` → Flags op → `engine.rs:1018` | **是**（`UID STORE ... FLAGS.SILENT`，绝对替换语义） | docs/02 §9.2 ADR v0.2b（`set_message_flags`"本地即时生效 + sync_op 入队，服务端 STORE 回放"）；`engine.rs:450-451` |
| 标未读 | `ReadScreen.kt:291`、`:374` | 同上（清 `\Seen` 位） | **是** | 同上（位集绝对替换 → 发 `FLAGS.SILENT (...)` 不含 `\Seen`） |
| 删除 | `ReadScreen.kt:294-306` → `MailRepository.kt:415-427` | `move_message`：目标夹 `is_synced` → 远端先行 `COPY`+`\Deleted`+`EXPUNGE`；未同步 → 本地先行 + `SyncOpType::Move` 入队 | **是**（但走 COPY/EXPUNGE，**不是** UID STORE） | `lib.rs:602-631`（离线容错分支）、`:632-` 远端先行；`engine.rs:908-925`（回放 COPY/EXPUNGE） |
| （例外）POP3 账户 | — | — | **否，设计如此** | docs/07 §4 `:110`「标志仅本地（已读/星标不上推）；无 sync_op 上推」；`engine.rs:1334-1342` 同口径注释 |

**结论**：五动作中没有任何一个是"纯本地且不发命令"；其中 3 项（星标/标未读）走 UID STORE，1 项（删除）走 COPY+EXPUNGE，2 项（回复/转发）走 SMTP。**唯一合法的"不下发 UID STORE"情形是 POP3 账户与离线窗口内的临时 pending**。

---

## 2. 五条池条目回写（v0.8.2 用）

### 2.1 证据核对结论（全部实测存在性 + 字节数 + 关键字命中）

| 池号 | 证据文件（相对 `docs/evidence/pending-merge/`） | 字节数 | 关键字实测命中 | 核对结论 |
|---|---|---|---|---|
| R-20261212-003 | `w17-mock-imap.log` | 1,296 | `UID STORE 4 FLAGS.SILENT (\Seen)`×1、`UID STORE 4 FLAGS.SILENT (\Flagged)`×1、`A0006`/`A0007` | **存在·非空·命中** |
| | `v081-write-action-VERIFIED.log` | 2,931 | `A0001=2 UID STORE=4`、`09:17:55`、`UID STORE`×4 | **存在·非空·命中** |
| | `v081-five-actions-window9-read-path-verified.log` | 1,600 | 读链路命令序列（`CAPABILITY`/`LOGIN`/`LIST`/`SELECT`/`UID SEARCH`/`UID FETCH`） | **存在·非空·命中** |
| R-20261212-004 | `r4-menu-dump.xml` | 6,625 | 菜单 7 项逐个命中：`归档`/`删除`/`星标切换`/`标为未读`/**`多选`**/`标签`/`稍后处理` | **存在·非空·命中** |
| | `r4-batchbar-dump.xml` | 29,657 | **`已选 1`**×1（`android.widget.TextView`）；另 `多选`=0（预期，已进入批量态） | **存在·非空·命中** |
| | `v081-r4-success-r5-fail.log` | 3,988 | 三步路径叙述 + 「R-004 取证成立」 | **存在·非空·命中** |
| R-20261212-005 | `r5-attachment-bar-dump.xml` | 17,737 | **`附件 · 1`**×1、`mock-attachment.txt`×1、`512 B`×1、`另存为`×(clickable=true)、`下载并打开`×(content-desc, clickable=true) | **存在·非空·命中** |
| | `r5-save-response-dump.xml` | 18,183 | 同上四关键字 + `附件读取失败：… Connection refused (os error 111)`（点击「另存为」确有响应） | **存在·非空·命中** |
| | `v081-r5-attachment-bar.png` | 115,421 | 截图（非文本，未做像素断言） | **存在·非空** |
| R-20261212-006 | `v081-r006-idle-1h-result.log` | 4,882 | `CMD> A0006 IDLE`、`isForeground=true foregroundId=9101`、`pid=14922` | **存在·非空·命中** |
| | `idle-1h-mock-sequence.log` | 1,371 | `CMD> A0006 IDLE`…`CMD> A0018 IDLE`（IDLE/DONE 成对出现，逐轮次增长） | **存在·非空·命中** |
| | `v081-r006-root-cause-selfserver-bug.log` | 4,702 | `+ idling`→`A3 NO server error: 'Session' object has no attribute 'server'`；修复后 `A3 OK IDLE terminated` | **存在·非空·命中** |
| R-20261212-007 | `v081-five-actions-window8-R007-verified.log` | 1,829 | `[mock-imap] LOGIN OK user=test@test.com`；修复前对照 `tls: received corrupt message of type InvalidContentType` | **存在·非空·命中** |
| | `mock-imap-protocol-verification.log` | 1,846 | mock 协议自检（供 R-007 旁证） | **存在·非空** |

> 全部 16 个文件均 ≥1 B（最小 1,296 B），不存在 0 字节证据（符合项目"证据文件＝存在+非空+含判据关键字"口径）。

### 2.2 定级与未验证项

| 池号 | 定级 | 已证部分 | 未验证项（**必须显式保留**） |
|---|---|---|---|
| R-20261212-003 | **部分取证** | 读链路（3 窗复现）；写侧 **星标 `\Flagged`** 与 **已读 `\Seen`** 两条 `UID STORE` 上推 | ①回复/转发：仅确认「更多」菜单入口存在，**未逐项点击**（发送链未在真机验证）；②**标未读未验证**（观测到的 `(\Seen)` 是绝对替换集，来自阅读页自动 markSeen 或星标轮，不能反证"清 `\Seen`"已发生）；③**删除未验证**（mock 侧无 `UID COPY`/`EXPUNGE` 记录） |
| R-20261212-004 | **已取证** | 长按 → 菜单 7 项 → 点「多选」→ 批量条 `已选 1` | 标题仍为「手势滑动」——实现是**长按**（`JmailThreadRow.kt:65 combinedClickable(onLongClick)`），滑动实为左滑归档/右滑删除（`MailboxScreen.kt:731-740`）。**属标题错，非功能缺** |
| R-20261212-005 | **已取证** | 附件条四要素全中 + 「另存为」点击有响应（响应内容为当时 `adb reverse` 掉线的 `Connection refused`，属环境因素） | ①未完成"另存成功并落盘"的完整成功路径（点击链路已通）；②`下载并打开` 未单独点击取证 |
| R-20261212-006 | **部分取证** | ①IDLE 机制启动（服务/前台/进程/`IDLE` 命令四证）；②会话建立失败的根因已定为**我方 mock 的 `self.server` AttributeError**，修复后原始 socket 实测 `+ idling` → `A3 OK IDLE terminated` | ①**29 分钟预算未重跑**（修复后前提才通）；②**≥4h 连续稳定性未测**（本项属"未测"，不得以 1h 窗口顶替） |
| R-20261212-007 | **已取证** | 修后 mock 收到 `LOGIN OK`（修复前只有裸 TCP + `tls: received corrupt message`） | 该开关受 `BuildConfig.DEBUG` 守卫，release 包不含 → **不影响已发版行为**（只需在回写中重申） |

### 2.3 可直接写入 statusHistory 的 note（各 ≤120 字，无凭据/邮箱）

- **R-20261212-003**：
  `【2026-12-12 09:17:55 取证成立】UID STORE 4 FLAGS.SILENT (\Seen)/(\Flagged)（w17-mock-imap.log）；A0001 1→2 证二轮回放。未验：回复/转发/标未读/删除`
- **R-20261212-004**：
  `【2026-12-12 取证成立】长按→菜单7项→点「多选」→批量条「已选 1」（r4-menu-dump.xml / r4-batchbar-dump.xml）。实现是长按菜单，非手势滑动；建议标题改为「长按菜单多选」。`
- **R-20261212-005**：
  `【2026-12-12 取证成立】dump 命中「附件 · 1」/mock-attachment.txt/512 B/另存为，另存为有点击响应（当时 reverse 掉线报 Connection refused，属环境）。落盘成功路径未验。`
- **R-20261212-006**：
  `【部分取证】①IDLE 启动✅ ②会话建立失败根因=我方 mock 的 self.server 异常，已修并 socket 验证 ✅ ③29 分钟预算未重跑 ④≥4h 连续稳定性未测（需长驻窗）。不阻塞发版。`
- **R-20261212-007**：
  `【2026-12-12 取证成立】修复后 mock 收到 LOGIN OK（此前仅裸 TCP + tls corrupt message）。开关受 BuildConfig.DEBUG 守卫，release 不含，不影响已发版加密行为。`

---

## 3. 口径一致性缺陷清单（矩阵/文档 vs 实际取证结论）

| # | 位置 | 现文 | 矛盾对象 | 建议改法 | 级别 |
|---|---|---|---|---|---|
| 1 | `docs/conformance-matrix-v081.md:96` | 「**阅读页五动作**…**真机未取证**（连续 3 窗因干净设备无邮件无法驱动列表）」 | 同文件 `:104` 已写「✅ 2026-12-12 09:17:55 真机取证成立」；`final-acceptance-checklist.md:61`、`objective-coverage-check.md:41` 亦为 ✅ | 改为「读侧+写侧**已真机取证**；回复/转发/标未读/删除**未逐项点击**」并加 `→ :104` 交叉引用；把三行从 §5.3「仅代码级」移入 §5.1 | **P0** |
| 2 | `docs/conformance-matrix-v081.md:97` | 「**会话行手势滑动批量选择**…真机未取证（同上）」 | 池 R-20261212-004 于 `2026-12-12T02:02:58Z` 记录「取证成立」；`r4-batchbar-dump.xml`（29,657 B）含 `已选 1` | 标题改「会话行**长按→菜单→多选**」，状态改 **✅ 已真机取证**；补 `MailboxScreen.kt:731-740` 说明滑动≠多选 | **P0** |
| 3 | `docs/conformance-matrix-v081.md:98` | 「**附件打开/保存**…真机未取证（同上）」 | 同文件 `:59` 已列 R-005 三项证据；`r5-attachment-bar-dump.xml`（17,737 B）四关键字全中 | 改 **✅ 已真机取证（附件条四要素 + 另存为点击有响应）**；注明「落盘成功路径未验」 | **P0** |
| 4 | `docs/conformance-matrix-v081.md:100` | 「**新邮件通知**…**真机未取证**——窗口均为前台操作」 | 同文件 `:60` 已写「通知项真机取证（`security` 通道）」；`final-acceptance-checklist.md:66` ✅ / `:67` 仅 `mail_new` ⚠️ | 拆两行：`security` 通道 **✅ 已取证**（`v081-notification-verified.log`）；`mail_new` 通道 **未单独验证**（风险规则抢先，设计如此） | **P1** |
| 5 | `docs/conformance-matrix-v081.md:101` | 「**后台周期同步**…**真机未取证**（需 ≥15min 后台窗口）」 | `:104` 的 `A0001` 1→2 即 WorkManager 周期轮已发生；`objective-coverage-check.md:39` 亦称「后台同步本身已实证」 | 改 **✅ 真机（WorkManager 触发 A0001 1→2）**；残留只写「通知观测」 | **P1** |
| 6 | `docs/objective-coverage-check.md:42`、`:44`、`:46`、`:63-64` | 手势 ⏳待验 / 附件 ⏳待验 / 「2 项待验（手势/附件）」/ 剩余清单仍列 R-004、R-005 | 池 R-004/R-005 均已取证成立（同上证据） | 三处同步改 ✅ 并给证据文件名；§五 待办表删除第 1、2 项 | **P1** |
| 7 | `docs/objective-coverage-check.md:40` | 通知「⏳ 真机」 | `final-acceptance-checklist.md:66` 通知 ✅ | 改「`security` 通道 ✅ / `mail_new` 通道未单独验」 | **P1** |
| 8 | `docs/release-notes-v081.md:114-116`、`:140-142` | 五动作/手势/附件「❌ 未做」/「代码级 + 真机未取证」 | 09:17 / 10:02 / 09:56 三次取证 | **不改历史快照**（发版说明是不可变快照），但在 §五 前插一行「**取证进展补记**：三项已于 2026-12-12 09:17–10:02 取证成立，见 `docs/verify-progress-v081.md`」；同时把 `:145` 标题「截至 2026-12-12 07:10」更新为 10:02 | **P2** |
| 9 | `docs/conformance-matrix-v081.md:104` | 「`lib.rs:2997` 入队 `push_sync_op` → `engine.rs:413` 调 `replay_pending_ops` → `:1008` 发 `store_flags`」 | 代码实况：入队 `:3009-3015`；replay 调用 `:417`（`:413` 是 `[JMAIL-PROBE]` 打印）；`store_flags` `:1018` | 三处行号改为 `lib.rs:3009`、`engine.rs:417`、`engine.rs:1015-1018`；并保留 `:411-414` 探针说明 | **P2** |
| 10 | `docs/write-action-verification-method.md:20` | 「engine.rs:1008 store_flags()」 | 同上 | 改 `engine.rs:1015-1018` | **P2** |
| 11 | `docs/evidence/pending-merge/v081-r006-idle-1h-result.log:36-45` | 「首次 IDLE 一旦失败，budget **永久**降到 5 秒…29 分钟预算再也触发不到」 | 代码 `engine.rs:1180-1182`（`Ok(_) => failures = 0`）+ `imap.rs` 把超时映射为 `Quiet`（Ok）→ budget 下一轮恢复 29 分钟；`v081-r006-root-cause-selfserver-bug.log:99-106` 已更正 | **保留原始观测段**，在该文件顶部加横幅：「**§根因段已作废**：真因为 mock `self.server` 异常；`failures` 会归零，budget 可恢复。见 `v081-r006-root-cause-selfserver-bug.log`」 | **P1** |
| 12 | `docs/conformance-matrix-v081.md:58-60`、`:100-104` | 两处表格**缺表头/分隔行**（`:58` 紧接 §五 标题；`:100-104` 与 §5.3 表被空行切断），渲染为裸文本 | Markdown 语法 | 补表头 `| 项 | 证据 / 说明 |` + `|---|---|`；`:104` 单独升为 `### 5.3a 写动作上推（已取证）` | **P2** |
| 13 | `docs/third-party-review-v081.md:293-295`、`:349`、`:389-399` | 「五动作/手势/附件＝代码级、真机未取证（PASS）」 | 复审时点属实，但现行事实已变 | 在 §4b 结论后加时点限定：「**（截至 2026-12-12 07:10；09:17 后三项已取证，见 conformance §5.1/§5.3a）**」 | **P2** |

> 合计 13 条：**P0×3**（同文件内自相矛盾且直接对外口径）、**P1×5**、**P2×5**。

---

## 4. 未验证项（本报告不覆盖，须由真机窗口承接）

1. **回复 / 转发**：菜单入口已 dump 确认，**发送链（SMTP 出站 + 后台 APPEND Sent）真机未验**。
2. **标未读**：需构造 `FLAGS.SILENT ()`（无 `\Seen`）的 `UID STORE` 观测；当前日志仅见 `(\Seen)`/`(\Flagged)`。
3. **删除**：需观测 `UID COPY` + `\Deleted` STORE + `EXPUNGE`（mock 侧当前无此记录；且 `TRASH` 目标夹 `is_synced=1` 时才走远端先行 `lib.rs:632-`，否则走本地先行入队 `lib.rs:607-631`）。
4. **R-006 29 分钟预算**（mock 已修，可重跑 ~40 分钟窗口）与 **≥4h 连续稳定性**（需长驻窗）。
5. **`mail_new` 通知通道**单独验证（`SyncWorker.kt:81` 分支）。

---

## 5. 限制与复算方法

- 本报告只做静态阅读；**未运行** `cargo`/`gradle`/`hvigor`/`adb`/`hdc`，故不构成对运行时行为的独立复现。
- 复算证据（任一命令即可）：`Get-ChildItem docs\evidence\pending-merge | Select Name,Length`；关键字：`Select-String -Path docs\evidence\pending-merge\w17-mock-imap.log -Pattern 'UID STORE'`。
- 【未知】`r5-save-response-dump.xml` 只证明"点击→错误提示"链路，**未证明**另存成功后的文件落盘路径。
- 【未知】R-004 的 `已选 1` 节点 `bounds=[0,0][0,0]`（文本节点零 bounds）。按项目无障碍判据（AGENTS「移动端无障碍/自动化判据」），零 bounds 只能证明**该文本已进入语义树**（批量条已 compose），不能证明可见可点；R-004 的"进入批量态"结论依赖其父容器语义 + dump 同时缺失列表点击态，强度为**中**。
