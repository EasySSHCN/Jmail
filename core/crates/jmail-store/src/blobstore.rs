//! raw MIME / 草稿正文的加密 blob 存取（D-04 内容寻址 + zstd + D-04a 逐文件 AEAD）：
//! 明文入 `write` → **zstd 压缩**（D-04 原文「内容寻址 zstd 存文件」；M1-W3 落地，
//! 内容寻址路径 `blobs/<account>/<aa>/<bb>/<sha256>.zst` 命名不变）→ `seal_blob`
//! （XChaCha20-Poly1305）→ 落盘；`read` 认证解密后按 zstd 魔数（`28 B5 2F FD`）探测解压，
//! 无魔数（M1-W3 前写入的存量明文 AEAD 文件）自动回退直读——存量兼容，无需迁移。
//! 相同内容天然去重（路径即哈希，压缩前哈希口径不变）。

use crate::{blob_rel_path, StoreError};
use jmail_crypto::{open_blob, seal_blob};
use sha2::{Digest, Sha256};
use std::path::PathBuf;

/// zstd 帧魔数（RFC 8878：`0x28 B5 2F FD` 小端序首四字节）。
const ZSTD_MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];
/// zstd 压缩级别（3 = 默认档；raw MIME 文本重复度高，3 档已获主要收益且快）。
const ZSTD_LEVEL: i32 = 3;

pub struct BlobStore {
    root: PathBuf,
    kek: [u8; 32],
}

impl BlobStore {
    pub fn new(root: impl Into<PathBuf>, kek: [u8; 32]) -> Self {
        Self { root: root.into(), kek }
    }

    /// blob_ref → 物理路径（R-20261203-013 ① 双层路径修正）：
    /// * 新规范 ref `<acc>/<aa>/<bb>/<sha>.zst` → root 拼接（单层）；
    /// * 存量 ref `blobs/<acc>/…` → 剥前缀拼 root（新路径，单层）；
    ///   同名旧双层路径 `root/blobs/<acc>/…` 由调用方在 miss 时回退探测。
    fn resolve_new(&self, blob_ref: &str) -> PathBuf {
        let rel = blob_ref.strip_prefix("blobs/").unwrap_or(blob_ref);
        self.root.join(rel)
    }

    /// 存量双层物理路径（W6 前落盘形态：root 已是 data\blobs 又拼 blobs/）。
    fn resolve_legacy(&self, blob_ref: &str) -> Option<PathBuf> {
        blob_ref.strip_prefix("blobs/").map(|rel| self.root.join("blobs").join(rel))
    }

    /// 惰性迁移：旧双层文件搬到新单层路径（读命中旧路径时调用）。返回新路径。
    fn migrate_legacy_to_new(&self, blob_ref: &str) -> Option<PathBuf> {
        let (old, new) = (self.resolve_legacy(blob_ref)?, self.resolve_new(blob_ref));
        if !old.exists() || new.exists() {
            return None;
        }
        if let Some(parent) = new.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::rename(&old, &new).ok()?;
        Some(new)
    }

    /// SHA-256（hex）——内容寻址键（压缩前的明文哈希，与 M1-W1 口径一致）。
    pub fn sha256_hex(data: &[u8]) -> String {
        let h = Sha256::digest(data);
        hex::encode(h)
    }

    /// zstd 魔数探测。
    fn is_zstd(data: &[u8]) -> bool {
        data.len() >= 4 && data[0..4] == ZSTD_MAGIC
    }

