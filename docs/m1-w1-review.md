# M1-W1 终审报告（Jmail ADR 登记 + M0 / M1-W1 提交前审查）

> 版本 v1.0 · 2026-12-03 · 审查档（GLM-5.4 子代理 agent-10）· 权威服从：Jmail/AGENTS.md 红线、docs/02 D-01～D-24
> 输入：docs/m1-core-report.md §6（4 项 ADR 输入）+ 实现源码核对（core/crates、core/Cargo.toml、core/bindings）
> **结论：4 项 ADR 已登记（02 §9.2 v0.1f～v0.1i），20 处一致性问题当场修复；评级「可继续（附条件）」——另发现 5 项未登记的实现偏离须由 lead 在首次 git commit 前决策登记（§4 P-02），否则触发红线 1「静默偏离」。**

---

## 1. 任务一：ADR 登记结果（02 §9.2）

| ADR | 关联决策 | 决策内容（以 m1-core-report §6 为准，源码核对无误） | 实现锚点 |
|---|---|---|---|
| **v0.1f** | D-04 | `message` 表新增派生列 `from_text`/`recipients`/`snippet_text`/`fts_tokens`；`message_fts` 定格六列（`from_text`/`recipients`/`body_text` 为 UNINDEXED 展示列，索引输入集中 `fts_tokens`）；取代 v0.1d「实体表 snippet 列不变」口径 | `jmail-store/src/migrate.rs` `MESSAGE_FTS_DDL` / `V1_SQL` |
| **v0.1g** | D-04 | 分词器选型定格：**入库前预分词**（非原生 tokenizer 注册；rusqlite 0.32.1 无 fts5 模块）。索引侧 jieba 词 + bigram，查询侧仅 bigram，DDL `tokenize='unicode61'`；已知取舍（单字 CJK、跨位置 bigram 假阳性、≈1.2x 膨胀）与 W2 基准门禁照录 | `jmail-store/src/tokenize.rs` |
| **v0.1h** | D-16 | rustls 加密后端锁 **ring**（`default-features=false` + `ring`+`tls12`），三端同一 provider；强校验硬下线口径不变 | `core/Cargo.toml` 第 42-43 行 |
| **v0.1i** | D-15 | `secrets.enc` 二进制格式 v1 定格：小端定长头 + `wrap_kind` 枚举（0=KEK / 1=DPAPI）+ 条目按 cred_ref 稳定排序 + 条目值 `vlen u32` 前缀 | `jmail-crypto/src/secrets.rs` encode/decode |

同步微调（均为 edit 小改，无整文件重写）：02 D-04 / D-15 / D-16 行引用新 ADR；02 §5.1 `message` 草案与 `message_fts` DDL 改为六列 + `tokenize='unicode61'`；02 v0.1d 行补「后由 v0.1f 统一改名」注记；07 §0-5 / §1 / §9.1 / §10.1 / §10.2 同步引用。

> 口径勘误：任务书写的「D-14 TLS 栈」有误——D-14 是冲突策略，TLS 栈为 **D-16**；「02 §6 门面层描述」实为 **02 §1.1** 架构图门面行（02 §6 是安全架构）。本报告按正确编号执行。

## 2. 终审逐项发现（问题 → 位置 → 处置）

### 2.1 ADR 编号引用闭环（02 §9.2 v0.1a～v0.1i ↔ 04/05/06/07/m0/m04/m1）

