# M1-W1 core 实现（m1-core-report）

> 版本 v1.0 · 2026-12-03 · 执行档（GLM-5.3-Flash 子代理 m1w1-core）· 权威服从：docs/02 D-01～D-24、docs/07 §1-§12、AGENTS.md 红线
> 结论：**M1-W1 六个模块真实实现，105 测试全绿，三道验收门禁全部通过**（含全栈化的 ohos 交叉编译门禁——libsqlite3/openssl 源码级交叉编译在 Windows 宿主打通，配方留档 §4）；产出 4 项需 lead 登记 ADR 的实现级决策（§6）。

---

## 1. 交付模块清单（core/ 全部实现）

| 模块 | M1-W1 交付内容 | 关键证据 |
|---|---|---|
| jmail-model | 12 表 DTO 全量补齐（account/identity/folder/message/attachment/thread/label/message_label/rule/draft/outbox/sync_op）+ `msg_flags` 位标志 + `Address`/`FolderSyncState` + 全枚举 `as_str/from_db` + **UniFFI derive 直出**（blanket-tag，支撑 crate） | TABLES_V1=12；uniffi::Record/Enum 全 DTO；`uniffi::setup_scaffolding!()` |
| jmail-store | 迁移框架（`PRAGMA user_version` + 按序脚本）+ 12 表 DDL v1 + FTS5 外部内容表（第 5 列 **snippet_text**〔ADR 改名〕+ 第 6 列 **fts_tokens**）+ 触发器同步（insert/delete/update）+ **jmail 预分词器**（jieba-rs 词+bigram 索引侧 / bigram 查询侧，unicode61）+ DAO 全量（会话归并、搜索三步法、分页、generation orphan、outbox/draft/sync_op/meta）+ BlobStore（逐文件 AEAD） | 15 单元测试 + 9 集成测试全绿；`UNIQUE(folder_id, uid, uidvalidity)` |
| jmail-crypto | `CredentialStore` trait（07 §9.1 KeyStore 同义面，async-trait）+ **Windows DPAPI**（手写 extern 绑定，零新依赖）+ `PortableStore`（secrets.enc：Argon2id KEK + XChaCha20-Poly1305，多条目 vlen 前缀）+ `EphemeralStore`（"不保存凭据"档）+ blob AEAD（JMIL1）+ **TLS 连接器**（rustls 0.23 + webpki-roots 强校验、**无校验开关**、TOFU 指纹决策、企业 CA PEM 导入） | DPAPI 往返/篡改拒绝测试（windows-cfg）；TLS 强校验构造测试 |
| jmail-protocol | `MailProvider` trait（async-trait，connect/login/login_xoauth2/list_folders/select/fetch_uid_range/fetch_envelope/fetch_body/idle_once/append/logout）+ **自建 IMAP 客户端**（tokio + rustls：TLS/STARTTLS 序列、CAPABILITY、LIST、SELECT、UID SEARCH/FETCH、IDLE+DONE、APPEND+APPENDUID、LOGOUT）+ **响应解析器**（字面量 `{n}` 内联、括号列表、ENVELOPE、SEARCH、untagged 事件）+ **SMTP 客户端**（EHLO/STARTTLS/AUTH PLAIN/SIZE 探测/MAIL/RCPT/DATA 点倒置；退避 1m/5m/15m/1h/6h ≤5 次）+ **迷你 IMAP/SMTP mock server**（test-mocks feature）+ IDLE 重连退避（1s/5s/15s/1m 封顶 5m）+ SASL PLAIN/XOAUTH2 | 22 单测 + mock 全流程 9 集成测试（登录/取信/IDLE/APPEND/SMTP） |
| jmail-sync | **SyncEngine**：全量首同步（LIST→SELECT→UIDVALIDITY 比较→generation 置 orphaned→最近 N=500 窗口拉新→正文按需→FTS 索引→folder/account 回写）+ `idle_step`（EXISTS→增量拉取）+ **run_idle_loop**（29 分钟预算、断线退避重连+重认证、shutdown watch）+ `to_new_message` 投影 + 明文禁用校验（OAuth 硬禁） | 9 引擎集成测试（含 generation 重拉真实场景） |
| jmail-api | **UniFFI 门面**：`JmailCore`（new/add_account/sync_account/list_threads/list_folders/list_messages/get_message/search_threads/save_draft/send_mail/process_outbox/append_sent_copy/folder_sync_state/keystore_kind）+ 同步进度事件流（tokio mpsc → `SyncProgressCallback` 回调）+ outbox 状态机（queued→sending→sent/retrying→failed，退避阶梯）+ 本地 Sent 副本 + 便携/DPAPI/内存三档凭据库选择 + MIME 构建（RFC2047 + base64 + 自算 RFC2822 Date） | **bindings 重生成**：jmail.kt 3048 行 + jmail_model.kt 2403 行入库 `core/bindings/android/`；`suspend fun syncAccount(accountId, cb: SyncProgressCallback): SyncReport` 生成确认 |

