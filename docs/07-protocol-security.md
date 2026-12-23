# Jmail 协议与安全设计（07）

> 版本 v0.1 · 2026-12-03 · 专项档（协议与安全）· 上游输入：brief、01、02、03
> 本文服从 02-技术架构.md D-01～D-24（全项目选型权威）；如有差异仅登记于 §17，不另起炉灶。

## 0. 结论先行

1. **协议栈四通道**：IMAP（主力）→ POP3（兼容兜底）→ SMTP（发送）→ Gmail API（公测主通道）；JMAP 编译期 feature gate 预留（D-03），UI 不露出。
2. **IMAP 增量同步**以 CONDSTORE/QRESYNC 为主干、UID 窗口为退化路径、IDLE 为实时通道（29 分钟保活重连），能力探测结果缓存于账户级 `extra`（D-13）。
3. **默认全 TLS**：993/465 隐式 TLS；143/587 强制 STARTTLS（升级后二次 CAPABILITY 防降级剥离）；明文仅用户显式开启且 OAuth 账户硬禁；证书强校验无任何远程开关，仅允许按服务器 TOFU 信任（D-16）。
4. **凭据三端系统级加密**：Win DPAPI / Android Keystore AES-GCM / 鸿蒙 Asset Store；便携模式主密码 Argon2id + XChaCha20-Poly1305；DB 只存 `cred_ref`（D-15）。
5. **本地数据分级加密（D-04a 已通过）**：SQLite 走 SQLCipher，blobs/（raw MIME）逐文件 AEAD（XChaCha20-Poly1305），密钥由 KEK 派生；默认开启，性能敏感设备可整体降级关闭（降级时首启强提示）。与 FTS5 外部内容表共存：bundled-sqlcipher 构建链启用 FTS5 宏，`jmail` 分词为入库前预分词（02 §9.2 ADR v0.1g），不依赖连接级注册、不受 codec 影响；`db_key` 独立随机生成、由主密码派生 KEK 包装，改主密码无需重写库——已按 02 §9.2 登记 ADR D-04a（§17）。
6. **OAuth2**：Gmail 内测走 IMAP XOAUTH2（受限范围 `mail.google.com/`）、公测切 Gmail API 敏感范围；Outlook 用 Entra 公共客户端 + PKCE；QQ/163/126 走授权码向导（无 OAuth，01 附录 B）。token/refresh 一律入 KeyStore，401 触发单次静默刷新。
7. **发送队列**：outbox 状态机（queued→sending→sent/failed，retrying 指数退避 ≤5 次），发送前 SIZE 探测服务器限额，超限明确报错；成功后后台 APPEND 副本到 Sent，不阻塞返回。
8. **反钓鱼**：解析 Authentication-Results（SPF/DKIM/DMARC）+ 9 位 `risk_flags`，阅读页三态横幅（绿/黄/红）；危险附件与仿冒域名打开前二次确认。
9. **远程内容默认阻断**：sandbox iframe + CSP + 禁 JS；图片经 Rust 代理（无 cookie、最小 UA、10MB/15s 限额）后以 `jmail-img://` 提供；白名单按发件域 opt-in。
10. **隐私基线**：邮件数据不出站（仅用户自己的邮件服务商）；更新检查零标识；推送中继/崩溃统计 opt-in 默认关（D-18/D-19）；清单见 §14。

## 1. 选型确认（对齐 02 决策表）

