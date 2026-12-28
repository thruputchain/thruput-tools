use super::NativeTransactionService;
use crate::native::transaction::{
    NativeReadError, NativeSubmitPlane, NativeTransactionReadPlane, SubmissionAttempt, read_error,
    submit_error, within_native_read_deadline,
};
use crate::{
    ChainPlane, RpcRequestContext, RpcServerError, ValidatedTransaction,
    tx::validate_raw_transaction_bytes,
};
use jsonrpsee::core::RpcResult;
use thruput_json_rpc_types::error::native::BackendDataInvalidReason;
use thruput_json_rpc_types::{requests as input, responses as out, transaction::TxHash};

impl<S, C: ChainPlane, R> NativeTransactionService<S, C, R> {
    pub(super) async fn prepare_transaction(
        &self,
        context: RpcRequestContext,
        tx_bytes: Vec<u8>,
        hash: &mut Option<TxHash>,
    ) -> Result<ValidatedTransaction, RpcServerError> {
        // The pre-checks are advisory mirrors of what the scheduler and
        // executor enforce authoritatively: an unavailable tip reading
        // skips the chain-dependent checks rather than blocking submission.
        let tip = self.cached_tip_state(context).await;
        let params = tip.as_ref().and_then(|tip| tip.params).unwrap_or_default();
        let tx = validate_raw_transaction_bytes(tx_bytes, &params)?;
        *hash = Some(tx.hash);
        // A transaction can only be included at heights strictly above the
        // current tip, so `expiry <= tip` can never commit.
        if let Some(tip_height) = tip.as_ref().map(|tip| tip.height)
            && tx.block_expiry_height.as_blocks() <= tip_height
        {
            return Err(RpcServerError::TxRejected(format!(
                "transaction expired: blockExpiryHeight {} is not past chain tip {}; \
                     re-sign with a later expiry height",
                tx.block_expiry_height.as_blocks(),
                tip_height
            )));
        }
        Ok(tx)
    }
}

impl<S: NativeSubmitPlane, C: ChainPlane, R> NativeTransactionService<S, C, R> {
    /// Native single-attempt submission behind `NativeService`'s `sendTransaction`.
    #[tracing::instrument(skip_all)]
    pub async fn send_transaction(
        &self,
        request: input::SendTransactionRequest,
    ) -> RpcResult<out::SendTransactionResult> {
        let context = self.request_context();
        let attempt = SubmissionAttempt::default();
        let _cancel_on_drop = attempt.guard();
        let mut hash = None;
        let future = async {
            let tx = self
                .prepare_transaction(context, request.signed_transaction.0, &mut hash)
                .await?;
            // Synchronous validation can consume the remaining budget between
            // timer polls. Do not start a new submission after it expires.
            if context
                .remaining()
                .is_some_and(|remaining| remaining.is_zero())
            {
                return Err(RpcServerError::BackendTimeout);
            }
            let transaction_hash = tx.hash;
            self.submit
                .native_submit(context, tx, attempt.clone())
                .await?;
            Ok(out::SendTransactionResult {
                transaction_hash,
                admission: out::Admission::Accepted,
            })
        };
        let result = if let Some(deadline) = context.deadline() {
            tokio::select! {
                biased;
                () = tokio::time::sleep_until(deadline.into()) => Err(RpcServerError::BackendTimeout),
                result = future => result,
            }
        } else {
            future.await
        };
        result.map_err(|error| submit_error(&error, &attempt, hash))
    }
}

/// `getTransactionInput`'s checks: identity, a real height and the body limit.
/// Input errors never carry receipt observation evidence.
fn checked_input(
    hash: TxHash,
    result: Result<out::TransactionInputResult, NativeReadError>,
) -> RpcResult<out::TransactionInputResult> {
    match result {
        Ok(out::TransactionInputResult::Available {
            ref transaction_hash,
            ref block_height,
            ref transaction_xdr,
        }) if *transaction_hash != hash
            || block_height.as_blocks() < 0
            || transaction_xdr.0.len() > out::MAX_TRANSACTION_INPUT_BYTES =>
        {
            Err(read_error(crate::native::transaction::invalid_receipt()))
        }
        Ok(result) => Ok(result),
        Err(mut error) => {
            error.observation = None;
            Err(read_error(error))
        }
    }
}