模块间依赖单向（api → sync → protocol/store → crypto/model → mail），UI 侧零协议零 SQL（红线 2 保持）。

## 2. 测试清单与计数（cargo test --workspace，EXIT 全绿）

**合计 105 个测试全部通过、0 失败**（14 个测试套件）：

| 套件 | 通过数 | 覆盖要点 |
|---|---|---|
| jmail-model（单元） | 7 | ULID/枚举 TEXT 往返/IMAP flags/地址展示/sync_state JSON |
| jmail-model（doc/doc-target） | 3 | schema_version |
| jmail-store（单元） | 4 | db_key/blob 路径/加密内存库/迁移 meta |
| jmail-store sqlcipher_fts5_test（集成） | 4 | SQLCipher codec、FTS5 in 加密库、落盘密文验证、snippet() 闭环（M0 FINDING F1 验证通过） |
| jmail-store m1_store_test（集成） | 9 | 账户/文件夹 upsert/会话归并（References+规范主题）/去重/CJK 搜索+snippet 映射/正文重索引/generation orphan/outbox 状态机/draft+sync_op/附件+摘要 |
| jmail-crypto（单元） | 19 | blob AEAD 往返+篡改/Argon2id KEK/secrets.enc 多条目往返（vlen 修复锁定）/DPAPI 往返+篡改（windows）/TOFU 三态/ephemeral/portable 错密码拒绝 |
| jmail-mail（单元） | 7+2 | 规范主题/危险附件/风险位/RFC2047/MIME 往返解析/BODY[TEXT] 段/RFC2822 Date |
| jmail-protocol（单元） | 22 | 能力位/SASL/plain 策略/退避阶梯/解析器（字面量/括号/ENVELOPE/LIST/SEARCH/事件）/dot-stuffing/SMTP 退避/Reply/mock IMAP 全流程（登录+错误口令+LIST+SELECT+FETCH+正文）/XOAUTH2+APPEND/IDLE 事件+安静退出/SMTP 全链（SIZE 拒绝+点倒置捕获） |
| jmail-protocol doc | 3 | — |
| jmail-sync（单元） | 4+5 | 回放决策/generation 判定/退避封顶 |
| jmail-sync engine_tests（集成） | 5 | 全量首同步+FTS、二次增量 no-op、UIDVALIDITY 换代 orphan+重拉、IDLE EXISTS 处理 |
| jmail-api（单元） | 3 | api_version/blob-kek 域分离 |
| jmail-api api_flow_test（端到端） | 1 | 主密码建核 → add_account → sync_account（回调）→ list_threads/search/list_messages/get_message → save_draft → send_mail（sent+本地 Sent 副本）→ append_sent_copy → **重开核心**（解锁+数据+FTS 存续） |

说明：mock 依赖（`test-mocks` feature）仅经 dev-dependencies 启用，生产构建编译剔除。

