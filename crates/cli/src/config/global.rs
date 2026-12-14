use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use toml_edit::{DocumentMut, InlineTable, Item, Table, Value, value};

use super::atomic::{ConfigFileKind, insert_preserving_decor, transact_document};
use super::dirs::config_file_path;
use super::project::{Network, ProjectProfile};
use super::read::{load_global_field, validate_http_url};
use crate::CliError;

const INITIAL_DEFAULT_PROFILE: &str = "local";
const FUTURENET_RPC_URL: &str = "https://rpc.thruput.network";
/// Network hash `getNetworkInfo` reports at [`FUTURENET_RPC_URL`]. Signing is
/// bound to this pin; a Futurenet reset that changes it needs a new release
/// or `thruput config set network-hash`.
const FUTURENET_NETWORK_HASH: &str = "DFizVugYrvktaiKivvCx2P1ApArLuyYmH6vN3HN7FcNT";
const NATIVE_TOKEN_CONTRACT_ADDRESS: &str = "11111111111111111111111111111112";

#[derive(Debug, Clone, Copy, Default, clap::ValueEnum, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum AddressFormat {
    #[default]
    Base58,
    Strkey,
}

pub(crate) fn load_address_format() -> Result<Option<AddressFormat>, CliError> {
    load_global_field("address_format")
}

pub(crate) fn save_address_format(format: Option<AddressFormat>) -> Result<bool, CliError> {
    transact_config_file(|document, _| {
        if let Some(format) = format {
            insert_preserving_decor(
                document.as_table_mut(),
                "address_format",
                value(format.as_str()),
            );
        } else {
            document.remove("address_format");
        }
        Ok(())
    })
}

impl AddressFormat {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Base58 => "base58",
            Self::Strkey => "strkey",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LocalRuntimeState {
    pub node_id: String,
    pub rpc_url: String,
    pub runtime_manifest: PathBuf,
    #[serde(default)]
    pub runtime_artifacts_dir: Option<PathBuf>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
struct ToolchainConfig {
    #[serde(default)]
    hog_devnode_version: Option<String>,
}

/// Internal representation of `config.toml`.
#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct GlobalConfigFile {
    default_key: Option<String>,
    #[serde(default)]
    pub(crate) default_profile: Option<String>,
    #[serde(default)]
    pub(crate) profile: BTreeMap<String, ProjectProfile>,
    #[serde(default)]
    pub(crate) local_runtime_state: Option<LocalRuntimeState>,
    #[serde(default)]
    toolchain: ToolchainConfig,
}

fn transact_config_file(
    mutate: impl FnOnce(&mut DocumentMut, &GlobalConfigFile) -> Result<(), CliError>,
) -> Result<bool, CliError> {
    let path = config_file_path()?;
    transact_document(
        &path,
        ConfigFileKind::Global,
        |document| {
            let config = parse_config_document(document)?;
            mutate(document, &config)
        },
        |document| parse_config_document(document).map(|_| ()),
    )
}

fn parse_config_document(document: &DocumentMut) -> Result<GlobalConfigFile, CliError> {
    toml::from_str(&document.to_string()).map_err(|error| CliError::Other(error.to_string()))
}

fn root_table<'a>(
    document: &'a mut DocumentMut,
    key: &str,
    error: &'static str,
) -> Result<&'a mut Item, CliError> {
    let item = document
        .entry(key)
        .or_insert_with(|| Item::Table(Table::new()));
    if item.as_table_like().is_none() {
        return Err(CliError::Other(error.into()));
    }
    Ok(item)
}

fn child_table<'a>(
    parent: &'a mut Item,
    key: &str,
    error: &'static str,
) -> Result<&'a mut Item, CliError> {
    let default = if parent.as_inline_table().is_some() {
        Item::Value(Value::InlineTable(InlineTable::new()))
    } else {
        Item::Table(Table::new())
    };
    let child = parent
        .as_table_like_mut()
        .ok_or_else(|| CliError::Other(error.into()))?
        .entry(key)
        .or_insert(default);
    if child.as_table_like().is_none() {
        return Err(CliError::Other(error.into()));
    }
    Ok(child)
}

