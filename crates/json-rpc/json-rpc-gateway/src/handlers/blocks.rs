//! Chain-tip, block and scheduler-count backend handlers.

use thruput_indexer::{BlockLookupOutcome, BlockLookupResult};
use thruput_json_rpc_server::{RpcRequestContext, RpcServerError, TipReading};
use thruput_json_rpc_types::BlockHeight;
use thruput_json_rpc_types::responses::BlockResult;

use super::{INDEXER, backend_deadline, timed_backend_call};
use crate::config::HealthBackend;
use crate::context::GatewayContext;

/// Current chain tip (height + block hash) with the network config it
/// carries.
///
/// Routes through the per-gateway `TipCoalescer` so that concurrent
/// client requests share a fresh `dbgateway_get_config` RPC.
/// See `crate::tip_coalescer` for the linearizable coalescing design.
#[tracing::instrument(skip_all)]
pub async fn chain_tip(
    ctx: &GatewayContext,
    context: RpcRequestContext,
) -> Result<TipReading, RpcServerError> {
    ctx.tip_coalescer.tip_reading(context).await
}

/// Strict native block metadata at a given height, read from the indexer's
/// committed consensus projection.
#[tracing::instrument(skip_all, fields(?height))]
pub async fn native_block_by_height(
    ctx: &GatewayContext,
    context: RpcRequestContext,
    height: BlockHeight,
) -> Result<BlockResult, RpcServerError> {
    let result = timed_backend_call(
        &ctx.metrics,
        &ctx.lanes.indexer_point,
        1,
        HealthBackend::Indexer,
        "get_block_by_height",
        INDEXER,
        backend_deadline(context, ctx.config.backend_request_timeout())?,
        ctx.indexer_client(),
        move |client, _| async move { client.get_block_by_height(&height).await },
        // These are the indexer's own refusals. Any other outcome is a healthy
        // reply, checked by the caller.
        |result| {
            !matches!(
                result,
                BlockLookupResult::Default { outcome }
                    if [
                        BlockLookupOutcome::BlockNotReady,
                        BlockLookupOutcome::BlockInternalFailure,
                        BlockLookupOutcome::BlockQueryNotSupported,
                    ]
                    .contains(outcome)
            )
        },
    )
    .await?;
    thruput_hogd_backend::native::block_lookup(height, result)
}

/// Number of transactions in the mempool.
///
/// The scheduler-gateway RPC exists, but this handler is not implemented or
/// registered in the standalone gateway.
#[tracing::instrument(skip_all)]
pub async fn pending_transaction_count(_ctx: &GatewayContext) -> Result<u64, RpcServerError> {
    Err(RpcServerError::NotImplemented(
        "pendingTransactionCount".into(),
    ))
}

#[cfg(test)]
mod tests;
