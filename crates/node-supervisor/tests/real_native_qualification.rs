//! Real runtime coverage for the default native endpoint.

#[path = "support/ramdb.rs"]
mod ramdb;

use std::{error::Error, path::PathBuf, time::Duration};

use jsonrpsee::http_client::{HttpClient, HttpClientBuilder};
use thruput_json_rpc_client::native::{
    NativeClient, NativeClientError,
    receipt::{ReceiptPollConfig, poll_receipt},
};
use thruput_json_rpc_types::{
    ContractAddress,
    base58::Base58,
    bootstrap_manifest::BootstrapManifestAllocation,
    error::native::{AttemptAdmission, DecodedError, ErrorData, codes},
    events::IterationOrder,
    hex::HexBytes,
    requests as input, responses as output,
    transaction::TxHash,
};
use thruput_node_supervisor::{
    BlockDriverConfig, HogdDevConfig, NodeSupervisorConfig, NodeSupervisorHandle,
};
use thruput_signing::{
    LocalSigner, NATIVE_TOKEN_TRANSFER_ENTRYPOINT, PubkeyAccount, SignTransactionParams,
    default_wallet::{BuildDefaultWalletCallTransaction, build_default_wallet_call_transaction},
    encode_signed_transaction_xdr, native_token_transfer_calldata, sign_transaction,
    transaction_hash,
};
use thruput_xdr::{genesis_addresses::ADDRESS_NATIVE_TOKEN, transaction::SignedTransaction};

const AMOUNT: u128 = 50_000_000;
const GAS: u64 = 25_000_000;
type TestResult<T = ()> = Result<T, Box<dyn Error>>;

fn require(condition: bool, message: &str) -> TestResult {
    if condition {
        Ok(())
    } else {
        Err(std::io::Error::other(message).into())
    }
}

fn known<T>(result: output::DecodedResponse<T>) -> TestResult<T> {
    match result {
        output::DecodedResponse::Known(value) => Ok(value),
        other => {
            let raw = match other {
                output::DecodedResponse::Unsupported { raw } => raw.to_string(),
                _ => "unrecognized result envelope".into(),
            };
            Err(std::io::Error::other(format!("unsupported native result: {raw}")).into())
        }
    }
}

fn random_signer() -> TestResult<LocalSigner> {
    let mut secret = zeroize::Zeroizing::new([0; 32]);
    getrandom::fill(secret.as_mut()).map_err(|error| std::io::Error::other(error.to_string()))?;
    Ok(LocalSigner::from_secret_key(*secret))
}

fn transport(address: std::net::SocketAddr) -> TestResult<HttpClient> {
    Ok(HttpClientBuilder::default()
        .request_timeout(Duration::from_secs(30))
        .build(format!("http://{address}"))?)
}

#[tokio::test]
#[ignore = "requires an absolute THRUPUT_DEVNODE_BINARY for a compatible real runtime"]
async fn real_native_submit_receipt_balance_and_simulation() {
    let binary = PathBuf::from(
        std::env::var_os("THRUPUT_DEVNODE_BINARY")
            .expect("THRUPUT_DEVNODE_BINARY must name a compatible runtime"),
    );
    assert!(binary.is_absolute() && binary.is_file());
    let artifacts = binary.parent().unwrap().join("contracts");
    let artifacts_for_devnode = artifacts.clone();
    let sender = random_signer().unwrap();
    let node = NodeSupervisorHandle::start(
        NodeSupervisorConfig::default()
            .with_rpc_listen_address("127.0.0.1:0")
            .with_view_gas_limit(GAS)
            .with_block_driver(BlockDriverConfig::manual())
            .with_hogd_dev(
                HogdDevConfig::default()
                    .with_binary_path(binary)
                    .with_startup_timeout(Duration::from_mins(1))
                    .with_ramdb_bytes(ramdb::ramdb_bytes(256 * ramdb::MIB))
                    .with_contract_artifact_directories([artifacts_for_devnode])
                    .with_bootstrap_accounts(vec![BootstrapManifestAllocation::new(
                        Base58(sender.verifying_key_bytes().into()),
                        "1000000000000",
                    )]),
            ),
    )
    .await
    .unwrap();
    // The helper returns errors instead of panicking, so the listener and the
    // runtime are stopped before the test reports a failed assertion.
    let deployable = artifacts.join("genesis_root.rv32a");
    let outcome = exercise(&node, &sender, &deployable).await;
    node.stop().await.unwrap();
    outcome.unwrap();
}