/// `getTransactionReceipt`'s checks. Observation evidence survives only when it
/// matches the requested hash and a real height.
fn checked_receipt(
    hash: TxHash,
    result: Result<out::ReceiptResult, NativeReadError>,
) -> RpcResult<out::ReceiptResult> {
    match result {
        Ok(Some(receipt))
            if receipt.transaction_hash != hash || receipt.block_height.as_blocks() < 0 =>
        {
            Err(read_error(crate::native::transaction::invalid_receipt()))
        }
        Ok(receipt) => Ok(receipt),
        Err(error) => Err(read_error(checked_observation(hash, error))),
    }
}

fn checked_observation(hash: TxHash, mut error: NativeReadError) -> NativeReadError {
    if error
        .observation
        .as_ref()
        .is_some_and(|o| o.transaction_hash != hash || o.block_height.as_blocks() < 0)
    {
        error = crate::native::transaction::invalid_receipt();
    }
    error
}

impl<S, C, R: NativeTransactionReadPlane> NativeTransactionService<S, C, R> {
    /// Read canonical retained input without interpreting execution success.
    pub async fn get_transaction_input(
        &self,
        request: input::TransactionQuery,
    ) -> RpcResult<out::TransactionInputResult> {
        let context = self.request_context();
        let hash = request.transaction_hash;
        let result =
            within_native_read_deadline(context, self.read.native_input(context, hash)).await;
        checked_input(hash, result)
    }
    /// Native committed receipt lookup, preserving independently validated observation.
    #[tracing::instrument(skip_all)]
    pub async fn get_transaction_receipt(
        &self,
        request: input::TransactionQuery,
    ) -> RpcResult<out::ReceiptResult> {
        let context = self.request_context();
        let hash = request.transaction_hash;
        let result =
            within_native_read_deadline(context, self.read.native_receipt(context, hash)).await;
        checked_receipt(hash, result)
    }
    /// Receipt and input from one backend lookup.
    ///
    /// Each half passes exactly its single method's checks. The call never
    /// returns a partial result: if either half fails, the call fails with that
    /// half's error, so a returned half always means what its single method
    /// would have returned. The receipt error wins when both fail, because only
    /// it can carry validated observation evidence. A client that still wants
    /// the valid half (for example, the receipt of a body above 4 MiB) can
    /// call that half's single method. When both halves are present they must
    /// describe the same block height.
    #[tracing::instrument(skip_all)]
    pub async fn get_transaction(
        &self,
        request: input::TransactionQuery,
    ) -> RpcResult<out::TransactionResult> {
        let context = self.request_context();
        let hash = request.transaction_hash;
        let read =
            within_native_read_deadline(context, self.read.native_transaction(context, hash))
                .await
                .map_err(|error| read_error(checked_observation(hash, error)))?;
        let receipt = checked_receipt(hash, read.receipt)?;
        let input = checked_input(hash, read.input)?;
        if let (Some(receipt), out::TransactionInputResult::Available { block_height, .. }) =
            (&receipt, &input)
            && receipt.block_height != *block_height
        {
            return Err(read_error(
                RpcServerError::invalid_data(
                    BackendDataInvalidReason::InconsistentResult,
                    "receipt and input describe different block heights",
                )
                .into(),
            ));
        }
        Ok(out::TransactionResult { receipt, input })
    }
    /// Native retained status lookup. A negative observation does not prove nonexecution.
    #[tracing::instrument(skip_all)]
    pub async fn get_transaction_status(
        &self,
        request: input::TransactionQuery,
    ) -> RpcResult<out::TransactionStatus> {
        let context = self.request_context();
        let result = within_native_read_deadline(
            context,
            self.read.native_status(context, request.transaction_hash),
        )
        .await;
        match result {
            Ok(out::TransactionStatus::Committed { ref block_height })
                if block_height.as_blocks() < 0 =>
            {
                Err(read_error(
                    RpcServerError::invalid_data(
                        BackendDataInvalidReason::InconsistentResult,
                        "committed status has a negative height",
                    )
                    .into(),
                ))
            }
            Ok(out::TransactionStatus::RecentFailure {
                ref attempt_block_height,
                ..
            }) if attempt_block_height.as_blocks() < 0 => Err(read_error(
                RpcServerError::invalid_data(
                    BackendDataInvalidReason::InconsistentResult,
                    "recent failure has a negative attempt height",
                )
                .into(),
            )),
            Ok(status) => Ok(status),
            Err(mut error) => {
                // Receipt observations are only part of the receipt error contract.
                error.observation = None;
                Err(read_error(error))
            }
        }
    }
}

#[cfg(test)]
mod tests;
