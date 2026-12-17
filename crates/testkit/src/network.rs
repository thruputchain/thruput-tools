//! The network a scenario runs against: how to reach it ([`NetworkConfig`])
//! and the live handle agents use ([`Network`]).

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use thruput_node_supervisor::{BlockDriverConfig, BlockDriverMode, LogLevel};

use thruput_json_rpc_client::native::{
    NativeClient, NativeClientError,
    receipt::{ReceiptPollConfig, poll_receipt},
};
use thruput_json_rpc_client::{HttpClient, HttpClientBuilder};
use thruput_json_rpc_types::runtime_manifest::RuntimeManifest;
use thruput_json_rpc_types::transaction::TxHash;
use thruput_json_rpc_types::{
    BlockHeight, NetworkHash,
    error::native::codes,
    requests::{self, EmptyRequest, EventQuery, TransactionQuery},
    responses::{
        BlockDriverStatus, ChainTip, DecodedResponse, EventPage, SimulationResult, StorageResult,
        TransactionReceipt, TransactionStatus,
    },
};
use thruput_json_rpc_types::{base58::Base58, hex::HexBytes};
use thruput_xdr::contract::ContractEntrypointID;
use thruput_xdr::types::{ContractAddress, TimePoint};

use crate::error::{Result, TestkitError};

const RECEIPT_POLL_INTERVAL: Duration = Duration::from_millis(250);
const RECEIPT_TIMEOUT: Duration = Duration::from_secs(10);
/// Retry budget for a read below the floor: `stateHeightUnavailable` from a
/// pre-14.6.1 server, or a `getStorage` answer from an older state.
const READ_FLOOR_WAIT: Duration = Duration::from_secs(2);
const READ_FLOOR_RETRY_INTERVAL: Duration = Duration::from_millis(25);
const PENDING_POLL_INTERVAL: Duration = Duration::from_millis(25);
const PENDING_POLL_ATTEMPTS: usize = 400; // ~10 seconds at the interval above.

/// A cheap, cloneable handle onto the target network.
///
/// Chain verbs return [`TestkitError::Offline`] when the scenario has no live
/// target. [`Network::client`] exposes the underlying typed JSON-RPC client as
/// an escape hatch for methods this handle does not wrap.
#[derive(Clone)]
pub struct Network {
    inner: Arc<NetworkInner>,
}

/// A submitted transaction whose pending status and receipt can be awaited separately.
#[derive(Debug, Clone)]
#[must_use = "submitted transactions should be awaited or intentionally retained"]
pub struct SubmittedTransaction {
    network: Network,
    tx_hash: TxHash,
    tx_hex: String,
}

impl SubmittedTransaction {
    pub(crate) fn new(network: Network, tx_hash: TxHash, tx_hex: String) -> Self {
        Self {
            network,
            tx_hash,
            tx_hex,
        }
    }

    /// Signed bytes retained for reconciliation of the original attempt.
    pub fn signed_transaction(&self) -> &str {
        &self.tx_hex
    }

    /// Canonical transaction hash computed before submission.
    pub fn tx_hash(&self) -> TxHash {
        self.tx_hash
    }

    /// Wait until the scheduler reports this transaction as pending.
    pub async fn await_pending(&self) -> Result<()> {
        self.network.await_pending(self.tx_hash).await
    }

    /// Wait until the indexer exposes this transaction's receipt.
    pub async fn await_receipt(&self) -> Result<TransactionReceipt> {
        self.network.await_receipt(self.tx_hash).await
    }
}

#[derive(Debug, PartialEq, Eq)]
struct FundingEvidence {
    tx_hash: TxHash,
    signed_transaction: HexBytes,
}

#[derive(Debug)]
struct LocalFundingAttempt {
    request: requests::FundAccountRequest,
    admitted: Option<thruput_json_rpc_types::responses::FundingSubmission>,
    evidence: Option<FundingEvidence>,
}

impl LocalFundingAttempt {
    fn retained_evidence(&self) -> Option<Box<(TxHash, HexBytes)>> {
        self.evidence
            .as_ref()
            .map(|e| Box::new((e.tx_hash, e.signed_transaction.clone())))
    }

    fn accept_response(
        &mut self,
        response: &thruput_json_rpc_types::responses::FundingSubmission,
    ) -> Result<()> {
        validate_funding_response(response, &self.request).map_err(|error| {
            TestkitError::InvalidFundingResponse {
                response: Box::new(response.clone()),
                retained: self.retained_evidence(),
                detail: error.to_string(),
            }
        })?;
        let evidence = FundingEvidence {
            tx_hash: response.transaction_hash,
            signed_transaction: response.signed_transaction.clone(),
        };
        if self
            .evidence
            .as_ref()
            .is_some_and(|original| original != &evidence)
        {
            return Err(TestkitError::InvalidFundingResponse {
                response: Box::new(response.clone()),
                retained: self.retained_evidence(),
                detail: "local funding replaced retained signed evidence".into(),
            });
        }
        self.admitted = Some(response.clone());
        Ok(())
    }