async fn exercise(
    node: &NodeSupervisorHandle,
    sender: &LocalSigner,
    deployable: &std::path::Path,
) -> TestResult {
    let native = NativeClient::new(transport(node.rpc_addr())?);
    check_discovery(&native).await?;
    let network = known(native.get_network_info(input::EmptyRequest {}).await?)?.network_hash;
    let signing_network = node
        .hogd_readiness()
        .runtime_manifest
        .as_ref()
        .ok_or_else(|| std::io::Error::other("validated runtime manifest missing"))?
        .network_hash
        .to_network_hash();
    require(
        network.0 == signing_network.into_inner(),
        "native network differs from validated manifest",
    )?;
    let recipient = random_signer()?;
    let recipient =
        Base58(PubkeyAccount::from_public_key_bytes(recipient.verifying_key_bytes(), 0).address());
    let account = PubkeyAccount::from_public_key_bytes(sender.verifying_key_bytes(), 0);
    let calldata = native_token_transfer_calldata(&recipient.0, AMOUNT)?;
    let costs = known(native.get_chain_config(input::EmptyRequest {}).await?)?
        .execution
        .ok_or_else(|| std::io::Error::other("authoritative execution config missing"))?
        .storage_costs;
    let expected_free_balance = i128::try_from(AMOUNT)? - i128::from(costs.balance_cost);
    let receipt = send_transfer(node, &native, sender, recipient, signing_network, 1).await?;
    require(
        matches!(receipt.execution, output::ReceiptExecution::Return { .. }),
        "transfer execution did not return successfully",
    )?;
    require(
        receipt
            .events
            .iter()
            .any(|event| event.address == Base58(ADDRESS_NATIVE_TOKEN) && event.topics.len() == 3),
        "transfer receipt omitted its token event",
    )?;
    require(receipt.gas_used > 0, "receipt omitted metering")?;
    check_transaction_reads(&native, &receipt).await?;
    check_block(&native, &receipt.block_height, &network).await?;
    check_transaction_count(&native, receipt.block_height, 1).await?;
    let funded = known(
        native
            .get_balance(input::AddressQuery { address: recipient })
            .await?,
    )?;
    require(
        funded.address == recipient && funded.raw_balance == expected_free_balance,
        &format!(
            "recipient balance does not reflect exactly one transfer: receipt={receipt:?}; balance={funded:?}; expected_address={recipient:?}; expected_free_balance={expected_free_balance}"
        ),
    )?;
    require(
        funded.state_block_height == receipt.block_height,
        "balance snapshot differs from the only submitted transaction",
    )?;
    check_simulation(
        &native,
        Base58(account.address()),
        recipient,
        calldata,
        funded,
    )
    .await?;
    check_simulation_trace(&native, sender, recipient).await?;
    let second = send_transfer(node, &native, sender, recipient, signing_network, 2).await?;
    check_history(
        &native,
        Base58(account.address()),
        recipient,
        [&receipt, &second],
    )
    .await?;
    check_block_continuations(node, &native, sender, recipient, signing_network).await?;
    check_invalid_signature_rejected(&native, sender, recipient, signing_network).await?;
    check_unfunded_sender_rejected(node, &native, sender, signing_network).await?;
    check_insufficient_native_tokens_dropped(node, &native, sender, signing_network).await?;
    check_unfunded_deployment_conflict(node, &native, sender, signing_network, deployable).await?;
    for (atomic, salt, nonce) in [(false, 2, 3_000), (true, 3, 3_100)] {
        check_deployment_accounting(
            node,
            &native,
            sender,
            signing_network,
            deployable,
            Deployment {
                atomic,
                salt,
                nonce,
            },
        )
        .await?;
    }
    Ok(())
}

/// How [`check_deployment_accounting`] funds the new address.
struct Deployment {
    /// Fund within the deployment, rather than by an earlier transfer.
    atomic: bool,
    salt: u8,
    nonce: u64,
}

/// Deployment lands at its derived address, and free balances move by exactly
/// the transferred amount and the storage collateral each step reserves. A
/// fresh owner's first transaction creates its replay item, so the first debit
/// includes that item's collateral as well as the replay entry's.
async fn check_deployment_accounting(
    node: &NodeSupervisorHandle,
    native: &NativeClient<HttpClient>,
    sender: &LocalSigner,
    signing_network: thruput_xdr::types::NetworkHash,
    deployable: &std::path::Path,
    deployment: Deployment,
) -> TestResult {
    use thruput_signing::{
        default_wallet::{
            BuildDefaultWalletDeployTransaction, DeploymentCode,
            build_default_wallet_deploy_transaction,
        },
        derive_deploy_address, wallet_contract_hash,
    };
    use thruput_xdr::contract::{Contract, ContractBlob};

    let code = std::fs::read(deployable)?;
    let code_size = i128::try_from(code.len())?;
    let contract = Contract::kRv32 {
        rv32_contract: ContractBlob {
            data: xdr_common::BytesM(code),
        },
    };
    let owner = random_signer()?;
    let account = PubkeyAccount::from_public_key_bytes(owner.verifying_key_bytes(), 0);
    for nonce in [deployment.nonce, deployment.nonce + 1] {
        send_transfer(
            node,
            native,
            sender,
            Base58(account.address()),
            signing_network,
            nonce,
        )
        .await?;
    }
    let salt = thruput_xdr::types::SHA256Hash::from([deployment.salt; 32]);
    let target =
        derive_deploy_address(&account.address(), &salt, &wallet_contract_hash(&contract)?)?;
    let costs = known(native.get_chain_config(input::EmptyRequest {}).await?)?
        .execution
        .ok_or_else(|| std::io::Error::other("authoritative execution config missing"))?
        .storage_costs;
    let replay_cost =
        i128::from(costs.base_data_item_cost) + i128::from(costs.replay_cache_cost_per_entry);
    let balance_cost = i128::from(costs.balance_cost);
    let deployment_cost = i128::from(costs.base_contract_deployment_cost)
        + code_size * i128::from(costs.contract_deployment_cost_per_byte);
    let amount = i128::try_from(AMOUNT)?;
    let before = free_balance(native, Base58(account.address())).await?;
    if !deployment.atomic {
        send_transfer(node, native, &owner, Base58(target), signing_network, 1).await?;
        let after = free_balance(native, Base58(account.address())).await?;
        require(
            after == before - amount - replay_cost,
            &format!(
                "prefunding transfer debited {} (amount {amount}, replay collateral {replay_cost})",
                before - after
            ),
        )?;
        require(
            free_balance(native, Base58(target)).await? == amount - balance_cost,
            "prefunded target holds the wrong free balance",
        )?;
    }
    let tip = known(native.get_chain_tip(input::EmptyRequest {}).await?)?;
    let deploy = build_default_wallet_deploy_transaction(BuildDefaultWalletDeployTransaction {
        account: &account,
        deployment_nonce: salt,
        code: DeploymentCode::Attached(contract),
        amount: if deployment.atomic { AMOUNT } else { 0 },
        initializer: None,
        gas_limit: GAS,
        block_expiry_height: tip.block_height.as_blocks() + 100,
        nonce: 2,
    })?;
    let receipt = commit_transaction(node, native, &owner, signing_network, deploy).await?;
    let output::ReceiptExecution::Return { return_data } = &receipt.execution else {
        return Err(format!("deployment did not return: {receipt:?}").into());
    };
    let deployed: thruput_xdr::types::ContractAddress = xdrs::cxs::decode(&return_data.0)?;
    require(
        deployed == target,
        "deployment landed at an unexpected address",
    )?;
    if deployment.atomic {
        require(
            free_balance(native, Base58(account.address())).await? == before - amount - replay_cost,
            "atomic deployment debited the wrong amount",
        )?;
        require(
            free_balance(native, Base58(target)).await? == amount - balance_cost - deployment_cost,
            "atomic deployment left the wrong free balance at its target",
        )?;
    }
    Ok(())
}

