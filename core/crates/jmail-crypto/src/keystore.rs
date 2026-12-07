//! 凭据库：`CredentialStore` trait（07 §9.1 `KeyStore` 同义接口，D-15 三端注入）+ 三实现：
//! - `DpapiStore`（安装模式，per-cred 文件落盘；保护/解保护经注入的 `DpapiProvider`——
//!   平台 FFI 在 jmail-platform，D-02 红线修正 M1-W3）；
//! - `PortableStore`（便携主密码：`secrets.enc`，KEK = Argon2id，XChaCha20-Poly1305 条目）；
//! - `EphemeralStore`（"不保存凭据"档，04 §4.3 三选一，仅内存）。
//! 密钥材料 `SecretVec` 零化（zeroize）；DB 与日志只存 cred_ref（02 §6.1）。

use crate::kdf::MasterPasswordParams;
use crate::secrets::SecretsFile;
use crate::CryptoError;
use async_trait::async_trait;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use zeroize::Zeroize;

/// 敏感字节串：Drop 时零化底层内存（D-15 密钥材料纪律）。
#[derive(Clone)]
pub struct SecretVec(Vec<u8>);

impl SecretVec {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
    pub fn into_vec(mut self) -> Vec<u8> {
        // 返回所有权前不再零化（调用方自担后续保护责任，如 SQLCipher key 注入）
        std::mem::take(&mut self.0)
    }
}

impl Drop for SecretVec {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl std::fmt::Debug for SecretVec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SecretVec({} bytes, redacted)", self.0.len())
    }
}

/// 平台凭据库 trait（三端实现注入；核心不直接访问系统密钥库，02 §6.1）。
#[async_trait]
pub trait CredentialStore: Send + Sync {
    async fn get(&self, cred_ref: &str) -> Result<SecretVec, CryptoError>;
    async fn put(&self, cred_ref: &str, secret: SecretVec) -> Result<(), CryptoError>;
    async fn delete(&self, cred_ref: &str) -> Result<(), CryptoError>;
}

/// cred_ref → 稳定文件名（全平台共用命名规则，见 crate 根）。
fn file_name_for(cred_ref: &str) -> String {
    crate::file_stem_for_cred_ref(cred_ref)
}

// ── DPAPI（安装模式）────────────────────────────────────────
// M1-W3（D-02 红线修正）：平台 FFI 已归位 jmail-platform（DpapiProvider trait +
// WindowsDpapiProvider 默认实现）；本结构只经注入的 provider 调用，全平台可编译
// （非 Windows 用内存 mock provider 测试文件布局语义）。

/// DPAPI 凭据库：`<dir>/<sha256(cred_ref)[:16]>.dpapi`，保护/解保护委托注入的
/// `DpapiProvider`（Windows 默认 `WindowsDpapiProvider`，测试用内存 mock）。
pub struct DpapiStore {
    dir: PathBuf,
    provider: std::sync::Arc<dyn jmail_platform::dpapi::DpapiProvider>,
}

impl DpapiStore {
    /// 出厂构造（仅 Windows）：注入平台默认 `WindowsDpapiProvider`。
    #[cfg(windows)]
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            provider: std::sync::Arc::new(jmail_platform::dpapi::WindowsDpapiProvider::new()),
        }
    }

    /// 注入构造（全平台；测试注入内存 mock provider）。
    pub fn with_provider(
        dir: impl Into<PathBuf>,
        provider: std::sync::Arc<dyn jmail_platform::dpapi::DpapiProvider>,
    ) -> Self {
        Self { dir: dir.into(), provider }
    }

    fn path_for(&self, cred_ref: &str) -> PathBuf {
        self.dir.join(format!("{}.dpapi", file_name_for(cred_ref)))
    }
}

#[async_trait]
impl CredentialStore for DpapiStore {
    async fn get(&self, cred_ref: &str) -> Result<SecretVec, CryptoError> {
        let path = self.path_for(cred_ref);
        let bytes = tokio::fs::read(&path)
            .await
            .map_err(|e| CryptoError::Io(format!("{}: {e}", path.display())))?;
        Ok(SecretVec::new(self.provider.unprotect(&bytes).map_err(CryptoError::Dpapi)?))
    }

