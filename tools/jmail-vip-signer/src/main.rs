//! jmail-vip-signer —— Jmail VIP 许可码签发器
//!
//! 设计要点（对应 `docs/VIP官网与授权系统设计方案-v1.md` §3.2 / §3.4 / §6.3）：
//!
//! 1. **只信 DB，不信请求**：`batch` 的输入只有数据库；`email`/`tier`/`expires_at`
//!    全部由本程序从 SQLite 读，且只签 `status='paid'` 且尚无许可证的订单。
//!    即使 web 层被完全攻陷，攻击者能做的上限是「给一笔真付过钱、还没发码的订单发码」。
//! 2. **签名实现只有一份**：编码/序列化/签名全部走 `jmail-license` 这个 crate，
//!    与 App 端 `pro.rs`（现 `vip.rs`）共用同一实现，杜绝 JSON 字节漂移。
//!    本文件**禁止**自己拼 JSON 或自己 base64。
//! 3. **私钥可加密落盘**：`--encrypt` 时用 PBKDF2-HMAC-SHA256(200k) + AES-256-GCM
//!    包一层容器（`JMAILKEY1` magic），口令只从环境变量 `JMAIL_KEY_PASSPHRASE`
//!    或交互输入读取，**从不写入磁盘、从不进日志**。
//!
//! 子命令：
//!   keygen  --out-dir DIR [--encrypt] [--force]
//!   sign    --email X (--days N | --forever) [--tier vip] [--prefix JMAILVIP1]
//!           --key FILE [--issued-at UNIX] [--quiet]
//!   verify  --code CODE [--pub B64 | --pub-file FILE]
//!   batch   --db PATH --key FILE [--limit 300] [--dry-run] [--no-mail] [--prefix P]
//!   revoke  --db PATH --out FILE            ← **离线兜底**，见下
//!
//! ## `revoke` 子命令的定位（2026-12-13 收归单一写入点）
//!
//! `revoke.json` 的**权威生成点是 PHP 运营后台**：
//!   `website-vip/admin/api/revoke/build.php` → `api/vip-shared.php::vip_revoke_entries()`
//! （方案 §3.7 原文就是「运营在后台勾选 → build-revoke.php 输出」；后台生成不需要私钥，
//!   也不需要拿到数据库文件，运营点按钮即可）。
//!
//! 本命令**保留但仅作离线兜底**，只在下列场景使用：
//!   · 站点不可达（面板/后台挂掉），需要在服务器上直接从库出清单；
//!   · 后台口令丢失或未配置（`admin.token.ini` 缺失 → 后台 fail-closed 503）；
//!   · 在隔离机器上从备份库复算一份清单做对账。
//!
//! 为了不让操作者误以为它是权威来源，`revoke` 的输出里会打印 `AUTHORITY=php-admin`。
//! 静态断言脚本 `scripts/verify-revoke-single-source.ps1` 会检查本文件的 entries 构造点
//! 是否带「离线兜底」标注 —— 缺标注即 FAIL。
//!
//! 退出码：0 成功；1 参数/环境错误；2 业务失败（验签失败、DB 不可写等）。

use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use jmail_license::{sign, verify_with_key, LicensePayload, PREFIX_V1};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use ring::pbkdf2;
use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{Ed25519KeyPair, KeyPair};
use rusqlite::{params, Connection, OpenFlags, TransactionBehavior};
use sha2::{Digest, Sha256};

// ──────────────────────────────────────────────────────────── 常量

const KEY_MAGIC: &[u8; 9] = b"JMAILKEY1";
const KDF_ITERS: u32 = 200_000;
const KEY_AAD: &[u8] = b"jmail-vip-signing-v1";
const PASS_ENV: &str = "JMAIL_KEY_PASSPHRASE";
const DEFAULT_TIER: &str = "vip";
const DEFAULT_BATCH_LIMIT: i64 = 300;

// ──────────────────────────────────────────────────────────── 极简参数解析

struct Args {
    sub: String,
    kv: HashMap<String, String>,
    flags: HashMap<String, bool>,
}

