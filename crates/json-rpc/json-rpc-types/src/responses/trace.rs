//! Execution trace of one simulated invocation.
//!
//! Only a local development node returns a trace; production nodes never do.
//! The executor's `InvocationFrameTrace` nests each child frame inside the
//! `invoke` system call that created it. This projection lists the frames in
//! call order instead, linked by index, so the JSON depth stays constant for
//! any call depth. Values use the same encodings as the rest of the API:
//! base58 identifiers, `0x` hex bytes and decimal-string wide integers.
//! Composite storage values without a JSON projection carry their XDR bytes.

use thruput_trace as trace;
use thruput_xdr::{
    auth_claim::AuthClaim as XdrAuthClaim,
    storage_item::{FlaggedStorageDelta, StorageDelta},
    transaction::InvocationFrameOutput,
    types::{StorageKey, int128_xdr, uint128_xdr},
};

use super::{
    ConflictCode, ConflictDiagnostic, Deserialize, Deserializer, InvocationOutput, JsonSchema,
    ResponseData, Serialize, UnknownVariant, Value,
    fields::{height_schema, hex_schema, i32_schema, read_height, read_hex, u32_schema},
};
use crate::{
    BlockHeight, ContractAddress, PublicKeyHash, SHA256Hash,
    base58::Base58,
    decimal::Decimal,
    hex::{HexBytes, HexDisplay},
};

/// Bytes as a `0x`-prefixed lowercase hex string, like the API's other
/// opaque byte fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceHex(pub Vec<u8>);

impl Serialize for TraceHex {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&HexDisplay(&self.0))
    }
}

impl<'de> Deserialize<'de> for TraceHex {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        read_hex(deserializer).map(|bytes| Self(bytes.0))
    }
}

impl JsonSchema for TraceHex {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "TraceHex".into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        hex_schema(generator)
    }
}

impl ResponseData for TraceHex {
    fn is_supported(&self) -> bool {
        true
    }
}

/// Exactly `N` bytes as a `0x`-prefixed lowercase hex string: entrypoints,
/// storage keys, topics and other fixed-width values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixedHex<const N: usize>(pub [u8; N]);

impl<const N: usize> Serialize for FixedHex<N> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&HexDisplay(&self.0))
    }
}

impl<'de, const N: usize> Deserialize<'de> for FixedHex<N> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let bytes = read_hex(deserializer)?;
        <[u8; N]>::try_from(bytes.0)
            .map(Self)
            .map_err(|bytes| serde::de::Error::invalid_length(bytes.len(), &"a fixed byte width"))
    }
}

impl<const N: usize> JsonSchema for FixedHex<N> {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        format!("FixedHex{N}").into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let mut schema = hex_schema(generator);
        let length = 2 + 2 * N;
        schema.insert("minLength".into(), length.into());
        schema.insert("maxLength".into(), length.into());
        schema
    }
}

impl<const N: usize> ResponseData for FixedHex<N> {
    fn is_supported(&self) -> bool {
        true
    }
}

fn optional_u32_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({"anyOf": [u32_schema(generator), {"type": "null"}]})
}

fn optional_i32_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({"anyOf": [i32_schema(generator), {"type": "null"}]})
}

/// Deepest frame nesting a trace may have, counted in invocations below the
/// simulated one. Projection recurses once per level, as the XDR decoder
/// before it already has, so this bounds stack use. A chain caps nesting with
/// `kConfigParamMaxCrossInvokeDepth`, which the protocol leaves unbounded;
/// hog-devnode states 16, and this allows four times that.
pub const MAX_TRACE_DEPTH: u32 = 64;

/// Why a backend trace cannot be projected.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum TraceProjectionError {
    /// A frame ended with a status this release does not know.
    #[error("unsupported invocation frame status")]
    UnsupportedStatus,
    /// The frame count does not fit a 32-bit index.
    #[error("trace has too many frames")]
    TooManyFrames,
    /// Frames nest deeper than [`MAX_TRACE_DEPTH`].
    #[error("trace frames nest deeper than {MAX_TRACE_DEPTH}")]
    TooDeep,
}

response_object! {
/// Call tree of one simulated invocation, from a local development node.
///
/// `frames` lists every invocation frame in call order. Frame 0 is the
/// simulated invocation; every other frame names its caller in `parent`, and
/// the caller's `invoke` system call names it in `outputs.childFrame`.
SimulationTrace {
    frames: Vec<TraceFrame>,
}
}

response_object! {
/// One contract invocation and everything it did.
TraceFrame {
    /// Index of the calling frame, or null for the simulated invocation.
    #[schemars(schema_with = "optional_u32_schema")] parent: Option<u32>,
    /// Number of calling frames above this one; 0 for the simulated invocation.
    #[schemars(schema_with = "u32_schema")] depth: u32,
    address: ContractAddress,
    /// 8-byte entrypoint identifier.
    entrypoint: FixedHex<8>,
    calldata: TraceHex,
    gas_limit: Decimal<u64>,
    /// How the frame ended.
    status: InvocationOutput,
    /// System calls in the order the frame made them.
    syscalls: Vec<SyscallTrace>,
    /// Storage writes the frame held when it ended. A frame that faults or
    /// aborts still reports them, but they are not applied to its caller.
    storage_writes: Vec<StorageWrite>,
    /// Two-phase-commit conflicts reported for this frame; usually empty.
    commit_conflicts: Vec<ConflictDiagnostic>,
}
}

response_object! {
/// One system call with its gas and outcome.
SyscallTrace {
    gas_remaining_at_start: Decimal<u64>,
    gas_remaining_at_end: Decimal<u64>,
    /// Host function error code. 0 means control returned to the contract;
    /// any other value ended the frame.
    #[schemars(schema_with = "i32_schema")] host_error_code: i32,
    /// Code returned to the contract when `hostErrorCode` is 0, else null.
    #[schemars(schema_with = "optional_i32_schema")] return_code: Option<i32>,
    call: SyscallCall,
}
}

