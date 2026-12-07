//! `secrets.enc` 格式（07 §9.1）：包装 db_key + cred_ref 条目的单一密文文件。
//!
//! 布局（小端）：
//! `magic "JMSEC1"(6) | ver u8=1 | kdf(m,t,p 各 u32) | salt 16B | wrap_kind u8`
//! `| wrap_nonce 24B（仅 kind=kek）| wrapped_len u32 | wrapped`
//! `| entry_count u32 | entries: {klen u32 + key + nonce 24B + clen u32 + ct}`
//!
//! wrap_kind：0 = KEK(XChaCha20-Poly1305，便携主密码)；1 = DPAPI（Windows 安装模式，
//! wrapped = CryptProtectData(db_key)，07 §10.2"安装模式由 DPAPI 加密后入 secrets.enc"）。
//! 改主密码 = 以新 KEK 重写本文件（unwrap db_key → rewrap），无需重写 SQLCipher 库。

use crate::{aead_open, CryptoError, DB_KEY_LEN, SECRETS_MAGIC};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

/// db_key 包装方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WrapKind {
    /// 便携主密码：KEK + XChaCha20-Poly1305。
    Kek,
    /// Windows 安装模式：DPAPI（CryptProtectData，用户范围）。
    Dpapi,
}

impl WrapKind {
    fn from_u8(v: u8) -> Result<Self, CryptoError> {
        match v {
            0 => Ok(WrapKind::Kek),
            1 => Ok(WrapKind::Dpapi),
            _ => Err(CryptoError::Format(format!("未知 wrap_kind: {v}"))),
        }
    }
}

/// 解析后的 secrets 文件。
#[derive(Debug, Clone)]
pub struct SecretsFile {
    pub params: crate::MasterPasswordParams,
    pub salt: [u8; 16],
    pub wrap_kind: WrapKind,
    /// 包装后的 db_key（由 `WrapKind` 对应方式解包）。
    pub wrapped_db_key: Vec<u8>,
    pub wrap_nonce: [u8; 24],
    /// cred_ref → AEAD 密文（nonce24 || ct）。
    pub entries: HashMap<String, Vec<u8>>,
}

impl SecretsFile {
    /// 新建（便携主密码模式）：随机 salt，派生 KEK 并立即包装 db_key（杜绝明文落盘态）。
    /// 返回 (文件, KEK)。
    pub fn create_kek(
        db_key: &[u8; DB_KEY_LEN],
        master_password: &str,
        params: crate::MasterPasswordParams,
    ) -> Result<(Self, [u8; 32]), CryptoError> {
        use rand::RngCore;
        let mut salt = [0u8; 16];
        rand::rngs::OsRng.fill_bytes(&mut salt);
        let mut wrap_nonce = [0u8; 24];
        rand::rngs::OsRng.fill_bytes(&mut wrap_nonce);
        let kek = crate::derive_kek(master_password, &salt, params);
        let sealed = crate::aead_seal(&kek, db_key)?;
        let mut f = Self {
            params,
            salt,
            wrap_kind: WrapKind::Kek,
            wrap_nonce: [0u8; 24],
            wrapped_db_key: Vec::new(),
            entries: HashMap::new(),
        };
        f.wrap_nonce.copy_from_slice(&sealed[0..24]);
        f.wrapped_db_key = sealed[24..].to_vec();
        Ok((f, kek))
    }

    /// 新建（Windows 安装模式）：`protected` = `dpapi::protect(db_key)` 输出（调用方先保护）。
    pub fn create_dpapi(
        _db_key: &[u8; DB_KEY_LEN],
        protected: Vec<u8>,
        params: crate::MasterPasswordParams,
    ) -> Self {
        use rand::RngCore;
        let mut salt = [0u8; 16];
        rand::rngs::OsRng.fill_bytes(&mut salt);
        let mut wrap_nonce = [0u8; 24];
        rand::rngs::OsRng.fill_bytes(&mut wrap_nonce);
        Self {
            params,
            salt,
            wrap_kind: WrapKind::Dpapi,
            wrap_nonce,
            wrapped_db_key: protected,
            entries: HashMap::new(),
        }
    }