| 本专项关注点 | 权威依据 | 确认与落实 |
|---|---|---|
| 协议适配器 / JMAP 预留 | D-03 | `trait MailProvider` 统一"资源 + 变更流 + 批量变更"；imap/pop3/smtp/gmail-api 落地，jmap 仅编译期 |
| 增量同步 | D-13 | CONDSTORE/QRESYNC 优先 → UID 窗口退化 → POP3 UIDL；UIDVALIDITY 变更 = 新 generation |
| 冲突 | D-14 | 待上推 sync_op 优先重放、以服务器响应为准；不可应用 → failed + 通知 |
| 凭据加密 | D-15 | KeyStore trait 三端注入；便携主密码 Argon2id + XChaCha20-Poly1305；密钥材料 zeroize |
| TLS | D-16 | rustls 统一实现；TLS1.2+ 优先 1.3；强校验硬下线；TOFU 指纹；企业 CA 导入 |
| 本地库 | D-04 | SQLite(rusqlite bundled) + FTS5 + `jmail` 分词（入库前预分词，02 §9.2 ADR v0.1f/v0.1g）；全库加密为本专项扩展（§17） |
| 推送中继 / 日志 | D-18/D-19 | 中继零邮件内容 opt-in；日志子系统分文件 + 地址脱敏；禁第三方统计 SDK |
| E2E | D-17 | rpgp + Autocrypt（M4 Pro），密钥入平台密钥库，本文只预留挂接点 |
| 协议依赖 | 02 §1.1 | `imap-proto`/`async-imap` 解析底座 + 自建客户端状态机；`lettre`（SMTP）；`mail-parser`（MIME）；`reqwest`(rustls)；POP3 自研 |

## 2. 模块与目录结构

```text
crates/
  jmail-protocol/
    src/
      lib.rs                 # trait MailProvider / MailTransport / 能力模型
      imap/
        mod.rs  client.rs    # 自建状态机：连接/CAPABILITY/SELECT/FETCH/STORE
        idle.rs qresync.rs   # IDLE 保活循环；CONDSTORE/QRESYNC 增量
        capability.rs        # 能力探测 + 账户级缓存 + 退化决策
        fetch.rs             # 先头后体、BODYSTRUCTURE 附件清单、流式下载
      pop3/  client.rs uidl.rs        # UIDL 对比、保留策略、TOP/RETR
      smtp/  client.rs sender.rs      # lettre 封装、SIZE/STARTTLS/PIPELINING
      gmail_api/ rest.rs watch.rs     # REST 适配器（公测主通道）、watch 注册
      jmap/  mod.rs        # #[cfg(feature="jmap")]：session/query/changes/push
      oauth2/
        flows.rs            # 授权码 + PKCE、loopback redirect
        xoauth2.rs          # SASL XOAUTH2 构造（IMAP/SMTP）
        refresh.rs providers.rs  # 静默刷新、端点/Scope 常量表
  jmail-crypto/
    src/
      tls/ connector.rs verifier.rs tofu.rs   # rustls 连接器、TOFU/企业 CA
      keystore.rs          # trait KeyStore（平台实现外部注入）
      master_password.rs   # Argon2id KDF、限速校验
      secrets.rs           # secrets.enc 格式（wrap db_key + cred_ref 条目）
      db_cipher.rs         # SQLCipher PRAGMA 封装、db_key 生成/包装
      pgp.rs               # rpgp 挂接点（M4）
  平台侧注入（不在核心内）：
    windows/ keystore_win.rs   # DPAPI CryptProtectData（用户范围）
    android/ Keystore 实现（Kotlin↔UniFFI 回调）
    ohos/    Asset Store 实现（ArkTS↔NAPI 回调）
```

规则沿用 D-01/D-02：UI 层禁直连协议、禁直开 SQLite；平台差异全部经 trait 注入。

## 3. IMAP 增量同步（IDLE / CONDSTORE / QRESYNC）

### 3.1 连接与能力探测

```text
TLS 握手(§8) → CAPABILITY(第1次) → [若支持] ENABLE QRESYNC CONDSTORE
→ SELECT/EXAMINE folder (CONDSTORE) → 比较 folder.uidvalidity
能力矩阵（探测失败即降级，结果缓存 account.extra.capabilities）：
  CONDSTORE / QRESYNC / IDLE / SPECIAL-USE / MOVE / UIDPLUS / UTF8=ACCEPT / LITERAL+
```

### 3.2 增量主循环（对齐 02 §5.2，补充命令级细节）

