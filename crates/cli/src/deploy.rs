use std::path::{Path, PathBuf};

use serde_json::json;
use thruput_json_rpc_types::hex::HexBytes;
use thruput_json_rpc_types::responses::{ReceiptExecution, TransactionReceipt};
use thruput_json_rpc_types::transaction::TxHash;
use thruput_signing::{
    BuildDeployTransaction, DEFAULT_TX_GAS_LIMIT, SchemeSigner, SignTransactionParams,
    build_deploy_transaction, derive_deploy_address, sign_and_encode_transaction_hex,
    source_address_auth_claim,
};
use thruput_xdr::contract::{Contract, ContractBlob};
use thruput_xdr::transaction::Transaction;
use thruput_xdr::types::{ContractAddress, NetworkHash};
use xdr_common::VecM;

use crate::account_resolution::{bind_sender_to_network, resolve_sender_account};
use crate::artifacts::{ArtifactKind, ArtifactOptions, ResolvedArtifact};
use crate::config::{ProfileOverrides, ResolvedProfile, resolve_profile_with_overrides};

use crate::result::{CommandError, CommandResult};
use crate::terminal::render_shell_arg;
use crate::tx_utils::{
    command_error_for_exec_status, format_tx_hash, nonce_from_timestamp, print_failed_receipt_data,
    resolve_block_expiry_height, summarize_exec_status,
};
use crate::{CliError, Print};

mod funding;

/// Current schema version for `deploy --json` data payloads.
pub const DEPLOY_JSON_SCHEMA_VERSION: u32 = 9;

/// Native tokens that `thruput test --integration` transfers to the contract it deploys.
///
/// Matches the `100_000_000` storage tokens the removed local dev wallet contract
/// moved to every address it deployed. hogd charges storage to the contract's
/// own address, so an unfunded contract's initializer would never commit.
pub(crate) const INTEGRATION_DEPLOY_FUND_TOKENS: &str = "10";

/// Explicit native deployment funding and initialization.
#[derive(Debug, Default)]
pub struct DeploymentOptions<'a> {
    /// Inspect deployment collateral without loading a signer or submitting.
    pub estimate: bool,
    /// Match file supplying a deployment nonce for the exact sender and contract.
    pub vanity: Option<&'a Path>,
    /// Exact native token transfer, including zero to skip funding.
    pub fund: Option<&'a str>,
    /// Method name from the artifact spec, or an explicit eight-byte selector.
    pub init_method: Option<&'a str>,
    /// Typed method arguments, or one raw hex argument with an explicit selector.
    pub init_args: &'a [String],
    /// Initializer gas budget. Defaults to the ordinary call budget.
    pub init_gas_limit: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
struct InitializerReport {
    method: String,
    entrypoint_id: String,
    #[serde(with = "thruput_json_rpc_types::decimal")]
    #[schemars(with = "thruput_json_rpc_types::decimal::Decimal<u64>")]
    gas_limit: u64,
    calldata: HexBytes,
}

/// Exact effects and identity of a native deployment.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
struct NativeDeployment {
    sender: String,
    network_hash: String,
    contract_hash: String,
    deployment_nonce: String,
    #[serde(with = "thruput_json_rpc_types::decimal")]
    #[schemars(with = "thruput_json_rpc_types::decimal::Decimal<i64>")]
    expiry_height: i64,
    #[serde(with = "thruput_json_rpc_types::decimal")]
    #[schemars(with = "thruput_json_rpc_types::decimal::Decimal<u64>")]
    gas_limit: u64,
    funding_tokens: String,
    funding_raw_amount: String,
    initializer: Option<InitializerReport>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeployAddressSource {
    Receipt,
}

/// Fully prepared deploy submission inputs shared by live execution and dry-run flows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PreparedDeploy {
    network_hash: NetworkHash,
    initializer_metadata: Option<crate::codec::CallMetadata>,
    tx_hash: TxHash,
    native: Option<NativeDeployment>,
    pub(crate) rpc_url: String,
    pub(crate) profile_name: String,
    pub(crate) wallet_name: Option<String>,
    pub(crate) wallet_address: String,
    pub(crate) artifact: ResolvedArtifact,
    pub(crate) artifact_bytes_len: usize,
    pub(crate) predicted_address: String,
    pub(crate) wallet_entrypoint_id: String,
    pub(crate) wallet_entrypoint_source: &'static str,
    pub(crate) tx_hex: String,
    pub(crate) package_name: Option<String>,
}

#[derive(Debug)]
struct DeployPlan {
    initializer_metadata: Option<crate::codec::CallMetadata>,
    tx_hash: TxHash,
    native: Option<NativeDeployment>,
    rpc_url: String,
    profile_name: String,
    wallet_name: Option<String>,
    wallet_address: String,
    artifact: ResolvedArtifact,
    artifact_bytes_len: usize,
    predicted_address: String,
    wallet_entrypoint_id: String,
    wallet_entrypoint_source: &'static str,
    package_name: Option<String>,
    transaction: Transaction,
    signer: SchemeSigner,
    network_hash: NetworkHash,
}

/// Submitted deploy metadata after a live deploy transaction is accepted.
#[derive(Debug, Clone)]
pub(crate) struct SubmittedDeploy {
    pub(crate) tx_hash: TxHash,
    pub(crate) receipt: TransactionReceipt,
    pub(crate) contract_address: Option<String>,
    pub(crate) address_source: Option<DeployAddressSource>,
}