    fn retain_error_evidence(&mut self, error: &NativeClientError) -> Result<()> {
        use thruput_json_rpc_types::error::native::{DecodedError, ErrorData};
        if let NativeClientError::Application { data, .. } = error
            && let DecodedError::Known { data, .. } = data.as_ref()
        {
            let (tx_hash, signed_transaction) = match data.as_ref() {
                ErrorData::LocalFundingUnresolved {
                    transaction_hash,
                    signed_transaction,
                    ..
                } => (*transaction_hash, signed_transaction.clone()),
                ErrorData::FundingAttemptStopped(stopped) => {
                    let (Some(hash), Some(bytes)) =
                        (stopped.transaction_hash, &stopped.signed_transaction)
                    else {
                        return Ok(());
                    };
                    (hash, bytes.clone())
                }
                _ => return Ok(()),
            };
            let evidence = FundingEvidence {
                tx_hash,
                signed_transaction,
            };
            validate_funding_evidence(&evidence)?;
            if self
                .evidence
                .as_ref()
                .is_some_and(|original| original != &evidence)
            {
                return Err(TestkitError::signing(
                    "local funding replaced retained signed evidence",
                ));
            }
            self.evidence = Some(evidence);
        }
        Ok(())
    }
}

struct NetworkInner {
    rpc_url: Option<String>,
    client: Option<NativeClient<HttpClient>>,
    network_hash: Option<NetworkHash>,
    faucet: tokio::sync::Mutex<Option<crate::manifest::TestAccount>>,
    local_faucet: Option<ContractAddress>,
    local_funding:
        tokio::sync::Mutex<std::collections::HashMap<ContractAddress, LocalFundingAttempt>>,
    /// Highest committed block height this handle has seen in a receipt or a
    /// produced block; 0 before any. Contract and storage reads use it as
    /// their freshness floor, so a read after a block or receipt never runs on
    /// an older state.
    observed_height: AtomicI64,
}

impl fmt::Debug for Network {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Network")
            .field("rpc_url", &self.inner.rpc_url)
            .field("online", &self.inner.client.is_some())
            .finish_non_exhaustive()
    }
}

impl Network {
    /// Connect to a live target, require it to serve the manifest's network, and
    /// retain its explicit bootstrap faucet adapter.
    pub(crate) async fn connect(rpc_url: &str, manifest: &RuntimeManifest) -> Result<Self> {
        // A test process has no `main` of ours to do this, and connects many times.
        static TLS_PROVIDER: std::sync::Once = std::sync::Once::new();
        TLS_PROVIDER.call_once(thruput_json_rpc_client::install_crypto_provider);
        let transport = HttpClientBuilder::default()
            .build(rpc_url)
            .map_err(|e| TestkitError::rpc("connect", e))?;
        let client = NativeClient::new(transport);
        thruput_client::check_endpoint(
            &client,
            &[
                "getNetworkInfo",
                "sendTransaction",
                "getTransactionStatus",
                "getTransactionReceipt",
            ],
        )
        .await
        .map_err(TestkitError::native)?;
        thruput_client::validate_network(&client, &manifest.network_hash.to_network_hash())
            .await
            .map_err(|error| match error {
                thruput_client::NativeRpcError::NetworkMismatch { .. } => TestkitError::Manifest {
                    field: "networkHash",
                    detail: format!("{error} at {rpc_url}"),
                },
                error => TestkitError::native(error),
            })?;
        Ok(Self {
            inner: Arc::new(NetworkInner {
                rpc_url: Some(rpc_url.to_owned()),
                client: Some(client),
                network_hash: Some(Base58(manifest.network_hash.to_network_hash().into_inner())),
                faucet: tokio::sync::Mutex::new(crate::manifest::derive_faucet(manifest)?),
                local_faucet: local_faucet(manifest)?,
                local_funding: tokio::sync::Mutex::new(std::collections::HashMap::new()),
                observed_height: AtomicI64::new(0),
            }),
        })
    }

    /// A handle with no live target; every chain verb reports [`TestkitError::Offline`].
    pub(crate) fn offline() -> Self {
        Self {
            inner: Arc::new(NetworkInner {
                rpc_url: None,
                client: None,
                network_hash: None,
                faucet: tokio::sync::Mutex::new(None),
                local_faucet: None,
                local_funding: tokio::sync::Mutex::new(std::collections::HashMap::new()),
                observed_height: AtomicI64::new(0),
            }),
        }
    }

    /// The public JSON-RPC URL, when the target has one.
    pub fn rpc_url(&self) -> Option<&str> {
        self.inner.rpc_url.as_deref()
    }

    /// The underlying typed JSON-RPC client, for methods this handle does not wrap.
    pub fn client(&self) -> Option<&NativeClient<HttpClient>> {
        self.inner.client.as_ref()
    }

    /// Current chain tip.
    pub async fn chain_tip(&self) -> Result<ChainTip> {
        known(
            self.require_client("getChainTip")?
                .get_chain_tip(EmptyRequest {})
                .await,
            "getChainTip",
        )
    }