```text
UIDVALIDITY 不等 → 新 generation：旧代 message 置 orphaned（只读 30 天）→ 全量重拉
相等：
  有 QRESYNC：UID FETCH 1:* (FLAGS) (CHANGEDSINCE <highest_modseq> VANISHED)
              → FLAGS 变更落地；VANISHED(EARLIER) 集合 → 本地硬删校正
  无 CONDSTORE：UID SEARCH UID <last_uid+1>:* 取新增；
              UID SEARCH UNSEEN 校正未读；每 24h UID FETCH 1:* (FLAGS) 全量校正
  新邮件：UID FETCH <n+1>:* (FLAGS INTERNALDATE BODY.PEEK[HEADER] BODYSTRUCTURE)
          fetch_state=header_only；正文/附件按需进入 §11 策略
回放 sync_op(pending) 按序 → done / 指数退避(≤5) / 不可应用 → failed + 通知
```

### 3.3 IDLE 实时通道

- `IDLE` 发出后监听 untagged：`EXISTS`→触发增量拉取；`FLAGS`→按 modseq 校正；`EXPUNGE`→本地先标 orphaned，待 QRESYNC VANISHED 最终确认（无 QRESYNC 时直接删除并记录日志）。
- **29 分钟**主动 `DONE` → 重新认证 → 重发 IDLE（防服务器 30 分钟断连）；任何 IO 错误 → 断线重连退避（1s/5s/15s/1m，封顶 5 分钟），恢复后走 3.2 增量，无需重启。
- 每账户**单飞行互斥**（02 §5.2）；国内服务器限频探测（QQ/163 连接数与命令频率限制）失败时，账户级降级为轮询（用户可调 5/10/15 分钟）并在设置页提示。

## 4. POP3 兼容

```text
USER/PASS 或 AUTH（明文仅显式开启）→ STLS 强制（110 端口）→ UIDL → 与本地 uidl_set 对比
新增 UIDL → LIST 取 size → size ≤ 阈值(默认 25MB) 全量 RETR 入库；
超限 → 仅记录头占位（TOP 0）并提示"请在网页端处理超大邮件"
```

- POP3 无按需正文能力：`fetch_state` 语义为"TOP 0 头占位 / RETR 全文"两态。
- 服务器保留策略：默认"保留副本"（只在本地记 UIDL），可选"X 天后 DELE"（默认关，二次确认）。
- 标志仅本地（已读/星标不上推）；无 sync_op 上推；`move.uidl` 式 UIDL 快照落盘，断线可续（借鉴 03⑦-6）。

## 5. SMTP 发送队列

```text
outbox 状态机：
  draft(草稿，02 §5.1 drafts 表) → queued(含定时 scheduled_at 到点) → sending → sent
                     ↘ retrying(attempts≤5：1m/5m/15m/1h/6h 退避) → failed + 通知
发送流程：写 MIME 到 blobs(mime_ref) → EHLO → 探测 SIZE 上限 → 校验收件人与附件总量
→ STARTTLS(587)/隐式TLS(465) → AUTH(PLAIN/LOGIN/XOAUTH2) → MAIL FROM/RCPT TO/DATA 流式上传
→ 成功：记录 message_id；后台 IMAP APPEND 副本到 Sent（失败后台重试，不阻塞用户）
```

- 扩展探测：`PIPELINING`、`SIZE n`（超限在本地直接报"超过服务器附件限额"）、`8BITMIME`、`SMTPUTF8`（不支持则punycode/编码降级）。
- 草稿：自动保存写核心 `drafts` 表（02 §5.1；outbox 状态机含 draft 态）；发送即 outbox 由 draft 态入队，断网恢复后自动续发。
- 发送失败原因映射到用户可读文案（认证失败/限额/收件人被拒/网络），`last_error` 存原始响应。

## 6. OAuth2 三通道流程

### 6.1 Gmail（内测 XOAUTH2 / 公测 Gmail API）

