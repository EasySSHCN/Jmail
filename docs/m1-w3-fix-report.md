# M1-W3 修正与补齐（m1-w3-fix-report）

> 版本 v1.0 · 2026-12-03 · 执行档（GLM-5.3-Flash 子代理 m1w3-fix）· 权威服从：docs/02 D-01～D-24、AGENTS.md 红线
> 结论：**终审遗留两条红线修正完成（D-02 DPAPI 归位 / D-04 blobs zstd）+ W2 十项接口缺口全部落地 + 壳侧桥接正规化 + 绑定再生成入库；门禁① cargo test --workspace 122/122 全绿（W1 基线 105 全数包含）**，门禁② ohos 交叉 check 绿、门禁③ 壳 check 绿；产出 3 项 ADR 建议条目（§5，供 lead 登记 02 §9.2 v0.1l～v0.1n）。

---

## 1. 红线修正对照

### 1.1 D-02：DPAPI 归位 jmail-platform（m1-w1-review §4 P-02c）

| 项 | 修正前（违线态） | 修正后（合规态） |
|---|---|---|
| 平台 FFI | `jmail-crypto/src/dpapi.rs` 手写 `CryptProtectData/CryptUnprotectData/LocalFree` extern（核心 crate 直调平台 API） | **文件删除**；FFI 整体迁至 `jmail-platform/src/dpapi.rs`（平台 crate 即平台边界层，合规） |
| 注入面 | `DpapiStore` 内部直接调 `crate::dpapi::protect/unprotect` | 新 trait `jmail_platform::dpapi::DpapiProvider`（protect/unprotect，错误统一 String）；`DpapiStore::with_provider(dir, Arc<dyn DpapiProvider>)` 注入调用 |
| 默认实现 | — | `WindowsDpapiProvider`（cfg(windows)，用户范围 + CRYPTPROTECT_UI_FORBIDDEN，语义与 W1 逐字节一致） |
| 门面调用点 | `jmail-api::JmailCore::new` 直接调 `dpapi::protect/unprotect`（db_key 包装/解包） | 门面构造同一 `Arc<dyn DpapiProvider>`：db_key 包装与 `DpapiStore` 共用 provider 实例；门面 crate 内零平台 FFI |
| 测试 | 仅 Windows 真机 roundtrip | 全平台内存 mock provider（`MockDpapi`）：注入 roundtrip（断言落盘文件为 provider 密文 `MOCKDPAPI:` 前缀）+ provider 失败传播（`CryptoError::Dpapi`）；Windows 真机 roundtrip 保留 |
| 格式兼容 | — | **secrets.enc v1 格式不变（ADR v0.1i 继续有效）**：`SecretsFile::create_dpapi` 仍接收"已保护字节"，只换底层调用点；W2 用户存量数据无感升级 |

### 1.2 D-04：blobs zstd 补齐（m1-w1-review §4 P-02d）

| 项 | 修正前 | 修正后 |
|---|---|---|
| 写路径 | `seal_blob(明文)`（不压缩，`.zst` 扩展名占位） | `zstd::stream::encode_all(明文, level 3)` → `seal_blob(压缩帧)` → 落盘；**内容寻址键不变**（明文 sha256，D-04 原文「内容寻址 zstd 存文件」落地） |
| 读路径 | `open_blob` 直出 | `open_blob` → zstd 魔数（`28 B5 2F FD`，RFC 8878）探测 → 透明解压；**无魔数（W1-W2 存量）自动回退明文直读——零迁移兼容** |
| 去重 | 同内容同 blob_ref | 不变（压缩前哈希口径，同内容幂等） |
| 单测 | 1 个 | 4 个：roundtrip+去重+篡改、压缩生效断言（重复 MIME 密文 < 明文/2）、存量明文回退直读、字节级无损往返 |

## 2. W2 报告 §7 十项接口缺口对照（逐项落地）

