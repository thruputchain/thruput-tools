//! Typed native JSON-RPC calls over a caller-owned HTTP transport.
//!
//! [`NativeClient`] sends named parameters and preserves unsupported response values
//! through [`DecodedResponse`]. For transaction observation use
//! [`poll_receipt`]; it retains commitment and never submits again.
//!
//! Call [`install_crypto_provider`] once, before building the first HTTPS
//! transport, so TLS connections offer post-quantum key exchange.
//!
//! ```no_run
//! use thruput_json_rpc_client::{DecodedResponse, HttpClientBuilder, NativeClient, NativeClientError};
//! use thruput_json_rpc_client::types::{requests::EmptyRequest, responses::ChainTip};
//!
//! async fn chain_tip() -> Result<DecodedResponse<ChainTip>, NativeClientError> {
//!     let http = HttpClientBuilder::default().build("http://127.0.0.1:4646")?;
//!     NativeClient::new(http).get_chain_tip(EmptyRequest {}).await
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
/// Call this once, before building the first HTTPS client in a process.
/// Without it, an HTTPS [`HttpClient`] installs *ring*, which offers only
/// classical groups, for every client the process builds afterwards.
///
/// # Panics
///
/// A TLS provider is already installed: by an earlier call, or by an HTTPS
/// client built before this one.
pub fn install_crypto_provider() {
    assert!(
        rustls::crypto::aws_lc_rs::default_provider()
            .install_default()
            .is_ok(),
        "bug: a TLS provider was already installed"
    );
}