```text
UI → 系统浏览器 → accounts.google.com/o/oauth2/v2/auth
    ?client_id&redirect_uri=http://127.0.0.1:<随机端口>&response_type=code
    &scope=https://mail.google.com/  (内测受限范围；公测改 gmail.modify 走 REST)
    &access_type=offline&prompt=consent&code_challenge(PKCE S256)
→ loopback 回调 code → POST /token → {access_token(~1h), refresh_token}
→ KeyStore(cred_ref) 
IMAP: a1 AUTHENTICATE XOAUTH2 <base64("user=<email>\x01auth=Bearer <tok>\x01\x01")>
API:  Authorization: Bearer <tok>，REST gmail.modify
401/invalid → refresh 单次静默刷新 → 重试一次；refresh 失效(invalid_grant) → 账户标"需重新授权"横幅
```

### 6.2 Outlook（Entra 公共客户端 + PKCE）

```text
login.microsoftonline.com/common/oauth2/v2.0/authorize
  scope=https://outlook.office.com/IMAP.AccessAsUser.All
        https://outlook.office.com/SMTP.Send offline_access
  &code_challenge&redirect_uri=http://localhost:<port>
→ /token → access(1h) + refresh(90 天滚动刷新)
IMAP/SMTP SASL XOAUTH2 构造同 6.1；发布商验证完成后消除"未验证"提示（02 §7.3）
```

### 6.3 QQ / 163 / 126（授权码向导，无 OAuth）

```text
向导页：图文引导"网页设置开启 IMAP/SMTP → 生成授权码" → 表单录入
auth_type=app_password → LOGIN/AUTH LOGIN → KeyStore
授权码错误 → 明确区分"密码错误/未开 IMAP/授权码过期"三类文案
若厂商未来开放 OAuth → providers.rs 新增常量即可接入，不改状态机（D-03 预留）
```

**token 生命周期统一规则**：过期前 5 分钟主动刷新；所有 token 只进 KeyStore、DB 与日志零落地；刷新失败限 1 次，避免锁号；多账户 token 隔离，单账户失败不影响其他账户同步。

## 7. JMAP 预留接口设计（D-03）

```rust
#[cfg(feature = "jmap")]
pub struct JmapProvider { /* session: Session, account_id: String, bearer: CredRef */ }
// GET {server}/.well-known/jmap → capabilities / accounts / primary accounts / eventSourceUrl
// Email/query(filter,sort) → ids；Email/get(ids, properties) → 映射 message 表
// Email/changes(sinceState) → created/updated/destroyed → 复用 sync_op 语义与冲突策略(D-14)
// EventSource push → state 变化事件 → 触发增量（语义对齐 IMAP IDLE）
```

- M1 编译期 feature gate，默认 binary 不含 jmap 模块；UI 不露出任何入口（01 §2.1）。
- Bearer token 与 OAuth 通道同库存储；`trait MailProvider` 已抽象"资源+变更流+批量变更"，JMAP 适配器只需实现 trait，不动同步引擎与 UI。

## 8. TLS 策略（D-16）

### 8.1 连接器与证书校验

```rust
// jmail-crypto/tls/connector.rs（要点）
let roots = rustls_native_certs::load() // Windows/鸿蒙系统证书库
    .or(fallback webpki-roots)          // Android 预置 roots
    + user_imported_ca_pems;            // 企业 CA（设置页 PEM 导入）
let config = ClientConfig::builder().with_root_store(roots)
    .with_cert_verifier(TofuVerifier::new(strict, account.tofu)); // 见 8.2
// SNI：ServerName 必须取自用户配置的 imap_host/smtp_host；
// 以 IP 直连无 SNI → strict 模式拒绝，仅 TOFU 可用（UI 明示）
```

### 8.2 强校验与 TOFU