impl Args {
    fn parse() -> Result<Args, String> {
        let mut kv = HashMap::new();
        let mut flags = HashMap::new();
        let mut sub = String::new();
        let raw: Vec<String> = std::env::args().skip(1).collect();
        let mut i = 0;
        while i < raw.len() {
            let tok = &raw[i];
            if let Some(rest) = tok.strip_prefix("--") {
                let (name, inline) = match rest.split_once('=') {
                    Some((n, v)) => (n.to_string(), Some(v.to_string())),
                    None => (rest.to_string(), None),
                };
                if let Some(v) = inline {
                    kv.insert(name, v);
                } else if i + 1 < raw.len() && !raw[i + 1].starts_with("--") {
                    kv.insert(name, raw[i + 1].clone());
                    i += 1;
                } else {
                    flags.insert(name, true);
                }
            } else if sub.is_empty() {
                sub = tok.clone();
            } else {
                return Err(format!("多余的参数：{tok}（值请用 --key value 形式）"));
            }
            i += 1;
        }
        if sub.is_empty() {
            return Err("缺少子命令（keygen | sign | verify | batch | revoke）".into());
        }
        Ok(Args { sub, kv, flags })
    }

    fn get(&self, k: &str) -> Option<&str> {
        self.kv.get(k).map(|s| s.as_str())
    }

    fn req(&self, k: &str) -> Result<&str, String> {
        self.get(k).ok_or_else(|| format!("缺少必填参数 --{k}"))
    }

    fn flag(&self, k: &str) -> bool {
        self.flags.contains_key(k)
    }
}

// ──────────────────────────────────────────────────────────── 时间工具（不引第三方时间库）

fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// unix 秒 → `YYYY-MM-DD`（UTC）。Howard Hinnant civil_from_days 算法。
fn date_utc(ts: i64) -> String {
    let days = ts.div_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// unix 秒 → `YYYY-MM-DDTHH:MM:SSZ`（与 website-vip/api/config.php 的 gmdate 口径一致）
fn iso_utc(ts: i64) -> String {
    let days = ts.div_euclid(86_400);
    let secs = ts.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    let (hh, mm, ss) = (secs / 3600, (secs % 3600) / 60, secs % 60);
    format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153; // [0,11]
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

// ──────────────────────────────────────────────────────────── 密钥文件（可选口令加密）

fn read_passphrase(confirm: bool) -> Result<String, String> {
    if let Ok(v) = std::env::var(PASS_ENV) {
        if !v.is_empty() {
            return Ok(v);
        }
    }
    if confirm {
        // 无 TTY 时 read_line 会立刻返回空串，等价于「必须用环境变量」
        eprint!("口令（不会回显写入磁盘）：");
        io::stderr().flush().ok();
        let mut a = String::new();
        io::stdin()
            .read_line(&mut a)
            .map_err(|e| format!("读口令失败：{e}"))?;
        eprint!("再输一遍：");
        io::stderr().flush().ok();
        let mut b = String::new();
        io::stdin()
            .read_line(&mut b)
            .map_err(|e| format!("读口令失败：{e}"))?;
        let (a, b) = (a.trim().to_string(), b.trim().to_string());
        if a.is_empty() {
            return Err(format!("未提供口令：请设置环境变量 {PASS_ENV} 或交互输入"));
        }
        if a != b {
            return Err("两次口令不一致".into());
        }
        Ok(a)
    } else {
        eprint!("口令：");
        io::stderr().flush().ok();
        let mut a = String::new();
        io::stdin()
            .read_line(&mut a)
            .map_err(|e| format!("读口令失败：{e}"))?;
        let a = a.trim().to_string();
        if a.is_empty() {
            return Err(format!("未提供口令：请设置环境变量 {PASS_ENV}"));
        }
        Ok(a)
    }
}

fn derive_key(pass: &str, salt: &[u8]) -> Result<[u8; 32], String> {
    let mut key = [0u8; 32];
    // ring 0.17 的 pbkdf2::derive 第二参是 NonZeroU32（不是旧版的 Nonce）
    let iters = std::num::NonZeroU32::new(KDF_ITERS).ok_or("KDF 迭代次数必须非零")?;
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        iters,
        salt,
        pass.as_bytes(),
        &mut key,
    );
    Ok(key)
}

fn encrypt_keyfile(der: &[u8], pass: &str) -> Result<Vec<u8>, String> {
    let rng = SystemRandom::new();
    let mut salt = [0u8; 16];
    let mut nonce_bytes = [0u8; 12];
    rng.fill(&mut salt).map_err(|_| "随机数失败".to_string())?;
    rng.fill(&mut nonce_bytes)
        .map_err(|_| "随机数失败".to_string())?;
    let key = derive_key(pass, &salt)?;
    let unbound = UnboundKey::new(&AES_256_GCM, &key).map_err(|_| "AES 初始化失败".to_string())?;
    let sealing = LessSafeKey::new(unbound);
    let mut ct = der.to_vec();
    sealing
        .seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce_bytes),
            Aad::from(KEY_AAD),
            &mut ct,
        )
        .map_err(|_| "加密失败".to_string())?;
    let mut out = Vec::with_capacity(KEY_MAGIC.len() + 16 + 12 + ct.len());
    out.extend_from_slice(KEY_MAGIC);
    out.extend_from_slice(&salt);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ct);
    Ok(out)
}