    /// Submit a pre-signed transaction once, verifying the returned identity.
    pub async fn submit_raw(&self, tx_hex: String) -> Result<TxHash> {
        let bytes = thruput_json_rpc_types::hex::decode_prefixed_hex(&tx_hex)
            .map_err(TestkitError::signing)?;
        let signed: thruput_xdr::transaction::SignedTransaction =
            xdrs::txs::decode(&bytes).map_err(TestkitError::signing)?;
        let hash = TxHash(Base58(
            thruput_signing::transaction_hash(&signed.tx).map_err(TestkitError::signing)?,
        ));
        let canonical = thruput_json_rpc_types::hex::prefixed_hex(&bytes);
        crate::account::submit_signed(self, hash, &canonical).await?;
        Ok(hash)
    }

    /// Fetch a transaction receipt if it is already available.
    pub async fn receipt(&self, tx_hash: TxHash) -> Result<Option<TransactionReceipt>> {
        let receipt: Option<TransactionReceipt> = known(
            self.require_client("getTransactionReceipt")?
                .get_transaction_receipt(TransactionQuery {
                    transaction_hash: tx_hash,
                })
                .await,
            "getTransactionReceipt",
        )?;
        if let Some(observed) = &receipt
            && observed.transaction_hash != tx_hash
        {
            return Err(TestkitError::ReceiptHashMismatch {
                expected: tx_hash,
                receipt: Box::new(observed.clone()),
            });
        }
        if let Some(receipt) = &receipt {
            self.observe_height(receipt.block_height.as_blocks());
        }
        if receipt
            .as_ref()
            .is_some_and(|r| r.transaction_hash == tx_hash)
        {
            self.inner.local_funding.lock().await.retain(|_, attempt| {
                !attempt
                    .admitted
                    .as_ref()
                    .is_some_and(|admitted| admitted.transaction_hash == tx_hash)
                    && !attempt
                        .evidence
                        .as_ref()
                        .is_some_and(|evidence| evidence.tx_hash == tx_hash)
            });
        }
        Ok(receipt)
    }

    /// Read-only receipt wait. Errors retain commitment and advisory status evidence;
    /// no status authorizes resubmission or proves that execution cannot occur.
    pub async fn await_receipt(&self, tx_hash: TxHash) -> Result<TransactionReceipt> {
        let client = self.require_client("getTransactionReceipt")?;
        let network_hash = self.inner.network_hash.ok_or(TestkitError::Offline {
            operation: "getTransactionReceipt",
        })?;
        let receipt = poll_receipt(
            client,
            network_hash,
            tx_hash,
            None,
            ReceiptPollConfig {
                timeout: RECEIPT_TIMEOUT,
                interval: RECEIPT_POLL_INTERVAL,
            },
            std::future::pending(),
        )
        .await
        .map_err(|source| TestkitError::ReceiptWait {
            source: Box::new(source),
        })?;
        self.observe_height(receipt.block_height.as_blocks());
        self.inner.local_funding.lock().await.retain(|_, attempt| {
            !attempt
                .admitted
                .as_ref()
                .is_some_and(|r| r.transaction_hash == tx_hash)
                && !attempt
                    .evidence
                    .as_ref()
                    .is_some_and(|r| r.tx_hash == tx_hash)
        });
        Ok(receipt)
    }

    /// Fetch a transaction's advisory status.
    pub async fn transaction_status(&self, tx_hash: TxHash) -> Result<TransactionStatus> {
        known(
            self.require_client("getTransactionStatus")?
                .get_transaction_status(TransactionQuery {
                    transaction_hash: tx_hash,
                })
                .await,
            "getTransactionStatus",
        )
    }

    /// Wait until the scheduler reports a submitted transaction as pending.
    ///
    /// A successful submit RPC confirms admission, not nomination. Manual
    /// block tests should await this barrier before requesting nomination.
    /// If the transaction commits before `Pending` is observed, this returns
    /// [`TestkitError::TransactionNotPending`] because the requested nomination
    /// boundary has already passed.
    pub async fn await_pending(&self, tx_hash: TxHash) -> Result<()> {
        self.await_pending_inner(tx_hash).await
    }

    async fn await_pending_inner(&self, tx_hash: TxHash) -> Result<()> {
        let mut last_status = TransactionStatus::Unknown {};
        for _ in 0..PENDING_POLL_ATTEMPTS {
            let status = self.transaction_status(tx_hash).await?;
            match classify_pending_status(&status) {
                PendingStatusClassification::Ready => return Ok(()),
                PendingStatusClassification::Retry => {
                    last_status = status;
                    tokio::time::sleep(PENDING_POLL_INTERVAL).await;
                }
                PendingStatusClassification::Terminal => {
                    return Err(TestkitError::TransactionNotPending {
                        tx_hash: format!("{tx_hash:?}"),
                        status: Box::new(status),
                    });
                }
            }
        }
        Err(TestkitError::PendingTimeout {
            tx_hash: format!("{tx_hash:?}"),
            last_status: Box::new(last_status),
        })
    }