| # | 问题 | 位置 | 处置 |
|---|---|---|---|
| F-01 | §9.2 缺 M1-W1 四项 ADR | 02 §9.2 | ✅ 已登记 v0.1f～v0.1i |
| F-02 | D-04 仍写「FTS5 自定义分词器 `jmail`」，与预分词实现冲突 | 02 D-04（L12） | ✅ 改为「落地形态为入库前预分词」+ 引用 v0.1f/v0.1g |
| F-03 | §5.1 `message` 草案仍为 `snippet`、FTS 仍五列且 `tokenize='jmail'` | 02 §5.1（L148/L157） | ✅ 派生列四列 + 六列 DDL + `unicode61` |
| F-04 | §5.1 FTS5 说明仍写「自定义分词器 = ASCII 走 unicode61 规则」 | 02 §5.1（L161） | ✅ 改为预分词口径，指标标注 W2 基准实测 |
| F-05 | D-16 未体现 rustls 后端选型 | 02 D-16（L24） | ✅ 补「加密后端锁 ring，ADR v0.1h」 |
| F-06 | D-15 未引用 secrets.enc 格式 | 02 D-15（L23） | ✅ 补「二进制格式 v1 定格（ADR v0.1i）」 |
| F-07 | v0.1d 写「实体表 snippet 列不变」，与实现（实体表已改名 `snippet_text`）矛盾 | 02 §9.2 v0.1d | ✅ v0.1d 补 supersession 注；v0.1f 明示取代 |
| F-08 | 「`jmail` 分词器注册不受 codec 影响」 | 07 §0-5（L12） | ✅ 改为预分词（ADR v0.1g） |
| F-09 | 选型确认表「FTS5 + `jmail` 分词器」 | 07 §1（L28） | ✅ 改为预分词（v0.1f/v0.1g） |
| F-10 | §9.1 secrets.enc 示意布局为旧草图（无 ver/wrap_kind/vlen/排序），报告 §6-4 要求「以此为准」 | 07 §9.1（L224-227） | ✅ 按 v0.1i 重写 |
| F-11 | 「自定义分词器为 Rust 侧注册」 | 07 §10.1（L243） | ✅ 改为入库前预分词（v0.1g） |
| F-12 | 「随后注册 fts5 jmail 分词器 → 建外部内容表（02 §5.1 原语句不变）」 | 07 §10.2（L253） | ✅ 改为迁移建表 + unicode61（v0.1f/v0.1g） |
| F-13 | 选型确认表「FTS5 自定义分词器 / 分词器 C 测试用例入 CI」 | 08 §1（L24） | ✅ 改为预分词 + Rust 单测/CJK 集成测试（v0.1g） |
| F-14 | §6 四项决策无登记闭环标记 | m1-core-report §6 | ✅ 补登记状态行（1→v0.1f…4→v0.1i） |
| F-15 | §3 Kotlin 导出面漏 `folderSyncState`/`keystoreKind`，与 §1「14 用例」自相矛盾 | m1-core-report §3 | ✅ 补两行（生成物 jmail.kt L1434/L1444 已核实） |
| F-16 | F1 写「02 §5.1 与 07 §12 同步修订」——07 §12 实为反钓鱼，分词在 §1/§10；且无闭环标记 | m0-tech-proof §5-F1 | ✅ 补「已处置」注并纠正节号 |
| F-17 | §4 标题「均非推翻性，不触发 ADR」与 02 v0.1c/v0.1e 以本报告为触发来源相矛盾 | m04 §4（L108） | ✅ 标题改为逐项标注 |
| F-18 | 「ring（AEAD 原语，blobs 逐文件加密用）」事实错误：blobs AEAD 用 chacha20poly1305，ring 仅为 rustls provider | 04 §2.1（L54） | ✅ 改正并引用 v0.1h |
| F-19 | 「通道二 Login Kit —— 待 01 §4 确认」，但 01 §4 已增补、02 v0.1b 已通过（R3 早已闭环） | 09 §5.4（L146） | ✅ 改为「前置条件已满足」 |
| F-20 | 人读池缺 R-20261203-002（机器池已有，状态已关闭） | 需求变更记录池 §6 | ✅ 补登（倒序置顶） |

引用闭环核对结果：v0.1a（07 §17 / README / REVIEW）、v0.1b（06 §6/§12、01 §4、REVIEW、09 §5.4）、v0.1c（02 D-11/§4、06 §0/§8）、v0.1d（02 §5.1、m0 §5-F1）、v0.1e（05 §0）、v0.1f～v0.1i（02 §9.2、07、04、08、m1）——**全部编号在表中存在，无悬空引用**。

### 2.2 jmail-api 导出面 vs 02 §1.1 门面描述

实现面（`jmail.kt` 3048 行 / `jmail_model.kt` 2403 行，与报告一致）：`JmailCore` 构造 1 + suspend 方法 13 = **14 用例**；另含 `apiVersion()`/`schemaVersion()` 两个自由函数、`SyncProgressCallback` 回调接口、`JmailError`。

| 02 §1.1 门面括号项 | 实现用例 | 差异 |
|---|---|---|
| 账户 | `new` / `add_account` | 一致 |
| 文件夹 | `list_folders` / `folder_sync_state` | 一致（后者为 W2 UI 钩子） |
| 邮件 | `list_messages` / `get_message` | 一致 |
| 搜索 | `search_threads`（关键词） | **字段语法 `from:`/`subject:` 未实现**（报告 §7-5 列 W2） |
| 撰写发送 | `save_draft` / `send_mail` / `process_outbox` / `append_sent_copy` | 一致 |
| 规则 | — | **未导出**（jmail-rules 仍为 M0 骨架，未接门面） |
| 备份 | — | **未实现**（D-23，M1 后续） |
| 变更事件流 | `SyncProgressCallback` | **仅为同步进度事件、且同步完成后回放**（报告 §7-8 自认 W2 改实时），非通用变更事件流 |
| （未列）同步 | `sync_account` | 02 括号未显式列「同步」，属 D-02 门面范围，建议 02 §1.1 补一词 |
| （未列）诊断 | `keystore_kind` | 02 未列，无害 |

