use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use thruput_hogd_backend::status::{StatusProbe, transaction_status};
use thruput_json_rpc_server::RpcServerError;
use thruput_json_rpc_types::{
    base58::Base58,
    transaction::{TransactionStatus, TxHash},
};
use thruput_trace::{DbConflictCode, DbConflictDiagnostic, TxFailureDiagnostic};

type IndexerAnswer = Result<Option<TransactionStatus>, RpcServerError>;
type MempoolAnswer = Result<Option<TransactionStatus>, RpcServerError>;

/// A probe that answers from a script and records which backend it was
/// asked, in order. Asking past the script is a sequencing bug and panics.
struct Scripted {
    indexer: Mutex<VecDeque<IndexerAnswer>>,
    mempool: Mutex<VecDeque<MempoolAnswer>>,
    asked: Arc<Mutex<Vec<&'static str>>>,
}

impl Scripted {
    fn new(indexer: Vec<IndexerAnswer>, mempool: Vec<MempoolAnswer>) -> Self {
        Self {
            indexer: Mutex::new(indexer.into()),
            mempool: Mutex::new(mempool.into()),
            asked: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn asked(&self) -> Vec<&'static str> {
        self.asked.lock().unwrap().clone()
    }
}

impl StatusProbe for Scripted {
    async fn scheduler_status(&self, _tx_hash: TxHash) -> MempoolAnswer {
        self.asked.lock().unwrap().push("mempool");
        self.mempool
            .lock()
            .unwrap()
            .pop_front()
            .expect("bug: mempool asked more often than scripted")
    }

    async fn indexed_status(&self, _tx_hash: TxHash) -> IndexerAnswer {
        self.asked.lock().unwrap().push("indexer");
        self.indexer
            .lock()
            .unwrap()
            .pop_front()
            .expect("bug: indexer asked more often than scripted")
    }
}

fn hash() -> TxHash {
    TxHash(Base58(thruput_xdr::types::SHA256Hash::from([0x11; 32])))
}

fn committed() -> TransactionStatus {
    TransactionStatus::Committed {
        height: thruput_xdr::types::BlockHeight::from_blocks(42),
    }
}

fn recent_failure() -> TransactionStatus {
    TransactionStatus::from(&TxFailureDiagnostic {
        attempt_height: thruput_xdr::types::BlockHeight::from_blocks(43),
        cause: thruput_trace::TxFailureCause::TxFailureDbConflict {
            conflict: DbConflictDiagnostic {
                addrkey: thruput_xdr::types::AddressAndKey {
                    address: [0; 32].into(),
                    key: thruput_xdr::types::StorageKey::FreeNativeTokenBalance,
                },
                code: DbConflictCode::ExclusiveLockDenied,
            },
        },
    })
}

fn indexer_down() -> RpcServerError {
    RpcServerError::BackendUnavailable("indexer: down".into())
}

fn mempool_down() -> RpcServerError {
    RpcServerError::BackendUnavailable("scheduler: down".into())
}

#[tokio::test]
async fn a_committed_record_answers_without_asking_the_mempool() {
    let probe = Scripted::new(vec![Ok(Some(committed()))], vec![]);

    let status = transaction_status(&probe, hash()).await.unwrap();

    assert!(
        matches!(status, TransactionStatus::Committed { height } if height == thruput_xdr::types::BlockHeight::from_blocks(42))
    );
    assert_eq!(probe.asked(), ["indexer"]);
}

#[tokio::test]
async fn scheduler_answers_after_a_miss_or_an_indexer_failure() {
    for first in [Ok(None), Err(indexer_down())] {
        let probe = Scripted::new(vec![first], vec![Ok(Some(TransactionStatus::Pending))]);

        let status = transaction_status(&probe, hash()).await.unwrap();

        assert!(matches!(status, TransactionStatus::Pending));
        assert_eq!(probe.asked(), ["indexer", "mempool"]);
    }
}

#[tokio::test]
async fn a_scheduler_miss_retains_the_indexer_failure() {
    let probe = Scripted::new(vec![Err(indexer_down())], vec![Ok(None)]);
    let error = transaction_status(&probe, hash()).await.unwrap_err();
    assert_eq!(error, indexer_down());
    assert_eq!(probe.asked(), ["indexer", "mempool"]);
}

#[tokio::test]
async fn unknown_requires_both_backends_to_have_missed() {
    let probe = Scripted::new(vec![Ok(None)], vec![Ok(None)]);
    let status = transaction_status(&probe, hash()).await.unwrap();
    assert!(matches!(status, TransactionStatus::Unknown));
    assert_eq!(probe.asked(), ["indexer", "mempool"]);

    let probe = Scripted::new(vec![Ok(None)], vec![Err(mempool_down())]);
    let error = transaction_status(&probe, hash()).await.unwrap_err();
    let RpcServerError::BackendUnavailable(message) = error else {
        panic!("expected BackendUnavailable, got {error:?}");
    };
    assert!(message.starts_with("scheduler: down"), "{message}");

    assert_eq!(probe.asked(), ["indexer", "mempool"]);

    let probe = Scripted::new(vec![Ok(None)], vec![Err(RpcServerError::BackendTimeout)]);
    let error = transaction_status(&probe, hash()).await.unwrap_err();
    assert_eq!(error, RpcServerError::BackendTimeout);
}

#[tokio::test]
async fn a_diagnostic_answers_after_a_scheduler_miss() {
    let probe = Scripted::new(vec![Ok(Some(recent_failure()))], vec![Ok(None)]);
    assert!(matches!(
        transaction_status(&probe, hash()).await.unwrap(),
        TransactionStatus::RecentFailure { .. }
    ));
    assert_eq!(probe.asked(), ["indexer", "mempool"]);
}

#[tokio::test]
async fn a_diagnostic_does_not_hide_a_scheduler_error() {
    let probe = Scripted::new(vec![Ok(Some(recent_failure()))], vec![Err(mempool_down())]);
    assert_eq!(
        transaction_status(&probe, hash()).await.unwrap_err(),
        mempool_down()
    );
}

#[tokio::test]
async fn scheduler_outcomes_override_advisory_indexer_failures() {
    use thruput_json_rpc_types::transaction::{
        SchedulerTransactionError, SchedulerTransactionErrorSource,
    };
    for status in [
        TransactionStatus::Pending,
        TransactionStatus::Committed {
            height: thruput_xdr::types::BlockHeight::from_blocks(42),
        },
        TransactionStatus::Retry {
            error: SchedulerTransactionError::new(SchedulerTransactionErrorSource::Scheduler, 1),
        },
        TransactionStatus::Dropped {
            error: SchedulerTransactionError::new(SchedulerTransactionErrorSource::Auth, 2),
        },
    ] {
        let expected = serde_json::to_value(&status).unwrap();
        for indexed in [Ok(None), Ok(Some(recent_failure())), Err(indexer_down())] {
            let probe = Scripted::new(vec![indexed], vec![Ok(Some(status.clone()))]);
            assert_eq!(
                serde_json::to_value(transaction_status(&probe, hash()).await.unwrap()).unwrap(),
                expected
            );
            assert_eq!(probe.asked(), ["indexer", "mempool"]);
        }
    }
}
