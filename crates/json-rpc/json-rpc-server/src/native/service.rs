//! Assemble implemented native handlers without selecting a listening endpoint.

use jsonrpsee::{core::RegisterMethodError, types::ErrorObjectOwned};
use thruput_bundle_identity::BundleIdentity;
use thruput_json_rpc_api::native::{METHOD_NAMES, NativeApi};
use thruput_json_rpc_types::NetworkHash;

use super::{
    FinalizedNativeModule, NativeModule,
    block_control::NativeBlockControlPlane,
    funding::{FundingCapabilities, NativeFundingPlane},
    read::{
        NativeBlockPlane, NativeHistoryPlane, NativeReadCapabilities, NativeReadService,
        NativeSimulationPlane, NativeStatePlane,
    },
    transaction::{NativeSubmitPlane, NativeTransactionReadPlane, NativeTransactionService},
};
use crate::{BuildVersion, ChainPlane, RpcServerConfig};

/// Configured backend planes. Transient health does not change registration.
/// Funding and local scheduler methods are attached before module finalization.
#[derive(Debug, Clone, Copy)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Each independent backend enables a defined method group"
)]
pub struct NativeCapabilities {
    scheduler: bool,
    indexer: bool,
    db: bool,
    simulation: bool,
    funding: FundingCapabilities,
    local_pending_count: bool,
    block_control: bool,
}

impl NativeCapabilities {
    /// Record configured sources after startup has validated their identity.
    #[allow(
        clippy::fn_params_excessive_bools,
        reason = "Each argument records an independent configured backend plane"
    )]
    pub const fn new(scheduler: bool, indexer: bool, db: bool, simulation: bool) -> Self {
        Self {
            scheduler,
            indexer,
            db,
            simulation,
            funding: FundingCapabilities::None,
            local_pending_count: false,
            block_control: false,
        }
    }

    fn supports(self, method: &str) -> bool {
        match method {
            "getVersionInfo" | "getNetworkInfo" | "getServerLimits" => true,
            "sendTransaction" => self.scheduler,
            "getTransactionReceipt"
            | "getTransactionInput"
            | "getTransaction"
            | "getBlockByHeight"
            | "getEvents"
            | "getTransactionsByRootAddress"
            | "getTransactionsByBlock" => self.indexer,
            "getTransactionStatus" => self.indexer && self.scheduler,
            "getChainTip"
            | "getChainConfig"
            | "getStorage"
            | "getBalance"
            | "getRegisteredAuth"
            | "getContractDeployment"
            | "getEffectiveContract"
            | "getContractArtifact" => self.db,
            "simulateInvocation" | "simulateInvocations" => self.simulation,
            "faucet_requestAirdrop" => matches!(
                self.funding,
                FundingCapabilities::Faucet | FundingCapabilities::Local
            ),
            "dev_fundAccount" => matches!(self.funding, FundingCapabilities::Local),
            "dev_getPendingTransactionCount" => self.local_pending_count,
            "dev_produceBlock"
            | "dev_produceBlocks"
            | "dev_setNextBlockTimepoint"
            | "dev_increaseTime"
            | "dev_setBlockTimeStep"
            | "dev_setBlockDriver" => self.block_control,
            _ => false,
        }
    }

    /// Sorted implemented methods enabled by these configured planes.
    pub fn method_names(self) -> Vec<&'static str> {
        let mut names: Vec<_> = METHOD_NAMES
            .iter()
            .copied()
            .filter(|name| self.supports(name))
            .collect();
        names.sort_unstable();
        names
    }
}

/// Shared native service over caller-owned backend connections.
///
/// This assembles discovery, state, simulation, history and transaction lifecycle methods.
/// Binaries select configured planes and bind the resulting module to a listener.
#[derive(Debug)]
pub struct NativeService<S, C, R, V, F = (), B = ()> {
    reads: NativeReadService<C, R, V>,
    transactions: NativeTransactionService<S, C, R>,
    capabilities: NativeCapabilities,
    funding: F,
    block_control: B,
}

