//! 移动端 OTA 清单验签（raw Ed25519）—— Android / Harmony 共用唯一实现。
//!
//! 规格见 `docs/ota-mobile-manifest.md`：`/ota/mobile/manifest.json` 的**精确响应字节**由
//! 现有 minisign 生产私钥以 legacy `-S -l` 签名，发布方把 `.minisig` 第 2 行里的
//! 64 字节 raw Ed25519 签名写入 `manifest.json.sig`。客户端不做 canonical JSON、
//! 不解 BLAKE2b（仅 legacy `Ed`，prehashed `ED` 不在此格式内），直接以
//! `ring::signature::UnparsedPublicKey<ED25519>` 对原始字节验签。
//!
//! 信任根：沿用现有生产 minisign 公钥的 raw 32 字节
//! （hex `dff324bb833ef04f2d015bc9bdf2631d3ddeaef3b038ca537e27cf08bfc48a87`）。
//!
//! 本模块只做**纯验签**（不联网、不解析 JSON、不判版本）；schema / 平台 / appId / ABI /
//! versionCode 等语义校验由壳侧按规格执行（fail-closed）。

use ring::signature::{UnparsedPublicKey, ED25519};

/// 生产 OTA 移动清单验签公钥（32 字节 raw Ed25519，hex）。
pub const OTA_MOBILE_PUBLIC_KEY_HEX: &str =
    "dff324bb833ef04f2d015bc9bdf2631d3ddeaef3b038ca537e27cf08bfc48a87";

/// 内置公钥（32 字节 raw）。常量 hex 在编译期已定，解码失败属于编程错误。
pub fn ota_mobile_public_key() -> Vec<u8> {
    hex::decode(OTA_MOBILE_PUBLIC_KEY_HEX).expect("OTA_MOBILE_PUBLIC_KEY_HEX 必须是合法 hex")
}

/// 弱公钥（小阶点）拒绝：全零 = y=0 的 4 阶点；`01 00..00` = 单位元（1 阶）。
///
/// ring 的 `ED25519` 校验不拒绝小阶公钥（实测全零公钥+全零签名对某些消息可过），
/// 因此这里显式拒绝两个平凡弱公钥。**其余安全前提不变：`pubkey` 必须是 App 内置的
/// 可信常量（[`ota_mobile_public_key`]），不得取自网络/清单/调用方外部输入**——
/// 若攻击者能替换公钥，本来就可以用自己的密钥重新签名。
fn is_weak_public_key(pubkey: &[u8]) -> bool {
    let all_zero = pubkey.iter().all(|&b| b == 0);
    let identity = pubkey[0] == 1 && pubkey[1..].iter().all(|&b| b == 0);
    all_zero || identity
}