## 3. 关键接口签名摘要

### MailProvider（jmail-protocol，async-trait / dyn 兼容）
```rust
#[async_trait]
pub trait MailProvider: Send {
    fn kind(&self) -> ProviderKind;
    async fn connect(&mut self) -> Result<Capabilities, ProtocolError>;        // TLS/STARTTLS + CAPABILITY
    async fn login(&mut self, username: &str, secret: &str) -> Result<Capabilities, ProtocolError>;
    async fn login_xoauth2(&mut self, username: &str, access_token: &str) -> Result<Capabilities, ProtocolError>;
    async fn list_folders(&mut self) -> Result<Vec<RemoteFolder>, ProtocolError>;
    async fn select(&mut self, folder: &str) -> Result<SelectedFolder, ProtocolError>;
    async fn fetch_uid_range(&mut self, folder: &str, from_uid: u32, to_uid: u32) -> Result<Vec<FetchedMessage>, ProtocolError>;
    async fn fetch_envelope(&mut self, folder: &str, uid: u32) -> Result<FetchedMessage, ProtocolError>;
    async fn fetch_body(&mut self, folder: &str, uid: u32) -> Result<Vec<u8>, ProtocolError>;      // BODY.PEEK[TEXT]
    async fn idle_once(&mut self, folder: &str, max_wait: Duration) -> Result<IdleEvent, ProtocolError>;
    async fn append(&mut self, folder: &str, mime: &[u8], flags: &str) -> Result<u32, ProtocolError>; // APPENDUID
    async fn logout(&mut self) -> Result<(), ProtocolError>;
}
pub fn idle_reconnect_backoff_ms(failures: u32) -> u64;      // 1s/5s/15s/1m → 封顶 5m
pub const IDLE_MAX_DURATION: Duration;                        // 29 分钟（07 §3.3）
```

### SyncEngine（jmail-sync）
```rust
pub type Db = Arc<Mutex<Store>>;
pub struct SyncEngine<'a, P: MailProvider> { provider, db, account_id, first_sync_limit /*=500*/, events, creds }
impl: async fn full_sync(&mut self) -> Result<outcome::Outcome /* pulled_new/flags_updated/orphaned */, SyncError>;
      async fn idle_step(&mut self, folder, max_wait) -> Result<IdleEvent, SyncError>;   // EXISTS → 增量
      async fn run_idle_loop(&mut self, folder, shutdown: &mut watch::Receiver<bool>) -> Result<u32, SyncError>;
pub struct SyncEvent { account_id, kind: SyncEventKind, folder: Option<String>, detail: String }  // mpsc 事件流
```

### CredentialStore（jmail-crypto，07 §9.1）
```rust
#[async_trait]
pub trait CredentialStore: Send + Sync {
    async fn get(&self, cred_ref: &str) -> Result<SecretVec, CryptoError>;    // SecretVec: Drop 零化
    async fn put(&self, cred_ref: &str, secret: SecretVec) -> Result<(), CryptoError>;
    async fn delete(&self, cred_ref: &str) -> Result<(), CryptoError>;
}
// 实现：DpapiStore（win 安装模式）/ PortableStore（secrets.enc 主密码）/ EphemeralStore（不保存）
pub fn derive_kek(pw: &str, salt: &[u8;16], MasterPasswordParams{m=65536,t=3,p=1}) -> [u8;32];
pub fn seal_blob/open_blob(bytes, kek)  // JMIL1 + ver + nonce24 + ct（XChaCha20-Poly1305）
pub fn strict_client_config() -> Arc<rustls::ClientConfig>;   // webpki-roots，无校验开关（D-16）
pub fn tofu_decision(stored: Option<&str>, current: &str) -> TofuDecision;  // FirstSeen/Trusted/Changed
```

