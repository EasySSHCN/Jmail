//! # OpenPGP 端到端加密（R-052 P3⑦ / docs/07 §协议安全扩展）
//!
//! 底座 = `pgp` crate（GitHub rpgp/rpgp，0.14.2，RFC 4880/6663 子集）。
//! 能力面（全部纯内存，无临时文件、无网络）：
//! - 密钥对生成：Ed25519 主键（签名/认证）+ X25519 子键（ECDH 加密），ASCII armor 导出；
//! - 公钥导入/导出 + SHA-1 指纹 hex（导入侧必先解析验证，拒绝畸形 armor）；
//! - 文本加密（SEIPDv1 + AES-256 会话密钥，可选随附发件人签名）；
//! - 解密 + 签名验证（错误密钥/错误口令 → 显式错误，绝不静默降级）；
//! - Autocrypt 头解析（RFC 不强制的 Set-Candidate 形态：`addr=`/`keydata=`/
//!   `prefer-encrypt=` 三参提取；keydata base64 解出后即验指纹，防注入畸形数据）。
//!
//! 私钥不落库（D-15 同源纪律：私钥 armor 由用户自行保管/导入，本层不持久化）；
//! 联系人公钥经 `jmail-store` pgp_key 表（迁移 v4）持久化，门面层见 jmail-api。

use base64::Engine as _;
use pgp::composed::key::{KeyType, SecretKeyParamsBuilder, SubkeyParamsBuilder};
use pgp::composed::{
    ArmorOptions, Deserializable, Message, SignedPublicKey, SignedPublicSubKey, SignedSecretKey,
};
use pgp::crypto::hash::HashAlgorithm;
use pgp::crypto::sym::SymmetricKeyAlgorithm;
use pgp::types::{PublicKeyTrait, PublicParams};
use rand::thread_rng;

use crate::CryptoError;

/// Autocrypt 头解析产物（Set-Candidate 三参提取）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutocryptInfo {
    /// `addr=` 参数（对端邮箱地址，小写化）。
    pub addr: String,
    /// `keydata=` base64 原文（ASCII，不含 armor 头尾）。
    pub keydata_base64: String,
    /// `prefer-encrypt=`（mutual | nopreference；缺省 = None）。
    pub prefer_encrypt: Option<String>,
    /// keydata 解析出的公钥 SHA-1 指纹 hex（导入防御：畸形 keydata 直接报错）。
    pub key_fingerprint: String,
}

/// 解密 + 验签结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecryptOutcome {
    /// 解密后的正文（UTF-8）。
    pub content: String,
    /// 签名状态：verified（随附签名且验证通过）/ unsigned（无签名）/
    /// unverified（有签名但未提供发件人公钥验证）。
    pub signature_state: String,
    /// 签名者公钥指纹 hex（无签名 = None）。
    pub signer_fingerprint: Option<String>,
}

/// 生成 PGP 密钥对（Ed25519 主键 + X25519 加密子键）。
///
/// `display_name` 为空时 user id 即邮箱；`passphrase` 为空 → 私钥不加密。
/// 返回 armor 形态公钥/私钥与主键指纹（SHA-1 hex，40 位）。
pub fn generate_key_pair(
    email: &str,
    display_name: &str,
    passphrase: &str,
) -> Result<(String, String, String), CryptoError> {
    let uid = match display_name.trim().is_empty() {
        true => email.to_string(),
        false => format!("{} <{}>", display_name.trim(), email),
    };
    let pass = passphrase.to_string();
    let sub = SubkeyParamsBuilder::default()
        .key_type(KeyType::X25519)
        .can_encrypt(true)
        .passphrase((!pass.is_empty()).then(|| pass.clone()))
        .build()
        .map_err(|e| CryptoError::Pgp(format!("子键参数: {e}")))?;
    let mut builder = SecretKeyParamsBuilder::default();
    builder
        .key_type(KeyType::Ed25519)
        .can_certify(true)
        .can_sign(true)
        .can_encrypt(false)
        .primary_user_id(uid)
        .subkey(sub)
        .passphrase((!pass.is_empty()).then(|| pass.clone()));
    let secret = builder
        .build()
        .map_err(|e| CryptoError::Pgp(format!("密钥参数: {e}")))?
        .generate(thread_rng())
        .map_err(|e| CryptoError::Pgp(format!("密钥生成: {e}")))?;
    let signed = secret
        .sign(thread_rng(), || pass.clone())
        .map_err(|e| CryptoError::Pgp(format!("私钥自签: {e}")))?;
    let public: SignedPublicKey = signed.clone().into();
    let fingerprint = hex::encode(public.fingerprint().as_bytes());
    let pub_armored = armored_string_public(&public)?;
    let sec_armored = signed
        .to_armored_string(ArmorOptions::default())
        .map_err(|e| CryptoError::Pgp(format!("私钥 armor: {e}")))?;
    Ok((pub_armored, sec_armored, fingerprint))
}

