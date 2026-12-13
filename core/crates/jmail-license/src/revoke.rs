//! 撤销清单 `revoke.json` 的**消费端纯函数层**（接口标准 §11 / S11 v1，2026-12-13）。
//!
//! ## 为什么在这里
//!
//! §11.1 三方职责：子级**生成**清单、父级站点**托管**、父级客户端（三端 core）**消费**。
//! 本模块只做消费侧的四件事：**解析 → 验签 → 合并（只增不减）→ 判定**；
//! **网络拉取留在壳侧**（§11.3.1 只随更新检查触发，不新增心跳/轮询），壳把字节交给 core。
//!
//! ## 四条硬约束（逐条对应 §11.3）
//!
//! 1. **只存哈希前缀**：清单只出现 `hex(sha256(码))[0:16]`，本模块同样只比 16 hex，
//!    绝不落码本体（清单一泄露不得变成二次泄露）。
//! 2. **整份丢弃而非部分采用**：验签失败 / schema 不认识 / `expires_at` 已过期 →
//!    返回 `Err`，调用方保留旧表（本模块不改动 `current`）。
//! 3. **只增不减 + generation 单调**：仅当 `generation` 更大**且**验签通过才合并；
//!    `generation` 变小按回滚攻击丢弃并给出 `rollback` 原因码（脱敏日志用）。
//! 4. **判定可区分**：命中撤销表与"验签失败"是两条不同路径（见 `jmail-api::vip`），
//!    命中只让该码失效，不做 fail-closed——离线优先承诺不变（§11.3.7）。
//!
//! ## 规范字节（最容易错的一环）
//!
//! 签名对象 `M` = **去掉 `signature` 字段后的规范 JSON**，规则（S11 §1.2 R1–R7）：
//! 顶层字段序固定 `schema, generation, issued_at, expires_at, revoked`；条目序固定
//! `code_sha256_16, reason, at`；紧凑（`:`/`,` 后无空格）；整数无引号无小数；
//! 字符串按 JSON 最小转义（非 ASCII 原样 UTF-8、`/` 不转义）；**末尾无换行**。
//! 因此**禁止**用无序 map 序列化，也**禁止**对文件原始字节直接验签——必须先解析成对象
//! 再用 [`canonical_bytes`] 重新拼出 `M`（签发器是 pretty-print + 尾随 `\n`，排版不参与签名）。
//!
//! 已知局限：serde_json 遇重复 JSON key 取末值，无法在解析层报错；但重复 key 会改变
//! 重新序列化后的 `M` 字节，从而被签名校验拦下（等价于"篡改 → 丢弃"）。

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine as _;
use ring::digest::{digest, SHA256};
use ring::signature::{UnparsedPublicKey, ED25519};
use serde::{Deserialize, Serialize};

/// 本实现只认的清单 schema 版本（§11.2 冻结）。
pub const SCHEMA_V1: u32 = 1;
/// 哈希前缀长度（16 个 hex 字符 = 64 bit）。
pub const HASH16_LEN: usize = 16;
/// 条目数上限（S11 §3.4 建议 100k 量级）：超限整份丢弃，别让畸形文件把内存打爆。
pub const MAX_ENTRIES: usize = 100_000;
/// 拦截命中时给用户的固定前缀（UI 据此前缀换图标/跳转，不必做文案匹配）。
pub const REVOKED_MESSAGE_PREFIX: &str = "REVOKED:";

/// 清单条目：**只有哈希前缀**，不含码本体、不含邮箱。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RevokeEntry {
    /// `hex(sha256(激活码))[0:16]`，小写（§11.2）。
    pub code_sha256_16: String,
    /// 吊销原因（如 `leaked` / `public-leak:…`），仅用于人话提示与排障。
    pub reason: String,
    /// 吊销时间（ISO-8601 UTC 串）。
    pub at: String,
}

/// 清单原文结构（v1）。字段顺序即规范字节顺序，**改序 = 全部清单验签失败**。
///
/// `deny_unknown_fields`：出现未知顶层字段即判解析失败 → 整份丢弃（S11 §1.2 补充约束）；
/// 因为签发器结构体固定，未知字段只可能来自"不是我们签的东西"。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RevokeList {
    /// 清单 schema 版本（本实现只认 [`SCHEMA_V1`]）。
    pub schema: u32,
    /// 单调递增代号；变小 = 回滚攻击（§11.3.5）。
    pub generation: i64,
    /// 签发时间（ISO-8601 UTC 串）。
    pub issued_at: String,
    /// 失效时间（ISO-8601 UTC 串）；到期后旧表自然失效（§11.4）。
    pub expires_at: String,
    /// 被吊销条目（**原顺序参与签名**，本模块不排序不去重后再验签）。
    pub revoked: Vec<RevokeEntry>,
    /// Ed25519 签名（标准 base64 含填充；验签兼容 base64url-no-pad）。
    pub signature: String,
}