/// Save the default key name to `config.toml`.
pub fn save_default_key(name: &str) -> Result<(), CliError> {
    transact_config_file(|document, _| {
        insert_preserving_decor(document.as_table_mut(), "default_key", value(name));
        Ok(())
    })?;
    Ok(())
}

/// Select the first imported key without replacing a default chosen by another process.
/// Returns whether this key is selected in the locked configuration.
pub(crate) fn save_default_key_if_unset(name: &str) -> Result<bool, CliError> {
    let mut selected = false;
    transact_config_file(|document, config| {
        selected = config
            .default_key
            .as_deref()
            .is_none_or(|current| current == name);
        if config.default_key.is_none() {
            insert_preserving_decor(document.as_table_mut(), "default_key", value(name));
        }
        Ok(())
    })?;
    Ok(selected)
}

/// Load the default key name from `config.toml`.
pub fn load_default_key() -> Result<Option<String>, CliError> {
    load_global_field("default_key")
}

/// Remove the default key selection from `config.toml`.
pub fn clear_default_key() -> Result<(), CliError> {
    transact_config_file(|document, _| {
        document.remove("default_key");
        Ok(())
    })?;
    Ok(())
}

/// Save the exact globally selected managed `hog-devnode` version.
pub fn save_toolchain_version(version: &str) -> Result<bool, CliError> {
    transact_config_file(|document, _| {
        let toolchain = root_table(document, "toolchain", "toolchain must be a table")?
            .as_table_like_mut()
            .ok_or_else(|| CliError::Other("toolchain must be a table".into()))?;
        insert_preserving_decor(toolchain, "hog_devnode_version", value(version));
        Ok(())
    })
}

/// Load the globally selected managed `hog-devnode` version.
pub fn load_toolchain_version() -> Result<Option<String>, CliError> {
    Ok(
        load_global_field::<ToolchainConfig>("toolchain")?.and_then(|config| {
            config
                .hog_devnode_version
                .filter(|version| !version.trim().is_empty())
        }),
    )
}

/// Initialize global profile defaults without overwriting existing user config.
pub fn initialize_global_profiles() -> Result<(), CliError> {
    transact_config_file(|document, config| {
        if config
            .default_profile
            .as_deref()
            .map(str::trim)
            .is_none_or(str::is_empty)
        {
            insert_preserving_decor(
                document.as_table_mut(),
                "default_profile",
                value(INITIAL_DEFAULT_PROFILE),
            );
        }

        let profiles = root_table(document, "profile", "profile must be a table")?;
        {
            let local_config = config.profile.get("local");
            let local = child_table(profiles, "local", "profile entry must be a table")?;
            if local_config.is_none_or(|profile| profile.network.is_none()) {
                insert_preserving_decor(
                    local
                        .as_table_like_mut()
                        .ok_or_else(|| CliError::Other("profile entry must be a table".into()))?,
                    "network",
                    value("local"),
                );
            }
            if local_config.is_none_or(|profile| !profile.contracts.contains_key("NATIVE_TOKEN")) {
                insert_preserving_decor(
                    child_table(local, "contracts", "contracts must be a table")?
                        .as_table_like_mut()
                        .ok_or_else(|| CliError::Other("contracts must be a table".into()))?,
                    "NATIVE_TOKEN",
                    value(NATIVE_TOKEN_CONTRACT_ADDRESS),
                );
            }
        }
        for name in ["futurenet", "devnet"] {
            // Keep repairing existing legacy profiles without creating one on fresh setup.
            if name == "devnet" && !config.profile.contains_key(name) {
                continue;
            }
            let hosted_config = config.profile.get(name);
            if hosted_config.is_some_and(|profile| {
                matches!(profile.network, Some(Network::Local | Network::Mainnet))
            }) {
                continue;
            }
            let hosted = child_table(profiles, name, "profile entry must be a table")?;
            let hosted_table = hosted
                .as_table_like_mut()
                .ok_or_else(|| CliError::Other("profile entry must be a table".into()))?;
            if hosted_config.is_none_or(|profile| profile.network.is_none()) {
                insert_preserving_decor(hosted_table, "network", value(name));
            }
            if hosted_config.is_none_or(|profile| profile.rpc_url.is_none()) {
                insert_preserving_decor(hosted_table, "rpc_url", value(FUTURENET_RPC_URL));
            }
            // Pin the built-in network only while the profile still points at
            // it; a profile repointed at another endpoint pins its own hash.
            let built_in_rpc = hosted_config
                .and_then(|profile| profile.rpc_url.as_deref())
                .is_none_or(|url| url.trim_end_matches('/') == FUTURENET_RPC_URL);
            if built_in_rpc && hosted_config.is_none_or(|profile| profile.network_hash.is_none()) {
                insert_preserving_decor(
                    hosted_table,
                    "network_hash",
                    value(FUTURENET_NETWORK_HASH),
                );
            }
            if hosted_config.is_none_or(|profile| !profile.contracts.contains_key("NATIVE_TOKEN")) {
                insert_preserving_decor(
                    child_table(hosted, "contracts", "contracts must be a table")?
                        .as_table_like_mut()
                        .ok_or_else(|| CliError::Other("contracts must be a table".into()))?,
                    "NATIVE_TOKEN",
                    value(NATIVE_TOKEN_CONTRACT_ADDRESS),
                );
            }
        }
        Ok(())
    })?;
    Ok(())
}