fn decrypt_keyfile(bytes: &[u8], pass: &str) -> Result<Vec<u8>, String> {
    if bytes.len() < KEY_MAGIC.len() + 16 + 12 + 16 {
        return Err("密钥文件损坏（长度不足）".into());
    }
    let salt = &bytes[9..25];
    let mut nonce = [0u8; 12];
    nonce.copy_from_slice(&bytes[25..37]);
    let mut ct = bytes[37..].to_vec();
    let key = derive_key(pass, salt)?;
    let unbound = UnboundKey::new(&AES_256_GCM, &key).map_err(|_| "AES 初始化失败".to_string())?;
    let opening = LessSafeKey::new(unbound);
    let plain = opening
        .open_in_place(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(KEY_AAD),
            &mut ct,
        )
        .map_err(|_| "口令错误，或密钥文件被篡改".to_string())?;
    Ok(plain.to_vec())
}

/// 读密钥文件（自动识别明文 PKCS#8 与 `JMAILKEY1` 加密容器）
fn load_keypair(path: &Path) -> Result<Ed25519KeyPair, String> {
    let bytes = fs::read(path).map_err(|e| format!("读密钥失败 {}：{e}", path.display()))?;
    let der = if bytes.starts_with(KEY_MAGIC) {
        let pass = read_passphrase(false)?;
        decrypt_keyfile(&bytes, &pass)?
    } else {
        bytes
    };
    Ed25519KeyPair::from_pkcs8(&der)
        .map_err(|e| format!("私钥不是合法 Ed25519 PKCS#8：{e}"))
}

fn sha256_hex(b: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(b);
    h.finalize().iter().map(|x| format!("{x:02x}")).collect()
}

// ──────────────────────────────────────────────────────────── keygen