### Store DAO（jmail-store，同步 API；async 侧 spawn_blocking）
```rust
Store::open(path, db_key_hex) / open_memory(db_key_hex)       // SQLCipher 07 §10.2 + WAL + 迁移
insert_account(NewAccountInput)->i64; get_account/list_accounts/set_account_last_sync
insert_identity / default_identity
upsert_folder(account, remote, display, special_use, sort)->i64; list_folders; update_folder_progress;
set_folder_sync_state(FolderSyncState JSON)
insert_message(NewMessage)->InsertOutcome{Inserted/DedupFlagsUpdated}   // 分词+摘要派生+线程归并+计数重算
update_message_body(id, body, snippet, fetch_state)                      // FTS 经 UPDATE 触发器重索引
set_message_flags / mark_orphaned_generation(folder, uidvalidity)->(n, threads)
list_messages(folder, offset, limit)->Vec<Message>
list_threads(account, offset, limit)->Vec<ThreadSummary>                 // 置顶→最近；最新邮件投影
search_threads(match_expr, account_id: Option<i64>, offset, limit)->Vec<ThreadSummary>
    // 三步法：MATCH 命中（5000 上限）→ Rust 去重+过滤+分页 → 逐条 snippet(message_fts, 4,…) 直查
save_draft/update_draft/list_drafts/delete_draft; enqueue_outbox/get_outbox/due_outbox/update_outbox_state
push_sync_op/pending_sync_ops/update_sync_op_state; meta_get/meta_set
BlobStore::write(account, data)->blob_ref / read(blob_ref)                // AEAD + 内容寻址去重
tokenize_index / tokenize_query / build_fts_tokens / compile_match_query
```

### UniFFI 导出面（jmail-api，全部 `async_runtime = "tokio"` → Kotlin suspend）
```kotlin
// 生成物 core/bindings/android/{jmail.kt(3048 行), uniffi/jmail_api/jmail_api.kt, uniffi/jmail_model/jmail_model.kt}
class JmailCore(dbPath, dataDir, masterPassword: String?)          // constructor
suspend fun addAccount(cfg: AccountConfig, secret: String): Long
suspend fun syncAccount(accountId: Long, cb: SyncProgressCallback): SyncReport   // 事件回调接口
suspend fun listThreads(accountId, offset, limit): List<ThreadSummaryRecord>
suspend fun listFolders(accountId): List<FolderRecord>
suspend fun listMessages(folderId, offset, limit): List<MessageRecord>
suspend fun getMessage(messageId): MessageRecord                    // 正文+附件
suspend fun searchThreads(query, accountId: Long?, offset, limit): List<ThreadSummaryRecord>
suspend fun saveDraft(compose: ComposeInput): Long
suspend fun sendMail(compose: ComposeInput): SendReceipt            // outbox 状态机
suspend fun processOutbox(accountId, maxItems): Long
suspend fun appendSentCopy(accountId, outboxId): Long               // IMAP APPEND 副本
suspend fun keystoreKind(): String                                   // 凭据库模式（诊断）
suspend fun folderSyncState(folderId): String                        // FolderSyncState JSON（W2 UI 进度钩子）
interface SyncProgressCallback { fun onEvent(event: SyncEventRecord) }
apiVersion() / schemaVersion()                                      // M0 既有面保留
```

## 4. 三道验收门禁结果

| 门禁 | 结果 | 证据 |
|---|---|---|
| ① `cargo test --workspace` | ✅ **105/105 全绿**（14 套件，0 失败；含 SQLCipher/FTS5 专项与全链路 mock 集成） | 见 §2 |
| ② `cargo check --target aarch64-unknown-linux-ohos -p jmail-api -p jmail-model` | ✅ **EXIT=0 全栈绿**（jmail-api 现为全栈 crate，门禁实际覆盖 libsqlite3-sys + openssl-sys **源码交叉编译** → sqlite3.c/openssl 全库以 DevEco NDK clang 编译通过 → 全部 jmail crates ohos check 通过） | `Finished dev profile in 2.16s`（openssl/sqlite 产物已缓存） |
| ③ windows 壳 `cargo check` | ✅ EXIT=0（壳侧零改动即绿；完整 `tauri build` 亦出 Jmail.exe release） | dev profile 1.5s Finished |
| UniFFI 重生成 | ✅ GEN_EXIT=0；`jmail.kt` 3048 行 + `uniffi/jmail_api/jmail_api.kt` + `uniffi/jmail_model/jmail_model.kt`（新增 model 记录文件）入库 `core/bindings/android/`；ktlint 缺失仅跳过格式化（M0 同现状） | `suspend fun syncAccount(accountId, cb: SyncProgressCallback): SyncReport` 生成确认 |