async fn free_balance(
    native: &NativeClient<HttpClient>,
    address: ContractAddress,
) -> TestResult<i128> {
    Ok(known(native.get_balance(input::AddressQuery { address }).await?)?.raw_balance)
}

/// Sign, admit and commit `tx`, then wait for its receipt.
async fn commit_transaction(
    node: &NodeSupervisorHandle,
    native: &NativeClient<HttpClient>,
    sender: &LocalSigner,
    signing_network: thruput_xdr::types::NetworkHash,
    tx: thruput_xdr::transaction::Transaction,
) -> TestResult<output::TransactionReceipt> {
    let expected_hash = TxHash(Base58(transaction_hash(&tx)?));
    let signed = sign_transaction(
        tx,
        sender,
        SignTransactionParams::default(),
        &signing_network,
    )?;
    let admitted = known(
        native
            .send_transaction(input::SendTransactionRequest {
                signed_transaction: HexBytes(encode_signed_transaction_xdr(&signed)?),
            })
            .await?,
    )?;
    require(
        admitted.transaction_hash == expected_hash,
        "admission hash mismatch",
    )?;
    node.block_producer().produce_block().await?;
    wait_for_receipt(native, signing_network, expected_hash).await
}

/// A deployment that moves no funds to its new address cannot pay for that
/// address's storage. The scheduler keeps it for retry, and the indexed
/// failure names the deployment target as the conflicting storage.
async fn check_unfunded_deployment_conflict(
    node: &NodeSupervisorHandle,
    native: &NativeClient<HttpClient>,
    sender: &LocalSigner,
    signing_network: thruput_xdr::types::NetworkHash,
    deployable: &std::path::Path,
) -> TestResult {
    use thruput_signing::{
        default_wallet::{
            BuildDefaultWalletDeployTransaction, DeploymentCode,
            build_default_wallet_deploy_transaction,
        },
        derive_deploy_address, wallet_contract_hash,
    };
    use thruput_xdr::contract::{Contract, ContractBlob};

    let account = PubkeyAccount::from_public_key_bytes(sender.verifying_key_bytes(), 0);
    let contract = Contract::kRv32 {
        rv32_contract: ContractBlob {
            data: xdr_common::BytesM(std::fs::read(deployable)?),
        },
    };
    let salt = thruput_xdr::types::SHA256Hash::from([1; 32]);
    let target =
        derive_deploy_address(&account.address(), &salt, &wallet_contract_hash(&contract)?)?;
    let tip = known(native.get_chain_tip(input::EmptyRequest {}).await?)?;
    let tx = build_default_wallet_deploy_transaction(BuildDefaultWalletDeployTransaction {
        account: &account,
        deployment_nonce: salt,
        code: DeploymentCode::Attached(contract),
        amount: 0,
        initializer: None,
        gas_limit: GAS,
        block_expiry_height: tip.block_height.as_blocks() + 100,
        nonce: 2_000,
    })?;
    let expected_hash = TxHash(Base58(transaction_hash(&tx)?));
    let signed = sign_transaction(
        tx,
        sender,
        SignTransactionParams::default(),
        &signing_network,
    )?;
    let admitted = known(
        native
            .send_transaction(input::SendTransactionRequest {
                signed_transaction: HexBytes(encode_signed_transaction_xdr(&signed)?),
            })
            .await?,
    )?;
    require(
        admitted.transaction_hash == expected_hash,
        "admission hash mismatch",
    )?;
    let producer = node.block_producer();
    let mut last_status = None;
    for _ in 0..20 {
        producer.produce_block().await?;
        let status = known(
            native
                .get_transaction_status(input::TransactionQuery {
                    transaction_hash: expected_hash,
                })
                .await?,
        )?;
        match &status {
            output::TransactionStatus::Retry {
                error,
                recent_failure:
                    Some(output::RecentAttemptFailure {
                        cause: output::FailureCause::DbConflict { conflict },
                        ..
                    }),
            } if conflict.address.0 == target
                && matches!(
                    conflict.code,
                    output::ConflictCode::BoundsExceeded | output::ConflictCode::InsufficientFunds
                ) =>
            {
                return require(
                    matches!(
                        error,
                        output::SchedulerError::Executor {
                            name: Some(output::ExecutorErrorName::NonDeterministicError),
                            ..
                        }
                    ),
                    &format!("unexpected retry error: {status:?}"),
                );
            }
            output::TransactionStatus::Committed { .. }
            | output::TransactionStatus::Dropped { .. } => {
                return Err(format!("unfunded deployment ended as {status:?}").into());
            }
            _ => last_status = Some(status),
        }
    }
    Err(format!("no target storage conflict reported; last status: {last_status:?}").into())
}