/// 本地撤销表快照（NO_TABLE = [`Default`] 的空表 = 无撤销能力）。
///
/// 存储口径（S11 §3.4）：只存 16 hex 前缀 + 元数据，**不存码本体/邮箱**；
/// 条目集合**只增不减**，`generation` 只增；过期后判为 STALE（查表跳过，但条目保留备查）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RevokeListSnapshot {
    /// 已合并的最大 `generation`（0 = 从未合并）。
    pub generation: i64,
    /// 最近一次成功合并的 `issued_at`（原文）。
    pub issued_at: String,
    /// 最近一次成功合并的 `expires_at`（原文）。
    pub expires_at: String,
    /// `expires_at` 的 unix 秒（0 = 无表）；用于 ACTIVE/STALE 判定。
    pub expires_unix: i64,
    /// 条目（按 `code_sha256_16` 升序存储，只增不减）。
    pub entries: Vec<RevokeEntry>,
}

/// 合并结果：`Merged` 需由调用方落盘；`Unchanged` 是幂等（同 `generation`，不落盘不计数）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeOutcome {
    /// 已合并（并集，只增不减）；携带新表。
    Merged(RevokeListSnapshot),
    /// `generation` 与本地相同 → 视为"无新内容"（§11.3.5 / S11 I8）。
    Unchanged(RevokeListSnapshot),
}

impl MergeOutcome {
    /// 合并后的表（两种结果都给出"应该继续使用的表"）。
    pub fn snapshot(&self) -> &RevokeListSnapshot {
        match self {
            MergeOutcome::Merged(s) | MergeOutcome::Unchanged(s) => s,
        }
    }
}

/// 丢弃原因（全部为脱敏原因码，**不含清单内容、不含码本体**，可直接进日志）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RevokeError {
    /// JSON 解析失败（含 BOM、截断、未知字段、类型不符）。
    Parse(String),
    /// 形状违规（哈希不是 16 位小写 hex / 条目超上限 / 重复条目 / 时间串非法）。
    BadShape(String),
    /// schema 本实现不认识 → 整份丢弃（§11.3.4）。
    SchemaUnsupported(u32),
    /// 签名无效（含签名编码非法、正文被改、公钥不符）→ 整份丢弃（§11.3.4）。
    VerifyFailed(String),
    /// `expires_at <= now` → 整份丢弃，且不清旧表（§11.3.4 / §11.4）。
    Expired { expires_at: String },
    /// `generation` 变小 = 回滚攻击 → 丢弃（§11.3.5）。
    Rollback { generation: i64, current: i64 },
}

impl RevokeError {
    /// 脱敏原因码（写日志/诊断用；与 §11.4 的输入分型一一对应）。
    pub fn reason_code(&self) -> &'static str {
        match self {
            RevokeError::Parse(_) => "parse_fail",
            RevokeError::BadShape(_) => "shape_fail",
            RevokeError::SchemaUnsupported(_) => "schema_unsupported",
            RevokeError::VerifyFailed(_) => "verify_fail",
            RevokeError::Expired { .. } => "expired",
            RevokeError::Rollback { .. } => "rollback",
        }
    }
}

impl std::fmt::Display for RevokeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RevokeError::Parse(m) => write!(f, "撤销清单解析失败（整份丢弃）：{m}"),
            RevokeError::BadShape(m) => write!(f, "撤销清单形状违规（整份丢弃）：{m}"),
            RevokeError::SchemaUnsupported(v) => write!(
                f,
                "撤销清单 schema={v} 本版不认识（只认 {SCHEMA_V1}），整份丢弃"
            ),
            RevokeError::VerifyFailed(m) => {
                write!(f, "撤销清单验签失败（整份丢弃，保留旧表）：{m}")
            }
            RevokeError::Expired { expires_at } => write!(
                f,
                "撤销清单已于 {expires_at} 过期（整份丢弃，保留旧表）"
            ),
            RevokeError::Rollback {
                generation,
                current,
            } => write!(
                f,
                "撤销清单 generation 回滚（{generation} < 本地 {current}），按回滚攻击丢弃"
            ),
        }
    }
}

impl std::error::Error for RevokeError {}

// ---------------------------------------------------------------- 哈希口径

/// 激活码 → 16 hex 哈希前缀（**与子级库同一口径**，S11 §4.2）。
///
/// ```text
/// key16 = lower( hex( sha256( utf8( trim(code) ) ) )[0:16] )
/// ```
/// - `code` = **完整三段码**（不是 payload 段、不是去掉前缀的部分）；
/// - `trim` 与许可码 `parse()` 的第一句一致（空格/`\t`/`\r`/`\n`）；
/// - **大小写敏感**：base64url 段大小写有别，禁止任何大小写归一/连字符剥离。
pub fn code_hash16(code: &str) -> String {
    let d = digest(&SHA256, code.trim().as_bytes());
    let mut hex = String::with_capacity(64);
    for b in d.as_ref() {
        hex.push(char::from_digit(u32::from(b >> 4), 16).unwrap_or('0'));
        hex.push(char::from_digit(u32::from(b & 0x0f), 16).unwrap_or('0'));
    }
    hex[..HASH16_LEN].to_string()
}

