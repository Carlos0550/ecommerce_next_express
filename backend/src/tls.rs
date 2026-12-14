use std::sync::Once;

static INSTALL: Once = Once::new();

#[allow(deprecated)]
pub fn install_crypto_provider() {
    INSTALL.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}