| # | 缺口 | 落地（jmail-api 用例 / UniFFI 导出名） | 测试 | 状态 |
|---|---|---|---|---|
| 1 | `list_accounts` | `list_accounts() -> Vec<AccountSummaryRecord>`（活跃账户投影，软删不出；壳侧 accounts.json 索引撤除） | api_flow w3_list_accounts…✅ | ✅ |
| 2 | `test_connection` | `test_connection(cfg, secret) -> ConnectionTestRecord`：IMAP/SMTP **分探**（单边失败互不掩盖）+ 各 20s 超时；壳侧 jmail-protocol 直连依赖撤除 | w3_list_accounts…（mock 全链 + 错误口令单边失败 + 缺配置不掩盖）✅ | ✅ |
| 3 | `list_thread_messages` | `list_thread_messages(thread_id, offset, limit)`（时间正序、排除 orphaned；DAO 新增同名单测覆盖分页） | w3_list_accounts… + m1_store_test ✅ | ✅ |
| 4 | `set_message_flags` | `set_message_flags(message_id, flags)`：本地即时生效 + thread 计数重算 + **sync_op（SyncOpType::Flags）入队**（payload 含 folder_id/uid/uidvalidity/flags，服务端 STORE 由同步/IDLE 回放消费——回放执行器为 W4 项，见 §7） | w3_list_accounts…（已读归零 + 星标位）✅ | ✅ |
| 5 | `delete_account` | `delete_account(account_id, purge) -> AccountDeleteReport`：**默认软删**（`is_enabled=0` + `extra.deleted_at`，消息/blob/凭据全保留可恢复）；`purge=true` 事务级联清 12 表相关行 + blob 文件删除 + 凭据删除（DAO `delete_account_cascade` 返回 blob_ref 清单，文件与 DB 解耦） | w3_delete_account_soft_and_purge ✅ + m1_store_test（软删保留/级联收集 5 refs/级联清空）✅ | ✅ |
| 6 | `list_outbox` | `list_outbox(account_id, offset, limit) -> Vec<OutboxRecord>`（id DESC 分页；跨重启队列可见，07 §5 完整态） | w3_outbox_listing_and_free_limit ✅ + m1_store_test ✅ | ✅ |
| 7 | `get_outbox_item` | `get_outbox_item(outbox_id) -> OutboxRecord`（recipients_json 解析容错） | 同上 ✅ | ✅ |
| 8 | 实时事件流 + sanitize_html + HTML 存储 | ①`sync_account` 改 **mpsc → 转发任务实时回调**（签名不变，W1"完成后回放"退役）；②`jmail-mail::sanitize_html` 落地 **ammonia 白名单**（脚本/事件属性/iframe/img/表单剥除，`<a>` 限 http/https/mailto + noopener noreferrer nofollow）；③HTML part 同步期落 blobs（`body_html_ref`），`get_message` 附 `safe_html`（原始 HTML 不出 FFI；纯文本邮件 None） | w3_safe_html_and_event_stream_shape ✅ + jmail-mail 3 个净化/解析单测 ✅ + sync HTML part 集成测试 ✅ | ✅ |
| 9 | 首同步正文批量化 | `MailProvider::fetch_body_range`（ImapClient：`UID FETCH a:b (UID BODY.PEEK[TEXT])` 单 RTT/批）；full_sync/idle_step 批量优先、失败回退逐封（W1 口径兜底）；500 封 500 RTT → 1 RTT | sync 集成测试（命令序列断言：批量命令存在、逐封不出现）✅ | ✅ |
| 10 | 免费账户数 5 权威校验 | `FREE_ACCOUNT_LIMIT=5`：`add_account` 开头 `count_enabled_accounts()` 权威拦截（Config 错误文案）；`free_account_limit()` 导出供 UI 提示 | w3_outbox_listing_and_free_limit（第 6 账户 core 拒绝）✅ | ✅ |

**新 UniFFI 面**：`AccountSummaryRecord` / `ConnectionTestRecord` / `OutboxRecord` / `AccountDeleteReport` 四 Record + `MessageRecord.safeHtml` 字段 + 上述全部 suspend 用例（生成物验证见 §4）。

## 3. 壳侧适配影响（windows/src-tauri）

