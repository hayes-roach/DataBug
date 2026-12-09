//! TLS for drivers built on rustls.
//!
//! Every TLS connection DataBug makes (to databases, and to download DuckDB
//! or check for updates) uses one crypto provider: aws-lc-rs, offering the
//! hybrid post-quantum key exchange X25519MLKEM768 first. Traffic recorded
//! today can't be decrypted later by a quantum computer when the server
//! supports it too; servers that don't (most databases, for now) answer with
//! plain X25519 and the connection works as before.

use std::sync::Arc;
use databug_core::SslMode;
use rustls::crypto::{aws_lc_rs, CryptoProvider};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::CertificateDer;

/// aws-lc-rs with the post-quantum hybrid first, then the classic groups.
pub(crate) fn provider() -> Arc<CryptoProvider> {
    use aws_lc_rs::kx_group::{SECP256R1, SECP384R1, X25519, X25519MLKEM768};
    Arc::new(CryptoProvider { kx_groups: vec![X25519MLKEM768, X25519, SECP256R1, SECP384R1], ..aws_lc_rs::default_provider() })
}

/// Encrypt, but don't verify the server certificate: most self-hosted
/// servers use self-signed certificates (like libpq's `sslmode=require`).
pub(crate) fn no_verify_config() -> rustls::ClientConfig {
    let provider = provider();
    rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .expect("TLS versions")
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(NoVerify(provider)))
        .with_no_client_auth()
}

/// Read PEM-encoded CA certificates from `path`.
pub(crate) fn load_ca_certs(path: &str) -> anyhow::Result<Vec<CertificateDer<'static>>> {
    let pem = std::fs::read(path).map_err(|e| anyhow::anyhow!("Failed to read CA certificate file '{path}': {e}"))?;
    let mut certs = Vec::new();
    for item in CertificateDer::pem_slice_iter(&pem) {
        let cert = item.map_err(|e| anyhow::anyhow!("Invalid PEM certificate in '{path}': {e}"))?;
        certs.push(cert);
    }
    if certs.is_empty() {
        anyhow::bail!("No PEM certificates found in '{path}'");
    }
    Ok(certs)
}

/// Require a non-empty custom CA PEM path for `SslMode::VerifyCa`.
pub(crate) fn require_ca_cert_path(ca_cert_path: Option<&str>) -> anyhow::Result<&str> {
    ca_cert_path
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow::anyhow!("Verify CA mode requires a custom CA certificate file"))
}

/// Build a `RootCertStore` trusting ONLY the certificates in `path` (no public
/// webpki or OS native roots). Used by `VerifyCa` so skipping hostname checks
/// cannot be abused with a publicly-issued certificate for an attacker's domain.
pub(crate) fn custom_only_root_cert_store(path: &str) -> anyhow::Result<rustls::RootCertStore> {
    let mut roots = rustls::RootCertStore::empty();
    for cert in load_ca_certs(path)? {
        roots.add(cert).map_err(|e| anyhow::anyhow!("Invalid CA certificate in '{path}': {e}"))?;
    }
    Ok(roots)
}

/// Build a `RootCertStore` from webpki roots, OS native roots, and an optional
/// custom CA PEM file.
pub(crate) fn root_cert_store(ca_cert_path: Option<&str>) -> anyhow::Result<rustls::RootCertStore> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let native = rustls_native_certs::load_native_certs();
    let _ = roots.add_parsable_certificates(native.certs);
    if let Some(path) = ca_cert_path.map(str::trim).filter(|s| !s.is_empty()) {
        for cert in load_ca_certs(path)? {
            roots.add(cert).map_err(|e| anyhow::anyhow!("Invalid CA certificate in '{path}': {e}"))?;
        }
    }
    Ok(roots)
}

