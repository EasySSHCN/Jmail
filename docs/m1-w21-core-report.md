# M1-W21 core 域修复报告（R-20261204-061/062/063/066/068）

> 执行：m1w21-core-fix（GLM-5.3-Flash）· 日期：2026-12-05 · 域：core\crates（store/search/model/mail/sync/api 只动指明文件）+ core\bindings 提交物
> 结论先行：**五任务全落地**；门禁 ①cargo test --workspace **220 全绿（208 基线 + 12 新增，0 失败）** ②ohos 交叉 check EXIT=0（W7/W16 env 配方，§6）③UniFFI 再生成 **starred 字段入 jmail_api.kt**（提交物已同步）④真实库快照诊断复跑：**R-062 乱码行打开即痊愈（「短信通知」）**。零 windows/ 前端触碰（并行代理域隔离）。

## 0. 任务对照

| 需求 | 类型 | 根因/方案 | 状态 |
|---|---|---|---|
| R-20261204-068（追加·最高优） | 缺陷 | folder display_name 双写入方——同步 upsert UPDATE SET display_name 覆盖用户映射 → **字段写权分离根治** | ✅ §1 |
| R-20261204-061 | 缺陷 | 同 special_use 多行（双「归档」）→ sync 侧合并复用 + 存量 dedupe + merge_folders 原子合并 | ✅ §2 |
| R-20261204-062 | 缺陷 | modified UTF-7 解码拒收段内 `+`（服务器漏替换形态）→ 宽容解码 + 存量 repair | ✅ §3 |
| R-20261204-063 | 缺陷 | FTS 英文整词 token 精确短语不命中子串 → 查询侧 ASCII 前缀 `"w"*` | ✅ §4 |
| R-20261204-066（core 部分） | 需求 | MsgFlags.FLAGGED 位核对（既有对齐）+ list_threads starred 布尔投影 + UniFFI | ✅ §5 |
| **R-20261204-069（P0）** | 缺陷 | 默认五夹左栏消失——归档去重防线收窄（仅 \Archive）+ is_protected 保险丝 + special_use COALESCE 防清 + 存量重建 | ✅ §6 |

## 1. R-068 映射中文被同步覆盖——字段写权分离（根因级）

**根因（代码路径实证，快照库佐证）**：
- `jmail-store/dao.rs upsert_folder`（改前 L569）：`UPDATE folder SET display_name = ?2, special_use = ?3, sort_order = ?4`——**display_name 在同步更新列清单内**；
- `jmail-sync/engine.rs full_sync`（改前 L135-149）：每次收取对每个 LIST 文件夹计算解码 display 并调用 upsert——**必现覆盖**：用户经映射对话框（`set_folder_special_use`，W14 R-047 联动写入）设置的中文，在下一次收取时被远端解码名回写（special_use 夹回退权威中文「收件箱」，非映射夹回退解码 remote_name）——「原先有映射突然变回英文/默认名」的系统性解释。

**根治（写权分离）**：
1. `dao.rs upsert_folder`：UPDATE 列清单**显式排除 display_name**（仅 SET special_use/sort_order——远端事实列）；display_name 参数仅 INSERT 新夹兜底生效。注释文档化写权约定：remote_name/uidvalidity/last_uid/is_synced=同步唯一可写；display_name=仅用户显式操作（`set_folder_special_use`/`rename_folder`）可写。
2. `dao.rs repair_folder_display_names()`（新增，幂等，挂 `Store::open`/`open_memory`）：①空白 display → 解码(remote_name) 兜底；②display 仍为编码形态（= remote_name 历史残留，或**父夹已解码子段残留**的形态）→ 重解码；用户正常显示名永不动。
3. engine 侧 INSERT 兜底注释同步更新（display 仅新夹初值）。

**实证**：快照库 folder 12 行——`display==remote 且含&`=0、空白=0（W6 读取兜底 + 历史 upsert 已把解码名写入存量）——覆盖发生在「映射后运行时」，与代码路径互证。**回归三断言**（jmail-store）：`r068w21_upsert_never_overwrites_display_name`（upsert 两次 display 保持）/`r068w21_mapping_kept_and_repair_backfills_decode`（映射保持 + INSERT 兜底 + repair 幂等）/engine 注释锁定。

## 2. R-061 双「归档」去重

**诊断（快照库 folder 表）**：special_use 分布 archive/drafts/inbox/junk/sent/trash 各 1 行 + ∅ 6 行——**当前快照无重复行**（YG 截图双「归档」为历史形态）；归档相关两行：id=9（`&UXZO1mWHTvZZOQ-/&d+1P4ZAad+U-`，∅）与 id=12（`…/&kK5O9l9SaGM-`，archive，「其他文件夹/邮件归档」）。