    /// Produce one block now; it can be empty. The block's timepoint follows
    /// the node's block clock.
    ///
    /// Block control works on a local node (`thruput node` or a harness-owned
    /// one) in every block driver mode. Hosted networks do not offer it.
    pub async fn produce_block(&self) -> Result<ProducedBlock> {
        self.produce(None).await
    }

    /// Produce one block now at `timepoint`, in Unix nanoseconds. Later blocks
    /// continue from it. Blocks only move forward in time, so `timepoint` must
    /// be at or after the chain tip's.
    pub async fn produce_block_at(&self, timepoint: TimePoint) -> Result<ProducedBlock> {
        self.produce(Some(timepoint)).await
    }

    /// Produce `count` blocks now, in order, from 1 to
    /// [`MAX_PRODUCE_BLOCKS`](requests::MAX_PRODUCE_BLOCKS). With an
    /// `interval`, each block after the first is exactly `interval` later.
    pub async fn produce_blocks(
        &self,
        count: u32,
        interval: Option<Duration>,
    ) -> Result<Vec<ProducedBlock>> {
        const METHOD: &str = "dev_produceBlocks";
        let request = requests::ProduceBlocksRequest {
            count,
            interval_nanoseconds: interval.map(|d| nanos(METHOD, d)).transpose()?,
        };
        let produced = known(
            self.require_client(METHOD)?.produce_blocks(request).await,
            METHOD,
        )?;
        let blocks: Vec<ProducedBlock> = produced
            .blocks
            .into_iter()
            .map(ProducedBlock::from)
            .collect();
        if let Some(last) = blocks.last() {
            self.observe_height(last.height);
        }
        Ok(blocks)
    }

    /// Give the next block exactly `timepoint`. Later blocks continue from it.
    /// Returns the timepoint the next block will receive.
    pub async fn set_next_block_timepoint(&self, timepoint: TimePoint) -> Result<TimePoint> {
        const METHOD: &str = "dev_setNextBlockTimepoint";
        let request = requests::SetNextBlockTimepointRequest {
            block_timepoint: timepoint,
        };
        known(
            self.require_client(METHOD)?
                .set_next_block_timepoint(request)
                .await,
            METHOD,
        )
        .map(|clock| clock.next_block_timepoint)
    }

    /// Move the block clock forward by `duration` for every later block. No
    /// block is produced. Returns the timepoint the next block would receive.
    pub async fn increase_time(&self, duration: Duration) -> Result<TimePoint> {
        const METHOD: &str = "dev_increaseTime";
        let request = requests::IncreaseTimeRequest {
            nanoseconds: nanos(METHOD, duration)?,
        };
        known(
            self.require_client(METHOD)?.increase_time(request).await,
            METHOD,
        )
        .map(|clock| clock.next_block_timepoint)
    }

    /// Give blocks without a pinned timepoint their parent's timepoint plus
    /// `step`, instead of the wall clock; `None` follows the wall clock again.
    /// [`Duration::ZERO`] freezes the clock, so every block until the next
    /// pin or time increase carries the same timepoint. Returns the timepoint
    /// the next block would receive now.
    ///
    /// To start a harness-owned node with a step, set
    /// [`BlockDriverConfig::with_time_step`] on [`LocalNetworkConfig::block_driver`].
    pub async fn set_block_time_step(&self, step: Option<Duration>) -> Result<TimePoint> {
        const METHOD: &str = "dev_setBlockTimeStep";
        let request = requests::SetBlockTimeStepRequest {
            step_nanoseconds: step.map(|step| nanos(METHOD, step)).transpose()?,
        };
        known(
            self.require_client(METHOD)?
                .set_block_time_step(request)
                .await,
            METHOD,
        )
        .map(|clock| clock.next_block_timepoint)
    }

    /// Change how the node produces blocks. An `interval` replaces the one
    /// used in interval mode.
    pub async fn set_block_driver(
        &self,
        mode: BlockDriverMode,
        interval: Option<Duration>,
    ) -> Result<BlockDriverStatus> {
        const METHOD: &str = "dev_setBlockDriver";
        let mode = match mode {
            BlockDriverMode::Instant => requests::BlockDriverMode::Instant,
            BlockDriverMode::Interval => requests::BlockDriverMode::Interval,
            BlockDriverMode::Manual => requests::BlockDriverMode::Manual,
            _ => return Err(invalid_argument(METHOD, "unsupported block driver mode")),
        };
        let interval_milliseconds = interval.map(whole_millis).transpose()?;
        known(
            self.require_client(METHOD)?
                .set_block_driver(requests::SetBlockDriverRequest {
                    mode,
                    interval_milliseconds,
                })
                .await,
            METHOD,
        )
    }

    async fn produce(&self, block_timepoint: Option<TimePoint>) -> Result<ProducedBlock> {
        const METHOD: &str = "dev_produceBlock";
        let block = known(
            self.require_client(METHOD)?
                .produce_block(requests::ProduceBlockRequest { block_timepoint })
                .await,
            METHOD,
        )
        .map(ProducedBlock::from)?;
        self.observe_height(block.height);
        Ok(block)
    }