| 项 | 变化 | 前端影响 |
|---|---|---|
| `test_connection` | 桥接层 jmail-protocol 直测 → 直调门面正规用例；**handler 名与 DTO 形状不变**（ConnTestInput/ConnTestResult 原样） | **零改动** |
| `list_accounts` | accounts.json 展示索引撤除 → 门面 `AccountSummaryRecord` 投影；返回体**新增** `authType`/`isEnabled` 字段（camelCase） | 现有字段 id/email/displayName/color/provider 全兼容，零必改；老 `data\accounts.json` 文件不再读写（磁盘文件保留待清理任务） |
| `get_message` | HTML 邮件 `safe_html` 取门面净化输出，纯文本回退壳侧转义链；`MessageDto` 新增 `safeHtml` 字段 | 零必改（前端 sandbox="" iframe 渲染链路不变） |
| `add_account` | 免费上限由 core 权威拦截（壳侧不再自行计数） | 零必改（第 6 账户错误文案经既有错误弹窗展示） |
| 新增 handlers | `list_thread_messages` / `set_message_flags` / `delete_account` / `list_outbox` / `get_outbox_item`（已注册 invoke_handler） | 可选接入：设置页「删除账户」与快捷键 E/#/S/U 占位可解除；不接入不影响现有功能 |
| Cargo.toml | `jmail-protocol` 直连依赖**撤除**（壳只依赖 jmail-api/jmail-model，红线 2 依赖链更纯净） | — |

**前端必改清单：无**（所有既有 handler 名、参数、返回兼容字段不变；新字段与新增 handler 均为增量）。

## 4. 验收门禁（全部真实执行）

| 门禁 | 命令 | 结果 |
|---|---|---|
| ① `cargo test --workspace`（core） | `--no-fail-fast` 全量 | ✅ **122/122 全绿，0 失败**（api 3+5、crypto 19、mail 10+9、model 3、protocol 22+3、rules 2、store 18+13+4、sync 11；W1 基线 105 全数包含且全绿，新增 17） |
| ② `cargo check --target aarch64-unknown-linux-ohos -p jmail-api -p jmail-model` | W1 配方（DevEco NDK clang 短路径正斜杠 + Git msys perl + PERL5OPT 桥 + make/ar 桥） | ✅ **EXIT=0，`Finished dev profile in 19.81s`**（openssl/sqlite C 产物缓存命中；jmail-platform/jmail-crypto/jmail-api 全栈 ohos 编译通过——DPAPI FFI 与实现全部 cfg(windows) 门控验证） |
| ③ windows 壳 `cargo check` | src-tauri（jmail-api 全栈 + zstd/ammonia 新链） | ✅ **EXIT=0，`Finished dev profile in 35m 29s`**（壳侧 OpenSSL 因指纹变化源码重编一次；除 LNK4099 PDB 噪音外零代码 warning；jmail-protocol 直连依赖撤除后壳编译链更净） |
| UniFFI 再生成 | `cargo build -p jmail-api` + `uniffi-bindgen generate --library target/debug/jmail_api.dll --language kotlin` | ✅ GEN_EXIT=0：`uniffi/jmail_api/jmail_api.kt` **3073 行**（22 个 suspend 方法含 8 个新用例 + 4 新 Record + safeHtml 字段，逐项 grep 验证）+ `uniffi/jmail_model/jmail_model.kt` **2014 行**；**顶层 `jmail.kt`（3048 行，W1 遗留布局）为过期产物且与新 jmail_api.kt 类定义冲突（JmailCore 双重定义会致 Kotlin 编译失败），已删除**——Android 源集按 `uniffi/` 目录收取即可 |

## 5. ADR 建议条目文本（供 lead 登记 02 §9.2，v0.1l 起）

> 以下三条按 02 §9.2 表尾格式拟定，lead 确认后登记，并同步 02 §1.1/§2.2/D-02/D-04 行、07 §9.1/§13 引用。