- **硬下线**：校验开关不存在远程配置通道、无全局关闭项（避坑 03⑦-4 `CanVerifyCert=0`）；灰度配置只允许"收紧"，不允许"放松"。
- **TOFU**：仅按 `host:port` 粒度；首次握手失败（自签/私有 CA）→ 弹窗展示证书指纹（SHA-256）→ 用户显式信任后存 `account.extra.tofu_fingerprint + first_seen`；后续指纹变化 → 硬阻断 + 红色告警（疑似中间人）。
- per-account 证书 pin 为 Pro 可选项（02 §6.2）。
- 版本：TLS 1.2 起步、优先 1.3；全项目唯一 TLS 实现 rustls（避坑 03⑦-3 双 OpenSSL）。

### 8.3 STARTTLS 升级序列（IMAP 为例，POP3 STLS / SMTP STARTTLS 同构）

```text
a1 CAPABILITY            # 明文第1次
├─ 含 STARTTLS → a2 STARTTLS → TLS 握手(强制校验)
│    → a3 CAPABILITY(加密后第2次)
│      → 断言 LOGINDISABLED 已消失、无降级剥离(STARTTLS 仍在列表)
│      → LOGIN / AUTHENTICATE
└─ 143 端口但无 STARTTLS → 拒绝连接，提示改用 993
```

- 明文连接：默认禁止；仅用户显式开启（设置页红色警示 + 二次确认）；**OAuth 账户硬禁明文**。

## 9. 凭据加密三端实现（D-15）

### 9.1 核心接口与密文格式

```rust
pub trait KeyStore: Send + Sync {
    async fn get(&self, cred_ref: &str) -> Result<SecretVec>;   // zeroize on drop
    async fn put(&self, cred_ref: &str, secret: SecretVec) -> Result<()>;
    async fn delete(&self, cred_ref: &str) -> Result<()>;
}
// secrets.enc（便携模式 / 便携 db_key 包装）—— 二进制格式 v1（02 §9.2 ADR v0.1i，小端）：
// magic "JMSEC1"(6) | ver u8=1 | kdf(m,t,p 各 u32) | salt 16B | wrap_kind u8（0=KEK / 1=DPAPI）
//      | wrap_nonce 24B | wrapped_len u32 | wrapped_db_key（XChaCha20-Poly1305 或 DPAPI 密文）
//      | entry_count u32 | entries{ klen u32 + cred_ref + vlen u32 + nonce(24B) || AEAD密文 }  // 按 cred_ref 稳定排序
```

### 9.2 三端要点

| 端 | 安装模式 | 便携模式 | 说明 |
|---|---|---|---|
| Windows | DPAPI `CryptProtectData`（用户范围，UI_FORBIDDEN） | 主密码 Argon2id（m=64MB, t=3, p=1, salt 16B）→ KEK | DPAPI 绑定用户配置文件，U 盘换机不可解密 → 便携必须主密码；首启三选一：设主密码 / 不保存凭据 / 切回安装模式（04 §4.3） |
| Android | Keystore 不可导出 AES-256-GCM，密文存 `noBackupFilesDir/jmail/` | —（无便携） | Pro 可选生物识别绑定（setUserAuthenticationRequired）；`allowBackup` 排除 |
| 鸿蒙 | Asset Store（`@ohos.security.asset`，HUKS 支撑，`DEVICE_FIRST_UNLOCKED`） | — | OAuth refresh token 同库；ALIAS = cred_ref |

- DB 与日志只存 `cred_ref`（02 §6.1）；密码输入错误限速（100ms 起指数递增）；主密码不参与 DB 加密直连（见 §10 wrap 设计），改主密码只需重包装 `db_key`。

## 10. 本地库 SQLCipher 加密与 blobs 逐文件 AEAD（ADR D-04a 已通过）

### 10.1 构建与启用

