//! TLS for drivers built on rustls.
//!
//! Every TLS connection DataBug makes (to databases, and to download DuckDB
//! or check for updates) uses one crypto provider: aws-lc-rs, offering the
//! hybrid post-quantum key exchange X25519MLKEM768 first. Traffic recorded
//! today can't be decrypted later by a quantum computer when the server
//! supports it too; servers that don't (most databases, for now) answer with
//! plain X25519 and the connection works as before.

use std::sync::Arc;
use rustls::crypto::{aws_lc_rs, CryptoProvider};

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
    #[test]
    fn post_quantum_first() {
        let p = super::provider();
        assert_eq!(p.kx_groups[0].name(), rustls::NamedGroup::X25519MLKEM768);
        assert!(p.kx_groups.iter().any(|g| g.name() == rustls::NamedGroup::X25519));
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