| 编号 | 关联 | 建议条目文本 |
|---|---|---|
| **v0.1l** | D-02 | DPAPI 归位平台 crate：`DpapiProvider` trait（protect/unprotect，错误 String）定义于 `jmail-platform`，`WindowsDpapiProvider` 默认实现（用户范围 + CRYPTPROTECT_UI_FORBIDDEN）与全部 DPAPI FFI 仅存在于该平台 crate（cfg(windows)）；`jmail-crypto::DpapiStore` 只经 `with_provider` 注入调用（全平台可编译），门面 db_key 包装与凭据库共用同一 provider 实例；**secrets.enc v1 格式不变（v0.1i 继续有效）**，存量凭据无感升级；测试注入内存 mock provider（不依赖 Windows 真机）。实现锚点：`core/crates/jmail-platform/src/dpapi.rs`、`jmail-crypto/src/keystore.rs` |
| **v0.1m** | D-04 | blobs zstd 落地：raw MIME/草稿/HTML part 落盘 = zstd level 3 → XChaCha20-Poly1305（AEAD 序列不变，v0.1a 继续有效）→ 内容寻址文件（键 = **压缩前**明文 sha256，路径/去重口径不变）；读取侧按 zstd 魔数（28 B5 2F FD）探测透明解压，M1-W3 前存量无帧文件明文回退直读（**零迁移**）；实现锚点 `jmail-store/src/blobstore.rs`（D-04 原文「内容寻址 zstd 存文件」至此全文落地） |
| **v0.1n** | D-02 | 门面接口面扩充（M1-W3）：账户面 `list_accounts`/`delete_account`（**默认软删** `is_enabled=0`+`extra.deleted_at` 可恢复；purge 事务级联 12 表+blob 文件+凭据）/`free_account_limit`（免费 5 上限权威入 core，UI 拦截口径退役）；连接面 `test_connection`（IMAP/SMTP 分探 + 20s 超时，壳侧桥接退役）；阅读面 `list_thread_messages`/`set_message_flags`（本地即时生效 + sync_op 队列记录，服务端 STORE 回放执行器后置）/`get_message.safe_html`（ammonia 白名单净化后出 FFI：脚本/事件属性/iframe/远程 img/表单剥除，`<a>` 限 http/https/mailto + noopener noreferrer nofollow，原始 HTML 不出 FFI；HTML part 存 blobs `body_html_ref`）；队列面 `list_outbox`/`get_outbox_item`；`sync_account` 事件实时转发（mpsc→回调，完成回放退役）；首同步正文批量化 `UID FETCH a:b (BODY.PEEK[TEXT])`（失败回退逐封）。实现锚点：`jmail-api/src/lib.rs`、`jmail-protocol/src/{lib,imap}.rs`、`jmail-sync/src/engine.rs` |

## 6. 坑解实录（本轮新增）

| # | 坑 | 解法 |
|---|---|---|
| 1 | rsproxy.cn 下载 API 持续 504（zstd/ammonia 新依赖拉不到） | cargo 源临时切官方 `index.crates.io`（fetch 一次拉齐）；注意官方与 rsproxy 的 registry **缓存目录隔离**，编译期必须保持同源——全部 cargo 工作完成后再恢复 rsproxy（本轮恢复动作见 §8） |
| 2 | ohos 交叉 OpenSSL 无故全量重编：CC 值混入反斜杠（pwsh 变量拼接 `$llvm/clang.exe` 中 `$llvm` 为反斜杠短路径），且与 W1 成功指纹不一致触发 openssl-sys 重编 + sh 剥反斜杠直接报 No such file | CC/AR/CFLAGS 全部**纯正斜杠短路径**（`C:/PROGRA~1/...`）——既命中 W1 缓存指纹（C 产物零重编，19.8s 完成全栈 check），又避开 sh 剥斜杠（W1 坑 17 同源） |
| 3 | `WindowsDpapiProvider` FFI impl 未加 `#[cfg(windows)]` → ohos 编译 LocalFree/Crypt* 找不到（7 errors） | impl 块整体 `#[cfg(windows)]`；类型与 trait 定义保持全平台可见（门面 cfg(windows) 引用不受影响）；DataBlob 同步门控 |
| 4 | byte string literal 中文再次编译错（W1 坑 3 复现） | `b"..."` → `"...".as_bytes()`（jmail-mail 测试） |
| 5 | `html_from_body_section` 对任意内容都返回 Some：mail-parser 包装 text/html 头后会对纯文本也产出 body_html → 纯文本邮件误存 HTML part | 裸正文段先做 **HTML 标记探测**（`<p`/`<div`/`<html`/`<b>` 等 15 项小写包含判定），无标记 → None；带 MIME 头的段（真实 BODY[TEXT] 形态）第一遍直接解析 |
| 6 | BlobStore 单测并发竞态：多个测试共享 `temp_dir/pid` 同根目录，并行互相 remove_dir_all → read 失败 | tmp_root 按 **tag 隔离**（`jmail_blobstore_<pid>_<tag>`） |
| 7 | 顶层 `jmail.kt`（3048 行）为 W1 遗留旧布局：本轮 bindgen 只更新 `uniffi/{jmail_api,jmail_model}/`，旧文件类定义与新文件重复（JmailCore 双定义）会致 Kotlin 编译冲突 | 删除过期顶层文件；Android 源集按 `uniffi/` 收取（报告 §4 已注明） |
| 8 | 壳侧旧 `list_accounts`（accounts.json 版）与新投影版重名 | 删旧 handler 与索引读写函数；AccountIndexEntry 结构随 accounts.json 一并退役 |
| 9 | pwsh Get-Content/-replace/Set-Content 处理 UTF-8 中文源码 → 编码搅碎文件损毁（dpapi.rs 一度乱码） | **UTF-8 中文源码只经 read/edit 工具**修改；pwsh 仅用于无中文的机械变换或改后立即校验 |