fn cmd_keygen(a: &Args) -> Result<i32, String> {
    let out_dir = PathBuf::from(a.req("out-dir")?);
    fs::create_dir_all(&out_dir).map_err(|e| format!("建目录失败：{e}"))?;

    let encrypt = a.flag("encrypt");
    let key_name = if encrypt {
        "vip-signing.pk8.enc"
    } else {
        "vip-signing.pk8"
    };
    let key_path = out_dir.join(key_name);
    let pub_path = out_dir.join("vip-signing.pub.b64");
    let fp_path = out_dir.join("FINGERPRINT.txt");

    if !a.flag("force") && (key_path.exists() || pub_path.exists()) {
        return Err(format!(
            "目标目录已有密钥文件（{}），拒绝覆盖。确需重建请加 --force（注意：会让已发出的码全部失效）。",
            out_dir.display()
        ));
    }

    let rng = SystemRandom::new();
    let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng).map_err(|_| "生成密钥失败".to_string())?;
    let kp = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).map_err(|e| format!("解析新密钥失败：{e}"))?;
    let pub_bytes = kp.public_key().as_ref().to_vec();
    let pub_b64 = URL_SAFE_NO_PAD.encode(&pub_bytes);

    let on_disk = if encrypt {
        let pass = read_passphrase(true)?;
        encrypt_keyfile(pkcs8.as_ref(), &pass)?
    } else {
        pkcs8.as_ref().to_vec()
    };
    write_private(&key_path, &on_disk)?;
    fs::write(&pub_path, format!("{pub_b64}\n")).map_err(|e| format!("写公钥失败：{e}"))?;

    let fp = sha256_hex(&pub_bytes);
    let fp16 = &fp[..16];
    let stamp = iso_utc(now_unix());
    let fp_text = format!(
        "Jmail VIP 签发密钥指纹\n\
         =====================\n\
         公钥（base64url-no-pad，43 字符）：{pub_b64}\n\
         SHA-256(公钥) 全量：{fp}\n\
         指纹（前 16 hex，用于双人核对）：{fp16}\n\
         生成时间（UTC）：{stamp}\n\
         私钥文件：{key_name}（是否加密：{enc}）\n\n\
         核对纪律：两人各读一遍上面的指纹前 16 hex，逐字一致才算通过；\n\
         确认后将本文件归档到 docs/vip-key-fingerprint.md。\n\
         私钥纪律：600/root 等价权限、目录 700、两份异地备份（加密 U 盘 + 纸面种子）、\n\
         每 6 个月做一次恢复演练（隔离机器上签一张测试码并被 App 验过）。\n",
        enc = if encrypt { "是" } else { "否" }
    );
    fs::write(&fp_path, fp_text).map_err(|e| format!("写指纹失败：{e}"))?;

    println!("已生成密钥对：{}", out_dir.display());
    println!("  公钥 base64url：{pub_b64}");
    println!("  指纹（前 16 hex）：{fp16}");
    println!("  私钥：{key_name}（{}）", if encrypt { "已加密" } else { "明文，仅限本地开发" });
    if !encrypt {
        eprintln!("警告：私钥未加密。生产环境请加 --encrypt，并用环境变量 {PASS_ENV} 提供口令。");
    }
    println!();
    println!("下一步：把下面的公钥填进 core/crates/jmail-api/src/vip.rs 的 PRODUCT_VIP_PUBLIC_KEY_B64 ——");
    println!("{pub_b64}");
    Ok(0)
}

#[cfg(unix)]
fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .map_err(|e| format!("写私钥失败：{e}"))?;
    f.write_all(bytes).map_err(|e| format!("写私钥失败：{e}"))
}

#[cfg(not(unix))]
fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::write(path, bytes).map_err(|e| format!("写私钥失败：{e}"))
}

// ──────────────────────────────────────────────────────────── sign / verify

fn cmd_sign(a: &Args) -> Result<i32, String> {
    let email = a.req("email")?.trim().to_string();
    if email.is_empty() || !email.contains('@') {
        return Err("--email 不合法".into());
    }
    let key_path = PathBuf::from(a.req("key")?);
    let kp = load_keypair(&key_path)?;

    let expires_at = if a.flag("forever") {
        None
    } else {
        let days: i64 = a
            .get("days")
            .ok_or("缺少 --days N 或 --forever")?
            .parse()
            .map_err(|_| "--days 必须是整数天数".to_string())?;
        if days <= 0 {
            return Err("--days 必须大于 0".into());
        }
        let issued = a
            .get("issued-at")
            .map(|s| s.parse::<i64>())
            .transpose()
            .map_err(|_| "--issued-at 必须是 unix 秒".to_string())?
            .unwrap_or_else(now_unix);
        Some(issued + days * 86_400)
    };

    let issued_at = a
        .get("issued-at")
        .map(|s| s.parse::<i64>())
        .transpose()
        .map_err(|_| "--issued-at 必须是 unix 秒".to_string())?
        .unwrap_or_else(now_unix);

    let payload = LicensePayload {
        email,
        tier: a.get("tier").unwrap_or(DEFAULT_TIER).to_string(),
        issued_at,
        expires_at,
    };
    let prefix = a.get("prefix").unwrap_or(PREFIX_V1);
    let code = sign(&kp, &payload, prefix);

    if !a.flag("quiet") {
        let exp = match payload.expires_at {
            Some(e) => format!("{}（unix {e}）", date_utc(e)),
            None => "永久".to_string(),
        };
        eprintln!("收件邮箱：{}", payload.email);
        eprintln!("档位：{}", payload.tier);
        eprintln!("到期：{exp}");
        eprintln!("码长：{} 字符", code.chars().count());
    }
    println!("{code}");
    Ok(0)
}