fn armored_string_public(key: &SignedPublicKey) -> Result<String, CryptoError> {
    key.to_armored_string(ArmorOptions::default())
        .map_err(|e| CryptoError::Pgp(format!("公钥 armor: {e}")))
}

/// 导入（解析并验证）公钥 armor；返回主键指纹。畸形 armor / 空键 → 错误。
pub fn parse_public_key(armored: &str) -> Result<(SignedPublicKey, String), CryptoError> {
    let (key, _headers) =
        SignedPublicKey::from_string(armored.trim()).map_err(|e| CryptoError::Pgp(format!("公钥解析: {e}")))?;
    key.verify().map_err(|e| CryptoError::Pgp(format!("公钥自签验证: {e}")))?;
    let fp = hex::encode(key.fingerprint().as_bytes());
    Ok((key, fp))
}

/// 导入（解析）私钥 armor；返回密钥与其主键指纹。错误口令在首次使用时才暴露。
pub fn parse_secret_key(armored: &str) -> Result<(SignedSecretKey, String), CryptoError> {
    let (key, _headers) = SignedSecretKey::from_string(armored.trim())
        .map_err(|e| CryptoError::Pgp(format!("私钥解析: {e}")))?;
    let fp = hex::encode(key.fingerprint().as_bytes());
    Ok((key, fp))
}

/// 算法级加密能力判定（RSA/ECDH/ElGamal/X25519/X448 可承载会话密钥；
/// Ed25519/EdDSA/ECDSA/DSA 仅签名）。
fn public_params_encryptable(p: &PublicParams) -> bool {
    matches!(
        p,
        PublicParams::RSA { .. }
            | PublicParams::ECDH(_)
            | PublicParams::Elgamal { .. }
            | PublicParams::X25519 { .. }
            | PublicParams::X448 { .. }
    )
}

/// 加密目标选择（rpgp 0.14 的 `encrypt_to_keys_*` 直用传入键的 primary_key，
/// 不会自动挑加密子键——显式选择：主键可加密用主键，否则找第一个加密子键）。
fn pick_encrypt_target(pub_key: &SignedPublicKey) -> Result<SignedPublicSubKey, CryptoError> {
    for sub in &pub_key.public_subkeys {
        if public_params_encryptable(sub.key.public_params()) {
            return Ok(sub.clone());
        }
    }
    Err(CryptoError::Pgp(
        "密钥无加密能力（无 RSA/ECDH/X25519 加密子键）".into(),
    ))
}

/// 文本加密（SEIPDv1 + AES-256）。
///
/// `sign_secret`/`sign_passphrase` 同时提供时随附发件人签名（先签后加密）。
/// 返回 PGP MESSAGE armor。加密目标恒为接收方的加密子键（X25519/ECDH/RSA）。
pub fn encrypt_text(
    recipient_public_armored: &str,
    plaintext: &str,
    sign_secret: Option<&str>,
    sign_passphrase: &str,
) -> Result<String, CryptoError> {
    encrypt_text_multi(&[recipient_public_armored.to_string()], plaintext, sign_secret, sign_passphrase)
}

