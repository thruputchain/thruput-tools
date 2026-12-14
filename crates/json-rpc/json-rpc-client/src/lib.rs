//! Typed native JSON-RPC calls over a caller-owned HTTP transport.
//!
//! [`NativeClient`] sends named parameters and preserves unsupported response values
//! through [`DecodedResponse`]. For transaction observation use
//! [`poll_receipt`]; it retains commitment and never submits again.
//!
//! Call [`install_crypto_provider`] before building the first HTTPS transport,
//! so TLS connections offer post-quantum key exchange.
//!
//! ```no_run
//! use thruput_json_rpc_client::{DecodedResponse, HttpClientBuilder, NativeClient};
//! use thruput_json_rpc_client::types::{requests::EmptyRequest, responses::ChainTip};
//!
//! async fn chain_tip() -> Result<DecodedResponse<ChainTip>, Box<dyn std::error::Error>> {
//!     thruput_json_rpc_client::install_crypto_provider()?;
//!     let http = HttpClientBuilder::default().build("http://127.0.0.1:4646")?;
//!     Ok(NativeClient::new(http).get_chain_tip(EmptyRequest {}).await?)
//! }
//! ```

pub use jsonrpsee::http_client::{HttpClient, HttpClientBuilder};
pub use native::{NativeClient, NativeClientError};
pub use thruput_json_rpc_types as types;
pub use thruput_json_rpc_types::error::native::DecodedError;
pub use thruput_json_rpc_types::responses::DecodedResponse;

pub mod native;

pub use native::receipt::{
    KnownCommitment, ReceiptEvidence, ReceiptPollCause, ReceiptPollConfig, ReceiptPollError,
    ReceiptSource, poll_receipt,
};

/// Make aws-lc-rs the process TLS provider, so HTTPS connections offer
/// post-quantum key exchange first.
///
/// Call this before building the first HTTPS client in a process: at the top
/// of `main`, or in a library just before [`HttpClientBuilder::build`]. Without
/// it, an HTTPS [`HttpClient`] installs *ring*, which offers only classical
/// groups, for every client the process builds afterwards.
///
/// Calling it again is cheap. A provider installed earlier is kept if it
/// already prefers a post-quantum group.
///
/// # Errors
///
/// A provider installed earlier prefers a classical group. The process
/// provider is set once, so no later call can correct it.
pub fn install_crypto_provider() -> Result<(), CryptoProviderError> {
    if rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .is_ok()
    {
        return Ok(());
    }
    let preferred = rustls::crypto::CryptoProvider::get_default()
        .and_then(|provider| provider.kx_groups.first())
        .map(|group| group.name());
    match preferred {
        Some(group) if is_post_quantum(group) => Ok(()),
        Some(group) => Err(CryptoProviderError {
            preferred: format!("{group:?}"),
        }),
        None => Err(CryptoProviderError {
            preferred: "no".to_owned(),
        }),
    }
}

/// ML-KEM and its hybrids, by IANA code point: a rustls release names only the
/// groups it knew when it shipped.
fn is_post_quantum(group: rustls::NamedGroup) -> bool {
    matches!(u16::from(group), 0x0200..=0x0202 | 0x11eb..=0x11ed)
}

/// The process TLS provider was installed before [`install_crypto_provider`]
/// ran and does not prefer post-quantum key exchange.
#[derive(Debug, thiserror::Error)]
#[error(
    "the process TLS provider prefers {preferred} key exchange, which is not post-quantum; \
     call install_crypto_provider before building any HTTPS client"
)]
pub struct CryptoProviderError {
    preferred: String,
}