- 依赖：`rusqlite` 走 `bundled-sqlcipher` 构建链（libsqlite3-sys 源码编译，`SQLITE_HAS_CODEC`），并在构建 flag 追加 `-DSQLITE_ENABLE_FTS5`（分词为 Rust 侧入库前预分词，02 §9.2 ADR v0.1g，与 codec 无关）。
- blobs/（raw MIME）逐文件 AEAD（D-04a）：XChaCha20-Poly1305，密钥由 KEK 派生（与 db_key 同一密钥体系，§9.1 wrap 设计）；文件头存 nonce + AEAD tag，密文落 `blobs/<account>/<aa>/<bb>/<sha256>.zst`；D-23 备份包内 blobs 保持密文，恢复需 KEK/db_key。
- 与 D-04 的 `rusqlite(bundled)` 单一依赖面保持一致：同一 libsqlite3-sys 供应商版本，M0 用 50 万封基准库验证编译链与损耗。

### 10.2 打开序列（连接后立即、任何业务语句前）

```sql
PRAGMA key = "x'<64hex db_key>'";        -- 32B 随机 db_key（非主密码直连）
PRAGMA cipher_page_size = 4096;
SELECT count(*) FROM sqlite_master;       -- 触发首次解密校验，失败即报"库损坏/密钥错误"
-- 随后跑迁移建表 + message_fts 外部内容表（tokenize=unicode61，预分词由写入侧完成，02 §9.2 ADR v0.1f/v0.1g；DDL 见 02 §5.1）
```

- `db_key` 生成规则：首次建库随机 32B；安装模式由 DPAPI 加密后入 `secrets.enc`；便携模式由主密码 KEK 包装（§9.1）→ **改主密码/换机 DPAPI 环境变化均无需重写全库**。
- WAL 兼容：SQLCipher 支持 WAL，`jmail.db-wal` 同密；D-23 备份 zip 中 `jmail.db` 保持密文，`manifest.json` 增记 `encryption: {scheme:"sqlcipher-v1", kdf:"argon2id-wrap-v1"}`，恢复需 db_key（便携=主密码）。

### 10.3 分级策略与性能预算

| 场景 | 默认 | 理由 |
|---|---|---|
| Windows / Android / 鸿蒙 全端 | **默认开启**（D-04a 统一口径） | SQLite 走 SQLCipher + blobs/ 逐文件 AEAD，正文/附件/索引全密文落盘；数据随身走，设备丢失即裸奔 |
| 性能敏感设备（低端机/老机型） | 可整体降级关闭（设置项） | 降级时首启强提示（明文落盘风险告知）；M0 基准实测超预算（写入 +15% 上限）的机型给出降级建议 |

- 预算：写入 +5~15%、FTS 索引构建同步受影响；**门禁不变**：10 万封搜索 P95 ≤ 100ms（01 M1 硬指标），M0 基准实测超预算则回退为"仅便携模式开启"。

## 11. 附件与超大邮件策略

| 场景 | 策略 |
|---|---|
| 收：附件清单 | FETCH 头时解析 `BODYSTRUCTURE`，列表/阅读页先展示附件条目，`attachment.blob_ref` 惰性填充 |
| 收：大附件 | >10MB 点击才下载；流式 zstd 解压落 `blobs/<account>/<aa>/<bb>/<sha256>.zst`（内容寻址去重，D-04） |
| 收：超大邮件 | >50MB MIME 不整体载入内存（mail-parser 流式）；仅头模式 + 提示 |
| 发：限额探测 | EHLO `SIZE` 扩展取上限；无 SIZE 扩展按 25MB 预警（主流服务商 15~50MB 不等） |
| 发：超限 | 本地直接报错并标注超限部分；**不做云中转**（01 附录 A：中转大附件 v2 另立项），提示用户用网盘链接 |
| 发：Sent 副本 | IMAP APPEND 受服务器 SIZE 限制，失败后台重试，不阻塞发送结果 |
| 内存红线 | 发送上传与接收下载全程流式（lettre/mail-parser stream），任何单邮件不触发全量内存拷贝 |

## 12. 反钓鱼：SPF / DKIM / DMARC 展示

> **位定义口径提示（2026-12-11 追加）**：本文件位定义为 9 位历史口径，现行实现以 ADR v0.3b 的 5 位口径为准。

### 12.1 解析与风险位