/// 多收件人加密（RFC 4880 同一会话密钥多 PKESK：一次加密 N 个收件人共享一份密文）。
///
/// 加密目标逐收件人取加密子键（`pick_encrypt_target`）；仅有可加密主键（RSA-only
/// 导入密钥）的收件人返回 [`CryptoError::Pgp`]（错误文案含 `RSA_ONLY`，门面降级
/// 为无公钥处理——Jmail 自生成密钥恒有 X25519 加密子键，生态内全覆盖）。
pub fn encrypt_text_multi(
    recipient_public_armors: &[String],
    plaintext: &str,
    sign_secret: Option<&str>,
    sign_passphrase: &str,
) -> Result<String, CryptoError> {
    if recipient_public_armors.is_empty() {
        return Err(CryptoError::Pgp("至少一个收件人公钥".into()));
    }
    let mut subs: Vec<SignedPublicSubKey> = Vec::with_capacity(recipient_public_armors.len());
    for (i, armor) in recipient_public_armors.iter().enumerate() {
        let (pub_key, _fp) = parse_public_key(armor)?;
        if public_params_encryptable(pub_key.primary_key.public_params()) {
            return Err(CryptoError::Pgp(format!(
                "RSA_ONLY：收件人 #{i} 仅有可加密主键（多收件人会话不支持混合键型，请按子键导出或单独发送）"
            )));
        }
        let sub = pick_encrypt_target(&pub_key)?;
        subs.push(sub);
    }
    let mut msg = Message::new_literal("message.txt", plaintext);
    if let Some(sec_armored) = sign_secret {
        let (sec, _fp) = parse_secret_key(sec_armored)?;
        let pass = sign_passphrase.to_string();
        msg = msg
            .sign(thread_rng(), &sec, move || pass.clone(), HashAlgorithm::SHA2_256)
            .map_err(|e| CryptoError::Pgp(format!("签名: {e}")))?;
    }
    let refs: Vec<&SignedPublicSubKey> = subs.iter().collect();
    let enc = msg
        .encrypt_to_keys_seipdv1(thread_rng(), SymmetricKeyAlgorithm::AES256, &refs)
        .map_err(|e| CryptoError::Pgp(format!("加密: {e}")))?;
    enc.to_armored_string(ArmorOptions::default())
        .map_err(|e| CryptoError::Pgp(format!("密文 armor: {e}")))
}

/// 解密 + 可选验签。
///
/// `sender_public` 提供时对随附签名执行验证（错误密钥 → signature_state=unverified；
/// 解密本身用错误私钥/口令 → 显式错误）。
pub fn decrypt_text(
    recipient_secret_armored: &str,
    passphrase: &str,
    cipher_armored: &str,
    sender_public: Option<&str>,
) -> Result<DecryptOutcome, CryptoError> {
    let (sec, _fp) = parse_secret_key(recipient_secret_armored)?;
    let (msg, _headers) = Message::from_string(cipher_armored.trim())
        .map_err(|e| CryptoError::Pgp(format!("密文解析: {e}")))?;
    let pass = passphrase.to_string();
    let (inner, _key_ids) = msg
        .decrypt(move || pass.clone(), &[&sec])
        .map_err(|e| CryptoError::Pgp(format!("解密（密钥或口令不匹配）: {e}")))?;
    let mut outcome = DecryptOutcome {
        content: String::new(),
        signature_state: "unsigned".into(),
        signer_fingerprint: None,
    };
    let is_signed = matches!(inner, Message::Signed { .. });
    if is_signed {
        if let Some(sender_armored) = sender_public {
            let (sender_key, _fp) = parse_public_key(sender_armored)?;
            outcome.signature_state = match inner.verify(&sender_key) {
                Ok(()) => "verified".into(),
                Err(_) => "invalid".into(), // 有签名但验证失败（伪造/密钥不符）→ 徽章 ⚠
            };
            if outcome.signature_state == "verified" {
                let (_k2, fp) = parse_public_key(sender_armored)?;
                outcome.signer_fingerprint = Some(fp);
            }
        } else {
            outcome.signature_state = "unverified".into();
        }
    }
    let content = inner
        .get_content()
        .map_err(|e| CryptoError::Pgp(format!("内容提取: {e}")))?
        .unwrap_or_default();
    outcome.content = String::from_utf8_lossy(&content).into_owned();
    Ok(outcome)
}