    /// Record a committed block height seen in a receipt or a produced block.
    fn observe_height(&self, height: i64) {
        self.inner
            .observed_height
            .fetch_max(height, Ordering::AcqRel);
    }

    /// The freshness floor for contract and storage reads: the highest
    /// committed height this handle has seen, if any.
    fn read_floor(&self) -> Option<BlockHeight> {
        let height = self.inner.observed_height.load(Ordering::Acquire);
        (height > 0).then_some(BlockHeight::from_blocks(height))
    }

    /// Read one latest-committed storage item at `address`/`key`.
    ///
    /// Reads a state at least as new as the highest block this handle has
    /// seen. `getStorage` takes no floor, so an answer from an older state is
    /// read again briefly, and fails if the state does not catch up.
    pub async fn get_storage_at(
        &self,
        address: ContractAddress,
        key: &[u8],
    ) -> Result<StorageResult> {
        const METHOD: &str = "getStorage";
        let client = self.require_client(METHOD)?;
        let floor = self.read_floor();
        let request = requests::StorageQuery {
            address: Base58(address),
            key: HexBytes(key.to_vec()),
        };
        let result = read_until_floor(
            || client.get_storage(request.clone()),
            |result| {
                floor
                    .as_ref()
                    .is_some_and(|floor| storage_below_floor(result, *floor))
            },
        )
        .await;
        let storage = known(result, METHOD)?;
        if let Some(floor) = floor
            && storage.state_block_height.as_blocks() < floor.as_blocks()
        {
            return Err(TestkitError::rpc(
                METHOD,
                format!(
                    "state at block {} is below block {} this handle has seen",
                    storage.state_block_height.as_blocks(),
                    floor.as_blocks()
                ),
            ));
        }
        Ok(storage)
    }

    /// Simulate a contract call through `simulateInvocation`.
    ///
    /// `caller` sets the simulated `msg.sender`; pass an agent's own address to
    /// read state keyed by that caller.
    ///
    /// Runs on a state at least as new as the highest block this handle has
    /// seen; a server that is behind is retried briefly.
    pub async fn view_call(
        &self,
        contract: ContractAddress,
        entrypoint: ContractEntrypointID,
        calldata: &[u8],
        caller: Option<ContractAddress>,
    ) -> Result<SimulationResult> {
        const METHOD: &str = "simulateInvocation";
        let client = self.require_client(METHOD)?;
        let min_state_block_height = self.read_floor();
        let request = requests::SimulateInvocationRequest {
            assumed_auth: None,
            min_state_block_height,
            address: Base58(contract),
            entrypoint: HexBytes(entrypoint.into_inner().to_vec()),
            calldata: HexBytes(calldata.to_vec()),
            caller: caller.map(Base58),
            gas_limit: None,
        };
        let has_floor = min_state_block_height.is_some();
        let result = read_until_floor(
            || client.simulate_invocation(request.clone()),
            |result| has_floor && below_floor(result),
        )
        .await;
        known(result, METHOD)
    }

    /// Query events using native opaque pagination cursors.
    pub async fn get_events(&self, query: EventQuery) -> Result<EventPage> {
        known(
            self.require_client("getEvents")?.get_events(query).await,
            "getEvents",
        )
    }

    pub(crate) async fn submit_fund(
        &self,
        recipient: ContractAddress,
        amount: u128,
    ) -> Result<SubmittedTransaction> {
        self.require_client("fund")?;
        if let Some(faucet) = self.inner.local_faucet {
            return self.submit_local_fund(recipient, amount, faucet).await;
        }
        let calldata = thruput_signing::native_token_transfer_calldata(&recipient, amount)
            .map_err(TestkitError::signing)?;
        let faucet = self.inner.faucet.lock().await;
        let faucet = faucet.as_ref().ok_or(TestkitError::MissingFaucet)?;
        // The bootstrap faucet is shared across scenarios and processes. Its
        // funding transactions must not replay a deterministic scenario nonce.
        let mut nonce = [0; 8];
        getrandom::fill(&mut nonce).map_err(|error| {
            TestkitError::signing(format!("generate faucet transaction nonce: {error}"))
        })?;
        let (tx_hash, tx_hex) = crate::account::prepare_call(
            faucet,
            thruput_xdr::genesis_addresses::ADDRESS_NATIVE_TOKEN,
            thruput_signing::NATIVE_TOKEN_TRANSFER_ENTRYPOINT,
            &calldata,
            u64::from_le_bytes(nonce),
        )?;
        crate::account::submit_signed(self, tx_hash, &tx_hex).await?;
        Ok(SubmittedTransaction::new(self.clone(), tx_hash, tx_hex))
    }