/// Deploy a contract to the network.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub fn run(
    artifact_path: Option<&Path>,
    options: &DeploymentOptions<'_>,
    package: Option<&str>,
    alias: Option<&str>,
    dry_run: bool,
    force: bool,
    wallet: Option<&str>,
    artifacts: &ArtifactOptions,
    profile: Option<&str>,
    overrides: &ProfileOverrides,
    cmd: &'static str,
    print: &Print,
) -> Result<(), CliError> {
    if options.estimate && options.vanity.is_some() {
        return Err(CliError::VanityEstimateConflict);
    }
    let cwd = std::env::current_dir()?;
    let resolved = resolve_profile_with_overrides(&cwd, profile, overrides)?;
    if options.estimate {
        let artifact = if let Some(path) = artifact_path {
            ResolvedArtifact {
                kind: crate::artifacts::infer_artifact_kind(path)?,
                path: path.to_path_buf(),
            }
        } else {
            crate::artifacts::resolve_thruput_artifact(&cwd, artifacts, package)?.artifact
        };
        let bytes = std::fs::read(&artifact.path)?;
        let report = funding::read(
            resolved.rpc_endpoint()?,
            &bytes,
            options.init_method.is_some(),
        )?;
        print.group(crate::print::Outcome::DryRun, "Deployment funding", |print| {
            print.detail("artifact bytes", report.artifact_bytes);
            print.detail("balance deposit (native tokens)", crate::native_token::format_amount(report.balance_deposit()));
            print.detail("deployment collateral (native tokens)", crate::native_token::format_amount(report.deployment_cost()));
            print.detail("minimum funding (native tokens)", &report.minimum_funding_tokens);
            print.detail("observed height", *report.execution.observed_tip.block_height);
            print.note("The minimum leaves no free balance for future storage. Sender storage and gas capacity are separate.");
            if options.init_method.is_some() {
                print.note("Initializer storage funding is unknown; choose an explicit total --fund amount.");
            }
        });
        print.json(&CommandResult::new(cmd, report))?;
        return Ok(());
    }
    if !dry_run {
        print.require_confirmation_available(force, "deploy a contract")?;
    }
    let plan = prepare_deploy_plan(
        &cwd,
        &resolved,
        artifact_path,
        options,
        package,
        artifacts,
        wallet,
        print,
    )?;
    if !dry_run
        && !print.confirm_review(
            "Review deployment",
            force,
            "deploy a contract",
            "Deploy this contract?",
            |print| {
                print.detail("artifact", plan.artifact.path.display());
                if let Some(package) = package {
                    print.detail("package", package);
                }
                print.detail(
                    "wallet",
                    plan.wallet_name.as_deref().unwrap_or(&plan.wallet_address),
                );
                print.detail("profile", &plan.profile_name);
                if let Some(native) = &plan.native {
                    print.detail("RPC", &plan.rpc_url);
                    print.detail("sender", &native.sender);
                    print.detail("network hash", &native.network_hash);
                    print.detail("contract hash", &native.contract_hash);
                    print.detail("deployment nonce", &native.deployment_nonce);
                    print.detail("predicted address", &plan.predicted_address);
                    print.detail("funding (native tokens)", &native.funding_tokens);
                    print_initializer(native.initializer.as_ref(), print);
                    print.detail("expiry height", native.expiry_height);
                    print.detail("gas budget", native.gas_limit);
                    print.detail("tx", format_tx_hash(&plan.tx_hash));
                    print.warn("Funding, deployment and optional initialization commit atomically; retained balance depends on storage collateral.");
                }
            },
        )?
    {
        print.cancelled();
        return Ok(());
    }
    let prepared = sign_deploy_plan(plan)?;
    if dry_run {
        return print_dry_run(&prepared, cmd, print);
    }

    crate::tx_utils::print_prepared_transaction(&prepared.tx_hex, print);
    let task = crate::print::progress::Task::start(print, "Submitting deployment", true);
    task.print().phase(format_args!(
        "Deploying {} artifact",
        prepared.artifact.kind.as_str()
    ));

    let submitted = match submit_prepared_deploy_and_resolve(&prepared) {
        Ok(submitted) => submitted,
        Err(
            error @ (CliError::NativeDeploymentUnverified { .. }
            | CliError::NativeRpcFailure { .. }),
        ) => {
            let _ = task.finish();
            return report_unverified_native_deploy(&prepared, &error, cmd, print);
        }
        Err(error) => return Err(error),
    };
    let tx_hash = submitted.tx_hash;
    let receipt = submitted.receipt;
    let warnings = task.finish();
    let contract_addr_hex = submitted.contract_address;
    let address_source = submitted.address_source;

    // Print result using the invocation directory retained before submission.
    let tx_hash_formatted = format_tx_hash(&tx_hash);
    let decoded_abort =
        crate::tx_utils::decode_receipt_abort(&receipt, prepared.initializer_metadata.as_ref());
    let insufficient_funding =
        is_insufficient_deploy_funding(&receipt, decoded_abort.as_ref(), Some(&prepared));
    print.group(
        if matches!(receipt.execution, ReceiptExecution::Return { .. }) {
            crate::print::Outcome::Success
        } else {
            crate::print::Outcome::Error
        },
        "Deployment",
        |print| {
            match &receipt.execution {
                ReceiptExecution::Return { .. } => {
                    let contract_addr_hex = contract_addr_hex
                        .as_deref()
                        .expect("bug: successful deploy must resolve a contract address");
                    print.success("Deployed contract");
                    print.detail("address", contract_addr_hex);
                    print.detail("tx", &tx_hash_formatted);
                    print.detail("height", *receipt.block_height);
                    print.detail("gas used", receipt.gas_used);
                }
                other => {
                    if insufficient_funding {
                        print_insufficient_deploy_funding(&prepared, print);
                    } else {
                        print.warn(format_args!("Deploy {}", summarize_exec_status(other)));
                    }
                    print.detail("tx", &tx_hash_formatted);
                    print.detail("height", *receipt.block_height);
                    print_failed_receipt_data(&receipt, decoded_abort.as_ref(), print);
                }
            }
            for warning in &warnings {
                print.warn(warning);
            }
        },
    );

    // Save contract alias
    let mut alias_warnings: Vec<crate::checks::Finding> = Vec::new();
    if matches!(&receipt.execution, ReceiptExecution::Return { .. }) {
        // `--alias` wins; otherwise the alias is the package name, which is what
        // an author reads back with `thruput call <name>`. There is no third
        // source. `--artifact` names a bare binary and carries no package, so
        // with no `--alias` nothing is recorded: this used to fall back to the
        // project directory name, which agrees with the package name only by
        // luck in a single-package project and disagrees in any workspace.
        //
        // `cwd` is a search start, not a project root: profile_write_path
        // resolves it to the nearest thruput.toml, or the global config when
        // there is none, so an alias deployed outside a project lands in the
        // global profile rather than being dropped. With no profile anywhere,
        // the save reports NoActiveProfile and that surfaces as the warning
        // below.
        if let Some(contract_addr_hex) = contract_addr_hex.as_deref() {
            match alias.or(prepared.package_name.as_deref()) {
                Some(name) => match crate::config::save_profile_contract_alias(
                    &cwd,
                    Some(&prepared.profile_name),
                    name,
                    contract_addr_hex,
                ) {
                    Ok(_) => print.detail("alias", format_args!("{name} -> {contract_addr_hex}")),
                    // The contract is deployed; only the local record failed.
                    // Say that rather than confirming an alias that was never
                    // written, and do not fail a command whose on-chain work
                    // succeeded. `print.warn` is a no-op under --json, so the
                    // same fact also goes into the envelope's warnings, where a
                    // script can see it.
                    Err(error) => {
                        let message = format!(
                            "deployed, but recording the alias `{name}` in thruput.toml \
                             failed: {error}"
                        );
                        print.warn(&message);
                        alias_warnings.push(crate::checks::Finding {
                            level: crate::checks::FindingLevel::Warn,
                            code: "deploy.alias_not_saved",
                            message,
                            hint: Some(
                                "the contract is deployed; re-record the alias by hand in \
                                 thruput.toml"
                                    .into(),
                            ),
                        });
                    }
                },
                None => print.detail(
                    "alias",
                    "not recorded (no package name); pass --alias to name it",
                ),
            }
        }
    }

    let command_error =
        command_error_for_deploy_receipt(&receipt, decoded_abort.as_ref(), Some(&prepared));
    let mut data = json!({
        "schemaVersion": DEPLOY_JSON_SCHEMA_VERSION,
        "txHash": tx_hash_formatted,
        "artifactKind": prepared.artifact.kind.as_str(),
        "artifactPath": &prepared.artifact.path,
        "artifactBytes": prepared.artifact_bytes_len.to_string(),
        "address": contract_addr_hex,
        "addressSource": address_source.map(|DeployAddressSource::Receipt| "receipt"),
        "blockHeight": receipt.block_height.to_string(),
        "execution": receipt.execution,
        "events": receipt.events,
        "gasUsed": receipt.gas_used.to_string(),
        "walletEntrypointId": prepared.wallet_entrypoint_id,
        "walletEntrypointSource": prepared.wallet_entrypoint_source,
    });
    if let Some(native) = &prepared.native {
        data["nativeDeployment"] =
            serde_json::to_value(native).map_err(|e| CliError::Other(e.to_string()))?;
        data["predictedAddress"] = json!(prepared.predicted_address);
        data["rpcUrl"] = json!(prepared.rpc_url);
    }
    if command_error.is_some() {
        crate::tx_utils::insert_abort_json(&mut data, decoded_abort.as_ref());
    }
    if let Some(error) = command_error {
        print.json(&CommandResult::failure_with_error(cmd, data, error))?;
        return Err(CliError::CommandReportedFailure);
    }
    print.json(&CommandResult::with_warnings(cmd, alias_warnings, data))?;

    Ok(())
}