结论：M1-W1 范围内无「文档有、实现假称有」的情况；缺口（规则/备份/字段语法/实时事件流）均为后续里程碑范围且报告已如实列出。不阻塞。

### 2.3 snippet_text 与鸿蒙 API 26 口径

| 项 | 02 | 07 | m0 | m1 | 结论 |
|---|---|---|---|---|---|
| FTS 第 5 列 `snippet_text` | §5.1 DDL ✓ / v0.1d·v0.1f ✓ | 无列名直述，经 §1/§10.2 引用 02 §5.1 ✓ | F1 + 处置注 ✓ | §1/§6 ✓ | 一致 |
| 实体表列名 | §5.1 `snippet_text`（v0.1f 取代 v0.1d 旧口径）✓ | — | — | §6-1 ✓ | 一致（修复前 02 §5.1 仍为 `snippet`，F-03） |

| 项 | 02 | 06 | 结论 |
|---|---|---|---|
| 开发基线 API 26 / 最低兼容 API 12 | D-11 + §4 ✓（v0.1c） | §0 + §8 标题 ✓（v0.1c） | 一致 |

残留：AGENTS.md §2 索引仍写「06 鸿蒙落地（API 12…）」——见 P-01。

### 2.4 需求池人读 / 机器口径

- 状态字典：`pool-add.ps1` `$ValidStatus` 六态 == 人读池 §2 六态 ✓。
- 待处理口径：`release-check.ps1` L47/L55 `status ∈ {待开发, 已开发未发布}` == 人读池 §2 == AGENTS §3-3 == 08 §6.1 ✓；`记录` 不计数且禁带 `releaseVersion` ✓。
- 当前机器池 3 条（001 记录 / 901 已关闭 / 002 已关闭）→ 待处理计数 **0**，与阈值 N=5 未触发一致。
- 问题：人读池缺 002 → F-20 已修；机器池 002 的时间戳异常 → P-03（机器池禁手工改，未动）。

### 2.5 凭据泄漏抽查

扫描 151 个文件（排除 node_modules/target/build 等）：私钥块 0、API key 模式（sk-/ghp_/AKIA/xox/AIza）0、硬编码 password/secret/token 赋值 0、真实公共邮箱 0；IP 仅 `127.0.0.1`（CI 与 mock）。脚本凭据全部走环境变量 / CI `${{ secrets.* }}`；`.gitignore` 已隔离 `reqpool/`、`.env`、`*.pem`、`*.key`、`*.keystore`、`*.p12`、`minisign.key`；Jmail/ 尚未 git init（tracked 0）。测试 fixture 口令均为假值（`pw`、`secret-pass` 等）。**通过。**

## 3. 修复清单（本次 edit 共 20 处，涉及 9 个文件）

| 文件 | 处数 | 内容 |
|---|---|---|
| docs/02-技术架构.md | 9 | v0.1f～v0.1i 四行；D-04/D-15/D-16；§5.1 三处；v0.1d 注记 |
| docs/07-protocol-security.md | 5 | §0-5、§1、§9.1、§10.1、§10.2 |
| docs/m1-core-report.md | 2 | §6 登记状态；§3 补两用例 |
| docs/m0-tech-proof.md | 1 | F1 处置注 |
| docs/m04-mobile-skeleton-report.md | 1 | §4 标题 |
| docs/08-engineering-release.md | 1 | §1 分词器行 |
| docs/04-windows.md | 1 | §2.1 ring 措辞 |
| docs/09-website-ops.md | 1 | §5.4 Login Kit 过期口径 |
| docs/需求变更记录池.md | 1 | 补登 R-20261203-002 |

未触碰：core/、android/、harmony/、website/、scripts/、reqpool/、AGENTS.md、.github/；零 git 操作。

## 4. 待 lead 决策（本次未改，按红线归属 lead）