    // Pending intent is retained on this Network handle before sending. Callers
    // retry on the same handle after uncertainty. Admission and signed bytes are
    // retained until an authoritative receipt, including cancellation of fund().
    async fn submit_local_fund(
        &self,
        recipient: ContractAddress,
        amount: u128,
        faucet: ContractAddress,
    ) -> Result<SubmittedTransaction> {
        use thruput_json_rpc_types::{airdrop::ClientNonce, requests::FundAccountRequest};
        if amount == 0 {
            return Err(TestkitError::signing("funding amount must be positive"));
        }
        let mut pending = self.inner.local_funding.lock().await;
        if let Some(request) = pending.get(&recipient) {
            if request.request.raw_amount != amount {
                return Err(TestkitError::FundingRequestMismatch { recipient });
            }
        } else {
            let mut nonce = [0; 16];
            getrandom::fill(&mut nonce).map_err(TestkitError::signing)?;
            pending.insert(
                recipient,
                LocalFundingAttempt {
                    request: FundAccountRequest {
                        recipient: Base58(recipient),
                        raw_amount: amount,
                        faucet: Base58(faucet),
                        client_nonce: ClientNonce::new(nonce.to_vec())
                            .map_err(TestkitError::signing)?,
                    },
                    admitted: None,
                    evidence: None,
                },
            );
        }
        let attempt = pending
            .get(&recipient)
            .expect("bug: retained funding intent");
        let request = attempt.request.clone();
        let response = if let Some(response) = &attempt.admitted {
            response.clone()
        } else {
            match self
                .require_client("fund")?
                .fund_account(request.clone())
                .await
            {
                Ok(response) => known(Ok(response), "dev_fundAccount")?,
                Err(error) => {
                    let attempt = pending
                        .get_mut(&recipient)
                        .expect("bug: retained funding intent");
                    if let Err(invalid) = attempt.retain_error_evidence(&error) {
                        return Err(TestkitError::InvalidFundingEvidence {
                            detail: invalid.to_string(),
                            retained: attempt.retained_evidence(),
                            source: Box::new(error),
                        });
                    }
                    return Err(match &attempt.evidence {
                        Some(evidence) => TestkitError::Submission {
                            tx_hash: evidence.tx_hash,
                            signed_transaction: thruput_json_rpc_types::hex::prefixed_hex(
                                &evidence.signed_transaction.0,
                            ),
                            detail: error.to_string(),
                            source: Box::new(error),
                        },
                        None => TestkitError::NativeCall {
                            method: "dev_fundAccount",
                            source: Box::new(error),
                        },
                    });
                }
            }
        };
        pending
            .get_mut(&recipient)
            .expect("bug: retained funding intent")
            .accept_response(&response)?;
        Ok(SubmittedTransaction::new(
            self.clone(),
            response.transaction_hash,
            thruput_json_rpc_types::hex::prefixed_hex(&response.signed_transaction.0),
        ))
    }

    pub(crate) fn require_client(
        &self,
        operation: &'static str,
    ) -> Result<&NativeClient<HttpClient>> {
        self.inner
            .client
            .as_ref()
            .ok_or(TestkitError::Offline { operation })
    }
}

/// A block a local node produced on request.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ProducedBlock {
    /// The block's height.
    pub height: i64,
    /// The block's timepoint in Unix nanoseconds, as contracts read it.
    pub timepoint: TimePoint,
}

impl From<thruput_json_rpc_types::responses::ProducedBlock> for ProducedBlock {
    fn from(block: thruput_json_rpc_types::responses::ProducedBlock) -> Self {
        Self {
            height: block.block_height.as_blocks(),
            timepoint: block.block_timepoint,
        }
    }
}

fn nanos(method: &'static str, duration: Duration) -> Result<u64> {
    u64::try_from(duration.as_nanos())
        .map_err(|_| invalid_argument(method, "duration does not fit u64 nanoseconds"))
}

/// The node takes the driver interval in whole milliseconds. Refuse a
/// fraction rather than round it silently.
fn whole_millis(interval: Duration) -> Result<u64> {
    const METHOD: &str = "dev_setBlockDriver";
    if !interval.subsec_nanos().is_multiple_of(1_000_000) {
        return Err(invalid_argument(
            METHOD,
            "interval must be a whole number of milliseconds",
        ));
    }
    u64::try_from(interval.as_millis())
        .ok()
        .filter(|millis| *millis > 0)
        .ok_or_else(|| invalid_argument(METHOD, "interval must be at least 1 ms"))
}

fn invalid_argument(operation: &'static str, detail: &str) -> TestkitError {
    TestkitError::InvalidArgument {
        operation,
        detail: detail.to_owned(),
    }
}

/// Send a read, and send it again while `behind` holds, within
/// [`READ_FLOOR_WAIT`]. The budget covers the first request too; retries get
/// only what is left, and a retry cut short keeps the last answer.
async fn read_until_floor<T, Fut>(mut send: impl FnMut() -> Fut, behind: impl Fn(&T) -> bool) -> T
where
    Fut: std::future::Future<Output = T>,
{
    let deadline = tokio::time::Instant::now() + READ_FLOOR_WAIT;
    let mut result = send().await;
    while behind(&result) {
        if deadline.saturating_duration_since(tokio::time::Instant::now())
            <= READ_FLOOR_RETRY_INTERVAL
        {
            break;
        }
        tokio::time::sleep(READ_FLOOR_RETRY_INTERVAL).await;
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(remaining, send()).await {
            Ok(next) => result = next,
            Err(_) => break,
        }
    }
    result
}

