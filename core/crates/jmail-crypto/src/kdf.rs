//! 主密码 KDF（D-15 / 07 §9.2）：Argon2id，标准参数 m=64MB / t=3 / p=1（安装-便携档）。
//! KEK = Argon2id(master_password, salt)，用于包装 db_key 与凭据条目（07 §9.1 wrap 设计）。

use crate::CryptoError;
use argon2::{Algorithm, Argon2, Params, Version};

/// 主密码 KDF 参数（与 `secrets.enc` 头一起落盘，向后可调）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MasterPasswordParams {
    /// 内存开销 KiB（D-15：64MB = 65536）。
    pub m_cost_kib: u32,
    /// 迭代次数（D-15：3）。
    pub t_cost: u32,
    /// 并行度（D-15：1）。
    pub p_cost: u32,
}

impl MasterPasswordParams {
    /// 标准档（D-15：64MB / 3 迭代 / p=1）。
    pub fn standard() -> Self {
        Self { m_cost_kib: 64 * 1024, t_cost: 3, p_cost: 1 }
    }

    /// 轻量档（RFC 9106 第二推荐档：19MiB / 2 / 1）。**仅限单元测试**，
    /// 生产路径必须 `standard()`（UI 侧主密码设置走标准档）。
    pub fn light() -> Self {
        Self { m_cost_kib: 19 * 1024, t_cost: 2, p_cost: 1 }
    }
}

impl Default for MasterPasswordParams {
    fn default() -> Self {
        Self::standard()
    }
}

/// master_password --Argon2id--> KEK（32B）。改主密码 = 重新包装 db_key，无需重写库（07 §10.2）。
pub fn derive_kek(
    master_password: &str,
    salt: &[u8; 16],
    params: MasterPasswordParams,
) -> [u8; 32] {
    let mut kek = [0u8; 32];
    let a2 = Argon2::new(
        Algorithm::Argon2id,
        Version::V0x13,
        Params::new(params.m_cost_kib, params.t_cost, params.p_cost, Some(32))
            .expect("argon2 参数合法"),
    );
    a2.hash_password_into(master_password.as_bytes(), salt, &mut kek)
        .expect("argon2id 派生");
    kek
}

/// 主密码校验（限速由调用方负责：100ms 起指数递增，07 §9.2）。
/// 用 KEK 对 `known_wrapped`（对固定探针明文的 AEAD 密文）做解密尝试。
pub fn verify_master_password(
    master_password: &str,
    salt: &[u8; 16],
    params: MasterPasswordParams,
    probe_sealed: &[u8],
    probe_plaintext: &[u8],
) -> Result<(), CryptoError> {
    let kek = derive_kek(master_password, salt, params);
    let opened = crate::aead_open(&kek, probe_sealed)?;
    if opened != probe_plaintext {
        return Err(CryptoError::Aead);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kek_deterministic_and_password_sensitive() {
        let a = derive_kek("pw1", &[1u8; 16], MasterPasswordParams::light());
        let b = derive_kek("pw1", &[1u8; 16], MasterPasswordParams::light());
        let c = derive_kek("pw2", &[1u8; 16], MasterPasswordParams::light());
        let d = derive_kek("pw1", &[2u8; 16], MasterPasswordParams::light());
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_ne!(a, d);
    }

    #[test]
    fn standard_params_match_spec() {
        let p = MasterPasswordParams::standard();
        assert_eq!((p.m_cost_kib, p.t_cost, p.p_cost), (65536, 3, 1));
    }

    #[test]
    fn verify_probe_roundtrip() {
        let salt = [9u8; 16];
        let kek = derive_kek("主密码", &salt, MasterPasswordParams::light());
        let probe_pt = b"jmail-kek-probe-v1";
        let sealed = crate::aead_seal(&kek, probe_pt).unwrap();
        assert!(verify_master_password("主密码", &salt, MasterPasswordParams::light(), &sealed, probe_pt).is_ok());
        assert!(verify_master_password("错的", &salt, MasterPasswordParams::light(), &sealed, probe_pt).is_err());
    }
}
