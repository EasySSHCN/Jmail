//! Jmail VIP 许可码的**唯一实现**（离线签名许可）——VIP 方案 §3.8/§6.3/§9.1。
//!
//! ## 为什么是离线验签而不是服务端校验
//!
//! 发码方用**私钥**签一段 payload，App 内置**公钥**本地验签：无需联网、无需服务端、
//! 无法伪造（没有私钥签不出）。代价是无法远程吊销（除非内置吊销清单，见方案 §3.10）。
//!
//! ## 码格式
//!
//! ```text
//! JMAILVIP1.<payload_b64url>.<signature_b64url>   ← 当前生产前缀（PREFIX_V1）
//! JMAILPRO1.<payload_b64url>.<signature_b64url>   ← 历史前缀（PREFIX_V0，继续接受）
//! ```
//! - payload：UTF-8 JSON `{"email":…,"tier":…,"issued_at":<unix>,"expires_at":<unix|null>}`
//! - signature：Ed25519(私钥, payload 的**原始字节**)，base64url no-pad
//!
//! 用原始 payload 字节签名（不是 base64 后的字符串），避免编码歧义；因此
//! **payload 序列化必须走 `serde_json::to_vec`**，禁止手工拼 JSON（字段顺序变了就全部失效）。
//!
//! ## 密钥轮换（方案 §3.8）
//!
//! 用**前缀版本化**代替 payload 加 `kid` 字段：轮换 = 新增前缀 + 新公钥，App 发版同时接受
//! 新旧前缀，旧前缀永不删除——既不动 payload schema，也不让用户手里的码突然不认。
//!
//! ## 本 crate 只做四件事
//!
//! `sign` / `parse` / `verify_with_key` / `account_limit`（外加过期与时钟两个小工具）。
//! FFI 面（`uniffi::Record`）留在 `jmail-api`，因为三端 Kotlin/Swift 绑定按字段构造，
//! 结构体不能跨 crate 迁移。

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use ring::signature::{UnparsedPublicKey, ED25519};
use serde::{Deserialize, Serialize};

/// 撤销清单 `revoke.json` 消费端纯函数层（接口标准 §11 / S11 v1）：
/// 解析 → 验签 → 只增不减合并 → 查表判定；网络拉取留在壳侧。
pub mod revoke;

/// 调用方需要构造/使用签名密钥时的类型出口（避免下游直接依赖 ring 的具体路径）。
pub use ring::signature::Ed25519KeyPair;

/// 当前生产前缀（VIP 码）。
pub const PREFIX_V1: &str = "JMAILVIP1";
/// 历史前缀（Pro 时代签发的码，**继续接受**）。
pub const PREFIX_V0: &str = "JMAILPRO1";
/// 接受的前缀全集（顺序：新在前，用于文案与遍历）。
pub const ACCEPTED_PREFIXES: [&str; 2] = [PREFIX_V1, PREFIX_V0];
/// 接受的档位全集（`pro` 是历史档位名，语义等同 `vip`）。
pub const ACCEPTED_TIERS: [&str; 2] = ["vip", "pro"];

/// 许可 payload —— **字段集与顺序是签名对象的一部分，改序即所有存量码失效**。
///
/// 注意：`bind`（P4 软绑定）尚未加入，加入需要 payload schema 变更 + 三端绑定同步，
/// 方案 §6.3 已标注为 P4 项，本期不做。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LicensePayload {
    /// 授权邮箱（用于展示与绑定意识；本实现不做硬绑定）
    pub email: String,
    /// 档位：`vip`（当前）/`pro`（历史）
    pub tier: String,
    /// 签发时间（unix 秒）
    pub issued_at: i64,
    /// 到期时间（unix 秒）；None = 永久
    pub expires_at: Option<i64>,
}

// ---------------------------------------------------------------- 编码 / 签名

