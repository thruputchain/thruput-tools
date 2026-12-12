//! Offline address search and verification of the public match files it emits.

use std::future::Future;
use std::num::{NonZeroU64, NonZeroUsize};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use thruput_json_rpc_types::{base58::Base58, decimal::Decimal, hex::prefixed_hex};
use thruput_signing::{
    PubkeyAccount, derive_deploy_address, public_key_hash, wallet_contract_hash,
};
use thruput_xdr::{
    auth_claim::PubkeyAccountPreimage,
    base58,
    types::{ContractAddress, Ed25519PublicKey, PublicKey, SHA256Hash},
};

use crate::{CliError, Print, result::CommandResult};

pub(crate) const WALLET_COMMAND: &str = "vanity.wallet";
pub(crate) const CONTRACT_COMMAND: &str = "vanity.contract";
const SCHEMA_VERSION: u32 = 1;
const MAX_ACCOUNT_NONCE: u64 = i64::MAX as u64;
// 58^43 < 2^256 < 58^44. The encoder’s conservative buffer bound is 45.
const MAX_ADDRESS_LEN: usize = 44;
const ATTEMPT_COUNT_BATCH: u64 = 256;

#[derive(clap::Args)]
pub(crate) struct SearchOptions {
    /// Case-sensitive Base58 address prefix
    #[arg(long)]
    prefix: Option<String>,
    /// Case-sensitive Base58 address suffix
    #[arg(long)]
    suffix: Option<String>,
    /// CPU worker count (default: available parallelism)
    #[arg(long)]
    threads: Option<NonZeroUsize>,
    /// Stop after this many candidates if no match is found
    #[arg(long)]
    max_attempts: Option<NonZeroU64>,
}

struct Pattern<'a> {
    prefix: &'a [u8],
    suffix: &'a [u8],
    last_digit: Option<u8>,
}

impl<'a> Pattern<'a> {
    fn new(prefix: Option<&'a str>, suffix: Option<&'a str>) -> Result<Self, CliError> {
        if prefix.is_none() && suffix.is_none() {
            return Err(CliError::InvalidVanityPattern {
                message: "supply --prefix, --suffix, or both".into(),
            });
        }
        // Decode into an address-sized scratch buffer only to check the
        // alphabet; a pattern can start or end anywhere in the address.
        for (flag, pattern) in [("--prefix", prefix), ("--suffix", suffix)] {
            if let Some(pattern) = pattern
                && (pattern.is_empty()
                    || pattern.len() > MAX_ADDRESS_LEN
                    || base58::decode_into(pattern, &mut [0; MAX_ADDRESS_LEN]).is_err())
            {
                return Err(CliError::InvalidVanityPattern {
                    message: format!(
                        "{flag} must contain 1 to {MAX_ADDRESS_LEN} Base58 characters"
                    ),
                });
            }
        }
        let prefix = prefix.unwrap_or_default();
        let suffix = suffix.unwrap_or_default();
        if !can_match_address(prefix, suffix) {
            return Err(CliError::InvalidVanityPattern {
                message: "no 32-byte Base58 address can satisfy this pattern".into(),
            });
        }
        let last_digit = suffix.chars().next_back().map(|digit| {
            base58::decode_fixed::<1>(&digit.to_string()).expect("bug: validated Base58 digit")[0]
        });
        Ok(Self {
            prefix: prefix.as_bytes(),
            suffix: suffix.as_bytes(),
            last_digit,
        })
    }

    fn matches(&self, address: &ContractAddress) -> bool {
        // The final Base58 digit is the big-endian integer modulo 58.
        // Skip full encoding for most suffix misses, then verify canonically.
        if let Some(digit) = self.last_digit {
            let remainder = address
                .as_ref()
                .as_chunks::<4>()
                .0
                .iter()
                .fold(0u64, |rem, word| {
                    ((rem << 32) | u64::from(u32::from_be_bytes(*word))) % 58
                });
            if remainder != u64::from(digit) {
                return false;
            }
        }
        let mut text = [0; MAX_ADDRESS_LEN];
        let len = base58::encode_into(address.as_ref(), &mut text)
            .expect("bug: buffer holds any public address");
        let text = &text[..len];
        text.starts_with(self.prefix) && text.ends_with(self.suffix)
    }
}