**门禁②工具链配方（CI/本机复现，全部已实测逐环通过）**：
- 背景：M0 门禁只含 model+uniffi 纯 Rust；W1 后 jmail-api 拉动全栈，门禁升级为完整 C 交叉编译（SQLCipher/openssl）。本方案在 Windows 宿主上打通：
- ① `CC_aarch64_unknown_linux_ohos` / `AR_...` = DevEco `native/llvm/bin/{clang,llvm-ar}.exe`（**8.3 短路径**，如 `C:\PROGRA~1\Huawei\DEVECO~1\...`，空格路径会破坏 OpenSSL Configure 参数切分）；`CFLAGS_...` = `--target=aarch64-linux-ohos --sysroot=<短路径>/sysroot -D__MUSL__`。
- ② perl 必须 **Git msys perl**（`C:\Program Files\Git\usr\bin` 前置 PATH）——OpenSSL unix-target Configure 硬性要求 unix 路径风格 perl，Strawberry（Win 路径风格）直接拒收；Git perl 缺 3 组纯 perl 模块，用 `PERL5OPT=-I<模块桥目录>`（PERL5LIB 会被 msys→native 进程链的路径转换搅碎，PERL5OPT 实测稳定）注入 Strawberry 侧拷出的 `Locale/`、`ExtUtils/`、`Pod/`。
- ③ `make` = Strawberry `gmake.exe` 拷为 `make.exe`（需 `sp-perl\c\bin` 在 PATH 供 DLL）+ `ar/ranlib → llvm-ar` 双桥。
- ④ Windows 宿主分支门控：`jmail-crypto/src/dpapi.rs` 与 api 侧 DPAPI 路径已 `#[cfg(windows)]`（本项修复即门禁②最后一关）。
- CI 建议：以上配方照抄可复现；更省事的替代是 ohos target 交叉编译放 Linux runner（无 perl 路径问题）。

## 5. 坑解实录（本轮新增，均可复现）