    /// kind=Kek 时解包 db_key（unlock 路径）。
    pub fn unwrap_db_key_with_kek(&self, kek: &[u8; 32]) -> Result<Vec<u8>, CryptoError> {
        if self.wrap_kind != WrapKind::Kek {
            return Err(CryptoError::Format("wrap_kind 非 Kek".into()));
        }
        let mut sealed = Vec::with_capacity(24 + self.wrapped_db_key.len());
        sealed.extend_from_slice(&self.wrap_nonce);
        sealed.extend_from_slice(&self.wrapped_db_key);
        aead_open(kek, &sealed)
    }

    /// 以 KEK 加密一条 cred_ref 条目。
    pub fn put_entry(&mut self, kek: &[u8; 32], cred_ref: &str, secret: &[u8]) -> Result<(), CryptoError> {
        let sealed = crate::aead_seal(kek, secret)?;
        self.entries.insert(cred_ref.to_string(), sealed);
        Ok(())
    }

    /// 以 KEK 解密 cred_ref 条目。
    pub fn get_entry(&self, kek: &[u8; 32], cred_ref: &str) -> Result<Vec<u8>, CryptoError> {
        let sealed = self.entries.get(cred_ref).ok_or_else(|| CryptoError::NotFound(cred_ref.into()))?;
        aead_open(kek, sealed)
    }

    pub fn delete_entry(&mut self, cred_ref: &str) -> bool {
        self.entries.remove(cred_ref).is_some()
    }

    // ── 序列化 ──────────────────────────────────────────────

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(SECRETS_MAGIC);
        out.push(1);
        out.extend_from_slice(&self.params.m_cost_kib.to_le_bytes());
        out.extend_from_slice(&self.params.t_cost.to_le_bytes());
        out.extend_from_slice(&self.params.p_cost.to_le_bytes());
        out.extend_from_slice(&self.salt);
        out.push(match self.wrap_kind {
            WrapKind::Kek => 0,
            WrapKind::Dpapi => 1,
        });
        out.extend_from_slice(&self.wrap_nonce);
        out.extend_from_slice(&(self.wrapped_db_key.len() as u32).to_le_bytes());
        out.extend_from_slice(&self.wrapped_db_key);
        out.extend_from_slice(&(self.entries.len() as u32).to_le_bytes());
        // 稳定顺序：按 cred_ref 排序（canonical byte-stable）
        let mut keys: Vec<&String> = self.entries.keys().collect();
        keys.sort();
        for k in keys {
            let v = &self.entries[k.as_str()];
            out.extend_from_slice(&(k.len() as u32).to_le_bytes());
            out.extend_from_slice(k.as_bytes());
            out.extend_from_slice(&(v.len() as u32).to_le_bytes());
            out.extend_from_slice(v);
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, CryptoError> {
        let mut r = Cursor::new(bytes);
        let magic = r.take_bytes(6)?;
        if magic != SECRETS_MAGIC {
            return Err(CryptoError::Format("secrets.enc 魔数不符".into()));
        }
        let ver = r.take_u8()?;
        if ver != 1 {
            return Err(CryptoError::Format(format!("secrets.enc 版本不支持: {ver}")));
        }
        let m = r.take_u32()? as u32;
        let t = r.take_u32()? as u32;
        let p = r.take_u32()? as u32;
        let mut salt = [0u8; 16];
        salt.copy_from_slice(&r.take_bytes(16)?);
        let wrap_kind = WrapKind::from_u8(r.take_u8()?)?;
        let mut wrap_nonce = [0u8; 24];
        wrap_nonce.copy_from_slice(&r.take_bytes(24)?);
        let wlen = r.take_u32()? as usize;
        let wrapped_db_key = r.take_bytes(wlen)?.to_vec();
        let count = r.take_u32()? as usize;
        let mut entries = HashMap::with_capacity(count);
        for _ in 0..count {
            let klen = r.take_u32()? as usize;
            let key = String::from_utf8(r.take_bytes(klen)?.to_vec())
                .map_err(|_| CryptoError::Format("cred_ref 非 UTF-8".into()))?;
            let vlen = r.take_u32()? as usize;
            let val = r.take_bytes(vlen)?.to_vec();
            entries.insert(key, val);
        }
        Ok(Self { params: crate::MasterPasswordParams { m_cost_kib: m, t_cost: t, p_cost: p }, salt, wrap_kind, wrapped_db_key, wrap_nonce, entries })
    }

    /// 原子落盘（tmp + rename）。
    pub fn save_atomic(&self, path: &Path) -> Result<(), CryptoError> {
        let bytes = self.encode();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| CryptoError::Io(e.to_string()))?;
        }
        let tmp = path.with_extension("enc.tmp");
        {
            let mut f = std::fs::File::create(&tmp).map_err(|e| CryptoError::Io(e.to_string()))?;
            f.write_all(&bytes).map_err(|e| CryptoError::Io(e.to_string()))?;
            f.sync_all().ok();
        }
        // Windows rename 覆盖：先移除旧文件（rename 不覆盖已存在目标）
        if path.exists() {
            std::fs::remove_file(path).map_err(|e| CryptoError::Io(e.to_string()))?;
        }
        std::fs::rename(&tmp, path).map_err(|e| CryptoError::Io(e.to_string()))?;
        Ok(())
    }

    pub fn load(path: &PathBuf) -> Result<Self, CryptoError> {
        let bytes = std::fs::read(path).map_err(|e| CryptoError::Io(e.to_string()))?;
        Self::decode(&bytes)
    }
}

