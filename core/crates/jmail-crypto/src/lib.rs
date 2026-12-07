//! # jmail-crypto
//!
//! 密钥体系与加密原语封装（D-04a / D-15 / D-16 / D-17）：
//! - `db_key`：32B 随机库密钥（非主密码直连，07 §10.2），由 KEK 或 DPAPI 包装保存（`secrets.enc`）；
//! - blobs/ 逐文件 AEAD：XChaCha20-Poly1305，文件头 magic + version + nonce（07 §10.1）；
//! - 主密码 KDF：Argon2id（64MB / 3 迭代 / p=1，D-15）；
//! - 凭据库：`CredentialStore` trait（07 §9.1 `KeyStore` 同义面）+ Windows DPAPI / 便携主密码 /
//!   内存（"不保存凭据"）三实现；
//! - TLS 连接器（D-16）：rustls 强校验（webpki-roots），无校验开关，TOFU 指纹策略钩子；
//! - OpenPGP：`pgp` crate（R-052 P3⑦ 端到端加密，`pgp` 模块：密钥/加解密/签名/Autocrypt）。

pub mod kdf;
pub mod keystore;
pub mod pgp;
pub mod secrets;
pub mod tls;

pub use keystore::{CredentialStore, EphemeralStore, SecretVec};
pub use kdf::{derive_kek, MasterPasswordParams};
pub use secrets::SecretsFile;

// M1-W3（D-02 修正）：DpapiStore 全平台可编译（平台 FFI 已归位 jmail-platform，
// Windows 默认实现由该 crate 提供；测试注入内存 mock provider）。
pub use keystore::DpapiStore;

/// cred_ref → 稳定文件名（sha256 前 16 字节 hex；无路径注入面，全平台共用）。
pub fn file_stem_for_cred_ref(cred_ref: &str) -> String {
    use sha2::{Digest, Sha256};
    let h = Sha256::digest(cred_ref.as_bytes());
    hex::encode(&h[..16])
}

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::XChaCha20Poly1305;

/// blob 密文文件头魔数（`JMIL1`：version 1 布局 = magic5 + ver1 + nonce24 + ct(tag16)）。
pub const BLOB_MAGIC: &[u8; 5] = b"JMIL1";
/// `db_key` 长度（字节）：32B 随机，PRAGMA key 以 `x'<64hex>'` 注入（07 §10.2）。
pub const DB_KEY_LEN: usize = 32;
/// `secrets.enc` 魔数（07 §9.1）。
pub const SECRETS_MAGIC: &[u8; 6] = b"JMSEC1";

/// 密钥体系错误。
#[derive(Debug, thiserror::Error)]
pub enum CryptoError {
    #[error("kdf: {0}")]
    Kdf(String),
    #[error("aead: 密文校验失败或已篡改")]
    Aead,
    #[error("format: {0}")]
    Format(String),
    #[error("io: {0}")]
    Io(String),
    #[error("dpapi: {0}")]
    Dpapi(String),
    #[error("cred_ref 不存在: {0}")]
    NotFound(String),
    #[error("凭据库处于锁定状态，需要先解锁")]
    Locked,
    /// OpenPGP（R-052 P3⑦）：密钥/加解密/签名/Autocrypt 任意失败。
    #[error("pgp: {0}")]
    Pgp(String),
}

/// 随机生成 32B `db_key`（07 §10.2：首次建库随机生成，包装后入 `secrets.enc`）。
pub fn generate_db_key() -> [u8; DB_KEY_LEN] {
    use rand::RngCore;
    let mut k = [0u8; DB_KEY_LEN];
    rand::rngs::OsRng.fill_bytes(&mut k);
    k
}

fn aead_cipher(key: &[u8; 32]) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new(key.into())
}

/// XChaCha20-Poly1305 加密（返回 nonce24 || ct）。
pub fn aead_seal(key: &[u8; 32], plaintext: &[u8]) -> Result<Vec<u8>, CryptoError> {
    let cipher = aead_cipher(key);
    let mut nonce = [0u8; 24];
    use rand::RngCore;
    rand::rngs::OsRng.fill_bytes(&mut nonce);
    let ct = cipher
        .encrypt((&nonce).into(), Payload { msg: plaintext, aad: BLOB_MAGIC })
        .map_err(|_| CryptoError::Aead)?;
    let mut out = Vec::with_capacity(24 + ct.len());
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ct);
    Ok(out)
}

/// XChaCha20-Poly1305 解密（输入 nonce24 || ct）。
pub fn aead_open(key: &[u8; 32], sealed: &[u8]) -> Result<Vec<u8>, CryptoError> {
    if sealed.len() < 24 + 16 {
        return Err(CryptoError::Format("aead 载荷过短".into()));
    }
    let (nonce, ct) = sealed.split_at(24);
    let cipher = aead_cipher(key);
    cipher
        .decrypt(nonce.into(), Payload { msg: ct, aad: BLOB_MAGIC })
        .map_err(|_| CryptoError::Aead)
}

/// blobs/ 逐文件 AEAD 密文（D-04a / 07 §10.1）：`JMIL1` + ver1 + nonce24 + ct。
pub fn seal_blob(plaintext: &[u8], kek: &[u8; 32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(BLOB_MAGIC.len() + 1 + plaintext.len() + 40);
    out.extend_from_slice(BLOB_MAGIC);
    out.push(1);
    out.extend_from_slice(&aead_seal(kek, plaintext).expect("aead_seal 无失败路径"));
    out
}

/// blobs/ 逐文件 AEAD 解密；头/版本不符或认证失败 → `CryptoError`。
pub fn open_blob(bytes: &[u8], kek: &[u8; 32]) -> Result<Vec<u8>, CryptoError> {
    if bytes.len() < BLOB_MAGIC.len() + 1 + 24 + 16 {
        return Err(CryptoError::Format("blob 过短".into()));
    }
    if &bytes[0..5] != BLOB_MAGIC {
        return Err(CryptoError::Format("blob 魔数不符".into()));
    }
    if bytes[5] != 1 {
        return Err(CryptoError::Format(format!("blob 版本不支持: {}", bytes[5])));
    }
    aead_open(kek, &bytes[6..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn db_key_random_32b() {
        let a = generate_db_key();
        let b = generate_db_key();
        assert_ne!(a, b);
        assert_eq!(a.len(), 32);
    }

    #[test]
    fn blob_seal_open_roundtrip_and_tamper() {
        let kek = derive_kek("master-pw", &[7u8; 16], MasterPasswordParams::light());
        let sealed = seal_blob("邮件正文机密".as_bytes(), &kek);
        assert_eq!(&sealed[0..5], BLOB_MAGIC);
        assert_eq!(open_blob(&sealed, &kek).unwrap(), "邮件正文机密".as_bytes());
        // 篡改一个密文字节 → 认证失败
        let mut tampered = sealed.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0x01;
        assert!(matches!(open_blob(&tampered, &kek), Err(CryptoError::Aead)));
        // 错误 KEK → 认证失败
        let kek2 = derive_kek("wrong", &[7u8; 16], MasterPasswordParams::light());
        assert!(matches!(open_blob(&sealed, &kek2), Err(CryptoError::Aead)));
        assert!(open_blob(b"short", &kek).is_err());
    }

    #[test]
    fn looks_like_blob_shape() {
        let kek = derive_kek("m", &[1u8; 16], MasterPasswordParams::light());
        let sealed = seal_blob(b"data", &kek);
        assert_eq!(sealed[5], 1);
        assert!(sealed.len() >= 5 + 1 + 24 + 16);
    }
}