/// 解析 Autocrypt 头（`Autocrypt:` 后的参数串）。
///
/// 形态：`addr=alice@example.com; prefer-encrypt=mutual; keydata=<base64>`
/// （RFC 3339 分号分隔，大小写不敏感键名；keydata base64 可能含换行折行）。
pub fn parse_autocrypt_header(header: &str) -> Result<AutocryptInfo, CryptoError> {
    let mut addr: Option<String> = None;
    let mut keydata: Option<String> = None;
    let mut prefer: Option<String> = None;
    for part in header.split(';') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let Some((k, v)) = part.split_once('=') else { continue };
        let k = k.trim().to_ascii_lowercase();
        let v = v.trim();
        match k.as_str() {
            "addr" => addr = Some(v.to_ascii_lowercase()),
            "keydata" => keydata = Some(v.replace(['\r', '\n', ' '], "")),
            "prefer-encrypt" => prefer = Some(v.to_ascii_lowercase()),
            _ => {}
        }
    }
    let addr = addr.ok_or_else(|| CryptoError::Pgp("Autocrypt 缺 addr 参数".into()))?;
    let keydata = keydata.ok_or_else(|| CryptoError::Pgp("Autocrypt 缺 keydata 参数".into()))?;
    // 防御：keydata 必须是可解析的 OpenPGP 公钥（base64 → bytes → 解析 → 指纹）
    let raw = base64::engine::general_purpose::STANDARD
        .decode(&keydata)
        .map_err(|e| CryptoError::Pgp(format!("Autocrypt keydata base64: {e}")))?;
    let (_, fp) = parse_public_key_bytes(&raw)?;
    Ok(AutocryptInfo {
        addr,
        keydata_base64: keydata,
        prefer_encrypt: prefer,
        key_fingerprint: fp,
    })
}

/// 原始公钥字节（DER 态 OpenPGP 包列）解析 → (键, 指纹)。
fn parse_public_key_bytes(raw: &[u8]) -> Result<(SignedPublicKey, String), CryptoError> {
    let key = SignedPublicKey::from_bytes(raw).map_err(|e| CryptoError::Pgp(format!("公钥解析(字节): {e}")))?;
    let fp = hex::encode(key.fingerprint().as_bytes());
    Ok((key, fp))
}

/// 导入侧统一入口：armor → 公钥 → (去头尾 armor 原文, 指纹)。
/// 存库建议存 armor 原文（to_armored_string 规范化，读回解析幂等）。
pub fn import_public_key_normalized(armored: &str) -> Result<(String, String), CryptoError> {
    let (key, fp) = parse_public_key(armored)?;
    let normalized = armored_string_public(&key)?;
    Ok((normalized, fp))
}

/// 私钥是否口令加密（发送端自动签名决策：仅无口令私钥可无交互自动随签）。
pub fn secret_key_is_encrypted(armored: &str) -> Result<bool, CryptoError> {
    let (sec, _fp) = parse_secret_key(armored)?;
    Ok(sec.primary_key.secret_params().is_encrypted())
}

/// 私钥 → 对应公钥 armor（pgp_store_secret_key 自动建钥匙环行用）。
pub fn export_secret_public_part(secret_armored: &str) -> Result<String, CryptoError> {
    let (sec, _fp) = parse_secret_key(secret_armored)?;
    let public: SignedPublicKey = sec.into();
    armored_string_public(&public)
}

/// 从 MIME 原文/正文文本中提取 PGP MESSAGE armor（RFC 3156 octet-stream 段、
/// inline PGP、jmail 加密邮件解密阅读共用）。
/// 返回含头尾行完整 armor；未命中 = None。
pub fn extract_pgp_message_armor(text: &str) -> Option<String> {
    const BEGIN: &str = "-----BEGIN PGP MESSAGE-----";
    const END: &str = "-----END PGP MESSAGE-----";
    let start = text.find(BEGIN)?;
    let end = text[start..].find(END)? + start + END.len();
    Some(text[start..end].trim().to_string())
}

/// 判定文本/MIME 是否携带 PGP MESSAGE（加密邮件检测：get_message 投影用）。
pub fn looks_like_pgp_message(text: &str) -> bool {
    text.contains(BEGIN_SENTINEL)
}