| # | 事项 | 证据位置 | 建议 |
|---|---|---|---|
| **P-02** | **5 项实现偏离未进 ADR**（m1-core-report §6 只报 4 项，红线 1「禁止静默偏离」）：a) IMAP 解析/状态机与 SMTP 客户端全部自建，未用 02 §1.1 / 07 §1·§2 的 `imap-proto`/`async-imap`/`lettre`（Cargo.toml 无此依赖）；b) TLS 根证书仅 webpki-roots + 企业 CA PEM，未用 02 §6.2 / 07 §8.1 的 `rustls-native-certs`（Windows/鸿蒙系统证书库）——企业/杀软注入根证书不自动信任；c) DPAPI 实现在核心内 `#[cfg(windows)]` 门控（`jmail-crypto/src/dpapi.rs` + api 侧），与 D-02「核心不写平台分支」、02 §6.1「核心不直接访问系统密钥库」、07 §2「平台侧注入（不在核心内）」冲突；d) D-04「raw MIME zstd 存文件」未落地——`blobstore.rs` 暂不压缩（`.zst` 扩展名占位，代码注释称「报告注明」但报告无此内容）；e) 分词/MATCH 编译落在 `jmail-store::tokenize`，02 §1.1 将「FTS5 查询语法」划给 jmail-search（该 crate 仍为 M0 骨架） | 02 §1.1/§6.1/§6.2；07 §1/§2/§8.1；core/Cargo.toml；crates/jmail-crypto、jmail-store、jmail-search | 首次 git commit 前登记（建议合并为一行 v0.1j「M1-W1 实现级偏离登记」或逐项 v0.1j～v0.1n），并回写 02 §1.1/§6.2、07 §1/§2/§8.1；b) 列 W2 补 `rustls-native-certs`（Win/鸿蒙）；d) 明确 zstd 排期 |
| P-01 | AGENTS.md 过期：§2 索引「06 鸿蒙落地（API 12…）」；§3-1「已有 ADR」仅列 v0.1a/v0.1b；§2 索引缺 m0-1/m0-3/m0-tech-proof/m04/m1-core-report/需求变更记录池/manual-intervention-checklist；§6 勾选状态未反映 M0-1/M0-3/M1-W1 | AGENTS.md L23/L32/L13-28/L68-75 | 按 AGENTS.md 自身规则「变更须经 lead 确认并追加 §7」处理 |
| P-03 | 机器池 R-20261203-002：`statusHistory` 已关闭时间 14:11:21+08:00 早于入池 14:12:00+08:00（倒序 39s）；时间戳用 `+08:00` 而非 08 §8-4 规定的统一 UTC（001/901 为 `Z`） | reqpool/requirements-pool.json L51-63 | 机器池禁手工改，经合规写入口修正或备注接受 |
| P-04 | 05 §3.2 接口面草图与实际导出不一致：类名 `JmailApi` vs `JmailCore`；`list_threads(q: ThreadQuery)→ThreadPage`、`get_message_body`、`search(syntax,limit)`、`send`、`sync_now`、`subscribe_events`、`backup`、`CoreEventListener`、`KeyStoreBridge` 均未按名实现 | 05 §3.2（L68-87） | M2-W1 前回写 05 §3.2（按实际签名）或门面补面；不阻塞 M1 |
| P-05 | 04 §2.1「Windows 以 `crate-type=["staticlib"]` 链入」vs 实现 `["lib","cdylib"]`（rlib 直链） | 04 L53；jmail-api/Cargo.toml | W2 Windows 壳接入时定口径（04 措辞放宽为「静态链入」即可） |
| P-06 | core 注释过期：`jmail-search/src/lib.rs:6-7`「自定义分词器于 M1 注册（07 §12）」；`jmail-store/src/tokenize.rs:1`「07 §12 分词方案」（07 §12 实为反钓鱼）；`jmail-crypto/src/secrets.rs:5-6`「wrap_nonce 24B（仅 kind=kek）」「nonce 24B + clen u32 + ct」与实现（恒写 24B；vlen 覆盖 nonce‖ct 整体）不符 | crates/*/src | 交 core 执行档 W2 清理（注释级，不影响行为） |
| P-07 | 02 §1.1 门面括号建议补「同步」一词；README 文档索引缺 M0/M04/M1 报告 | 02 L47；README | 与 P-01 一并收口 |

## 5. 终审评级

**可继续（附条件）**。

- 阻塞项：无。4 项 ADR 已登记并与 02/07/04/08 及各报告闭环；五项抽查（ADR 闭环、门面差异、snippet_text/API 26 口径、需求池双轨、凭据）全部收敛或已修复。
- 附条件：**P-02 的 5 项偏离须在首次 git commit 前由 lead 决策登记**（ADR 或排期），否则构成红线 1「静默偏离」；P-01（AGENTS.md）与 P-03（机器池时间戳）随同收口。
- 局限：审查档为文档/一致性核对，未复跑 `cargo test --workspace`（105 测试数字取自 m1-core-report §2，bindings 行数与导出面已实物核对）。

## 6. 审查方法

实现事实核对优先于报告文本：DDL（migrate.rs）、分词（tokenize.rs）、rustls features（Cargo.toml）、secrets.enc 编解码（secrets.rs）、门面导出（jmail-api/lib.rs + 生成物 jmail.kt）均读源确认后才转写 ADR；文档侧以 grep 定位关键口径（`v0.1[a-z]`、`snippet`、`API 26/12`、`tokenize`、`分词器`、`secrets.enc`、`ring|aws-lc|rustls`）逐处比对。