/// A sender whose free native tokens cannot cover the gas limit is dropped by
/// the scheduler, and the status names the one error that adding funds fixes.
/// An account with no tokens at all is refused at admission instead.
async fn check_insufficient_native_tokens_dropped(
    node: &NodeSupervisorHandle,
    native: &NativeClient<HttpClient>,
    funder: &LocalSigner,
    signing_network: thruput_xdr::types::NetworkHash,
) -> TestResult {
    let poor = random_signer()?;
    let poor_address =
        Base58(PubkeyAccount::from_public_key_bytes(poor.verifying_key_bytes(), 0).address());
    // Fund `poor` with AMOUNT (nonce 5), then ask for a gas limit above it.
    send_transfer(node, native, funder, poor_address, signing_network, 5).await?;
    let gas_limit = u64::try_from(AMOUNT)? * 4;
    let hash = submit_transfer(native, &poor, poor_address, signing_network, 1, gas_limit).await?;
    let producer = node.block_producer();
    let mut last_status = None;
    for _ in 0..20 {
        producer.produce_block().await?;
        let status = known(
            native
                .get_transaction_status(input::TransactionQuery {
                    transaction_hash: hash,
                })
                .await?,
        )?;
        if let output::TransactionStatus::Dropped { error, .. } = &status {
            let code =
                thruput_node_rpc::SchedulerErrorCode::SchedulerErrorInsufficientNativeTokens.0;
            return require(
                matches!(
                    error,
                    output::SchedulerError::Scheduler {
                        code: actual,
                        name: Some(output::SchedulerErrorName::InsufficientNativeTokens),
                    } if *actual == code
                ),
                &format!("unexpected dropped error: {status:?}"),
            );
        }
        last_status = Some(status);
    }
    Err(format!("underfunded transfer was not dropped: {last_status:?}").into())
}

async fn submit_for_rejection(
    native: &NativeClient<HttpClient>,
    signed: &SignedTransaction,
) -> TestResult<ErrorData> {
    let Err(NativeClientError::Application { source, data }) = native
        .send_transaction(input::SendTransactionRequest {
            signed_transaction: HexBytes(encode_signed_transaction_xdr(signed)?),
        })
        .await
    else {
        return Err("expected a typed admission refusal".into());
    };
    require(
        source.code() == codes::TRANSACTION_REJECTED,
        &format!("unexpected admission error: {source:?}"),
    )?;
    let DecodedError::Known { data, .. } = *data else {
        return Err(format!("unclassified rejection: {data:?}").into());
    };
    Ok(*data)
}

async fn check_unfunded_sender_rejected(
    node: &NodeSupervisorHandle,
    native: &NativeClient<HttpClient>,
    funder: &LocalSigner,
    signing_network: thruput_xdr::types::NetworkHash,
) -> TestResult {
    let sender = random_signer()?;
    let recipient =
        Base58(PubkeyAccount::from_public_key_bytes(funder.verifying_key_bytes(), 0).address());
    let signed = signed_transfer(native, &sender, recipient, signing_network, 1, GAS).await?;
    let expected_hash = TxHash(Base58(transaction_hash(&signed.tx)?));
    let data = submit_for_rejection(native, &signed).await?;
    require(
        matches!(data, ErrorData::TransactionRejected {
            admission: AttemptAdmission::Rejected,
            transaction_hash: Some(hash),
            reason: None,
            error: Some(output::SchedulerError::Scheduler {
                code: 4,
                name: Some(output::SchedulerErrorName::InsufficientNativeTokens),
            }),
        } if hash == expected_hash),
        &format!("unexpected unfunded refusal: {data:?}"),
    )?;

    // Cover the transfer amount plus gas and storage collateral.
    let address =
        Base58(PubkeyAccount::from_public_key_bytes(sender.verifying_key_bytes(), 0).address());
    for nonce in [6, 7] {
        send_transfer(node, native, funder, address, signing_network, nonce).await?;
    }
    let receipt = send_transfer(node, native, &sender, recipient, signing_network, 2).await?;
    require(
        matches!(receipt.execution, output::ReceiptExecution::Return { .. }),
        "the funded sender's transfer failed",
    )
}

/// A funded sender's transfer with a corrupted signature is refused at
/// admission as a typed rejection, never acknowledged with a hash.
async fn check_invalid_signature_rejected(
    native: &NativeClient<HttpClient>,
    sender: &LocalSigner,
    recipient: ContractAddress,
    signing_network: thruput_xdr::types::NetworkHash,
) -> TestResult {
    use thruput_json_rpc_types::error::native::{Reason, TransactionRejectedReason};

    let mut signed =
        signed_transfer(native, sender, recipient, signing_network, 1_000, GAS).await?;
    let expected_hash = TxHash(Base58(transaction_hash(&signed.tx)?));
    signed.signatures.0[0].signature = thruput_xdr::types::Signature::Ed25519 {
        ed25519: [0; 64].into(),
    };
    let data = submit_for_rejection(native, &signed).await?;
    let ErrorData::TransactionRejected {
        admission: AttemptAdmission::Rejected,
        reason,
        transaction_hash,
        ..
    } = &data
    else {
        return Err(format!("unexpected rejection evidence: {data:?}").into());
    };
    require(
        matches!(
            reason,
            None | Some(Reason::Known(
                TransactionRejectedReason::AuthenticationRejected
            ))
        ),
        &format!("unexpected rejection reason: {data:?}"),
    )?;
    require(
        transaction_hash.is_none_or(|hash| hash == expected_hash),
        &format!("rejection names another transaction: {data:?}"),
    )
}

async fn send_transfer(
    node: &NodeSupervisorHandle,
    native: &NativeClient<HttpClient>,
    sender: &LocalSigner,
    recipient: ContractAddress,
    signing_network: thruput_xdr::types::NetworkHash,
    nonce: u64,
) -> TestResult<output::TransactionReceipt> {
    let hash = submit_transfer(native, sender, recipient, signing_network, nonce, GAS).await?;
    node.block_producer().produce_block().await?;
    wait_for_receipt(native, signing_network, hash).await
}

async fn signed_transfer(
    native: &NativeClient<HttpClient>,
    sender: &LocalSigner,
    recipient: ContractAddress,
    signing_network: thruput_xdr::types::NetworkHash,
    nonce: u64,
    gas_limit: u64,
) -> TestResult<SignedTransaction> {
    let account = PubkeyAccount::from_public_key_bytes(sender.verifying_key_bytes(), 0);
    let calldata = native_token_transfer_calldata(&recipient.0, AMOUNT)?;
    let tip = known(native.get_chain_tip(input::EmptyRequest {}).await?)?;
    let tx = build_default_wallet_call_transaction(BuildDefaultWalletCallTransaction {
        account: &account,
        target_address: ADDRESS_NATIVE_TOKEN,
        target_entrypoint: NATIVE_TOKEN_TRANSFER_ENTRYPOINT,
        target_calldata: &calldata,
        target_gas_limit: GAS,
        gas_limit,
        block_expiry_height: tip.block_height.as_blocks() + 100,
        nonce,
    })?;
    Ok(sign_transaction(
        tx,
        sender,
        SignTransactionParams::default(),
        &signing_network,
    )?)
}