const BEGIN_SENTINEL: &str = "-----BEGIN PGP MESSAGE-----";

/// RFC 3156 multipart/encrypted 外层包装（W25 v1.1 加密发送）：
/// 保留内层路由头（From/To/Cc/Subject/Date/Message-ID——Message-ID 供 Sent
/// 副本/回执关联），正文替换为 version 段 + octet-stream 密文段。
pub fn wrap_rfc3156_multipart(inner_mime: &str, encrypted_armor: &str) -> Vec<u8> {
    let headers = inner_mime.split("\r\n\r\n").next().unwrap_or(inner_mime);
    let keep: Vec<&str> = headers
        .lines()
        .filter(|l| {
            let l = l.to_ascii_lowercase();
            ["from:", "to:", "cc:", "subject:", "date:", "message-id:"].iter().any(|p| l.starts_with(p))
        })
        .collect();
    let boundary = format!("=jmail_{}", hex::encode(u128::from(rand::Rng::gen::<u64>(&mut thread_rng())).to_be_bytes()));
    let armor_crlf = encrypted_armor.replace("\r\n", "\n").replace('\n', "\r\n");
    format!(
        "{}\r\nMIME-Version: 1.0\r\nContent-Type: multipart/encrypted; protocol=\"application/pgp-encrypted\"; boundary=\"{b}\"\r\n\r\n--{b}\r\nContent-Type: application/pgp-encrypted\r\n\r\nVersion: 1\r\n\r\n--{b}\r\nContent-Type: application/octet-stream; name=\"encrypted.asc\"\r\n\r\n{armor}\r\n--{b}--\r\n",
        keep.join("\r\n"),
        b = boundary,
        armor = armor_crlf.trim_end()
    )
    .into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 密钥生成 → armor 双向可解析 + 指纹一致（往返）。
    #[test]
    fn keygen_roundtrip_and_fingerprint() {
        let (pub_a, sec_a, fp_a) = generate_key_pair("alice@example.com", "Alice", "").unwrap();
        let (_k, fp_pub) = parse_public_key(&pub_a).unwrap();
        let (_k, fp_sec) = parse_secret_key(&sec_a).unwrap();
        assert_eq!(fp_a, fp_pub);
        assert_eq!(fp_a, fp_sec);
        assert_eq!(fp_a.len(), 40, "SHA-1 指纹 hex 40 位");
        // 无显示名 → user id 即邮箱；有显示名 → Name <email>
        let (pub_b, _s, _f) = generate_key_pair("bob@example.com", "Bob B", "pw").unwrap();
        assert!(pub_b.contains("BEGIN PGP PUBLIC KEY BLOCK"));
        assert!(sec_a.contains("BEGIN PGP PRIVATE KEY BLOCK"));
    }

    /// 加解密往返（无签名）。
    #[test]
    fn encrypt_decrypt_roundtrip_unsigned() {
        let (pub_a, sec_a, _fp) = generate_key_pair("alice@example.com", "Alice", "").unwrap();
        let cipher = encrypt_text(&pub_a, "端到端加密正文 123 ✉", None, "").unwrap();
        assert!(cipher.contains("BEGIN PGP MESSAGE"));
        let out = decrypt_text(&sec_a, "", &cipher, None).unwrap();
        assert_eq!(out.content, "端到端加密正文 123 ✉");
        assert_eq!(out.signature_state, "unsigned");
    }

    /// 加密+签名 → 解密+验签；错误发件人公钥 → unverified；无发件人公钥 → unverified。
    #[test]
    fn encrypt_sign_decrypt_verify() {
        let (pub_a, sec_a, _fp_a) = generate_key_pair("alice@example.com", "Alice", "").unwrap();
        let (pub_b, sec_b, _fp_b) = generate_key_pair("bob@example.com", "Bob", "bobpw").unwrap();
        // Bob 加密给 Alice 并签名
        let cipher =
            encrypt_text(&pub_a, "signed payload", Some(&sec_b), "bobpw").unwrap();
        // Alice 解密并验证（带 Bob 公钥）
        let out = decrypt_text(&sec_a, "", &cipher, Some(&pub_b)).unwrap();
        assert_eq!(out.content, "signed payload");
        assert_eq!(out.signature_state, "verified");
        assert!(out.signer_fingerprint.is_some(), "验签通过 → 签名者指纹存在");
        // Alice 解密但不提供 Bob 公钥 → unverified
        let out2 = decrypt_text(&sec_a, "", &cipher, None).unwrap();
        assert_eq!(out2.signature_state, "unverified");
        // 错误发件人公钥 → invalid（有签名但验证失败 ⚠；内容仍可解）
        let (pub_c, _sec_c, _fpc) = generate_key_pair("carol@example.com", "Carol", "").unwrap();
        let out3 = decrypt_text(&sec_a, "", &cipher, Some(&pub_c)).unwrap();
        assert_eq!(out3.signature_state, "invalid");
    }

    /// 错误密钥拒绝：A 的密文用 B 的私钥解 → 错误；带口令私钥用错口令 → 错误。
    #[test]
    fn wrong_key_and_wrong_passphrase_rejected() {
        let (pub_a, _sec_a, _fpa) = generate_key_pair("alice@example.com", "Alice", "").unwrap();
        let (_pub_b, sec_b, _fpb) = generate_key_pair("bob@example.com", "Bob", "").unwrap();
        let cipher = encrypt_text(&pub_a, "for alice only", None, "").unwrap();
        assert!(decrypt_text(&sec_b, "", &cipher, None).is_err(), "B 私钥解 A 密文必须失败");
        // 口令保护私钥 + 错口令
        let (_pub_d, sec_d, _fpd) = generate_key_pair("dave@example.com", "Dave", "correct").unwrap();
        let cipher_d = encrypt_text(&_pub_d, "locked", None, "").unwrap();
        assert!(decrypt_text(&sec_d, "wrong", &cipher_d, None).is_err(), "错口令必须失败");
        let ok = decrypt_text(&sec_d, "correct", &cipher_d, None).unwrap();
        assert_eq!(ok.content, "locked");
    }

    /// Autocrypt 头解析：标准形态 + 折行 base64 + 缺参拒绝。
    #[test]
    fn autocrypt_header_parse() {
        let (pub_a, _sec_a, fp_a) = generate_key_pair("alice@example.com", "Alice", "").unwrap();
        // armor → 去 armor 头尾/Version/Comment/CRC 行取 base64 体（模拟邮件头内 keydata 形态）
        let b64_body: String = pub_a
            .lines()
            .filter(|l| {
                !l.starts_with("-----") && !l.starts_with("Version:") && !l.starts_with("Comment:") && !l.starts_with('=')
            })
            .collect::<Vec<_>>()
            .join("");
        let header = format!(
            "addr=Alice@Example.COM; prefer-encrypt=mutual; keydata={}",
            // 折行模拟真实邮件头 76 列
            fold76(&b64_body)
        );
        let info = parse_autocrypt_header(&header).unwrap();
        assert_eq!(info.addr, "alice@example.com");
        assert_eq!(info.prefer_encrypt.as_deref(), Some("mutual"));
        assert_eq!(info.key_fingerprint, fp_a);
        // 缺 addr / 缺 keydata → 错误
        assert!(parse_autocrypt_header("addr=x@y.z").is_err());
        assert!(parse_autocrypt_header("keydata=AAAA").is_err());
        assert!(parse_autocrypt_header("addr=x@y.z; keydata=!!!").is_err());
    }

    fn fold76(s: &str) -> String {
        let bytes: Vec<char> = s.chars().collect();
        bytes
            .chunks(76)
            .map(|c| c.iter().collect::<String>())
            .collect::<Vec<_>>()
            .join("\r\n ")
    }

    /// 导入规范化：任意 armor（含注释行）→ 规范化 armor 仍可解析且指纹不变。
    #[test]
    fn import_normalization_is_idempotent() {
        let (pub_a, _sec, fp_a) = generate_key_pair("norm@example.com", "N", "").unwrap();
        let (norm, fp1) = import_public_key_normalized(&pub_a).unwrap();
        let (_norm2, fp2) = import_public_key_normalized(&norm).unwrap();
        assert_eq!(fp_a, fp1);
        assert_eq!(fp1, fp2);
    }
}
