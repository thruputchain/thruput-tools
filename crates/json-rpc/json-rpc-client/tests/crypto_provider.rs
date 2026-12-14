//! The process TLS provider after an HTTPS transport is built. This file is its
//! own test binary because the provider is process-wide and set once.
use rustls::{NamedGroup, crypto::CryptoProvider};
use thruput_json_rpc_client::{HttpClientBuilder, install_crypto_provider};

#[tokio::test]
async fn https_transport_keeps_post_quantum_key_exchange() {
    install_crypto_provider().expect("no provider is installed yet");

    // Building an HTTPS transport installs ring when no provider is set, which
    // would leave only classical groups. Nothing connects here.
    HttpClientBuilder::default()
        .build("https://rpc.invalid")
        .expect("an https transport builds without connecting");

    let provider = CryptoProvider::get_default().expect("a provider is installed");
    let groups: Vec<NamedGroup> = provider.kx_groups.iter().map(|g| g.name()).collect();
    assert_eq!(
        groups.first(),
        Some(&NamedGroup::X25519MLKEM768),
        "post-quantum key exchange must be the first preference, got {groups:?}"
    );

    // Idempotent, and it never replaces an installed provider.
    install_crypto_provider().expect("the installed provider prefers a post-quantum group");
    let again = CryptoProvider::get_default().expect("a provider is installed");
    assert!(std::sync::Arc::ptr_eq(provider, again));
}
