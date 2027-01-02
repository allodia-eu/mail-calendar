//! The TLS half of the in-process servers these tests dial.

use std::sync::Arc;

use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use tokio_rustls::TlsAcceptor;

/// Accepts TLS connections as the holder of `certificate`, on the crypto provider the engine's
/// client side uses.
#[expect(
    deprecated,
    reason = "rustls deprecates ring for having no post-quantum key exchange; the engine picks the \
              provider, and a second one here would only add a crypto library to the build"
)]
pub(crate) fn acceptor(certificate: CertificateDer<'static>, key: &rcgen::KeyPair) -> TlsAcceptor {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let server = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("protocol versions")
        .with_no_client_auth()
        .with_single_cert(
            vec![certificate],
            PrivatePkcs8KeyDer::from(key.serialize_der()).into(),
        )
        .expect("server certificate and key");
    TlsAcceptor::from(Arc::new(server))
}