**防线（三层，防再发 + 存量清理）**：
1. `dao.rs merge_folders(keep, drop)`（新增原子合并）：同代同 uid 冲突行置 orphaned → 其余消息/sync_op/子文件夹 parent_id 改绑 keep → keep 空代际时继承 drop 代际（换代语义完整）→ thread 计数重算 → 删 drop 行（FK 未启用，orphaned 行随 30 天清理链回收）。
2. `dao.rs dedupe_special_use_folders(account_id)`（新增幂等）：同账号同 special_use 多行 → 保留 is_synced=1 优先/id 最小，其余逐一 merge；挂 `engine.rs full_sync` 开头。
3. `engine.rs` LIST 循环：upsert 后对同 special_use 其他行逐一 merge（`list_other_folder_ids_by_special_use`）——LIST 返回夹与既有归档去重不新建。

**回归**：`r061w21_archive_duplicate_merge_keeps_all_messages`（双 \Archive 行合并 → 单行、两封消息全保留、不误伤 orphaned）。

## 3. R-062 modified UTF-7 解码漏网（「&d+1P4ZAad+U-」）

**实证（快照库 id=9）**：`remote_name="&UXZO1mWHTvZZOQ-/&d+1P4ZAad+U-"`，修复前解码原样回显（乱码）；其余 6 个 & 夹全部正常——**唯含 `+` 段漏网**。`&d+1P4ZAad+U` base64 → UTF-16BE 77ED 4FE1 901A 77E5 = **「短信通知」**（QQ 邮箱 SMS 通知夹，位于「其他文件夹」下）。

**根因（两层）**：
1. 解码器拒收：`decode_modified_utf7` 的 base64 段字符校验只认字母数字+`,`——`+`（RFC 3501 modified 应替换为 `&`，**该服务器/代理未替换**）→ 段判非法 → 原样回显；
2. base64 crate 严格校验：即便放宽字符，`base64::STANDARD.decode` 对**非零 padding 位**报 `InvalidLastSymbol`（实测 `A&B`→Err）——宽容解码必须自解。

**修复（jmail-mail）**：
- `decode_mutf7_b64` 重写为**自写 6-bit 拼接**（不依赖 crate 校验）：`,`/`/`=63、`+`/`&`=62（宽容）、余位丢弃、UTF-16BE 代理对重组；
- `decode_modified_utf7` 段字符校验放宽 `+`/`&`；`looks_like_modified_utf7`（判据，repair/读取兜底入口）同步放宽——**否则部分解码形态漏判**（快照 id=9 实证）。

**存量痊愈（快照库复跑对照）**：修复前 `display="其他文件夹/&d+1P4ZAad+U-"` → 修复后 `Store::open` 即 repair 为 **`"其他文件夹/短信通知"`**（[062] id=9 对照行留档）。

**测试矩阵（jmail-mail，全解码断言）**：

| 形态 | 输入 | 期望输出 |
|---|---|---|
| YG 同款 `+` | `&d+1P4ZAad+U-` | 短信通知 |
| 嵌套路径段 | `&UXZO1mWHTvZZOQ-/&d+1P4ZAad+U-` | 其他文件夹/短信通知 |
| `&` 残迹 | `&A&B-C` | `\u{3E0}C` |
| 多连续块 | `&kAa-x&hyY-&kAa-` 形 | 通x知y栏 |
| 混合交错 | `a&AQA-b&AQA-c` | aĀbĀc |
| 中文长名/emoji 代理对/中英混合 | 编码往返 | 原文 |
| 非法回退不吞 | `X&ABCDE-Y`/`AT&T Mail`/`&A*A-` | 原样 |

## 4. R-063 搜「name」零命中

**实证（快照库）**：`MATCH "name"`=**0**（复现零命中）；`"name"*`=**1**；body LIKE=1；`fts_tokens LIKE '%namepool%'`=1；**fts_tokens 空行=0**（排除存量索引缺口方向②）。

**根因**：预分词方案（ADR v0.1g）索引侧 ASCII 按连续字母数字**整词**切（namepool=单 token），查询侧 `compile_match_query` 输出精确短语 `"name"` → 短语匹配 token 全等 → 不命中（任务书方向①坐实）。