// ---------------------------------------------------------------- 规范字节

/// JSON 最小转义（等价 serde_json 默认行为，S11 §1.2 R6）。
fn escape_into(s: &str, out: &mut String) {
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let v = c as u32;
                out.push_str("\\u00");
                out.push(char::from_digit(v >> 4, 16).unwrap_or('0'));
                out.push(char::from_digit(v & 0x0f, 16).unwrap_or('0'));
            }
            // 非 ASCII 原样输出（UTF-8），`/` 不转义
            c => out.push(c),
        }
    }
}

/// 清单 → **规范字节 `M`**（去掉 `signature`，字段序/紧凑/整数/转义按 S11 R1–R7）。
///
/// 这是唯一允许的签名/验签对象；产物可直接与签发器逐字节比对（见本文件测试里的
/// S11 §1.4 自检向量 A/B/C）。
pub fn canonical_bytes(list: &RevokeList) -> Vec<u8> {
    let mut out = String::with_capacity(192 + list.revoked.len() * 96);
    out.push_str("{\"schema\":");
    out.push_str(&list.schema.to_string());
    out.push_str(",\"generation\":");
    out.push_str(&list.generation.to_string());
    out.push_str(",\"issued_at\":\"");
    escape_into(&list.issued_at, &mut out);
    out.push_str("\",\"expires_at\":\"");
    escape_into(&list.expires_at, &mut out);
    out.push_str("\",\"revoked\":[");
    for (i, e) in list.revoked.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str("{\"code_sha256_16\":\"");
        escape_into(&e.code_sha256_16, &mut out);
        out.push_str("\",\"reason\":\"");
        escape_into(&e.reason, &mut out);
        out.push_str("\",\"at\":\"");
        escape_into(&e.at, &mut out);
        out.push_str("\"}");
    }
    out.push_str("]}");
    out.into_bytes()
}

// ---------------------------------------------------------------- 解析 / 验签

/// 形状校验：哈希 16 位小写 hex、条目数上限、条目不重复、时间串可解析。
fn validate_shape(list: &RevokeList) -> Result<i64, RevokeError> {
    if list.revoked.len() > MAX_ENTRIES {
        return Err(RevokeError::BadShape(format!(
            "条目数 {} 超上限 {MAX_ENTRIES}",
            list.revoked.len()
        )));
    }
    let mut seen: Vec<&str> = Vec::with_capacity(list.revoked.len());
    for e in &list.revoked {
        let h = e.code_sha256_16.as_str();
        if h.len() != HASH16_LEN || !h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            // 不回显哈希值本身以外的东西（哈希前缀本身非机密，但统一不回显更省心）
            return Err(RevokeError::BadShape(format!(
                "code_sha256_16 应为 {HASH16_LEN} 位小写 hex，实际长度 {}",
                h.len()
            )));
        }
        if seen.contains(&h) {
            return Err(RevokeError::BadShape(format!("重复条目 {h}")));
        }
        seen.push(h);
    }
    parse_iso8601_unix(&list.expires_at).ok_or_else(|| {
        RevokeError::BadShape(format!("expires_at 不是 ISO-8601 UTC 串：{}", list.expires_at))
    })
}

/// 解析 + 形状校验 + **验签**（不含过期与 generation 闸门）。
///
/// 验签口径（S11 §2.2）：先按标准 base64（含填充）解码，失败再按 base64url-no-pad；
/// 两者都失败 → `verify_fail`。`signature` 先 `trim` 一次。
pub fn parse_and_verify(bytes: &[u8], pubkey: &[u8; 32]) -> Result<RevokeList, RevokeError> {
    let list = parse_list(bytes)?;
    verify_signature(&list, pubkey)?;
    Ok(list)
}

/// 只解析（BOM 检查 + JSON + 形状）；**不验签**。供"先看形状再决定是否验签"的诊断路径。
pub fn parse_list(bytes: &[u8]) -> Result<RevokeList, RevokeError> {
    // S11 §2.3：UTF-8 无 BOM；带 BOM 直接判解析失败，不要吞掉
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Err(RevokeError::Parse("文件带 UTF-8 BOM".into()));
    }
    let list: RevokeList = serde_json::from_slice(bytes)
        .map_err(|e| RevokeError::Parse(format!("非法 JSON / 未知字段：{e}")))?;
    validate_shape(&list)?;
    Ok(list)
}

