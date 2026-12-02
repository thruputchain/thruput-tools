//! Native `DefaultWallet` transactions for pubkey accounts.
//!
//! Deployment atomically transfers an explicit amount, installs attached code,
//! and optionally initializes that code. Callers must select a runtime supporting
//! this deployment ABI; these helpers do not discover runtime capabilities.
//! Legacy deployed wallets have their own transaction format.

use thruput_xdr::auth_token::AuthTokenNode;
use thruput_xdr::contract::{Contract, ContractEntrypointID};
use thruput_xdr::transaction::Transaction;
use thruput_xdr::types::{ContractAddress, SHA256Hash};
use xdr_common::VecM;
use xdrs::{ReadXDR, WriteXDR};

use crate::{
    BuildCallTransaction, BuildDeployTransaction, PubkeyAccount, SigningError,
    build_call_transaction, build_deploy_transaction, wallet_contract_hash,
};

/// Canonical `DefaultWallet.execute` selector.
pub const DEFAULT_WALLET_EXECUTE_ENTRYPOINT: ContractEntrypointID =
    ContractEntrypointID::new(0xc3ed_b11f_dd6d_5d58_u64.to_be_bytes());
/// Canonical `DefaultWallet.deploy` selector.
pub const DEFAULT_WALLET_DEPLOY_ENTRYPOINT: ContractEntrypointID =
    ContractEntrypointID::new(0x6be0_cb0f_6de0_917a_u64.to_be_bytes());

/// Names an auth token that `DefaultWallet.execute` forwards to a call.
///
/// The wallet checks each reference: a `Returned` reference must name an
/// earlier call, and each token can be forwarded once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ReadXDR, WriteXDR)]
#[repr(i32)]
pub enum WalletTokenRef {
    /// A token that `execute` minted: its position in the batch's mints.
    Minted(u32) = 0,
    /// A token that an earlier call returned: that call's position in the
    /// batch, and the token's position among the tokens it returned.
    Returned { call: u32, index: u32 } = 1,
}

/// One call in a `DefaultWallet.execute` batch.
#[derive(Debug, Clone, Copy)]
pub struct WalletCall<'a> {
    pub target_address: ContractAddress,
    pub target_entrypoint: ContractEntrypointID,
    pub target_calldata: &'a [u8],
    pub target_gas_limit: u64,
    /// The auth tokens the wallet forwards to this call, in order.
    pub tokens: &'a [WalletTokenRef],
}

/// Optional initialization of the newly deployed contract, called by the wallet.
/// A failed invocation rolls back funding and deployment; return bytes are discarded.
#[derive(Debug, Clone, Copy)]
pub struct WalletInitCall<'a> {
    /// Initializer method on the new contract.
    pub entrypoint: ContractEntrypointID,
    /// Gas budget for the initializer invocation.
    pub gas_limit: u64,
    /// Encoded initializer arguments.
    pub calldata: &'a [u8],
}

/// One child invocation wrapped in the native wallet's `execute` call.
#[derive(Debug, Clone, Copy)]
pub struct BuildDefaultWalletCallTransaction<'a> {
    /// Determines both the root address and its pubkey authentication claim.
    pub account: &'a PubkeyAccount,
    pub target_address: ContractAddress,
    pub target_entrypoint: ContractEntrypointID,
    pub target_calldata: &'a [u8],
    pub target_gas_limit: u64,
    pub gas_limit: u64,
    pub block_expiry_height: i64,
    /// Transaction uniquifier, independent of the pubkey account nonce.
    pub nonce: u64,
}

/// Build one native child invocation without submitting or signing it: a
/// batch of one call that mints and forwards no auth tokens.
pub fn build_default_wallet_call_transaction(
    args: BuildDefaultWalletCallTransaction<'_>,
) -> Result<Transaction, SigningError> {
    build_default_wallet_batch_transaction(BuildDefaultWalletBatchTransaction {
        account: args.account,
        mints: &[],
        calls: &[WalletCall {
            target_address: args.target_address,
            target_entrypoint: args.target_entrypoint,
            target_calldata: args.target_calldata,
            target_gas_limit: args.target_gas_limit,
            tokens: &[],
        }],
        gas_limit: args.gas_limit,
        block_expiry_height: args.block_expiry_height,
        nonce: args.nonce,
    })
}

/// Calls in one native wallet transaction, with the auth tokens the wallet
/// mints for them.
#[derive(Debug, Clone, Copy)]
pub struct BuildDefaultWalletBatchTransaction<'a> {
    /// Determines both the root address and its pubkey authentication claim.
    pub account: &'a PubkeyAccount,
    /// Auth tokens the wallet mints before the first call. A call forwards
    /// one with [`WalletTokenRef::Minted`].
    pub mints: &'a [AuthTokenNode],
    /// The calls, in order. The transaction fails if any call fails.
    pub calls: &'a [WalletCall<'a>],
    pub gas_limit: u64,
    pub block_expiry_height: i64,
    /// Transaction uniquifier, independent of the pubkey account nonce.
    pub nonce: u64,
}