impl<S, C: ChainPlane + Clone, R: Clone, V> NativeService<S, C, R, V> {
    /// Use one configuration and network identity for every handler. Cloned
    /// backend handles must share their established connections and coalescers.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        submit: S,
        chain: C,
        read: R,
        simulation: V,
        network_hash: NetworkHash,
        mut config: RpcServerConfig,
        build: BuildVersion,
        capabilities: NativeCapabilities,
    ) -> Self {
        if !capabilities.db {
            // An absent DB cannot supply the optional admission precheck cache.
            config.tip_refresh_interval_ms = 0;
        }
        let reads = NativeReadService::new(
            chain.clone(),
            read.clone(),
            simulation,
            network_hash,
            config.clone(),
            build,
            NativeReadCapabilities::new(capabilities.db, capabilities.simulation),
        );
        let transactions = NativeTransactionService::new(submit, chain, read, config);
        Self {
            reads,
            transactions,
            capabilities,
            funding: (),
            block_control: (),
        }
    }
}

impl<S, C, R, V, F, B> NativeService<S, C, R, V, F, B> {
    /// Attach configured optional funding before registration is finalized.
    pub fn with_funding<N: NativeFundingPlane>(
        self,
        funding: N,
    ) -> NativeService<S, C, R, V, N, B> {
        let mut capabilities = self.capabilities;
        capabilities.funding = funding.capabilities();
        NativeService {
            reads: self.reads,
            transactions: self.transactions,
            capabilities,
            funding,
            block_control: self.block_control,
        }
    }

    /// Attach local block production control. Hosted gateways must omit it.
    pub fn with_block_control<N: NativeBlockControlPlane>(
        self,
        block_control: N,
    ) -> NativeService<S, C, R, V, F, N> {
        let mut capabilities = self.capabilities;
        capabilities.block_control = block_control.enabled();
        NativeService {
            reads: self.reads,
            transactions: self.transactions,
            capabilities,
            funding: self.funding,
            block_control,
        }
    }

    /// Enable the local runtime's scheduler count. Hosted gateways must omit it.
    #[must_use]
    pub fn with_local_pending_count(mut self) -> Self {
        self.capabilities.local_pending_count = true;
        self
    }

    /// Attach validated installed-bundle provenance to discovery.
    #[must_use]
    pub fn with_bundle_identity(mut self, identity: &BundleIdentity) -> Self {
        self.reads = self.reads.with_bundle_identity(identity);
        self
    }
}

impl<S, C, R, V, F, B> NativeService<S, C, R, V, F, B>
where
    S: NativeSubmitPlane,
    C: ChainPlane,
    R: NativeStatePlane + NativeTransactionReadPlane + NativeBlockPlane + NativeHistoryPlane,
    V: NativeSimulationPlane,
    F: NativeFundingPlane,
    B: NativeBlockControlPlane,
{
    /// Remove unavailable and unimplemented methods, then freeze discovery.
    /// The caller supplies transport policy and owns the returned module.
    pub fn into_module(self) -> Result<FinalizedNativeModule<Self>, RegisterMethodError> {
        let capabilities = self.capabilities;
        let mut module = NativeModule::new(self)?;
        for name in METHOD_NAMES {
            if !capabilities.supports(name) {
                module.remove_method(name);
            }
        }
        Ok(module.finalize())
    }
}

pub(super) fn method_not_found() -> ErrorObjectOwned {
    ErrorObjectOwned::owned(
        jsonrpsee::types::error::METHOD_NOT_FOUND_CODE,
        "Method not found",
        None::<()>,
    )
}