    async fn put(&self, cred_ref: &str, secret: SecretVec) -> Result<(), CryptoError> {
        tokio::fs::create_dir_all(&self.dir).await.map_err(|e| CryptoError::Io(e.to_string()))?;
        let sealed = self
            .provider
            .protect(secret.as_bytes(), "Jmail credential")
            .map_err(CryptoError::Dpapi)?;
        let path = self.path_for(cred_ref);
        let tmp = path.with_extension("dpapi.tmp");
        tokio::fs::write(&tmp, &sealed).await.map_err(|e| CryptoError::Io(e.to_string()))?;
        if path.exists() {
            tokio::fs::remove_file(&path).await.map_err(|e| CryptoError::Io(e.to_string()))?;
        }
        tokio::fs::rename(&tmp, &path).await.map_err(|e| CryptoError::Io(e.to_string()))?;
        Ok(())
    }

    async fn delete(&self, cred_ref: &str) -> Result<(), CryptoError> {
        let path = self.path_for(cred_ref);
        match tokio::fs::remove_file(&path).await {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Err(CryptoError::NotFound(cred_ref.into()))
            }
            Err(e) => Err(CryptoError::Io(e.to_string())),
        }
    }
}

// ── 便携主密码（secrets.enc）────────────────────────────────

struct PortableInner {
    kek: [u8; 32],
    file: SecretsFile,
    path: PathBuf,
}

/// 便携模式凭据库：单一 `secrets.enc`（07 §9.1），条目按 cred_ref 增删改。
pub struct PortableStore {
    dir: PathBuf,
    inner: Mutex<Option<PortableInner>>,
    params: MasterPasswordParams,
}

impl PortableStore {
    /// 首次创建：生成 db_key 包装 + 空条目，落盘。
    pub fn create(
        dir: impl Into<PathBuf>,
        master_password: &str,
        db_key: &[u8; 32],
        params: MasterPasswordParams,
    ) -> Result<Self, CryptoError> {
        let dir = dir.into();
        std::fs::create_dir_all(&dir).map_err(|e| CryptoError::Io(e.to_string()))?;
        let (file, kek) = SecretsFile::create_kek(db_key, master_password, params)?;
        let path = dir.join("secrets.enc");
        file.save_atomic(&path)?;
        Ok(Self { dir, inner: Mutex::new(Some(PortableInner { kek, file, path })), params })
    }

    /// 打开已有 secrets.enc 并解锁（主密码错误 → Aead 错误；限速由调用方负责）。
    pub fn unlock(dir: impl Into<PathBuf>, master_password: &str) -> Result<Self, CryptoError> {
        let dir = dir.into();
        let path = dir.join("secrets.enc");
        let file = if path.exists() {
            SecretsFile::load(&path)?
        } else {
            return Err(CryptoError::NotFound("secrets.enc".into()));
        };
        let params = file.params;
        let kek = crate::derive_kek(master_password, &file.salt, params);
        // 校验：unwrap db_key 探针（错误密码在此失败）
        file.unwrap_db_key_with_kek(&kek)?;
        Ok(Self { dir, inner: Mutex::new(Some(PortableInner { kek, file, path })), params })
    }

    /// 打开但不解锁（占位；后续 unlock_with）。
    pub fn open_locked(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into(), inner: Mutex::new(None), params: MasterPasswordParams::standard() }
    }

    /// 对已 open_locked 的实例解锁。
    pub fn unlock_with(&self, master_password: &str) -> Result<(), CryptoError> {
        let path = self.dir.join("secrets.enc");
        let file = SecretsFile::load(&path)?;
        let kek = crate::derive_kek(master_password, &file.salt, file.params);
        file.unwrap_db_key_with_kek(&kek)?;
        let mut g = self.inner.lock().expect("portable lock");
        *g = Some(PortableInner { kek, file, path });
        Ok(())
    }

    /// 取出 db_key（SQLCipher PRAGMA key 注入用，07 §10.2）。
    pub fn db_key(&self) -> Result<Vec<u8>, CryptoError> {
        let g = self.inner.lock().expect("portable lock");
        let inner = g.as_ref().ok_or(CryptoError::Locked)?;
        inner.file.unwrap_db_key_with_kek(&inner.kek)
    }

    pub fn kdf_params(&self) -> MasterPasswordParams {
        self.params
    }

    pub fn dir(&self) -> &std::path::Path {
        &self.dir
    }

    fn with_inner<R>(
        &self,
        f: impl FnOnce(&mut PortableInner) -> Result<R, CryptoError>,
    ) -> Result<R, CryptoError> {
        let mut g = self.inner.lock().expect("portable lock");
        let inner = g.as_mut().ok_or(CryptoError::Locked)?;
        let out = f(inner)?;
        inner.file.save_atomic(&inner.path)?;
        Ok(out)
    }
}