/// Whether a read failed because the server's state is below its floor.
fn below_floor<T>(result: &std::result::Result<T, NativeClientError>) -> bool {
    matches!(
        result,
        Err(NativeClientError::Application { source, .. })
            if source.code() == codes::STATE_HEIGHT_UNAVAILABLE
    )
}

/// Whether a storage read answered from a state below `floor`.
fn storage_below_floor<E>(
    result: &std::result::Result<DecodedResponse<StorageResult>, E>,
    floor: BlockHeight,
) -> bool {
    matches!(
        result,
        Ok(DecodedResponse::Known(storage)) if storage.state_block_height.as_blocks() < floor.as_blocks()
    )
}

fn known<T>(
    result: std::result::Result<DecodedResponse<T>, NativeClientError>,
    method: &'static str,
) -> Result<T> {
    match result {
        Ok(DecodedResponse::Known(value)) => Ok(value),
        Ok(DecodedResponse::Unsupported { raw }) => {
            Err(TestkitError::UnsupportedResponse { method, raw })
        }
        Ok(_) => Err(TestkitError::rpc(
            method,
            "unsupported response representation",
        )),
        Err(source) => Err(TestkitError::NativeCall {
            method,
            source: Box::new(source),
        }),
    }
}

fn validate_funding_response(
    response: &thruput_json_rpc_types::responses::FundingSubmission,
    request: &requests::FundAccountRequest,
) -> Result<()> {
    let signed: thruput_xdr::transaction::SignedTransaction =
        xdrs::txs::decode(&response.signed_transaction.0).map_err(TestkitError::signing)?;
    let hash = thruput_signing::transaction_hash(&signed.tx).map_err(TestkitError::signing)?;
    if response.recipient != request.recipient
        || response.raw_amount != request.raw_amount
        || response.transaction_hash.0.0 != hash
    {
        return Err(TestkitError::signing(
            "local funding response does not match retained request and signed hash",
        ));
    }
    Ok(())
}

fn validate_funding_evidence(evidence: &FundingEvidence) -> Result<()> {
    let signed: thruput_xdr::transaction::SignedTransaction =
        xdrs::txs::decode(&evidence.signed_transaction.0).map_err(TestkitError::signing)?;
    let hash = thruput_signing::transaction_hash(&signed.tx).map_err(TestkitError::signing)?;
    if evidence.tx_hash.0.0 != hash {
        return Err(TestkitError::signing(
            "local funding evidence hash does not match signed bytes",
        ));
    }
    Ok(())
}

fn local_faucet(manifest: &RuntimeManifest) -> Result<Option<ContractAddress>> {
    use thruput_json_rpc_types::runtime_manifest::{
        BOOTSTRAP_ACCOUNT_ROLE_FAUCET, HOGD_DEV_RUNTIME_MANIFEST_KIND,
    };
    if manifest.kind != HOGD_DEV_RUNTIME_MANIFEST_KIND {
        return Ok(None);
    }
    let mut faucets = manifest
        .bootstrap_accounts
        .iter()
        .filter(|a| a.role == BOOTSTRAP_ACCOUNT_ROLE_FAUCET);
    let faucet = faucets.next().ok_or(TestkitError::MissingFaucet)?;
    if faucets.next().is_some()
        || thruput_signing::PubkeyAccount::from_public_key_bytes(*faucet.public_key.0, 0).address()
            != faucet.wallet_address.0
    {
        return Err(TestkitError::Manifest {
            field: "bootstrapAccounts",
            detail: "local faucet must uniquely match its public nonce-zero account".into(),
        });
    }
    Ok(Some(faucet.wallet_address.0))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PendingStatusClassification {
    Ready,
    Retry,
    Terminal,
}

fn classify_pending_status(status: &TransactionStatus) -> PendingStatusClassification {
    match status {
        TransactionStatus::Pending { .. } => PendingStatusClassification::Ready,
        TransactionStatus::Unknown {} => PendingStatusClassification::Retry,
        _ => PendingStatusClassification::Terminal,
    }
}

#[cfg(test)]
mod tests {
    use thruput_json_rpc_types::responses::TransactionStatus;
    use thruput_node_supervisor::BlockDriverMode;
    use thruput_xdr::types::BlockHeight;

    use super::{
        LocalNetworkConfig, Network, PendingStatusClassification, classify_pending_status,
    };
    use crate::TestkitError;

    #[test]
    fn local_network_keeps_instant_block_production_by_default() {
        assert_eq!(
            LocalNetworkConfig::default().block_driver.mode,
            BlockDriverMode::Instant
        );
    }

    #[test]
    fn pending_status_classification_never_resubmits() {
        use thruput_json_rpc_types::responses::SchedulerError;
        assert_eq!(
            classify_pending_status(&TransactionStatus::Pending {
                recent_failure: None
            }),
            PendingStatusClassification::Ready
        );
        assert_eq!(
            classify_pending_status(&TransactionStatus::Unknown {}),
            PendingStatusClassification::Retry
        );
        for status in [
            TransactionStatus::Committed {
                block_height: BlockHeight::from_blocks(2),
            },
            TransactionStatus::Retry {
                recent_failure: None,
                error: SchedulerError::Executor {
                    code: 7,
                    name: None,
                },
            },
            TransactionStatus::Dropped {
                recent_failure: None,
                error: SchedulerError::Executor {
                    code: 7,
                    name: None,
                },
            },
        ] {
            assert_eq!(
                classify_pending_status(&status),
                PendingStatusClassification::Terminal
            );
        }
    }

    #[test]
    fn block_driver_intervals_must_be_whole_milliseconds() {
        assert_eq!(
            super::whole_millis(std::time::Duration::from_millis(250)).unwrap(),
            250
        );
        for invalid in [
            std::time::Duration::from_micros(1_900),
            std::time::Duration::ZERO,
            std::time::Duration::from_nanos(1),
        ] {
            assert!(matches!(
                super::whole_millis(invalid),
                Err(TestkitError::InvalidArgument {
                    operation: "dev_setBlockDriver",
                    ..
                })
            ));
        }
    }

    #[tokio::test]
    async fn offline_network_rejects_block_production() {
        let error = Network::offline()
            .produce_block()
            .await
            .expect_err("offline network must not expose block production");
        assert!(matches!(
            error,
            TestkitError::Offline {
                operation: "dev_produceBlock"
            }
        ));
    }
}

/// Which network a scenario runs against, and how to reach it.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum NetworkConfig {
    /// An already-running network reached over its public JSON-RPC URL.
    Existing {
        /// Public JSON-RPC URL.
        rpc_url: String,
        /// Path to the network's runtime manifest.
        runtime_manifest: PathBuf,
    },
    /// A local node the harness launches and owns.
    Local(LocalNetworkConfig),
    /// No live network: agents run with locally-derived accounts and no chain.
    ///
    /// Useful for exercising agent coordination, timing, and messaging logic
    /// without a node. Chain verbs return [`crate::TestkitError::Offline`].
    Offline {
        /// Number of empty native accounts to make available to agents.
        accounts: usize,
    },
}

