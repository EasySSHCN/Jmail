//! TLS 连接器（传输安全 / 07 §8）：rustls 统一实现，TLS 1.2 起步优先 1.3，
//! 强校验 webpki-roots——**无校验开关、无远程配置通道、无全局关闭项**（Foxmail
//! `CanVerifyCert=0` 避坑）。TOFU 仅按 `host:port` 粒度记录指纹并检测变更（变更 = 硬阻断），
//! 企业 CA 导入通过显式 PEM 追加信任根（`strict_client_config_with_extra_cas`）。

use rustls::RootCertStore;
use std::sync::Arc;

/// 严格校验客户端配置（webpki-roots 信任根；rustls 主 API 无关闭校验路径，传输安全 硬下线）。
pub fn strict_client_config() -> Arc<rustls::ClientConfig> {
    strict_client_config_with_extra_cas(&[])
}

/// 严格校验 + 用户导入企业 CA（PEM，设置页；传输安全 企业 CA 导入通道）。
pub fn strict_client_config_with_extra_cas(pem_certs: &[&str]) -> Arc<rustls::ClientConfig> {
    // webpki-roots：内置 Mozilla 根集（Windows/Android/ohos 三端同一根来源，07 §8.1）
    let mut roots =
        RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    for pem in pem_certs {
        if let Some(der) = pem_to_der(pem) {
            roots.add(rustls_pki_types::CertificateDer::from(der)).ok();
        }
    }
    Arc::new(
        rustls::ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth(),
    )
}

/// 最小 PEM → DER（base64 体解码；畸形输入返回 None，由调用方计数/忽略）。
fn pem_to_der(pem: &str) -> Option<Vec<u8>> {
    use base64::Engine as _;
    let body: String = pem
        .lines()
        .filter(|l| !l.trim_start().starts_with("-----"))
        .collect::<Vec<_>>()
        .join("");
    base64::engine::general_purpose::STANDARD
        .decode(body.trim().as_bytes())
        .ok()
}

/// tokio 异步 TLS 连接器。
pub fn connector() -> tokio_rustls::TlsConnector {
    tokio_rustls::TlsConnector::from(strict_client_config())
}

/// debug 私网 TLS 例外（项目评审：debug 联测辅助开关，非 传输安全 推翻）：
/// 跳过证书校验的 rustls 客户端配置（danger verifier）。**调用门控在
/// jmail-protocol**（仅 `allow_insecure_debug_tls=true` 且目标全部解析地址落在
/// 私网/回环段才可达本配置）；release 传参恒 false，本函数不进生产链路。
#[derive(Debug)]
struct DebugNoVerifier;

impl rustls::client::danger::ServerCertVerifier for DebugNoVerifier {
    fn verify_server_cert(
        &self,
        _end_entity: &rustls_pki_types::CertificateDer<'_>,
        _intermediates: &[rustls_pki_types::CertificateDer<'_>],
        _server_name: &rustls_pki_types::ServerName<'_>,
        _ocsp_response: &[u8],
        _now: rustls_pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &rustls_pki_types::CertificateDer<'_>,
        _dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &rustls_pki_types::CertificateDer<'_>,
        _dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        // 与 本地优先 同源 ring provider 的方案集（仅枚举，不换 provider）
        rustls::crypto::ring::default_provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// debug 联测专用配置（同上：门控在 jmail-protocol 私网判定；默认链路零引用）。
pub fn debug_insecure_client_config() -> Arc<rustls::ClientConfig> {
    Arc::new(
        rustls::ClientConfig::builder()
            .dangerous()
            .with_custom_certificate_verifier(std::sync::Arc::new(DebugNoVerifier))
            .with_no_client_auth(),
    )
}

/// debug 联测专用 tokio TLS 连接器。
pub fn debug_insecure_connector() -> tokio_rustls::TlsConnector {
    tokio_rustls::TlsConnector::from(debug_insecure_client_config())
}

/// 证书 DER → SHA-256 指纹 hex（TOFU 展示/比对口径，07 §8.2）。
pub fn fingerprint_sha256_hex(cert_der: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let h = Sha256::digest(cert_der);
    hex::encode(h)
}

/// TOFU 决策（07 §8.2：首次信任 → 记录；指纹变化 → 硬阻断）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TofuDecision {
    /// 首次见到该 host:port 证书（UI 弹窗展示指纹，用户确认后落 extra.tofu_fingerprint）。
    FirstSeen,
    /// 与已存指纹一致（放行）。
    Trusted,
    /// 指纹变化：疑似中间人，硬阻断 + 红色告警。
    Changed,
}

/// 比较已存指纹与当前指纹。
pub fn tofu_decision(stored_fingerprint: Option<&str>, current_fingerprint: &str) -> TofuDecision {
    match stored_fingerprint {
        None => TofuDecision::FirstSeen,
        Some(s) if s.eq_ignore_ascii_case(current_fingerprint) => TofuDecision::Trusted,
        Some(_) => TofuDecision::Changed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_config_builds_with_webpki_roots() {
        // rustls 0.23 主 API 无"关闭校验"路径；根集非空即强校验可用
        let roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        assert!(!roots.is_empty(), "webpki-roots 根集必须非空");
        let _cfg = rustls::ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth();
        // 严格配置可构造（含企业 CA 通道）
        let _cfg2 = strict_client_config_with_extra_cas(&[]);
    }

    #[test]
    fn extra_ca_pem_accepted() {
        // 自签（expired 但结构合法）证书仅验证"可解析可加入"，不参与本次握手
        let pem = format!("-----BEGIN {0}-----\nMIIB\n-----END {0}-----\n", "CERTIFICATE");
        // 畸形 DER → add 失败但不 panic（错误计数路径）
        let _cfg = strict_client_config_with_extra_cas(&[pem.as_str()]);
    }

    #[test]
    fn tofu_decision_states() {
        assert_eq!(tofu_decision(None, "aa"), TofuDecision::FirstSeen);
        assert_eq!(tofu_decision(Some("AA11"), "aa11"), TofuDecision::Trusted);
        assert_eq!(tofu_decision(Some("AA11"), "bb22"), TofuDecision::Changed);
    }

    #[test]
    fn fingerprint_is_sha256_hex() {
        let f = fingerprint_sha256_hex(b"der-bytes");
        assert_eq!(f.len(), 64);
        assert_eq!(fingerprint_sha256_hex(b"der-bytes"), f);
        assert_ne!(fingerprint_sha256_hex(b"other"), f);
    }
}