// For each possible text length, check any overlap, then bound the missing
// digits. Leading '1's each encode a zero byte, so hold their count fixed
// when comparing the smallest and largest completions.
fn can_match_address(prefix: &str, suffix: &str) -> bool {
    let decoded_len = |text: &str| {
        base58::decode_into(text, &mut [0; MAX_ADDRESS_LEN])
            .expect("bug: validated Base58 text fits the scratch buffer")
    };
    let start = 32.max(prefix.len()).max(suffix.len());
    for len in start..=MAX_ADDRESS_LEN {
        let suffix_start = len - suffix.len();
        if suffix_start <= prefix.len() {
            let overlap = prefix.len() - suffix_start;
            if prefix[suffix_start..] == suffix[..overlap]
                && decoded_len(&format!("{prefix}{}", &suffix[overlap..])) == 32
            {
                return true;
            }
            continue;
        }
        let gap = suffix_start - prefix.len();
        let leading = prefix.bytes().all(|b| b == b'1');
        for zeros in 0..=if leading { gap } else { 0 } {
            let head = format!("{prefix}{}", "1".repeat(zeros));
            let remaining = gap - zeros;
            let mut low = head.clone();
            if leading && remaining > 0 {
                low.push('2');
            }
            low.push_str(&"1".repeat(suffix_start - low.len()));
            if decoded_len(&format!("{low}{suffix}")) <= 32
                && decoded_len(&format!("{head}{}{suffix}", "z".repeat(remaining))) >= 32
            {
                return true;
            }
        }
    }
    false
}

#[derive(Debug)]
struct Hit {
    index: u64,
    address: ContractAddress,
    attempts: u64,
    elapsed: Duration,
}

fn search(
    options: &SearchOptions,
    limit: u64,
    derive: impl Fn(u64) -> Result<ContractAddress, CliError> + Sync,
    print: &Print,
) -> Result<Hit, CliError> {
    let pattern = Pattern::new(options.prefix.as_deref(), options.suffix.as_deref())?;
    let limit = options
        .max_attempts
        .map_or(limit, |max| limit.min(max.get()));
    let workers = options
        .threads
        .unwrap_or_else(|| std::thread::available_parallelism().unwrap_or(NonZeroUsize::MIN));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| CliError::RuntimeInit(error.to_string()))?;
    let interrupt = runtime.block_on(crate::native_rpc::install_interrupt_listener());

    search_parallel(
        &pattern,
        limit,
        workers,
        &derive,
        interrupt,
        |attempts, elapsed| {
            print.search_progress(attempts, elapsed);
        },
        &runtime,
    )
}