response_object! {
/// A system call input or output without fields.
NoFields {}
}

macro_rules! trace_objects {
    ($($(#[$meta:meta])* $name:ident { $($(#[$attr:meta])* $field:ident: $ty:ty),* $(,)? })*) => {
        $(response_object! { $(#[$meta])* $name { $($(#[$attr])* $field: $ty),* } })*
    };
}

trace_objects! {
    Sha256Inputs { input: TraceHex }
    Sha256Outputs { hash: SHA256Hash }
    GetMsgSenderOutputs { sender: ContractAddress }
    GetCalldataLenOutputs { #[schemars(schema_with = "u32_schema")] len: u32, #[schemars(schema_with = "u32_schema")] auth_token_count: u32 }
    GetCalldataOutputs { calldata: TraceHex, #[schemars(schema_with = "u32_schema")] auth_token_count: u32 }
    ConsoleLogInputs { buffer: TraceHex }
    /// The `invoke` request. The child frame records the invocation it made.
    InvokeInputs {
        address: ContractAddress,
        calldata: TraceHex,
        owned_auth_token_ids: TraceHex,
        entrypoint_id: Decimal<u64>,
        gas_limit: Decimal<u64>,
        #[schemars(schema_with = "u32_schema")] flags: u32,
        #[schemars(schema_with = "u32_schema")] reserved: u32,
    }
    InvokeOutputs {
        /// Index of the frame this call created, or null if none was traced.
        #[schemars(schema_with = "optional_u32_schema")] child_frame: Option<u32>,
    }
    ReturnInputs { buffer: TraceHex, revert_frame: bool }
    GetReturnedBufferOutputs {
        buffer: TraceHex,
        #[schemars(schema_with = "u32_schema")] returned_auth_token_start: u32,
        #[schemars(schema_with = "u32_schema")] returned_auth_token_count: u32,
    }
    GetDeployAddressInputs {
        caller_address: Option<ContractAddress>,
        nonce: SHA256Hash,
        contract_hash: SHA256Hash,
    }
    GetDeployAddressOutputs { to_be_deployed: ContractAddress }
    DeployContractInputs { nonce: SHA256Hash, contract_hash: SHA256Hash }
    DeployContractOutputs { deployed_address: ContractAddress }
    GetSourceTransactionHashOutputs { source_transaction_hash: SHA256Hash }
    VerifySignatureInputs {
        #[schemars(schema_with = "i32_schema")] scheme: i32,
        signature: TraceHex,
        public_key: TraceHex,
        message: TraceHex,
    }
    /// A contract-data storage key.
    StorageKeyInputs { key: FixedHex<32> }
    BytestringGetLenOutputs { #[schemars(schema_with = "u32_schema")] length: u32 }
    BytestringOutputs { bytestring: TraceHex }
    BytestringSetInputs { key: FixedHex<32>, bytestring: TraceHex }
    NonnegativeIntGetInputs { key: FixedHex<32>, force_load: bool }
    NonnegativeIntGetOutputs { current_set: Option<Decimal<i128>>, current_add: Decimal<i128> }
    NonnegativeIntSetAddInputs {
        key: FixedHex<32>,
        set_value: Option<Decimal<i128>>,
        add_value: Decimal<i128>,
    }
    AddressOutputs { address: ContractAddress }
    QueueEntryInputs { key: FixedHex<32>, queue_entry: TraceHex }
    RetrocausalQueueConsumeInputs { key: FixedHex<32>, peek: bool }
    QueueEntryOutputs { queue_entry: TraceHex }
    GetTransactionStatisticsInputs { #[schemars(schema_with = "i32_schema")] statistic: i32 }
    GetTransactionStatisticsOutputs { result: Decimal<u64> }
    #[expect(clippy::struct_field_names, reason = "the protocol's syscall argument names")]
    ChangePublicKeyRegistrationInputs {
        #[schemars(schema_with = "u32_schema")] key_index: u32,
        #[schemars(schema_with = "optional_i32_schema")] key_scheme: Option<i32>,
        key_bytes: TraceHex,
        #[schemars(schema_with = "optional_u32_schema")] key_weight: Option<u32>,
    }
    LogEventInputs {
        topic0: Option<FixedHex<32>>,
        topic1: Option<FixedHex<32>>,
        topic2: Option<FixedHex<32>>,
        data: TraceHex,
    }
    GetAuthClaimOutputs { auth_claim: TraceAuthClaim }
    Sha256UpdateInputs { #[schemars(schema_with = "u32_schema")] index: u32, buffer: TraceHex, reset: bool }
    Sha256IndexInputs { #[schemars(schema_with = "u32_schema")] index: u32 }
    WriteAddressRequiredWeightInputs { #[schemars(schema_with = "u32_schema")] required_weight: u32 }
    GetBlockHeightOutputs {
        #[serde(serialize_with = "crate::decimal::serialize", deserialize_with = "read_height")]
        #[schemars(schema_with = "height_schema")]
        result: BlockHeight,
    }
    LengthOutputs { #[schemars(schema_with = "u32_schema")] len: u32 }
    MintAuthTokenInputs {
        #[serde(serialize_with = "crate::decimal::serialize", deserialize_with = "read_height")]
        #[schemars(schema_with = "height_schema")]
        expiry_height: BlockHeight,
        serialized_auth_token: TraceHex,
    }
    MintAuthTokenOutputs { #[schemars(schema_with = "u32_schema")] token_id: u32 }
    ConsumeAuthTokenInputs { #[schemars(schema_with = "u32_schema")] token_id: u32 }
    ConsumeAuthTokenOutputs {
        payload: TraceHex,
        token_minter: ContractAddress,
        #[schemars(schema_with = "u32_schema")] auth_payload_written_len: u32,
        #[schemars(schema_with = "u32_schema")] unwrapped_token_id_start: u32,
        #[schemars(schema_with = "u32_schema")] unwrapped_token_id_count: u32,
    }
    Sha256CopyInputs { #[schemars(schema_with = "u32_schema")] src_index: u32, #[schemars(schema_with = "u32_schema")] dst_index: u32 }
    GetNetworkHashOutputs { network_hash: SHA256Hash }
    GetBlockTimepointOutputs { block_timepoint: Decimal<crate::TimePoint> }
    StorageFlagsInputs { key: FixedHex<32>, #[schemars(schema_with = "u32_schema")] flags: u32 }
    StorageFlagsOutputs { #[schemars(schema_with = "u32_schema")] flags: u32 }
    Ristretto255MsmInputs { terms: TraceHex }
    Ristretto255MsmOutputs { point: FixedHex<32> }
    /// A 256-bit unsigned integer as 32 little-endian bytes.
    U256SqrtInputs { value: FixedHex<32> }
    U256SqrtOutputs { root: Decimal<u128> }
    U256MulDivRemInputs { a: FixedHex<32>, b: FixedHex<32>, divisor: FixedHex<32> }
    U256MulDivRemOutputs { quotient_lo: FixedHex<32>, quotient_hi: FixedHex<32>, remainder: FixedHex<32> }
    U128MulDivRemInputs { a: Decimal<u128>, b: Decimal<u128>, divisor: Decimal<u128> }
    U128MulDivRemOutputs {
        quotient_lo: Decimal<u128>,
        quotient_hi: Decimal<u128>,
        remainder: Decimal<u128>,
    }
    GetContractHashInputs { address: Option<ContractAddress> }
    GetContractHashOutputs { contract_hash: SHA256Hash }
    OutboundQueueInsertInputs { message_id: FixedHex<32> }
}

response_enum! {
/// A system call's inputs and the outputs the executor recorded. `outputs` is
/// null when it recorded none: a call that did not complete, and often one
/// without outputs, such as `logEvent`. Read completion from the status codes.
/// `other` is a system call this release cannot describe; only its number is
/// kept.
SyscallCall, "syscall" {
    Sha256("sha256", true) { inputs: Sha256Inputs, outputs: Option<Sha256Outputs> },
    GetMsgSender("getMsgSender", true) { inputs: NoFields, outputs: Option<GetMsgSenderOutputs> },
    GetCalldataLen("getCalldataLen", true) { inputs: NoFields, outputs: Option<GetCalldataLenOutputs> },
    GetCalldata("getCalldata", true) { inputs: NoFields, outputs: Option<GetCalldataOutputs> },
    ConsoleLog("consoleLog", true) { inputs: ConsoleLogInputs, outputs: Option<NoFields> },
    Invoke("invoke", true) { inputs: InvokeInputs, outputs: Option<InvokeOutputs> },
    Return("return", true) { inputs: ReturnInputs, outputs: Option<NoFields> },
    GetReturnedBuffer("getReturnedBuffer", true) { inputs: NoFields, outputs: Option<GetReturnedBufferOutputs> },
    Exit("exit", true) { inputs: NoFields, outputs: Option<NoFields> },
    GetDeployAddress("getDeployAddress", true) { inputs: GetDeployAddressInputs, outputs: Option<GetDeployAddressOutputs> },
    DeployContract("deployContract", true) { inputs: DeployContractInputs, outputs: Option<DeployContractOutputs> },
    GetSourceTransactionHash("getSourceTransactionHash", true) { inputs: NoFields, outputs: Option<GetSourceTransactionHashOutputs> },
    VerifySignature("verifySignature", true) { inputs: VerifySignatureInputs, outputs: Option<NoFields> },
    BytestringGetLen("bytestringGetLen", true) { inputs: StorageKeyInputs, outputs: Option<BytestringGetLenOutputs> },
    BytestringGet("bytestringGet", true) { inputs: StorageKeyInputs, outputs: Option<BytestringOutputs> },
    BytestringSet("bytestringSet", true) { inputs: BytestringSetInputs, outputs: Option<NoFields> },
    NonnegativeIntGet("nonnegativeIntGet", true) { inputs: NonnegativeIntGetInputs, outputs: Option<NonnegativeIntGetOutputs> },
    NonnegativeIntSetAdd("nonnegativeIntSetAdd", true) { inputs: NonnegativeIntSetAddInputs, outputs: Option<NoFields> },
    DeleteObject("deleteObject", true) { inputs: StorageKeyInputs, outputs: Option<NoFields> },
    GetCurrentAddress("getCurrentAddress", true) { inputs: NoFields, outputs: Option<AddressOutputs> },
    RetrocausalQueueInsert("retrocausalQueueInsert", true) { inputs: QueueEntryInputs, outputs: Option<NoFields> },
    RetrocausalQueueConsume("retrocausalQueueConsume", true) { inputs: RetrocausalQueueConsumeInputs, outputs: Option<QueueEntryOutputs> },
    GetTransactionStatistics("getTransactionStatistics", true) { inputs: GetTransactionStatisticsInputs, outputs: Option<GetTransactionStatisticsOutputs> },
    ChangePublicKeyRegistration("changePublicKeyRegistration", true) { inputs: ChangePublicKeyRegistrationInputs, outputs: Option<NoFields> },
    LogEvent("logEvent", true) { inputs: LogEventInputs, outputs: Option<NoFields> },
    GetAuthClaim("getAuthClaim", true) { inputs: NoFields, outputs: Option<GetAuthClaimOutputs> },
    Sha256Update("sha256Update", true) { inputs: Sha256UpdateInputs, outputs: Option<NoFields> },
    Sha256Finalize("sha256Finalize", true) { inputs: Sha256IndexInputs, outputs: Option<Sha256Outputs> },
    WriteAddressRequiredWeight("writeAddressRequiredWeight", true) { inputs: WriteAddressRequiredWeightInputs, outputs: Option<NoFields> },
    GetBlockHeight("getBlockHeight", true) { inputs: NoFields, outputs: Option<GetBlockHeightOutputs> },
    RetrocausalQueuePeekLen("retrocausalQueuePeekLen", true) { inputs: StorageKeyInputs, outputs: Option<LengthOutputs> },
    MintAuthToken("mintAuthToken", true) { inputs: MintAuthTokenInputs, outputs: Option<MintAuthTokenOutputs> },
    ConsumeAuthToken("consumeAuthToken", true) { inputs: ConsumeAuthTokenInputs, outputs: Option<ConsumeAuthTokenOutputs> },
    Sha256Copy("sha256Copy", true) { inputs: Sha256CopyInputs, outputs: Option<NoFields> },
    GetNetworkHash("getNetworkHash", true) { inputs: NoFields, outputs: Option<GetNetworkHashOutputs> },
    GetBlockTimepoint("getBlockTimepoint", true) { inputs: NoFields, outputs: Option<GetBlockTimepointOutputs> },
    SetStorageFlags("setStorageFlags", true) { inputs: StorageFlagsInputs, outputs: Option<NoFields> },
    GetStorageFlags("getStorageFlags", true) { inputs: StorageKeyInputs, outputs: Option<StorageFlagsOutputs> },
    ClearStorageFlags("clearStorageFlags", true) { inputs: StorageKeyInputs, outputs: Option<NoFields> },
    Ristretto255Msm("ristretto255Msm", true) { inputs: Ristretto255MsmInputs, outputs: Option<Ristretto255MsmOutputs> },
    U256Sqrt("u256Sqrt", true) { inputs: U256SqrtInputs, outputs: Option<U256SqrtOutputs> },
    U256MulDivRem("u256MulDivRem", true) { inputs: U256MulDivRemInputs, outputs: Option<U256MulDivRemOutputs> },
    U128MulDivRem("u128MulDivRem", true) { inputs: U128MulDivRemInputs, outputs: Option<U128MulDivRemOutputs> },
    GetContractHash("getContractHash", true) { inputs: GetContractHashInputs, outputs: Option<GetContractHashOutputs> },
    OutboundQueueInsert("outboundQueueInsert", true) { inputs: OutboundQueueInsertInputs, outputs: Option<NoFields> },
    Other("other", true) { #[schemars(schema_with = "u32_schema")] number: u32 },
}
}

response_enum! {
/// The authorization claim a contract read. `other` carries a claim kind this
/// release cannot describe as XDR `AuthClaim` bytes.
TraceAuthClaim, "kind" {
    SourceAddress("sourceAddress", true) { #[schemars(schema_with = "u32_schema")] allowed_keys: u32, #[schemars(schema_with = "u32_schema")] required_weight: u32 },
    PubkeySignature("pubkeySignature", true) {
        pubkey_hash: PublicKeyHash,
        account_nonce: Decimal<u64>,
    },
    Other("other", true) { xdr: TraceHex },
}
}

response_object! {
/// One storage write held by a frame.
StorageWrite {
    address: ContractAddress,
    key: TraceStorageKey,
    /// Storage delta flag bits.
    #[schemars(schema_with = "u32_schema")] flags: u32,
    delta: TraceStorageDelta,
}
}

response_enum! {
/// The storage slot a write targets. `other` carries a key kind this release
/// cannot describe as XDR `StorageKey` bytes.
TraceStorageKey, "kind" {
    ContractData("contractData", true) { key: FixedHex<32> },
    FreeNativeTokenBalance("freeNativeTokenBalance", true) {},
    AuthData("authData", true) {},
    Metadata("metadata", true) {},
    ReplayCache("replayCache", true) {},
    OutboundQueue("outboundQueue", true) {},
    Other("other", true) { xdr: TraceHex },
}
}

response_enum! {
/// The change a storage write makes. `retrocausalQueue` and `authDataChange`
/// carry XDR `RetrocausalQueueDelta` and `AuthDataChangeArgs` bytes; `other`
/// carries a delta kind this release cannot describe as XDR `StorageDelta`
/// bytes.
TraceStorageDelta, "kind" {
    BytestringSet("bytestringSet", true) { value: TraceHex },
    NonnegativeIntSetAdd("nonnegativeIntSetAdd", true) {
        set_value: Decimal<i128>,
        add_value: Decimal<i128>,
    },
    NonnegativeIntAdd("nonnegativeIntAdd", true) { add_value: Decimal<i128> },
    Delete("delete", true) {},
    RetrocausalQueue("retrocausalQueue", true) { xdr: TraceHex },
    AuthDataChange("authDataChange", true) { xdr: TraceHex },
    DeployContract("deployContract", true) {
        contract_hash: SHA256Hash,
        #[schemars(schema_with = "u32_schema")] contract_size: u32,
        #[schemars(schema_with = "i32_schema")] contract_type: i32,
    },
    ConsumeUniquifier("consumeUniquifier", true) {
        #[serde(serialize_with = "crate::decimal::serialize", deserialize_with = "read_height")]
        #[schemars(schema_with = "height_schema")]
        expiry_height: BlockHeight,
        nonce: Decimal<u64>,
    },
    Other("other", true) { xdr: TraceHex },
}
}

impl TryFrom<&trace::InvocationFrameTrace> for SimulationTrace {
    type Error = TraceProjectionError;

    fn try_from(root: &trace::InvocationFrameTrace) -> Result<Self, Self::Error> {
        let mut frames = Vec::new();
        push_frame(root, None, 0, &mut frames)?;
        Ok(Self { frames })
    }
}

/// Append `frame` and, after it, its descendants in call order.
fn push_frame(
    frame: &trace::InvocationFrameTrace,
    parent: Option<u32>,
    depth: u32,
    frames: &mut Vec<TraceFrame>,
) -> Result<u32, TraceProjectionError> {
    if depth > MAX_TRACE_DEPTH {
        return Err(TraceProjectionError::TooDeep);
    }
    let index = u32::try_from(frames.len()).map_err(|_| TraceProjectionError::TooManyFrames)?;
    let invocation = &frame.invocation;
    frames.push(TraceFrame {
        parent,
        depth,
        address: Base58(invocation.invoked_address),
        entrypoint: fixed(invocation.entrypoint),
        calldata: bytes(&invocation.calldata),
        gas_limit: Decimal(invocation.gas_limit),
        status: status(&frame.status)?,
        syscalls: Vec::new(),
        storage_writes: frame.storage_writes.0.iter().map(storage_write).collect(),
        commit_conflicts: conflicts(&frame.commit_conflict),
    });
    let syscalls = frame
        .system_calls
        .0
        .iter()
        .map(|syscall| syscall_trace(syscall, index, depth, frames))
        .collect::<Result<Vec<_>, _>>()?;
    frames[index as usize].syscalls = syscalls;
    Ok(index)
}

fn status(value: &InvocationFrameOutput) -> Result<InvocationOutput, TraceProjectionError> {
    Ok(match value {
        InvocationFrameOutput::Return { return_buffer } => InvocationOutput::Return {
            return_data: HexBytes(return_buffer.0.clone()),
        },
        InvocationFrameOutput::Abort { abort_buffer } => InvocationOutput::Abort {
            abort_data: HexBytes(abort_buffer.0.clone()),
        },
        InvocationFrameOutput::Fault => InvocationOutput::Fault {},
        _ => return Err(TraceProjectionError::UnsupportedStatus),
    })
}

fn conflicts(value: &trace::DbConflictResult) -> Vec<ConflictDiagnostic> {
    match value {
        trace::DbConflictResult::kDbDiagnosticFirst { first } => vec![conflict(first)],
        trace::DbConflictResult::kDbDiagnosticAll { conflicts } => {
            conflicts.0.iter().map(conflict).collect()
        }
        _ => Vec::new(),
    }
}

fn conflict(value: &trace::DbConflictDiagnostic) -> ConflictDiagnostic {
    use trace::DbConflictCode as Code;
    ConflictDiagnostic {
        address: Base58(value.addrkey.address),
        key: HexBytes(xdr(&value.addrkey.key).0),
        code: match value.code {
            Code::ExclusiveLockDenied => ConflictCode::ExclusiveLock,
            Code::TypeMismatch => ConflictCode::TypeMismatch,
            Code::ValueMismatch => ConflictCode::ValueMismatch,
            Code::BoundsExceeded => ConflictCode::BoundsExceeded,
            Code::Overflow => ConflictCode::Overflow,
            Code::ReplayProtection => ConflictCode::ReplayProtection,
            Code::QueueConsumer => ConflictCode::QueueConsumer,
            Code::CapacityExceeded => ConflictCode::CapacityExceeded,
            Code::InsufficientFunds => ConflictCode::InsufficientFunds,
            _ => ConflictCode::Other,
        },
    }
}

fn syscall_trace(
    syscall: &trace::SyscallTrace,
    frame: u32,
    depth: u32,
    frames: &mut Vec<TraceFrame>,
) -> Result<SyscallTrace, TraceProjectionError> {
    let (host_error_code, return_code) = match &syscall.status {
        trace::HostFunctionStatusXdr::NoneOrRecoverable {
            syscall_return_code,
        } => (
            trace::ffi_enums::HostFnErrorCode::NoneOrRecoverable.0,
            Some(syscall_return_code.0),
        ),
        other => (other.error().0, None),
    };
    Ok(SyscallTrace {
        gas_remaining_at_start: Decimal(syscall.gas_remaining_at_start),
        gas_remaining_at_end: Decimal(syscall.gas_remaining_at_end),
        host_error_code,
        return_code,
        call: call(&syscall.body, frame, depth, frames)?,
    })
}

fn fixed<const N: usize>(value: impl AsRef<[u8]>) -> FixedHex<N> {
    FixedHex(
        value
            .as_ref()
            .try_into()
            .expect("bug: generated fixed-width XDR value has its declared width"),
    )
}

fn bytes<const MAX: u32>(value: &xdr_common::BytesM<MAX>) -> TraceHex {
    TraceHex(value.0.clone())
}

fn xdr<T: xdrs::WriteXDR>(value: &T) -> TraceHex {
    TraceHex(xdrs::txs::encode(value).expect("bug: generated XDR value should encode"))
}

fn i128_value(value: &int128_xdr) -> Decimal<i128> {
    Decimal(i128::from(value.clone()))
}

fn u128_value(value: &uint128_xdr) -> Decimal<u128> {
    Decimal(u128::from(value.clone()))
}

/// Project one system call. Each arm maps the inputs, then the outputs of a
/// call that completed.
macro_rules! traced {
    ($trace:expr, $variant:ident, |$i:ident| $inputs:expr, |$o:ident| $outputs:expr) => {{
        let $i = &$trace.inputs;
        SyscallCall::$variant {
            inputs: $inputs,
            outputs: $trace.outputs.as_ref().map(|$o| $outputs),
        }
    }};
}

#[allow(clippy::too_many_lines)] // One arm per system call.
fn call(
    body: &trace::SyscallTraceBody,
    frame: u32,
    depth: u32,
    frames: &mut Vec<TraceFrame>,
) -> Result<SyscallCall, TraceProjectionError> {
    use trace::SyscallTraceBody as Body;
    Ok(match body {
        Body::kSHA256 { sha256: t } => traced!(
            t,
            Sha256,
            |i| Sha256Inputs {
                input: bytes(&i.input)
            },
            |o| Sha256Outputs {
                hash: Base58(o.hash)
            }
        ),
        Body::kGetMsgSender { get_msg_sender: t } => {
            traced!(t, GetMsgSender, |_i| NoFields {}, |o| GetMsgSenderOutputs {
                sender: Base58(o.sender)
            })
        }
        Body::kGetCalldataLen {
            get_calldata_len: t,
        } => traced!(t, GetCalldataLen, |_i| NoFields {}, |o| {
            GetCalldataLenOutputs {
                len: o.len,
                auth_token_count: o.auth_token_count,
            }
        }),
        Body::kGetCalldata { get_calldata: t } => {
            traced!(t, GetCalldata, |_i| NoFields {}, |o| GetCalldataOutputs {
                calldata: bytes(&o.calldata),
                auth_token_count: o.auth_token_count,
            })
        }
        Body::kConsoleLog { console_log: t } => traced!(
            t,
            ConsoleLog,
            |i| ConsoleLogInputs {
                buffer: bytes(&i.buffer)
            },
            |_o| NoFields {}
        ),
        Body::kInvoke { invoke: t } => {
            let i = &t.inputs;
            let outputs = match &t.outputs {
                Some(outputs) => Some(InvokeOutputs {
                    child_frame: outputs
                        .child_trace
                        .as_ref()
                        .map(|child| push_frame(child, Some(frame), depth + 1, frames))
                        .transpose()?,
                }),
                None => None,
            };
            SyscallCall::Invoke {
                inputs: InvokeInputs {
                    address: Base58(i.address),
                    calldata: bytes(&i.calldata),
                    owned_auth_token_ids: bytes(&i.owned_auth_token_ids_list),
                    entrypoint_id: Decimal(i.inputs.entrypoint_id),
                    gas_limit: Decimal(i.inputs.gas_limit),
                    flags: i.inputs.flags,
                    reserved: i.inputs.reserved,
                },
                outputs,
            }
        }
        Body::kReturn { return_trace: t } => traced!(
            t,
            Return,
            |i| ReturnInputs {
                buffer: bytes(&i.buffer),
                revert_frame: i.revert_frame,
            },
            |_o| NoFields {}
        ),
        Body::kGetReturnedBuffer {
            get_returned_buffer: t,
        } => traced!(t, GetReturnedBuffer, |_i| NoFields {}, |o| {
            GetReturnedBufferOutputs {
                buffer: bytes(&o.buffer),
                returned_auth_token_start: o.returned_auth_token_start,
                returned_auth_token_count: o.returned_auth_token_count,
            }
        }),
        Body::kExit { exit_trace: t } => traced!(t, Exit, |_i| NoFields {}, |_o| NoFields {}),
        Body::kGetDeployAddress {
            get_deploy_address: t,
        } => traced!(
            t,
            GetDeployAddress,
            |i| GetDeployAddressInputs {
                caller_address: i.caller_address.map(Base58),
                nonce: Base58(i.nonce),
                contract_hash: Base58(i.contract_hash),
            },
            |o| GetDeployAddressOutputs {
                to_be_deployed: Base58(o.to_be_deployed),
            }
        ),
        Body::kDeployContract { deploy_contract: t } => traced!(
            t,
            DeployContract,
            |i| DeployContractInputs {
                nonce: Base58(i.nonce),
                contract_hash: Base58(i.contract_hash),
            },
            |o| DeployContractOutputs {
                deployed_address: Base58(o.deployed_address),
            }
        ),
        Body::kGetSourceTransactionHash {
            get_source_transaction_hash: t,
        } => traced!(t, GetSourceTransactionHash, |_i| NoFields {}, |o| {
            GetSourceTransactionHashOutputs {
                source_transaction_hash: Base58(o.source_tx_hash),
            }
        }),
        Body::kVerifySignature {
            verify_signature: t,
        } => traced!(
            t,
            VerifySignature,
            |i| VerifySignatureInputs {
                scheme: i.scheme,
                signature: bytes(&i.signature),
                public_key: bytes(&i.public_key),
                message: bytes(&i.message),
            },
            |_o| NoFields {}
        ),
        Body::kBytestringGetLen {
            bytestring_get_len: t,
        } => traced!(
            t,
            BytestringGetLen,
            |i| StorageKeyInputs { key: fixed(i.key) },
            |o| BytestringGetLenOutputs { length: o.length }
        ),
        Body::kBytestringGet { bytestring_get: t } => traced!(
            t,
            BytestringGet,
            |i| StorageKeyInputs { key: fixed(i.key) },
            |o| BytestringOutputs {
                bytestring: bytes(&o.bytestring),
            }
        ),
        Body::kBytestringSet { bytestring_set: t } => traced!(
            t,
            BytestringSet,
            |i| BytestringSetInputs {
                key: fixed(i.key),
                bytestring: bytes(&i.bytestring),
            },
            |_o| NoFields {}
        ),
        Body::kNonnegativeIntGet {
            nonnegative_int_get: t,
        } => traced!(
            t,
            NonnegativeIntGet,
            |i| NonnegativeIntGetInputs {
                key: fixed(i.key),
                force_load: i.force_load,
            },
            |o| NonnegativeIntGetOutputs {
                current_set: o.current_set.as_ref().map(i128_value),
                current_add: i128_value(&o.current_add),
            }
        ),
        Body::kNonnegativeIntSetAdd {
            nonnegative_int_set_add: t,
        } => traced!(
            t,
            NonnegativeIntSetAdd,
            |i| NonnegativeIntSetAddInputs {
                key: fixed(i.key),
                set_value: i.set_value.as_ref().map(i128_value),
                add_value: i128_value(&i.add_value),
            },
            |_o| NoFields {}
        ),
        Body::kDeleteObject { delete_object: t } => traced!(
            t,
            DeleteObject,
            |i| StorageKeyInputs { key: fixed(i.key) },
            |_o| NoFields {}
        ),
        Body::kGetCurrentAddress {
            get_current_address: t,
        } => traced!(t, GetCurrentAddress, |_i| NoFields {}, |o| AddressOutputs {
            address: Base58(o.address),
        }),
        Body::kRetrocausalQueueInsert {
            retrocausal_queue_insert: t,
        } => traced!(
            t,
            RetrocausalQueueInsert,
            |i| QueueEntryInputs {
                key: fixed(i.key),
                queue_entry: bytes(&i.queue_entry),
            },
            |_o| NoFields {}
        ),
        Body::kRetrocausalQueueConsume {
            retrocausal_queue_consume: t,
        } => traced!(
            t,
            RetrocausalQueueConsume,
            |i| RetrocausalQueueConsumeInputs {
                key: fixed(i.key),
                peek: i.peek,
            },
            |o| QueueEntryOutputs {
                queue_entry: TraceHex(o.queue_entry.clone().into_inner().0),
            }
        ),
        Body::kGetTransactionStatistics {
            get_transaction_statistics: t,
        } => traced!(
            t,
            GetTransactionStatistics,
            |i| GetTransactionStatisticsInputs {
                statistic: i.statistic.0,
            },
            |o| GetTransactionStatisticsOutputs {
                result: Decimal(o.result),
            }
        ),
        Body::kChangePublicKeyRegistration {
            change_public_key_registration: t,
        } => traced!(
            t,
            ChangePublicKeyRegistration,
            |i| ChangePublicKeyRegistrationInputs {
                key_index: i.key_index,
                key_scheme: i.key_scheme,
                key_bytes: bytes(&i.key_bytes),
                key_weight: i.key_weight,
            },
            |_o| NoFields {}
        ),
        Body::kLogEvent { log_event: t } => traced!(
            t,
            LogEvent,
            |i| LogEventInputs {
                topic0: i.topic0.as_ref().map(fixed),
                topic1: i.topic1.as_ref().map(fixed),
                topic2: i.topic2.as_ref().map(fixed),
                data: bytes(&i.data),
            },
            |_o| NoFields {}
        ),
        Body::kGetAuthClaim { get_auth_claim: t } => {
            traced!(t, GetAuthClaim, |_i| NoFields {}, |o| GetAuthClaimOutputs {
                auth_claim: auth_claim(&o.auth_claim),
            })
        }
        Body::kSHA256Update { sha256_update: t } => traced!(
            t,
            Sha256Update,
            |i| Sha256UpdateInputs {
                index: i.index,
                buffer: bytes(&i.buffer),
                reset: i.reset,
            },
            |_o| NoFields {}
        ),
        Body::kSHA256Finalize { sha256_finalize: t } => traced!(
            t,
            Sha256Finalize,
            |i| Sha256IndexInputs { index: i.index },
            |o| Sha256Outputs {
                hash: Base58(o.hash)
            }
        ),
        Body::kWriteAddressRequiredWeight {
            write_address_required_weight: t,
        } => traced!(
            t,
            WriteAddressRequiredWeight,
            |i| WriteAddressRequiredWeightInputs {
                required_weight: i.required_weight,
            },
            |_o| NoFields {}
        ),
        Body::kGetBlockHeight {
            get_block_height: t,
        } => traced!(t, GetBlockHeight, |_i| NoFields {}, |o| {
            GetBlockHeightOutputs { result: o.result }
        }),
        Body::kRetrocausalQueuePeekLen {
            retrocausal_queue_peek_len: t,
        } => traced!(
            t,
            RetrocausalQueuePeekLen,
            |i| StorageKeyInputs { key: fixed(i.key) },
            |o| LengthOutputs { len: o.len }
        ),
        Body::kMintAuthToken { mint_auth_token: t } => traced!(
            t,
            MintAuthToken,
            |i| MintAuthTokenInputs {
                expiry_height: i.expiry_height,
                serialized_auth_token: bytes(&i.serialized_auth_token),
            },
            |o| MintAuthTokenOutputs {
                token_id: o.token_id,
            }
        ),
        Body::kConsumeAuthToken {
            consume_auth_token: t,
        } => traced!(
            t,
            ConsumeAuthToken,
            |i| ConsumeAuthTokenInputs {
                token_id: i.token_id,
            },
            |o| ConsumeAuthTokenOutputs {
                payload: TraceHex(o.payload.clone().into_inner().0),
                token_minter: Base58(o.token_minter),
                auth_payload_written_len: o.auth_payload_written_len,
                unwrapped_token_id_start: o.unwrapped_token_id_start,
                unwrapped_token_id_count: o.unwrapped_token_id_count,
            }
        ),
        Body::kSHA256Copy { sha256_copy: t } => traced!(
            t,
            Sha256Copy,
            |i| Sha256CopyInputs {
                src_index: i.src_index,
                dst_index: i.dst_index,
            },
            |_o| NoFields {}
        ),
        Body::kGetNetworkHash {
            get_network_hash: t,
        } => traced!(t, GetNetworkHash, |_i| NoFields {}, |o| {
            GetNetworkHashOutputs {
                network_hash: Base58(*o.network_hash),
            }
        }),
        Body::kGetBlockTimepoint {
            get_block_timepoint: t,
        } => traced!(t, GetBlockTimepoint, |_i| NoFields {}, |o| {
            GetBlockTimepointOutputs {
                block_timepoint: Decimal(o.block_timepoint),
            }
        }),
        Body::kSetStorageFlags {
            set_storage_flags: t,
        } => traced!(
            t,
            SetStorageFlags,
            |i| StorageFlagsInputs {
                key: fixed(i.key),
                flags: i.flags,
            },
            |_o| NoFields {}
        ),
        Body::kGetStorageFlags {
            get_storage_flags: t,
        } => traced!(
            t,
            GetStorageFlags,
            |i| StorageKeyInputs { key: fixed(i.key) },
            |o| StorageFlagsOutputs { flags: o.flags }
        ),
        Body::kClearStorageFlags {
            clear_storage_flags: t,
        } => traced!(
            t,
            ClearStorageFlags,
            |i| StorageKeyInputs { key: fixed(i.key) },
            |_o| NoFields {}
        ),
        Body::kRistretto255Msm {
            ristretto255_msm: t,
        } => traced!(
            t,
            Ristretto255Msm,
            |i| Ristretto255MsmInputs {
                terms: bytes(&i.terms),
            },
            |o| Ristretto255MsmOutputs {
                point: fixed(o.point)
            }
        ),
        Body::kU256Sqrt { u256_sqrt: t } => traced!(
            t,
            U256Sqrt,
            |i| U256SqrtInputs {
                value: fixed(i.value)
            },
            |o| U256SqrtOutputs {
                root: u128_value(&o.root),
            }
        ),
        Body::kU256MulDivRem {
            u256_mul_div_rem: t,
        } => traced!(
            t,
            U256MulDivRem,
            |i| U256MulDivRemInputs {
                a: fixed(i.a),
                b: fixed(i.b),
                divisor: fixed(i.divisor),
            },
            |o| U256MulDivRemOutputs {
                quotient_lo: fixed(o.quotient_lo),
                quotient_hi: fixed(o.quotient_hi),
                remainder: fixed(o.remainder),
            }
        ),
        Body::kU128MulDivRem {
            u128_mul_div_rem: t,
        } => traced!(
            t,
            U128MulDivRem,
            |i| U128MulDivRemInputs {
                a: u128_value(&i.a),
                b: u128_value(&i.b),
                divisor: u128_value(&i.divisor),
            },
            |o| U128MulDivRemOutputs {
                quotient_lo: u128_value(&o.quotient_lo),
                quotient_hi: u128_value(&o.quotient_hi),
                remainder: u128_value(&o.remainder),
            }
        ),
        Body::kGetContractHash {
            get_contract_hash: t,
        } => traced!(
            t,
            GetContractHash,
            |i| GetContractHashInputs {
                address: i.address.map(Base58),
            },
            |o| GetContractHashOutputs {
                contract_hash: Base58(o.contract_hash),
            }
        ),
        Body::kOutboundQueueInsert {
            outbound_queue_insert: t,
        } => traced!(
            t,
            OutboundQueueInsert,
            |i| OutboundQueueInsertInputs {
                message_id: fixed(i.message_id),
            },
            |_o| NoFields {}
        ),
        other => SyscallCall::Other {
            number: other.syscall_number().0,
        },
    })
}

fn auth_claim(value: &XdrAuthClaim) -> TraceAuthClaim {
    match value {
        XdrAuthClaim::kSourceAddressAuthData {
            source_address_claim,
        } => TraceAuthClaim::SourceAddress {
            allowed_keys: source_address_claim.allowed_keys,
            required_weight: source_address_claim.required_weight,
        },
        XdrAuthClaim::kPubkeySignature { pubkey_preimage } => TraceAuthClaim::PubkeySignature {
            pubkey_hash: Base58(pubkey_preimage.pubkey_hash),
            account_nonce: Decimal(pubkey_preimage.nonce),
        },
        other => TraceAuthClaim::Other { xdr: xdr(other) },
    }
}

fn storage_write(value: &FlaggedStorageDelta) -> StorageWrite {
    StorageWrite {
        address: Base58(value.addrkey.address),
        key: storage_key(&value.addrkey.key),
        flags: value.flags,
        delta: storage_delta(&value.delta),
    }
}

fn storage_key(value: &StorageKey) -> TraceStorageKey {
    match value {
        StorageKey::ContractData { contract_data_key } => TraceStorageKey::ContractData {
            key: fixed(contract_data_key),
        },
        StorageKey::FreeNativeTokenBalance => TraceStorageKey::FreeNativeTokenBalance {},
        StorageKey::AuthData => TraceStorageKey::AuthData {},
        StorageKey::Metadata => TraceStorageKey::Metadata {},
        StorageKey::ReplayCache => TraceStorageKey::ReplayCache {},
        StorageKey::OutboundQueue => TraceStorageKey::OutboundQueue {},
        other => TraceStorageKey::Other { xdr: xdr(other) },
    }
}

fn storage_delta(value: &StorageDelta) -> TraceStorageDelta {
    match value {
        StorageDelta::kDeltaTypeBytestringSet { bytestring } => TraceStorageDelta::BytestringSet {
            value: bytes(bytestring),
        },
        StorageDelta::kDeltaTypeNonnegativeIntSetAdd { nnint } => {
            TraceStorageDelta::NonnegativeIntSetAdd {
                set_value: i128_value(&nnint.set_value),
                add_value: i128_value(&nnint.add_value),
            }
        }
        StorageDelta::kDeltaTypeNonnegativeIntAdd { nnint_add } => {
            TraceStorageDelta::NonnegativeIntAdd {
                add_value: i128_value(nnint_add),
            }
        }
        StorageDelta::kDeltaTypeDelete => TraceStorageDelta::Delete {},
        StorageDelta::kDeltaTypeRetrocausalQueue { retrocausal_queue } => {
            TraceStorageDelta::RetrocausalQueue {
                xdr: xdr(retrocausal_queue),
            }
        }
        StorageDelta::kDeltaTypeAuthDataChange { auth_data_change } => {
            TraceStorageDelta::AuthDataChange {
                xdr: xdr(auth_data_change),
            }
        }
        StorageDelta::kDeltaTypeDeployContract {
            deployed_contract_hash,
        } => TraceStorageDelta::DeployContract {
            contract_hash: Base58(deployed_contract_hash.hash),
            contract_size: deployed_contract_hash.contract_size,
            contract_type: deployed_contract_hash.contract_type.0,
        },
        StorageDelta::kDeltaTypeConsumeUniquifier {
            consume_uniquifier_args,
        } => TraceStorageDelta::ConsumeUniquifier {
            expiry_height: consume_uniquifier_args.uniquifier.block_expiry_height,
            nonce: Decimal(consume_uniquifier_args.uniquifier.nonce),
        },
        other => TraceStorageDelta::Other { xdr: xdr(other) },
    }
}