- 解析 `Authentication-Results:` 头（取首个可信 resolver；无头 = none）：spf / dkim / dmarc → pass | fail | softfail | none | temperror，存 `message.auth_results`（JSON）。
- `risk_flags` 位定义（INTEGER 位掩码，02 §5.1）：

| bit | 信号 | bit | 信号 |
|---|---|---|---|
| 0 | 显示名与域名仿冒（编辑距离） | 5 | SPF fail |
| 1 | Punycode / 同形字域名 | 6 | DKIM fail |
| 2 | Reply-To 与 From 域不一致 | 7 | DMARC fail |
| 3 | 链接文本与真实 URL 不一致 | 8 | 首次联系人（本地比对） |
| 4 | 危险附件（exe/scr/js/vbs/lnk/宏文档 docm/xlsm） | | |

### 12.2 展示规则（阅读页横幅三态 + 头部详情面板）

- 🟢 绿："已验证 · SPF/DKIM/DMARC 全部通过"；🟡 黄：含 none/softfail 或头部缺失（"无法验证"）；🔴 红：任一 fail 或 bit0/1/3 置位（"仿冒风险，谨慎操作"）。
- 列表行仅加图标不遮挡；头详情面板展示三行结果 + 原始 `Authentication-Results`；Punycode 域名一律解码展示原始形 + ASCII 形。
- bit4 危险附件：打开前红色二次确认；DMARC 展示文案注明"发件域策略评估结果"，避免用户误解为内容可信。

## 13. 远程内容默认阻断

- 净化链：`ammonia` 白名单净化（剥离外链 CSS/`<link>`）→ `sandbox` iframe（无 allow-scripts/allow-same-origin）→ CSP：`default-src 'none'; img-src jmail-img:; style-src 'unsafe-inline'`（02 §2.2）。
- 图片代理（Rust 侧 reqwest）：默认不加载；单封"加载图片"按钮 / 按发件域白名单 opt-in；无 cookie jar、UA `Jmail/1.0 (+https://jmail.cn)`、限 10MB/15s、重定向 ≤3；缓存 `blobs/img-cache/<sha256>` → 自定义协议 `jmail-img://<hash>` 提供。
- 1×1 追踪像素检测（Pro 报告，01 §4.1）；链接点击一律拦截 → 展示真实 URL → 确认后经系统浏览器打开（Tauri capability 仅 shell-open）。

## 14. 隐私数据清单（PIPL 对齐，02 §7）

| 数据类别 | 位置 | 保护 | 出站 | 目标 |
|---|---|---|---|---|
| 邮件正文/附件/索引 | `jmail.db` + `blobs/` | SQLCipher（§10，**ADR D-04a 已通过**）+ `blobs/` 逐文件 AEAD（XChaCha20-Poly1305，密钥由 KEK 派生），正文/附件/索引全部密文落盘 | 仅同步收发 | 用户自己的邮件服务商 |
| 凭据 / 授权码 | `secrets.enc` | DPAPI / Keystore / Asset Store / 主密码 KEK | 零 | — |
| OAuth access/refresh token | KeyStore（cred_ref） | 同上 | 仅令牌交换 | Google / Microsoft |
| 日志 | `data/logs/` | 子系统分文件，邮箱地址/IP 脱敏（D-19） | 零 | — |
| 更新检查 | 内存 | 无设备标识、无 cookie | GET latest.json | jmail.cn |
| 推送 token / watch 注册 | opt-in（D-18） | 中继零邮件内容，元数据级 token | opt-in | jmail.cn 中继 → 厂商推送 |
| 崩溃统计 | opt-in（D-19） | 自建接收端，地址脱敏 | opt-in | jmail.cn |
| 行为遥测/广告 | **不存在** | 承诺写入隐私政策 | 零 | — |

## 15. 里程碑与验收标准（本专项门禁）