#[async_trait]
impl CredentialStore for PortableStore {
    async fn get(&self, cred_ref: &str) -> Result<SecretVec, CryptoError> {
        let g = self.inner.lock().expect("portable lock");
        let inner = g.as_ref().ok_or(CryptoError::Locked)?;
        Ok(SecretVec::new(inner.file.get_entry(&inner.kek, cred_ref)?))
    }

    async fn put(&self, cred_ref: &str, secret: SecretVec) -> Result<(), CryptoError> {
        self.with_inner(|inner| inner.file.put_entry(&inner.kek, cred_ref, secret.as_bytes()))
    }

    async fn delete(&self, cred_ref: &str) -> Result<(), CryptoError> {
        let removed = self.with_inner(|inner| Ok(inner.file.delete_entry(cred_ref)))?;
        if removed {
            Ok(())
        } else {
            Err(CryptoError::NotFound(cred_ref.into()))
        }
    }
}

// ── 内存档（"不保存凭据"）──────────────────────────────────

/// "不保存凭据"模式（04 §4.3 三选一之一）：仅内存，进程退出即失。
pub struct EphemeralStore {
    map: Mutex<HashMap<String, Vec<u8>>>,
}

impl EphemeralStore {
    pub fn new() -> Self {
        Self { map: Mutex::new(HashMap::new()) }
    }
}

impl Default for EphemeralStore {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl CredentialStore for EphemeralStore {
    async fn get(&self, cred_ref: &str) -> Result<SecretVec, CryptoError> {
        let g = self.map.lock().expect("ephemeral lock");
        g.get(cred_ref).map(|v| SecretVec::new(v.clone())).ok_or_else(|| CryptoError::NotFound(cred_ref.into()))
    }

    async fn put(&self, cred_ref: &str, secret: SecretVec) -> Result<(), CryptoError> {
        let mut g = self.map.lock().expect("ephemeral lock");
        g.insert(cred_ref.to_string(), secret.into_vec());
        Ok(())
    }

