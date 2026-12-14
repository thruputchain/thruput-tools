//! `install_crypto_provider` called too late. This file is its own test binary
//! because the provider is process-wide and set once.
use rustls::crypto::CryptoProvider;
use thruput_json_rpc_client::{HttpClientBuilder, install_crypto_provider};

#[tokio::test]
async fn a_classical_provider_installed_first_is_an_error() {
    // With no provider set, building an HTTPS transport installs ring.
    HttpClientBuilder::default()
        .build("https://rpc.invalid")
        .expect("an https transport builds without connecting");
    let installed = CryptoProvider::get_default().expect("the transport installed a provider");
    let preferred = installed.kx_groups.first().expect("a group").name();

    let error = install_crypto_provider().expect_err("ring prefers a classical group");

    assert_eq!(
        error.to_string(),
        format!(
            "the process TLS provider prefers {preferred:?} key exchange, which is not \
             post-quantum; call install_crypto_provider before building any HTTPS client"
        )
    );
    // The earlier provider stays: the process provider is set once.
    let after = CryptoProvider::get_default().expect("a provider is installed");
    assert!(std::sync::Arc::ptr_eq(installed, after));
}