/// 规范字节验签（Ed25519，与许可码**同一把公钥**，§11.2 / S11 §2.1）。
pub fn verify_signature(list: &RevokeList, pubkey: &[u8; 32]) -> Result<(), RevokeError> {
    let raw = list.signature.trim();
    let sig = STANDARD
        .decode(raw.as_bytes())
        .or_else(|_| URL_SAFE_NO_PAD.decode(raw.as_bytes()))
        .map_err(|e| RevokeError::VerifyFailed(format!("签名编码非法：{e}")))?;
    if sig.len() != 64 {
        return Err(RevokeError::VerifyFailed(format!(
            "签名长度应为 64 字节，实际 {}",
            sig.len()
        )));
    }
    UnparsedPublicKey::new(&ED25519, pubkey)
        .verify(&canonical_bytes(list), &sig)
        .map_err(|e| RevokeError::VerifyFailed(format!("清单被篡改或密钥不符：{e}")))
}

// ---------------------------------------------------------------- 合并 / 判定

impl RevokeListSnapshot {
    /// 是否处于 ACTIVE（`now < expires_at`）。空表/过期 → false（S11 §3.3）。
    pub fn is_active(&self, now_unix: i64) -> bool {
        self.expires_unix > 0 && now_unix < self.expires_unix
    }

    /// 只增不减地并入一份**已验签通过**的清单（同 generation 也允许并集，幂等）。
    ///
    /// `generation`/`issued_at`/`expires_at` 取新值（产出侧是全库吊销行）；
    /// 条目做**并集**，新清单没列出的旧条目**一条都不丢**（§11.3.5 只增不减）。
    pub fn merge(&mut self, list: &RevokeList) {
        for e in &list.revoked {
            if !self
                .entries
                .iter()
                .any(|x| x.code_sha256_16 == e.code_sha256_16)
            {
                self.entries.push(e.clone());
            }
        }
        self.entries
            .sort_by(|a, b| a.code_sha256_16.cmp(&b.code_sha256_16));
        self.generation = list.generation;
        self.issued_at = list.issued_at.clone();
        self.expires_at = list.expires_at.clone();
        self.expires_unix = parse_iso8601_unix(&list.expires_at).unwrap_or(0);
    }

    /// 查表（**纯查表**，不判 ACTIVE/STALE——已激活用户的离线可用性由调用方口径决定）。
    ///
    /// 返回命中的条目（含 `reason`/`at`，用于人话提示）。
    pub fn is_revoked(&self, code: &str) -> Option<&RevokeEntry> {
        let key = code_hash16(code);
        self.entries.iter().find(|e| e.code_sha256_16 == key)
    }

    /// 带时效的查表：表 STALE（`now >= expires_at`）时**按空表处理**（跳过查表）。
    ///
    /// 这是许可校验该用的入口——过期旧表不得把用户判成"已吊销"（§11.3.7 反 fail-closed）。
    pub fn is_revoked_at(&self, code: &str, now_unix: i64) -> Option<&RevokeEntry> {
        if !self.is_active(now_unix) {
            return None;
        }
        self.is_revoked(code)
    }