| 期 | 本专项交付 | 验收标准 |
|---|---|---|
| M0 | 4 家邮箱（QQ/163 授权码、Gmail/Outlook OAuth 测试模式）IMAP+SMTP 收发通；IDLE/CONDSTORE 探测；SQLCipher+FTS5 编译链 POC | 50 万封基准库：加密开/关搜索 P95 均达标，损耗 ≤15%；TLS 强校验骨架可拒绝自签 |
| M1 | 增量同步全链路（3.2/3.3）；SMTP 队列与退避；反钓鱼横幅；图片代理；DPAPI+主密码两态；便携库默认加密 | 01 M1 硬指标：IDLE 新信 ≤5s；搜索 P95 ≤100ms；data 目录明文口令扫描=0；TLS 无任何关闭开关；STARTTLS 二次 CAPABILITY 断言生效 |
| M1.5 | —（发布安全归更新专项，本文仅引用 02 §2.5 三重校验） | — |
| M2/M3 | Android Keystore / 鸿蒙 Asset Store 注入；后台 IDLE（前台服务/长时任务）；中继零内容核对 | M2/M3 硬指标中同步与安全项；`allowBackup` 排除凭据与库；无 HMS 环境邮件功能可用 |
| M4 | Gmail API 公测验证；OAuth 发布商验证；E2E 挂接（D-17） | Gmail 敏感范围验证通过；E2E 收发加解密与 Autocrypt 头互通 |

## 16. 风险与应对

| 风险 | 概率 | 应对 |
|---|---|---|
| 国内服务器 IDLE 不稳 / 限频（QQ/163） | 高 | 能力探测缓存 + 账户级轮询降级 + 设置页提示；每账户单飞行（02 §5.2） |
| QRESYNC 服务器实现差异（modseq 跳变/VANISHED 滥发） | 中 | 每文件夹 modseq 单调性校验，异常即重建 generation；24h FLAGS 全量校正兜底 |
| STARTTLS 降级剥离（中间人剥明文） | 低 | 升级后二次 CAPABILITY 断言；143 端口无 STARTTLS 即拒绝；明文默认禁止 |
| SQLCipher+FTS5 编译链冲突 / 损耗超预算 | 中 | M0 POC 用基准库实测；超预算回退"仅便携开启"；否则维持 D-04 原状（凭据加密已兜底） |
| TOFU 被用户盲目点击信任 | 中 | 弹窗强制展示指纹与告警文案；指纹变化硬阻断；TOFU 记录在账户设置可见可撤销 |
| OAuth 审核周期拖累公测 | 高 | 内测测试模式 ≤100 用户先行（02 §7.3）；QQ/163 授权码向导为国内主力不受影响 |
| token 经日志/崩溃转储泄露 | 中 | 日志脱敏层统一过滤 `Authorization/Bearer/token` 字段；密钥材料 zeroize；崩溃统计 opt-in 且默认关 |
| 大附件服务器限额差异 | 中 | SIZE 探测 + 每供应商限额常量表；超限本地报错并引导网盘链接（不做中转） |

## 17. 与架构文档的差异

| # | 差异点 | 对应权威 | 理由与 ADR 建议 |
|---|---|---|---|
| 1 | **本地数据分级加密（D-04a）**：D-04 原仅定义 SQLite+FTS5+jmail 分词器，未含数据库加密；brief/01 的"凭据系统级加密"与便携主密码承诺也只覆盖凭据层 | D-04 | 邮件正文/附件/索引若明文落盘，与 brief §1.2 B 画像（公用电脑、涉密、U 盘便携）及 01 §1.1 P1"邮件在自己手里"承诺存在缺口。**ADR D-04a 已通过（02 §9.2 v0.1a）**：SQLite 走 SQLCipher（bundled-sqlcipher + FTS5 宏），blobs/（raw MIME）逐文件 AEAD（XChaCha20-Poly1305），密钥由 KEK 派生；默认开启，性能敏感设备可整体降级关闭（降级时首启强提示）。本文 §0/§10/§14/§15 已按该口径落地。除本条外，本文全部服从 D-01～D-24，无其他矛盾。 |