/// 编码 + 签名。`prefix` 传 [`PREFIX_V1`]（历史码重签才用 [`PREFIX_V0`]）。
pub fn sign(kp: &Ed25519KeyPair, payload: &LicensePayload, prefix: &str) -> String {
    // 单一序列化路径：验签方按原始字节比对，任何「手工拼 JSON」都会导致字节不一致
    let json = serde_json::to_vec(payload).expect("payload 序列化不会失败（字段仅 String/i64/Option<i64>）");
    let sig = kp.sign(&json);
    format!(
        "{prefix}.{}.{}",
        URL_SAFE_NO_PAD.encode(&json),
        URL_SAFE_NO_PAD.encode(sig.as_ref())
    )
}

/// 密钥对 → 公钥 b64url（`keygen` 与三端内置公钥的取值口径）。
pub fn public_key_b64(kp: &Ed25519KeyPair) -> String {
    use ring::signature::KeyPair as _;
    URL_SAFE_NO_PAD.encode(kp.public_key().as_ref())
}

/// 拆码：三段校验 + 双前缀接受 + 两段 base64url 解码。
///
/// 返回 `(前缀, payload 原始字节, 签名原始字节)`。错误文案按「人能看懂」分层：
/// 空 / 段数 / 前缀 / base64 各不相同，便于 UI 直接展示。
pub fn parse(code: &str) -> Result<(String, Vec<u8>, Vec<u8>), String> {
    let trimmed = code.trim();
    if trimmed.is_empty() {
        return Err("激活码为空".into());
    }
    let parts: Vec<&str> = trimmed.split('.').collect();
    if parts.len() != 3 {
        return Err(format!(
            "激活码格式不对：应为 `{PREFIX_V1}.<payload>.<signature>` 三段，实际 {} 段",
            parts.len()
        ));
    }
    let prefix = parts[0];
    if !ACCEPTED_PREFIXES.contains(&prefix) {
        return Err(format!(
            "激活码前缀不是 {PREFIX_V1}（旧版 {PREFIX_V0} 码仍可激活）；收到 `{prefix}`，可能来自其他产品",
        ));
    }
    let payload_bytes = URL_SAFE_NO_PAD
        .decode(parts[1].as_bytes())
        .map_err(|e| format!("payload 段 base64url 非法: {e}"))?;
    let sig = URL_SAFE_NO_PAD
        .decode(parts[2].as_bytes())
        .map_err(|e| format!("签名段 base64url 非法: {e}"))?;
    Ok((prefix.to_string(), payload_bytes, sig))
}

/// 用指定公钥验签并解析 payload（**含档位白名单**；不含过期判断，见 [`is_expired`]）。
pub fn verify_with_key(code: &str, pubkey_b64: &str) -> Result<LicensePayload, String> {
    let (_prefix, payload_bytes, sig) = parse(code)?;

    let key = URL_SAFE_NO_PAD
        .decode(pubkey_b64.trim().as_bytes())
        .map_err(|e| format!("内置公钥 base64url 非法: {e}"))?;
    if key.len() != 32 {
        return Err(format!("内置公钥长度应为 32 字节，实际 {}", key.len()));
    }

    UnparsedPublicKey::new(&ED25519, &key)
        .verify(&payload_bytes, &sig)
        .map_err(|e| format!("签名校验失败（激活码可能被篡改，或不是本产品的码）: {e}"))?;

    let payload: LicensePayload = serde_json::from_slice(&payload_bytes)
        .map_err(|e| format!("payload 不是合法 JSON: {e}"))?;

    if !ACCEPTED_TIERS.contains(&payload.tier.as_str()) {
        return Err(format!(
            "激活码档位是 `{}`，本版只认 `vip`（旧版 `pro` 码仍可激活）",
            payload.tier
        ));
    }
    Ok(payload)
}

// ---------------------------------------------------------------- 上限 / 过期

/// 可用账户上限：VIP 生效 → -1（不限），否则免费档上限（不变量在 core，见方案 §3.6）。
pub fn account_limit(is_vip: bool, free_limit: i64) -> i64 {
    if is_vip {
        -1
    } else {
        free_limit
    }
}