    /// 条目数（日志/诊断口径）。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 是否无表（NO_TABLE）。
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// **三闸门串联**：解析 → schema 认识 → 验签通过 → 未过期 → `generation` 更大。
///
/// 任一闸门不过都只做一件事：`Err(..)`，**调用方保留旧表**（§11.3.4/§11.3.5）。
/// `Ok(Merged)` 才是可落盘的新表；`Ok(Unchanged)` 是幂等（同 generation，不落盘不计数）。
///
/// `now_unix` 由调用方注入（便于测试与时钟漂移处置）；`pubkey` 为 32 字节 Ed25519 公钥。
pub fn verify_and_merge_canonical(
    bytes: &[u8],
    now_unix: i64,
    pubkey: &[u8; 32],
    current: &RevokeListSnapshot,
) -> Result<MergeOutcome, RevokeError> {
    let list = parse_list(bytes)?;

    // 闸门①：schema 必须是认识的版本
    if list.schema != SCHEMA_V1 {
        return Err(RevokeError::SchemaUnsupported(list.schema));
    }

    // 闸门②：签名有效（签名有效 ≠ 可以合并，后面还有两道）
    verify_signature(&list, pubkey)?;

    // 闸门③：未过期（S11 I3 口径 expires_at <= now 即过期）
    let expires_unix = parse_iso8601_unix(&list.expires_at).ok_or_else(|| {
        RevokeError::BadShape(format!("expires_at 不是 ISO-8601 UTC 串：{}", list.expires_at))
    })?;
    if now_unix >= expires_unix {
        return Err(RevokeError::Expired {
            expires_at: list.expires_at.clone(),
        });
    }

    // 闸门④：generation 单调（变小 = 回滚攻击；相等 = 幂等）
    if list.generation < current.generation {
        return Err(RevokeError::Rollback {
            generation: list.generation,
            current: current.generation,
        });
    }
    if list.generation == current.generation {
        return Ok(MergeOutcome::Unchanged(current.clone()));
    }

    let mut next = current.clone();
    next.merge(&list);
    Ok(MergeOutcome::Merged(next))
}

// ---------------------------------------------------------------- 时间（零依赖）

/// `YYYY-MM-DDTHH:MM:SS[.fff](Z|±HH:MM)` → unix 秒。非法返回 `None`。
///
/// 只服务清单的 `expires_at` 判定，故刻意收窄：固定形状、必须带时区标记。
/// 不引入 chrono/time（方案明确不新增依赖的口径）。
pub fn parse_iso8601_unix(s: &str) -> Option<i64> {
    fn num(b: &[u8], from: usize, len: usize) -> Option<i64> {
        let mut v = 0i64;
        for &c in b.get(from..from + len)? {
            if !c.is_ascii_digit() {
                return None;
            }
            v = v * 10 + i64::from(c - b'0');
        }
        Some(v)
    }
    let b = s.trim().as_bytes();
    if b.len() < 20 {
        return None;
    }
    if b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let (y, mo, d) = (num(b, 0, 4)?, num(b, 5, 2)?, num(b, 8, 2)?);
    let (h, mi, se) = (num(b, 11, 2)?, num(b, 14, 2)?, num(b, 17, 2)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || se > 60 {
        return None;
    }
    let mut i = 19;
    if b.get(i) == Some(&b'.') {
        i += 1;
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == start {
            return None;
        }
    }
    let offset = match b.get(i)? {
        b'Z' | b'z' => {
            i += 1;
            0i64
        }
        &c if c == b'+' || c == b'-' => {
            let sign = if c == b'-' { -1 } else { 1 };
            let oh = num(b, i + 1, 2)?;
            if b.get(i + 3) != Some(&b':') {
                return None;
            }
            let om = num(b, i + 4, 2)?;
            i += 6;
            sign * (oh * 3600 + om * 60)
        }
        _ => return None,
    };
    if i != b.len() {
        return None;
    }
    Some(days_from_civil(y, mo, d) * 86_400 + h * 3600 + mi * 60 + se - offset)
}

/// 民用历 → 自 1970-01-01 的天数（H. Hinnant `days_from_civil`）。
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400; // [0, 399]
    let mp = if m > 2 { m - 3 } else { m + 9 }; // [0, 11]
    let doy = (153 * mp + 2) / 5 + d - 1; // [0, 365]
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

// ---------------------------------------------------------------- 测试
//
// 密钥口径：**测试用一次性 Ed25519 密钥对，进程内由 ring 现场生成（MOCK，非生产钥）**；
// 生产钥只存在 `jmail-api::vip::PRODUCT_VIP_PUBLIC_KEY_B64`（指纹 98a9dd57d48d2514）。
// 本模块不新增任何第三方依赖（ring/base64/serde/serde_json 均为既有依赖）。

#[cfg(test)]
mod tests {
    use super::*;
    use ring::rand::SystemRandom;
    use ring::signature::{Ed25519KeyPair, KeyPair as _};

    /// MOCK 测试密钥对（现场生成，绝不入库、绝不用于生产）。
    fn mock_keypair() -> ([u8; 32], Ed25519KeyPair) {
        let rng = SystemRandom::new();
        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng).expect("生成 MOCK 测试密钥");
        let kp = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).expect("解析 MOCK 测试密钥");
        let mut pk = [0u8; 32];
        pk.copy_from_slice(kp.public_key().as_ref());
        (pk, kp)
    }

    fn entry(h: &str, reason: &str) -> RevokeEntry {
        RevokeEntry {
            code_sha256_16: h.into(),
            reason: reason.into(),
            at: "2026-12-12T23:00:00Z".into(),
        }
    }

    fn list(gen: i64, expires: &str, revoked: Vec<RevokeEntry>) -> RevokeList {
        RevokeList {
            schema: SCHEMA_V1,
            generation: gen,
            issued_at: "2026-12-13T00:00:00Z".into(),
            expires_at: expires.into(),
            revoked,
            signature: String::new(),
        }
    }

    /// 签出清单正文（MOCK 私钥）；返回 (清单原文结构, 可交给 verify 的文件字节)
    fn signed(mut l: RevokeList, kp: &Ed25519KeyPair) -> (RevokeList, Vec<u8>) {
        let body = canonical_bytes(&l);
        let sig = kp.sign(&body);
        l.signature = STANDARD.encode(sig.as_ref());
        let text = String::from_utf8(body).expect("正文是 UTF-8");
        // 文件形态：正文 + signature 字段（pretty 与否都不影响 M；此处紧凑 + 尾随换行）
        let file = format!(
            "{},\"signature\":\"{}\"}}\n",
            &text[..text.len() - 1],
            l.signature
        );
        (l, file.into_bytes())
    }

    fn empty_table() -> RevokeListSnapshot {
        RevokeListSnapshot::default()
    }

    // ── ①② 判定：命中 / 不命中 ─────────────────────────────────────────────

