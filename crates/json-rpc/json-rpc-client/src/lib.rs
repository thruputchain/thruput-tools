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
//! use thruput_json_rpc_client::{DecodedResponse, HttpClientBuilder, NativeClient, NativeClientError};
//! use thruput_json_rpc_client::types::{requests::EmptyRequest, responses::ChainTip};
//!
//! async fn chain_tip() -> Result<DecodedResponse<ChainTip>, NativeClientError> {
//!     thruput_json_rpc_client::install_crypto_provider();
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

/// Make aws-lc-rs the process's default TLS provider, unless one is already
/// installed.
///
/// Call this before building the first HTTPS client in a process: at the top
/// of `main`, or in a library just before [`HttpClientBuilder::build`]. It is
/// cheap and safe to call repeatedly.
///
/// Building an HTTPS [`HttpClient`] installs *ring* as the process default when
/// none is set, and `reqwest` and `tonic` clients built afterwards use whatever
/// is installed. *ring* has no post-quantum key exchange, so without this call
/// those connections offer only classical groups. aws-lc-rs offers
/// `X25519MLKEM768` first.
///
/// A provider the embedding application installed earlier is left in place.
pub fn install_crypto_provider() {
    // An error means a provider is already installed, which is the caller's choice.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
}