/// Build a `rustls::ClientConfig` for `mode` and an optional custom CA PEM file.
///
/// `Disable` / `Prefer` / `Require` accept self-signed certificates for
/// backward compatibility with existing connections. `VerifyCa` requires a
/// custom CA PEM file and verifies the certificate chain exclusively against
/// that CA without requiring a hostname match. `VerifyFull` verifies both the
/// CA chain and the server hostname / SNI.
pub(crate) fn client_config(mode: SslMode, ca_cert_path: Option<&str>) -> anyhow::Result<rustls::ClientConfig> {
    match mode {
        SslMode::Disable | SslMode::Prefer | SslMode::Require => Ok(no_verify_config()),
        SslMode::VerifyCa => {
            let path = require_ca_cert_path(ca_cert_path)?;
            let roots = custom_only_root_cert_store(path)?;
            let provider = provider();
            let verifier = rustls::client::WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider.clone())
                .build()
                .map_err(|e| anyhow::anyhow!("Failed to build TLS certificate verifier: {e}"))?;
            Ok(rustls::ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .expect("TLS versions")
                .dangerous()
                .with_custom_certificate_verifier(Arc::new(VerifyCaOnly(verifier)))
                .with_no_client_auth())
        }
        SslMode::VerifyFull => {
            let roots = root_cert_store(ca_cert_path)?;
            Ok(rustls::ClientConfig::builder_with_provider(provider())
                .with_safe_default_protocol_versions()
                .expect("TLS versions")
                .with_root_certificates(roots)
                .with_no_client_auth())
        }
    }
}

/// Verifies the certificate chain against trusted roots via `WebPkiServerVerifier`,
/// skipping only hostname/SAN mismatch errors (PostgreSQL `sslmode=verify-ca`).
#[derive(Debug)]
struct VerifyCaOnly(Arc<rustls::client::WebPkiServerVerifier>);