fn search_parallel(
    pattern: &Pattern<'_>,
    limit: u64,
    workers: NonZeroUsize,
    derive: &(impl Fn(u64) -> Result<ContractAddress, CliError> + Sync),
    interrupt: impl Future<Output = ()>,
    progress: impl Fn(u64, Duration),
    runtime: &tokio::runtime::Runtime,
) -> Result<Hit, CliError> {
    let start = Instant::now();
    let stop = AtomicBool::new(false);
    let attempts = AtomicU64::new(0);
    let workers = workers
        .get()
        .min(usize::try_from(limit).unwrap_or(usize::MAX));
    let result = std::thread::scope(|scope| {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        for lane in 0..workers {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            let tx = tx.clone();
            let stop = &stop;
            let attempts = &attempts;
            if let Err(error) = std::thread::Builder::new().spawn_scoped(scope, move || {
                let mut pending = 0;
                for index in (lane as u64..limit).step_by(workers) {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let address = derive(index);
                    pending += 1;
                    if pending == ATTEMPT_COUNT_BATCH {
                        attempts.fetch_add(pending, Ordering::Relaxed);
                        pending = 0;
                    }
                    let result = match address {
                        Ok(address) if pattern.matches(&address) => Ok((index, address)),
                        Ok(_) => continue,
                        Err(error) => Err(error),
                    };
                    if !stop.swap(true, Ordering::Relaxed) {
                        let _ = tx.send(result);
                    }
                    break;
                }
                attempts.fetch_add(pending, Ordering::Relaxed);
            }) {
                stop.store(true, Ordering::Relaxed);
                return Err(error.into());
            }
        }
        drop(tx);

        runtime.block_on(async {
            tokio::pin!(interrupt);
            let period = Duration::from_secs(1);
            let mut timer = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
            loop {
                tokio::select! {
                    biased;
                    () = &mut interrupt => {
                        stop.store(true, Ordering::Relaxed);
                        return Err(CliError::VanitySearchCancelled);
                    }
                    result = rx.recv() => return result.transpose(),
                    _ = timer.tick() => progress(attempts.load(Ordering::Relaxed), start.elapsed()),
                }
            }
        })
    })?;
    let attempts = attempts.into_inner();
    let (index, address) = result.ok_or(CliError::VanitySearchExhausted { attempts })?;
    Ok(Hit {
        index,
        address,
        attempts,
        elapsed: start.elapsed(),
    })
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MatchReport<T> {
    schema_version: u32,
    address: Base58<ContractAddress>,
    attempts: Decimal<u64>,
    elapsed_ms: u64,
    #[serde(flatten)]
    identity: T,
}

impl<T> MatchReport<T> {
    fn new(hit: &Hit, identity: T) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            address: Base58(hit.address),
            attempts: Decimal(hit.attempts),
            elapsed_ms: u64::try_from(hit.elapsed.as_millis()).unwrap_or(u64::MAX),
            identity,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WalletIdentity {
    key: String,
    owner_public_key: Base58<Ed25519PublicKey>,
    account_nonce: Decimal<u64>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ContractIdentity {
    deployer: Base58<ContractAddress>,
    contract_hash: String,
    deployment_nonce: String,
}

pub(crate) fn wallet(key: String, options: &SearchOptions, print: &Print) -> Result<(), CliError> {
    let owner = crate::keys::load_ed25519_public_key(&key, "vanity wallet search")?;
    let ed25519 = Ed25519PublicKey::from(owner);
    let pubkey_hash = public_key_hash(&PublicKey::Ed25519 { ed25519 });
    let hit = search(
        options,
        MAX_ACCOUNT_NONCE,
        |index| {
            let preimage = PubkeyAccountPreimage {
                pubkey_hash,
                nonce: index + 1,
            };
            Ok(thruput_domain_separator::sha2::pubkey_account_address(
                &preimage,
            ))
        },
        print,
    )?;
    let identity = WalletIdentity {
        key,
        owner_public_key: Base58(ed25519),
        account_nonce: Decimal(hit.index + 1),
    };
    print.detail("key", &identity.key);
    print.detail("owner public key", identity.owner_public_key);
    print.detail("account nonce", identity.account_nonce);
    emit(WALLET_COMMAND, &hit, identity, print)
}

pub(crate) fn contract(
    deployer: &str,
    artifact: &Path,
    options: &SearchOptions,
    print: &Print,
) -> Result<(), CliError> {
    let deployer = crate::codec::parse_contract_address(deployer)?;
    let kind = crate::artifacts::infer_artifact_kind(artifact)?;
    let bytes = std::fs::read(artifact)?;
    crate::contract_spec::require_deployment_spec(&bytes)?;
    let contract = crate::deploy::deployment_contract(kind, bytes);
    let hash =
        wallet_contract_hash(&contract).map_err(|error| CliError::Other(error.to_string()))?;
    let mut salt = [0; 24];
    getrandom::fill(&mut salt).map_err(|error| CliError::Other(error.to_string()))?;
    let nonce = |index: u64| {
        let mut bytes = [0; 32];
        bytes[..24].copy_from_slice(&salt);
        bytes[24..].copy_from_slice(&index.to_be_bytes());
        SHA256Hash::from(bytes)
    };
    let hit = search(
        options,
        u64::MAX,
        |index| {
            derive_deploy_address(&deployer, &nonce(index), &hash)
                .map_err(|error| CliError::Other(error.to_string()))
        },
        print,
    )?;
    let identity = ContractIdentity {
        deployer: Base58(deployer),
        contract_hash: prefixed_hex(hash),
        deployment_nonce: prefixed_hex(nonce(hit.index)),
    };
    print.detail("deployer", identity.deployer);
    print.detail("contract hash", &identity.contract_hash);
    print.detail("deployment nonce", &identity.deployment_nonce);
    emit(CONTRACT_COMMAND, &hit, identity, print)
}

fn emit<T: Serialize>(
    command: &'static str,
    hit: &Hit,
    identity: T,
    print: &Print,
) -> Result<(), CliError> {
    let report = MatchReport::new(hit, identity);
    print.detail("attempts", report.attempts);
    print.detail("elapsed (ms)", report.elapsed_ms);
    print.data_line(report.address)?;
    print.json(&CommandResult::new(command, report))
}

#[derive(Deserialize)]
struct MatchEnvelope {
    ok: bool,
    command: String,
    #[serde(rename = "warnings")]
    _warnings: Vec<serde_json::Value>,
    data: serde_json::Value,
    error: Option<serde_json::Value>,
}

fn invalid_match(path: &Path, message: impl Into<String>) -> CliError {
    CliError::InvalidVanityMatch {
        path: path.display().to_string(),
        message: message.into(),
    }
}

fn read_match<T: DeserializeOwned>(path: &Path, command: &str) -> Result<MatchReport<T>, CliError> {
    let bytes = std::fs::read(path).map_err(|error| invalid_match(path, error.to_string()))?;
    let envelope: MatchEnvelope =
        serde_json::from_slice(&bytes).map_err(|error| invalid_match(path, error.to_string()))?;
    if !envelope.ok || envelope.error.is_some() {
        return Err(invalid_match(path, "expected a successful search result"));
    }
    if envelope.command != command {
        return Err(invalid_match(path, format!("expected a {command} result")));
    }
    let version = envelope.data["schemaVersion"]
        .as_u64()
        .ok_or_else(|| invalid_match(path, "missing or invalid schemaVersion"))?;
    if version != u64::from(SCHEMA_VERSION) {
        return Err(invalid_match(
            path,
            format!("unsupported schemaVersion {version}"),
        ));
    }
    let report: MatchReport<T> = serde_json::from_value(envelope.data)
        .map_err(|error| invalid_match(path, error.to_string()))?;
    if report.attempts.0 == 0 {
        return Err(invalid_match(path, "attempts must be positive"));
    }
    Ok(report)
}

pub(crate) struct WalletMatch(MatchReport<WalletIdentity>);

impl WalletMatch {
    pub(crate) fn read(path: &Path) -> Result<Self, CliError> {
        let report: MatchReport<WalletIdentity> = read_match(path, WALLET_COMMAND)?;
        if !(1..=MAX_ACCOUNT_NONCE).contains(&report.identity.account_nonce.0) {
            return Err(invalid_match(
                path,
                "accountNonce must be between 1 and i64::MAX",
            ));
        }
        crate::keys::validate_key_name(&report.identity.key)
            .map_err(|error| invalid_match(path, error.to_string()))?;
        Ok(Self(report))
    }

    pub(crate) fn key(&self) -> &str {
        &self.0.identity.key
    }

    pub(crate) fn verify(&self, owner: [u8; 32]) -> Result<PubkeyAccount, CliError> {
        if self.0.identity.owner_public_key.0 != Ed25519PublicKey::from(owner) {
            return Err(CliError::VanityMatchMismatch {
                field: "owner public key",
            });
        }
        let account = PubkeyAccount::from_public_key_bytes(owner, self.0.identity.account_nonce.0);
        if account.address() != self.0.address.0 {
            return Err(CliError::VanityMatchMismatch {
                field: "wallet address",
            });
        }
        Ok(account)
    }
}

pub(crate) struct ContractMatch {
    address: ContractAddress,
    deployer: ContractAddress,
    contract_hash: SHA256Hash,
    deployment_nonce: SHA256Hash,
}

impl ContractMatch {
    pub(crate) fn read(path: &Path) -> Result<Self, CliError> {
        let report: MatchReport<ContractIdentity> = read_match(path, CONTRACT_COMMAND)?;
        let decode = |text: &str, field| {
            let mut bytes = [0; 32];
            if let Some(hex) = text.strip_prefix("0x")
                && hex::decode_to_slice(hex, &mut bytes).is_ok()
            {
                return Ok(SHA256Hash::from(bytes));
            }
            Err(invalid_match(
                path,
                format!("{field} must be 0x-prefixed hex for 32 bytes"),
            ))
        };
        Ok(Self {
            address: report.address.0,
            deployer: report.identity.deployer.0,
            contract_hash: decode(&report.identity.contract_hash, "contractHash")?,
            deployment_nonce: decode(&report.identity.deployment_nonce, "deploymentNonce")?,
        })
    }

    pub(crate) fn verify(
        self,
        deployer: &ContractAddress,
        contract_hash: &SHA256Hash,
    ) -> Result<(SHA256Hash, ContractAddress), CliError> {
        if deployer != &self.deployer {
            return Err(CliError::VanityMatchMismatch {
                field: "deployer address",
            });
        }
        if contract_hash != &self.contract_hash {
            return Err(CliError::VanityMatchMismatch {
                field: "contract hash",
            });
        }
        let address = derive_deploy_address(deployer, &self.deployment_nonce, contract_hash)
            .map_err(|error| CliError::Other(error.to_string()))?;
        if self.address != address {
            return Err(CliError::VanityMatchMismatch {
                field: "contract address",
            });
        }
        Ok((self.deployment_nonce, address))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::pending;
    use std::sync::Mutex;

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
    }

    #[test]
    fn patterns_use_the_case_sensitive_base58_address_and_require_both_parts() {
        let address = ContractAddress::from([9; 32]);
        let text = thruput_encoding::encode(address.as_ref());
        let (prefix, suffix) = (&text[..4], &text[text.len() - 4..]);
        assert!(
            Pattern::new(Some(prefix), Some(suffix))
                .unwrap()
                .matches(&address)
        );
        assert!(Pattern::new(None, Some(suffix)).unwrap().matches(&address));
        assert!(
            !Pattern::new(Some(prefix), Some("1111"))
                .unwrap()
                .matches(&address)
        );
        assert!(
            !Pattern::new(Some("1111"), Some(suffix))
                .unwrap()
                .matches(&address)
        );
        let mut bytes = [0; 32];
        bytes[31] = 34; // One Base58 digit, 'b', after the leading zeros.
        let address = ContractAddress::from(bytes);
        assert!(Pattern::new(None, Some("b")).unwrap().matches(&address));
        assert!(!Pattern::new(None, Some("B")).unwrap().matches(&address));
        for invalid in [
            "",
            "0",
            "O",
            "I",
            "l",
            "a b",
            "é",
            &"A".repeat(MAX_ADDRESS_LEN + 1),
        ] {
            assert!(Pattern::new(Some(invalid), None).is_err(), "{invalid:?}");
            assert!(Pattern::new(None, Some(invalid)).is_err(), "{invalid:?}");
        }
        assert!(Pattern::new(None, None).is_err());
    }

    #[test]
    fn rejects_impossible_lengths_ranges_and_overlaps() {
        for impossible in ["1".repeat(33), "z".repeat(44), "A".repeat(45)] {
            assert!(Pattern::new(Some(&impossible), None).is_err());
        }
        assert!(Pattern::new(Some(&"A".repeat(24)), Some(&"B".repeat(21))).is_err());
        assert!(Pattern::new(None, Some(&"1".repeat(44))).is_err());
        assert!(Pattern::new(None, Some(&"1".repeat(33))).is_ok());
    }

    #[test]
    fn valid_patterns_match_across_leading_zeros_and_overlaps() {
        for zeros in 0..=32 {
            let mut bytes = [255; 32];
            bytes[..zeros].fill(0);
            let address = ContractAddress::from(bytes);
            let text = thruput_encoding::encode(&bytes);
            for (prefix, suffix) in [
                (None, Some(text.as_str())),
                (Some(text.as_str()), None),
                (Some(&text[..24]), Some(&text[20..])),
                (Some(&text[..2]), Some(&text[text.len() - 2..])),
            ] {
                assert!(Pattern::new(prefix, suffix).unwrap().matches(&address));
            }
        }
    }

    #[test]
    fn parallel_exhaustion_visits_every_index_once_and_never_exceeds_the_bound() {
        let seen = Mutex::new(Vec::new());
        let result = search_parallel(
            &Pattern::new(Some("x"), None).unwrap(),
            517,
            NonZeroUsize::new(7).unwrap(),
            &|index| {
                seen.lock().unwrap().push(index);
                Ok(ContractAddress::from([0; 32]))
            },
            pending(),
            |_, _| {},
            &runtime(),
        );
        assert!(matches!(
            result,
            Err(CliError::VanitySearchExhausted { attempts: 517 })
        ));
        let mut seen = seen.into_inner().unwrap();
        seen.sort_unstable();
        assert_eq!(seen, (0..517).collect::<Vec<_>>());
    }

    #[test]
    fn first_match_stops_other_workers() {
        let hit = search_parallel(
            &Pattern::new(Some("1"), None).unwrap(),
            u64::MAX,
            NonZeroUsize::new(4).unwrap(),
            &|_| Ok(ContractAddress::from([0; 32])),
            pending(),
            |_, _| {},
            &runtime(),
        )
        .unwrap();
        assert!((1..=4).contains(&hit.attempts));
        assert_eq!(hit.address, ContractAddress::from([0; 32]));
    }

    #[test]
    fn cancellation_stops_and_joins_workers() {
        let called = AtomicU64::new(0);
        let result = search_parallel(
            &Pattern::new(Some("x"), None).unwrap(),
            u64::MAX,
            NonZeroUsize::new(4).unwrap(),
            &|_| {
                called.fetch_add(1, Ordering::Relaxed);
                Ok(ContractAddress::from([0; 32]))
            },
            async {
                while called.load(Ordering::Relaxed) == 0 {
                    tokio::task::yield_now().await;
                }
            },
            |_, _| {},
            &runtime(),
        );
        assert!(matches!(result, Err(CliError::VanitySearchCancelled)));
        assert!(called.into_inner() > 0);
    }
}