/// 当前 unix 秒（时钟注入留给上层测试，本 crate 只提供生产默认值）。
pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// 是否已过期。`expires_at = None`（永久）恒为 false；边界口径沿用原实现 `now > exp`。
pub fn is_expired(payload: &LicensePayload, now_unix: i64) -> bool {
    matches!(payload.expires_at, Some(exp) if now_unix > exp)
}

// ---------------------------------------------------------------- 测试

#[cfg(test)]
mod tests {
    use super::*;

    /// 生成一对测试密钥，返回 (公钥 b64url, 私钥对)
    fn keypair() -> (String, Ed25519KeyPair) {
        let rng = ring::rand::SystemRandom::new();
        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng).expect("生成测试密钥");
        let kp = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).expect("解析测试密钥");
        (public_key_b64(&kp), kp)
    }

    fn sample(expires: Option<i64>) -> LicensePayload {
        LicensePayload {
            email: "buyer@example.com".into(),
            tier: "vip".into(),
            issued_at: 1_767_000_000,
            expires_at: expires,
        }
    }

    // ── 原有 8 类场景（语义保留，前缀/档位按 VIP 口径更新）──────────────────

    #[test]
    fn valid_license_is_accepted() {
        let (pk, kp) = keypair();
        let p = sample(None);
        let code = sign(&kp, &p, PREFIX_V1);
        let got = verify_with_key(&code, &pk).expect("有效码应验签通过");
        assert_eq!(got, p);
        assert_eq!(got.email, "buyer@example.com");
        assert!(!is_expired(&got, now_unix()), "永久码不应过期");
    }

    #[test]
    fn tampered_payload_is_rejected() {
        let (pk, kp) = keypair();
        let code = sign(&kp, &sample(None), PREFIX_V1);
        let parts: Vec<&str> = code.split('.').collect();
        let mut forged_payload = sample(None);
        forged_payload.email = "attacker@example.com".into();
        let forged = format!(
            "{}.{}.{}",
            parts[0],
            URL_SAFE_NO_PAD.encode(serde_json::to_vec(&forged_payload).unwrap()),
            parts[2]
        );
        let err = verify_with_key(&forged, &pk).expect_err("篡改后必须失败");
        assert!(err.contains("签名校验失败"), "{err}");
    }

    #[test]
    fn wrong_public_key_is_rejected() {
        let (_pk1, kp1) = keypair();
        let (pk2, _kp2) = keypair();
        let code = sign(&kp1, &sample(None), PREFIX_V1);
        let err = verify_with_key(&code, &pk2).expect_err("换一把公钥必须失败");
        assert!(err.contains("签名校验失败"), "{err}");
    }

    #[test]
    fn expired_license_is_expired() {
        let (_pk, _kp) = keypair();
        // 2001-01-01 就过期了
        let p = sample(Some(978_307_200));
        assert!(is_expired(&p, 1_767_000_000), "应判定为已过期");
        // 过期前一秒仍有效
        assert!(!is_expired(&p, 978_307_200));
    }

    #[test]
    fn future_expiry_is_valid() {
        let (pk, kp) = keypair();
        let p = sample(Some(4_102_444_800)); // 2100 年
        let got = verify_with_key(&sign(&kp, &p, PREFIX_V1), &pk).expect("未来到期应通过");
        assert!(!is_expired(&got, now_unix()));
    }

    #[test]
    fn wrong_tier_is_rejected() {
        let (pk, kp) = keypair();
        let mut p = sample(None);
        p.tier = "enterprise".into();
        let err = verify_with_key(&sign(&kp, &p, PREFIX_V1), &pk).expect_err("未白名单档位必须拒绝");
        assert!(err.contains("enterprise"), "{err}");
    }

    #[test]
    fn malformed_codes_are_rejected_with_reason() {
        for (code, hint) in [
            ("", "为空"),
            ("NOTACODE", "三段"),
            ("JMAILPRO1.abc", "三段"),
            ("WRONGPREFIX.abc.def", "前缀"),
            ("JMAILPRO1.!!!.!!!", "base64"),
        ] {
            let err = parse(code).expect_err(&format!("应拒绝 {code:?}"));
            assert!(err.contains(hint), "文案应含 {hint:?}，实际: {err}");
        }
    }

    #[test]
    fn account_limit_reflects_vip() {
        assert_eq!(account_limit(false, 5), 5);
        assert_eq!(account_limit(true, 5), -1);
    }

    // ── 新增（方案 §9.2 要求 + 本次 crate 抽取的边界）──────────────────────

    /// ① 旧前缀 `JMAILPRO1` 码仍能验签通过（改名不能让存量用户手里的码失效）
    #[test]
    fn legacy_prefix_v0_still_verifies() {
        let (pk, kp) = keypair();
        let p = sample(None);
        let code = sign(&kp, &p, PREFIX_V0);
        assert!(code.starts_with("JMAILPRO1."), "旧前缀码：{code}");
        let got = verify_with_key(&code, &pk).expect("旧前缀必须继续接受");
        assert_eq!(got, p);
    }

    /// ② 历史档位 `tier="pro"` 仍被接受（与旧前缀独立：新前缀 + pro 档也要能过）
    #[test]
    fn tier_pro_still_accepted() {
        let (pk, kp) = keypair();
        let mut p = sample(None);
        p.tier = "pro".into();
        let got = verify_with_key(&sign(&kp, &p, PREFIX_V1), &pk).expect("pro 档仍应接受");
        assert_eq!(got.tier, "pro");
    }

    /// ③ `tier="enterprise"` 被拒，且文案给出「本版只认 vip」的指引
    #[test]
    fn tier_enterprise_rejected() {
        assert!(!ACCEPTED_TIERS.contains(&"enterprise"));
        let (pk, kp) = keypair();
        let mut p = sample(None);
        p.tier = "enterprise".into();
        let err = verify_with_key(&sign(&kp, &p, PREFIX_V1), &pk).expect_err("enterprise 必须拒绝");
        assert!(err.contains("本版只认 `vip`"), "{err}");
    }

    /// 前缀错误文案必须提示「旧版 JMAILPRO1 码仍可激活」，否则用户会以为手里的码废了
    #[test]
    fn prefix_error_mentions_legacy_code() {
        let err = parse("OTHERPRODUCT.a.b").expect_err("陌生前缀应拒绝");
        assert!(err.contains("旧版 JMAILPRO1 码仍可激活"), "{err}");
        assert!(err.contains(PREFIX_V1), "{err}");
    }

    /// 签名对象是 payload 的 serde_json 字节：签名 → 解析 → 重签必须逐字节相同
    /// （防「手工拼 JSON」回归）
    #[test]
    fn sign_parse_roundtrip_is_byte_stable() {
        let (pk, kp) = keypair();
        let p = sample(Some(1_828_828_800));
        let code = sign(&kp, &p, PREFIX_V1);
        let (prefix, bytes, _sig) = parse(&code).expect("parse");
        assert_eq!(prefix, PREFIX_V1);
        assert_eq!(bytes, serde_json::to_vec(&p).expect("to_vec"));
        // 同一 payload 两次签名，payload 段必须一致（Ed25519 是确定性签名）
        assert_eq!(sign(&kp, &p, PREFIX_V1), code);
        assert_eq!(verify_with_key(&code, &pk).expect("verify"), p);
    }

    /// 公钥长度/编码非法时要说清是「公钥」问题，不是「码」问题
    #[test]
    fn bad_public_key_reports_key_problem() {
        let (_pk, kp) = keypair();
        let code = sign(&kp, &sample(None), PREFIX_V1);
        let err = verify_with_key(&code, "AAAA").expect_err("长度不对应报公钥问题");
        assert!(err.contains("32 字节"), "{err}");
        let err = verify_with_key(&code, "!!!").expect_err("编码不对应报公钥问题");
        assert!(err.contains("公钥 base64url 非法"), "{err}");
    }
}