fn cmd_verify(a: &Args) -> Result<i32, String> {
    let code = a.req("code")?;
    let pub_b64 = if let Some(f) = a.get("pub-file") {
        fs::read_to_string(f)
            .map_err(|e| format!("读公钥文件失败：{e}"))?
            .trim()
            .to_string()
    } else if let Some(p) = a.get("pub") {
        p.trim().to_string()
    } else {
        return Err("需要 --pub <b64> 或 --pub-file <path>".into());
    };
    match verify_with_key(code, &pub_b64) {
        Ok(p) => {
            let json = serde_json::to_string_pretty(&p).map_err(|e| format!("序列化失败：{e}"))?;
            println!("OK");
            println!("{json}");
            Ok(0)
        }
        Err(e) => {
            println!("FAIL: {e}");
            Ok(2)
        }
    }
}

// ──────────────────────────────────────────────────────────── batch（一期 L1：cron 批签）

struct PendingOrder {
    id: i64,
    order_no: String,
    email: String,
    user_id: Option<i64>,
    license_days: Option<i64>,
    paid_at: String,
}

fn cmd_batch(a: &Args) -> Result<i32, String> {
    let db_path = PathBuf::from(a.req("db")?);
    let key_path = PathBuf::from(a.req("key")?);
    let prefix = a.get("prefix").unwrap_or(PREFIX_V1).to_string();
    let tier = a.get("tier").unwrap_or(DEFAULT_TIER).to_string();
    let limit: i64 = a
        .get("limit")
        .map(|s| s.parse::<i64>())
        .transpose()
        .map_err(|_| "--limit 必须是整数".to_string())?
        .unwrap_or(DEFAULT_BATCH_LIMIT);
    let dry_run = a.flag("dry-run");
    let queue_mail = !a.flag("no-mail");

    if !db_path.exists() {
        return Err(format!("数据库不存在：{}（拒绝自动创建）", db_path.display()));
    }
    let kp = load_keypair(&key_path)?;

    let mut conn = Connection::open_with_flags(
        &db_path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_URI,
    )
    .map_err(|e| format!("打开数据库失败：{e}"))?;
    conn.busy_timeout(std::time::Duration::from_millis(5_000))
        .map_err(|e| format!("设置 busy_timeout 失败：{e}"))?;
    conn.pragma_update(None, "foreign_keys", "ON").ok();

    // 只挑「已付款 + 尚无许可证」的订单；这一条就是整个安全模型的地基。
    let sql = "SELECT o.id, o.order_no, o.email, o.user_id, o.license_days, COALESCE(o.paid_at,'')
               FROM orders o
               WHERE o.status = 'paid'
                 AND NOT EXISTS (SELECT 1 FROM licenses l WHERE l.order_id = o.id)
               ORDER BY o.paid_at ASC, o.id ASC
               LIMIT ?1";
    let pending: Vec<PendingOrder> = {
        let mut st = conn.prepare(sql).map_err(|e| format!("查询待签订单失败：{e}"))?;
        let rows = st
            .query_map(params![limit], |r| {
                Ok(PendingOrder {
                    id: r.get(0)?,
                    order_no: r.get(1)?,
                    email: r.get(2)?,
                    user_id: r.get(3)?,
                    license_days: r.get(4)?,
                    paid_at: r.get(5)?,
                })
            })
            .map_err(|e| format!("查询待签订单失败：{e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("读取待签订单失败：{e}"))?
    };

    println!("待签订单：{} 笔（limit={limit}）", pending.len());

    // 孤儿订单探测（只告警，不自动补签）：
    // 正常流程里 paid→fulfilled 与 INSERT licenses 在同一事务，不该出现「已发码却无码」。
    // 一旦出现，说明有人在事务外改了库（手工 SQL、恢复到旧备份、跨版本迁移），
    // 此时**自动补签很危险**（可能给已退款订单重发码），所以只报数交给人判断。
    match orphan_count(&conn) {
        Ok(0) => {}
        Ok(n) => {
            eprintln!(
                "警告：存在 {n} 笔 status='fulfilled' 但没有 licenses 行的订单（孤儿）。\
                 本工具不会自动补签——请人工核对这些订单是否确实已收款且未退款，\
                 确认后把 status 改回 'paid' 让下一轮正常签发。"
            );
        }
        Err(e) => eprintln!("警告：孤儿订单探测失败（不影响本次签发）：{e}"),
    }

    if pending.is_empty() {
        return Ok(0);
    }

    let mut issued = 0usize;
    let mut failed = 0usize;
    for o in &pending {
        let issued_at = now_unix();
        let expires_at = o.license_days.map(|d| issued_at + d.max(0) * 86_400);
        let payload = LicensePayload {
            email: o.email.clone(),
            tier: tier.clone(),
            issued_at,
            expires_at,
        };
        let code = sign(&kp, &payload, &prefix);
        // 吊销清单比对键 = sha256(整张码)；方案 §10.2 取前 16 hex
        let code_sha = sha256_hex(code.as_bytes());
        let stamp = iso_utc(issued_at);

        if dry_run {
            println!(
                "[dry-run] {} {} → {}（到期 {}）{}",
                o.order_no,
                o.email,
                code,
                expires_at.map(date_utc).unwrap_or_else(|| "永久".into()),
                if o.paid_at.is_empty() { "" } else { "paid" }
            );
            continue;
        }

        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("开事务失败：{e}"))?;

        // CAS：状态机锁 + 幂等（并发/重入只有一方能把 paid 改成 fulfilled）
        let changed = tx
            .execute(
                "UPDATE orders SET status='fulfilled', fulfilled_at=?1, updated_at=?1
                 WHERE id=?2 AND status='paid'",
                params![stamp, o.id],
            )
            .map_err(|e| format!("更新订单状态失败：{e}"))?;
        if changed != 1 {
            // 别的实例已经处理了这笔，回滚继续下一笔
            let _ = tx.rollback();
            eprintln!("跳过 {}：订单状态已变化（并发处理）", o.order_no);
            continue;
        }

        let ins = tx.execute(
            "INSERT INTO licenses
               (order_id, user_id, email, tier, issued_at, expires_at, prefix, code, code_sha256, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![
                o.id,
                o.user_id,
                o.email,
                payload.tier,
                payload.issued_at,
                payload.expires_at,
                prefix,
                code,
                code_sha,
                stamp
            ],
        );
        let license_id = match ins {
            Ok(_) => tx.last_insert_rowid(),
            Err(e) => {
                let _ = tx.rollback();
                eprintln!("失败 {}：写 licenses 失败：{e}", o.order_no);
                failed += 1;
                continue;
            }
        };

        let _ = tx.execute(
            "INSERT INTO license_events (license_id, order_no, kind, detail, actor, created_at)
             VALUES (?1,?2,'issued',?3,'cron',?4)",
            params![
                license_id,
                o.order_no,
                format!(
                    "tier={} expires_at={}",
                    payload.tier,
                    payload
                        .expires_at
                        .map(|e| e.to_string())
                        .unwrap_or_else(|| "null".into())
                ),
                stamp
            ],
        );

        // 会员中心展示用（denormalize；失败不影响码的有效性，只记事件）
        if let Some(uid) = o.user_id {
            let _ = tx.execute(
                "UPDATE users SET vip_level='vip', expire_at=?1 WHERE id=?2",
                params![
                    expires_at.map(iso_utc),
                    uid
                ],
            );
        }

        if queue_mail {
            let exp_text = expires_at
                .map(|e| format!("{}（UTC {}）", date_utc(e), iso_utc(e)))
                .unwrap_or_else(|| "永久有效".into());
            // 主题中英并列：外语用户先看到的第一行就是主题，纯中文主题容易被当成可疑邮件
            let subject = format!("【Jmail】VIP 激活码 / VIP activation code ({})", o.order_no);
            let body = mail_body(&o.order_no, &code, &exp_text);
            let _ = tx.execute(
                "INSERT INTO mail_queue (to_email, subject, body_text, kind, ref_id, tries, created_at)
                 VALUES (?1,?2,?3,'license',?4,0,?5)",
                params![o.email, subject, body, license_id, stamp],
            );
        }

        match tx.commit() {
            Ok(_) => {
                issued += 1;
                println!("已签发 {} → {}（license_id={license_id}）", o.order_no, o.email);
            }
            Err(e) => {
                failed += 1;
                eprintln!("失败 {}：提交事务失败：{e}", o.order_no);
            }
        }
    }

    println!("完成：签发 {issued} 笔，失败 {failed} 笔，跳过 {} 笔",
        pending.len() as i64 - issued as i64 - failed as i64);
    if failed > 0 {
        eprintln!(
            "重要：有 {failed} 笔 paid 未 fulfilled。按方案 §3.3 属最高优先级告警——\
             每笔都会留在 status='paid' 并被下一轮 cron 重试，连续失败请人工介入。"
        );
        return Ok(2);
    }
    Ok(0)
}

/// 统计「已标 fulfilled 但没有许可证」的孤儿订单数（只读）。
fn orphan_count(conn: &Connection) -> Result<i64, String> {
    conn.query_row(
        "SELECT COUNT(*) FROM orders o
          WHERE o.status = 'fulfilled'
            AND NOT EXISTS (SELECT 1 FROM licenses l WHERE l.order_id = o.id)",
        [],
        |r| r.get::<_, i64>(0),
    )
    .map_err(|e| format!("查询孤儿订单失败：{e}"))
}

fn mail_body(order_no: &str, code: &str, exp_text: &str) -> String {    format!(
        "你好，\n\n\
         你在 Jmail（捷妹儿）的 VIP 会员已开通，激活码如下（订单 {order_no}）：\n\n\
         {code}\n\n\
         有效期：{exp_text}\n\n\
         激活三步：\n\
         1. 打开 Jmail → 设置 → 高级 → VIP 激活\n\
         2. 粘贴上面整行激活码（以 JMAILVIP1. 开头，约 120 字符，注意不要漏掉或被邮件换行截断）\n\
         3. 点「激活」，看到「VIP 已激活」即生效（本地校验，不需要联网）\n\n\
         常见问题：\n\
         · 提示「格式不对」：多为复制不全，请重新整段复制；\n\
         · 换电脑/重装系统：无需解绑，在新机器上粘贴同一张码即可；\n\
         · 已到期：在官网会员中心续费后，用新码再激活一次会自动覆盖旧码。\n\n\
         本邮件含许可凭据，请勿转发他人。\n\n\
         —— Jmail（捷妹儿）https://jmail.cn\n\n\
         ------------------------------------------------------------\n\
         [English] Your Jmail VIP membership is now active.\n\
         Activation code (order {order_no}): the code above.\n\
         Valid until: {exp_text}\n\n\
         How to activate:\n\
         1. Open Jmail -> Settings -> Advanced -> VIP Activation\n\
         2. Paste the whole code (starts with JMAILVIP1., about 120 chars; do not break the line)\n\
         3. Click Activate - it says \"VIP activated\" (verified locally, no network needed)\n\n\
         Moved to a new PC? No unbind needed - just paste the same code there.\n\
         Keep this email private: it contains your licence.\n"
    )
}

// ──────────────────────────────────────────────────────────── revoke（黑名单导出·离线兜底）

/// 离线兜底导出 `revoke.json`。
///
/// ⚠ 权威生成点是 PHP 后台（`admin/api/revoke/build.php` → `api/vip-shared.php::vip_revoke_entries()`）。
/// 本函数只在「站点/后台不可达」时使用，输出里会打印 `AUTHORITY=php-admin`。
fn cmd_revoke(a: &Args) -> Result<i32, String> {
    let db_path = PathBuf::from(a.req("db")?);
    let out = PathBuf::from(a.req("out")?);
    if !db_path.exists() {
        return Err(format!("数据库不存在：{}", db_path.display()));
    }
    let conn = Connection::open_with_flags(&db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("打开数据库失败：{e}"))?;
    let mut st = conn
        .prepare("SELECT code_sha256 FROM licenses WHERE revoked_at IS NOT NULL ORDER BY id")
        .map_err(|e| format!("查询吊销列表失败：{e}"))?;
    let hashes: Vec<String> = st
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| format!("查询吊销列表失败：{e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("读取吊销列表失败：{e}"))?;

    // ⚠ 离线兜底：revoke.json 的 entries 唯一权威构造点是 PHP
    //   （website-vip/api/vip-shared.php::vip_revoke_entries，sha256(code) 前 16 hex）。
    //   本处截断**只服务「站点不可达」的应急场景**，不得当作第二写入点长期使用；
    //   scripts/verify-revoke-single-source.ps1 依赖紧邻的「离线兜底」标注放行本处，
    //   删掉注释会被判 FAIL。
    //   另注：本处取的是库内 code_sha256 列（签发时写入），PHP 侧取 hash(code) 现算 ——
    //   正常库两者一致；若曾有人手工改库导致漂移，PHP 侧会报 mismatch>0，本命令则静默取旧值。
    let entries: Vec<String> = hashes
        .iter()
        .map(|h| h.chars().take(16).collect::<String>().to_lowercase())
        .collect();

    let doc = serde_json::json!({
        "version": 1,
        "generated_at": now_unix(),
        "entries": entries,
    });
    let text = serde_json::to_string_pretty(&doc).map_err(|e| format!("序列化失败：{e}"))?;
    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).ok();
        }
    }
    fs::write(&out, format!("{text}\n")).map_err(|e| format!("写文件失败：{e}"))?;
    // 机器可读的一行：明确告诉操作者「这份不是权威产物」
    println!("AUTHORITY=php-admin");
    eprintln!(
        "注意：本命令是**离线兜底**。生产以 PHP 后台为准（/admin/ → 生成 revoke.json），\
         它输出的是同一 schema（version/generated_at/entries），请勿把本文件与后台产物混用。"
    );
    println!("已写出 {} 条吊销项 → {}", entries.len(), out.display());
    Ok(0)
}

