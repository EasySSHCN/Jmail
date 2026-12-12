# jmail-vip-signer —— VIP 许可码签发器

离线 Ed25519 签名。**只信数据库，不信任何 HTTP 请求**（方案 §3.2 ①）。
签名/编码实现全部来自 `core/crates/jmail-license`，与客户端验签共用同一份代码，不做第二套。

## 构建

```powershell
cd Jmail\tools\jmail-vip-signer
cargo build --release            # 首次会编译 bundled sqlite3
# 产物：target\release\jmail-vip-signer.exe
```

## 一、生成生产密钥对（一次性，人在受控机器上做）

```powershell
$env:JMAIL_KEY_PASSPHRASE = '<强口令>'
.\jmail-vip-signer.exe keygen --out-dir "$env:USERPROFILE\.jmail-keys\prod-2026" --encrypt
```

产出三个文件（**全部在仓库之外**）：

| 文件 | 用途 |
|---|---|
| `vip-signing.pk8.enc` | 加密私钥（PBKDF2-HMAC-SHA256 200k + AES-256-GCM，magic `JMAILKEY1`） |
| `vip-signing.pub.b64` | 公钥（base64url-no-pad，43 字符） |
| `FINGERPRINT.txt` | 公钥 SHA-256 与**前 16 hex 指纹**（双人核对照读） |

两条纪律（方案 §7.1）：

1. **只有公钥入仓**。私钥、`.pk8*`、`jmail-keys/` 已在 `.gitignore` 屏蔽。
2. 备份 2 份异地：加密 U 盘（口令分离保管）+ 纸面种子；每 6 个月在隔离机器上做一次恢复演练。

生成后把公钥填进 `core/crates/jmail-api/src/vip.rs`：

```rust
pub const PRODUCT_VIP_PUBLIC_KEY_B64: &str = "<vip-signing.pub.b64 的内容>";
```

填完必须 `grep -c PLACEHOLDER core/crates/jmail-api/src/vip.rs` == 0，再跑
`cargo test -p jmail-license -p jmail-api`。

## 二、手工签发单张码（客服补发 / 企业批量）

```powershell
# 年付 365 天
.\jmail-vip-signer.exe sign --email user@example.com --days 365 --key "$env:USERPROFILE\.jmail-keys\prod-2026\vip-signing.pk8.enc"
# 永久
.\jmail-vip-signer.exe sign --email user@example.com --forever --key <同上>
# 只取码（脚本串联用）
.\jmail-vip-signer.exe sign --email a@b.c --days 30 --key <同上> --quiet
```

## 三、批签（一期 L1：cron 每分钟）

```powershell
.\jmail-vip-signer.exe batch --db <jmail_vip.db 路径> --key <私钥路径> --limit 300
# 预演（不写库），先看会签哪些：
.\jmail-vip-signer.exe batch --db <db> --key <key> --dry-run
```

`batch` 的三个不变量：

1. 只签 `orders.status='paid'` 且 `licenses` 里没有该 `order_id` 的订单；
2. `paid → fulfilled` 用 `UPDATE ... WHERE id=? AND status='paid'` 做 CAS，并发/重入只会有一方成功；
3. `licenses` 写入、`license_events` 审计、`mail_queue` 入队**同一事务**（`BEGIN IMMEDIATE`）。

退出码：`0` 全部成功；`2` 有 `paid` 未 `fulfilled`（**按方案 §3.3 属最高优先级告警**，下一轮 cron 会自动重试）。

## 四、导出吊销黑名单

```powershell
.\jmail-vip-signer.exe revoke --db <db> --out ..\..\website\update\revoke.json
```

输出 `{"version":1,"generated_at":<unix>,"entries":["<sha256(码) 前 16 hex>", ...]}`，
由客户端在「检查更新」时顺带拉取（方案 §3.7 ②）。

## 五、自检

```powershell
.\jmail-vip-signer.exe verify --code "<刚签出的码>" --pub-file "$env:USERPROFILE\.jmail-keys\prod-2026\vip-signing.pub.b64"
# 期望：第一行 OK + payload JSON
```

`verify` 走的是**客户端同一套** `jmail_license::verify_with_key`，所以它能过就代表 App 也能过
（除 App 内置公钥与这里给的公钥不一致这种情况——那正是要检查的）。
