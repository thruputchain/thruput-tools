use std::{
    fs,
    time::{Duration, Instant},
};

use jsonrpsee::core::{ClientError, client::ClientT};
use jsonrpsee::http_client::HttpClientBuilder;
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use thruput_bundle_identity::{BundleIdentity, BundleSubject};
use thruput_json_rpc_api::params::NamedParams;
use thruput_json_rpc_server::BuildVersion;
use thruput_json_rpc_types::responses as out;
use thruput_json_rpc_types::{
    airdrop::ClientNonce, base58::Base58, error::native::codes, requests::AirdropRequest,
};

use super::*;
use thruput_xdr::types::TimePoint;

use crate::{
    BlockDriverConfig, BlockDriverMode, BlockProductionError, HogdDevConfig, LocalAirdropConfig,
    MAX_BLOCKS_PER_REQUEST, RpcCors,
    canned_x23::{
        CANNED_GAS_USED_A, CANNED_HEIGHT_A, CANNED_STORAGE_HEIGHT, CANNED_STORAGE_KEY,
        CANNED_STORAGE_VALUE, CANNED_TX_HASH_A, CANNED_TX_HASH_UNKNOWN,
    },
    test_support::{FAKE_HOGD_DEV_MODE_ENV, fake_hogd_dev_binary},
};

/// Env var the fake hogd-dev reads to write its PID before printing
/// readiness. Tests use this to verify cleanup via `kill(pid, 0)`.
const FAKE_HOGD_DEV_PID_FILE_ENV: &str = "THRUPUT_FAKE_HOGD_DEV_PID_FILE";
const FAKE_COMMIT_ENTERED_FILE_ENV: &str = "GROUNDHOG_FAKE_COMMIT_ENTERED_FILE";
// Canonical XDR/hash vector only. This transaction is structurally valid
// and has a stable hash, but it is not auth-valid against empty hogd-dev
// genesis.
const CANONICAL_HASH_VECTOR_SIGNED_TX_XDR: &str = "\
bc10f38522c4e14265a1483af9e5375f5dea0e2c6bf25727ee8b429bf3c1a9b7\
000000000000000000000000000f42400000000000000000000f424000000000000000010000000000000001\
13df30e7ceeb7c4c78ba6287e9d8830cabf5a744f3d6be3139f2428d7bb4f9e7000000000000000000000001\
000000000000000041d0144af2776cae9804ed899018a6bc17a5705d74c84e02556b9695031c9d3fe2554e5c\
e62ceadc95ba43c4aa0884cd2f9ebea4e3845ef877761a6222e91f0d000000010000000050ec72dbafd4898c\
5df0e15ea6ba3e46240945b7210fe2d63dde1e896f42107a";
const CANONICAL_HASH_VECTOR_TX_HASH_JSON: &str = "4La3QgA156iFSxfp58Du2hwQt6cX52QisyZKqaJGQ4rT";

fn write_matching_client_manifest() -> (TempDir, BundleIdentity, String) {
    const VERSION: &str = "9.8.7-test";
    const COMMIT: &str = "373bec4b9dd9b99abae4f23b82f4e35df61273d1";
    const RELEASE: &str = "0.1.25-rc.4";

    let canonical = format!(
        "{{\"bundle\":{{\"version\":\"{RELEASE}\"}},\"clients\":{{\"thruput\":{{\"assetRole\":\"cli\",\"component\":\"groundhog-rpc\",\"sourceCommit\":\"{COMMIT}\",\"version\":\"{VERSION}\"}}}},\"components\":{{\"groundhog-rpc\":{{\"active\":true,\"sourceCommit\":\"{COMMIT}\",\"version\":\"{VERSION}\"}}}},\"schema\":\"groundhog-bundle-v1\"}}\n"
    );
    let digest = format!(
        "sha256:{}",
        hex::encode(Sha256::digest(canonical.as_bytes()))
    );
    let mut manifest: serde_json::Value =
        serde_json::from_str(&canonical).expect("bug: canonical manifest should parse");
    manifest["bundle"]["manifestDigest"] = serde_json::Value::String(digest.clone());

    let directory = TempDir::new().expect("bug: tempdir creates");
    let path = directory.path().join("bundle-manifest.json");
    fs::write(
        &path,
        serde_json::to_vec(&manifest).expect("bug: manifest should serialize"),
    )
    .expect("bug: manifest should write");
    let identity = BundleIdentity::from_manifest_path(
        BundleSubject::client("thruput", "groundhog-rpc", "cli"),
        BuildVersion::new(VERSION, None).with_source_commit(Some(COMMIT)),
        &path,
    );
    assert_eq!(identity.release_version(), Some(RELEASE));
    (directory, identity, digest)
}

#[tokio::test]
async fn invalid_local_airdrop_config_is_rejected_before_child_start() {
    let local_airdrop = LocalAirdropConfig {
        attempt_capacity: 0,
        ..LocalAirdropConfig::default()
    };
    let config = NodeSupervisorConfig::default()
        .with_hogd_dev_binary("/definitely/missing/hogd-dev")
        .with_local_airdrop(local_airdrop);

    let error = NodeSupervisorHandle::start(config)
        .await
        .expect_err("invalid local airdrop config must fail before resolving hogd-dev");

    assert!(matches!(
        error,
        NodeSupervisorError::InvalidLocalAirdropConfig { .. }
    ));
}

/// Poll `kill(pid, 0)` until ESRCH or until `deadline` passes. Returns
/// `true` if the OS confirmed the process is gone within the deadline.
async fn wait_pid_gone(pid: i32, deadline: Instant) -> bool {
    loop {
        // SAFETY: `kill(pid, 0)` does not deliver a signal; it only
        // tests whether `pid` is a known process. Always safe.
        let rc = unsafe { libc::kill(pid, 0) };
        if rc == -1 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn read_pid_file(path: &std::path::Path) -> Option<i32> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| raw.trim().parse().ok())
}