## 7. W4（下一波）建议

1. **sync_op 回放执行器**：`set_message_flags` 已入队 Flags op，W4 在同步/IDLE 循环补 STORE 回放（pending_sync_ops → UID STORE FLAGS → update_sync_op_state；冲突策略复用 decide_replay，D-14）。
2. **凭据/主密码面**：便携主密码三选一接入设置页（04 §4.3，kdf/keystore 已就绪）；主密码限速校验；软删账户「恢复」用例（undo delete_account）。
3. **壳侧前端跟随**：设置页删除账户解禁（接 delete_account，默认软删 + 二次确认 purge）、E/#/S/U 快捷键解占位（接 set_message_flags）、会话邮件卡堆叠（接 list_thread_messages，01 §3.2 完整体）、outbox 列表页（接 list_outbox）。
4. **jmail-img:// 图片代理**（04 §3.3 W3 顺延项）：净化器已剥远程 img，图片显示按钮需壳侧自定义协议 + 白名单缓存；cid: 内联图随附件管道一并处理。
5. **附件落盘管道**：mock/同步链路 attachment.blob_ref 仍为占位引用，W4 补 BODY[ATTachment] 拉取 + blob 落盘 + 净化文件名。
6. **体积盯防**：zstd（~1MB）+ ammonia（~2MB）静态链入后重测 release exe（W2 基线 22.98MB / 上限 25MB，01 M1 硬指标）。
7. **CI**：ci-core 补 `--no-fail-fast` 与 Bindings 同步校验（本轮 §4 布局变化后旧校验脚本若引用顶层 jmail.kt 需更新）。

## 8. 遵循声明与现场恢复

- 选型权威未推翻（D-01～D-24 全服从）；三条 ADR 建议文本待 lead 登记（02 §9.2 表尾格式见 §5），**登记前本轮实现即为「已报告待登记」态，不构成静默偏离**。
- 占位符纪律：测试 fixture 全部 `*.test`/`*.local` 假域与 mock；无真实凭据入库。
- 禁止 git commit/push：全部改动停留工作区（core/、windows/src-tauri/、docs/m1-w3-fix-report.md）；未触碰 android/、harmony/、website/、scripts/、reqpool/、.github/、design/、windows/src/、docs/ 其他文档。
- 现场恢复：编译期临时切换的 cargo 全局源（`~/.cargo/config.toml`，备份 `config.toml.w3bak`）已于全部门禁完成后恢复 rsproxy；临时桥目录（%TEMP%\ohos-bridge）为 W1/W2 配方同款可复用，无需清理。

——报告完（v1.0 · 2026-12-03 · m1w3-fix）