async fn submit_transfer(
    native: &NativeClient<HttpClient>,
    sender: &LocalSigner,
    recipient: ContractAddress,
    signing_network: thruput_xdr::types::NetworkHash,
    nonce: u64,
    gas_limit: u64,
) -> TestResult<TxHash> {
    let signed =
        signed_transfer(native, sender, recipient, signing_network, nonce, gas_limit).await?;
    let expected_hash = TxHash(Base58(transaction_hash(&signed.tx)?));
    // Exactly one send. The waiter below has only read methods available.
    let admitted = known(
        native
            .send_transaction(input::SendTransactionRequest {
                signed_transaction: HexBytes(encode_signed_transaction_xdr(&signed)?),
            })
            .await?,
    )?;
    require(
        admitted.transaction_hash == expected_hash,
        "admission hash mismatch",
    )?;
    require(
        matches!(admitted.admission, output::Admission::Accepted),
        "missing admission",
    )?;
    Ok(expected_hash)
}

async fn wait_for_receipt(
    native: &NativeClient<HttpClient>,
    signing_network: thruput_xdr::types::NetworkHash,
    expected_hash: TxHash,
) -> TestResult<output::TransactionReceipt> {
    let receipt = poll_receipt(
        native,
        Base58(signing_network.into_inner()),
        expected_hash,
        None,
        ReceiptPollConfig {
            timeout: Duration::from_secs(30),
            interval: Duration::from_millis(50),
        },
        std::future::pending(),
    )
    .await?;
    Ok(receipt)
}

async fn check_discovery(native: &NativeClient<HttpClient>) -> TestResult {
    let version = known(native.get_version_info(input::EmptyRequest {}).await?)?;
    require(
        version.wire_format == thruput_json_rpc_api::WIRE_FORMAT_VERSION,
        "native wire version mismatch",
    )?;
    let mut expected_methods = [
        "dev_getPendingTransactionCount",
        "faucet_requestAirdrop",
        "dev_fundAccount",
        "dev_produceBlock",
        "dev_produceBlocks",
        "dev_setNextBlockTimepoint",
        "dev_increaseTime",
        "dev_setBlockTimeStep",
        "dev_setBlockDriver",
        "getVersionInfo",
        "getNetworkInfo",
        "getServerLimits",
        "getChainTip",
        "getChainConfig",
        "getStorage",
        "getBalance",
        "getRegisteredAuth",
        "getContractDeployment",
        "getEffectiveContract",
        "getContractArtifact",
        "simulateInvocation",
        "simulateInvocations",
        "sendTransaction",
        "getTransactionStatus",
        "getTransactionReceipt",
        "getTransactionInput",
        "getTransaction",
        "getBlockByHeight",
        "getEvents",
        "getTransactionsByRootAddress",
        "getTransactionsByBlock",
    ];
    expected_methods.sort_unstable();
    require(
        version.supported_methods == expected_methods,
        "native method map mismatch",
    )?;
    require(
        version.implementation == env!("CARGO_PKG_VERSION"),
        "implementation version mismatch",
    )?;
    require(
        version.release_version.is_none() && version.bundle_manifest_digest.is_none(),
        "native claimed an installed release identity",
    )
}

async fn check_simulation(
    native: &NativeClient<HttpClient>,
    sender: ContractAddress,
    recipient: ContractAddress,
    calldata: Vec<u8>,
    before: output::BalanceResult,
) -> TestResult {
    // Native token transfer debits GetMsgSender. Explicit caller supplies that
    // frame context; this direct token invocation needs no assumed signature.
    let result = known(
        native
            .simulate_invocation(input::SimulateInvocationRequest {
                address: Base58(ADDRESS_NATIVE_TOKEN),
                entrypoint: HexBytes(NATIVE_TOKEN_TRANSFER_ENTRYPOINT.as_ref().to_vec()),
                calldata: HexBytes(calldata),
                caller: Some(sender),
                assumed_auth: None,
                gas_limit: Some(GAS),
                min_state_block_height: Some(before.state_block_height),
            })
            .await?,
    )?;
    require(
        matches!(result.output, output::InvocationOutput::Return { .. }),
        "token simulation did not return successfully",
    )?;
    require(
        !result.events.is_empty() && result.gas_used > 0,
        "simulation omitted events or gas",
    )?;
    require(
        result.state_block_height == before.state_block_height,
        "simulation snapshot mismatch",
    )?;
    let after = known(
        native
            .get_balance(input::AddressQuery { address: recipient })
            .await?,
    )?;
    require(
        after.raw_balance == before.raw_balance
            && after.state_block_height == before.state_block_height,
        "simulation mutated committed recipient balance",
    )
}