    async fn delete(&self, cred_ref: &str) -> Result<(), CryptoError> {
        let mut g = self.map.lock().expect("ephemeral lock");
        g.remove(cred_ref).map(|_| ()).ok_or_else(|| CryptoError::NotFound(cred_ref.into()))
    }
}

impl Drop for EphemeralStore {
    fn drop(&mut self) {
        let mut g = self.map.lock().expect("ephemeral lock");
        for (_, mut v) in g.drain() {
            v.zeroize();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[tokio::test]
    async fn ephemeral_roundtrip_and_delete() {
        let s = EphemeralStore::new();
        s.put("cred:a", SecretVec::new(b"pw".to_vec())).await.unwrap();
        assert_eq!(s.get("cred:a").await.unwrap().as_bytes(), b"pw");
        assert!(matches!(s.get("cred:b").await, Err(CryptoError::NotFound(_))));
        s.delete("cred:a").await.unwrap();
        assert!(matches!(s.get("cred:a").await, Err(CryptoError::NotFound(_))));
        assert!(matches!(s.delete("cred:a").await, Err(CryptoError::NotFound(_))));
    }

    #[tokio::test]
    async fn portable_roundtrip_wrong_password_rejected() {
        let dir = std::env::temp_dir().join(format!("jmail_crypto_portable_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db_key = crate::generate_db_key();
        let store = PortableStore::create(&dir, "主密码X", &db_key, MasterPasswordParams::light()).unwrap();
        store.put("cred:z", SecretVec::new("授权码".as_bytes().to_vec())).await.unwrap();
        drop(store);

        // 错误主密码 → 解锁失败
        let wrong = PortableStore::unlock(&dir, "错的");
        assert!(wrong.is_err());

        // 正确主密码 → 全量恢复
        let store = PortableStore::unlock(&dir, "主密码X").unwrap();
        assert_eq!(store.db_key().unwrap(), db_key);
        assert_eq!(store.get("cred:z").await.unwrap().as_bytes(), "授权码".as_bytes());
        store.delete("cred:z").await.unwrap();
        assert!(store.get("cred:z").await.is_err());
        drop(store);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn secret_vec_redacted_debug() {
        let s = SecretVec::new(b"hunter2".to_vec());
        let dbg = format!("{s:?}");
        assert!(!dbg.contains("hunter2"), "Debug 输出不得泄漏密钥材料");
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn dpapi_store_roundtrip() {
        let dir = std::env::temp_dir().join(format!("jmail_crypto_dpapi_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let s = DpapiStore::new(&dir);
        s.put("cred:win", SecretVec::new(b"dpapi-secret".to_vec())).await.unwrap();
        assert_eq!(s.get("cred:win").await.unwrap().as_bytes(), b"dpapi-secret");
        s.delete("cred:win").await.unwrap();
        assert!(s.get("cred:win").await.is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ── M1-W3（D-02 修正）：内存 mock provider 注入测试（全平台可跑）──────────

    /// 内存 mock DPAPI provider：无状态可逆变换（与 DPAPI 用户绑定语义对齐——
    /// protect 不落内存映射，密文自带 `MOCKDPAPI:` 标记以便断言 provider 真实被调用）。
    struct MockDpapi {
        broken: bool,
    }
    impl MockDpapi {
        fn new(broken: bool) -> Self {
            Self { broken }
        }
    }
    impl jmail_platform::dpapi::DpapiProvider for MockDpapi {
        fn protect(&self, plaintext: &[u8], _description: &str) -> Result<Vec<u8>, String> {
            if self.broken {
                return Err("mock protect 失败".into());
            }
            let mut out = b"MOCKDPAPI:".to_vec();
            out.extend(plaintext.iter().map(|b| b ^ 0x5a));
            Ok(out)
        }
        fn unprotect(&self, protected: &[u8]) -> Result<Vec<u8>, String> {
            let Some(rest) = protected.strip_prefix(b"MOCKDPAPI:") else {
                return Err("mock 密文标记不符".into());
            };
            Ok(rest.iter().map(|b| b ^ 0x5a).collect())
        }
    }

    #[tokio::test]
    async fn dpapi_store_with_mock_provider_roundtrip() {
        let dir = std::env::temp_dir().join(format!("jmail_crypto_mockdp_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let provider = Arc::new(MockDpapi::new(false));
        let s = DpapiStore::with_provider(&dir, provider.clone());
        s.put("cred:m", SecretVec::new(b"mock-secret".to_vec())).await.unwrap();
        // 落盘文件是 mock protect 输出（provider 真实被调用，而非明文）
        let raw = std::fs::read(s.path_for("cred:m")).unwrap();
        assert!(raw.starts_with(b"MOCKDPAPI:"), "文件内容应为 provider 密文");
        assert_eq!(s.get("cred:m").await.unwrap().as_bytes(), b"mock-secret");
        s.delete("cred:m").await.unwrap();
        assert!(s.get("cred:m").await.is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn dpapi_store_propagates_provider_failure() {
        let dir = std::env::temp_dir().join(format!("jmail_crypto_mockbad_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let s = DpapiStore::with_provider(&dir, Arc::new(MockDpapi::new(true)));
        let err = s
            .put("cred:x", SecretVec::new(b"v".to_vec()))
            .await
            .expect_err("provider 失败必须上抛");
        assert!(matches!(err, CryptoError::Dpapi(_)), "实际: {err:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