async fn wait_path_exists(path: &std::path::Path, deadline: Instant) -> bool {
    while Instant::now() < deadline {
        if path.exists() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    path.exists()
}

async fn start_fake_supervisor_expect_error(mode: &str) -> NodeSupervisorError {
    let pid_dir = TempDir::new().expect("bug: tempdir creates");
    let pid_path = pid_dir.path().join("hogd.pid");

    let hogd = fake_hogd(mode).with_test_child_env(
        FAKE_HOGD_DEV_PID_FILE_ENV,
        pid_path.to_str().expect("bug: tempdir path is utf-8"),
    );
    let config = supervisor_config(hogd);

    let result = tokio::time::timeout(Duration::from_secs(10), NodeSupervisorHandle::start(config))
        .await
        .expect("bug: startup error should return promptly");

    let err = result.expect_err("bug: fake mode should fail startup");
    let pid = read_pid_file(&pid_path).expect("bug: fake should have written pid before readiness");
    assert!(
        wait_pid_gone(pid, Instant::now() + Duration::from_secs(2)).await,
        "startup failure leaked fake hogd-dev pid {pid}",
    );
    err
}

/// The fake hogd-dev in `mode`, with the startup and shutdown bounds every test here uses.
fn fake_hogd(mode: &str) -> HogdDevConfig {
    HogdDevConfig::default()
        .with_test_child_env(FAKE_HOGD_DEV_MODE_ENV, mode)
        .with_binary_path(fake_hogd_dev_binary())
        .with_startup_timeout(Duration::from_secs(5))
        .with_shutdown_grace(Duration::from_secs(2))
}

/// A supervisor that serves RPC on an ephemeral loopback port and runs `hogd`.
fn supervisor_config(hogd: HogdDevConfig) -> NodeSupervisorConfig {
    NodeSupervisorConfig::default()
        .with_rpc_listen_address("127.0.0.1:0")
        .with_hogd_dev(hogd)
}

/// [`start_fake_supervisor`] for the fake in `mode`, producing blocks per `block_driver`.
async fn start_fake_with_block_driver(
    mode: &str,
    block_driver: BlockDriverConfig,
) -> (NodeSupervisorHandle, jsonrpsee::http_client::HttpClient) {
    start_fake_supervisor(supervisor_config(fake_hogd(mode)).with_block_driver(block_driver)).await
}

/// Starts `config`, which must succeed, and connects an HTTP client to its RPC.
async fn start_fake_supervisor(
    config: NodeSupervisorConfig,
) -> (NodeSupervisorHandle, jsonrpsee::http_client::HttpClient) {
    let handle = NodeSupervisorHandle::start(config)
        .await
        .expect("bug: supervisor should start against fake hogd-dev");
    let client = HttpClientBuilder::default()
        .build(format!("http://{}", handle.rpc_addr()))
        .expect("bug: jsonrpsee http client builds");
    (handle, client)
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn start_serves_json_rpc_with_scheduler_chain_backend() {
    let pid_dir = TempDir::new().expect("bug: tempdir creates");
    let pid_path = pid_dir.path().join("hogd.pid");

    let hogd = fake_hogd("ready").with_test_child_env(
        FAKE_HOGD_DEV_PID_FILE_ENV,
        pid_path.to_str().expect("bug: tempdir path is utf-8"),
    );
    let (_manifest_directory, bundle_identity, manifest_digest) = write_matching_client_manifest();
    let (handle, client) =
        start_fake_supervisor(supervisor_config(hogd).with_bundle_identity(bundle_identity)).await;
    assert_eq!(
        handle.backend_planes(),
        BackendPlanes::hogd_dev_storage_only(PlaneStatus::Stub)
    );

    let network_info = client
        .request::<out::NetworkInfo, _>("getNetworkInfo", NamedParams(serde_json::json!({})))
        .await
        .expect("bug: networkInfo should use immutable manifest identity");
    assert_eq!(network_info.network_hash.as_ref(), &[0; 32]);

    let version = client
        .request::<out::VersionInfo, _>("getVersionInfo", NamedParams(serde_json::json!({})))
        .await
        .expect("bug: version should report the embedding client identity");
    assert_eq!(version.wire_format, "14.8.0");
    let expected = [
        "dev_getPendingTransactionCount",
        "dev_increaseTime",
        "dev_produceBlock",
        "dev_produceBlocks",
        "dev_setBlockDriver",
        "dev_setBlockTimeStep",
        "dev_setNextBlockTimepoint",
        "getBalance",
        "getChainConfig",
        "getChainTip",
        "getContractArtifact",
        "getContractDeployment",
        "getEffectiveContract",
        "getNetworkInfo",
        "getRegisteredAuth",
        "getServerLimits",
        "getStorage",
        "getVersionInfo",
        "sendTransaction",
    ];
    assert_eq!(version.supported_methods, expected);
    for absent in [
        "getTransactionReceipt",
        "getTransactionStatus",
        "getEvents",
        "getTransactionsByRootAddress",
        "getTransactionsByBlock",
        "getBlockByHeight",
        "simulateInvocation",
        "simulateInvocations",
        "faucet_requestAirdrop",
        "dev_fundAccount",
    ] {
        let error = client
            .request::<serde_json::Value, _>(absent, NamedParams(serde_json::json!({})))
            .await
            .unwrap_err();
        assert!(
            matches!(error, jsonrpsee::core::client::Error::Call(ref error) if error.code() == -32601),
            "{absent}: {error}"
        );
    }
    assert_eq!(version.implementation, "9.8.7-test");
    assert_eq!(
        version.commit_hash.as_deref(),
        Some("373bec4b9dd9b99abae4f23b82f4e35df61273d1")
    );
    assert_eq!(version.release_version.as_deref(), Some("0.1.25-rc.4"));
    assert_eq!(
        version.bundle_manifest_digest.as_deref(),
        Some(manifest_digest.as_str())
    );

    let tip = client
        .request::<out::ChainTip, _>("getChainTip", NamedParams(serde_json::json!({})))
        .await
        .expect("bug: chainTip should dispatch to fake scheduler");
    assert_eq!(
        *tip.block_height, 0,
        "chainTip should report the genesis block loaded during startup"
    );
    assert_eq!(
        serde_json::to_value(tip.block_hash).expect("bug: block hash should serialize"),
        "FvN1DEcHpc6BajohimyAcBfotkjD77YRCCZQgXww1mQu"
    );
    let chain_config = client
        .request::<out::ChainConfig, _>("getChainConfig", NamedParams(serde_json::json!({})))
        .await
        .expect("bug: chainConfig should dispatch to fake scheduler");
    assert_eq!(
        chain_config.stated.max_sha256_buffers,
        Some(0),
        "chainConfig should report the parameters the fake scheduler's genesis config states"
    );
    assert_eq!(chain_config.stated.max_cross_invoke_depth, Some(0));
    assert_eq!(
        chain_config.stated.max_contract_size_bytes, None,
        "a parameter the genesis config does not state is absent, not defaulted"
    );
    assert_eq!(
        client
            .request::<out::PendingTransactionCount, _>(
                "dev_getPendingTransactionCount",
                NamedParams(serde_json::json!({}))
            )
            .await
            .expect("bug: pendingTransactionCount should use SchedGateway")
            .count,
        0
    );

    let airdrop_error = client
        .request::<out::AirdropAttempt, _>(
            "faucet_requestAirdrop",
            NamedParams(AirdropRequest {
                recipient: Base58(thruput_xdr::types::ContractAddress::from([0x88; 32])),
                client_nonce: ClientNonce::new(vec![0x99])
                    .expect("bug: test client nonce should validate"),
            }),
        )
        .await
        .expect_err("bug: scheduler-only runtime must not expose airdrop");
    assert!(
        matches!(&airdrop_error, ClientError::Call(object) if object.code() == jsonrpsee::types::error::METHOD_NOT_FOUND_CODE),
        "scheduler-only runtime should omit airdrop without a receipt backend, got {airdrop_error:?}",
    );

    let tx_hash = client
        .request::<out::SendTransactionResult, _>("sendTransaction", NamedParams(serde_json::json!({"signedTransaction": format!("0x{CANONICAL_HASH_VECTOR_SIGNED_TX_XDR}")})))
        .await
        .expect("bug: sendRawTransaction should dispatch to fake scheduler");
    assert_eq!(
        serde_json::to_value(tx_hash.transaction_hash).expect("bug: tx hash should serialize"),
        CANONICAL_HASH_VECTOR_TX_HASH_JSON
    );

    let err = client
        .request::<out::SendTransactionResult, _>(
            "sendTransaction",
            NamedParams(serde_json::json!({"signedTransaction": "not-valid-hex"})),
        )
        .await
        .expect_err("bug: invalid hex should fail before fake scheduler dispatch");
    assert!(
        matches!(&err, ClientError::Call(object) if object.code() == codes::INVALID_PARAMS),
        "expected INVALID_PARAMS JSON-RPC error, got {err:?}",
    );

    let pid = read_pid_file(&pid_path).expect("bug: fake should have written pid");
    let status = handle.stop().await.expect("bug: clean shutdown");

    // Tighter than `!success() || code == 0`: a clean SIGTERM-handled
    // exit either returns code 0 or the SIGTERM signal. Anything else
    // (SIGKILL, abnormal exit) means the supervisor escalated past
    // graceful shutdown.
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        let clean = status.code() == Some(0) || status.signal() == Some(libc::SIGTERM);
        assert!(
            clean,
            "fake hogd-dev should exit on code 0 or SIGTERM, got {status:?}"
        );
    }

    assert!(
        wait_pid_gone(pid, Instant::now() + Duration::from_secs(2)).await,
        "fake hogd-dev pid {pid} still alive after stop()",
    );
}

#[tokio::test]
async fn scheduler_gateway_rejection_surfaces_tx_rejected_without_coordinator_fallback() {
    let (handle, client) = start_fake_with_block_driver(
        "scheduler-gateway-submit-rejected",
        BlockDriverConfig::manual(),
    )
    .await;

    let error = client
        .request::<out::SendTransactionResult, _>("sendTransaction", NamedParams(serde_json::json!({"signedTransaction": format!("0x{CANONICAL_HASH_VECTOR_SIGNED_TX_XDR}")})))
        .await
        .expect_err("bug: typed scheduler gateway rejection should fail submission");

    assert!(
        matches!(&error, ClientError::Call(object) if object.code() == codes::TRANSACTION_REJECTED),
        "expected TRANSACTION_REJECTED from SchedGateway without coordinator fallback, got {error:?}",
    );
    handle.stop().await.expect("bug: clean shutdown");
}

const BROWSER_ORIGIN: &str = "http://127.0.0.1:5190";
const ALLOW_ORIGIN: &str = "access-control-allow-origin";

/// A browser's CORS preflight for a JSON-RPC POST from `origin`.
async fn preflight(handle: &NodeSupervisorHandle, origin: &str) -> reqwest::Response {
    reqwest::Client::new()
        .request(
            reqwest::Method::OPTIONS,
            format!("http://{}", handle.rpc_addr()),
        )
        .header("origin", origin)
        .header("access-control-request-method", "POST")
        .header("access-control-request-headers", "content-type")
        .send()
        .await
        .expect("bug: the listener answers a preflight")
}

/// A JSON-RPC call sent the way a browser sends it from `origin`.
async fn browser_call(handle: &NodeSupervisorHandle, origin: &str) -> reqwest::Response {
    reqwest::Client::new()
        .post(format!("http://{}", handle.rpc_addr()))
        .header("origin", origin)
        .header("content-type", "application/json")
        .body(r#"{"jsonrpc":"2.0","id":1,"method":"getVersionInfo","params":{}}"#)
        .send()
        .await
        .expect("bug: the listener answers a call")
}

fn allowed_origin(response: &reqwest::Response) -> Option<&str> {
    response
        .headers()
        .get(ALLOW_ORIGIN)
        .map(|value| value.to_str().expect("bug: header is ASCII"))
}

#[tokio::test]
async fn allowing_any_origin_lets_browsers_call_the_node() {
    let config = supervisor_config(fake_hogd("ready")).with_rpc_cors(RpcCors::AllowAny);
    let (handle, _client) = start_fake_supervisor(config).await;

    let response = preflight(&handle, BROWSER_ORIGIN).await;
    assert!(response.status().is_success(), "{}", response.status());
    assert_eq!(allowed_origin(&response), Some("*"));
    let allowed_headers = response
        .headers()
        .get("access-control-allow-headers")
        .expect("bug: the preflight allows request headers");
    assert!(!allowed_headers.is_empty());

    let response = browser_call(&handle, BROWSER_ORIGIN).await;
    assert!(response.status().is_success(), "{}", response.status());
    assert_eq!(allowed_origin(&response), Some("*"));

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn only_listed_origins_can_call_the_node() {
    let config = supervisor_config(fake_hogd("ready"))
        .with_rpc_cors(RpcCors::Origins(vec![BROWSER_ORIGIN.to_owned()]));
    let (handle, _client) = start_fake_supervisor(config).await;

    let response = preflight(&handle, BROWSER_ORIGIN).await;
    assert!(response.status().is_success(), "{}", response.status());
    assert_eq!(allowed_origin(&response), Some(BROWSER_ORIGIN));
    assert_eq!(
        allowed_origin(&browser_call(&handle, BROWSER_ORIGIN).await),
        Some(BROWSER_ORIGIN)
    );

    let other = "http://evil.example";
    assert_eq!(allowed_origin(&preflight(&handle, other).await), None);
    assert_eq!(allowed_origin(&browser_call(&handle, other).await), None);

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn a_listed_origin_matches_however_it_was_spelled() {
    // Browsers send `http://127.0.0.1`: lowercase, without the default port.
    let config = supervisor_config(fake_hogd("ready"))
        .with_rpc_cors(RpcCors::Origins(vec!["HTTP://127.0.0.1:80".to_owned()]));
    let (handle, _client) = start_fake_supervisor(config).await;

    let browser_origin = "http://127.0.0.1";
    assert_eq!(
        allowed_origin(&preflight(&handle, browser_origin).await),
        Some(browser_origin)
    );
    assert_eq!(
        allowed_origin(&browser_call(&handle, browser_origin).await),
        Some(browser_origin)
    );

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn the_default_sends_no_cors_headers() {
    // Embedders such as test harnesses must opt in to browser access.
    let (handle, _client) = start_fake_supervisor(supervisor_config(fake_hogd("ready"))).await;

    assert_eq!(
        allowed_origin(&preflight(&handle, BROWSER_ORIGIN).await),
        None
    );
    let response = browser_call(&handle, BROWSER_ORIGIN).await;
    assert!(response.status().is_success(), "{}", response.status());
    assert_eq!(allowed_origin(&response), None);

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn an_invalid_cors_origin_fails_before_the_runtime_starts() {
    let config = supervisor_config(fake_hogd("ready"))
        .with_rpc_cors(RpcCors::Origins(vec!["127.0.0.1:5190".to_owned()]));
    let error = NodeSupervisorHandle::start(config)
        .await
        .expect_err("bug: an origin without a scheme is invalid");
    assert!(
        matches!(error, NodeSupervisorError::InvalidRpcCorsOrigin { .. }),
        "{error}"
    );
}

#[tokio::test]
async fn submit_wakes_hogd_dev_block_driver() {
    let (handle, client) = start_fake_supervisor(supervisor_config(fake_hogd("automine"))).await;

    client
        .request::<out::SendTransactionResult, _>("sendTransaction", NamedParams(serde_json::json!({"signedTransaction": format!("0x{CANONICAL_HASH_VECTOR_SIGNED_TX_XDR}")})))
        .await
        .expect("bug: sendRawTransaction should dispatch to fake scheduler");

    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let tip = client
            .request::<out::ChainTip, _>("getChainTip", NamedParams(serde_json::json!({})))
            .await
            .expect("bug: chainTip should dispatch to fake scheduler");
        if *tip.block_height == 1 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "block driver did not advance fake scheduler tip before timeout; tip={}",
            *tip.block_height
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn concurrent_public_submissions_are_batched_for_scheduler() {
    const SUBMIT_LOG_ENV: &str = "GROUNDHOG_FAKE_HOGD_DEV_SUBMIT_LOG";
    let directory = tempfile::tempdir().expect("bug: tempdir");
    let submit_log = directory.path().join("submit-batches.log");
    let hogd = fake_hogd("submit-batch-probe").with_test_child_env(
        SUBMIT_LOG_ENV,
        submit_log.to_str().expect("bug: tempdir path is utf-8"),
    );
    let (handle, client) = start_fake_supervisor(supervisor_config(hogd)).await;
    let tx_hex = format!("0x{CANONICAL_HASH_VECTOR_SIGNED_TX_XDR}");

    let (first, second, third, fourth, fifth) = tokio::join!(
        client.request::<out::SendTransactionResult, _>(
            "sendTransaction",
            NamedParams(serde_json::json!({"signedTransaction": tx_hex.clone()}))
        ),
        client.request::<out::SendTransactionResult, _>(
            "sendTransaction",
            NamedParams(serde_json::json!({"signedTransaction": tx_hex.clone()}))
        ),
        client.request::<out::SendTransactionResult, _>(
            "sendTransaction",
            NamedParams(serde_json::json!({"signedTransaction": tx_hex.clone()}))
        ),
        client.request::<out::SendTransactionResult, _>(
            "sendTransaction",
            NamedParams(serde_json::json!({"signedTransaction": tx_hex.clone()}))
        ),
        client.request::<out::SendTransactionResult, _>(
            "sendTransaction",
            NamedParams(serde_json::json!({"signedTransaction": tx_hex}))
        ),
    );

    for result in [first, second, third, fourth, fifth] {
        result.expect("bug: concurrent transaction should be submitted");
    }
    let sizes: Vec<usize> = std::fs::read_to_string(submit_log)
        .expect("bug: fake scheduler should write submit log")
        .lines()
        .map(|line| line.parse().expect("bug: submit batch size should parse"))
        .collect();
    assert!(
        sizes.iter().any(|size| *size > 1),
        "concurrent public submissions should produce a multi-transaction batch: {sizes:?}"
    );
    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn rpc_array_limit_rejects_oversized_submissions_before_dispatch() {
    use jsonrpsee::core::{client::ClientT, params::BatchRequestBuilder};

    let directory = tempfile::tempdir().unwrap();
    let submit_log = directory.path().join("submit-batches.log");
    let hogd = fake_hogd("submit-batch-probe").with_test_child_env(
        "GROUNDHOG_FAKE_HOGD_DEV_SUBMIT_LOG",
        submit_log.to_str().unwrap(),
    );
    let (handle, client) = start_fake_supervisor(supervisor_config(hogd)).await;
    let mut allowed = BatchRequestBuilder::new();
    for _ in 0..MAX_RPC_BATCH_REQUESTS {
        allowed
            .insert("getVersionInfo", jsonrpsee::rpc_params![])
            .unwrap();
    }
    let responses = client
        .batch_request::<serde_json::Value>(allowed)
        .await
        .unwrap();
    assert_eq!(responses.len(), MAX_RPC_BATCH_REQUESTS as usize);
    assert!(responses.into_iter().all(|response| response.is_ok()));

    let oversized: Vec<_> = (0..=MAX_RPC_BATCH_REQUESTS)
        .map(|id| {
            serde_json::json!({
                "jsonrpc": "2.0", "id": id, "method": "sendTransaction",
                "params": {"signedTransaction": format!("0x{CANONICAL_HASH_VECTOR_SIGNED_TX_XDR}")},
            })
        })
        .collect();
    // Use raw HTTP: jsonrpsee's batch client expects an array and cannot
    // decode the single null-ID error returned for a rejected whole batch.
    let error = tokio::time::timeout(Duration::from_secs(5), async {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let body = serde_json::to_string(&oversized).unwrap();
        let mut socket = tokio::net::TcpStream::connect(handle.rpc_addr())
            .await
            .unwrap();
        let request = format!(
            "POST / HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\n\
                 Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len(),
        );
        socket.write_all(request.as_bytes()).await.unwrap();
        let mut response = String::new();
        socket.read_to_string(&mut response).await.unwrap();
        serde_json::from_str::<serde_json::Value>(response.split_once("\r\n\r\n").unwrap().1)
            .unwrap()
    })
    .await
    .unwrap();
    assert_eq!(error["error"]["code"], -32010);
    assert!(
        !submit_log.exists(),
        "oversized array must not submit any transactions"
    );
    handle.stop().await.unwrap();
}

#[tokio::test]
async fn homogeneous_rpc_array_is_batched_for_scheduler() {
    use jsonrpsee::core::{client::ClientT, params::BatchRequestBuilder};

    for concurrency in [1, 4, 128] {
        let directory = tempfile::tempdir().expect("bug: tempdir");
        let submit_log = directory.path().join("submit-batches.log");
        let hogd = fake_hogd("submit-batch-probe").with_test_child_env(
            "GROUNDHOG_FAKE_HOGD_DEV_SUBMIT_LOG",
            submit_log.to_str().expect("bug: tempdir path is utf-8"),
        );
        let config =
            supervisor_config(hogd).with_rpc_batch_concurrency(concurrency.try_into().unwrap());
        let (handle, client) = start_fake_supervisor(config).await;
        let mut batch = BatchRequestBuilder::new();
        for _ in 0..35 {
            batch
                .insert(
                    "sendTransaction",
                    NamedParams(serde_json::json!({"signedTransaction": format!("0x{CANONICAL_HASH_VECTOR_SIGNED_TX_XDR}")})),
                )
                .expect("bug: batch entry should serialize");
        }
        let responses = client
            .batch_request::<out::SendTransactionResult>(batch)
            .await
            .expect("bug: submission array should succeed");
        assert_eq!(responses.len(), 35);
        assert!(responses.into_iter().all(|response| response.is_ok()));
        let sizes: Vec<usize> = std::fs::read_to_string(submit_log)
            .expect("bug: fake scheduler should write submit log")
            .lines()
            .map(|line| line.parse().expect("bug: submit batch size should parse"))
            .collect();
        assert_eq!(sizes.iter().sum::<usize>(), 35);
        if concurrency > 1 {
            assert!(
                sizes.iter().any(|size| *size > 1),
                "array should coalesce: {sizes:?}"
            );
        }
        assert!(sizes.iter().all(|size| *size <= concurrency));
        handle.stop().await.expect("bug: clean shutdown");
    }
}

#[tokio::test]
async fn block_driver_coalesces_rapid_submit_wakes() {
    let (handle, client) =
        start_fake_supervisor(supervisor_config(fake_hogd("automine-slow-commit"))).await;
    let tx_hex = format!("0x{CANONICAL_HASH_VECTOR_SIGNED_TX_XDR}");

    let (first, second, third, fourth, fifth) = tokio::join!(
        client.request::<out::SendTransactionResult, _>(
            "sendTransaction",
            NamedParams(serde_json::json!({"signedTransaction": tx_hex.clone()}))
        ),
        client.request::<out::SendTransactionResult, _>(
            "sendTransaction",
            NamedParams(serde_json::json!({"signedTransaction": tx_hex.clone()}))
        ),
        client.request::<out::SendTransactionResult, _>(
            "sendTransaction",
            NamedParams(serde_json::json!({"signedTransaction": tx_hex.clone()}))
        ),
        client.request::<out::SendTransactionResult, _>(
            "sendTransaction",
            NamedParams(serde_json::json!({"signedTransaction": tx_hex.clone()}))
        ),
        client.request::<out::SendTransactionResult, _>(
            "sendTransaction",
            NamedParams(serde_json::json!({"signedTransaction": tx_hex}))
        ),
    );
    for result in [first, second, third, fourth, fifth] {
        result.expect("bug: sendRawTransaction should dispatch to fake scheduler");
    }

    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let tip = client
            .request::<out::ChainTip, _>("getChainTip", NamedParams(serde_json::json!({})))
            .await
            .expect("bug: chainTip should dispatch to fake scheduler");
        if *tip.block_height >= 1 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "block driver did not commit any block before timeout; tip={}",
            *tip.block_height
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    tokio::time::sleep(Duration::from_millis(200)).await;
    let final_tip = client
        .request::<out::ChainTip, _>("getChainTip", NamedParams(serde_json::json!({})))
        .await
        .expect("bug: chainTip should dispatch to fake scheduler");
    assert!(
        *final_tip.block_height <= 2,
        "coalesced submit wakes should not commit one block per submit; tip={}",
        *final_tip.block_height
    );

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn interval_block_driver_paces_submit_commit() {
    let (handle, client) = start_fake_with_block_driver(
        "automine",
        BlockDriverConfig::interval(Duration::from_millis(500)),
    )
    .await;

    client
        .request::<out::SendTransactionResult, _>("sendTransaction", NamedParams(serde_json::json!({"signedTransaction": format!("0x{CANONICAL_HASH_VECTOR_SIGNED_TX_XDR}")})))
        .await
        .expect("bug: sendRawTransaction should dispatch to fake scheduler");

    tokio::time::sleep(Duration::from_millis(100)).await;
    let early_tip = client
        .request::<out::ChainTip, _>("getChainTip", NamedParams(serde_json::json!({})))
        .await
        .expect("bug: chainTip should dispatch to fake scheduler");
    assert_eq!(
        *early_tip.block_height, 0,
        "interval mode should not commit immediately from a submit wake"
    );

    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let tip = client
            .request::<out::ChainTip, _>("getChainTip", NamedParams(serde_json::json!({})))
            .await
            .expect("bug: chainTip should dispatch to fake scheduler");
        if *tip.block_height == 1 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "interval block driver did not advance fake scheduler tip before timeout; tip={}",
            *tip.block_height
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn manual_block_driver_only_commits_on_explicit_request() {
    let (handle, client) = start_fake_with_block_driver(
        "automine",
        BlockDriverConfig::manual().with_interval(Duration::from_millis(25)),
    )
    .await;
    let producer = handle.block_producer();
    let tx_hex = format!("0x{CANONICAL_HASH_VECTOR_SIGNED_TX_XDR}");
    client
        .request::<out::SendTransactionResult, _>(
            "sendTransaction",
            NamedParams(serde_json::json!({"signedTransaction": tx_hex.clone()})),
        )
        .await
        .expect("bug: first submit should reach fake scheduler");
    client
        .request::<out::SendTransactionResult, _>(
            "sendTransaction",
            NamedParams(serde_json::json!({"signedTransaction": tx_hex})),
        )
        .await
        .expect("bug: second submit should reach fake scheduler");

    tokio::time::sleep(Duration::from_millis(100)).await;
    let before = client
        .request::<out::ChainTip, _>("getChainTip", NamedParams(serde_json::json!({})))
        .await
        .expect("bug: chainTip should dispatch to fake scheduler");
    assert_eq!(
        *before.block_height, 0,
        "manual mode must not automine submits"
    );

    let block = producer
        .produce_block()
        .await
        .expect("bug: explicit production should commit one block");
    assert_eq!(block.height, 1);
    let after = client
        .request::<out::ChainTip, _>("getChainTip", NamedParams(serde_json::json!({})))
        .await
        .expect("bug: chainTip should dispatch to fake scheduler");
    assert_eq!(*after.block_height, 1);

    let empty = producer
        .produce_block()
        .await
        .expect("bug: an empty mempool should still produce an empty block");
    assert_eq!(empty.height, 2);

    handle.stop().await.expect("bug: clean shutdown");
    let stopped = producer
        .produce_block()
        .await
        .expect_err("bug: producer retained after shutdown must fail");
    assert!(matches!(stopped, BlockProductionError::DriverStopped));
}

#[tokio::test]
async fn manual_block_requests_are_serialized_without_coalescing() {
    let (handle, client) =
        start_fake_with_block_driver("automine-serialize-probe", BlockDriverConfig::manual()).await;
    let producer = handle.block_producer();
    let tx_hex = format!("0x{CANONICAL_HASH_VECTOR_SIGNED_TX_XDR}");
    for _ in 0..2 {
        client
            .request::<out::SendTransactionResult, _>(
                "sendTransaction",
                NamedParams(serde_json::json!({"signedTransaction": tx_hex.clone()})),
            )
            .await
            .expect("bug: submit should reach fake scheduler");
    }

    let (first, second) = tokio::time::timeout(Duration::from_secs(2), async {
        tokio::join!(producer.produce_block(), producer.produce_block())
    })
    .await
    .expect("bug: serialized requests should complete before timeout");
    let mut heights = [
        first
            .expect("bug: first serialized request should commit")
            .height,
        second
            .expect("bug: second serialized request should commit")
            .height,
    ];
    heights.sort_unstable();
    assert_eq!(heights, [1, 2]);

    handle.stop().await.expect("bug: clean shutdown");
}

const DAY: Duration = Duration::from_hours(24);

fn wall_clock_nanos() -> u64 {
    u64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("bug: the wall clock is after the epoch")
            .as_nanos(),
    )
    .expect("bug: the wall clock fits u64 nanoseconds")
}

fn nanos(duration: Duration) -> u64 {
    u64::try_from(duration.as_nanos()).expect("bug: test durations fit u64 nanoseconds")
}

#[tokio::test]
async fn instant_mode_also_produces_requested_empty_blocks() {
    let (handle, _client) =
        start_fake_with_block_driver("automine", BlockDriverConfig::instant()).await;
    let producer = handle.block_producer();

    let block = producer
        .produce_block()
        .await
        .expect("bug: instant mode should accept explicit block requests");
    assert_eq!(block.height, 1);

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn a_block_at_a_pinned_time_is_followed_by_blocks_that_continue_from_it() {
    let (handle, _client) =
        start_fake_with_block_driver("automine", BlockDriverConfig::manual()).await;
    let producer = handle.block_producer();
    let target = wall_clock_nanos() + nanos(3 * DAY);

    let pinned = producer
        .produce_block_at(TimePoint::new(target))
        .await
        .expect("bug: a future timepoint should be accepted");
    assert_eq!(*pinned.timepoint, target);

    tokio::time::sleep(Duration::from_millis(20)).await;
    let next = producer
        .produce_block()
        .await
        .expect("bug: the next block should follow the clock");
    assert!(
        *next.timepoint > target,
        "time must keep moving after a jump"
    );
    assert!(
        *next.timepoint < target + nanos(DAY),
        "the next block must not jump again"
    );

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn a_timepoint_before_the_tip_is_rejected_and_the_driver_keeps_working() {
    let (handle, _client) =
        start_fake_with_block_driver("automine", BlockDriverConfig::manual()).await;
    let producer = handle.block_producer();
    let target = wall_clock_nanos() + nanos(DAY);
    producer
        .produce_block_at(TimePoint::new(target))
        .await
        .expect("bug: a future timepoint should be accepted");

    let error = producer
        .produce_block_at(TimePoint::new(target - 1))
        .await
        .expect_err("bug: blocks only move forward in time");
    assert!(matches!(
        error,
        BlockProductionError::TimepointBeforeTip { requested, tip }
            if requested == target - 1 && tip == target
    ));
    let error = producer
        .set_next_block_timepoint(TimePoint::new(target - 1))
        .await
        .expect_err("bug: the next block cannot be older than the tip");
    assert!(matches!(
        error,
        BlockProductionError::TimepointBeforeTip { .. }
    ));

    let equal = producer
        .produce_block_at(TimePoint::new(target))
        .await
        .expect("bug: hogd accepts a timepoint equal to the tip's");
    assert_eq!(equal.height, 2);

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn the_next_block_timepoint_applies_to_the_next_block_only() {
    let (handle, _client) =
        start_fake_with_block_driver("automine", BlockDriverConfig::manual()).await;
    let producer = handle.block_producer();
    let target = wall_clock_nanos() + nanos(30 * DAY);

    let preview = producer
        .set_next_block_timepoint(TimePoint::new(target))
        .await
        .expect("bug: a future timepoint should be accepted");
    assert_eq!(*preview, target);

    let first = producer.produce_block().await.expect("bug: block commits");
    assert_eq!(*first.timepoint, target);
    let second = producer.produce_block().await.expect("bug: block commits");
    assert!(*second.timepoint >= target);
    assert!(*second.timepoint < target + nanos(DAY));

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn an_increase_after_setting_the_next_timepoint_moves_the_blocks_after_it() {
    let (handle, _client) =
        start_fake_with_block_driver("automine", BlockDriverConfig::manual()).await;
    let producer = handle.block_producer();
    let target = wall_clock_nanos() + nanos(DAY);

    producer
        .set_next_block_timepoint(TimePoint::new(target))
        .await
        .expect("bug: a future timepoint should be accepted");
    let preview = producer
        .increase_time(2 * DAY)
        .await
        .expect("bug: increasing time should succeed");
    assert_eq!(*preview, target, "the pinned next block keeps its time");

    let pinned = producer.produce_block().await.expect("bug: block commits");
    assert_eq!(*pinned.timepoint, target);
    let after = producer.produce_block().await.expect("bug: block commits");
    assert!(
        *after.timepoint >= target + nanos(2 * DAY),
        "the increase must reach the blocks after the pinned one"
    );
    assert!(*after.timepoint < target + nanos(3 * DAY));

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn increasing_time_moves_every_later_block_forward() {
    let (handle, _client) =
        start_fake_with_block_driver("automine", BlockDriverConfig::manual()).await;
    let producer = handle.block_producer();
    let before = wall_clock_nanos();

    let preview = producer
        .increase_time(3 * DAY)
        .await
        .expect("bug: increasing time should succeed");
    assert!(*preview >= before + nanos(3 * DAY));

    let first = producer.produce_block().await.expect("bug: block commits");
    let second = producer.produce_block().await.expect("bug: block commits");
    assert!(*first.timepoint >= before + nanos(3 * DAY));
    assert!(*second.timepoint >= *first.timepoint);
    assert!(*second.timepoint < before + nanos(4 * DAY));

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn produce_blocks_spaces_blocks_by_the_requested_interval() {
    let (handle, _client) =
        start_fake_with_block_driver("automine", BlockDriverConfig::manual()).await;
    let producer = handle.block_producer();

    let blocks = producer
        .produce_blocks(5, Some(Duration::from_secs(12)))
        .await
        .expect("bug: five blocks should commit");
    let heights: Vec<_> = blocks.iter().map(|block| block.height).collect();
    assert_eq!(heights, [1, 2, 3, 4, 5]);
    for pair in blocks.windows(2) {
        assert_eq!(
            *pair[1].timepoint - *pair[0].timepoint,
            nanos(Duration::from_secs(12))
        );
    }

    for count in [0, MAX_BLOCKS_PER_REQUEST + 1] {
        let error = producer
            .produce_blocks(count, None)
            .await
            .expect_err("bug: out-of-range counts are rejected");
        assert!(matches!(
            error,
            BlockProductionError::InvalidBlockCount { .. }
        ));
    }

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn an_interval_overflows_only_when_another_block_follows() {
    let (handle, _client) =
        start_fake_with_block_driver("automine", BlockDriverConfig::manual()).await;
    let producer = handle.block_producer();
    producer
        .produce_block_at(TimePoint::new(u64::MAX - 5))
        .await
        .expect("bug: a far-future timepoint should be accepted");

    let last = producer
        .produce_blocks(1, Some(Duration::from_secs(10)))
        .await
        .expect("bug: a single block needs no next timepoint");
    assert_eq!(last.len(), 1);
    let error = producer
        .produce_blocks(2, Some(Duration::from_secs(10)))
        .await
        .expect_err("bug: the second block's timepoint overflows");
    assert!(matches!(error, BlockProductionError::TimepointOverflow));

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn switching_to_instant_mode_mines_pending_transactions() {
    let (handle, client) =
        start_fake_with_block_driver("automine", BlockDriverConfig::manual()).await;
    let producer = handle.block_producer();
    let tip = || async {
        *client
            .request::<out::ChainTip, _>("getChainTip", NamedParams(serde_json::json!({})))
            .await
            .expect("bug: chainTip should dispatch to fake scheduler")
            .block_height
    };

    // Nothing pending: switching modes produces no block.
    producer
        .set_block_driver(BlockDriverMode::Instant, None)
        .await
        .expect("bug: switching mode should succeed");
    producer
        .set_block_driver(BlockDriverMode::Manual, None)
        .await
        .expect("bug: switching mode should succeed");
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(tip().await, 0, "an empty pool must not produce a block");

    client
        .request::<out::SendTransactionResult, _>(
            "sendTransaction",
            NamedParams(serde_json::json!({
                "signedTransaction": format!("0x{CANONICAL_HASH_VECTOR_SIGNED_TX_XDR}")
            })),
        )
        .await
        .expect("bug: submit reaches fake scheduler");
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(tip().await, 0, "manual mode must not automine");

    // Like Anvil re-enabling automine, the pending transaction is mined
    // without another submit.
    let config = producer
        .set_block_driver(BlockDriverMode::Instant, None)
        .await
        .expect("bug: switching mode should succeed");
    assert_eq!(config.mode, BlockDriverMode::Instant);
    let deadline = Instant::now() + Duration::from_secs(2);
    while tip().await < 1 {
        assert!(
            Instant::now() < deadline,
            "instant mode did not mine the pending transaction"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn a_failed_time_increase_leaves_the_clock_unchanged() {
    let (handle, _client) = start_fake_with_block_driver(
        "automine-runtime-get-tip-error",
        BlockDriverConfig::manual(),
    )
    .await;
    let producer = handle.block_producer();
    let before = wall_clock_nanos();

    producer
        .increase_time(3 * DAY)
        .await
        .expect_err("bug: the fake fails the first runtime tip read");
    let preview = producer
        .increase_time(Duration::ZERO)
        .await
        .expect("bug: later tip reads succeed");
    assert!(
        *preview < before + nanos(DAY),
        "a failed request must not move the clock, so a retry moves it once"
    );

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn a_request_that_times_out_during_its_tip_read_leaves_the_clock_unchanged() {
    // Each runtime tip read and commit takes 400 ms, and each request may wait
    // one 500 ms timeout in the queue plus one for its tip read: 1000 ms.
    let (handle, client) = start_fake_with_block_driver(
        "automine-slow-coordinator",
        BlockDriverConfig::instant().with_manual_request_timeout(Duration::from_millis(500)),
    )
    .await;
    let producer = handle.block_producer();
    let before = wall_clock_nanos();
    client
        .request::<out::SendTransactionResult, _>(
            "sendTransaction",
            NamedParams(serde_json::json!({
                "signedTransaction": format!("0x{CANONICAL_HASH_VECTOR_SIGNED_TX_XDR}")
            })),
        )
        .await
        .expect("bug: submit reaches fake scheduler");

    // Automatic production (tip read + commit) holds the driver for about
    // 800 ms. The request leaves the queue then, before its 1000 ms deadline,
    // and its own 400 ms tip read outlasts that deadline.
    let error = producer
        .increase_time(3 * DAY)
        .await
        .expect_err("bug: the deadline passes during the tip read");
    assert!(matches!(error, BlockProductionError::TimedOut { .. }));

    let preview = producer
        .increase_time(Duration::ZERO)
        .await
        .expect("bug: an idle driver answers");
    assert!(
        *preview < before + nanos(DAY),
        "a request whose caller stopped waiting must not move the clock"
    );

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn a_request_waiting_behind_hung_automatic_production_times_out() {
    let (handle, client) = start_fake_with_block_driver(
        "automine-hanging-commit",
        BlockDriverConfig::instant().with_manual_request_timeout(Duration::from_millis(100)),
    )
    .await;
    let producer = handle.block_producer();
    client
        .request::<out::SendTransactionResult, _>(
            "sendTransaction",
            NamedParams(serde_json::json!({
                "signedTransaction": format!("0x{CANONICAL_HASH_VECTOR_SIGNED_TX_XDR}")
            })),
        )
        .await
        .expect("bug: submit reaches fake scheduler");
    tokio::time::sleep(Duration::from_millis(50)).await;

    // The submit wake starts automatic production, which hangs in commit.
    let error = tokio::time::timeout(Duration::from_secs(2), producer.increase_time(DAY))
        .await
        .expect("bug: the request deadline must include its wait in the queue")
        .expect_err("bug: the driver is busy with the hung commit");
    assert!(matches!(error, BlockProductionError::TimedOut { .. }));

    tokio::time::timeout(Duration::from_secs(2), handle.stop())
        .await
        .expect("bug: shutdown should not wait for the hung commit")
        .expect("bug: clean shutdown");
}

#[tokio::test]
async fn a_block_time_step_replaces_the_wall_clock_over_rpc() {
    let (handle, client) =
        start_fake_with_block_driver("automine", BlockDriverConfig::manual()).await;
    let tick = wall_clock_nanos() + nanos(DAY);
    let call = |method: &'static str, params: serde_json::Value| {
        let client = &client;
        async move {
            client
                .request::<serde_json::Value, _>(method, NamedParams(params))
                .await
        }
    };
    let timepoint = |value: &serde_json::Value, field: &str| -> u64 {
        value[field]
            .as_str()
            .expect("bug: timepoints are decimal strings")
            .parse()
            .expect("bug: timepoints are u64")
    };

    let frozen = call(
        "dev_setBlockTimeStep",
        serde_json::json!({"stepNanoseconds": "0"}),
    )
    .await
    .expect("bug: a zero step should be accepted");
    assert_eq!(frozen["stepNanoseconds"], "0");
    call(
        "dev_produceBlock",
        serde_json::json!({"blockTimepoint": tick.to_string()}),
    )
    .await
    .expect("bug: a pinned block should commit");
    for _ in 0..3 {
        tokio::time::sleep(Duration::from_millis(5)).await;
        let block = call("dev_produceBlock", serde_json::json!({}))
            .await
            .expect("bug: a frozen block should commit");
        assert_eq!(
            timepoint(&block, "blockTimepoint"),
            tick,
            "frozen at the tick"
        );
    }

    let second = call(
        "dev_setBlockTimeStep",
        serde_json::json!({"stepNanoseconds": nanos(Duration::from_secs(1)).to_string()}),
    )
    .await
    .expect("bug: a one-second step should be accepted");
    assert_eq!(
        timepoint(&second, "nextBlockTimepoint"),
        tick + nanos(Duration::from_secs(1))
    );
    let stepped = call("dev_produceBlocks", serde_json::json!({"count": 3}))
        .await
        .expect("bug: stepped blocks should commit");
    let times: Vec<u64> = stepped["blocks"]
        .as_array()
        .expect("bug: blocks is an array")
        .iter()
        .map(|block| timepoint(block, "blockTimepoint"))
        .collect();
    let second_nanos = nanos(Duration::from_secs(1));
    assert_eq!(
        times,
        [
            tick + second_nanos,
            tick + 2 * second_nanos,
            tick + 3 * second_nanos
        ]
    );

    let wall = call("dev_setBlockTimeStep", serde_json::json!({}))
        .await
        .expect("bug: clearing the step should be accepted");
    assert!(wall.get("stepNanoseconds").is_none());
    let resumed = timepoint(&wall, "nextBlockTimepoint");
    assert!(resumed >= times[2], "clearing never moves the clock back");
    assert!(
        resumed < times[2] + nanos(Duration::from_mins(1)),
        "clearing continues from the tip, not from today"
    );

    let error = call(
        "dev_setBlockTimeStep",
        serde_json::json!({"stepNanoseconds": 5}),
    )
    .await
    .expect_err("bug: a numeric step is invalid");
    assert!(
        matches!(error, ClientError::Call(ref error) if error.code() == codes::INVALID_PARAMS),
        "{error}"
    );

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn a_configured_step_applies_from_startup() {
    let config = BlockDriverConfig::manual().with_time_step(Some(Duration::ZERO));
    let (handle, _client) = start_fake_with_block_driver("automine", config).await;
    let producer = handle.block_producer();
    let tick = wall_clock_nanos() + nanos(DAY);

    let pinned = producer
        .produce_block_at(TimePoint::new(tick))
        .await
        .expect("bug: a pinned block should commit");
    assert_eq!(*pinned.timepoint, tick);
    tokio::time::sleep(Duration::from_millis(5)).await;
    let next = producer.produce_block().await.expect("bug: block commits");
    assert_eq!(
        *next.timepoint, tick,
        "a zero step from the config freezes the clock"
    );

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn block_control_rpc_methods_drive_the_local_block_clock() {
    let (handle, client) =
        start_fake_with_block_driver("automine", BlockDriverConfig::manual()).await;
    let target = wall_clock_nanos() + nanos(3 * DAY);
    let call = |method: &'static str, params: serde_json::Value| {
        let client = &client;
        async move {
            client
                .request::<serde_json::Value, _>(method, NamedParams(params))
                .await
        }
    };

    let block = call(
        "dev_produceBlock",
        serde_json::json!({"blockTimepoint": target.to_string()}),
    )
    .await
    .expect("bug: a pinned block should commit");
    assert_eq!(
        block,
        serde_json::json!({"blockHeight": "1", "blockTimepoint": target.to_string()})
    );

    let empty = call("dev_produceBlock", serde_json::json!({}))
        .await
        .expect("bug: an empty block should commit");
    assert_eq!(empty["blockHeight"], "2");

    let clock = call(
        "dev_increaseTime",
        serde_json::json!({"nanoseconds": nanos(DAY).to_string()}),
    )
    .await
    .expect("bug: increasing time should succeed");
    let next: u64 = clock["nextBlockTimepoint"]
        .as_str()
        .and_then(|value| value.parse().ok())
        .expect("bug: the clock reports a decimal timepoint");
    assert!(next >= target + nanos(DAY));

    let clock = call(
        "dev_setNextBlockTimepoint",
        serde_json::json!({"blockTimepoint": (target + nanos(10 * DAY)).to_string()}),
    )
    .await
    .expect("bug: a future timepoint should be accepted");
    assert_eq!(
        clock,
        serde_json::json!({"nextBlockTimepoint": (target + nanos(10 * DAY)).to_string()})
    );

    let blocks = call(
        "dev_produceBlocks",
        serde_json::json!({"count": 2, "intervalNanoseconds": "1000"}),
    )
    .await
    .expect("bug: two blocks should commit");
    assert_eq!(
        blocks,
        serde_json::json!({"blocks": [
            {"blockHeight": "3", "blockTimepoint": (target + nanos(10 * DAY)).to_string()},
            {"blockHeight": "4", "blockTimepoint": (target + nanos(10 * DAY) + 1000).to_string()},
        ]})
    );

    let error = call(
        "dev_produceBlock",
        serde_json::json!({"blockTimepoint": target.to_string()}),
    )
    .await
    .expect_err("bug: a timepoint before the tip is rejected");
    assert!(
        matches!(error, ClientError::Call(ref error) if error.code() == codes::INVALID_PARAMS),
        "{error}"
    );

    let status = call(
        "dev_setBlockDriver",
        serde_json::json!({"mode": "interval", "intervalMilliseconds": "250"}),
    )
    .await
    .expect("bug: switching mode should succeed");
    assert_eq!(
        status,
        serde_json::json!({"mode": "interval", "intervalMilliseconds": "250"})
    );

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn malformed_scheduler_proposal_returns_typed_error_without_panicking_driver() {
    let (handle, client) =
        start_fake_with_block_driver("automine-malformed-proposal", BlockDriverConfig::manual())
            .await;
    let producer = handle.block_producer();
    client
        .request::<out::SendTransactionResult, _>("sendTransaction", NamedParams(serde_json::json!({"signedTransaction": format!("0x{CANONICAL_HASH_VECTOR_SIGNED_TX_XDR}")})))
        .await
        .expect("bug: submit should reach fake scheduler");

    let error = producer
        .produce_block()
        .await
        .expect_err("bug: malformed scheduler proposal should fail");
    assert!(matches!(
        error,
        BlockProductionError::MalformedSchedulerProposal {
            batch: "signed_hash",
            ..
        }
    ));
    let stopped = producer
        .produce_block()
        .await
        .expect_err("bug: malformed retained proposal should stop manual producer");
    assert!(matches!(stopped, BlockProductionError::DriverStopped));

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn retained_commit_rejection_stops_manual_producer() {
    let (handle, client) =
        start_fake_with_block_driver("automine-commit-rejected", BlockDriverConfig::manual()).await;
    let producer = handle.block_producer();
    client
        .request::<out::SendTransactionResult, _>("sendTransaction", NamedParams(serde_json::json!({"signedTransaction": format!("0x{CANONICAL_HASH_VECTOR_SIGNED_TX_XDR}")})))
        .await
        .expect("bug: submit should reach fake scheduler");

    let error = producer
        .produce_block()
        .await
        .expect_err("bug: retained commit rejection should fail");
    assert!(matches!(
        error,
        BlockProductionError::CommitRejected {
            block_id: 1,
            height: 1,
            ..
        }
    ));
    let stopped = producer
        .produce_block()
        .await
        .expect_err("bug: retained commit candidate should stop manual producer");
    assert!(matches!(stopped, BlockProductionError::DriverStopped));

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn manual_block_request_times_out_instead_of_hanging() {
    let (handle, client) = start_fake_with_block_driver(
        "automine-hanging-commit",
        BlockDriverConfig::manual().with_manual_request_timeout(Duration::from_millis(100)),
    )
    .await;
    let producer = handle.block_producer();
    client
        .request::<out::SendTransactionResult, _>("sendTransaction", NamedParams(serde_json::json!({"signedTransaction": format!("0x{CANONICAL_HASH_VECTOR_SIGNED_TX_XDR}")})))
        .await
        .expect("bug: submit should reach fake scheduler");

    let error = tokio::time::timeout(Duration::from_secs(2), producer.produce_block())
        .await
        .expect("bug: configured block-production deadline should fire")
        .expect_err("bug: hanging commit should hit the configured deadline");
    assert!(matches!(error, BlockProductionError::TimedOut { .. }));
    let stopped = producer
        .produce_block()
        .await
        .expect_err("bug: timeout should make the producer terminal");
    assert!(matches!(stopped, BlockProductionError::DriverStopped));

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn shutdown_resolves_an_in_flight_manual_request() {
    let marker_dir = TempDir::new().expect("bug: tempdir creates");
    let marker_path = marker_dir.path().join("commit-entered");
    let hogd = fake_hogd("automine-hanging-commit")
        .with_test_child_env(FAKE_COMMIT_ENTERED_FILE_ENV, &marker_path);
    let (handle, client) = start_fake_supervisor(supervisor_config(hogd).with_block_driver(
        BlockDriverConfig::manual().with_manual_request_timeout(Duration::from_secs(30)),
    ))
    .await;
    let producer = handle.block_producer();
    client
        .request::<out::SendTransactionResult, _>("sendTransaction", NamedParams(serde_json::json!({"signedTransaction": format!("0x{CANONICAL_HASH_VECTOR_SIGNED_TX_XDR}")})))
        .await
        .expect("bug: submit should reach fake scheduler");
    let request = tokio::spawn(async move { producer.produce_block().await });
    assert!(
        wait_path_exists(&marker_path, Instant::now() + Duration::from_secs(2)).await,
        "manual request never entered the fake commit RPC"
    );

    tokio::time::timeout(Duration::from_secs(2), handle.stop())
        .await
        .expect("bug: shutdown should not wait for the hanging commit")
        .expect("bug: clean shutdown");
    let error = tokio::time::timeout(Duration::from_secs(2), request)
        .await
        .expect("bug: pending request should resolve during shutdown")
        .expect("bug: request task should join")
        .expect_err("bug: interrupted request should not report success");
    assert!(matches!(error, BlockProductionError::OutcomeUnknown));
}

#[tokio::test]
async fn commit_rpc_error_is_reconciled_against_the_scheduler_tip() {
    let (handle, client) =
        start_fake_with_block_driver("automine-commit-response-lost", BlockDriverConfig::manual())
            .await;
    let producer = handle.block_producer();
    client
        .request::<out::SendTransactionResult, _>("sendTransaction", NamedParams(serde_json::json!({"signedTransaction": format!("0x{CANONICAL_HASH_VECTOR_SIGNED_TX_XDR}")})))
        .await
        .expect("bug: submit should reach fake scheduler");

    let block = producer
        .produce_block()
        .await
        .expect("bug: reconciled tip should confirm the committed block");
    assert_eq!(block.height, 1);

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn commit_rpc_error_without_tip_confirmation_is_indeterminate() {
    let (handle, client) =
        start_fake_with_block_driver("automine-commit-error", BlockDriverConfig::manual()).await;
    let producer = handle.block_producer();
    client
        .request::<out::SendTransactionResult, _>("sendTransaction", NamedParams(serde_json::json!({"signedTransaction": format!("0x{CANONICAL_HASH_VECTOR_SIGNED_TX_XDR}")})))
        .await
        .expect("bug: submit should reach fake scheduler");

    let error = producer
        .produce_block()
        .await
        .expect_err("bug: unchanged tip cannot confirm commit");
    assert!(matches!(
        error,
        BlockProductionError::CommitOutcomeUnknown { .. }
    ));
    let stopped = producer
        .produce_block()
        .await
        .expect_err("bug: indeterminate commit should make the producer terminal");
    assert!(matches!(stopped, BlockProductionError::DriverStopped));

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn runtime_scheduler_rpc_failures_are_typed() {
    for mode in ["automine-runtime-get-tip-error", "automine-nominate-error"] {
        let (handle, client) =
            start_fake_with_block_driver(mode, BlockDriverConfig::manual()).await;
        let producer = handle.block_producer();
        client
            .request::<out::SendTransactionResult, _>("sendTransaction", NamedParams(serde_json::json!({"signedTransaction": format!("0x{CANONICAL_HASH_VECTOR_SIGNED_TX_XDR}")})))
            .await
            .expect("bug: submit should reach fake scheduler");

        let error = producer
            .produce_block()
            .await
            .expect_err("bug: fake runtime RPC failure should reach the caller");
        if mode == "automine-runtime-get-tip-error" {
            assert!(matches!(
                error,
                BlockProductionError::SchedulerRpc {
                    op: "schedcoord_get_tip",
                    ..
                }
            ));
        } else {
            assert!(matches!(
                error,
                BlockProductionError::ProposalOutcomeUnknown { .. }
            ));
            let stopped = producer
                .produce_block()
                .await
                .expect_err("bug: unknown nomination should make producer terminal");
            assert!(matches!(stopped, BlockProductionError::DriverStopped));
        }

        handle.stop().await.expect("bug: clean shutdown");
    }
}

#[tokio::test]
async fn start_rolls_back_hogd_dev_when_scheduler_connect_fails() {
    let err = start_fake_supervisor_expect_error("dead-scheduler").await;

    assert!(
        matches!(err, NodeSupervisorError::SchedulerConnect { .. }),
        "expected SchedulerConnect, got {err:?}",
    );
}

#[tokio::test]
async fn start_rolls_back_hogd_dev_when_scheduler_gateway_connect_fails() {
    let err = start_fake_supervisor_expect_error("dead-scheduler-gateway").await;

    assert!(
        matches!(err, NodeSupervisorError::SchedulerGatewayConnect { .. }),
        "expected SchedulerGatewayConnect, got {err:?}",
    );
}

#[tokio::test]
async fn start_rolls_back_hogd_dev_when_scheduler_gateway_intro_is_rejected() {
    let err = start_fake_supervisor_expect_error("scheduler-gateway-intro-rejected").await;

    assert!(
        matches!(
            err,
            NodeSupervisorError::ProtocolIntroRejected {
                service: "SchedGateway",
                is_protocol_mismatch: true,
                ..
            }
        ),
        "expected SchedGateway protocol rejection, got {err:?}",
    );
}

#[tokio::test]
async fn start_rejects_scheduler_gateway_from_a_different_network() {
    let err = start_fake_supervisor_expect_error("scheduler-gateway-network-hash-mismatch").await;

    assert!(
        matches!(
            err,
            NodeSupervisorError::SchedulerNetworkHashMismatch { .. }
        ),
        "expected scheduler gateway network mismatch, got {err:?}",
    );
}

#[tokio::test]
async fn custom_network_preserves_independent_scheduler_and_gateway_checks() {
    for mode in [
        "scheduler-network-hash-mismatch",
        "scheduler-gateway-network-hash-mismatch",
    ] {
        let config = supervisor_config(fake_hogd(mode).with_init_network_hash([0xab; 32].into()));
        let error = NodeSupervisorHandle::start(config).await.unwrap_err();
        assert!(
            matches!(error, NodeSupervisorError::SchedulerNetworkHashMismatch { expected, .. }
            if expected == thruput_json_rpc_types::NetworkHashText::from([0xab; 32])),
            "{mode}"
        );
    }
}

#[tokio::test]
async fn start_rejects_incoherent_scheduler_plane_tips() {
    let err = start_fake_supervisor_expect_error("scheduler-gateway-tip-mismatch").await;

    assert!(
        matches!(err, NodeSupervisorError::SchedulerPlaneTipMismatch { .. }),
        "expected scheduler plane tip mismatch, got {err:?}",
    );
}

#[tokio::test]
async fn start_rolls_back_hogd_dev_when_scheduler_get_tip_rpc_fails() {
    let err = start_fake_supervisor_expect_error("scheduler-get-tip-error").await;

    assert!(
        matches!(
            err,
            NodeSupervisorError::SchedulerRpc {
                op: "schedcoord_get_tip",
                ..
            }
        ),
        "expected SchedulerRpc for get_tip, got {err:?}",
    );
}

#[tokio::test]
async fn start_rolls_back_hogd_dev_when_scheduler_network_hash_mismatches_manifest() {
    let err = start_fake_supervisor_expect_error("scheduler-network-hash-mismatch").await;

    assert!(
        matches!(
            &err,
            NodeSupervisorError::SchedulerNetworkHashMismatch {
                expected,
                observed,
            } if expected == &thruput_json_rpc_types::NetworkHashText::from([0; 32])
                && observed == &thruput_json_rpc_types::NetworkHashText::from([0xff; 32])
        ),
        "expected SchedulerNetworkHashMismatch, got {err:?}",
    );
}

#[tokio::test]
async fn start_rolls_back_hogd_dev_when_readiness_precedes_genesis() {
    let err = start_fake_supervisor_expect_error("scheduler-no-genesis").await;

    assert!(
        matches!(
            err,
            NodeSupervisorError::SchedulerRejected {
                op: "schedcoord_get_tip",
                ..
            }
        ),
        "expected SchedulerRejected for readiness without genesis, got {err:?}",
    );
}

#[tokio::test]
async fn run_until_stop_signal_error_stops_hogd_dev() {
    let pid_dir = TempDir::new().expect("bug: tempdir creates");
    let pid_path = pid_dir.path().join("hogd.pid");

    let hogd = fake_hogd("ready").with_test_child_env(
        FAKE_HOGD_DEV_PID_FILE_ENV,
        pid_path.to_str().expect("bug: tempdir path is utf-8"),
    );
    let (handle, _client) = start_fake_supervisor(supervisor_config(hogd)).await;
    let pid = read_pid_file(&pid_path).expect("bug: fake should have written pid");

    let err = handle
        .run_until(async {
            Err(NodeSupervisorError::StopSignal {
                source: std::io::Error::other("ctrl-c registration failed"),
            })
        })
        .await
        .expect_err("bug: stop signal error should be returned");
    assert!(
        matches!(err, NodeSupervisorError::StopSignal { .. }),
        "expected StopSignal error, got {err:?}",
    );
    assert!(
        wait_pid_gone(pid, Instant::now() + Duration::from_secs(2)).await,
        "fake hogd-dev pid {pid} still alive after stop signal error",
    );
}

#[tokio::test]
async fn stopped_observes_hogd_dev_exit_and_tears_down_rpc() {
    let (handle, client) =
        start_fake_supervisor(supervisor_config(fake_hogd("ready-then-exit"))).await;

    // The fake reports readiness then immediately exits with code 0.
    // `stopped()` should observe the child exit, tear down the RPC
    // server, and return HogdExited.
    let outcome = tokio::time::timeout(Duration::from_secs(5), handle.stopped())
        .await
        .expect("bug: stopped() should observe hogd-dev exit promptly")
        .expect("bug: stopped() should not error on clean child exit");

    match outcome {
        SupervisorStop::HogdExited(status) => {
            assert!(
                status.success(),
                "fake should exit cleanly with code 0, got {status:?}",
            );
        }
        SupervisorStop::RpcStopped(_) => {
            panic!("expected HogdExited, got RpcStopped — race lost the wrong way");
        }
        SupervisorStop::StopRequested(_) => {
            panic!("expected HogdExited, got StopRequested");
        }
    }

    // RPC facade should be torn down: a fresh connect attempt must fail.
    // (HttpClientBuilder::build is lazy; this call is what hits the wire.)
    let err = client
        .request::<out::ChainTip, _>("getChainTip", NamedParams(serde_json::json!({})))
        .await
        .expect_err("bug: RPC facade should be down after hogd-dev exit");
    // Any client error here is correct (transport closed, refused, etc.).
    // We only assert it's not a successful call mapped to NotImplemented.
    assert!(
        !matches!(err, ClientError::Call(_)),
        "expected transport-level error after RPC shutdown, got JSON-RPC call error: {err:?}",
    );
}

#[tokio::test]
async fn start_rolls_back_hogd_dev_when_rpc_bind_fails() {
    let pid_dir = TempDir::new().expect("bug: tempdir creates");
    let pid_path = pid_dir.path().join("hogd.pid");

    // Occupy a loopback port so the supervisor's RPC bind hits EADDRINUSE.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bug: ephemeral bind succeeds");
    let occupied = listener
        .local_addr()
        .expect("bug: bound listener has local addr");

    let hogd = fake_hogd("ready").with_test_child_env(
        FAKE_HOGD_DEV_PID_FILE_ENV,
        pid_path.to_str().expect("bug: tempdir path is utf-8"),
    );
    let config = supervisor_config(hogd).with_rpc_listen_address(occupied.to_string());

    let result = tokio::time::timeout(Duration::from_secs(10), NodeSupervisorHandle::start(config))
        .await
        .expect("bug: start should roll back and return promptly on rpc bind failure");

    let err = result.expect_err("bug: occupied port should fail rpc bind");
    assert!(
        matches!(err, NodeSupervisorError::RpcBind { .. }),
        "expected RpcBind, got {err:?}",
    );

    // The fake wrote its PID before the readiness line; if the rollback
    // path didn't actually reap the child, the OS would still know
    // about this pid.
    let pid = read_pid_file(&pid_path).expect("bug: fake should have written pid before readiness");
    assert!(
        wait_pid_gone(pid, Instant::now() + Duration::from_secs(2)).await,
        "rollback leaked fake hogd-dev pid {pid}",
    );

    drop(listener);
}

#[test]
fn plane_status_scheduler_serializes_to_scheduler_string() {
    let status = PlaneStatus::Scheduler;
    let json = serde_json::to_value(status).expect("bug: PlaneStatus serializes");
    assert_eq!(json, "scheduler");
}

#[test]
fn plane_status_indexer_serializes_to_indexer_string() {
    let status = PlaneStatus::Indexer;
    let json = serde_json::to_value(status).expect("bug: PlaneStatus serializes");
    assert_eq!(json, "indexer");
}

#[test]
fn plane_status_db_gateway_serializes_to_db_gateway_string() {
    let status = PlaneStatus::DbGateway;
    let json = serde_json::to_value(status).expect("bug: PlaneStatus serializes");
    assert_eq!(json, "db_gateway");
}

#[test]
fn plane_status_stub_serializes_to_stub_string() {
    let status = PlaneStatus::Stub;
    let json = serde_json::to_value(status).expect("bug: PlaneStatus serializes");
    assert_eq!(json, "stub");
}

#[test]
fn plane_status_view_gateway_serializes_to_view_gateway_string() {
    let status = PlaneStatus::ViewGateway;
    let json = serde_json::to_value(status).expect("bug: PlaneStatus serializes");
    assert_eq!(json, "view_gateway");
}

#[test]
fn plane_status_read_predicates_match_known_planes() {
    assert!(!PlaneStatus::Scheduler.is_indexer_backed());
    assert!(PlaneStatus::Indexer.is_indexer_backed());
    assert!(!PlaneStatus::DbGateway.is_indexer_backed());
    assert!(!PlaneStatus::ViewGateway.is_indexer_backed());
    assert!(!PlaneStatus::Stub.is_indexer_backed());
}

#[test]
fn backend_planes_hogd_dev_full_constructor() {
    let planes = BackendPlanes::hogd_dev_full(PlaneStatus::ViewGateway);
    assert_eq!(planes.submit, PlaneStatus::Scheduler);
    assert_eq!(planes.chain, PlaneStatus::DbGateway);
    assert_eq!(planes.read, PlaneStatus::Indexer);
    assert_eq!(planes.view, PlaneStatus::ViewGateway);
}

#[test]
fn backend_planes_hogd_dev_full_serializes_correctly() {
    let planes = BackendPlanes::hogd_dev_full(PlaneStatus::ViewGateway);
    let json = serde_json::to_value(planes).expect("bug: BackendPlanes serializes");
    let expected = serde_json::json!({
        "submit": "scheduler",
        "chain": "db_gateway",
        "read": "indexer",
        "view": "view_gateway"
    });
    assert_eq!(json, expected);
}

#[test]
fn backend_planes_hogd_dev_storage_only_constructor() {
    let planes = BackendPlanes::hogd_dev_storage_only(PlaneStatus::Stub);
    assert_eq!(planes.submit, PlaneStatus::Scheduler);
    assert_eq!(planes.chain, PlaneStatus::DbGateway);
    assert_eq!(planes.read, PlaneStatus::DbGateway);
    assert_eq!(planes.view, PlaneStatus::Stub);
}

#[test]
fn desired_rpc_nofile_limit_uses_floor_and_headroom() {
    assert_eq!(desired_rpc_nofile_limit(10), RPC_NOFILE_LIMIT_FLOOR);
    assert_eq!(
        desired_rpc_nofile_limit(8_192),
        8_192 + RPC_NOFILE_LIMIT_HEADROOM
    );
}

#[cfg(unix)]
#[test]
fn rpc_nofile_soft_limit_update_fails_when_hard_limit_is_too_low() {
    let err = rpc_nofile_soft_limit_update(
        8_704,
        libc::rlimit {
            rlim_cur: 4_096,
            rlim_max: 8_192,
        },
    )
    .expect_err("hard limit below target should fail");

    assert!(matches!(
        err,
        NodeSupervisorError::RpcNofileHardLimit {
            target: 8_704,
            hard: 8_192
        }
    ));
}

#[cfg(unix)]
#[test]
fn rpc_nofile_soft_limit_update_returns_needed_soft_limit() {
    let update = rpc_nofile_soft_limit_update(
        8_704,
        libc::rlimit {
            rlim_cur: 4_096,
            rlim_max: 16_384,
        },
    )
    .expect("hard limit permits target");

    assert_eq!(update, Some(8_704));
}

#[cfg(unix)]
#[test]
fn rpc_nofile_soft_limit_update_skips_when_soft_limit_is_high_enough() {
    let update = rpc_nofile_soft_limit_update(
        8_704,
        libc::rlimit {
            rlim_cur: 16_384,
            rlim_max: 16_384,
        },
    )
    .expect("existing soft limit should pass");

    assert_eq!(update, None);
}

#[test]
fn backend_planes_hogd_dev_storage_only_serializes_correctly() {
    let planes = BackendPlanes::hogd_dev_storage_only(PlaneStatus::Stub);
    let json = serde_json::to_value(planes).expect("bug: BackendPlanes serializes");
    let expected = serde_json::json!({
        "submit": "scheduler",
        "chain": "db_gateway",
        "read": "db_gateway",
        "view": "stub"
    });
    assert_eq!(json, expected);
}

// -----------------------------------------------------------------------
// Full read-plane integration tests (requires `ready-with-indexer` mode)
// -----------------------------------------------------------------------

/// A contract-data key the fake `DbGateway` does not hold.
const MISSING_STORAGE_KEY: [u8; 32] = [0x43; 32];

/// A canned transaction hash as JSON-RPC carries it.
fn hash_param(bytes: [u8; 32]) -> String {
    Base58(thruput_xdr::types::SHA256Hash::from(bytes)).to_string()
}

/// Canned bytes as JSON-RPC's `0x`-prefixed hex.
fn hex_param(bytes: &[u8]) -> String {
    format!("0x{}", hex::encode(bytes))
}

#[tokio::test]
async fn start_with_indexer_reports_hogd_dev_full_backend_planes() {
    let (handle, client) =
        start_fake_supervisor(supervisor_config(fake_hogd("ready-with-indexer"))).await;

    assert_eq!(
        handle.backend_planes(),
        BackendPlanes::hogd_dev_full(PlaneStatus::Stub),
        "supervisor with indexer should report hogd_dev_full backend planes"
    );

    let response = client
        .request::<out::AirdropAttempt, _>(
            "faucet_requestAirdrop",
            NamedParams(AirdropRequest {
                recipient: Base58(thruput_xdr::types::ContractAddress::from([0x88; 32])),
                client_nonce: ClientNonce::new(vec![0x99])
                    .expect("bug: test client nonce should validate"),
            }),
        )
        .await
        .expect("bug: full local runtime should expose airdrop");

    assert!(matches!(response, out::AirdropAttempt::Pending { .. }));

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn start_with_gateway_without_indexer_reports_storage_only_backend_planes() {
    let (handle, client) =
        start_fake_supervisor(supervisor_config(fake_hogd("ready-with-gateway"))).await;

    assert_eq!(
        handle.backend_planes(),
        BackendPlanes::hogd_dev_storage_only(PlaneStatus::Stub),
        "supervisor with only DbGateway should report storage-only backend planes"
    );
    let error = client
        .request::<out::AirdropAttempt, _>(
            "faucet_requestAirdrop",
            NamedParams(AirdropRequest {
                recipient: Base58(thruput_xdr::types::ContractAddress::from([0x88; 32])),
                client_nonce: ClientNonce::new(vec![0x99])
                    .expect("bug: test client nonce should validate"),
            }),
        )
        .await
        .expect_err("bug: storage-only runtime must not expose airdrop");
    assert!(
        matches!(&error, ClientError::Call(object) if object.code() == jsonrpsee::types::error::METHOD_NOT_FOUND_CODE),
        "storage-only runtime should omit airdrop without a receipt backend, got {error:?}",
    );

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn transaction_status_committed_returns_committed_with_correct_height() {
    // Arrange: start supervisor against fake that has both scheduler + indexer.
    // The fake scheduler returns empty (no pending), the fake indexer has
    // CANNED_TX_HASH_A committed at CANNED_HEIGHT_A.
    let (handle, client) =
        start_fake_supervisor(supervisor_config(fake_hogd("ready-with-indexer"))).await;

    // Act: query status for a canned committed hash.
    let status: serde_json::Value = client
        .request(
            "getTransactionStatus",
            NamedParams(serde_json::json!({"transactionHash": hash_param(CANNED_TX_HASH_A)})),
        )
        .await
        .expect("bug: getTransactionStatus should succeed");

    // Assert: status field is "committed", height matches.
    assert_eq!(
        status["status"], "committed",
        "expected committed status for known tx, got {status}"
    );
    assert_eq!(
        status["blockHeight"],
        CANNED_HEIGHT_A.to_string(),
        "committed status height should be CANNED_HEIGHT_A"
    );

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn transaction_status_unknown_hash_returns_unknown() {
    // Arrange
    let (handle, client) =
        start_fake_supervisor(supervisor_config(fake_hogd("ready-with-indexer"))).await;

    // Act: query status for an unknown hash.
    let status: serde_json::Value = client
        .request(
            "getTransactionStatus",
            NamedParams(serde_json::json!({"transactionHash": hash_param(CANNED_TX_HASH_UNKNOWN)})),
        )
        .await
        .expect("bug: getTransactionStatus should succeed for unknown hash");

    // Assert: status field is "unknown".
    assert_eq!(
        status["status"], "unknown",
        "expected unknown status for non-canned hash, got {status}"
    );

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn transaction_receipt_committed_returns_some() {
    // Arrange
    let (handle, client) =
        start_fake_supervisor(supervisor_config(fake_hogd("ready-with-indexer"))).await;

    // Act: request receipt for a canned committed hash.
    let receipt: serde_json::Value = client
        .request(
            "getTransactionReceipt",
            NamedParams(serde_json::json!({"transactionHash": hash_param(CANNED_TX_HASH_A)})),
        )
        .await
        .expect("bug: getTransactionReceipt should succeed");

    // Assert: receipt is non-null, tx_hash and height round-trip correctly.
    assert!(
        !receipt.is_null(),
        "receipt should be non-null for committed tx"
    );
    assert_eq!(
        receipt["blockHeight"],
        CANNED_HEIGHT_A.to_string(),
        "receipt height should be CANNED_HEIGHT_A"
    );
    assert_eq!(
        receipt["transactionHash"],
        hash_param(CANNED_TX_HASH_A),
        "receipt txHash should round-trip"
    );
    assert_eq!(
        receipt["gasUsed"],
        CANNED_GAS_USED_A.to_string(),
        "receipt should carry the gas the fake indexer's event log records"
    );

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn contract_events_first_page_returns_two_events() {
    // Arrange
    let (handle, client) =
        start_fake_supervisor(supervisor_config(fake_hogd("ready-with-indexer"))).await;

    // Build a minimal EventQuery (first page, one named contract).
    // Serialization shapes:
    //   - `IterationOrder` serializes as "ascending" / "descending"
    //   - `BlockAnchor` serializes as a tagged object
    //   - `PaginationCursor` serializes as `0x`-prefixed hex; `0x` = empty
    let contract = thruput_json_rpc_types::ContractAddress::from(
        thruput_xdr::types::ContractAddress::from([1; 32]),
    )
    .to_string();
    let query = serde_json::json!({
        "filters": [{
            "addresses": [contract],
            "topics": {"topic0": [], "topic1": [], "topic2": []},
        }],
        "start": {"order": "ascending", "anchor": { "kind": "atBeginning" }},
        "limit": 10
    });

    // Act
    let page: serde_json::Value = client
        .request("getEvents", NamedParams(query))
        .await
        .expect("bug: getEvents should succeed");

    // Assert: first page has 2 events and a non-empty cursor.
    let events = page["events"]
        .as_array()
        .expect("bug: events should be array");
    assert_eq!(events.len(), 2, "first event page should contain 2 events");
    assert!(
        events
            .iter()
            .all(|event| event["event"]["address"] == contract),
        "events should come from the filtered contract"
    );
    let cursor = page["nextCursor"].as_str().unwrap_or("");
    assert!(
        cursor.len() > 2,
        "first page cursor should be non-empty (got {cursor:?})"
    );

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn get_storage_existing_key_returns_item_from_hogd_dev_gateway() {
    // Arrange
    let (handle, client) =
        start_fake_supervisor(supervisor_config(fake_hogd("ready-with-indexer"))).await;
    let address = "1".repeat(32);

    // Act
    let read: serde_json::Value = client
        .request(
            "getStorage",
            NamedParams(
                serde_json::json!({"address": address, "key": hex_param(&CANNED_STORAGE_KEY)}),
            ),
        )
        .await
        .expect("bug: getStorage should succeed");

    // Assert
    assert_eq!(read["stateBlockHeight"], CANNED_STORAGE_HEIGHT.to_string());
    assert_eq!(read["item"]["kind"], "bytestring");
    assert_eq!(read["item"]["bytes"], hex_param(CANNED_STORAGE_VALUE));

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn get_storage_works_when_gateway_is_advertised_without_indexer() {
    // Arrange
    let (handle, client) =
        start_fake_supervisor(supervisor_config(fake_hogd("ready-with-gateway"))).await;
    let address = "1".repeat(32);

    // Act
    let read: serde_json::Value = client
        .request(
            "getStorage",
            NamedParams(
                serde_json::json!({"address": address, "key": hex_param(&CANNED_STORAGE_KEY)}),
            ),
        )
        .await
        .expect("bug: getStorage should succeed with DbGateway only");

    // Assert
    assert_eq!(read["stateBlockHeight"], CANNED_STORAGE_HEIGHT.to_string());
    assert_eq!(read["item"]["kind"], "bytestring");
    assert_eq!(read["item"]["bytes"], hex_param(CANNED_STORAGE_VALUE));

    let err = client
        .request::<serde_json::Value, _>(
            "getTransactionReceipt",
            NamedParams(serde_json::json!({"transactionHash": hash_param(CANNED_TX_HASH_A)})),
        )
        .await
        .expect_err("bug: receipt reads should remain unavailable without indexer");
    assert!(
        matches!(&err, ClientError::Call(object) if object.code() == jsonrpsee::types::error::METHOD_NOT_FOUND_CODE),
        "expected method not found JSON-RPC error, got {err:?}",
    );

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn get_storage_missing_key_returns_null_item_with_snapshot_height() {
    // Arrange
    let (handle, client) =
        start_fake_supervisor(supervisor_config(fake_hogd("ready-with-indexer"))).await;
    let address = "1".repeat(32);

    // Act
    let read: serde_json::Value = client
        .request(
            "getStorage",
            NamedParams(
                serde_json::json!({"address": address, "key": hex_param(&MISSING_STORAGE_KEY)}),
            ),
        )
        .await
        .expect("bug: getStorage miss should succeed");

    // Assert
    assert_eq!(read["stateBlockHeight"], CANNED_STORAGE_HEIGHT.to_string());
    assert!(
        read["item"].is_null(),
        "missing storage item should serialize as null"
    );

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn get_storage_without_gateway_endpoint_is_not_registered() {
    // Arrange
    let (handle, client) = start_fake_supervisor(supervisor_config(fake_hogd(
        "ready-with-indexer-no-gateway",
    )))
    .await;
    let address = "1".repeat(32);

    // Act
    let err = client
        .request::<serde_json::Value, _>(
            "getStorage",
            NamedParams(
                serde_json::json!({"address": address, "key": hex_param(&CANNED_STORAGE_KEY)}),
            ),
        )
        .await
        .expect_err("bug: missing DbGateway should fail");

    // Assert
    assert!(
        matches!(&err, ClientError::Call(object) if object.code() == jsonrpsee::types::error::METHOD_NOT_FOUND_CODE),
        "expected method not found JSON-RPC error, got {err:?}",
    );

    handle.stop().await.expect("bug: clean shutdown");
}

#[tokio::test]
async fn start_rolls_back_hogd_dev_when_indexer_connect_fails() {
    let err = start_fake_supervisor_expect_error("indexer-connect-fail").await;

    assert!(
        matches!(err, NodeSupervisorError::IndexerConnect { .. }),
        "expected IndexerConnect error, got {err:?}",
    );
}

#[tokio::test]
async fn start_rolls_back_hogd_dev_when_indexer_rpc_fail_at_startup() {
    // The `indexer-rpc-fail` fake mode returns a ProgramError even for the
    // intro handshake. With the intro probe in HogdDevReadBackend::connect,
    // this now fails at startup rather than at the first read call.
    let err = start_fake_supervisor_expect_error("indexer-rpc-fail").await;

    assert!(
        matches!(
            err,
            NodeSupervisorError::IndexerRpc {
                op: "indexer_block_explorer_intro",
                ..
            }
        ),
        "expected IndexerRpc error for intro, got {err:?}",
    );
}

#[tokio::test]
async fn start_rolls_back_hogd_dev_when_db_gateway_connect_fails() {
    let err = start_fake_supervisor_expect_error("db-gateway-connect-fail").await;

    assert!(
        matches!(err, NodeSupervisorError::DbGatewayConnect { .. }),
        "expected DbGatewayConnect error, got {err:?}",
    );
}

#[tokio::test]
async fn start_rolls_back_hogd_dev_when_db_gateway_rpc_fail_at_startup() {
    let err = start_fake_supervisor_expect_error("db-gateway-rpc-fail").await;

    assert!(
        matches!(
            err,
            NodeSupervisorError::DbGatewayRpc {
                op: "dbgateway_intro",
                ..
            }
        ),
        "expected DbGatewayRpc error for intro, got {err:?}",
    );
}

#[tokio::test]
async fn different_readiness_protocol_starts_with_matching_override() {
    let config = supervisor_config(fake_hogd("different-protocol-shapes"))
        .with_hogd_protocol_override("hogp/different000000");
    let (handle, _) = start_fake_supervisor(config).await;
    assert_ne!(
        handle.hogd_readiness().protocol.as_deref(),
        Some(protocol_text(&PROTOCOL_VERSION).as_str())
    );
    handle.stop().await.unwrap();
}

#[tokio::test]
async fn different_readiness_protocol_fails_before_backend_intros() {
    for mode in ["different-protocol-shapes", "different-protocol-legacy"] {
        let err = start_fake_supervisor_expect_error(mode).await;
        assert!(
            matches!(err, NodeSupervisorError::RuntimeProtocolMismatch { expected, observed }
            if expected == protocol_text(&PROTOCOL_VERSION) && observed.as_deref() == Some("hogp/different000000"))
        );
    }
}

#[tokio::test]
async fn shape_mismatch_reports_procedure_and_digests() {
    let err = start_fake_supervisor_expect_error("shape-mismatch").await;
    let NodeSupervisorError::ShapeIntroRejected { reason } = err else {
        panic!("unexpected error: {err}")
    };
    assert!(reason.contains("schedgateway_get_tip (procedure 2)"));
    let tip = thruput_xdr::program_digests::procedure(
        thruput_hogd_backend::edge_calls::SCHED_GATEWAY_PROGRAM,
        1,
        2,
    )
    .unwrap();
    assert!(reason.contains(&hex::encode(tip.digest)));
    assert!(reason.contains(&"ab".repeat(32)));
}

#[tokio::test]
async fn start_rolls_back_hogd_dev_when_db_gateway_intro_rejected() {
    let err = start_fake_supervisor_expect_error("db-gateway-intro-rejected").await;

    let message = err.to_string();
    match err {
        NodeSupervisorError::ProtocolIntroRejected {
            service,
            outcome,
            outcome_name,
            is_protocol_mismatch,
            protocol,
            expected_protocol,
        } => {
            assert_eq!(service, "DbGateway");
            assert_eq!(outcome, 1);
            assert_eq!(outcome_name, "DbGatewayIntroMismatchedProtocol");
            assert!(is_protocol_mismatch);
            assert_eq!(protocol, protocol_text(&PROTOCOL_VERSION));
            assert_eq!(
                expected_protocol.as_deref(),
                Some(protocol_text(&PROTOCOL_VERSION).as_str())
            );
            assert!(message.contains("DbGateway intro mismatch"));
            assert!(message.contains(&protocol_text(&PROTOCOL_VERSION)));
            assert!(message.contains("DbGatewayIntroMismatchedProtocol"));
        }
        other => panic!("expected ProtocolIntroRejected error, got {other:?}"),
    }
}

#[tokio::test]
async fn start_rolls_back_hogd_dev_when_indexer_intro_rejected() {
    let err = start_fake_supervisor_expect_error("indexer-intro-rejected").await;

    let message = err.to_string();
    match err {
        NodeSupervisorError::ProtocolIntroRejected {
            service,
            outcome,
            outcome_name,
            is_protocol_mismatch,
            protocol,
            expected_protocol,
        } => {
            assert_eq!(service, "IndexerBlockExplorer");
            assert_eq!(outcome, 1);
            assert_eq!(outcome_name, "IntroMismatchedProtocol");
            assert!(is_protocol_mismatch);
            assert_eq!(protocol, protocol_text(&PROTOCOL_VERSION));
            assert_eq!(
                expected_protocol.as_deref(),
                Some(protocol_text(&PROTOCOL_VERSION).as_str())
            );
            assert!(message.contains("IndexerBlockExplorer intro mismatch"));
            assert!(message.contains(&protocol_text(&PROTOCOL_VERSION)));
            assert!(message.contains("IntroMismatchedProtocol"));
        }
        other => panic!("expected ProtocolIntroRejected error, got {other:?}"),
    }
}

#[tokio::test]
async fn transaction_status_indexer_runtime_rpc_fail_surfaces_backend_unavailable() {
    // The `indexer-runtime-rpc-fail` fake mode lets intro succeed but
    // returns errors for all data-plane RPCs (get_transaction_info, etc).
    // Startup should succeed; JSON-RPC calls should return a backend error.
    let (handle, client) =
        start_fake_supervisor(supervisor_config(fake_hogd("indexer-runtime-rpc-fail"))).await;

    // Act: query a tx status; the fake indexer will fail the data-plane call.
    let err = client
        .request::<serde_json::Value, _>(
            "getTransactionStatus",
            NamedParams(serde_json::json!({"transactionHash": hash_param(CANNED_TX_HASH_A)})),
        )
        .await
        .expect_err("bug: getTransactionStatus should error when indexer data-plane fails");

    // Assert: error is a JSON-RPC call error (backend unavailable or
    // internal), not a transport-level failure.
    assert!(
        matches!(&err, ClientError::Call(_)),
        "expected a JSON-RPC call error from backend failure, got {err:?}",
    );

    handle.stop().await.expect("bug: clean shutdown");
}
