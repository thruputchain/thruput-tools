use thruput_json_rpc_server::native::transaction::NativeReadError;
use thruput_json_rpc_types::{
    base58::Base58, error::native::BackendDataInvalidReason as Reason, hex::HexBytes,
    responses as out,
};
use thruput_node_rpc::{SchedulerErrorCode, SchedulerTransactionErrorSource as Source};
use thruput_trace::{ContractRejectCode as Reject, DbConflictCode as Conflict, TxFailureCause};
use thruput_xdr::exec_result::ExecResult;

use super::invalid;

/// Tag a scheduler diagnostic with its subsystem and name the code. An
/// unnamed code keeps its raw value with no name; an unknown source fails.
pub(super) fn scheduler_error(
    source: Source,
    code: i32,
) -> Result<out::SchedulerError, NativeReadError> {
    Ok(match source {
        Source::SchedulerTransactionErrorAuth => out::SchedulerError::Auth { code },
        Source::SchedulerTransactionErrorScheduler => {
            scheduler_diagnostic(SchedulerErrorCode(code))
        }
        Source::SchedulerTransactionErrorExecutor => out::SchedulerError::Executor {
            code,
            name: executor_name(ExecResult(code)),
        },
        _ => {
            return Err(invalid(
                Reason::UnsupportedValue,
                "unsupported scheduler diagnostic source",
            )
            .into());
        }
    })
}

pub(crate) fn scheduler_diagnostic(code: SchedulerErrorCode) -> out::SchedulerError {
    out::SchedulerError::Scheduler {
        code: code.0,
        name: scheduler_name(code),
    }
}

/// Name a scheduler code. Every code that the protocol defines has a name.
pub(super) fn scheduler_name(code: SchedulerErrorCode) -> Option<out::SchedulerErrorName> {
    use out::SchedulerErrorName as Name;
    Some(match code {
        SchedulerErrorCode::SchedulerErrorCapacity => Name::Capacity,
        SchedulerErrorCode::SchedulerErrorNativeTokenAgeUnavailable => {
            Name::NativeTokenAgeUnavailable
        }
        SchedulerErrorCode::SchedulerErrorExpired => Name::Expired,
        SchedulerErrorCode::SchedulerErrorInsufficientNativeTokens => {
            Name::InsufficientNativeTokens
        }
        _ => return None,
    })
}

/// Only executor failures that hogd reports to the scheduler have names. Success
/// results commit with a receipt, and `ExecResultFailedGasSponsorship` is unused.
pub(super) fn executor_name(code: ExecResult) -> Option<out::ExecutorErrorName> {
    use out::ExecutorErrorName as Name;
    Some(match code {
        ExecResult::ExecResultTxNonDeterministicError => Name::NonDeterministicError,
        ExecResult::ExecResultTxValidationFailure => Name::ValidationFailure,
        ExecResult::ExecResultMalformedTransaction => Name::MalformedTransaction,
        ExecResult::ExecResultSystemError => Name::SystemError,
        ExecResult::ExecResultUnrecoverable => Name::Unrecoverable,
        _ => return None,
    })
}

pub(super) fn cause(value: TxFailureCause) -> Result<out::FailureCause, NativeReadError> {
    Ok(match value {
        TxFailureCause::TxFailureDbConflict { conflict } => out::FailureCause::DbConflict {
            conflict: out::ConflictDiagnostic {
                address: Base58(conflict.addrkey.address),
                key: HexBytes(xdrs::txs::encode(&conflict.addrkey.key).map_err(|_| {
                    invalid(Reason::InvalidEncoding, "unencodable conflict storage key")
                })?),
                code: match conflict.code {
                    Conflict::ExclusiveLockDenied => out::ConflictCode::ExclusiveLock,
                    Conflict::TypeMismatch => out::ConflictCode::TypeMismatch,
                    Conflict::ValueMismatch => out::ConflictCode::ValueMismatch,
                    Conflict::BoundsExceeded => out::ConflictCode::BoundsExceeded,
                    Conflict::Overflow => out::ConflictCode::Overflow,
                    Conflict::ReplayProtection => out::ConflictCode::ReplayProtection,
                    Conflict::QueueConsumer => out::ConflictCode::QueueConsumer,
                    Conflict::CapacityExceeded => out::ConflictCode::CapacityExceeded,
                    Conflict::InsufficientFunds => out::ConflictCode::InsufficientFunds,
                    _ => {
                        return Err(invalid(
                            Reason::UnsupportedValue,
                            "unsupported storage conflict code",
                        )
                        .into());
                    }
                },
            },
        },
        TxFailureCause::TxFailureContractRejected { contract } => {
            out::FailureCause::ContractRejected {
                contract_index: contract.contract_index,
                code: match contract.code {
                    Reject::ContractRejectTooMany => out::ContractRejectCode::TooMany,
                    Reject::ContractRejectBlobTooLarge => out::ContractRejectCode::BlobTooLarge,
                    Reject::ContractRejectNotDeployable => out::ContractRejectCode::NotDeployable,
                    Reject::ContractRejectDuplicate => out::ContractRejectCode::Duplicate,
                    Reject::ContractRejectMalformedArtifact => {
                        out::ContractRejectCode::MalformedArtifact
                    }
                    Reject::ContractRejectUnsupportedFormat => {
                        out::ContractRejectCode::UnsupportedFormat
                    }
                    Reject::ContractRejectUnsupportedAbi => out::ContractRejectCode::UnsupportedAbi,
                    Reject::ContractRejectGasScheduleMismatch => {
                        out::ContractRejectCode::GasScheduleMismatch
                    }
                    Reject::ContractRejectMemoryTooLarge => out::ContractRejectCode::MemoryTooLarge,
                    Reject::ContractRejectCodeSizeInvalid => {
                        out::ContractRejectCode::CodeSizeInvalid
                    }
                    Reject::ContractRejectInitialMemoryInvalid => {
                        out::ContractRejectCode::InitialMemoryInvalid
                    }
                    Reject::ContractRejectDigestMismatch => out::ContractRejectCode::DigestMismatch,
                    Reject::ContractRejectInvalidProgram => out::ContractRejectCode::InvalidProgram,
                    _ => {
                        return Err(invalid(
                            Reason::UnsupportedValue,
                            "unsupported contract rejection code",
                        )
                        .into());
                    }
                },
            }
        }
        _ => {
            return Err(invalid(
                Reason::UnsupportedValue,
                "unsupported transaction failure cause",
            )
            .into());
        }
    })
}
