//! `install_crypto_provider` called too late. This file is its own test binary
//! because the provider is process-wide and set once.
use thruput_json_rpc_client::{HttpClientBuilder, install_crypto_provider};

#[tokio::test]
#[should_panic(expected = "bug: a TLS provider was already installed")]
async fn installing_after_an_https_transport_panics() {
    // With no provider set, building an HTTPS transport installs ring.
    HttpClientBuilder::default()
        .build("https://rpc.invalid")
        .expect("an https transport builds without connecting");

    install_crypto_provider();
}