pub fn save_local_runtime_state(state: &LocalRuntimeState) -> Result<PathBuf, CliError> {
    validate_local_runtime_state(state)?;
    let runtime_manifest = state
        .runtime_manifest
        .to_str()
        .ok_or_else(|| CliError::Other("runtime_manifest must be valid UTF-8".into()))?;
    let runtime_artifacts_dir = state
        .runtime_artifacts_dir
        .as_deref()
        .map(|path| {
            path.to_str()
                .ok_or_else(|| CliError::Other("runtime_artifacts_dir must be valid UTF-8".into()))
        })
        .transpose()?;
    let path = config_file_path()?;
    transact_config_file(|document, _| {
        let runtime = root_table(
            document,
            "local_runtime_state",
            "local_runtime_state must be a table",
        )?
        .as_table_like_mut()
        .ok_or_else(|| CliError::Other("local_runtime_state must be a table".into()))?;
        insert_preserving_decor(runtime, "node_id", value(state.node_id.as_str()));
        insert_preserving_decor(runtime, "rpc_url", value(state.rpc_url.as_str()));
        insert_preserving_decor(runtime, "runtime_manifest", value(runtime_manifest));
        if let Some(artifacts_dir) = runtime_artifacts_dir {
            insert_preserving_decor(runtime, "runtime_artifacts_dir", value(artifacts_dir));
        } else {
            runtime.remove("runtime_artifacts_dir");
        }
        Ok(())
    })?;
    Ok(path)
}

pub fn clear_local_runtime_state_if_matches(
    state: &LocalRuntimeState,
) -> Result<PathBuf, CliError> {
    let path = config_file_path()?;
    transact_config_file(|document, config| {
        if config.local_runtime_state.as_ref() == Some(state) {
            document.remove("local_runtime_state");
        }
        Ok(())
    })?;
    Ok(path)
}

pub(super) fn validate_local_runtime_state(state: &LocalRuntimeState) -> Result<(), CliError> {
    validate_http_url(&state.rpc_url)
        .map_err(|message| CliError::Other(format!("rpc_url {message}")))?;
    if state.node_id.trim().is_empty() {
        return Err(CliError::Other("node_id cannot be empty".into()));
    }
    if !state.runtime_manifest.is_absolute() {
        return Err(CliError::Other(
            "runtime_manifest written by thruput node must be absolute".into(),
        ));
    }
    if state
        .runtime_artifacts_dir
        .as_deref()
        .is_some_and(|path| !path.is_absolute())
    {
        return Err(CliError::Other(
            "runtime_artifacts_dir written by thruput node must be absolute".into(),
        ));
    }
    Ok(())
}