fn command_error_for_deploy_receipt(
    receipt: &TransactionReceipt,
    decoded_abort: Option<&Result<crate::codec::DecodedAbort, crate::codec::AbortDecodeError>>,
    prepared: Option<&PreparedDeploy>,
) -> Option<CommandError> {
    if is_insufficient_deploy_funding(receipt, decoded_abort, prepared) {
        let hint = prepared.map_or_else(
            || {
                "fund the signing wallet before retrying; when the selected profile has a faucet, run `thruput airdrop <WALLET>`".to_owned()
            },
            |prepared| {
                let [balance, airdrop] = deploy_funding_commands(prepared);
                format!(
                    "fund the signing wallet before retrying; inspect it with `{balance}`, then run `{airdrop}` when the selected profile has a faucet"
                )
            },
        );
        return Some(
            CommandError::new(
                "transaction_insufficient_funds",
                "the signing wallet has insufficient native tokens to fund another contract deployment",
                json!({
                    "reason": "nativeTokenTransferOverdraft",
                    "walletEntrypoint": "deploy",
                    "erc20Error": "tooLarge",
                }),
            )
            .with_hint(hint),
        );
    }
    command_error_for_exec_status(&receipt.execution)
}

fn is_insufficient_deploy_funding(
    receipt: &TransactionReceipt,
    decoded_abort: Option<&Result<crate::codec::DecodedAbort, crate::codec::AbortDecodeError>>,
    prepared: Option<&PreparedDeploy>,
) -> bool {
    // Forwarded errors do not identify their stage. An initializer may also
    // transfer tokens, so its ERC20 error is not proof of a funding failure.
    if prepared.is_some_and(|prepared| {
        prepared
            .native
            .as_ref()
            .is_some_and(|native| native.initializer.is_some())
    }) {
        return false;
    }
    if !matches!(receipt.execution, ReceiptExecution::Abort { .. }) {
        return false;
    }
    crate::codec::is_erc20_too_large(decoded_abort)
}

fn deploy_funding_commands(prepared: &PreparedDeploy) -> [String; 2] {
    let wallet = prepared
        .wallet_name
        .as_deref()
        .unwrap_or(&prepared.wallet_address);
    let wallet = render_shell_arg(wallet);
    let profile = render_shell_arg(&format!("--profile={}", prepared.profile_name));
    [
        format!("thruput balance {profile} -- {wallet}"),
        format!("thruput airdrop {profile} -- {wallet}"),
    ]
}

fn print_insufficient_deploy_funding(prepared: &PreparedDeploy, print: &Print) {
    let wallet = prepared
        .wallet_name
        .as_deref()
        .unwrap_or(&prepared.wallet_address);
    let wallet = crate::terminal::terminal_safe(wallet);
    print.warn(format_args!(
        "Deploy failed because wallet `{wallet}` has insufficient native tokens for deployment"
    ));
    print.detail("wallet address", &prepared.wallet_address);
    print.detail(
        "profile",
        crate::terminal::terminal_safe(&prepared.profile_name),
    );
    print.status(
        "The project alias and prior deployment are not the cause; fund the selected wallet and retry the original deploy command.",
    );
    print.next_steps(&deploy_funding_commands(prepared));
}

fn print_dry_run(
    prepared: &PreparedDeploy,
    cmd: &'static str,
    print: &Print,
) -> Result<(), CliError> {
    print.group(crate::print::Outcome::DryRun, "Deployment", |print| {
        print.status(format_args!(
            "Prepared dry-run deploy for {} artifact ({} bytes) to {}.",
            prepared.artifact.kind.as_str(),
            prepared.artifact_bytes_len,
            prepared.rpc_url
        ));
        print.status(format_args!(
            "  predicted address: {}",
            prepared.predicted_address
        ));
        if let Some(native) = &prepared.native {
            print.detail("sender", &native.sender);
            print.detail("network hash", &native.network_hash);
            print.detail("contract hash", &native.contract_hash);
            print.detail("deployment nonce", &native.deployment_nonce);
            print.detail("funding (native tokens)", &native.funding_tokens);
            print_initializer(native.initializer.as_ref(), print);
            print.detail("expiry height", native.expiry_height);
            print.detail("gas budget", native.gas_limit);
            print.warn(
                "Funding is the authorized transfer, not a minimum-cost estimate or final balance.",
            );
        }
        print.detail("tx", format_tx_hash(&prepared.tx_hash));
        print.status(format_args!("  signed tx: {}", prepared.tx_hex));
        print.status("  submitted: no (--dry-run)");
    });

    print.json(&CommandResult::new(
        cmd,
        json!({
            "schemaVersion": DEPLOY_JSON_SCHEMA_VERSION,
            "dryRun": true,
            "submitted": false,
            "rpcUrl": prepared.rpc_url,
            "artifactKind": prepared.artifact.kind.as_str(),
            "artifactPath": &prepared.artifact.path,
            "artifactBytes": prepared.artifact_bytes_len.to_string(),
            "predictedAddress": prepared.predicted_address,
            "walletEntrypointId": prepared.wallet_entrypoint_id,
            "walletEntrypointSource": prepared.wallet_entrypoint_source,
            "signedTx": prepared.tx_hex,
            "txHash": format_tx_hash(&prepared.tx_hash),
            "nativeDeployment": prepared.native,
        }),
    ))?;

    Ok(())
}

/// Submit a previously prepared deploy transaction and wait for its receipt.
pub(crate) fn submit_prepared_deploy(
    prepared: &PreparedDeploy,
) -> Result<(TxHash, TransactionReceipt), CliError> {
    let rt = tokio::runtime::Runtime::new().map_err(|e| CliError::RuntimeInit(e.to_string()))?;
    rt.block_on(async {
        let client =
            thruput_client::NativeClient::new(crate::http_client::rpc_client(&prepared.rpc_url)?);
        submit_native_deploy(
            prepared,
            &client,
            thruput_client::ReceiptPollConfig::default(),
        )
        .await
    })
}