/// raw Ed25519 验签：`data` 任意字节；`sig` 必须恰为 64 字节；`pubkey` 必须恰为 32 字节。
///
/// 任一长度不符、弱公钥或验签失败 → `false`（fail-closed；不 panic）。
pub fn verify_ota_signature(data: &[u8], sig: &[u8], pubkey: &[u8]) -> bool {
    if sig.len() != 64 || pubkey.len() != 32 || is_weak_public_key(pubkey) {
        return false;
    }
    UnparsedPublicKey::new(&ED25519, pubkey)
        .verify(data, sig)
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from_hex(s: &str) -> Vec<u8> {
        hex::decode(s).expect("测试向量 hex 合法")
    }

    /// RFC 8032 §7.1 TEST 1：空消息。
    #[test]
    fn rfc8032_test1_empty_message() {
        let pk = from_hex("d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a");
        let sig = from_hex(
            "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b",
        );
        assert!(
            verify_ota_signature(b"", &sig, &pk),
            "RFC 8032 TEST 1 必须通过"
        );
    }

    /// RFC 8032 §7.1 TEST 2：单字节 0x72。
    #[test]
    fn rfc8032_test2_one_byte_message() {
        let pk = from_hex("3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c");
        let sig = from_hex(
            "92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00",
        );
        assert!(
            verify_ota_signature(&[0x72], &sig, &pk),
            "RFC 8032 TEST 2 必须通过"
        );
    }

    /// 生产 minisign legacy 兼容向量：0.8.19 Windows 清单 canonical（126B）由生产私钥
    /// `minisign -S -l` 签出，签名取自 `.minisig` 第 2 行去掉 "Ed"+keyid 后的 64B raw；
    /// 公钥 = 内置生产公钥。证明「ring raw 验签」与「现有 minisign 生产签名链」逐字节兼容。
    #[test]
    fn production_minisign_legacy_vector_verifies() {
        let msg = b"https://jmail.cn/downloads/Jmail-0.8.19.exe\ndd807de0f70e8d8731c1c8acbd8daf7bbbb585b8baa117dc97d1f168f64dbe69\n0.8.19\n2026-12-19";
        assert_eq!(msg.len(), 126);
        let sig = from_hex(
            "c59d9aaa62985bd6c84e0e3cea95a7b1d523acbd2a5d3f07a5408c8c585c5a032106d1a54e073f0c3d601e4155159376ca49c0fa960a175bad261733848c170a",
        );
        let pk = ota_mobile_public_key();
        assert_eq!(pk.len(), 32);
        assert_eq!(
            hex::encode(&pk),
            "dff324bb833ef04f2d015bc9bdf2631d3ddeaef3b038ca537e27cf08bfc48a87"
        );
        assert!(
            verify_ota_signature(msg, &sig, &pk),
            "生产 minisign legacy 签名必须可验"
        );
    }

    /// 生产公钥常量本身是 32 字节合法公钥（base64 口径与 minisign.pub 的 raw 部分一致）。
    #[test]
    fn builtin_public_key_is_32_bytes() {
        let pk = ota_mobile_public_key();
        assert_eq!(pk.len(), 32);
        assert_eq!(OTA_MOBILE_PUBLIC_KEY_HEX.len(), 64);
    }

    /// 篡改任一处（消息 / 签名 / 公钥 / 长度）都必须 fail-closed 返回 false。
    #[test]
    fn tampering_and_bad_lengths_return_false() {
        let msg = b"{\"schema\":\"jmail.ota.mobile/1\"}";
        let pk = from_hex("d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a");
        let sig = from_hex(
            "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b",
        );
        // 该 sig 是 RFC TEST 1 对空消息的签名，对非空消息应为 false
        assert!(!verify_ota_signature(msg, &sig, &pk));
        // 换回空消息 → true（对照组）
        assert!(verify_ota_signature(b"", &sig, &pk));
        // 篡改签名 1 bit
        let mut bad_sig = sig.clone();
        bad_sig[0] ^= 0x01;
        assert!(!verify_ota_signature(b"", &bad_sig, &pk));
        // 篡改公钥 1 bit
        let mut bad_pk = pk.clone();
        bad_pk[0] ^= 0x01;
        assert!(!verify_ota_signature(b"", &sig, &bad_pk));
        // 长度不符
        assert!(!verify_ota_signature(b"", &sig[..63], &pk));
        let mut long_sig = sig.clone();
        long_sig.push(0);
        assert!(!verify_ota_signature(b"", &long_sig, &pk));
        assert!(!verify_ota_signature(b"", &sig, &pk[..31]));
        let mut long_pk = pk.clone();
        long_pk.push(0);
        assert!(!verify_ota_signature(b"", &sig, &long_pk));
        assert!(!verify_ota_signature(b"", &[], &[]));
        // 弱公钥（全零 4 阶点 / 01||0.. 单位元）必须直接拒绝：ring 实测会接受某些
        // 全零公钥+全零签名组合（小阶点），所以长度校验之外还要显式拒弱公钥。
        assert!(!verify_ota_signature(msg, &[0u8; 64], &[0u8; 32]));
        let mut identity_pk = [0u8; 32];
        identity_pk[0] = 1;
        assert!(!verify_ota_signature(msg, &[0u8; 64], &identity_pk));
        assert!(is_weak_public_key(&[0u8; 32]));
        assert!(is_weak_public_key(&identity_pk));
        assert!(!is_weak_public_key(&pk));
    }

    /// 生产签名 + 错误公钥（自签测试钥）不得通过：验签不是"只看长度"。
    #[test]
    fn production_signature_rejects_other_key() {
        let msg = b"https://jmail.cn/downloads/Jmail-0.8.19.exe\ndd807de0f70e8d8731c1c8acbd8daf7bbbb585b8baa117dc97d1f168f64dbe69\n0.8.19\n2026-12-19";
        let sig = from_hex(
            "c59d9aaa62985bd6c84e0e3cea95a7b1d523acbd2a5d3f07a5408c8c585c5a032106d1a54e073f0c3d601e4155159376ca49c0fa960a175bad261733848c170a",
        );
        let other = from_hex("d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a");
        assert!(!verify_ota_signature(msg, &sig, &other));
    }

    /// 自签自验（ring 测试密钥）：固定消息 + ring 生成签名 → 通过；改 1 字节消息 → 拒绝。
    #[test]
    fn ring_self_signed_roundtrip() {
        use ring::signature::KeyPair as _;
        let rng = ring::rand::SystemRandom::new();
        let pkcs8 = ring::signature::Ed25519KeyPair::generate_pkcs8(&rng).expect("生成测试密钥");
        let kp = ring::signature::Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).expect("解析测试密钥");
        let msg = b"jmail-mobile-ota-manifest-bytes\n";
        let sig = kp.sign(msg);
        let pk = kp.public_key().as_ref();
        assert_eq!(sig.as_ref().len(), 64);
        assert_eq!(pk.len(), 32);
        assert!(verify_ota_signature(msg, sig.as_ref(), pk));
        let mut tampered = msg.to_vec();
        tampered[0] ^= 0x01;
        assert!(!verify_ota_signature(&tampered, sig.as_ref(), pk));
    }

    /// 根级 FFI 导出函数与模块函数同实现（Android UniFFI / Harmony NAPI 都走这里）。
    #[test]
    fn ffi_export_matches_module() {
        let pk = crate::ota_mobile_public_key();
        assert_eq!(pk, ota_mobile_public_key());
        let msg = b"https://jmail.cn/downloads/Jmail-0.8.19.exe\ndd807de0f70e8d8731c1c8acbd8daf7bbbb585b8baa117dc97d1f168f64dbe69\n0.8.19\n2026-12-19";
        let sig = from_hex(
            "c59d9aaa62985bd6c84e0e3cea95a7b1d523acbd2a5d3f07a5408c8c585c5a032106d1a54e073f0c3d601e4155159376ca49c0fa960a175bad261733848c170a",
        );
        assert!(crate::verify_ota_signature(
            msg.to_vec(),
            sig.clone(),
            pk.clone()
        ));
        let mut bad = sig;
        bad[63] ^= 0x01;
        assert!(!crate::verify_ota_signature(msg.to_vec(), bad, pk));
        assert!(!crate::verify_ota_signature(
            msg.to_vec(),
            vec![0u8; 64],
            vec![0u8; 32]
        ));
    }

    /// UniFFI 对象方法导出（Android 生成 `JmailCore.verifyOtaSignature`）与模块同实现。
    #[test]
    fn ffi_object_method_matches_module() {
        let dir = std::env::temp_dir().join(format!("jmail_ota_ffi_{}", std::process::id()));
        let core =
            crate::JmailCore::new_ephemeral(dir.to_string_lossy().into_owned()).expect("core");
        assert_eq!(core.ota_mobile_public_key(), ota_mobile_public_key());
        let msg = b"https://jmail.cn/downloads/Jmail-0.8.19.exe\ndd807de0f70e8d8731c1c8acbd8daf7bbbb585b8baa117dc97d1f168f64dbe69\n0.8.19\n2026-12-19";
        let sig = from_hex(
            "c59d9aaa62985bd6c84e0e3cea95a7b1d523acbd2a5d3f07a5408c8c585c5a032106d1a54e073f0c3d601e4155159376ca49c0fa960a175bad261733848c170a",
        );
        let pk = core.ota_mobile_public_key();
        assert!(core.verify_ota_signature(msg.to_vec(), sig.clone(), pk.clone()));
        assert!(!core.verify_ota_signature(msg.to_vec(), vec![0u8; 64], pk));
    }
}