// ──────────────────────────────────────────────────────────── main

fn usage() {
    eprintln!(
        "jmail-vip-signer —— Jmail VIP 许可码签发器\n\n\
         用法：\n\
         \x20 jmail-vip-signer keygen  --out-dir DIR [--encrypt] [--force]\n\
         \x20 jmail-vip-signer sign    --email X (--days N | --forever) --key FILE \\\n\
         \x20                          [--tier vip] [--prefix JMAILVIP1] [--issued-at UNIX] [--quiet]\n\
         \x20 jmail-vip-signer verify  --code CODE [--pub B64 | --pub-file FILE]\n\
         \x20 jmail-vip-signer batch   --db PATH --key FILE [--limit 300] [--dry-run] [--no-mail]\n\
         \x20 jmail-vip-signer revoke  --db PATH --out FILE\n\
         \x20     └ 离线兜底：revoke.json 的权威生成点是 PHP 运营后台\n\
         \x20       （website-vip/admin/api/revoke/build.php），本命令仅用于站点不可达的应急场景。\n\n\
         加密私钥的口令来源：环境变量 {PASS_ENV}（优先）或交互输入。\n"
    );
}

fn main() {
    let a = match Args::parse() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("参数错误：{e}");
            usage();
            std::process::exit(1);
        }
    };
    let r = match a.sub.as_str() {
        "keygen" => cmd_keygen(&a),
        "sign" => cmd_sign(&a),
        "verify" => cmd_verify(&a),
        "batch" => cmd_batch(&a),
        "revoke" => cmd_revoke(&a),
        "help" | "-h" | "--help" => {
            usage();
            Ok(0)
        }
        other => Err(format!("未知子命令：{other}")),
    };
    match r {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("错误：{e}");
            std::process::exit(if e.starts_with("缺少必填参数") || e.starts_with("未知子命令") { 1 } else { 2 });
        }
    }
}

// 让未使用的 `Read` 导入不触发警告（保留以便将来支持 stdin 管道输入）
#[allow(dead_code)]
fn _unused_read_marker<R: Read>(_r: R) {}
