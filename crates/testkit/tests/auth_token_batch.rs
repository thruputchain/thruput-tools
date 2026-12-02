//! Live wallet batches that mint and forward auth tokens.
//!
//! Launches a real local node, deploys the `permit-wallet` fixture
//! (`tests/fixtures/contracts`), and sends `DefaultWallet.execute` batches
//! with [`Caller::call_batch`](thruput_testkit::Caller::call_batch): a grant
//! that the account's wallet mints for a call, and a permit flow in which one
//! call returns a grant and the next call consumes it. The native token
//! consumes both grants.
//!
//! Requires a `hog-devnode` binary and a built `permit-wallet` artifact, so it
//! is `#[ignore]`d and driven by `scripts/smoke-testkit-local.sh`.

use std::path::PathBuf;

use thruput_domain_separator::SignedOp as SignedOpPreimage;
use thruput_sdk::contract_spec::ContractTypeSpec;
use thruput_sdk::contract_spec::view::{
    ContractFieldView, ContractSpecIdView, ContractStructDefView, ContractTypeDefView,
    ContractTypeView,
};
use thruput_signing::{LocalSigner, Signer};
use thruput_testkit::rpc_types::responses::{ReceiptExecution, TransactionReceipt};
use thruput_testkit::xdr::auth_token::{AuthTokenNode, AuthTokenPayload};
use thruput_testkit::xdr::genesis_addresses::ADDRESS_NATIVE_TOKEN;
use thruput_testkit::xdr::transaction::Uniquifier;
use thruput_testkit::xdr::types::{
    BlockHeight, ContractAddress, Ed25519PublicKey, Ed25519Signature, Signature,
};
use thruput_testkit::xdrs::{WriteXDR, cxs};
use thruput_testkit::{
    Agent, AgentContext, Contract, DeployOptions, LocalNetworkConfig, NetworkConfig, Result,
    Scenario, WalletCall, WalletInitCall, WalletTokenRef, decode_batch_returns, entrypoint_id,
};
use xdr_common::{BytesM, VecM};

/// Interface versions only select the major version of an entrypoint.
const VERSION: &str = "0.1.0";
const CALL_GAS: u64 = 2_000_000;
/// The abort data of `SignedOpError::AlreadyConsumed`: a thrown exception's
/// marker byte, the `SignedOpError` selector (little-endian), and the variant.
const ALREADY_CONSUMED: [u8; 10] = [0xff, 0x51, 0x3b, 0x79, 0x55, 0x5a, 0x32, 0xc6, 0xd7, 3];

/// The body that the permit wallet's owner signs. It mirrors the fixture's
/// `PermitBody`, and claims its spec id, because a signature covers the
/// body's type definition: if the two drift apart, the wallet refuses the
/// signature.
#[derive(WriteXDR)]
struct PermitBody {
    token: ContractAddress,
    spender: ContractAddress,
    amount: i128,
}

impl ContractTypeSpec for PermitBody {
    const TYPE_DEF: ContractTypeDefView<'static> =
        ContractTypeDefView::Struct(ContractStructDefView {
            name: ContractSpecIdView {
                crate_name: "permit-wallet",
                major: "0.1",
                module_path: "permit_wallet",
                declared: "PermitBody",
            },
            fields: &[
                ContractFieldView {
                    name: "token",
                    ty: ContractTypeView::Address,
                },
                ContractFieldView {
                    name: "spender",
                    ty: ContractTypeView::Address,
                },
                ContractFieldView {
                    name: "amount",
                    ty: ContractTypeView::I128,
                },
            ],
        });
}

/// The built fixture. These tests only run when asked for with `--ignored`, so
/// a missing fixture is a setup error to report, not a reason to pass.
fn permit_wallet_artifact() -> PathBuf {
    let root = std::env::var("THRUPUT_TESTKIT_ARTIFACT_ROOT").expect(
        "set THRUPUT_TESTKIT_ARTIFACT_ROOT to a directory containing permit_wallet.rv32a \
         (see scripts/smoke-testkit-local.sh)",
    );
    PathBuf::from(root).join("permit_wallet.rv32a")
}

fn local_config() -> LocalNetworkConfig {
    let mut config = LocalNetworkConfig::default();
    if let Ok(path) = std::env::var("THRUPUT_DEVNODE_BINARY") {
        config.hog_devnode_binary = Some(path.into());
    }
    config
}