    /// 压缩写入；返回内容寻址相对引用（供 `blob_ref` 列）。同内容幂等去重。
    /// R-20261203-013 ①：落盘为单层 `root/<acc>/<aa>/<bb>/<sha>.zst`；同内容若
    /// 已以旧双层形态存在 → 直接搬移到新路径（等于本次写入触发迁移）。
    pub fn write(&self, account_id: i64, data: &[u8]) -> Result<String, StoreError> {
        let rel = blob_rel_path(account_id, &Self::sha256_hex(data));
        let full = self.resolve_new(&rel);
        if !full.exists() {
            // 旧双层形态存在 → 迁移即去重（旧路径文件就是本内容）
            let legacy = self.root.join("blobs").join(&rel);
            if legacy.exists() {
                if let Some(parent) = full.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| StoreError::Io(e.to_string()))?;
                }
                std::fs::rename(&legacy, &full).map_err(|e| StoreError::Io(e.to_string()))?;
                return Ok(rel);
            }
            if let Some(parent) = full.parent() {
                std::fs::create_dir_all(parent).map_err(|e| StoreError::Io(e.to_string()))?;
            }
            let compressed = zstd::stream::encode_all(data, ZSTD_LEVEL)
                .map_err(|e| StoreError::Io(format!("zstd 压缩失败: {e}")))?;
            let sealed = seal_blob(&compressed, &self.kek);
            let tmp = full.with_extension("tmp");
            std::fs::write(&tmp, sealed).map_err(|e| StoreError::Io(e.to_string()))?;
            // Windows rename 不覆盖已存在目标：先清理再改名（内容寻址 → 覆盖语义不变）
            if full.exists() {
                std::fs::remove_file(&full).map_err(|e| StoreError::Io(e.to_string()))?;
            }
            std::fs::rename(&tmp, &full).map_err(|e| StoreError::Io(e.to_string()))?;
        }
        Ok(rel)
    }

    /// 认证读取（密文被篡改/换 KEK → CryptoError）；透明解压（含存量明文回退）。
    /// R-20261203-013 ①：新路径优先；miss 且为存量 `blobs/…` ref → 回退旧双层
    /// 路径，读到即惰性搬移新路径（后续读写走单层）。
    pub fn read(&self, blob_ref: &str) -> Result<Vec<u8>, StoreError> {
        let mut path = self.resolve_new(blob_ref);
        if !path.exists() {
            if let Some(legacy) = self.resolve_legacy(blob_ref) {
                if legacy.exists() {
                    path = self.migrate_legacy_to_new(blob_ref).unwrap_or(legacy);
                }
            }
        }
        let bytes = std::fs::read(path).map_err(|e| StoreError::Io(e.to_string()))?;
        let compressed = open_blob(&bytes, &self.kek)?;
        if Self::is_zstd(&compressed) {
            zstd::stream::decode_all(&compressed[..])
                .map_err(|e| StoreError::Io(format!("zstd 解压失败: {e}")))
        } else {
            // 存量兼容：M1-W3 前落盘的是 AEAD(明文)，无 zstd 帧头 → 直读
            Ok(compressed)
        }
    }

    pub fn exists(&self, blob_ref: &str) -> bool {
        if self.resolve_new(blob_ref).exists() {
            return true;
        }
        self.resolve_legacy(blob_ref).is_some_and(|p| p.exists())
    }

    /// 删除 blob 文件（账户 purge 级联清理用）；返回是否真删了文件。不存在视为已删。
    /// 新旧双路径都尝试（存量双层文件也要清干净）。
    pub fn remove(&self, blob_ref: &str) -> bool {
        let mut removed = false;
        let mut candidates: Vec<PathBuf> = vec![self.resolve_new(blob_ref)];
        if let Some(legacy) = self.resolve_legacy(blob_ref) {
            candidates.push(legacy);
        }
        for p in candidates {
            if p.exists() && std::fs::remove_file(&p).is_ok() {
                removed = true;
            }
        }
        removed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_root(tag: &str) -> PathBuf {
        // 各测试独立目录（cargo test 并行执行，共享路径会互相清理导致竞态）
        let d = std::env::temp_dir().join(format!("jmail_blobstore_{}_{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn kek_of(tag: &str) -> [u8; 32] {
        jmail_crypto::derive_kek(tag, &[3u8; 16], jmail_crypto::MasterPasswordParams::light())
    }

    #[test]
    fn write_read_dedup_and_tamper() {
        let root = tmp_root("main");
        let bs = BlobStore::new(&root, kek_of("pw"));

        let ref1 = bs.write(9, "第一封 MIME 原文".as_bytes()).unwrap();
        let ref2 = bs.write(9, "第一封 MIME 原文".as_bytes()).unwrap();
        assert_eq!(ref1, ref2, "同内容去重（同 blob_ref）");
        assert!(
            !ref1.starts_with("blobs/"),
            "R-20261203-013 ①：新 ref 无 blobs/ 前缀: {ref1}"
        );
        assert!(ref1.starts_with("9/"));
        // 落盘物理路径无双层 blobs\blobs
        assert!(root.join(&ref1).exists(), "单层路径落盘: {}", root.join(&ref1).display());
        assert!(!root.join("blobs").join(&ref1).exists());
        assert!(bs.exists(&ref1));
        assert_eq!(bs.read(&ref1).unwrap(), "第一封 MIME 原文".as_bytes());

        // 篡改密文 → 认证失败
        let full = root.join(&ref1);
        let mut raw = std::fs::read(&full).unwrap();
        let last = raw.len() - 1;
        raw[last] ^= 1;
        std::fs::write(&full, &raw).unwrap();
        assert!(bs.read(&ref1).is_err());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn r013_legacy_double_nested_path_read_compat_and_migration() {
        // 存量双层形态：root（data\blobs）下又拼 blobs\ → data\blobs\blobs\1\…
        let root = tmp_root("legacy2l");
        let kek = kek_of("pw");
        let bs = BlobStore::new(&root, kek);
        let content = b"legacy double nested blob content".to_vec();
        let inner = format!("1/{:02x}/{:02x}/{}.zst", 0xa1, 0xb2, BlobStore::sha256_hex(&content));
        let legacy_full = root.join("blobs").join(&inner); // 旧双层物理路径
        std::fs::create_dir_all(legacy_full.parent().unwrap()).unwrap();
        let compressed = zstd::stream::encode_all(&content[..], 3).unwrap();
        std::fs::write(&legacy_full, jmail_crypto::seal_blob(&compressed, &kek)).unwrap();

        // 存量 ref（库内形态，带 blobs/ 前缀）→ 读兼容
        let legacy_ref = format!("blobs/{inner}");
        assert!(bs.exists(&legacy_ref));
        assert_eq!(bs.read(&legacy_ref).unwrap(), content, "存量双层路径读兼容");
        // 惰性迁移：读到即搬新单层路径，旧文件消失
        let new_full = root.join(&inner);
        assert!(new_full.exists(), "迁移到单层新路径");
        assert!(!legacy_full.exists(), "旧双层文件已搬走");
        // 迁移后重读/再写均走新路径
        assert_eq!(bs.read(&legacy_ref).unwrap(), content);
        let rewritten = bs.write(1, &content).unwrap();
        let sha = BlobStore::sha256_hex(&content);
        assert_eq!(
            rewritten,
            format!("1/{}/{}/{sha}.zst", &sha[0..2], &sha[2..4]),
            "同内容写入去重（无前缀 ref，分片取真实哈希）"
        );
        // 去重语义：内容寻址同 ref；旧测试造的 a1/b2 目录非真实哈希分片，仅作
        // 读兼容源——write 后新单层文件存在且旧双层已在前一步迁移走
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn r013_remove_cleans_both_paths_and_unprefixed_ref_read() {
        let root = tmp_root("both");
        let kek = kek_of("pw");
        let bs = BlobStore::new(&root, kek);
        let content = b"purge target".to_vec();
        let r = bs.write(4, &content).unwrap();
        // 无前缀 ref 直读（新数据口径）
        assert_eq!(bs.read(&r).unwrap(), content);
        assert!(bs.remove(&r), "新路径删除");
        assert!(!bs.exists(&r));
        // 旧双层残留文件也能被 remove 清掉（purge 级联完整性）
        let inner = format!("5/{:02x}/{:02x}/{}.zst", 0xcc, 0xdd, BlobStore::sha256_hex(b"old"));
        let legacy_full = root.join("blobs").join(&inner);
        std::fs::create_dir_all(legacy_full.parent().unwrap()).unwrap();
        let compressed = zstd::stream::encode_all(&b"old"[..], 3).unwrap();
        std::fs::write(&legacy_full, jmail_crypto::seal_blob(&compressed, &kek)).unwrap();
        assert!(bs.remove(&format!("blobs/{inner}")), "旧双层路径删除");
        assert!(!legacy_full.exists());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn zstd_actually_compresses_repetitive_mime() {
        let root = tmp_root("zstd");
        let kek = kek_of("pw");
        let bs = BlobStore::new(&root, kek);
        // 高度重复的 MIME 场景（模板化邮件正文/HTML）
        let mime = "Subject: 周报\r\n\r\n".to_string() + &"重复段落内容行。\r\n".repeat(200);
        let r = bs.write(1, mime.as_bytes()).unwrap();
        let sealed_len = std::fs::metadata(root.join(&r)).unwrap().len();
        // 压缩生效：落盘密文显著小于 AEAD(明文)（AEAD 膨胀 ~46B，可忽略）
        assert!(
            (sealed_len as usize) < mime.len() / 2,
            "zstd 未生效：明文 {} B → 落盘 {} B",
            mime.len(),
            sealed_len
        );
        assert_eq!(bs.read(&r).unwrap(), mime.as_bytes(), "解压回读一致");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn legacy_plaintext_blob_still_readable() {
        // 存量兼容：手工构造 M1-W3 前格式（seal_blob(明文)，无 zstd 帧）→ read 直读
        let root = tmp_root("legacy");
        let kek = kek_of("legacy");
        let bs = BlobStore::new(&root, kek);
        let legacy_plain = b"legacy raw mime without zstd frame".to_vec();
        let rel = crate::blob_rel_path(2, &BlobStore::sha256_hex(&legacy_plain));
        let full = root.join(&rel);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(&full, jmail_crypto::seal_blob(&legacy_plain, &kek)).unwrap();
        assert_eq!(bs.read(&rel).unwrap(), legacy_plain, "无 zstd 头 → 明文回退直读");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn binary_content_roundtrip_incompressible() {
        // 不可压内容（循环字节模式 → zstd 可压，但无论可压与否都必须无损往返）
        let root = tmp_root("bin");
        let bs = BlobStore::new(&root, kek_of("bin"));
        let rand_bytes: Vec<u8> = (0..4096u32).map(|i| (i as u8).wrapping_mul(7).wrapping_add(13)).collect();
        let r = bs.write(3, &rand_bytes).unwrap();
        assert_eq!(bs.read(&r).unwrap(), rand_bytes);
        let _ = std::fs::remove_dir_all(&root);
    }
}