    /// ① 清单内哈希 → `is_revoked` 命中，且能拿到 reason/at
    #[test]
    fn code_in_list_is_revoked() {
        let (_pk, kp) = mock_keypair();
        let code = "JMAILVIP1.MOCKPAYLOAD.MOCKSIG";
        let h = code_hash16(code);
        let (l, _bytes) = signed(list(1, "2099-01-01T00:00:00Z", vec![entry(&h, "leaked")]), &kp);
        let mut snap = empty_table();
        snap.merge(&l);
        let hit = snap.is_revoked(code).expect("清单内码必须命中");
        assert_eq!(hit.reason, "leaked");
        assert_eq!(hit.code_sha256_16, h);
    }

    /// ② 清单外的码 → 不命中（不得牵连其他码）
    #[test]
    fn code_not_in_list_is_not_revoked() {
        let (_pk, kp) = mock_keypair();
        let (l, _bytes) = signed(list(1, "2099-01-01T00:00:00Z", vec![entry(&code_hash16("JMAILVIP1.A.A"), "leaked")]), &kp);
        let mut snap = empty_table();
        snap.merge(&l);
        assert!(snap.is_revoked("JMAILVIP1.B.B").is_none(), "清单外码不得命中");
    }

    // ── ③ 过期 → 整份丢弃，保留旧表 ────────────────────────────────────────

    /// ③ `expires_at` 已过期（签名有效、generation 更大）→ 丢弃；本地表逐项不变
    #[test]
    fn expired_manifest_is_discarded_and_old_table_kept() {
        let (pk, kp) = mock_keypair();
        let old_hash = code_hash16("JMAILVIP1.OLD.OLD");
        let mut current = empty_table();
        current.merge(&signed(list(3, "2099-01-01T00:00:00Z", vec![entry(&old_hash, "leaked")]), &kp).0);

        let new_hash = code_hash16("JMAILVIP1.NEW.NEW");
        let (_, bytes) = signed(
            list(9, "2020-01-01T00:00:00Z", vec![entry(&new_hash, "leaked")]),
            &kp,
        );
        let now = 1_767_000_000; // 2025-12-15，晚于 2020 的 expires_at
        let err = verify_and_merge_canonical(&bytes, now, &pk, &current).expect_err("过期必须丢弃");
        assert_eq!(err.reason_code(), "expired", "原因码必须可区分：{err}");
        // 本地表未被改动（仍只有旧条目、generation 仍 3）
        assert_eq!(current.generation, 3);
        assert_eq!(current.entries.len(), 1);
        assert!(current.is_revoked("JMAILVIP1.OLD.OLD").is_some());
        assert!(current.is_revoked("JMAILVIP1.NEW.NEW").is_none());
    }

    // ── ④ generation 回滚 → 丢弃 ──────────────────────────────────────────

    /// ④ 验签通过但 `generation` 变小 = 回滚攻击 → 丢弃，原因码 `rollback`
    #[test]
    fn rollback_generation_is_discarded() {
        let (pk, kp) = mock_keypair();
        let mut current = empty_table();
        current.generation = 5;
        current.expires_unix = parse_iso8601_unix("2099-01-01T00:00:00Z").unwrap();
        current.expires_at = "2099-01-01T00:00:00Z".into();
        current.entries = vec![entry(&code_hash16("JMAILVIP1.OLD.OLD"), "leaked")];

        let (_, bytes) = signed(
            list(4, "2099-01-01T00:00:00Z", vec![entry(&code_hash16("JMAILVIP1.X.X"), "leaked")]),
            &kp,
        );
        let err = verify_and_merge_canonical(&bytes, 1_767_000_000, &pk, &current)
            .expect_err("回滚必须丢弃");
        assert_eq!(err.reason_code(), "rollback");
        assert!(matches!(err, RevokeError::Rollback { generation: 4, current: 5 }), "{err}");
        assert_eq!(current.generation, 5, "本地 generation 不得倒退");
        assert_eq!(current.entries.len(), 1);
    }

    // ── ⑤ 验签失败 → 丢弃（两种来源）────────────────────────────────────────

    /// ⑤ 正文被改一个 hex 字符 → `verify_fail`；换一把公钥 → `verify_fail`
    #[test]
    fn verify_failure_is_discarded() {
        let (pk, kp) = mock_keypair();
        let (_, good) = signed(
            list(1, "2099-01-01T00:00:00Z", vec![entry(&code_hash16("JMAILVIP1.A.A"), "leaked")]),
            &kp,
        );
        // 篡改一个字符（保持合法 JSON / 合法形状，只让字节与签名不符）
        let text = String::from_utf8(good.clone()).expect("utf8");
        let tampered = text.replacen("\"reason\":\"leaked\"", "\"reason\":\"leakeD\"", 1);
        assert_ne!(text, tampered, "篡改必须生效");
        let err = verify_and_merge_canonical(tampered.as_bytes(), 1_767_000_000, &pk, &empty_table())
            .expect_err("篡改必须丢弃");
        assert_eq!(err.reason_code(), "verify_fail", "{err}");

        // 换一把 MOCK 公钥（= 不是本产品签发）
        let (other_pk, _other_kp) = mock_keypair();
        let err = verify_and_merge_canonical(&good, 1_767_000_000, &other_pk, &empty_table())
            .expect_err("错公钥必须丢弃");
        assert_eq!(err.reason_code(), "verify_fail", "{err}");
    }