fn native_token() -> Contract {
    Contract::new(ADDRESS_NATIVE_TOKEN, "ERC20", VERSION)
}

/// `account`'s native token balance.
async fn balance(ctx: &AgentContext, account: ContractAddress) -> Result<i128> {
    native_token()
        .view(ctx, "get_balance_of", &account, None)
        .await
}

/// An account that only receives tokens. A transfer that creates an account
/// pays for it, so this one is created before the tests measure its balance.
async fn create_recipient(ctx: &AgentContext) -> Result<ContractAddress> {
    let recipient = ContractAddress::from([0x52; 32]);
    native_token()
        .call(ctx, "transfer", &(recipient, 10_000_i128))
        .await?;
    Ok(recipient)
}

/// `transfer_from_signed(grant, receiver, amount)` on the native token, with
/// the grant that `token` names.
fn spend<'a>(calldata: &'a [u8], tokens: &'a [WalletTokenRef]) -> WalletCall<'a> {
    WalletCall {
        target_address: ADDRESS_NATIVE_TOKEN,
        target_entrypoint: entrypoint_id("ERC20Permit", VERSION, "transfer_from_signed"),
        target_calldata: calldata,
        target_gas_limit: CALL_GAS,
        tokens,
    }
}

/// A grant the native token consumes, whose payload is
/// `PermitGrant { spender, amount }`: `spender` may move `amount` of the
/// minter's tokens.
fn permit_grant(spender: ContractAddress, amount: i128) -> AuthTokenNode {
    AuthTokenNode {
        consumer_address: ADDRESS_NATIVE_TOKEN,
        payload: AuthTokenPayload::new(BytesM(
            cxs::encode(&(spender, amount)).expect("a permit grant encodes"),
        )),
        child_nodes: VecM(vec![]),
    }
}

fn assert_succeeded(receipt: &TransactionReceipt, what: &str) {
    assert!(
        matches!(receipt.execution, ReceiptExecution::Return { .. }),
        "{what} reverted: {:?}",
        receipt.execution
    );
}

/// A grant that the account's wallet mints is forwarded to the call that
/// names it: the native token consumes it, and moves the account's tokens to
/// `receiver`.
async fn wallet_mint_reaches_its_call(ctx: &AgentContext, receiver: ContractAddress) -> Result<()> {
    let before = balance(ctx, receiver).await?;
    let amount: i128 = 2_000;
    let calldata = cxs::encode(&(receiver, amount)).expect("arguments encode");
    let receipt = ctx
        .caller()
        .call_batch(
            &[permit_grant(ctx.address(), amount)],
            &[spend(&calldata, &[WalletTokenRef::Minted(0)])],
        )
        .await?;
    assert_succeeded(&receipt, "the minted grant");
    assert_eq!(decode_batch_returns(&receipt, 1)?, vec![Vec::<u8>::new()]);
    assert_eq!(balance(ctx, receiver).await? - before, amount);
    Ok(())
}

/// Deploy a permit wallet that accepts `owner`'s signatures.
async fn deploy_permit_wallet(
    ctx: &mut AgentContext,
    owner: &LocalSigner,
) -> Result<ContractAddress> {
    let owner_key = Ed25519PublicKey::from(owner.verifying_key_bytes());
    Ok(ctx
        .deploy_artifact(
            "permit-wallet",
            DeployOptions {
                amount: 100_000_000,
                initializer: Some(WalletInitCall {
                    entrypoint: entrypoint_id("PermitWallet", VERSION, "initialize"),
                    gas_limit: CALL_GAS,
                    calldata: &cxs::encode(&owner_key).expect("the owner key encodes"),
                }),
            },
        )
        .await?
        .address)
}