impl NetworkConfig {
    /// Configure an already-running (`existing`) network.
    pub fn existing(rpc_url: impl Into<String>, runtime_manifest: impl Into<PathBuf>) -> Self {
        Self::Existing {
            rpc_url: rpc_url.into(),
            runtime_manifest: runtime_manifest.into(),
        }
    }

    /// Configure a harness-managed (`local`) network.
    pub fn local(config: LocalNetworkConfig) -> Self {
        Self::Local(config)
    }

    /// Configure an offline network with `accounts` locally-derived accounts.
    pub fn offline(accounts: usize) -> Self {
        Self::Offline { accounts }
    }
}

/// Settings for a harness-managed local node.
///
/// The harness binds the public JSON-RPC facade on an ephemeral port and keeps
/// no PID file, so many local networks can run in one process without
/// colliding.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct LocalNetworkConfig {
    /// Explicit `hog-devnode` binary path. Falls back to discovery when unset
    /// (the `THRUPUT_DEVNODE_BINARY` env var, then a sibling of the current
    /// executable, then `PATH`).
    pub hog_devnode_binary: Option<PathBuf>,
    /// Artifact directories searched before the selected devnode's defaults.
    pub contract_artifact_directories: Vec<PathBuf>,
    /// Requested public JSON-RPC port; `0` asks the OS to choose.
    pub rpc_port: u16,
    /// Optional protocol token override for `hog-devnode` intro handshakes.
    ///
    /// Use when a local `hog-devnode` build is ahead of the protocol compiled
    /// into the supervisor; it only overrides the intro token.
    pub hogd_protocol: Option<String>,
    /// Devnode log verbosity. When set, `hog-devnode` is started at this level
    /// and testkit installs a stderr `tracing` subscriber (via `try_init`,
    /// honoring `RUST_LOG`) so the forwarded logs print. Leave `None` for a
    /// quiet node; call [`crate::init_tracing`] directly for finer control.
    pub log_level: Option<LogLevel>,
    /// Initial raw native token allocation per scenario-owned nonce-zero fixture account.
    pub initial_account_tokens: u64,
    /// Maximum time to wait for the node to report readiness.
    pub startup_timeout: Duration,
    /// Local block production policy. Defaults to submit-triggered production.
    pub block_driver: BlockDriverConfig,
}

impl Default for LocalNetworkConfig {
    fn default() -> Self {
        Self {
            hog_devnode_binary: None,
            contract_artifact_directories: Vec::new(),
            rpc_port: 0,
            hogd_protocol: None,
            log_level: None,
            initial_account_tokens: thruput_node_supervisor::config::DEFAULT_LOCAL_ACCOUNT_TOKENS,
            startup_timeout: Duration::from_secs(10),
            block_driver: BlockDriverConfig::default(),
        }
    }
}