**修复（择优：FTS 前缀，弃 LIKE 全表扫）**：`tokenize.rs compile_match_query`——**ASCII token → `"w"*`（FTS5 前缀短语，走索引不破 P95≤100ms 门禁）**；CJK token 保持精确短语（bigram 已是子串指纹，前缀反而破坏 AND 语义）。LIKE '%name%' 全表扫正文，弃用。
- 联动修复：`dao.rs attachment_name_hits`（R-044 全字段）从 match_expr 反拆词兼容去前缀 `*`（集合剥除 `"`/`*`——顺序剥会停在 `"` 上，实测踩坑修正）。
- 存量 FTS：实证 0 空行，backfill 不引入（避免每启全表扫）；R-044 附件名流天然兜底。

**测试**：`r063_ascii_tokens_are_prefix_queries`（表达式形态 + CJK 不变 + 中英混合）/`r063_prefix_matches_word_prefix_token_in_fts`（内存 FTS 真库：精确 0 vs 前缀 1）/`r063w21_search_name_prefix_hits_namepool`（dao 端到端：name→namepool 命中、多关键词 AND=0 语义保持、中文=1 正常）/R-044 附件名回归保持绿。

## 5. R-066 星标 flag（core 部分）

- **MsgFlags 核对**：`jmail-model msg_flags`——`SEEN=1<<0/ANSWERED=1<<1/FLAGGED=1<<2/DELETED=1<<3/DRAFT=1<<4/FORWARDED=1<<5`；`from_imap`（`\FLAGGED`→位）与 `to_imap`（位→`\Flagged`，STORE 回放载荷端）**均已存在且 IMAP 对齐**——本轮确认零改动。
- **set_message_flags**：位掩码直写（`dao.rs set_message_flags` + 门面 `jmail-api set_message_flags` 走 sync_op STORE 回放链）——`api_flow_test` 既有 `SEEN|FLAGGED` 用例绿，天然支持 FLAGGED 位。
- **list_threads starred 投影**：`ThreadSummary`（store DAO）+ `ThreadSummaryRecord`（api UniFFI Record）各加 `starred: bool`；两投影点（`thread_summary_from_row`/`search_threads`）按 `flags & msg_flags::FLAGGED != 0` 填充；`thread_record_from` 直传。前端消费（列表星标图标/右键/工具栏/「仅看星标」）由并行前端代理接此字段。
- **UniFFI**：再生成 `jmail_api.kt`（4217 行）——**L4217 `var \`starred\`: kotlin.Boolean`** + L4268/L4286 序列化；提交物 `core/bindings/android/uniffi/jmail_api/jmail_api.kt` 已同步（starred×3 实测）；jmail_model 无 FFI 面变更不更新；ktlint 缺失跳过=W15/W16 同口径。
- **测试**：`w21_thread_record_starred_projection`（api 两态+组合位）/`r066w21_list_threads_starred_projection`（store 列表场景）。

## 6. R-20261204-069（P0）：默认五夹左栏消失——去重防线收窄 + 四层防御

**症状（YG W15 合并终版复测）**：22:22 构建打开后左栏五默认夹（INBOX/Sent/Drafts/Deleted/Junk）全部消失，只剩其他文件夹组。

**定位（走读 R-061 防线 + 复现测试裁决）**：
1. **store 层无罪实证**：`r069w21_default_folders_survive_archive_dedupe`（五默认夹 + 历史双归档 + NULL 行 + 嵌套子夹全场景）PASSED——dedupe 按 special_use 文本分组，五夹值各异、合并不跨值，**不会误吞默认夹**。
2. **真实风险面（三处，全部收窄/防御）**：
   - `dedupe_special_use_folders` 原按**任意 special_use 分组去重**——历史脏数据/映射态下存在误吞风险面 → **白名单收窄为仅 `archive`**（SQL WHERE special_use='archive'）；
   - `engine full_sync` LIST 合并分支同样**收窄为 Archive-only**（`f.special_use == Some(Archive)`）；
   - `merge_folders` 增 **is_protected 保险丝**：被吞方为默认五夹（is_protected=1，W12 迁移 v3 起）→ 直接 Err 拒绝（上游误判也删不了默认夹）。
3. **附带发现的降级路径（一并修复）**：`upsert_folder` 原无条件 `SET special_use = ?2`——服务器 LIST **不发属性**（None ≠ 撤销）会把既有绑定清成 NULL（前端默认组按 special_use 分组渲染 → 绑定被清 = 默认夹降级消失）。改 `SET special_use = COALESCE(?2, special_use)`——None 保留既有绑定。display 走 W6 契约不变（无标志夹解码恒等）。
4. **存量恢复**：`repair_default_folders()`（新增，幂等挂 `Store::open`）——按账号扫描，五默认夹行缺失（remote_name 与 special_use 双缺）→ 按标准名重建（is_protected=1 + 权威中文 display + special_use），旧代消息随下次收取 D-13 换代重拉恢复；正常库零写入。

