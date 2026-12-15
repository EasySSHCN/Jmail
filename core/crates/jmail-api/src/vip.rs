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

// ---------------------------------------------------------------- 撤销清单（§11.5④）
//
// 三方职责（§11.1）：子级生成清单 → 父级站点托管 → **父级客户端消费**（在本文件收口）。
// 边界：网络拉取在壳侧（仅随更新检查触发，§11.3.1），core 只吃字节；本处不发请求、
// 不带设备/账号/码标识（§11.3.3），只存 16 hex 哈希前缀（§11.2 红线）。

use jmail_license::revoke::{MergeOutcome, RevokeEntry, RevokeListSnapshot};

/// 进程内撤销表（`Default` 空表 = NO_TABLE = 无撤销能力；绝不 fail-closed）。
///
/// 用 `OnceLock` 而非 `lazy_static`：core 不为一个静态量新增依赖。
static REVOKE_TABLE: std::sync::OnceLock<std::sync::RwLock<RevokeListSnapshot>> =
    std::sync::OnceLock::new();

fn revoke_table() -> &'static std::sync::RwLock<RevokeListSnapshot> {
    REVOKE_TABLE.get_or_init(|| std::sync::RwLock::new(RevokeListSnapshot::default()))
}

/// 读表快照；锁中毒按"无表"处理（可用性优先：中毒不得把已激活用户判成吊销）。
fn revoke_read() -> RevokeListSnapshot {
    match revoke_table().read() {
        Ok(g) => g.clone(),
        Err(_) => RevokeListSnapshot::default(),
    }
}

/// 撤销清单应用结果（给壳侧记脱敏日志/诊断用）：**只有原因码，不含清单内容与码本体**。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, uniffi::Record)]
pub struct RevokeApplyResult {
    /// 是否真的合并进本地表（`false` = 整份丢弃，保留旧表）。
    pub accepted: bool,
    /// 合并后的本地 `generation`（被拒时是旧值）。
    pub generation: i64,
    /// 合并后的本地条目数。
    pub entries: i64,
    /// 原因码（§11.4 输入分型）：`merged` / `unchanged` / `parse_fail` / `shape_fail` /
    /// `schema_unsupported` / `verify_fail` / `expired` / `rollback` / `bad_pubkey`。
    pub reason_code: String,
}

/// 把壳侧拉到的 `revoke.json` **原文字节**交给 core：解析 → schema → 验签 → 过期 →
/// `generation` 单调 → **只增不减合并**（§11.3.4/§11.3.5）。
///
/// - 任一闸门不过 → 返回 `accepted=false` + 原因码，**本地表逐项不变**（整份丢弃，不部分采用）；
/// - `404` / 网络失败由壳侧判（保留旧表即可），不进入本函数；
/// - `now_unix` 由壳侧注入（便于时钟漂移处置与测试）；
/// - `public_key_b64` 传空 = 内置产品公钥（**与许可码同一把钥匙**，不引入第二个信任根）。
pub fn apply_revoke_manifest(
    bytes: &[u8],
    now_unix: i64,
    public_key_b64: &str,
) -> RevokeApplyResult {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine as _;

    let key_b64 = if public_key_b64.trim().is_empty() {
        PRODUCT_VIP_PUBLIC_KEY_B64
    } else {
        public_key_b64.trim()
    };
    let key: [u8; 32] = match URL_SAFE_NO_PAD.decode(key_b64.as_bytes()) {
        Ok(k) if k.len() == 32 => {
            let mut pk = [0u8; 32];
            pk.copy_from_slice(&k);
            pk
        }
        _ => {
            let cur = revoke_read();
            return RevokeApplyResult {
                accepted: false,
                generation: cur.generation,
                entries: cur.len() as i64,
                reason_code: "bad_pubkey".into(),
            };
        }
    };

    let current = revoke_read();
    match jmail_license::revoke::verify_and_merge_canonical(bytes, now_unix, &key, &current) {
        Ok(MergeOutcome::Merged(next)) => {
            let (generation, entries) = (next.generation, next.len() as i64);
            if let Ok(mut w) = revoke_table().write() {
                *w = next;
            }
            RevokeApplyResult {
                accepted: true,
                generation,
                entries,
                reason_code: "merged".into(),
            }
        }
        Ok(MergeOutcome::Unchanged(s)) => RevokeApplyResult {
            accepted: false,
            generation: s.generation,
            entries: s.len() as i64,
            reason_code: "unchanged".into(),
        },
        Err(e) => RevokeApplyResult {
            accepted: false,
            generation: current.generation,
            entries: current.len() as i64,
            reason_code: e.reason_code().to_string(),
        },
    }
}

