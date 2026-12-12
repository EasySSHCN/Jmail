//! VIP 会员许可码的**门面薄壳**（2026-12-13 由 `pro.rs` 改名，方案 §9.1/§9.2）。
//!
//! 实现（签名 / 拆码 / 验签 / 双前缀 / 档位白名单 / 账户上限）已抽到 `jmail-license`
//! crate（唯一实现，签发器 CLI 与三端共用）。本文件只保留 FFI 面需要的东西：
//!
//! 1. 内置产品公钥常量（当前是占位符，等生产公钥替换）；
//! 2. `uniffi::Record` DTO —— **字段集/字段顺序/文档注释一律不可改动**：
//!    Android Kotlin 绑定（`core/bindings/android/…/jmail_api.kt`）按字段构造，
//!    且 uniffi 把字段名与文档注释一起算进接口校验和，改了会造成运行期 checksum 不匹配；
//! 3. 过期判定与「到期 2027-12-15」（UTC+8）人话文案；
//! 4. 历史路径兼容：`lib.rs` 里 `pub use vip as pro;`，`jmail_api::pro::*` 继续可用。
//!
//! 注释口径：本文件对外的档位/前缀已经是 `vip`/`JMAILVIP1`，历史 `pro`/`JMAILPRO1`
//! 继续接受（不接受就会让存量用户手里的码失效）。

use serde::{Deserialize, Serialize};

/// 内置产品公钥（base64url，32 字节 Ed25519 公钥）。
///
/// **这是产品公钥**。私钥不在仓库里，由发码方持有（方案 §7.1 的保管验收项）。
/// 生产公钥已于 2026-12-13 冻结并回填（指纹前 16 hex `98a9dd57d48d2514`，
/// 归档副本见 `VIP/keys/FINGERPRINT.txt`）；轮换流程见方案 §3.8/§9.3。
/// **任何构建若此值含 `PLACEHOLDER`，`verify_license` 会 fail-closed** —— 发布门禁 G1 会拦住。
pub const PRODUCT_VIP_PUBLIC_KEY_B64: &str = "TT63AKFtVfTLmsXuGdn7JDguLUc2A_KFX5Qem0DWHdk";

/// 兼容别名（Pro 时代的常量名，历史引用点继续可编译）。
pub const PRODUCT_PUBLIC_KEY_B64: &str = PRODUCT_VIP_PUBLIC_KEY_B64;

// 实现侧常量与函数原样透出，三端/签发器只需认 `jmail_license` 一套口径。
pub use jmail_license::{
    account_limit, is_expired, now_unix, parse, public_key_b64, sign, verify_with_key,
    Ed25519KeyPair, ACCEPTED_PREFIXES, ACCEPTED_TIERS, PREFIX_V0, PREFIX_V1,
};

/// 许可 payload（FFI 面 DTO）。
///
/// 与 `jmail_license::LicensePayload` **字段集、字段顺序、类型逐字相同**（见 `From` 两个方向
/// 的转换与 `payload_mirror_matches_core_encoding` 单测）；差别只有本结构多了 `uniffi::Record`。
// 档位说明：当前生产档位是 `vip`，历史 `pro` 继续接受（白名单在 jmail-license）。
// 字段文档注释属 uniffi 接口校验和的一部分，故此处保持原文不动。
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

// ---------------------------------------------------------------- DTO 桥接

impl From<jmail_license::LicensePayload> for LicensePayload {
    fn from(p: jmail_license::LicensePayload) -> Self {
        Self {
            email: p.email,
            tier: p.tier,
            issued_at: p.issued_at,
            expires_at: p.expires_at,
        }
    }
}

impl From<LicensePayload> for jmail_license::LicensePayload {
    fn from(p: LicensePayload) -> Self {
        Self {
            email: p.email,
            tier: p.tier,
            issued_at: p.issued_at,
            expires_at: p.expires_at,
        }
    }
}

// ---------------------------------------------------------------- 民用历换算