    // ── 合并语义（只增不减 / 幂等 / 过期表语义）─────────────────────────────

    /// T9：验签通过、generation 更大、`revoked: []` → 条目**一条都不能少**（并集）
    #[test]
    fn empty_manifest_never_drops_entries() {
        let (pk, kp) = mock_keypair();
        let old = code_hash16("JMAILVIP1.OLD.OLD");
        let mut current = empty_table();
        current.merge(&signed(list(3, "2099-01-01T00:00:00Z", vec![entry(&old, "leaked")]), &kp).0);

        let (_, bytes) = signed(list(4, "2099-02-01T00:00:00Z", vec![]), &kp);
        let out = verify_and_merge_canonical(&bytes, 1_767_000_000, &pk, &current).expect("空清单应合并");
        let next = out.snapshot();
        assert_eq!(next.generation, 4);
        assert_eq!(next.entries.len(), 1, "旧条目不得被空清单清掉");
        assert!(next.is_revoked("JMAILVIP1.OLD.OLD").is_some());
        assert!(matches!(out, MergeOutcome::Merged(_)));
    }

    /// T10：同 generation 幂等 → `Unchanged`（不落盘不计数）
    #[test]
    fn same_generation_is_idempotent() {
        let (pk, kp) = mock_keypair();
        let (l, bytes) = signed(
            list(7, "2099-01-01T00:00:00Z", vec![entry(&code_hash16("JMAILVIP1.A.A"), "leaked")]),
            &kp,
        );
        let mut current = empty_table();
        current.merge(&l);
        let out = verify_and_merge_canonical(&bytes, 1_767_000_000, &pk, &current).expect("幂等");
        assert!(matches!(out, MergeOutcome::Unchanged(_)), "同 generation 应 Unchanged");
        assert_eq!(out.snapshot().generation, 7);
    }

    /// STALE：过期旧表**跳过查表**（不得把用户判成"已吊销"= 反 fail-closed）
    #[test]
    fn stale_table_does_not_judge() {
        let (_pk, kp) = mock_keypair();
        let code = "JMAILVIP1.STALE.STALE";
        let (l, _) = signed(
            list(1, "2020-01-01T00:00:00Z", vec![entry(&code_hash16(code), "leaked")]),
            &kp,
        );
        let mut snap = empty_table();
        snap.merge(&l); // 表里有该码，但 expires_at 已过
        assert!(snap.is_revoked(code).is_some(), "纯查表仍可命中（取证口径）");
        assert!(
            snap.is_revoked_at(code, 1_767_000_000).is_none(),
            "STALE 表必须按空表处理"
        );
    }

    // ── 形状与解析闸门 ────────────────────────────────────────────────────

    /// T5：schema != 1 → `schema_unsupported`；未知顶层字段 → `parse_fail`
    #[test]
    fn unknown_schema_and_unknown_field_are_discarded() {
        let (_pk, kp) = mock_keypair();
        let mut bad_schema = list(1, "2099-01-01T00:00:00Z", vec![]);
        bad_schema.schema = 2;
        let (_, bytes) = signed(bad_schema, &kp);
        let err = verify_and_merge_canonical(&bytes, 1_767_000_000, &[0u8; 32], &empty_table())
            .expect_err("schema=2 必须丢弃");
        assert_eq!(err.reason_code(), "schema_unsupported", "{err}");

        let text = String::from_utf8(bytes).expect("utf8");
        let with_extra = text.replacen("\"schema\"", "\"extra\":1,\"schema\"", 1);
        let err = verify_and_merge_canonical(with_extra.as_bytes(), 1_767_000_000, &[0u8; 32], &empty_table())
            .expect_err("未知字段必须丢弃");
        assert_eq!(err.reason_code(), "parse_fail", "{err}");
    }

    /// T11：BOM / 截断 → `parse_fail`（不得崩、不得当空表覆盖旧表）
    #[test]
    fn bom_and_truncated_json_are_parse_failures() {
        for bad in [
            b"\xEF\xBB\xBF{\"schema\":1}".to_vec(),
            b"{\"schema\":1,\"generation\":".to_vec(),
            b"".to_vec(),
        ] {
            let err = verify_and_merge_canonical(&bad, 1_767_000_000, &[0u8; 32], &empty_table())
                .expect_err("坏输入必须丢弃");
            assert_eq!(err.reason_code(), "parse_fail", "{err}");
        }
    }