/// 最小游标（无外部依赖的定长读取）。
struct Cursor<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(b: &'a [u8]) -> Self {
        Self { b, pos: 0 }
    }
    fn take_bytes(&mut self, n: usize) -> Result<&'a [u8], CryptoError> {
        if self.pos + n > self.b.len() {
            return Err(CryptoError::Format("secrets.enc 截断".into()));
        }
        let s = &self.b[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }
    fn take_u8(&mut self) -> Result<u8, CryptoError> {
        Ok(self.take_bytes(1)?[0])
    }
    fn take_u32(&mut self) -> Result<u32, CryptoError> {
        let b = self.take_bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kdf::MasterPasswordParams;

    #[test]
    fn secrets_roundtrip_kek() {
        let db_key = crate::generate_db_key();
        let (mut f, kek) = SecretsFile::create_kek(&db_key, "pw", MasterPasswordParams::light()).unwrap();
        f.put_entry(&kek, "cred:abc", b"secret-pass").unwrap();
        f.put_entry(&kek, "cred:def", "中文授权码".as_bytes()).unwrap();
        f.put_entry(&kek, "cred:third", b"multi-entry-payload-0123456789").unwrap();

        let bytes = f.encode();
        let f2 = SecretsFile::decode(&bytes).unwrap();
        let kek2 = crate::derive_kek("pw", &f2.salt, MasterPasswordParams::light());
        assert_eq!(f2.unwrap_db_key_with_kek(&kek2).unwrap(), db_key);
        assert_eq!(f2.get_entry(&kek2, "cred:abc").unwrap(), b"secret-pass");
        assert_eq!(f2.get_entry(&kek2, "cred:def").unwrap(), "中文授权码".as_bytes());
        assert_eq!(
            f2.get_entry(&kek2, "cred:third").unwrap(),
            b"multi-entry-payload-0123456789",
            "多条目边界（vlen 前缀）"
        );
        assert!(matches!(f2.get_entry(&kek2, "cred:missing"), Err(CryptoError::NotFound(_))));
        // 错误密码 → unwrap 失败
        let kek3 = crate::derive_kek("bad", &f2.salt, MasterPasswordParams::light());
        assert!(f2.unwrap_db_key_with_kek(&kek3).is_err());
    }

    #[test]
    fn secrets_roundtrip_dpapi_shape() {
        let db_key = crate::generate_db_key();
        let f = SecretsFile::create_dpapi(&db_key, vec![1u8; 48], MasterPasswordParams::standard());
        // DPAPI 真实包装只在 windows 测试内验证；此处验证布局往返
        let f2 = SecretsFile::decode(&f.encode()).unwrap();
        assert_eq!(f2.wrap_kind, WrapKind::Dpapi);
        assert_eq!(f2.wrapped_db_key, vec![1u8; 48]);
        assert_eq!(f2.params, MasterPasswordParams::standard());
    }

    #[test]
    fn decode_rejects_garbage() {
        assert!(SecretsFile::decode(b"nope").is_err());
        assert!(SecretsFile::decode(b"JMSEC1\x02").is_err());
    }
}