/// A development node traces every simulation. A wallet `execute` that
/// forwards a token transfer shows both frames: the wallet, and the native
/// token call it made. A batch returns each call's own trace.
async fn check_simulation_trace(
    native: &NativeClient<HttpClient>,
    sender: &LocalSigner,
    recipient: ContractAddress,
) -> TestResult {
    let account = PubkeyAccount::from_public_key_bytes(sender.verifying_key_bytes(), 0);
    let calldata = native_token_transfer_calldata(&recipient.0, AMOUNT)?;
    let invocation = build_default_wallet_call_transaction(BuildDefaultWalletCallTransaction {
        account: &account,
        target_address: ADDRESS_NATIVE_TOKEN,
        target_entrypoint: NATIVE_TOKEN_TRANSFER_ENTRYPOINT,
        target_calldata: &calldata,
        target_gas_limit: GAS / 2,
        gas_limit: GAS,
        block_expiry_height: 0,
        nonce: 0,
    })?
    .invocation;
    let call = input::Invocation {
        address: Base58(invocation.invoked_address),
        entrypoint: HexBytes(invocation.entrypoint.as_ref().to_vec()),
        calldata: HexBytes(invocation.calldata.0),
        caller: None,
        assumed_auth: Some(input::AssumedAuth::PubkeySignature {
            pubkey_hash: Base58(account.public_key_hash()),
            account_nonce: 0,
        }),
        gas_limit: Some(GAS),
    };
    let single = known(
        native
            .simulate_invocation(input::SimulateInvocationRequest {
                address: call.address,
                entrypoint: call.entrypoint.clone(),
                calldata: call.calldata.clone(),
                caller: None,
                assumed_auth: call.assumed_auth.clone(),
                gas_limit: call.gas_limit,
                min_state_block_height: None,
            })
            .await?,
    )?;
    require(
        matches!(single.output, output::InvocationOutput::Return { .. }),
        &format!("wallet simulation did not return: {single:?}"),
    )?;
    check_wallet_trace(single.trace.as_ref(), call.address)?;

    let batch = known(
        native
            .simulate_invocations(input::SimulateInvocationsRequest {
                invocations: vec![call.clone(), call],
                min_state_block_height: None,
            })
            .await?,
    )?;
    require(batch.results.len() == 2, "batch result count")?;
    for result in &batch.results {
        check_wallet_trace(result.trace.as_ref(), Base58(invocation.invoked_address))?;
    }
    Ok(())
}

fn check_wallet_trace(
    trace: Option<&output::SimulationTrace>,
    wallet: ContractAddress,
) -> TestResult {
    let trace = trace.ok_or_else(|| std::io::Error::other("development node returned no trace"))?;
    let [root, child] = trace.frames.as_slice() else {
        return Err(format!("expected the wallet frame and one nested call: {trace:?}").into());
    };
    let invoked = root
        .syscalls
        .iter()
        .find_map(|syscall| match &syscall.call {
            output::SyscallCall::Invoke { inputs, outputs } => Some((inputs, outputs.as_ref())),
            _ => None,
        });
    require(
        root.parent.is_none()
            && root.address == wallet
            && matches!(root.status, output::InvocationOutput::Return { .. }),
        &format!("root frame is not the returning wallet call: {root:?}"),
    )?;
    require(
        invoked.is_some_and(|(inputs, outputs)| {
            inputs.address == Base58(ADDRESS_NATIVE_TOKEN)
                && outputs.is_some_and(|outputs| outputs.child_frame == Some(1))
        }),
        &format!("wallet frame does not invoke the native token as frame 1: {root:?}"),
    )?;
    require(
        child.parent == Some(0)
            && child.depth == 1
            && child.address == Base58(ADDRESS_NATIVE_TOKEN)
            && matches!(child.status, output::InvocationOutput::Return { .. })
            && !child.storage_writes.is_empty(),
        &format!("nested token frame is wrong: {child:?}"),
    )
}

/// `getTransaction` returns exactly the two single-method results for one
/// committed transaction: its receipt, and its retained input.
async fn check_transaction_reads(
    native: &NativeClient<HttpClient>,
    committed: &output::TransactionReceipt,
) -> TestResult {
    let query = || input::TransactionQuery {
        transaction_hash: committed.transaction_hash,
    };
    let combined = known(native.get_transaction(query()).await?)?;
    let receipt = known(native.get_transaction_receipt(query()).await?)?;
    let retained = known(native.get_transaction_input(query()).await?)?;
    require(
        serde_json::to_value(&combined.receipt)? == serde_json::to_value(&receipt)?,
        &format!(
            "getTransaction receipt differs from getTransactionReceipt: {combined:?}; {receipt:?}"
        ),
    )?;
    require(
        serde_json::to_value(&combined.input)? == serde_json::to_value(&retained)?,
        &format!(
            "getTransaction input differs from getTransactionInput: {combined:?}; {retained:?}"
        ),
    )?;
    require(
        receipt.as_ref().is_some_and(|receipt| {
            serde_json::to_value(receipt).ok() == serde_json::to_value(committed).ok()
        }),
        "committed transaction has no matching receipt",
    )?;
    let output::TransactionInputResult::Available {
        transaction_hash,
        block_height,
        transaction_xdr,
    } = retained
    else {
        return Err(std::io::Error::other("committed transaction input is unavailable").into());
    };
    require(
        transaction_hash == committed.transaction_hash
            && block_height == committed.block_height
            && !transaction_xdr.0.is_empty(),
        "retained input does not describe the committed transaction",
    )
}

async fn check_block(
    native: &NativeClient<HttpClient>,
    height: &thruput_json_rpc_types::BlockHeight,
    network: &thruput_json_rpc_types::NetworkHash,
) -> TestResult {
    let block = known(
        native
            .get_block_by_height(input::BlockQuery {
                block_height: *height,
            })
            .await?,
    )?
    .ok_or_else(|| std::io::Error::other("committed receipt block is missing"))?;
    require(
        block.block_height == *height && block.network_hash == *network,
        "block metadata does not match receipt height and signing network",
    )?;
    let committed_tip = known(native.get_chain_tip(input::EmptyRequest {}).await?)?;
    require(
        block.block_height == committed_tip.block_height
            && block.block_hash == committed_tip.block_hash,
        "indexer block hash differs from the independently read DB tip",
    )?;
    for height in [0, height.as_blocks() + 100] {
        require(
            known(
                native
                    .get_block_by_height(input::BlockQuery {
                        block_height: thruput_xdr::types::BlockHeight::from_blocks(height),
                    })
                    .await?,
            )?
            .is_none(),
            "block outside authoritative coverage was not null",
        )?;
    }
    Ok(())
}

fn history_start() -> input::HistoryStart {
    input::HistoryStart::Ascending {
        anchor: input::AscendingAnchor::AtBeginning {},
    }
}