**回归测试（三层全绿）**：
- `r069w21_default_folders_survive_archive_dedupe`（store 全场景：五夹 display/special_use/is_protected/邮件在 + 归档归一 + LIST 合并分支跑满后仍全存活 + list_folders 投影五夹可见）；
- `r069w21_merge_rejects_protected_default_folder_as_drop`（保险丝：默认夹作为被吞方 → Err 拒绝且行在；作为吞方正常归并不受影响）；
- `r069w21_full_sync_keeps_default_folders_and_dedupes_archive`（**sync engine 端到端**：mock LIST 定制返回五默认夹 + 双 \Archive 行 + 其他文件夹 → full_sync 后五夹齐全、归档归一、W6 display 契约保持）。mock 侧 `MiniImapConfig.list_lines` 新增 LIST 行定制能力。

## 7. 门禁

## 7. 门禁

| # | 门禁 | 结果 |
|---|---|---|
| ① | cargo test --workspace | ✅ **224 全绿**（= 208 基线 + 16 新增：mail r062×3、store W21 回归×7（R-068×2 + R-061 merge + R-066 投影 + R-063 端到端 + R-069×2）、sync R-069 端到端×1、api w21 starred×1、快照诊断×2、tokenize r063×2；**0 失败**） |
| ② | ohos 交叉 check（W7/W16 配方：msys+llvm PATH 前置、CC/AR/CFLAGS 8.3 短路径正斜杠、RANLIB=true.exe、MSYS2_ARG_CONV_EXCL='*'） | ✅ **OHOS_EXIT=0**（实测回显；源码变更 Rust 侧真检 10m43s，openssl/sqlite C 产物缓存命中；增量复核秒级 EXIT=0） |
| ③ | UniFFI 再生成核对 | ✅ BINDGEN_EXIT=0；**starred 字段入 kt**（L4217/4268/4286）；提交物同步；jmail_model 无变更不更新 |
| ④ | 快照库诊断复跑（机密纪律：零正文粘贴，只输出计数/模式/文件夹元数据名） | ✅ id=9 乱码行打开即痊愈「短信通知」；`"name"`=0→`"name"*`=1；fts 空行=0；archive 单行 |

改动清单（全在授权域内）：`jmail-mail/src/lib.rs`（解码宽容+矩阵）、`jmail-store/src/{dao,tokenize,lib}.rs`、`jmail-sync/src/{engine,lib}.rs`（R-069 白名单/COALESCE/端到端）、`jmail-protocol/src/testmock.rs`（LIST 定制）、`jmail-api/src/records.rs`、`jmail-api/tests/w21_snapshot_diag_test.rs`（新增）、`core/bindings/android/uniffi/jmail_api/jmail_api.kt`、`core/.tools/uniffi-regen-w21/`（证据留存）。

## 8. 事故与恢复（过程留档，防再发）

本轮会话中 `store/lib.rs` 曾因 PowerShell `Set-Content -NoNewline` 数组拼接**丢失全部换行结构**（内容未失）。恢复链：`graft/.cache/extract.*.json`（Trail-Code 源码抽取缓存，含全符号 body_text+行 span）→ 换行启发式重建（缩进保留=行边界 + 字符串状态机 + 三轮正则精修 + 字符串续行符 `\ `→`\`+换行）→ **cargo 编译/测试裁判**收口 → 50/50 全绿与损坏前一致，fixture 字符串逐字节咬合（EML/CSS 对比测试全过）。**教训**：①禁用 `Set-Content -NoNewline` 拼数组写源码文件；②graft 图缓存是可用的最后防线（恢复耗时 ≪ 重写）。

## 9. 遗留与移交

1. **YG 一次性重设**（R-068 任务书④口径）：历史被覆盖的映射无法从库内恢复原值（映射仅存 display_name 列，无独立绑定表）——修复后映射**永不再丢**；已丢映射请 YG 在映射对话框重设一次。
2. **前端消费 starred**（并行前端代理域）：列表行星标图标/行右键「标记为已读/未读/星标」/多选批量/工具栏三按钮/「仅看星标」过滤——数据字段已备（`ThreadSummaryRecord.starred` + `set_message_flags` 链）。
3. **windows/src 零触碰**：本专项未改任何前端/壳文件。
4. 需求池状态回写、AGENTS.md §7 变更记录归 lead 域（本专项按约束只读 reqpool）。

——报告完（m1w21-core-fix · 2026-12-05 · 六任务全落地（五任务 + R-069 P0 返工）· **224/224** · OHOS_EXIT=0 · BINDGEN EXIT=0 · 快照库 id=9 痊愈实证）
