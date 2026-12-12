//! Pro 激活码（离线验签）——2026-12-12。
//!
//! ## 为什么是离线验签而不是服务端校验
//!
//! 方案里 Pro 项写的是「①激活码校验服务端 ②UI 面」。走服务端意味着：要运维一个校验接口、
//! 要处理用户离线时怎么办、还要防重放。对一个桌面/移动邮件客户端来说，这些都是负担。
//!
//! 更合适的形态是**离线签名许可**（与 Sublime / Beyond Compare 一类工具同路）：
//!   - 发码方用**私钥**签一段 payload
//!   - App 内置**公钥**，本地验签
//!   - 无需联网、无需服务端、无法伪造（没有私钥签不出）
//!
//! 代价：**无法远程吊销**（除非内置吊销名单）。对本产品可接受——Pro 只是解除 5 账户上限。
//!
//! ## 码格式
//!
//! ```text
//! JMAILPRO1.<payload_b64url>.<signature_b64url>
//! ```
//! - payload：UTF-8 JSON `{"email":...,"tier":"pro","issued_at":<unix>,"expires_at":<unix|null>}`
//! - signature：Ed25519(私钥, payload 的原始字节)，base64url no-pad
//!
//! 用**原始 payload 字节**签名（不是 base64 后的字符串），避免编码歧义。

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use ring::signature::{UnparsedPublicKey, ED25519};
use serde::{Deserialize, Serialize};

use crate::JmailError;

/// 码前缀（版本化，未来换算法时可区分）。
pub const LICENSE_PREFIX: &str = "JMAILPRO1";

/// 内置公钥（base64url，32 字节 Ed25519 公钥）。
///
/// **这是产品公钥**。私钥不在仓库里，由发码方持有。
/// 当前值是 2026-12-12 为本地开发生成的一对测试密钥中的公钥；
/// 正式发售前需要替换为真实公钥（并妥善保管私钥）。
pub const PRODUCT_PUBLIC_KEY_B64: &str = "PLACEHOLDER_REPLACE_WITH_REAL_PUBLIC_KEY";

/// 许可 payload。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, uniffi::Record)]
pub struct LicensePayload {
    /// 授权邮箱（用于展示与绑定意识；本实现不做硬绑定）
    pub email: String,
    /// 档位，目前只有 "pro"
    pub tier: String,
    /// 签发时间（unix 秒）
    pub issued_at: i64,
    /// 到期时间（unix 秒）；None = 永久
    pub expires_at: Option<i64>,
}

/// 验签结果。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, uniffi::Record)]
pub struct LicenseVerifyResult {
    /// 是否有效
    pub valid: bool,
    /// 解析出的 payload（验签失败时为 None）
    pub payload: Option<LicensePayload>,
    /// 人可读的说明（成功或失败原因）
    pub message: String,
    /// 是否已过期（valid=false 时也给出这一项，便于 UI 区分"码错了"与"码过期了"）
    pub expired: bool,
}

// ---------------------------------------------------------------- 内部

fn b64_decode(s: &str) -> Result<Vec<u8>, JmailError> {
    URL_SAFE_NO_PAD
        .decode(s.as_bytes())
        .map_err(|e| JmailError::Config(format!("激活码含非法 base64url: {e}")))
}

// ---------------------------------------------------------------- 公开 API

/// 校验激活码。
///
/// `public_key_b64` 传空串则使用内置 `PRODUCT_PUBLIC_KEY_B64`（便于测试注入）。
pub fn verify_license(code: &str, public_key_b64: &str) -> LicenseVerifyResult {
    let fail = |msg: String| LicenseVerifyResult {
        valid: false,
        payload: None,
        message: msg,
        expired: false,
    };

    let trimmed = code.trim();
    if trimmed.is_empty() {
        return fail("激活码为空".into());
    }

    let parts: Vec<&str> = trimmed.split('.').collect();
    if parts.len() != 3 {
        return fail(format!(
            "激活码格式不对：应为 `JMAILPRO1.<payload>.<signature>` 三段，实际 {} 段",
            parts.len()
        ));
    }
    if parts[0] != LICENSE_PREFIX {
        return fail(format!(
            "激活码前缀不是 {LICENSE_PREFIX}（可能来自其他产品或旧版本）"
        ));
    }

    let payload_bytes = match b64_decode(parts[1]) {
        Ok(b) => b,
        Err(e) => return fail(format!("{e}")),
    };
    let sig = match b64_decode(parts[2]) {
        Ok(b) => b,
        Err(e) => return fail(format!("{e}")),
    };

    let key_b64 = if public_key_b64.trim().is_empty() {
        PRODUCT_PUBLIC_KEY_B64
    } else {
        public_key_b64
    };

    // 未替换占位公钥时给明确提示，而不是让人以为"码错了"
    if key_b64.contains("PLACEHOLDER") {
        return fail(
            "本构建未内置产品公钥（开发占位），无法验签；正式版会带真实公钥".into(),
        );
    }

    let key_bytes = match b64_decode(key_b64) {
        Ok(b) => b,
        Err(e) => return fail(format!("内置公钥格式错误: {e}")),
    };
    if key_bytes.len() != 32 {
        return fail(format!(
            "内置公钥长度应为 32 字节，实际 {}",
            key_bytes.len()
        ));
    }

    // 验签
    let verifier = UnparsedPublicKey::new(&ED25519, &key_bytes);
    if let Err(e) = verifier.verify(&payload_bytes, &sig) {
        return fail(format!(
            "签名校验失败（激活码可能被篡改，或不是本产品的码）: {e}"
        ));
    }

    // 解析 payload
    let payload: LicensePayload = match serde_json::from_slice(&payload_bytes) {
        Ok(p) => p,
        Err(e) => return fail(format!("payload 不是合法 JSON: {e}")),
    };

    if payload.tier != "pro" {
        return fail(format!(
            "激活码档位是 `{}`，本版只认 `pro`",
            payload.tier
        ));
    }

    // 过期判断
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    if let Some(exp) = payload.expires_at {
        if now > exp {
            return LicenseVerifyResult {
                valid: false,
                payload: Some(payload.clone()),
                message: format!("激活码已于 {} 过期", exp),
                expired: true,
            };
        }
    }

    let msg = match payload.expires_at {
        Some(exp) => format!("Pro 已激活（{}，到期 {}）", payload.email, exp),
        None => format!("Pro 已激活（{}，永久）", payload.email),
    };
    LicenseVerifyResult {
        valid: true,
        payload: Some(payload),
        message: msg,
        expired: false,
    }
}