/// unix 秒 → **UTC+8** 的 `YYYY-MM-DD`。
///
/// 只为「到期 2027-12-15」一处文案服务，因此不引入 chrono/time（方案明确不加依赖）：
/// 用 Howard Hinnant 的 `civil_from_days` 标准算法，约 15 行，含闰年与世纪规则。
pub fn format_expiry_date(unix_secs: i64) -> String {
    let local_days = unix_secs.saturating_add(8 * 3600).div_euclid(86_400);
    let (y, m, d) = civil_from_days(local_days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// 自 1970-01-01 起的天数 → 民用历 (年, 月, 日)。
///
/// 算法出处：H. Hinnant, "chrono-Compatible Low-Level Date Algorithms"（`civil_from_days`）。
/// 用 `div_euclid` / `rem_euclid` 统一处理 1970 以前的负数天，避免 C 版的向下取整分支。
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as i64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]，3 月为 0
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32; // [1, 12]
    (y + i64::from(m <= 2), m, d)
}

// ---------------------------------------------------------------- 公开 API

/// 校验激活码（不落盘；`public_key_b64` 传空串则用内置 [`PRODUCT_VIP_PUBLIC_KEY_B64`]）。
///
/// 分层顺序刻意保持：空 → 段数 → 前缀 → base64（`jmail_license::parse`）→ 占位公钥 →
/// 验签 → payload → 档位 → 过期。这样「码写错了」与「本构建没有公钥」不会被混为一谈。
pub fn verify_license(code: &str, public_key_b64: &str) -> LicenseVerifyResult {
    let fail = |msg: String| LicenseVerifyResult {
        valid: false,
        payload: None,
        message: msg,
        expired: false,
    };

    // ① 纯格式层（含空码判断）：文案由 jmail-license 统一给出
    if let Err(e) = parse(code) {
        return fail(e);
    }

    let key_b64 = if public_key_b64.trim().is_empty() {
        PRODUCT_VIP_PUBLIC_KEY_B64
    } else {
        public_key_b64
    };

    // ② 未替换占位公钥时给明确提示，而不是让人以为"码错了"
    if key_b64.contains("PLACEHOLDER") {
        return fail("本构建未内置产品公钥（开发占位），无法验签；正式版会带真实公钥".into());
    }

    // ③ 验签 + payload + 档位白名单
    let payload = match verify_with_key(code, key_b64) {
        Ok(p) => p,
        Err(e) => return fail(e),
    };

    // ④ 过期判断（裸 unix 秒必须转成人话日期，方案 §9.2）
    let now = now_unix();
    if is_expired(&payload, now) {
        let exp = payload.expires_at.unwrap_or(now);
        return LicenseVerifyResult {
            valid: false,
            payload: Some(LicensePayload::from(payload)),
            message: format!("激活码已于 {} 过期（VIP 权益已失效）", format_expiry_date(exp)),
            expired: true,
        };
    }

    let msg = match payload.expires_at {
        Some(exp) => format!(
            "VIP 已激活（{}，到期 {}）",
            payload.email,
            format_expiry_date(exp)
        ),
        None => format!("VIP 已激活（{}，永久）", payload.email),
    };
    LicenseVerifyResult {
        valid: true,
        payload: Some(LicensePayload::from(payload)),
        message: msg,
        expired: false,
    }
}

// ---------------------------------------------------------------- 测试

#[cfg(test)]
mod tests {
    use super::*;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine as _;