    /// 形状：哈希非 16 位小写 hex / 重复条目 → `shape_fail`
    #[test]
    fn bad_entry_shape_is_rejected() {
        let (_pk, kp) = mock_keypair();
        for bad_hash in ["0123456789ABCDEF", "0123456789abcde", "0123456789abcdef0", "zz23456789abcdef"] {
            let (_, bytes) = signed(
                list(1, "2099-01-01T00:00:00Z", vec![entry(bad_hash, "leaked")]),
                &kp,
            );
            let err = verify_and_merge_canonical(&bytes, 1_767_000_000, &[0u8; 32], &empty_table())
                .expect_err("非法哈希必须丢弃");
            assert_eq!(err.reason_code(), "shape_fail", "{bad_hash}: {err}");
        }
        let dup = code_hash16("JMAILVIP1.A.A");
        let (_, bytes) = signed(
            list(1, "2099-01-01T00:00:00Z", vec![entry(&dup, "leaked"), entry(&dup, "leaked")]),
            &kp,
        );
        let err = verify_and_merge_canonical(&bytes, 1_767_000_000, &[0u8; 32], &empty_table())
            .expect_err("重复条目必须丢弃");
        assert_eq!(err.reason_code(), "shape_fail", "{err}");
    }

    /// T12：trim 口径一致（带空白仍命中）；**禁止**大小写归一（全小写化后不命中）
    #[test]
    fn hash_trim_matches_but_case_is_sensitive() {
        let (_pk, kp) = mock_keypair();
        let code = "JMAILVIP1.AbC.DeF";
        let (l, _) = signed(
            list(1, "2099-01-01T00:00:00Z", vec![entry(&code_hash16(code), "leaked")]),
            &kp,
        );
        let mut snap = empty_table();
        snap.merge(&l);
        assert!(snap.is_revoked(&format!("  {code}\r\n\t")).is_some(), "trim 后应命中");
        assert!(
            snap.is_revoked("JMAILVIP1.abc.def").is_none(),
            "大小写归一后必须不命中（证明没做额外归一）"
        );
    }

    /// S11 §1.4 自检向量 A/B/C：规范字节逐字节 + 长度 + SHA-256 全对齐
    /// （先让序列化器与签发器一致，再谈签名——这是跨实现最容易错的一环）
    #[test]
    fn canonical_bytes_match_s11_self_check_vectors() {
        let cases: [(RevokeList, usize, &str); 3] = [
            (
                list(
                    7,
                    "2027-01-12T00:00:00Z",
                    vec![entry("0123456789abcdef", "leaked")],
                ),
                194,
                "590b7fe45bd04acc6b8eb310d2837883143678d239b699d5bc1240aa0b077474",
            ),
            (
                list(8, "2027-01-12T00:00:00Z", vec![]),
                111,
                "2300aa49a205c6a99beb8d7d80319bed6897c3dbaf0bcad28ff0ec1590cdb382",
            ),
            (
                list(
                    9,
                    "2027-01-12T00:00:00Z",
                    vec![
                        entry("0123456789abcdef", "leaked"),
                        RevokeEntry {
                            code_sha256_16: "fedcba9876543210".into(),
                            reason: "public-leak:gitee/x@abc:VIP/evidence".into(),
                            at: "2026-12-12T23:30:00Z".into(),
                        },
                    ],
                ),
                308,
                "08b116b36dd8947b1549cc4124778dbd72c0b9fb7d0a27829918988301166a0e",
            ),
        ];
        for (i, (l, want_len, want_sha)) in cases.iter().enumerate() {
            let m = canonical_bytes(l);
            assert_eq!(m.len(), *want_len, "向量 {i} 长度不符：{}", String::from_utf8_lossy(&m));
            let mut h = String::new();
            for b in digest(&SHA256, &m).as_ref() {
                h.push_str(&format!("{b:02x}"));
            }
            assert_eq!(&h, want_sha, "向量 {i} SHA-256 不符（R1–R7 有偏差）");
            assert!(!m.ends_with(b"\n"), "M 末尾不得有换行（R7）");
        }
    }

    /// 时间解析：Z / 小数秒 / 偏移 / 非法串
    #[test]
    fn iso8601_parse_covers_shapes() {
        assert_eq!(parse_iso8601_unix("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_iso8601_unix("2026-12-13T02:00:00Z"), Some(1_797_127_200));
        assert_eq!(parse_iso8601_unix("2026-12-13T02:00:00.250Z"), Some(1_797_127_200));
        assert_eq!(parse_iso8601_unix("2026-12-13T10:00:00+08:00"), Some(1_797_127_200));
        for bad in ["", "2026-12-13", "2026-12-13T02:00:00", "2026-13-01T00:00:00Z", "x"] {
            assert!(parse_iso8601_unix(bad).is_none(), "{bad} 应非法");
        }
    }
}