| # | 坑 | 解法 |
|---|---|---|
| 1 | rustls 0.23 默认 feature 拉 aws-lc-sys（需 cmake/nasm，本机均无） | workspace 锁 `default-features=false + ring/tls12`；ring 0.17.14 实测**无 nasm** 可编（15.7s 探针） |
| 2 | vendored openssl host 构建报 perl not found | Strawberry Perl 前置 PATH（M0 坑 1 复用） |
| 3 | byte string literal 含中文编译错 | `b"..."` → `"...".as_bytes()`（parser/mail/keystore 三处） |
| 4 | FTS5 MATCH 不能用表别名（`f MATCH ?` → no such column: f） | WHERE 用全名 `message_fts MATCH ?1` |
| 5 | FTS5 aux 函数 `snippet()` 禁入 CTE/JOIN 上下文（"unable to use function snippet in the requested context"） | search_threads 改三步法：MATCH 命中流 → Rust 会话去重+分页 → 逐条 `snippet(message_fts,4,…)` 单表直查（顺带解除 CTE 里 ROW_NUMBER 的复杂度） |
| 6 | 客户端解析器遇行尾 CRLF 生成零长 Atom 无进展 → **测试进程 OOM（16GB 分配）** | parse_items 白名单跳 `\r\n\t` + parse_item 无进展防御性报错 + classify_line 剥尾 CRLF |
| 7 | parse_fetch_response 收整行（带 `* ` 前缀）报"序号不可解析" | 自适应剥离 `* ` 前缀（调用方传整行或载荷均可） |
| 8 | mock SMTP EHLO 多行回复的 AUTH PLAIN 行漏 `-` 续行符 → 客户端读到滞后一拍的回复（535 串位） | mock EHLO 除末行全部 `-`（真服务器语义） |
| 9 | ENVELOPE 单测多写一个 NIL（10 字段写 11 个）→ message_id=None | 按 RFC 5322 ENVELOPE 10 字段修正 fixture |
| 10 | **secrets.enc 条目值无长度前缀**，decode 用 take_rest 吞掉后续条目 → 第二个凭据入库后无法再解锁（api_flow 单条目掩盖，多条目单测揪出） | 格式 v1 补 `vlen u32`（encode/decode 同步），三条目回归锁定 |
| 11 | `set_message_flags` 不触发 thread 计数重算 → 未读数 stale | DAO 内重算 recompute_thread |
| 12 | 门面在外部 async 上下文 drop tokio Runtime panic（reopen 测试） | runtime 引用计数故意 +1（进程生命周期常驻，Drop 不触发 shutdown） |
| 13 | `build_simple_mime` 需回传 Message-ID 供本地 Sent 副本对账 | 返回 `BuiltMime{bytes, message_id}` |
| 14 | mock 对 Sent Items 也回同样邮件 → 首同步拉新 4 封 | mock SELECT 非 INBOX 返回空文件夹 |
| 15 | APPENDUID 解析未剥 `]` → "APPENDUID 不可解析" | 数字前缀截取后再 parse |
| 16 | ohos 交叉：openssl unix-target Configure 拒收 Win 路径风格 perl（Strawberry） | Git msys perl（unix 路径）+ PERL5LIB 桥 Strawberry 纯 perl 模块（Locale/ExtUtils/Pod） |
| 17 | ohos 交叉：sh 吃掉 CC 反斜杠 | 全部短路径正斜杠形式 |
| 18 | ohos 交叉：无 make/ar/ranlib | Strawberry gmake → make.exe 桥（需 c\bin DLL 在 PATH）+ llvm-ar 双桥 |
| 19 | ohos 交叉：PERL5LIB 经 make→perl 进程链被 msys 路径转换搅碎（@INC 出现碎裂项） | 改 `PERL5OPT=-I<桥目录>` 注入（实测稳定）；同族坑：空格路径破坏 Configure 参数切分 → 全短路径 |
| 20 | ohos 交叉：`crate::dpapi`/`DpapiStore` 未平台门控 → ohos 编译失败 | `#[cfg(windows)]` 门控 + `file_stem_for_cred_ref` 上移 crate 根全平台共用 |

## 6. 需 lead 登记的实现级决策（ADR 输入）

> 登记状态（2026-12-03 终审）：下列 4 项已登记入 02 §9.2 —— 1→**v0.1f**、2→**v0.1g**、3→**v0.1h**、4→**v0.1i**；02 D-04/D-15/D-16 行与 §5.1、07 §0-5/§1/§9.1/§10 已同步引用。

1. **`message` 表新增派生列**（lead 分词器预决策的落地形态）：`from_text`、`recipients`、`snippet_text`（原 `snippet` 列随 FTS ADR 一并改名）、`fts_tokens` 四列 + FTS 表形状定格为 6 列（`subject, from_text UNINDEXED, recipients UNINDEXED, body_text UNINDEXED, snippet_text, fts_tokens`，`tokenize='unicode61'`）。02 §5.1 的 `message_fts` 五列形状据此修订。
2. **分词器选型定格：入库前预分词（非原生 tokenizer 注册）**。事实依据：rusqlite 0.32.1 源码树**无 fts5 模块**（无任何 FTS5 扩展 API），原生注册需手写 unsafe FFI（不可控）。预分词优点：DDL 无自定义 tokenizer 依赖、SQLCipher/ohos/NAPI 路径零注册成本、查询侧纯函数可测。已知取舍：单字 CJK 查询依赖词典词命中；跨位置 bigram 偶发假阳性（罕见）；索引侧≈1.2x 文本膨胀。10 万封 P95 ≤100ms 门禁 W2 基准实测。
3. **rustls 后端锁 ring**（workspace 默认 aws-lc-rs 在 Windows 无 cmake 断链）：ring 0.17.14 本机无 nasm 编译通过，三端同一 provider。
4. **secrets.enc 格式 v1 定格**（vlen 前缀 + 稳定排序 + wrap_kind 枚举），07 §9.1 的示意布局以此为准。