/// The permit flow in one transaction: the permit wallet checks its owner's
/// signature and returns a grant, and the account's wallet forwards that
/// grant to the native token, which moves the permit wallet's tokens to
/// `receiver`.
async fn returned_grant_reaches_the_next_call(
    ctx: &AgentContext,
    wallet: ContractAddress,
    owner: &LocalSigner,
    receiver: ContractAddress,
) -> Result<()> {
    // The owner signs off chain; the agent's account submits.
    let amount: i128 = 5_000;
    let body = PermitBody {
        token: ADDRESS_NATIVE_TOKEN,
        spender: ctx.address(),
        amount,
    };
    let tip = ctx.network().chain_tip().await?;
    let uniquifier = Uniquifier {
        block_expiry_height: BlockHeight::from(*tip.block_height + 100),
        nonce: 0x5eed,
    };
    let preimage = SignedOpPreimage {
        network: ctx
            .network()
            .network_hash()
            .expect("a local network has a hash"),
        verifying_contract: wallet,
        uniquifier: uniquifier.clone(),
        body: &body,
    }
    .preimage()
    .expect("the signed-operation preimage encodes");
    let Signature::Ed25519 { ed25519: signature } = owner.sign(&preimage).expect("the owner signs")
    else {
        panic!("a local signer signs with Ed25519")
    };
    // `execute_signed_op(op: Operation, signature)`, with `Operation`'s
    // fields in order: expiry, nonce, and the encoded body.
    let operation = (
        uniquifier.block_expiry_height,
        uniquifier.nonce,
        cxs::encode(&body).expect("the body encodes"),
    );
    let issue =
        cxs::encode(&(operation, Ed25519Signature::from(*signature))).expect("arguments encode");
    // The grant lets the account move the permit wallet's tokens.
    let spent = cxs::encode(&(receiver, amount)).expect("arguments encode");
    let calls = [
        WalletCall {
            target_address: wallet,
            target_entrypoint: entrypoint_id("SignedOp", VERSION, "execute_signed_op"),
            target_calldata: &issue,
            target_gas_limit: CALL_GAS,
            tokens: &[],
        },
        spend(&spent, &[WalletTokenRef::Returned { call: 0, index: 0 }]),
    ];

    let before = balance(ctx, receiver).await?;
    let wallet_before = balance(ctx, wallet).await?;
    let receipt = ctx.caller().call_batch(&[], &calls).await?;
    assert_succeeded(&receipt, "the permit batch");
    // A returned token and a void return both encode to nothing.
    assert_eq!(
        decode_batch_returns(&receipt, 2)?,
        vec![Vec::<u8>::new(); 2]
    );
    assert_eq!(balance(ctx, receiver).await? - before, amount);
    // The tokens came from the permit wallet, so the forwarded grant is the
    // one it returned. It also pays to store the consumed operation, so it
    // loses more than `amount`.
    let wallet_after = balance(ctx, wallet).await?;
    assert!(wallet_before - wallet_after >= amount);

    // The permit wallet consumed the operation, so a replay fails with
    // `AlreadyConsumed`, and the whole transaction rolls back.
    let replay = ctx.caller().call_batch(&[], &calls).await?;
    assert!(
        matches!(
            &replay.execution,
            ReceiptExecution::Abort { abort_data } if abort_data.as_ref() == ALREADY_CONSUMED
        ),
        "the replay was not refused as already consumed: {:?}",
        replay.execution
    );
    assert!(decode_batch_returns(&replay, 2).is_err());
    assert_eq!(balance(ctx, receiver).await? - before, amount);
    assert_eq!(balance(ctx, wallet).await?, wallet_after);
    Ok(())
}

#[tokio::test]
#[ignore = "requires THRUPUT_DEVNODE_BINARY and a built permit-wallet fixture in THRUPUT_TESTKIT_ARTIFACT_ROOT"]
async fn wallet_batches_mint_and_forward_auth_tokens() {
    let scenario = Scenario::builder("auth-token-batch")
        .network(NetworkConfig::local(local_config()))
        .artifact("permit-wallet", permit_wallet_artifact())
        .build()
        .await
        .expect("local node starts and advertises a runtime manifest");

    scenario
        .run_agents([Agent::new("alice", |mut ctx| async move {
            let funded = ctx
                .submit_fund(1_000_000_000)
                .await?
                .await_receipt()
                .await?;
            assert_succeeded(&funded, "funding");
            let owner = LocalSigner::from_secret_key([0x0a; 32]);
            let wallet = deploy_permit_wallet(&mut ctx, &owner).await?;
            let recipient = create_recipient(&ctx).await?;
            wallet_mint_reaches_its_call(&ctx, recipient).await?;
            returned_grant_reaches_the_next_call(&ctx, wallet, &owner, recipient).await
        })])
        .await
        .expect("wallet batches mint and forward auth tokens");
}