/// Submit a deploy transaction and resolve the deployed contract address when successful.
pub(crate) fn submit_prepared_deploy_and_resolve(
    prepared: &PreparedDeploy,
) -> Result<SubmittedDeploy, CliError> {
    let (tx_hash, receipt) = submit_prepared_deploy(prepared)?;
    let predicted_address =
        ContractAddress::from(parse_predicted_address(&prepared.predicted_address)?);
    let (contract_address, address_source) = match &receipt.execution {
        ReceiptExecution::Return { return_data } => {
            let (address, source) = if prepared.native.is_some() {
                resolve_native_deployed_address(return_data, &predicted_address)
            } else {
                resolve_deployed_address(return_data)
            }
            .map_err(|error| {
                crate::native_rpc::failure(
                    error.to_string(),
                    json!({
                        "submission":"acknowledged", "receipt":receipt,
                        "transactionHash":format_tx_hash(&tx_hash),
                        "commitment":{"blockHeight":receipt.block_height.to_string()}
                    }),
                )
            })?;
            (Some(address), Some(source))
        }
        _ => (None, None),
    };

    Ok(SubmittedDeploy {
        tx_hash,
        receipt,
        contract_address,
        address_source,
    })
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn prepare_deploy_plan(
    cwd: &Path,
    resolved: &ResolvedProfile,
    artifact_path: Option<&Path>,
    options: &DeploymentOptions<'_>,
    package: Option<&str>,
    artifacts: &ArtifactOptions,
    wallet: Option<&str>,
    print: &Print,
) -> Result<DeployPlan, CliError> {
    resolved.rpc_endpoint()?;

    let (artifact, package_name) = if let Some(path) = artifact_path {
        (
            ResolvedArtifact {
                kind: crate::artifacts::infer_artifact_kind(path)?,
                path: path.to_path_buf(),
            },
            None,
        )
    } else {
        let resolved_artifact =
            crate::artifacts::resolve_thruput_artifact(cwd, artifacts, package)?;
        warn_if_stale(
            &resolved_artifact.artifact,
            &resolved_artifact.package_root,
            &resolved_artifact.package_name,
            print,
        );
        (
            resolved_artifact.artifact,
            Some(resolved_artifact.package_name),
        )
    };
    let artifact_bytes = std::fs::read(&artifact.path)?;

    prepare_deploy_transaction_plan(
        artifact,
        artifact_bytes,
        package_name,
        resolved,
        wallet,
        options,
        None,
    )
}

/// Build and sign the deploy transaction `thruput test --integration` submits.
///
/// The local-user sender is a native account, so the deployment funds the new
/// contract with [`INTEGRATION_DEPLOY_FUND_TOKENS`].
pub(crate) fn prepare_deploy_for_rpc_with_manifest(
    artifact_path: &Path,
    rpc_url: &str,
    key_name: &str,
    signer: thruput_signing::LocalSigner,
    runtime_manifest: Option<PathBuf>,
) -> Result<PreparedDeploy, CliError> {
    let artifact_bytes = std::fs::read(artifact_path)?;
    let profile = ResolvedProfile {
        name: "integration".into(),
        network: None,
        rpc_url: Some(rpc_url.into()),
        network_hash: None,
        rpc_url_cli_override: false,
        default_key: Some(key_name.into()),
        default_wallet: None,
        runtime_manifest,
        runtime_manifest_cli_override: false,
        runtime_artifacts_dir: None,
        contracts: std::collections::BTreeMap::default(),
        wallets: std::collections::BTreeMap::default(),
        source: None,
    };
    let account =
        thruput_signing::PubkeyAccount::from_public_key_bytes(signer.verifying_key_bytes(), 0);
    let sender = crate::account_resolution::ResolvedTransactionSender {
        native_account: Some(account.clone()),
        wallet_name: None,
        wallet_address: account.address(),
        signer: signer.into(),
        network_hash: crate::account_resolution::resolve_network_hash(&profile, key_name)?,
    };
    sign_deploy_plan(prepare_deploy_transaction_plan(
        ResolvedArtifact {
            kind: ArtifactKind::Rv32,
            path: artifact_path.to_path_buf(),
        },
        artifact_bytes,
        None,
        &profile,
        None,
        &DeploymentOptions {
            fund: Some(INTEGRATION_DEPLOY_FUND_TOKENS),
            ..DeploymentOptions::default()
        },
        Some(sender),
    )?)
}

/// Wrap raw artifact bytes exactly as they are represented in a deployment transaction.
pub(crate) fn deployment_contract(kind: ArtifactKind, bytes: Vec<u8>) -> Contract {
    match kind {
        ArtifactKind::Rv32 => Contract::kRv32 {
            rv32_contract: ContractBlob {
                data: xdr_common::BytesM(bytes),
            },
        },
    }
}

#[allow(clippy::too_many_lines)]
fn prepare_deploy_transaction_plan(
    artifact: ResolvedArtifact,
    artifact_bytes: Vec<u8>,
    package_name: Option<String>,
    profile: &ResolvedProfile,
    selected_wallet: Option<&str>,
    options: &DeploymentOptions<'_>,
    sender: Option<crate::account_resolution::ResolvedTransactionSender>,
) -> Result<DeployPlan, CliError> {
    let spec =
        crate::contract_spec::load_artifact_spec_bytes(&artifact_bytes)?.ok_or_else(|| {
            CliError::SpecFailed(
            "deployment requires an embedded contract spec; rebuild with the current SDK tooling"
                .into(),
        )
        })?;
    let rpc_url = profile.rpc_endpoint()?;
    if options.init_method.is_none()
        && (!options.init_args.is_empty() || options.init_gas_limit.is_some())
    {
        return Err(CliError::InvalidDeploymentInitializer {
            message: "initializer arguments and gas require --init <METHOD>".into(),
        });
    }
    if options.init_gas_limit == Some(0) {
        return Err(CliError::InvalidDeploymentInitializer {
            message: "initializer gas must be greater than zero".into(),
        });
    }

    let contract = deployment_contract(artifact.kind, artifact_bytes);
    let contract_hash = thruput_signing::wallet_contract_hash(&contract)
        .map_err(|error| CliError::Other(error.to_string()))?;
    let vanity = options
        .vanity
        .map(crate::vanity::ContractMatch::read)
        .transpose()?;
    let verify_vanity = |native: bool, address: &ContractAddress| {
        vanity
            .map(|vanity| {
                if !native {
                    return Err(CliError::VanityRequiresNativeWallet);
                }
                vanity.verify(address, &contract_hash)
            })
            .transpose()
    };
    let (sender, matched) = if let Some(sender) = sender {
        let matched = verify_vanity(sender.native_account.is_some(), &sender.wallet_address)?;
        (sender, matched)
    } else {
        let account = resolve_sender_account(profile, selected_wallet)?;
        let matched = verify_vanity(account.native_account.is_some(), &account.wallet_address)?;
        (bind_sender_to_network(profile, account)?, matched)
    };
    let Contract::kRv32 { rv32_contract } = &contract else {
        unreachable!("bug: deployment_contract only produces RV32 contracts");
    };
    let artifact_bytes = &rv32_contract.data.0;
    let funding = if options.fund == Some("minimum") {
        if sender.native_account.is_none() {
            return Err(CliError::NativeDeploymentOptionsForLegacy);
        }
        if options.init_method.is_some() {
            return Err(CliError::DeploymentFunding { message: "--fund minimum cannot determine initializer storage; use --estimate and choose an explicit --fund amount".into() });
        }
        Some(funding::read(rpc_url, artifact_bytes, false)?.minimum_funding())
    } else {
        resolve_native_funding(sender.native_account.is_some(), options.fund)?
    };

    if sender.native_account.is_none() && options.init_method.is_some() {
        return Err(CliError::NativeDeploymentOptionsForLegacy);
    }
    let init_resolved = options
        .init_method
        .map(|method| crate::call::resolve_artifact_call(&spec, method))
        .transpose()?;
    let init_call = init_resolved
        .as_ref()
        .map(|resolved| {
            let calldata =
                crate::codec::encode_args(options.init_args, resolved.metadata.as_ref())?;
            Ok::<_, CliError>((resolved.entrypoint, calldata))
        })
        .transpose()?;
    let init_gas_limit = options
        .init_gas_limit
        .unwrap_or(crate::call::DEFAULT_CALL_GAS_LIMIT);
    let gas_limit = if init_call.is_some() {
        DEFAULT_TX_GAS_LIMIT
            .checked_add(init_gas_limit)
            .ok_or_else(|| CliError::InvalidDeploymentInitializer {
                message: "initializer gas plus deployment budget exceeds u64".into(),
            })?
    } else {
        DEFAULT_TX_GAS_LIMIT
    };

    let artifact_bytes_len = artifact_bytes.len();
    let wallet_address = sender.wallet_address;

    let (replay_nonce, deploy_nonce, predicted_address) = if let Some((nonce, address)) = matched {
        let mut replay_nonce = [0; 8];
        getrandom::fill(&mut replay_nonce).map_err(|error| CliError::Other(error.to_string()))?;
        (u64::from_le_bytes(replay_nonce), nonce, address)
    } else {
        let replay_nonce = nonce_from_timestamp();
        let nonce = thruput_client::deployment_nonce(replay_nonce);
        let address = derive_deploy_address(&wallet_address, &nonce, &contract_hash)
            .map_err(|error| CliError::Other(error.to_string()))?;
        (replay_nonce, nonce, address)
    };

    let rt = tokio::runtime::Runtime::new().map_err(|e| CliError::RuntimeInit(e.to_string()))?;
    let wallet_context = sender.signing_context(profile, &rt)?;
    let block_expiry_height = rt.block_on(async { resolve_block_expiry_height(rpc_url).await })?;
    let tx = if let Some(account) = &sender.native_account {
        thruput_signing::default_wallet::build_default_wallet_deploy_transaction(
            thruput_signing::default_wallet::BuildDefaultWalletDeployTransaction {
                account,
                deployment_nonce: deploy_nonce,
                code: thruput_signing::default_wallet::DeploymentCode::Attached(contract),
                amount: funding.expect("bug: native funding validated above"),
                initializer: init_call.as_ref().map(|(entrypoint, calldata)| {
                    thruput_signing::default_wallet::WalletInitCall {
                        entrypoint: *entrypoint,
                        gas_limit: init_gas_limit,
                        calldata,
                    }
                }),
                gas_limit,
                block_expiry_height,
                nonce: replay_nonce,
            },
        )
        .map_err(|e| CliError::Other(e.to_string()))?
    } else {
        let calldata = xdrs::cxs::encode(&(&deploy_nonce, &contract_hash))
            .map_err(|e| CliError::Other(format!("failed to encode deploy calldata: {e}")))?;
        build_deploy_transaction(BuildDeployTransaction {
            invoked_address: wallet_address,
            entrypoint: wallet_context.entrypoints.deploy,
            calldata,
            gas_limit: DEFAULT_TX_GAS_LIMIT,
            block_expiry_height,
            nonce: replay_nonce,
            contracts_to_deploy: VecM(vec![contract]),
            auth_claim: source_address_auth_claim(),
        })
    };
    let tx_hash = TxHash(
        thruput_signing::transaction_hash(&tx)
            .map_err(|e| CliError::Other(e.to_string()))?
            .into(),
    );
    let native = funding.map(|amount| NativeDeployment {
        sender: crate::codec::format_contract_address(&wallet_address),
        network_hash: thruput_encoding::encode(wallet_context.network_hash.as_ref()),
        contract_hash: thruput_encoding::encode(contract_hash.as_ref()),
        deployment_nonce: format!("0x{}", hex::encode(deploy_nonce.as_ref())),
        expiry_height: block_expiry_height,
        gas_limit,
        funding_tokens: crate::native_token::format_amount(amount),
        funding_raw_amount: amount.to_string(),
        initializer: init_call.map(|(entrypoint, calldata)| InitializerReport {
            method: options
                .init_method
                .expect("bug: initializer was resolved")
                .to_owned(),
            entrypoint_id: crate::call::format_entrypoint_id(entrypoint),
            gas_limit: init_gas_limit,
            calldata: HexBytes(calldata),
        }),
    });

    Ok(DeployPlan {
        initializer_metadata: init_resolved.and_then(|resolved| resolved.metadata),
        tx_hash,
        native,
        rpc_url: rpc_url.to_owned(),
        profile_name: profile.name.clone(),
        wallet_name: sender.wallet_name,
        wallet_address: crate::codec::format_contract_address(&wallet_address),
        artifact,
        artifact_bytes_len,
        predicted_address: crate::codec::format_contract_address(&predicted_address),
        wallet_entrypoint_id: format!(
            "0x{}",
            hex::encode(wallet_context.entrypoints.deploy.into_inner())
        ),
        wallet_entrypoint_source: wallet_context.entrypoints.source,
        package_name,
        transaction: tx,
        signer: sender.signer,
        network_hash: wallet_context.network_hash,
    })
}

fn sign_deploy_plan(plan: DeployPlan) -> Result<PreparedDeploy, CliError> {
    let tx_hex = sign_and_encode_transaction_hex(
        plan.transaction,
        &plan.signer,
        SignTransactionParams::default(),
        &plan.network_hash,
    )
    .map_err(|error| CliError::Other(error.to_string()))?;
    Ok(PreparedDeploy {
        network_hash: plan.network_hash,
        initializer_metadata: plan.initializer_metadata,
        tx_hash: plan.tx_hash,
        native: plan.native,
        rpc_url: plan.rpc_url,
        profile_name: plan.profile_name,
        wallet_name: plan.wallet_name,
        wallet_address: plan.wallet_address,
        artifact: plan.artifact,
        artifact_bytes_len: plan.artifact_bytes_len,
        predicted_address: plan.predicted_address,
        wallet_entrypoint_id: plan.wallet_entrypoint_id,
        wallet_entrypoint_source: plan.wallet_entrypoint_source,
        tx_hex,
        package_name: plan.package_name,
    })
}

fn print_initializer(initializer: Option<&InitializerReport>, print: &Print) {
    if let Some(initializer) = initializer {
        print.detail("initializer", &initializer.method);
        print.detail("initializer entrypoint", &initializer.entrypoint_id);
        print.detail("initializer gas", initializer.gas_limit);
        print.detail(
            "initializer calldata",
            format!("0x{}", hex::encode(&initializer.calldata.0)),
        );
    }
}

fn resolve_native_funding(native: bool, fund: Option<&str>) -> Result<Option<u128>, CliError> {
    if !native {
        if fund.is_some() {
            return Err(CliError::NativeDeploymentOptionsForLegacy);
        }
        return Ok(None);
    }
    let amount = fund.ok_or(CliError::NativeDeploymentFundingRequired)?;
    match thruput_signing::parse_native_token_amount(amount) {
        Ok(amount) => Ok(Some(amount)),
        Err(thruput_signing::ParseNativeTokenAmountError::Zero) => Ok(Some(0)),
        Err(error) => Err(CliError::InvalidNativeTokenAmount {
            input: amount.trim().to_owned(),
            message: error.to_string(),
        }),
    }
}

async fn submit_native_deploy<C: jsonrpsee::core::client::ClientT + Sync>(
    prepared: &PreparedDeploy,
    client: &thruput_client::NativeClient<C>,
    polling: thruput_client::ReceiptPollConfig,
) -> Result<(TxHash, TransactionReceipt), CliError> {
    let cancelled = crate::native_rpc::install_interrupt_listener().await;
    let receipt = crate::native_rpc::submit_and_wait(
        client,
        prepared.tx_hash,
        &prepared.tx_hex,
        &prepared.network_hash,
        polling,
        cancelled,
    )
    .await
    .map_err(|failure| failure.error)?;
    Ok((prepared.tx_hash, receipt))
}

fn resolve_native_deployed_address(
    return_data: &HexBytes,
    predicted: &ContractAddress,
) -> Result<(String, DeployAddressSource), CliError> {
    if return_data.0.as_slice() == predicted.as_ref() {
        Ok((
            crate::codec::format_contract_address(predicted),
            DeployAddressSource::Receipt,
        ))
    } else {
        Err(CliError::NativeDeploymentUnverified { message: "successful receipt must return the exact predicted 32-byte contract address; alias was not saved".into() })
    }
}

fn report_unverified_native_deploy(
    prepared: &PreparedDeploy,
    error: &CliError,
    cmd: &'static str,
    print: &Print,
) -> Result<(), CliError> {
    let tx_hash = format_tx_hash(&prepared.tx_hash);
    let inspect = format!(
        "thruput tx show {tx_hash} {} {}",
        render_shell_arg(&format!("--profile={}", prepared.profile_name)),
        render_shell_arg(&format!("--rpc-url={}", prepared.rpc_url))
    );
    let not_sent = crate::native_rpc::submission_phase(error)
        == Some(crate::native_rpc::SubmissionPhase::NotSent);
    let not_admitted = crate::native_rpc::submission_phase(error)
        == Some(crate::native_rpc::SubmissionPhase::NotAdmitted);
    let evidence = error.details_json().unwrap_or(serde_json::Value::Null);
    let receipt = evidence.get("receipt");
    let hint = if receipt.is_some() {
        "The transaction committed, but its deployment return did not validate. Inspect the receipt before another deployment; rerunning deploy generates a new nonce for the transaction.".to_owned()
    } else if not_sent {
        "No transaction was sent. Resolve the reported issue before submitting.".to_owned()
    } else if not_admitted {
        "This submission was not admitted. Resolve the reported issue before another deployment; no retry was attempted.".to_owned()
    } else {
        format!(
            "reconcile the original transaction with `{inspect}` before another deployment; rerunning deploy generates a new nonce for the transaction. A timeout or unknown status does not prove failure"
        )
    };
    print.warn(error.to_string());
    if let Some(phase) = crate::native_rpc::submission_phase(error) {
        for (label, value) in crate::native_rpc::failure_observations(phase, &evidence) {
            print.detail(label, value);
        }
    }
    print.detail("tx", &tx_hash);
    print.detail("predicted address", &prepared.predicted_address);
    print.detail("signed tx", &prepared.tx_hex);
    print.note(&hint);
    print.json(&CommandResult::failure_with_error(
        cmd,
        json!({
            "schemaVersion": DEPLOY_JSON_SCHEMA_VERSION, "confirmation": if receipt.is_some() { "committed" } else if not_sent { "notSent" } else if not_admitted { "notAdmitted" } else { "unverified" },
            "receipt": receipt,
            "txHash": tx_hash, "rpcUrl": prepared.rpc_url, "profile": prepared.profile_name,
            "predictedAddress": prepared.predicted_address, "signedTx": prepared.tx_hex,
            "nativeDeployment": prepared.native,
        }),
        CommandError::from_cli_error(error).with_hint(hint),
    ))?;
    Err(CliError::CommandReportedFailure)
}

/// Decode the canonical base58 address produced during deployment preparation.
fn parse_predicted_address(address: &str) -> Result<[u8; 32], CliError> {
    thruput_encoding::decode_fixed(address)
        .map_err(|error| CliError::Other(format!("invalid predicted address: {error}")))
}

fn warn_if_stale(
    artifact: &ResolvedArtifact,
    package_root: &Path,
    package_name: &str,
    print: &Print,
) {
    let Ok(artifact_mtime) = std::fs::metadata(&artifact.path).and_then(|m| m.modified()) else {
        return;
    };
    if newest_input_mtime(package_root).is_some_and(|t| t > artifact_mtime) {
        print.warn(stale_artifact_warning(artifact.kind, package_name));
    }
}

fn stale_artifact_warning(kind: ArtifactKind, package_name: &str) -> String {
    format!(
        "source files or Cargo.toml are newer than the {} artifact — run `thruput build -p {package_name}` to avoid deploying stale code",
        kind.as_str()
    )
}

/// When the package's build inputs last changed: its `src/` tree and its
/// manifest. The manifest counts because `[package.metadata.thruput]`
/// changes the artifact (its guest memory) without touching a source file.
/// `None` when the package has no `src/` directory to speak for.
fn newest_input_mtime(package_root: &Path) -> Option<std::time::SystemTime> {
    let src_dir = package_root.join("src");
    if !src_dir.is_dir() {
        return None;
    }
    let manifest = std::fs::metadata(package_root.join("Cargo.toml"))
        .and_then(|m| m.modified())
        .ok();
    newest_source_mtime(&src_dir)
        .into_iter()
        .chain(manifest)
        .max()
}

fn newest_source_mtime(dir: &Path) -> Option<std::time::SystemTime> {
    let mut newest = None;
    let Ok(entries) = std::fs::read_dir(dir) else {
        return None;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if entry.file_type().is_ok_and(|ft| ft.is_dir()) {
            if let Some(t) = newest_source_mtime(&path) {
                newest = Some(newest.map_or(t, |n: std::time::SystemTime| n.max(t)));
            }
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs")
            && let Ok(t) = std::fs::metadata(&path).and_then(|m| m.modified())
        {
            newest = Some(newest.map_or(t, |n: std::time::SystemTime| n.max(t)));
        }
    }
    newest
}

fn resolve_deployed_address(
    return_data: &HexBytes,
) -> Result<(String, DeployAddressSource), CliError> {
    if return_data.0.len() != 32 {
        return Err(CliError::NativeDeploymentUnverified {
            message: format!(
                "deploy receipt returned {} bytes; expected a 32-byte contract address; alias was not saved",
                return_data.0.len()
            ),
        });
    }
    Ok((
        thruput_encoding::encode(&return_data.0),
        DeployAddressSource::Receipt,
    ))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{
        DeployAddressSource, PreparedDeploy, command_error_for_deploy_receipt,
        deploy_funding_commands, derive_deploy_address, newest_input_mtime,
        parse_predicted_address, resolve_deployed_address, stale_artifact_warning,
    };
    use super::{INTEGRATION_DEPLOY_FUND_TOKENS, resolve_native_funding};
    use crate::artifacts::{ArtifactKind, ArtifactOptions, resolve_thruput_artifact};
    use serial_test::serial;
    use tempfile::TempDir;
    use thruput_json_rpc_types::{
        BlockHeight,
        base58::Base58,
        hex::HexBytes,
        responses::{ReceiptExecution, TransactionReceipt},
        transaction::TxHash,
    };
    use thruput_xdr::types::{ContractAddress, SHA256Hash};

    #[test]
    fn integration_deploy_funds_the_contract_like_the_removed_dev_wallet() {
        // The dev wallet contract that `thruput test --integration` used to
        // deploy through transferred 100_000_000 storage tokens (10 native tokens) to
        // every new contract before deploying it. A native deployment has to
        // keep doing so: hogd charges storage to the contract's own address,
        // so an unfunded contract cannot commit what its initializer writes.
        let funding = resolve_native_funding(true, Some(INTEGRATION_DEPLOY_FUND_TOKENS)).unwrap();
        assert_eq!(funding, Some(100_000_000));
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn native_poll_timeout_does_not_resubmit() {
        use std::sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        };
        // Requests go to a loopback mock; a proxy in the environment would intercept them.
        let _proxy = crate::http_client::proxy_env::ProxyEnvGuard::clear();
        let submissions = Arc::new(AtomicUsize::new(0));
        let server = jsonrpsee::server::ServerBuilder::default()
            .build("127.0.0.1:0")
            .await
            .unwrap();
        let url = format!("http://{}", server.local_addr().unwrap());
        let mut module = jsonrpsee::RpcModule::new(submissions.clone());
        let hash = TxHash(Base58(SHA256Hash::from([1; 32])));
        module
            .register_method("sendTransaction", move |_, state, _| {
                state.fetch_add(1, Ordering::SeqCst);
                Ok::<_, jsonrpsee::types::ErrorObjectOwned>(
                    serde_json::json!({"transactionHash":hash,"admission":"accepted"}),
                )
            })
            .unwrap();
        module
            .register_method(
                "getTransactionReceipt",
                |_, _, _| None::<TransactionReceipt>,
            )
            .unwrap();
        module.register_method("getVersionInfo", |_, _, _| serde_json::json!({
            "wireFormat":"14.0.0", "implementation":"test",
            "supportedMethods":["sendTransaction", "getTransactionStatus", "getTransactionReceipt", "getNetworkInfo"]
        })).unwrap();
        module.register_method("getNetworkInfo", |_, _, _| serde_json::json!({"networkHash":thruput_json_rpc_types::NetworkHash::from(SHA256Hash::from([9;32]))})).unwrap();
        module
            .register_method(
                "getTransactionStatus",
                |_, _, _| serde_json::json!({"status":"unknown"}),
            )
            .unwrap();
        let handle = server.start(module);
        let client =
            thruput_client::NativeClient::new(crate::http_client::rpc_client(&url).unwrap());
        let prepared = PreparedDeploy {
            network_hash: thruput_xdr::types::NetworkHash::from(SHA256Hash::from([9; 32])),
            initializer_metadata: None,
            tx_hash: hash,
            native: None,
            rpc_url: url,
            profile_name: "test".into(),
            wallet_name: None,
            wallet_address: String::new(),
            artifact: crate::artifacts::ResolvedArtifact {
                kind: ArtifactKind::Rv32,
                path: std::path::PathBuf::new(),
            },
            artifact_bytes_len: 0,
            predicted_address: String::new(),
            wallet_entrypoint_id: String::new(),
            wallet_entrypoint_source: "test",
            tx_hex: "0x00".into(),
            package_name: None,
        };
        let error = super::submit_native_deploy(
            &prepared,
            &client,
            thruput_client::ReceiptPollConfig {
                timeout: std::time::Duration::from_millis(1),
                interval: std::time::Duration::from_millis(1),
            },
        )
        .await
        .unwrap_err();
        assert_eq!(submissions.load(Ordering::SeqCst), 1);
        assert!(matches!(error, crate::CliError::NativeRpcFailure { .. }));
        let evidence = error.details_json().unwrap();
        assert_eq!(
            evidence["transactionHash"],
            crate::tx_utils::format_tx_hash(&hash)
        );
        assert_eq!(evidence["submission"], "acknowledged");
        assert_eq!(evidence["cause"]["kind"], "timeout");
        handle.stop().unwrap();
    }

    #[test]
    fn predicted_address_parses_base58() {
        let input = thruput_encoding::encode(&[0xab; 32]);
        let bytes = parse_predicted_address(&input).unwrap();
        assert_eq!(bytes, [0xab; 32]);
    }

    #[test]
    fn predicted_address_rejects_legacy_hex() {
        for input in ["cd".repeat(32), format!("0x{}", "cd".repeat(32))] {
            assert!(parse_predicted_address(&input).is_err());
        }
    }

    #[test]
    fn stale_artifact_warning_uses_current_build_command() {
        let warning = stale_artifact_warning(ArtifactKind::Rv32, "demo-contract");

        assert!(warning.contains("thruput build -p demo-contract"));
        assert!(!warning.contains("--target"));
    }

    #[test]
    fn manifest_counts_as_a_build_input_for_staleness() {
        use std::time::{Duration, SystemTime};

        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("src")).unwrap();
        let source = root.join("src/lib.rs");
        let manifest = root.join("Cargo.toml");
        std::fs::write(&source, "").unwrap();
        std::fs::write(&manifest, "[package]\n").unwrap();

        let older = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let newer = older + Duration::from_mins(1);
        std::fs::File::open(&source)
            .unwrap()
            .set_modified(older)
            .unwrap();
        std::fs::File::open(&manifest)
            .unwrap()
            .set_modified(newer)
            .unwrap();

        // A manifest edit alone (say `initial_memory_bytes`) makes the
        // artifact stale, even with every source file untouched.
        assert_eq!(newest_input_mtime(root), Some(newer));

        std::fs::File::open(&manifest)
            .unwrap()
            .set_modified(older - Duration::from_mins(1))
            .unwrap();
        assert_eq!(newest_input_mtime(root), Some(older));

        // No `src/` means nothing to compare against.
        std::fs::remove_dir_all(root.join("src")).unwrap();
        assert_eq!(newest_input_mtime(root), None);
    }

    #[test]
    fn predicted_address_rejects_wrong_length() {
        let short = thruput_encoding::encode(&[0xab; 16]);
        assert!(parse_predicted_address(&short).is_err());
    }

    #[test]
    fn predicted_address_rejects_invalid_base58() {
        assert!(parse_predicted_address(&"0".repeat(32)).is_err());
    }

    #[test]
    fn deploy_address_resolution_requires_receipt_evidence() {
        for bytes in [vec![], vec![0x11; 31], vec![0x11; 33]] {
            assert!(matches!(
                resolve_deployed_address(&HexBytes(bytes)),
                Err(crate::CliError::NativeDeploymentUnverified { .. })
            ));
        }
    }

    #[test]
    fn deploy_address_resolution_prefers_receipt_return_data() {
        let resolved = resolve_deployed_address(&HexBytes(vec![0x22; 32]))
            .expect("bug: receipt return_data should be accepted");
        assert_eq!(resolved.0, thruput_encoding::encode(&[0x22; 32]));
        assert_eq!(resolved.1, DeployAddressSource::Receipt);
    }

    #[test]
    fn deploy_address_derivation_is_deterministic() {
        let deployer = ContractAddress::from([0xAB; 32]);
        let nonce = SHA256Hash::from([0xCD; 32]);
        let contract_hash = SHA256Hash::from([0xEF; 32]);

        let first = derive_deploy_address(&deployer, &nonce, &contract_hash)
            .expect("bug: derivation should succeed");
        let second = derive_deploy_address(&deployer, &nonce, &contract_hash)
            .expect("bug: derivation should succeed");

        assert_eq!(first, second);
        assert_ne!(first, deployer);
    }

    #[test]
    fn native_token_overdraft_is_actionable_deploy_failure() {
        let abort_data = xdrs::cxs::encode(&(
            <thruput_erc20_if::ERC20Error as thruput_sdk::exn::Exn>::SELECTOR,
            thruput_erc20_if::ERC20Error::TooLarge,
        ))
        .expect("bug: ERC20 exception should encode");
        let receipt = failed_receipt(Some(HexBytes(abort_data)));
        let decoded_abort = crate::tx_utils::decode_receipt_abort(&receipt, None);

        let error = command_error_for_deploy_receipt(&receipt, decoded_abort.as_ref(), None)
            .expect("native token overdraft should be classified");
        let json = serde_json::to_value(error).expect("bug: command error should serialize");

        assert_eq!(json["code"], "transaction_insufficient_funds");
        assert_eq!(json["details"]["reason"], "nativeTokenTransferOverdraft");
        assert!(
            json["hint"]
                .as_str()
                .is_some_and(|hint| hint.contains("when the selected profile has a faucet"))
        );
    }

    #[test]
    fn unrelated_revert_remains_generic_deploy_failure() {
        let receipt = failed_receipt(Some(HexBytes(vec![0x01, 0x02])));
        let decoded_abort = crate::tx_utils::decode_receipt_abort(&receipt, None);

        let error = command_error_for_deploy_receipt(&receipt, decoded_abort.as_ref(), None)
            .expect("reverted receipt should remain a command failure");
        let json = serde_json::to_value(error).expect("bug: command error should serialize");

        assert_eq!(json["code"], "transaction_reverted");
        assert!(json["hint"].is_null());
    }

    #[test]
    fn funding_commands_support_option_like_wallet_and_profile_names() {
        let prepared = PreparedDeploy {
            network_hash: thruput_xdr::types::NetworkHash::from(SHA256Hash::from([9; 32])),
            initializer_metadata: None,
            tx_hash: TxHash(Base58(SHA256Hash::from([0; 32]))),
            native: None,
            rpc_url: String::new(),
            profile_name: "-preview".into(),
            wallet_name: Some("-alice".into()),
            wallet_address: format!("0x{}", "11".repeat(32)),
            artifact: crate::artifacts::ResolvedArtifact {
                kind: ArtifactKind::Rv32,
                path: std::path::PathBuf::new(),
            },
            artifact_bytes_len: 0,
            predicted_address: String::new(),
            wallet_entrypoint_id: String::new(),
            wallet_entrypoint_source: "test",
            tx_hex: String::new(),
            package_name: None,
        };

        assert_eq!(
            deploy_funding_commands(&prepared),
            [
                "thruput balance --profile=-preview -- -alice",
                "thruput airdrop --profile=-preview -- -alice",
            ]
        );
    }

    fn failed_receipt(abort_data: Option<HexBytes>) -> TransactionReceipt {
        TransactionReceipt {
            transaction_hash: TxHash(Base58(SHA256Hash::from([0x11; 32]))),
            block_height: BlockHeight::from(1),
            execution: ReceiptExecution::Abort {
                abort_data: abort_data.unwrap_or(HexBytes(vec![])),
            },
            events: Vec::new(),
            gas_used: 1_500,
        }
    }

    #[test]
    #[serial]
    fn resolve_artifact_path_uses_explicit_target_dir() {
        let project = create_temp_project("demo-contract");
        let project_root =
            std::fs::canonicalize(project.path()).expect("bug: project path should canonicalize");
        let custom_target = project_root.join("custom-target");
        let expected_rv32 = custom_target.join("thruput").join("demo_contract.rv32a");
        std::fs::create_dir_all(
            expected_rv32
                .parent()
                .expect("bug: rv32 parent should exist"),
        )
        .expect("bug: custom target dir should be created");
        std::fs::write(&expected_rv32, b"rv32").expect("bug: rv32 fixture should be written");

        let artifacts = ArtifactOptions::new(Some(custom_target));
        let _cwd = CurrentDirGuard::enter(&project_root);
        let resolved = resolve_thruput_artifact(&project_root, &artifacts, None)
            .expect("bug: rv32 should resolve from explicit target dir");

        assert_eq!(resolved.artifact.path, expected_rv32);
        assert_eq!(resolved.package_name, "demo-contract");
        assert_eq!(resolved.package_root, project_root);
    }

    #[test]
    #[serial]
    fn resolve_artifact_path_reports_selected_missing_artifact() {
        let project = create_temp_project("demo-contract");
        let project_root =
            std::fs::canonicalize(project.path()).expect("bug: project path should canonicalize");
        let custom_target = project_root.join("custom-target");
        let expected_rv32 = custom_target.join("thruput").join("demo_contract.rv32a");

        let artifacts = ArtifactOptions::new(Some(custom_target));
        let _cwd = CurrentDirGuard::enter(&project_root);
        let err = resolve_thruput_artifact(&project_root, &artifacts, None)
            .expect_err("bug: missing rv32 artifact should error");

        assert!(
            matches!(err, crate::CliError::ArtifactNotFound { kind: "rv32", path } if path == expected_rv32.display().to_string())
        );
    }

    fn create_temp_project(package_name: &str) -> TempDir {
        let project = tempfile::tempdir().expect("bug: temp dir should be created");
        write_project_manifest(project.path(), package_name);
        std::fs::create_dir_all(project.path().join("src"))
            .expect("bug: src dir should be created");
        std::fs::write(project.path().join("src/lib.rs"), "pub fn demo() {}\n")
            .expect("bug: lib.rs should be written");
        project
    }

    fn write_project_manifest(project_root: &Path, package_name: &str) {
        std::fs::write(
            project_root.join("Cargo.toml"),
            format!(
                "[package]\nname = \"{package_name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"
            ),
        )
        .expect("bug: Cargo.toml should be written");
    }

    struct CurrentDirGuard {
        previous: std::path::PathBuf,
    }

    impl CurrentDirGuard {
        fn enter(path: &Path) -> Self {
            let previous = std::env::current_dir().expect("bug: current dir should resolve");
            std::env::set_current_dir(path).expect("bug: current dir should change");
            Self { previous }
        }
    }

    impl Drop for CurrentDirGuard {
        fn drop(&mut self) {
            std::env::set_current_dir(&self.previous).expect("bug: current dir should restore");
        }
    }
}