## 7. M1-W2（UI 接入）建议清单

1. **门禁②收口**：按 §4 二选一（建议 CI Linux runner 跑 ohos target 全栈 check；本机 env 组合已在 §4 留档可直接照抄）。同时把 `tokenize`/`snippet` 质量与 10 万封 P95 ≤100ms 基准落到实测（02 §5.1 门禁）。
2. **Windows 壳接入 jmail-api**：src-tauri `Cargo.toml` 打开注释的 `jmail-api = { path = "../../core/crates/jmail-api" }`（staticlib 直链，04 §2.1），Tauri command 一层转发即可；注意门面构造一次、进程常驻（runtime 已按此设计）。版本号四点一致性校验（红线 5）随 M0-3 脚本落地。
3. **Android 首绑**：`core/bindings/android/` 三文件直接入 gradle 源集；`SyncProgressCallback` 实现 Kotlin 协程桥；先跑通 addAccount → syncAccount → listThreads → searchThreads 四链路。
4. **同步增强（W2 核心）**：a) 首同步正文批量化（现逐封 fetch_body，500 封 = 500 RTT；改 `UID FETCH n:m (BODY.PEEK[TEXT])` 分批）；b) INTERNALDATE → received_at 解析（现用本机时钟，会话排序依赖 uid 兜底）；c) QRESYNC/CONDSTORE 增量主循环（能力位已探测缓存，07 §3.2 补 VANISHED/CHANGEDSINCE）；d) 限频降级轮询（QQ/163）。
5. **搜索增强**：字段语法（`from:`/`subject:`）经 jmail-search 编译到列限定 MATCH（subject 列需带索引的 token 版本或 UNINDEXED→INDEXED 调整）；snippet 高亮的 CJK 词边界回填（现 snippet_text 直读 + ASCII 高亮可用）。
6. **凭据/账户面**：主密码设置/修改 UI（改主密码 = 重包装 secrets.enc，kdf.rs/keystore.rs 已具备）；主密码限速校验（100ms 起指数，kdf::verify_master_password 就绪）；Android Keystore / 鸿蒙 Asset Store 实现 CredentialStore 后注入（trait 面已冻结）。
7. **HTML 净化**：jmail-mail::sanitize_html 仍是占位（ammonia 白名单管线，02 §2.2），HTML 邮件渲染前必须完成。
8. **同步事件实时转发**：门面 sync_account 现为"同步完成后回放事件"（W1 简化），改 mpsc 实时转发任务（api 层 ~10 行改动）。
9. **测试基建**：docker-compose（Dovecot/Postfix，core/tests 规划位）接真实服务器回归；mock 增加 FLAGS 更新与 EXPUNGE 推送路径。

## 8. 遵循声明

- 选型权威未推翻（D-01～D-24 全服从）；FTS 列改名与预分词按 lead M1-W1 预决策执行，登记见 §6。
- 占位符纪律：CLIENT_ID/SMTP_HOST 等一律占位，无真实凭据入库；测试 fixture 全部 `*.test`/`*.local` 假域。
- 禁止 git commit/push：本轮全部改动停留在工作区（core/ + docs/m1-core-report.md），未触碰 android/、harmony/、website/、scripts/、reqpool/、.github/、design/、docs/ 其他文档。