/// Build one `DefaultWallet.execute` transaction without submitting or
/// signing it. The wallet, not this builder, checks the batch: its limits,
/// and that each token reference names a token it holds.
pub fn build_default_wallet_batch_transaction(
    args: BuildDefaultWalletBatchTransaction<'_>,
) -> Result<Transaction, SigningError> {
    let encode_error = |error: xdrs::WriteError| SigningError::XdrEncode(error.to_string());
    // `execute(mints, calls)`, as of hog-devnode 0.1.37: the wallet first
    // mints `mints` as auth tokens, and each call names the tokens it
    // forwards. Earlier runtimes took `calls` alone, without the `tokens`
    // field, and fail to decode this. A mint is an encoded `AuthTokenNode`,
    // as the SDK's `encode_auth_token_node` writes it.
    let mints = args
        .mints
        .iter()
        .map(xdrs::txs::encode)
        .collect::<Result<Vec<_>, _>>()
        .map_err(encode_error)?;
    let calls: Vec<_> = args
        .calls
        .iter()
        .map(|call| {
            (
                call.target_address,
                call.target_entrypoint,
                call.target_gas_limit,
                call.target_calldata,
                call.tokens,
            )
        })
        .collect();
    let calldata = xdrs::cxs::encode(&(mints, calls)).map_err(encode_error)?;
    Ok(build_call_transaction(BuildCallTransaction {
        invoked_address: args.account.address(),
        entrypoint: DEFAULT_WALLET_EXECUTE_ENTRYPOINT,
        calldata,
        gas_limit: args.gas_limit,
        block_expiry_height: args.block_expiry_height,
        nonce: args.nonce,
        auth_claim: args.account.auth_claim(),
    }))
}

/// Code deployed either from this transaction or from an earlier registration.
#[derive(Debug, Clone)]
pub enum DeploymentCode {
    /// Register this binary and deploy it in the same transaction.
    Attached(Contract),
    /// Deploy a binary that is already registered on the network.
    Registered(SHA256Hash),
}

/// Native deployment with explicit code identity.
#[derive(Debug, Clone)]
pub struct BuildDefaultWalletDeployTransaction<'a> {
    pub account: &'a PubkeyAccount,
    /// Stable 32-byte deployment salt, separate from the transaction uniquifier.
    pub deployment_nonce: SHA256Hash,
    pub code: DeploymentCode,
    /// Exact raw native token amount to transfer. Zero skips the transfer.
    pub amount: u128,
    /// Initialization at the newly deployed address within the same root frame.
    pub initializer: Option<WalletInitCall<'a>>,
    pub gas_limit: u64,
    pub block_expiry_height: i64,
    pub nonce: u64,
}

/// Build an atomic deployment with optional funding and initialization.
/// Zero skips funding. The initializer targets only the newly deployed contract.
/// This performs no submission or capability discovery and has no multi-transaction fallback.
pub fn build_default_wallet_deploy_transaction(
    args: BuildDefaultWalletDeployTransaction<'_>,
) -> Result<Transaction, SigningError> {
    let (hash, contracts_to_deploy) = match args.code {
        DeploymentCode::Attached(contract) => {
            (wallet_contract_hash(&contract)?, VecM(vec![contract]))
        }
        DeploymentCode::Registered(hash) => (hash, VecM(vec![])),
    };
    let initializer = args
        .initializer
        .map(|call| (call.entrypoint, call.gas_limit, call.calldata));
    let calldata = xdrs::cxs::encode(&(args.deployment_nonce, hash, args.amount, initializer))
        .map_err(|error| SigningError::XdrEncode(error.to_string()))?;
    Ok(build_deploy_transaction(BuildDeployTransaction {
        invoked_address: args.account.address(),
        entrypoint: DEFAULT_WALLET_DEPLOY_ENTRYPOINT,
        calldata,
        gas_limit: args.gas_limit,
        block_expiry_height: args.block_expiry_height,
        nonce: args.nonce,
        contracts_to_deploy,
        auth_claim: args.account.auth_claim(),
    }))
}

const DEFAULT_WALLET_RETURN_DECODE_LIMIT: usize = 1024;

/// Decode a successful native `execute` result for a single child call.
/// Pass return data only after checking the root receipt's success status.
/// Accepts at most 1 KiB, including collection framing. This is a local decoding
/// limit; the chain's return-buffer limit is configured independently.
pub fn decode_default_wallet_call_return(data: &[u8]) -> Result<Vec<u8>, SigningError> {
    let mut returns = decode_default_wallet_batch_return(data, 1)?;
    Ok(returns.remove(0))
}

/// Decode a successful native `execute` result into each call's return data,
/// in call order. Pass return data only after checking the root receipt's
/// success status. Accepts at most 1 KiB per call (1 KiB for no calls),
/// including collection framing. This is a local decoding limit; the chain's return-buffer limit
/// is configured independently.
pub fn decode_default_wallet_batch_return(
    data: &[u8],
    calls: usize,
) -> Result<Vec<Vec<u8>>, SigningError> {
    if data.len() > DEFAULT_WALLET_RETURN_DECODE_LIMIT.saturating_mul(calls.max(1)) {
        return Err(SigningError::XdrDecode(
            "native wallet return exceeds decoder buffer limit".into(),
        ));
    }
    let returns: Vec<Vec<u8>> =
        xdrs::cxs::decode(data).map_err(|error| SigningError::XdrDecode(error.to_string()))?;
    if returns.len() != calls {
        return Err(SigningError::UnexpectedWalletReturnCount(returns.len()));
    }
    Ok(returns)
}