macro_rules! dispatch {
    (get_version_info, $s:expr, $r:expr) => {{
        let mut result = $s.reads.get_version_info($r).await?;
        result.supported_methods = $s
            .capabilities
            .method_names()
            .into_iter()
            .map(str::to_owned)
            .collect();
        Ok(result)
    }};
    (get_network_info, $s:expr, $r:expr) => {
        $s.reads.get_network_info($r).await
    };
    (get_server_limits, $s:expr, $r:expr) => {
        $s.reads.get_server_limits($r).await
    };
    (get_events, $s:expr, $r:expr) => {
        $s.reads.get_events($r).await
    };
    (get_transactions_by_root_address, $s:expr, $r:expr) => {
        $s.reads.get_transactions_by_root_address($r).await
    };
    (get_transactions_by_block, $s:expr, $r:expr) => {
        $s.reads.get_transactions_by_block($r).await
    };
    (get_block_by_height, $s:expr, $r:expr) => {
        $s.reads.get_block_by_height($r).await
    };
    (get_chain_tip, $s:expr, $r:expr) => {
        $s.reads.get_chain_tip($r).await
    };
    (get_chain_config, $s:expr, $r:expr) => {
        $s.reads.get_chain_config($r).await
    };
    (get_storage, $s:expr, $r:expr) => {
        $s.reads.get_storage($r).await
    };
    (get_balance, $s:expr, $r:expr) => {
        $s.reads.get_balance($r).await
    };
    (get_registered_auth, $s:expr, $r:expr) => {
        $s.reads.get_registered_auth($r).await
    };
    (get_contract_deployment, $s:expr, $r:expr) => {
        $s.reads.get_contract_deployment($r).await
    };
    (get_effective_contract, $s:expr, $r:expr) => {
        $s.reads.get_effective_contract($r).await
    };
    (get_contract_artifact, $s:expr, $r:expr) => {
        $s.reads.get_contract_artifact($r).await
    };
    (simulate_invocation, $s:expr, $r:expr) => {
        $s.reads.simulate_invocation($r).await
    };
    (simulate_invocations, $s:expr, $r:expr) => {
        $s.reads.simulate_invocations($r).await
    };
    (send_transaction, $s:expr, $r:expr) => {
        $s.transactions.send_transaction($r).await
    };
    (get_transaction_status, $s:expr, $r:expr) => {
        $s.transactions.get_transaction_status($r).await
    };
    (get_transaction_receipt, $s:expr, $r:expr) => {
        $s.transactions.get_transaction_receipt($r).await
    };
    (get_transaction_input, $s:expr, $r:expr) => {
        $s.transactions.get_transaction_input($r).await
    };
    (get_transaction, $s:expr, $r:expr) => {
        $s.transactions.get_transaction($r).await
    };
    (request_airdrop, $s:expr, $r:expr) => {
        $s.funding.request_airdrop($r).await
    };
    (fund_account, $s:expr, $r:expr) => {
        $s.funding.fund_account($r).await
    };
    (get_pending_transaction_count, $s:expr, $r:expr) => {
        $s.reads.get_pending_transaction_count($r).await
    };
    (produce_block, $s:expr, $r:expr) => {
        $s.block_control.produce_block($r).await
    };
    (produce_blocks, $s:expr, $r:expr) => {
        $s.block_control.produce_blocks($r).await
    };
    (set_next_block_timepoint, $s:expr, $r:expr) => {
        $s.block_control.set_next_block_timepoint($r).await
    };
    (increase_time, $s:expr, $r:expr) => {
        $s.block_control.increase_time($r).await
    };
    (set_block_time_step, $s:expr, $r:expr) => {
        $s.block_control.set_block_time_step($r).await
    };
    (set_block_driver, $s:expr, $r:expr) => {
        $s.block_control.set_block_driver($r).await
    };
    ($name:ident, $s:expr, $r:expr) => {{
        let _ = $r;
        Err(method_not_found())
    }};
}

macro_rules! implement {
    ($( $(#[$doc:meta])* $name:ident($wire:literal,$parse:ident,$decorate:ident): $request:ty => $response:ty; )*) => {
        impl<S, C, R, V, F, B> NativeApi for NativeService<S, C, R, V, F, B>
        where
            S: NativeSubmitPlane,
            C: ChainPlane,
            R: NativeStatePlane + NativeTransactionReadPlane + NativeBlockPlane + NativeHistoryPlane,
            V: NativeSimulationPlane,
            F: NativeFundingPlane,
            B: NativeBlockControlPlane,
        {
            $(
                #[tracing::instrument(skip_all)]
                async fn $name(&self, request: $request) -> jsonrpsee::core::RpcResult<$response> {
                    if !self.capabilities.supports($wire) { return Err(method_not_found()); }
                    dispatch!($name, self, request)
                }
            )*
        }
    };
}
thruput_json_rpc_api::native_methods!(implement);