/// 当前本地撤销表快照（诊断/UI 展示用；只含哈希前缀与元数据）。
pub fn revoke_snapshot() -> RevokeListSnapshot {
    revoke_read()
}

/// 该码在 `now_unix` 时是否被吊销。**STALE 表（已过期）按空表处理**——空表/过期/损坏
/// 都不得把已激活用户判成无效（§11.3.7：撤销是最终一致，不是 fail-closed）。
pub fn revoke_entry_at(code: &str, now_unix: i64) -> Option<RevokeEntry> {
    revoke_read().is_revoked_at(code, now_unix).cloned()
}

/// 复位本地撤销表（测试/卸载/诊断用；生产主路径不调用）。
pub fn reset_revoke_table() {
    if let Ok(mut w) = revoke_table().write() {
        *w = RevokeListSnapshot::default();
    }
}

/// 清单里的 `reason` 是签名内容但仍是外部数据：去控制字符 + 截断后再进文案。
fn sanitize_reason(reason: &str) -> String {
    let s: String = reason.chars().filter(|c| !c.is_control()).take(40).collect();
    if s.trim().is_empty() {
        "未说明".into()
    } else {
        s
    }
}

/// 校验激活码（不落盘；`public_key_b64` 传空串则用内置 [`PRODUCT_VIP_PUBLIC_KEY_B64`]）。
///
/// 分层顺序刻意保持：空 → 段数 → 前缀 → base64（`jmail_license::parse`）→ 占位公钥 →
/// 验签 → payload → 档位 → **撤销查表** → 过期。这样「码写错了」「码被吊销」「本构建
/// 没有公钥」三者不会被混为一谈（§11.3.6 要求与"验签失败"区分开）。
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

    // ④ 撤销判定（§11.3.6）：**必须在验签通过之后**——否则"码写错了"会被误报成"码被吊销"，
    //    用户会被引到错误的解决路径。命中与"验签失败"用固定前缀区分，payload 仍带出。
    let now = now_unix();
    if let Some(hit) = revoke_entry_at(code, now) {
        return LicenseVerifyResult {
            valid: false,
            payload: Some(LicensePayload::from(payload)),
            message: format!(
                "{}该激活码已被吊销，请联系购买渠道（原因：{}）",
                jmail_license::revoke::REVOKED_MESSAGE_PREFIX,
                sanitize_reason(&hit.reason)
            ),
            // 关键：expired 必须 false —— 命中吊销 ≠ 过期（过期文案会把泄漏码用户引去"续费"）
            expired: false,
        };
    }

    // ⑤ 过期判断（裸 unix 秒必须转成人话日期，方案 §9.2）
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

    // ── ⑤ 撤销清单消费（§11.5④：拉取→验签→表→判定，MOCK 密钥）────────────
    //
    // 密钥口径：**MOCK 一次性 Ed25519 密钥，进程内现场生成**，非生产钥、非生产清单。

    use base64::engine::general_purpose::STANDARD;

    /// 造一份**可验签**的清单字节（正文按规范字节签，文件形态 = 正文 + signature 字段）
    fn manifest_bytes(kp: &Ed25519KeyPair, hash16: &str, generation: i64) -> Vec<u8> {
        let l = jmail_license::revoke::RevokeList {
            schema: jmail_license::revoke::SCHEMA_V1,
            generation,
            issued_at: "2026-12-13T00:00:00Z".into(),
            expires_at: "2099-01-01T00:00:00Z".into(),
            revoked: vec![jmail_license::revoke::RevokeEntry {
                code_sha256_16: hash16.into(),
                reason: "leaked".into(),
                at: "2026-12-12T23:00:00Z".into(),
            }],
            signature: String::new(),
        };
        let body = jmail_license::revoke::canonical_bytes(&l);
        let sig = kp.sign(&body);
        let text = String::from_utf8(body).expect("正文是 UTF-8");
        format!(
            "{},\"signature\":\"{}\"}}",
            &text[..text.len() - 1],
            STANDARD.encode(sig.as_ref())
        )
        .into_bytes()
    }

    /// 命中 → `valid=false` + `expired=false` + 文案以 `REVOKED:` 开头（与"验签失败"可区分）；
    /// 清单外码不受牵连；验签失败的清单整份丢弃且不动本地表（§11.3.4/§11.3.6）。
    #[test]
    fn revoke_matrix_hit_miss_and_verify_fail() {
        reset_revoke_table();
        let (pk, kp) = keypair();
        let revoked_code = code_with(&kp, "vip", None);
        let other_code = code_with(&kp, "vip", Some(1_828_828_800));
        let now = now_unix();

        // 1) 清单外码 + 空表 → 正常有效
        assert!(verify_license(&other_code, &pk).valid);

        // 2) 验签失败的清单：整份丢弃，本地表仍为空
        let bad = {
            let good0 = manifest_bytes(&kp, &jmail_license::revoke::code_hash16(&revoked_code), 1);
            let text = String::from_utf8(good0).expect("utf8");
            text.replacen("\"reason\":\"leaked\"", "\"reason\":\"leakeD\"", 1)
                .into_bytes()
        };
        let r = apply_revoke_manifest(&bad, now, &pk);
        assert!(!r.accepted, "验签失败不得合并");
        assert_eq!(r.reason_code, "verify_fail");
        assert_eq!(r.entries, 0, "本地表不得被半信半疑地写入");

        // 3) 合法清单 → 合并
        let good = manifest_bytes(&kp, &jmail_license::revoke::code_hash16(&revoked_code), 1);
        let r = apply_revoke_manifest(&good, now, &pk);
        assert!(r.accepted, "合法清单应合并：{}", r.reason_code);
        assert_eq!((r.reason_code.as_str(), r.generation, r.entries), ("merged", 1, 1));

        // 4) 命中：valid=false / expired=false / 文案 REVOKED: 前缀 / payload 仍带出
        let hit = verify_license(&revoked_code, &pk);
        assert!(!hit.valid, "命中撤销必须判无效");
        assert!(!hit.expired, "命中吊销 ≠ 过期（不得置 expired）");
        assert!(hit.message.starts_with("REVOKED:"), "文案须可机读区分: {}", hit.message);
        assert!(hit.message.contains("已被吊销"), "{}", hit.message);
        assert!(hit.message.contains("联系购买渠道"), "{}", hit.message);
        assert!(hit.payload.is_some(), "payload 仍应带出供 UI 显示原邮箱");

        // 5) 同表下的清单外码不受牵连
        assert!(verify_license(&other_code, &pk).valid, "撤销只影响该码");

        // 6) 回滚（更小 generation）→ 丢弃并给 rollback 原因码
        let rollback = manifest_bytes(&kp, &jmail_license::revoke::code_hash16(&other_code), 0);
        let r = apply_revoke_manifest(&rollback, now, &pk);
        assert!(!r.accepted);
        assert_eq!(r.reason_code, "rollback");
        assert_eq!(r.generation, 1, "本地 generation 不得倒退");
        assert!(verify_license(&other_code, &pk).valid, "回滚清单不得生效");

        reset_revoke_table();
    }

    /// 空表（NO_TABLE）绝不影响许可判定——离线优先，撤销不是 fail-closed（§11.3.7）
    #[test]
    fn empty_revoke_table_never_blocks_valid_license() {
        let (pk, kp) = keypair();
        let r = verify_license(&code_with(&kp, "vip", None), &pk);
        assert!(r.valid, "无撤销能力时不得拒绝: {}", r.message);
        assert!(!r.message.starts_with("REVOKED:"), "{}", r.message);
    }
}