    fn keypair() -> (String, Ed25519KeyPair) {
        let rng = ring::rand::SystemRandom::new();
        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng).expect("生成测试密钥");
        let kp = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).expect("解析测试密钥");
        (public_key_b64(&kp), kp)
    }

    fn code_with(kp: &Ed25519KeyPair, tier: &str, expires: Option<i64>) -> String {
        let p = jmail_license::LicensePayload {
            email: "buyer@example.com".into(),
            tier: tier.into(),
            issued_at: 1_767_000_000,
            expires_at: expires,
        };
        sign(kp, &p, PREFIX_V1)
    }

    // ── ① 到期日格式化（UTC+8，含闰年）────────────────────────────────

    #[test]
    fn expiry_date_formats_utc8_calendar() {
        // 2027-12-15T00:00:00Z（方案 §9.2 的示例日期）
        assert_eq!(format_expiry_date(1_828_828_800), "2027-12-15");
        // 闰日：2028-02-29T12:00:00Z（21243 天 * 86400 + 43200）
        assert_eq!(format_expiry_date(1_835_438_400), "2028-02-29");
        // 上一个闰日：2024-02-29T00:00:00Z
        assert_eq!(format_expiry_date(1_709_164_800), "2024-02-29");
        // 非闰年的 2 月 28 日（2027-02-28T00:00:00Z）
        assert_eq!(format_expiry_date(1_803_772_800), "2027-02-28");
        // 纪元起点：1970-01-01T00:00:00Z → UTC+8 仍是 1970-01-01
        assert_eq!(format_expiry_date(0), "1970-01-01");
    }

    #[test]
    fn expiry_date_uses_utc8_boundary() {
        // UTC+8 的日界在 UTC 16:00：2024-02-29T16:00:00Z 起算次日
        assert_eq!(format_expiry_date(1_709_222_400), "2024-03-01");
        // 前一秒仍是 UTC+8 的 2024-02-29（偏移方向没写反）
        assert_eq!(format_expiry_date(1_709_222_399), "2024-02-29");
        // 2024-03-01T00:00:00Z 在 UTC+8 已经是 08:00，日期不变
        assert_eq!(format_expiry_date(1_709_251_200), "2024-03-01");
    }

    // ── ② 占位公钥分支（文案必须保留）────────────────────────────────

    #[test]
    fn placeholder_key_gives_specific_hint() {
        // 2026-12-13：生产公钥已回填，内置常量为真实公钥，
        // 因此这里**显式注入**占位串来验证该分支 —— 不要依赖"内置值恰好是占位符"这个前提。
        let (_pk, kp) = keypair();
        let r = verify_license(
            &code_with(&kp, "vip", None),
            "PLACEHOLDER_REPLACE_WITH_REAL_PUBLIC_KEY",
        );
        assert!(!r.valid);
        assert!(
            r.message.contains("未内置产品公钥"),
            "占位公钥应给专门提示: {}",
            r.message
        );
    }

    #[test]
    fn built_in_public_key_is_real_not_placeholder() {
        // 发布门禁的运行时孪生断言：内置公钥一旦退回占位符，这里立刻红
        assert!(
            !PRODUCT_VIP_PUBLIC_KEY_B64.contains("PLACEHOLDER"),
            "内置公钥仍是占位符，任何码都验不过"
        );
        // 32 字节 Ed25519 公钥的 base64url-no-pad 编码长度恒为 43
        assert_eq!(
            PRODUCT_VIP_PUBLIC_KEY_B64.len(),
            43,
            "公钥长度应为 43 字符（base64url-no-pad / 32 字节）"
        );
    }

    #[test]
    fn malformed_code_is_reported_before_key_problem() {
        // 格式错 → 报格式；不要把「码写错了」说成「没有公钥」
        for (code, hint) in [
            ("", "为空"),
            ("NOTACODE", "三段"),
            ("WRONGPREFIX.abc.def", "前缀"),
            ("JMAILPRO1.!!!.!!!", "base64"),
        ] {
            let r = verify_license(code, "");
            assert!(!r.valid, "应拒绝 {code:?}");
            assert!(r.message.contains(hint), "{code:?} 文案应含 {hint:?}: {}", r.message);
            assert!(!r.message.contains("未内置产品公钥"), "{code:?} 不应报公钥问题");
        }
    }

    // ── ③ 有效 / 过期 / 旧前缀（注入测试公钥，绕开占位符）─────────────

    #[test]
    fn valid_code_reports_formatted_expiry() {
        let (pk, kp) = keypair();
        // 到期 = 2027-12-15T00:00:00Z（未来，永久有效期内）
        let r = verify_license(&code_with(&kp, "vip", Some(1_828_828_800)), &pk);
        assert!(r.valid, "{}", r.message);
        assert!(!r.expired);
        assert!(r.message.contains("到期 2027-12-15"), "{}", r.message);
        assert_eq!(r.payload.as_ref().unwrap().email, "buyer@example.com");
    }

    #[test]
    fn valid_permanent_code_says_yongjiu() {
        let (pk, kp) = keypair();
        let r = verify_license(&code_with(&kp, "vip", None), &pk);
        assert!(r.valid, "{}", r.message);
        assert!(r.message.contains("永久"), "{}", r.message);
    }

    #[test]
    fn expired_code_reports_formatted_date_and_keeps_payload() {
        let (pk, kp) = keypair();
        // 2001-01-01T00:00:00Z（早已过期）
        let r = verify_license(&code_with(&kp, "vip", Some(978_307_200)), &pk);
        assert!(!r.valid);
        assert!(r.expired, "应置 expired=true 便于 UI 区分");
        assert!(r.payload.is_some(), "过期时 payload 仍应解析出来供展示");
        assert!(r.message.contains("过期"), "{}", r.message);
        assert!(r.message.contains("2001-01-01"), "裸 unix 必须格式化: {}", r.message);
    }

    #[test]
    fn legacy_v0_prefix_and_pro_tier_still_activate() {
        let (pk, kp) = keypair();
        let p = jmail_license::LicensePayload {
            email: "old@example.com".into(),
            tier: "pro".into(),
            issued_at: 1_767_000_000,
            expires_at: None,
        };
        // 旧前缀 + 旧档位：改名后背书的存量码必须继续生效
        let r = verify_license(&sign(&kp, &p, PREFIX_V0), &pk);
        assert!(r.valid, "旧码必须仍可激活: {}", r.message);
        assert_eq!(r.payload.unwrap().tier, "pro");
    }

    #[test]
    fn enterprise_tier_is_rejected_via_ffi_shell() {
        let (pk, kp) = keypair();
        let r = verify_license(&code_with(&kp, "enterprise", None), &pk);
        assert!(!r.valid);
        assert!(r.message.contains("enterprise"), "{}", r.message);
    }

    // ── ④ DTO 镜像（字段顺序 = 签名对象顺序，必须逐字对齐）───────────

    #[test]
    fn payload_mirror_matches_core_encoding() {
        let ffi = LicensePayload {
            email: "buyer@example.com".into(),
            tier: "vip".into(),
            issued_at: 1_767_000_000,
            expires_at: Some(1_828_828_800),
        };
        let core: jmail_license::LicensePayload = ffi.clone().into();
        // JSON 字节相等 ⇒ 字段集与顺序完全一致（否则验签的原始字节会漂移）
        assert_eq!(
            serde_json::to_vec(&ffi).unwrap(),
            serde_json::to_vec(&core).unwrap()
        );
        // 反向转换也不能丢字段
        let back: LicensePayload = core.into();
        assert_eq!(back, ffi);
    }

    #[test]
    fn account_limit_forwards_to_core() {
        assert_eq!(account_limit(false, 5), 5);
        assert_eq!(account_limit(true, 5), -1);
        // 转发测试：经本壳调用与直接调用必须同一结果
        assert_eq!(account_limit(true, 5), jmail_license::account_limit(true, 5));
        // 编解码常量也走同一实现（防两处各写一份）
        assert_eq!(PREFIX_V1, jmail_license::PREFIX_V1);
        assert_eq!(
            URL_SAFE_NO_PAD.decode(public_key_b64(&keypair().1)).map(|v| v.len()).unwrap(),
            32
        );
    }
}