/// 可用账户上限：Pro 激活后返回 -1（表示不限），否则返回免费档上限。
pub fn account_limit(is_pro: bool, free_limit: i64) -> i64 {
    if is_pro {
        -1
    } else {
        free_limit
    }
}

// ---------------------------------------------------------------- 测试

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    /// 生成一对测试密钥，返回 (公钥 b64, 签名函数)
    fn keypair() -> (String, Ed25519KeyPair) {
        let rng = ring::rand::SystemRandom::new();
        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng).expect("生成密钥");
        let kp = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).expect("解析密钥");
        let pub_b64 = URL_SAFE_NO_PAD.encode(kp.public_key().as_ref());
        (pub_b64, kp)
    }

    fn make_code(kp: &Ed25519KeyPair, payload: &LicensePayload) -> String {
        let json = serde_json::to_vec(payload).expect("序列化");
        let sig = kp.sign(&json);
        format!(
            "{}.{}.{}",
            LICENSE_PREFIX,
            URL_SAFE_NO_PAD.encode(&json),
            URL_SAFE_NO_PAD.encode(sig.as_ref())
        )
    }

    fn sample(expires: Option<i64>) -> LicensePayload {
        LicensePayload {
            email: "buyer@example.com".into(),
            tier: "pro".into(),
            issued_at: 1_767_000_000,
            expires_at: expires,
        }
    }

    #[test]
    fn valid_license_is_accepted() {
        let (pk, kp) = keypair();
        let code = make_code(&kp, &sample(None));
        let r = verify_license(&code, &pk);
        assert!(r.valid, "应验签通过: {}", r.message);
        assert!(!r.expired);
        assert_eq!(r.payload.as_ref().unwrap().email, "buyer@example.com");
        assert!(r.message.contains("永久"));
    }

    #[test]
    fn tampered_payload_is_rejected() {
        let (pk, kp) = keypair();
        let mut p = sample(None);
        let code = make_code(&kp, &p);
        // 篡改 payload 段
        let parts: Vec<&str> = code.split('.').collect();
        p.email = "attacker@example.com".into();
        let forged_payload = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&p).unwrap());
        let forged = format!("{}.{}.{}", parts[0], forged_payload, parts[2]);
        let r = verify_license(&forged, &pk);
        assert!(!r.valid, "篡改后必须失败");
        assert!(r.message.contains("签名校验失败"), "{}", r.message);
    }

    #[test]
    fn wrong_public_key_is_rejected() {
        let (_pk1, kp1) = keypair();
        let (pk2, _kp2) = keypair();
        let code = make_code(&kp1, &sample(None));
        let r = verify_license(&code, &pk2);
        assert!(!r.valid, "用另一把公钥必须失败");
    }

    #[test]
    fn expired_license_reports_expired_flag() {
        let (pk, kp) = keypair();
        // 2001 年就过期了
        let code = make_code(&kp, &sample(Some(978_307_200)));
        let r = verify_license(&code, &pk);
        assert!(!r.valid);
        assert!(r.expired, "应置 expired=true 便于 UI 区分");
        assert!(r.payload.is_some(), "过期时 payload 仍应解析出来供展示");
        assert!(r.message.contains("过期"));
    }

    #[test]
    fn future_expiry_is_valid() {
        let (pk, kp) = keypair();
        let code = make_code(&kp, &sample(Some(4_102_444_800))); // 2100 年
        let r = verify_license(&code, &pk);
        assert!(r.valid, "{}", r.message);
        assert!(!r.expired);
    }

    #[test]
    fn wrong_tier_is_rejected() {
        let (pk, kp) = keypair();
        let mut p = sample(None);
        p.tier = "enterprise".into();
        let code = make_code(&kp, &p);
        let r = verify_license(&code, &pk);
        assert!(!r.valid);
        assert!(r.message.contains("enterprise"));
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
            let r = verify_license(code, "");
            assert!(!r.valid, "应拒绝 {code:?}");
            assert!(
                r.message.contains(hint),
                "文案应含 {hint:?}，实际: {}",
                r.message
            );
        }
    }

    #[test]
    fn placeholder_key_gives_specific_hint() {
        // 内置公钥是占位符时，应明确提示"本构建未内置公钥"，而不是"码错了"
        let (_pk, kp) = keypair();
        let code = make_code(&kp, &sample(None));
        let r = verify_license(&code, "");
        assert!(!r.valid);
        assert!(
            r.message.contains("未内置产品公钥"),
            "占位公钥应给专门提示: {}",
            r.message
        );
    }

    #[test]
    fn account_limit_reflects_pro() {
        assert_eq!(account_limit(false, 5), 5);
        assert_eq!(account_limit(true, 5), -1);
    }
}