impl rustls::client::danger::ServerCertVerifier for VerifyCaOnly {
    fn verify_server_cert(
        &self,
        end_entity: &rustls::pki_types::CertificateDer<'_>,
        intermediates: &[rustls::pki_types::CertificateDer<'_>],
        server_name: &rustls::pki_types::ServerName<'_>,
        ocsp_response: &[u8],
        now: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        match self.0.verify_server_cert(end_entity, intermediates, server_name, ocsp_response, now) {
            Ok(v) => Ok(v),
            Err(rustls::Error::InvalidCertificate(
                rustls::CertificateError::NotValidForName | rustls::CertificateError::NotValidForNameContext { .. },
            )) => Ok(rustls::client::danger::ServerCertVerified::assertion()),
            Err(e) => Err(e),
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        self.0.verify_tls12_signature(message, cert, dss)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        self.0.verify_tls13_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.0.supported_verify_schemes()
    }
}

#[derive(Debug)]
struct NoVerify(Arc<rustls::crypto::CryptoProvider>);

impl rustls::client::danger::ServerCertVerifier for NoVerify {
    fn verify_server_cert(
        &self,
        _: &rustls::pki_types::CertificateDer<'_>,
        _: &[rustls::pki_types::CertificateDer<'_>],
        _: &rustls::pki_types::ServerName<'_>,
        _: &[u8],
        _: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_CA_PEM: &str = "\
-----BEGIN CERTIFICATE-----
MIIBajCCARCgAwIBAgIUMVd/SdzDwQjV2VhUr87tTeydb+EwCgYIKoZIzj0EAwIw
GjEYMBYGA1UEAwwPRGF0YUJ1ZyBUZXN0IENBMCAXDTI2MTIwOTE5MDYwMFoYDzIx
MjYxMTE1MTkwNjAwWjAaMRgwFgYDVQQDDA9EYXRhQnVnIFRlc3QgQ0EwWTATBgcq
hkjOPQIBBggqhkjOPQMBBwNCAAQguQ6kdTbaMxdBU1iJpqVFd6YQ44K5XL4pMByf
U9vTiSAeJjfRocSy97IhoxoY0AK/bTvo/N3nfUoq+vAWH9T2ozIwMDAdBgNVHQ4E
FgQUmzahsb/rxy2TBCmzNy6L5ucES+gwDwYDVR0TAQH/BAUwAwEB/zAKBggqhkjO
PQQDAgNIADBFAiAsTKryPNO81E7H0NJWKSV7qaYsJlPuO4mEA5eVYdQpeAIhAMYV
1cRLsY5fNqkUBkGbwbZVkBjfK042w5ttsrFY4XVV
-----END CERTIFICATE-----
";

    #[test]
    fn post_quantum_first() {
        let p = super::provider();
        assert_eq!(p.kx_groups[0].name(), rustls::NamedGroup::X25519MLKEM768);
        assert!(p.kx_groups.iter().any(|g| g.name() == rustls::NamedGroup::X25519));
    }

    #[test]
    fn client_config_builds_for_all_modes() {
        for mode in [SslMode::Disable, SslMode::Prefer, SslMode::Require, SslMode::VerifyFull] {
            let cfg = client_config(mode, None);
            assert!(cfg.is_ok(), "mode {mode:?} failed: {:?}", cfg.err());
        }
        assert!(client_config(SslMode::VerifyCa, None).is_err());
        assert!(client_config(SslMode::VerifyCa, Some("")).is_err());
        assert!(client_config(SslMode::VerifyCa, Some("   ")).is_err());
    }

    #[test]
    fn custom_ca_pem_loads_for_verify_modes() {
        let path = std::env::temp_dir().join(format!("databug-test-ca-{}.pem", std::process::id()));
        std::fs::write(&path, TEST_CA_PEM).unwrap();
        let path_str = path.to_str().unwrap();

        let certs = load_ca_certs(path_str).unwrap();
        assert_eq!(certs.len(), 1);
        let custom_only = custom_only_root_cert_store(path_str).unwrap();
        assert_eq!(custom_only.len(), 1, "VerifyCa root store must trust ONLY the custom CA");
        assert!(client_config(SslMode::VerifyCa, Some(path_str)).is_ok());
        assert!(client_config(SslMode::VerifyFull, Some(path_str)).is_ok());

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn invalid_ca_cert_path_and_contents_fail() {
        let missing = "/nonexistent/databug-ca-does-not-exist.pem";
        assert!(client_config(SslMode::VerifyCa, Some(missing)).is_err());
        assert!(client_config(SslMode::VerifyFull, Some(missing)).is_err());

        let bad_path = std::env::temp_dir().join(format!("databug-test-bad-ca-{}.pem", std::process::id()));
        std::fs::write(&bad_path, "not a pem certificate").unwrap();
        let bad_str = bad_path.to_str().unwrap();
        assert!(load_ca_certs(bad_str).is_err());
        assert!(client_config(SslMode::VerifyFull, Some(bad_str)).is_err());
        let _ = std::fs::remove_file(&bad_path);
    }
}

/// A real handshake with a public server that supports post-quantum key
/// exchange (Cloudflare) agrees on X25519MLKEM768. Needs the network, so
/// it runs only when asked: `cargo test -p databug-drivers -- --ignored pq_handshake`.
#[cfg(test)]
#[tokio::test]
#[ignore]
async fn pq_handshake() {
    let cfg = Arc::new(no_verify_config());
    let tcp = tokio::net::TcpStream::connect("cloudflare.com:443").await.unwrap();
    let name = rustls::pki_types::ServerName::try_from("cloudflare.com").unwrap();
    let conn = rustls::ClientConnection::new(cfg, name).unwrap();
    let mut conn = conn;
    let mut tcp = tcp.into_std().unwrap();
    tcp.set_nonblocking(false).unwrap();
    while conn.is_handshaking() {
        conn.complete_io(&mut tcp).unwrap();
    }
    assert_eq!(conn.negotiated_key_exchange_group().map(|g| g.name()), Some(rustls::NamedGroup::X25519MLKEM768));
}