fn require_invalid_cursor<T: std::fmt::Debug>(result: Result<T, NativeClientError>) -> TestResult {
    match result {
        Err(NativeClientError::Application { data, .. })
            if matches!(data.as_ref(), DecodedError::Known { data, .. }
                if matches!(data.as_ref(), ErrorData::InvalidCursor { .. })) =>
        {
            Ok(())
        }
        other => Err(std::io::Error::other(format!(
            "changed history query did not produce typed invalidCursor: {other:?}"
        ))
        .into()),
    }
}

async fn check_history(
    native: &NativeClient<HttpClient>,
    sender: ContractAddress,
    recipient: ContractAddress,
    receipts: [&output::TransactionReceipt; 2],
) -> TestResult {
    check_root_history(native, sender, recipient, receipts).await?;
    check_event_history(native, recipient, receipts).await?;
    check_block_history(native, receipts).await
}

async fn check_root_history(
    native: &NativeClient<HttpClient>,
    sender: ContractAddress,
    recipient: ContractAddress,
    receipts: [&output::TransactionReceipt; 2],
) -> TestResult {
    let mut root_query = input::RootAddressQuery {
        address: sender,
        start: Some(history_start()),
        cursor: None,
        limit: Some(1),
    };
    let first = known(
        native
            .get_transactions_by_root_address(root_query.clone())
            .await?,
    )?;
    require(
        first.transactions.len() == 1
            && first.transactions[0].transaction_hash == receipts[0].transaction_hash,
        "root history did not start with the first wallet transaction",
    )?;
    let cursor = first.next_cursor.ok_or_else(|| {
        std::io::Error::other("root history omitted continuation before the second transaction")
    })?;
    root_query.start = None;
    root_query.cursor = Some(cursor);
    let mut changed = root_query.clone();
    changed.address = recipient;
    require_invalid_cursor(native.get_transactions_by_root_address(changed).await)?;
    root_query.limit = Some(10);
    let rest = known(native.get_transactions_by_root_address(root_query).await?)?;
    require(
        rest.transactions.len() == 1
            && rest.transactions[0].transaction_hash == receipts[1].transaction_hash
            && rest.next_cursor.is_none(),
        "root continuation duplicated or omitted a transaction, or ignored a changed limit",
    )?;
    let mut descending = input::RootAddressQuery {
        address: sender,
        start: Some(input::HistoryStart::Descending {
            anchor: input::DescendingAnchor::AtEnd {},
        }),
        cursor: None,
        limit: Some(1),
    };
    let last = known(
        native
            .get_transactions_by_root_address(descending.clone())
            .await?,
    )?;
    require(
        last.transactions.len() == 1
            && last.transactions[0].transaction_hash == receipts[1].transaction_hash,
        "descending root history did not start with the latest transaction",
    )?;
    descending.start = None;
    descending.cursor = Some(last.next_cursor.ok_or_else(|| {
        std::io::Error::other("descending root history omitted its continuation")
    })?);
    let previous = known(native.get_transactions_by_root_address(descending).await?)?;
    require(
        previous.transactions.len() == 1
            && previous.transactions[0].transaction_hash == receipts[0].transaction_hash
            && previous.next_cursor.is_none(),
        "root continuation lost descending order",
    )?;
    let incoming = known(
        native
            .get_transactions_by_root_address(input::RootAddressQuery {
                address: recipient,
                start: Some(history_start()),
                cursor: None,
                limit: Some(10),
            })
            .await?,
    )?;
    require(
        incoming.transactions.is_empty() && incoming.next_cursor.is_none(),
        "root history included incoming transfers",
    )?;
    Ok(())
}

async fn check_event_history(
    native: &NativeClient<HttpClient>,
    recipient: ContractAddress,
    receipts: [&output::TransactionReceipt; 2],
) -> TestResult {
    let mut event_query = input::EventQuery {
        filters: vec![input::EventFilter {
            addresses: vec![Base58(ADDRESS_NATIVE_TOKEN)],
            topics: None,
        }],
        // Bootstrap transactions also emit token events. Start at the first
        // transfer so this walk can be compared exactly with its two receipts.
        start: Some(input::HistoryStart::Ascending {
            anchor: input::AscendingAnchor::AtHeight {
                block_height: receipts[0].block_height,
            },
        }),
        cursor: None,
        limit: Some(1),
    };
    let first = known(native.get_events(event_query.clone()).await?)?;
    require(
        first.events.len() == 1,
        "event page did not honor limit one",
    )?;
    let cursor = first.next_cursor.ok_or_else(|| {
        std::io::Error::other("event history omitted continuation before the second transfer")
    })?;
    event_query.start = None;
    event_query.cursor = Some(cursor);
    let mut changed = event_query.clone();
    changed.filters[0].addresses = vec![recipient];
    require_invalid_cursor(native.get_events(changed).await)?;
    let mut events = first.events;
    // Empty nonterminal pages must be followed. This range has only two
    // transactions, so this guard catches a cursor that stops making progress.
    for _ in 0..16 {
        let page = known(native.get_events(event_query.clone()).await?)?;
        events.extend(page.events);
        if page.next_cursor.is_none() {
            event_query.cursor = None;
            break;
        }
        require(
            page.next_cursor != event_query.cursor,
            "event cursor did not advance",
        )?;
        event_query.cursor = page.next_cursor;
    }
    require(
        event_query.cursor.is_none(),
        "event history failed to terminate",
    )?;
    check_history_event_payloads(&events, receipts)?;
    // Descending history also contains older bootstrap events. Compare the
    // newest prefix with the reversed ascending range before reaching those.
    let mut descending = input::EventQuery {
        filters: event_query.filters,
        start: Some(input::HistoryStart::Descending {
            anchor: input::DescendingAnchor::AtHeight {
                block_height: receipts[1].block_height,
            },
        }),
        cursor: None,
        limit: Some(1),
    };
    for expected in events.iter().rev() {
        let page = known(native.get_events(descending.clone()).await?)?;
        require(
            page.events.len() == 1
                && serde_json::to_value(&page.events[0])? == serde_json::to_value(expected)?,
            "event continuation lost descending order or event identity",
        )?;
        require(
            page.next_cursor != descending.cursor,
            "descending event cursor did not advance",
        )?;
        descending.start = None;
        descending.cursor = page.next_cursor;
    }
    Ok(())
}

fn check_history_event_payloads(
    events: &[output::IdentifiedEvent],
    receipts: [&output::TransactionReceipt; 2],
) -> TestResult {
    let expected_count = receipts
        .iter()
        .map(|receipt| {
            receipt
                .events
                .iter()
                .filter(|event| event.address == Base58(ADDRESS_NATIVE_TOKEN))
                .count()
        })
        .sum::<usize>();
    require(
        events.len() == expected_count,
        &format!(
            "event history returned {} token events; expected {expected_count}",
            events.len()
        ),
    )?;
    for receipt in receipts {
        let actual = events
            .iter()
            .filter(|event| event.transaction_hash == receipt.transaction_hash)
            .collect::<Vec<_>>();
        let expected = receipt
            .events
            .iter()
            .enumerate()
            .filter(|(_, event)| event.address == Base58(ADDRESS_NATIVE_TOKEN))
            .collect::<Vec<_>>();
        require(
            actual.len() == expected.len(),
            "event transaction identity mismatch",
        )?;
        for (event, (sequence, emitted)) in actual.into_iter().zip(expected) {
            require(
                event.block_height == receipt.block_height
                    && event.sequence_number as usize == sequence
                    && serde_json::to_value(&event.event)? == serde_json::to_value(emitted)?,
                "event identity or payload differs from the committed receipt",
            )?;
        }
    }
    Ok(())
}

async fn check_block_history(
    native: &NativeClient<HttpClient>,
    receipts: [&output::TransactionReceipt; 2],
) -> TestResult {
    for receipt in receipts {
        let block = known(
            native
                .get_transactions_by_block(input::BlockPageRequest {
                    block_height: receipt.block_height,
                    start: Some(input::BlockStart {
                        order: IterationOrder::Ascending,
                    }),
                    cursor: None,
                    limit: Some(10),
                })
                .await?,
        )?;
        require(
            block.transactions.len() == 1
                && block.transactions[0].transaction_hash == receipt.transaction_hash
                && block.transactions[0].block_height == receipt.block_height
                && block.next_cursor.is_none(),
            "exact-block history did not contain exactly its committed transaction",
        )?;
    }
    Ok(())
}

async fn check_block_continuations(
    node: &NodeSupervisorHandle,
    native: &NativeClient<HttpClient>,
    sender: &LocalSigner,
    recipient: ContractAddress,
    signing_network: thruput_xdr::types::NetworkHash,
) -> TestResult {
    // Manual production keeps both admitted transactions in the same block;
    // there is no timer or race with the instant block driver.
    let mut hashes = Vec::new();
    for nonce in [3, 4] {
        hashes.push(submit_transfer(native, sender, recipient, signing_network, nonce, GAS).await?);
    }
    let block = node.block_producer().produce_block().await?;
    for hash in &hashes {
        let receipt = wait_for_receipt(native, signing_network, *hash).await?;
        require(
            receipt.block_height.as_blocks() == block.height,
            "batch transactions committed in different blocks",
        )?;
    }
    hashes.sort_by_key(|hash| hash.0.0);
    for order in [IterationOrder::Ascending, IterationOrder::Descending] {
        let mut expected = hashes.clone();
        if order == IterationOrder::Descending {
            expected.reverse();
        }
        let mut query = input::BlockPageRequest {
            block_height: thruput_xdr::types::BlockHeight::from_blocks(block.height),
            start: Some(input::BlockStart { order }),
            cursor: None,
            limit: Some(1),
        };
        for (index, hash) in expected.iter().enumerate() {
            let page = known(native.get_transactions_by_block(query.clone()).await?)?;
            require(
                page.transactions.len() == 1
                    && page.transactions[0].transaction_hash == *hash
                    && page.transactions[0].block_height == query.block_height,
                "exact-block continuation lost order or transaction identity",
            )?;
            require(
                page.next_cursor.is_some() == (index + 1 < expected.len()),
                "exact-block continuation ended early or repeated its terminal row",
            )?;
            if let Some(cursor) = &page.next_cursor {
                require(
                    Some(cursor) != query.cursor.as_ref(),
                    "block cursor did not advance",
                )?;
                let mut changed = query.clone();
                changed.start = None;
                changed.cursor = Some(cursor.clone());
                changed.block_height =
                    thruput_xdr::types::BlockHeight::from_blocks(block.height + 1);
                require_invalid_cursor(native.get_transactions_by_block(changed).await)?;
            }
            query.start = None;
            query.cursor = page.next_cursor;
        }
    }
    check_transaction_count(
        native,
        thruput_xdr::types::BlockHeight::from_blocks(block.height),
        hashes.len(),
    )
    .await
}

/// `transactionCount` is the number of refs a complete exact-block walk
/// returns, and that is the number of transactions committed at the height.
async fn check_transaction_count(
    native: &NativeClient<HttpClient>,
    height: thruput_xdr::types::BlockHeight,
    committed: usize,
) -> TestResult {
    let block = known(
        native
            .get_block_by_height(input::BlockQuery {
                block_height: height,
            })
            .await?,
    )?
    .ok_or_else(|| std::io::Error::other("committed block is missing"))?;
    let mut walked = 0;
    let mut query = input::BlockPageRequest {
        block_height: height,
        start: Some(input::BlockStart {
            order: IterationOrder::Ascending,
        }),
        cursor: None,
        limit: Some(1),
    };
    loop {
        let page = known(native.get_transactions_by_block(query.clone()).await?)?;
        walked += page.transactions.len();
        let Some(cursor) = page.next_cursor else {
            break;
        };
        query.start = None;
        query.cursor = Some(cursor);
    }
    require(
        block.transaction_count == u64::try_from(walked)? && walked == committed,
        &format!(
            "transactionCount {} differs from the {walked} refs walked ({committed} committed) at {height:?}",
            block.transaction_count
        ),
    )
}
