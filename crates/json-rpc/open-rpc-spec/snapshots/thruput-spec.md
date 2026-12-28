# Thruput JSON-RPC

<!-- Generated from thruput-spec.json by tests/spec_snapshot.rs. Do not edit. -->

Wire format `14.13.0`. Requests use JSON-RPC 2.0 with named parameters. Fields marked `?` are optional.

This file lists all native methods. A server serves only the methods that its backends support; `getVersionInfo` lists them. For exact schemas, see [thruput-spec.json](thruput-spec.json).

## Methods

| Method | Summary |
| --- | --- |
| [`getVersionInfo`](#getversioninfo) | Describe compatibility and configured methods. Accepts omitted params, `{}`, `[]`, or `null`; clients send `{}`. |
| [`getNetworkInfo`](#getnetworkinfo) | Read the signing network identity. Accepts omitted params, `{}`, `[]`, or `null`; clients send `{}`. |
| [`getChainTip`](#getchaintip) | Read the committed chain tip. Accepts omitted params, `{}`, `[]`, or `null`; clients send `{}`. |
| [`getChainConfig`](#getchainconfig) | Read the chain configuration and observation height. Accepts omitted params, `{}`, `[]`, or `null`; clients send `{}`. |
| [`getServerLimits`](#getserverlimits) | Read configured request limits. Accepts omitted params, `{}`, `[]`, or `null`; clients send `{}`. |
| [`sendTransaction`](#sendtransaction) | Submit a signed envelope for authoritative admission. |
| [`getTransactionStatus`](#gettransactionstatus) | Read retained transaction observations. |
| [`getTransactionReceipt`](#gettransactionreceipt) | Read indexed execution, or null when no receipt is available. |
| [`getTransactionInput`](#gettransactioninput) | Read retained committed Transaction XDR. Unavailable does not prove nonexecution. |
| [`getTransaction`](#gettransaction) | Read the receipt and retained input from one indexed lookup. Each half has its single-method meaning; if either half fails its checks, the call fails. |
| [`simulateInvocation`](#simulateinvocation) | Simulate an invocation without committing state. |
| [`simulateInvocations`](#simulateinvocations) | Simulate a batch against one state snapshot. |
| [`getStorage`](#getstorage) | Read serialized storage at an address. |
| [`getBalance`](#getbalance) | Read native token balance and its state height. |
| [`getRegisteredAuth`](#getregisteredauth) | Read registered authorization at an address. |
| [`getContractDeployment`](#getcontractdeployment) | Read the deployed contract identity at a committed snapshot. |
| [`getEffectiveContract`](#geteffectivecontract) | Resolve current committed-state contract selection for root or nested invocation. Explicit deployments take precedence; only root invocations use the network default. Does not authorize execution, include transaction-local deployments, or identify historical code. |
| [`getContractArtifact`](#getcontractartifact) | Read complete canonical Contract XDR by hash. Availability does not prove deployment. |
| [`getEvents`](#getevents) | Scan indexed events matching the supplied filters. |
| [`getTransactionsByRootAddress`](#gettransactionsbyrootaddress) | Read transactions whose root invocation targets the address, excluding internal calls and incoming transfers. |
| [`getBlockByHeight`](#getblockbyheight) | Read committed block metadata, or null when unavailable. |
| [`getTransactionsByBlock`](#gettransactionsbyblock) | Read a page of transactions in a committed block. |
| [`faucet_requestAirdrop`](#faucet_requestairdrop) | Request one faucet funding attempt. Receipt polling is a separate operation. |
| [`dev_fundAccount`](#dev_fundaccount) | Submit a local funding transfer. |
| [`dev_getPendingTransactionCount`](#dev_getpendingtransactioncount) | Read the local scheduler pending count. Accepts omitted params, `{}`, `[]`, or `null`; clients send `{}`. |
| [`dev_produceBlock`](#dev_produceblock) | Produce one block now; it can be empty. With a timepoint, the block takes exactly that time and later blocks continue from it. Blocks only move forward in time. |
| [`dev_produceBlocks`](#dev_produceblocks) | Produce several blocks now, in order, optionally a fixed interval apart. On error, blocks already produced stay committed. |
| [`dev_setNextBlockTimepoint`](#dev_setnextblocktimepoint) | Give the next block exactly this timepoint. Later blocks continue from it. |
| [`dev_increaseTime`](#dev_increasetime) | Move the block clock forward for every later block. Produces no block. |
| [`dev_setBlockTimeStep`](#dev_setblocktimestep) | Give blocks without a pinned timepoint a fixed step from their parent, or follow the wall clock again. A step of 0 freezes the clock. Produces no block. |
| [`dev_setBlockDriver`](#dev_setblockdriver) | Change how the local node produces blocks while it runs. |

### `getVersionInfo`

Describe compatibility and configured methods. Accepts omitted params, `{}`, `[]`, or `null`; clients send `{}`.

No parameters.

**Result:** [`VersionInfo`](#versioninfo)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32053 | `Overloaded` | `"overloaded"` |

### `getNetworkInfo`

Read the signing network identity. Accepts omitted params, `{}`, `[]`, or `null`; clients send `{}`.

No parameters.

**Result:** [`NetworkInfo`](#networkinfo)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32053 | `Overloaded` | `"overloaded"` |

### `getChainTip`

Read the committed chain tip. Accepts omitted params, `{}`, `[]`, or `null`; clients send `{}`.

No parameters.

**Result:** [`ChainTip`](#chaintip)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `getChainConfig`

Read the chain configuration and observation height. Accepts omitted params, `{}`, `[]`, or `null`; clients send `{}`.

No parameters.

**Result:** [`ChainConfig`](#chainconfig)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `getServerLimits`

Read configured request limits. Accepts omitted params, `{}`, `[]`, or `null`; clients send `{}`.

No parameters.

**Result:** [`ServerLimits`](#serverlimits)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32053 | `Overloaded` | `"overloaded"` |

### `sendTransaction`

Submit a signed envelope for authoritative admission.

| Parameter | Type | Required | Description |
| --- | --- | --- | --- |
| `signedTransaction` | hex string | yes |  |

**Result:** [`SendTransactionResult`](#sendtransactionresult)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32000 | `TransactionInvalid` | `"transactionInvalid"` |
| -32001 | `TransactionRejected` | `"transactionRejected"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `getTransactionStatus`

Read retained transaction observations.

| Parameter | Type | Required | Description |
| --- | --- | --- | --- |
| `transactionHash` | [`TxHash`](#txhash) | yes |  |

**Result:** [`TransactionStatus`](#transactionstatus)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `getTransactionReceipt`

Read indexed execution, or null when no receipt is available.

| Parameter | Type | Required | Description |
| --- | --- | --- | --- |
| `transactionHash` | [`TxHash`](#txhash) | yes |  |

**Result:** [`TransactionReceipt`](#transactionreceipt) | null

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `getTransactionInput`

Read retained committed Transaction XDR. Unavailable does not prove nonexecution.

| Parameter | Type | Required | Description |
| --- | --- | --- | --- |
| `transactionHash` | [`TxHash`](#txhash) | yes |  |

**Result:** [`TransactionInputResult`](#transactioninputresult)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `getTransaction`

Read the receipt and retained input from one indexed lookup. Each half has its single-method meaning; if either half fails its checks, the call fails.

| Parameter | Type | Required | Description |
| --- | --- | --- | --- |
| `transactionHash` | [`TxHash`](#txhash) | yes |  |

**Result:** [`TransactionResult`](#transactionresult)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `simulateInvocation`

Simulate an invocation without committing state.

| Parameter | Type | Required | Description |
| --- | --- | --- | --- |
| `address` | [`Base58_ContractAddress`](#base58_contractaddress) | yes |  |
| `calldata` | hex string | yes |  |
| `entrypoint` | hex string | yes |  |
| `assumedAuth` | [`AssumedAuth`](#assumedauth) | no |  |
| `caller` | [`Base58_ContractAddress`](#base58_contractaddress) | no |  |
| `gasLimit` | decimal string | no | Canonical decimal integer in the inclusive range 0 to 18446744073709551615. |
| `minStateBlockHeight` | decimal string | no | Freshness floor; not a historical-state selector. The server waits up to 2 s for a committed height to reach the view; a floor above the committed tip fails at once. |

**Result:** [`SimulationResult`](#simulationresult)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32012 | `StateHeightUnavailable` | `"stateHeightUnavailable"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `simulateInvocations`

Simulate a batch against one state snapshot.

| Parameter | Type | Required | Description |
| --- | --- | --- | --- |
| `invocations` | [`Invocation`](#invocation)[] (at least 1) | yes |  |
| `minStateBlockHeight` | decimal string | no | Freshness floor; not a historical-state selector. The server waits up to 2 s for a committed height to reach the view; a floor above the committed tip fails at once. |

**Result:** [`SimulationResults`](#simulationresults)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32012 | `StateHeightUnavailable` | `"stateHeightUnavailable"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `getStorage`

Read serialized storage at an address.

| Parameter | Type | Required | Description |
| --- | --- | --- | --- |
| `address` | [`Base58_ContractAddress`](#base58_contractaddress) | yes |  |
| `key` | hex string | yes |  |

**Result:** [`StorageResult`](#storageresult)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `getBalance`

Read native token balance and its state height.

| Parameter | Type | Required | Description |
| --- | --- | --- | --- |
| `address` | [`Base58_ContractAddress`](#base58_contractaddress) | yes |  |

**Result:** [`BalanceResult`](#balanceresult)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `getRegisteredAuth`

Read registered authorization at an address.

| Parameter | Type | Required | Description |
| --- | --- | --- | --- |
| `address` | [`Base58_ContractAddress`](#base58_contractaddress) | yes |  |

**Result:** [`RegisteredAuthResult`](#registeredauthresult)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `getContractDeployment`

Read the deployed contract identity at a committed snapshot.

| Parameter | Type | Required | Description |
| --- | --- | --- | --- |
| `address` | [`Base58_ContractAddress`](#base58_contractaddress) | yes |  |

**Result:** [`ContractDeploymentResult`](#contractdeploymentresult)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `getEffectiveContract`

Resolve current committed-state contract selection for root or nested invocation. Explicit deployments take precedence; only root invocations use the network default. Does not authorize execution, include transaction-local deployments, or identify historical code.

| Parameter | Type | Required | Description |
| --- | --- | --- | --- |
| `address` | [`Base58_ContractAddress`](#base58_contractaddress) | yes |  |
| `context` | [`InvocationContext`](#invocationcontext) | yes |  |

**Result:** [`EffectiveContractResult`](#effectivecontractresult)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `getContractArtifact`

Read complete canonical Contract XDR by hash. Availability does not prove deployment.

| Parameter | Type | Required | Description |
| --- | --- | --- | --- |
| `hash` | [`Base58_SHA256Hash`](#base58_sha256hash) | yes |  |

**Result:** [`ContractArtifactResult`](#contractartifactresult)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32014 | `ContractArtifactUnavailable` | `"contractArtifactUnavailable"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `getEvents`

Scan indexed events matching the supplied filters.

| Parameter | Type | Required | Description |
| --- | --- | --- | --- |
| `filters` | [`EventFilter`](#eventfilter)[] (1 to 5 items) | yes |  |
| `cursor` | hex string | no |  |
| `limit` | integer (uint32) | no | Omission selects the endpoint default; configured caps apply later. |
| `start` | [`HistoryStart`](#historystart) | no |  |

**Result:** [`EventPage`](#eventpage)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"`, `"invalidCursor"` |
| -32013 | `HistoryUnavailable` | `"historyUnavailable"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `getTransactionsByRootAddress`

Read transactions whose root invocation targets the address, excluding internal calls and incoming transfers.

| Parameter | Type | Required | Description |
| --- | --- | --- | --- |
| `address` | [`Base58_ContractAddress`](#base58_contractaddress) | yes |  |
| `cursor` | hex string | no |  |
| `limit` | integer (uint32) | no | Omission selects the endpoint default; configured caps apply later. |
| `start` | [`HistoryStart`](#historystart) | no |  |

**Result:** [`TransactionRefPage`](#transactionrefpage)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"`, `"invalidCursor"` |
| -32013 | `HistoryUnavailable` | `"historyUnavailable"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `getBlockByHeight`

Read committed block metadata, or null when unavailable.

| Parameter | Type | Required | Description |
| --- | --- | --- | --- |
| `blockHeight` | decimal string | yes | Canonical decimal string, from zero through `i64::MAX`. |

**Result:** [`BlockInfo`](#blockinfo) | null

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32013 | `HistoryUnavailable` | `"historyUnavailable"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `getTransactionsByBlock`

Read a page of transactions in a committed block.

| Parameter | Type | Required | Description |
| --- | --- | --- | --- |
| `blockHeight` | decimal string | yes | Canonical decimal block height in the inclusive range 0 to 9223372036854775807. |
| `cursor` | hex string | no |  |
| `limit` | integer (uint32) | no | Omission selects the endpoint default; configured caps apply later. |
| `start` | [`BlockStart`](#blockstart) | no |  |

**Result:** [`TransactionRefPage`](#transactionrefpage)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"`, `"invalidCursor"` |
| -32013 | `HistoryUnavailable` | `"historyUnavailable"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `faucet_requestAirdrop`

Request one faucet funding attempt. Receipt polling is a separate operation.

| Parameter | Type | Required | Description |
| --- | --- | --- | --- |
| `clientNonce` | hex string | yes |  |
| `recipient` | [`Base58_ContractAddress`](#base58_contractaddress) | yes |  |

**Result:** [`AirdropAttempt`](#airdropattempt)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32030 | `FundingAttemptStopped` | `"fundingAttemptStopped"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `dev_fundAccount`

Submit a local funding transfer.

| Parameter | Type | Required | Description |
| --- | --- | --- | --- |
| `clientNonce` | hex string | yes |  |
| `faucet` | [`Base58_ContractAddress`](#base58_contractaddress) | yes |  |
| `rawAmount` | decimal string | yes | Positive canonical decimal amount in raw native token units. |
| `recipient` | [`Base58_ContractAddress`](#base58_contractaddress) | yes |  |

**Result:** [`FundingSubmission`](#fundingsubmission)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32030 | `FundingAttemptStopped` | `"fundingAttemptStopped"` |
| -32031 | `LocalFundingUnresolved` | `"localFundingUnresolved"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `dev_getPendingTransactionCount`

Read the local scheduler pending count. Accepts omitted params, `{}`, `[]`, or `null`; clients send `{}`.

No parameters.

**Result:** [`PendingTransactionCount`](#pendingtransactioncount)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `dev_produceBlock`

Produce one block now; it can be empty. With a timepoint, the block takes exactly that time and later blocks continue from it. Blocks only move forward in time.

| Parameter | Type | Required | Description |
| --- | --- | --- | --- |
| `blockTimepoint` | [`DecimalTimePoint`](#decimaltimepoint) | no | Unix nanoseconds, at or after the chain tip's timepoint. |

**Result:** [`ProducedBlock`](#producedblock)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `dev_produceBlocks`

Produce several blocks now, in order, optionally a fixed interval apart. On error, blocks already produced stay committed.

| Parameter | Type | Required | Description |
| --- | --- | --- | --- |
| `count` | integer (uint32) | yes | Number of blocks, from 1 to 1000. |
| `intervalNanoseconds` | decimal string | no | Nanoseconds between consecutive blocks. |

**Result:** [`ProducedBlocks`](#producedblocks)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `dev_setNextBlockTimepoint`

Give the next block exactly this timepoint. Later blocks continue from it.

| Parameter | Type | Required | Description |
| --- | --- | --- | --- |
| `blockTimepoint` | [`DecimalTimePoint`](#decimaltimepoint) | yes | Unix nanoseconds, at or after the chain tip's timepoint. |

**Result:** [`BlockClock`](#blockclock)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `dev_increaseTime`

Move the block clock forward for every later block. Produces no block.

| Parameter | Type | Required | Description |
| --- | --- | --- | --- |
| `nanoseconds` | decimal string | yes | Nanoseconds to add to the block clock. |

**Result:** [`BlockClock`](#blockclock)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `dev_setBlockTimeStep`

Give blocks without a pinned timepoint a fixed step from their parent, or follow the wall clock again. A step of 0 freezes the clock. Produces no block.

| Parameter | Type | Required | Description |
| --- | --- | --- | --- |
| `stepNanoseconds` | decimal string | no | Nanoseconds from each block to the next unpinned one. Omit to follow the wall clock. |

**Result:** [`BlockTimeStep`](#blocktimestep)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |
| -32054 | `BackendDataInvalid` | `"backendDataInvalid"` |

### `dev_setBlockDriver`

Change how the local node produces blocks while it runs.

| Parameter | Type | Required | Description |
| --- | --- | --- | --- |
| `mode` | [`BlockDriverMode`](#blockdrivermode) | yes | How to produce blocks from now on. |
| `intervalMilliseconds` | decimal string | no | Replaces the interval used in interval mode. |

**Result:** [`BlockDriverStatus`](#blockdriverstatus)

| Code | [Error](#errors) | Data `kind` |
| --- | --- | --- |
| -32602 | `InvalidParams` | `"invalidParams"` |
| -32050 | `BackendUnavailable` | `"backendUnavailable"` |
| -32051 | `BackendTimeout` | `"backendTimeout"` |
| -32053 | `Overloaded` | `"overloaded"` |
| -32055 | `RateLimited` | `"rateLimited"` |

## Errors

The `kind` field identifies the shape of `data`.

| Code | Error | Message | Data `kind` | Data fields |
| --- | --- | --- | --- | --- |
| -32000 | `TransactionInvalid` | Invalid transaction | `"transactionInvalid"` | `admission`: `"notAttempted"`, `detail?`: [`ExecutorBoundDetail`](#executorbounddetail), `reason?`: [`TransactionInvalidReason`](#transactioninvalidreason), `transactionHash?`: [`TxHash`](#txhash) |
| -32001 | `TransactionRejected` | Transaction rejected | `"transactionRejected"` | `admission`: `"notAttempted"` \| `"rejected"`, `error?`: [`SchedulerError`](#schedulererror), `reason?`: [`TransactionRejectedReason`](#transactionrejectedreason), `transactionHash?`: [`TxHash`](#txhash) |
| -32012 | `StateHeightUnavailable` | Requested state height unavailable | `"stateHeightUnavailable"` | `observedStateBlockHeight`: decimal string, `requestedStateBlockHeight`: decimal string |
| -32013 | `HistoryUnavailable` | History unavailable | `"historyUnavailable"` | `latestIndexedBlockHeight?`: decimal string, `oldestIndexedBlockHeight?`: decimal string, `reason?`: [`HistoryUnavailableReason`](#historyunavailablereason) |
| -32014 | `ContractArtifactUnavailable` | Contract artifact unavailable | `"contractArtifactUnavailable"` | `hash`: [`Base58_SHA256Hash`](#base58_sha256hash) |
| -32030 | `FundingAttemptStopped` | Funding attempt stopped | `"fundingAttemptStopped"` | fields of [`FundingAttemptStoppedData`](#fundingattemptstoppeddata) |
| -32031 | `LocalFundingUnresolved` | Local funding unresolved | `"localFundingUnresolved"` | `cause?`: [`FundingCause`](#fundingcause), `signedTransaction`: hex string, `transactionHash`: [`TxHash`](#txhash) |
| -32050 | `BackendUnavailable` | Backend unavailable | `"backendUnavailable"` | `admission?`: [`AttemptAdmission`](#attemptadmission), `error?`: [`SchedulerError`](#schedulererror), `retryAfterMs?`: [`DecimalU64`](#decimalu64), `serviceCode?`: [`ServiceCode`](#servicecode), `transactionHash?`: [`TxHash`](#txhash) |
| -32051 | `BackendTimeout` | Backend timeout | `"backendTimeout"` | `admission?`: [`AttemptAdmission`](#attemptadmission), `retryAfterMs?`: [`DecimalU64`](#decimalu64), `transactionHash?`: [`TxHash`](#txhash) |
| -32053 | `Overloaded` | Temporary refusal | `"overloaded"` | `admission?`: [`AttemptAdmission`](#attemptadmission), `error?`: [`SchedulerError`](#schedulererror), `retryAfterMs?`: [`DecimalU64`](#decimalu64), `transactionHash?`: [`TxHash`](#txhash) |
| -32054 | `BackendDataInvalid` | Invalid backend data | `"backendDataInvalid"` | `admission?`: [`AttemptAdmission`](#attemptadmission), `observation?`: [`ReceiptObservation`](#receiptobservation), `reason?`: [`BackendDataInvalidReason`](#backenddatainvalidreason), `transactionHash?`: [`TxHash`](#txhash) |
| -32055 | `RateLimited` | Rate limited | `"rateLimited"` | `retryAfterMs?`: [`DecimalU64`](#decimalu64) |
| -32602 | `InvalidParams` | Invalid params | `"invalidCursor"` | `path?`: string, `reason?`: [`InvalidCursorReason`](#invalidcursorreason) |
| -32602 | `InvalidParams` | Invalid params | `"invalidParams"` | `path?`: string, `reason?`: [`InvalidParamsReason`](#invalidparamsreason) |

## Types

### `ActiveBlockDriverMode`

How the local node produces blocks.

Type: `"instant"` | `"interval"` | `"manual"`

### `AddressOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `address` | [`Base58_ContractAddress`](#base58_contractaddress) | yes |  |

### `Admission`

A successful send acknowledges this admission attempt only.

Type: `"accepted"`

### `AirdropAttempt`

Result of one faucet call. Pending does not establish admission; callers can poll a supplied transaction hash without repeating the faucet operation.

| `attemptStatus` | Other fields |
| --- | --- |
| `"pending"` | `rawAmount`: decimal string, `recipient`: [`Base58_ContractAddress`](#base58_contractaddress), `retryAfterSeconds`: [`DecimalU64`](#decimalu64), `transactionHash?`: [`TxHash`](#txhash) |
| `"succeeded"` | `blockHeight`: decimal string, `execution`: [`AirdropExecution`](#airdropexecution), `rawAmount`: decimal string, `recipient`: [`Base58_ContractAddress`](#base58_contractaddress), `transactionHash`: [`TxHash`](#txhash) |

### `AirdropExecution`

Successful committed execution reported by the faucet. Known failed execution cannot be interpreted as a succeeded funding attempt.

| `result` | Other fields |
| --- | --- |
| `"return"` | `returnData`: hex string |

### `AscendingAnchor`

An ascending walk starts at retained beginning or an inclusive height.

| `kind` | Other fields |
| --- | --- |
| `"atBeginning"` | none |
| `"atHeight"` | `blockHeight`: decimal string |

### `AssumedAuth`

Assumed authorization for simulation; no signature is verified.

| `kind` | Other fields |
| --- | --- |
| `"pubkeySignature"` | `accountNonce`: decimal string, `pubkeyHash`: [`Base58_PublicKeyHash`](#base58_publickeyhash) |
| `"sourceAddress"` | `allowedKeys`: integer (uint32), `requiredWeight`: integer (uint32) |

### `AuthConfiguration`

Registered signer slots and threshold. Slot IDs need not be contiguous.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `requiredWeight` | integer (uint32) | yes |  |
| `signers` | [`AuthSigner`](#authsigner)[] | yes |  |

### `AuthSigner`

One registered signer; its key ID is not its array position.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `keyId` | integer (uint32) | yes |  |
| `maxWeight` | integer (uint32) | yes |  |
| `publicKey` | [`PublicKey`](#publickey) | yes |  |

### `BalanceResult`

Free native-token base units; storage collateral is separate.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `address` | [`Base58_ContractAddress`](#base58_contractaddress) | yes |  |
| `rawBalance` | decimal string | yes | Canonical nonnegative signed-128 decimal amount. |
| `stateBlockHeight` | decimal string | yes | Canonical decimal block height in the inclusive range 0 to 9223372036854775807. |

### `Base58_ContractAddress`

Unprefixed, case-sensitive Bitcoin/Solana base58; must decode to exactly 32 bytes. Encoded length and alphabet alone do not validate decoded length.

Type: string

Constraints: length 32 to 45, pattern `^[1-9A-HJ-NP-Za-km-z]+$`

### `Base58_Ed25519PublicKey`

Unprefixed, case-sensitive Bitcoin/Solana base58; must decode to exactly 32 bytes. Encoded length and alphabet alone do not validate decoded length.

Type: string

Constraints: length 32 to 45, pattern `^[1-9A-HJ-NP-Za-km-z]+$`

### `Base58_PublicKeyHash`

Unprefixed, case-sensitive Bitcoin/Solana base58; must decode to exactly 32 bytes. Encoded length and alphabet alone do not validate decoded length.

Type: string

Constraints: length 32 to 45, pattern `^[1-9A-HJ-NP-Za-km-z]+$`

### `Base58_SHA256Hash`

Unprefixed, case-sensitive Bitcoin/Solana base58; must decode to exactly 32 bytes. Encoded length and alphabet alone do not validate decoded length.

Type: string

Constraints: length 32 to 45, pattern `^[1-9A-HJ-NP-Za-km-z]+$`

### `Base58_ValidatorID`

Unprefixed, case-sensitive Bitcoin/Solana base58; must decode to exactly 32 bytes. Encoded length and alphabet alone do not validate decoded length.

Type: string

Constraints: length 32 to 45, pattern `^[1-9A-HJ-NP-Za-km-z]+$`

### `BlockClock`

The block clock after a time change.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `nextBlockTimepoint` | [`DecimalTimePoint`](#decimaltimepoint) | yes | Unix nanoseconds the next block receives if it is produced now. |

### `BlockDriverMode`

How a local node produces blocks.

Type: `"instant"` | `"interval"` | `"manual"`

### `BlockDriverStatus`

The local node's block production settings.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `intervalMilliseconds` | [`DecimalU64`](#decimalu64) | yes | The interval used in interval mode. |
| `mode` | [`ActiveBlockDriverMode`](#activeblockdrivermode) | yes | How the node produces blocks now. |

### `BlockInfo`

Complete committed block metadata, preserving the existing consensus fields. Identity, coverage and request-height checks belong to the block adapter.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `blockHash` | [`Base58_SHA256Hash`](#base58_sha256hash) | yes |  |
| `blockHeight` | decimal string | yes | Canonical decimal block height in the inclusive range 0 to 9223372036854775807. |
| `blockTimepoint` | [`DecimalTimePoint`](#decimaltimepoint) | yes |  |
| `configHash` | [`Base58_SHA256Hash`](#base58_sha256hash) | yes |  |
| `eventsHash` | [`Base58_SHA256Hash`](#base58_sha256hash) | yes |  |
| `networkHash` | [`Base58_SHA256Hash`](#base58_sha256hash) | yes |  |
| `outboundHash` | [`Base58_SHA256Hash`](#base58_sha256hash) | yes |  |
| `prevBlockHash` | [`Base58_SHA256Hash`](#base58_sha256hash) | yes |  |
| `proposalTxsHash` | [`Base58_SHA256Hash`](#base58_sha256hash) | yes |  |
| `proposer` | [`Base58_ValidatorID`](#base58_validatorid) | yes |  |
| `protocol` | integer (uint32) | yes |  |
| `storageHash` | [`Base58_SHA256Hash`](#base58_sha256hash) | yes |  |
| `transactionCount` | [`DecimalU64`](#decimalu64) | yes | Number of transactions committed at this height. |
| `txsHash` | [`Base58_SHA256Hash`](#base58_sha256hash) | yes |  |
| `upgrades` | hex string[] | yes |  |

### `BlockStart`

Initial exact-block position has a direction, with no range anchor.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `order` | [`IterationOrder`](#iterationorder) | yes |  |

The server rejects unknown fields.

### `BlockTimeStep`

The block clock after a step change.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `nextBlockTimepoint` | [`DecimalTimePoint`](#decimaltimepoint) | yes | Unix nanoseconds the next block receives if it is produced now. |
| `stepNanoseconds` | [`DecimalU64`](#decimalu64) | no | Nanoseconds from each block to the next unpinned one. Absent while blocks follow the wall clock. |

### `BytestringGetLenOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `length` | integer (uint32) | yes |  |

### `BytestringOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `bytestring` | hex string | yes |  |

### `BytestringSetInputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `bytestring` | hex string | yes |  |
| `key` | hex string | yes |  |

### `ChainConfig`

Stated chain rules and optional authoritative execution provenance.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `execution` | [`ExecutionConfig`](#executionconfig) | no |  |
| `stated` | [`ConfigLimits`](#configlimits) | yes |  |

### `ChainTip`

Committed tip identity, also used for configuration observation provenance.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `blockHash` | [`Base58_SHA256Hash`](#base58_sha256hash) | yes |  |
| `blockHeight` | decimal string | yes | Canonical decimal block height in the inclusive range 0 to 9223372036854775807. |

### `ChangePublicKeyRegistrationInputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `keyBytes` | hex string | yes |  |
| `keyIndex` | integer (uint32) | yes |  |
| `keyScheme` | integer \| null | yes |  |
| `keyWeight` | integer (uint32) \| null | yes |  |

### `ConfigLimits`

Explicit configuration values. Omission means unavailable or unspecified.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `maxAuthTokenDepth` | integer (uint32) | no |  |
| `maxAuthTokens` | integer (uint32) | no |  |
| `maxBytestringLen` | integer (uint32) | no |  |
| `maxCalldataLen` | integer (uint32) | no |  |
| `maxContractSizeBytes` | integer (uint32) | no |  |
| `maxCrossInvokeDepth` | integer (uint32) | no |  |
| `maxNewContractsPerTx` | integer (uint32) | no |  |
| `maxReturnBufferLen` | integer (uint32) | no |  |
| `maxRv32ArtifactVersion` | integer (uint32) | no |  |
| `maxRv32CodeBytes` | integer (uint32) | no |  |
| `maxRv32MemoryBytes` | integer (uint32) | no |  |
| `maxSavepointDepth` | integer (uint32) | no |  |
| `maxSha256Buffers` | integer (uint32) | no |  |
| `maxTxGas` | [`DecimalU64`](#decimalu64) | no |  |
| `minRv32ArtifactVersion` | integer (uint32) | no |  |

### `ConflictCode`

Existing storage-conflict vocabulary. These are diagnostics, not RPC errors.

Type: `"exclusiveLock"` | `"typeMismatch"` | `"valueMismatch"` | `"boundsExceeded"` | `"overflow"` | `"replayProtection"` | `"queueConsumer"` | `"capacityExceeded"` | `"insufficientFunds"` | `"other"`

### `ConflictDiagnostic`

Typed storage-conflict diagnostic, preserving the serialized key.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `address` | [`Base58_ContractAddress`](#base58_contractaddress) | yes |  |
| `code` | [`ConflictCode`](#conflictcode) | yes |  |
| `key` | hex string | yes |  |

### `ConsoleLogInputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `buffer` | hex string | yes |  |

### `ConsumeAuthTokenInputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `tokenId` | integer (uint32) | yes |  |

### `ConsumeAuthTokenOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `authPayloadWrittenLen` | integer (uint32) | yes |  |
| `payload` | hex string | yes |  |
| `tokenMinter` | [`Base58_ContractAddress`](#base58_contractaddress) | yes |  |
| `unwrappedTokenIdCount` | integer (uint32) | yes |  |
| `unwrappedTokenIdStart` | integer (uint32) | yes |  |

### `ContractArtifactResult`

Complete canonical XDR Contract bytes, including discriminant and padding. Content retrieval does not prove deployment or transaction commitment.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `contractXdr` | hex string | yes |  |
| `hash` | [`Base58_SHA256Hash`](#base58_sha256hash) | yes |  |

### `ContractDeployment`

Stored deployment identity. Size is the artifact byte count, or zero for native code.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `contractType` | integer | yes |  |
| `hash` | [`Base58_SHA256Hash`](#base58_sha256hash) | yes |  |
| `size` | integer (uint32) | yes |  |

### `ContractDeploymentResult`

Deployment at a committed snapshot. Null means no deployment in this snapshot.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `address` | [`Base58_ContractAddress`](#base58_contractaddress) | yes |  |
| `deployment` | [`ContractDeployment`](#contractdeployment) \| null | yes |  |
| `stateBlockHeight` | decimal string | yes | Canonical decimal block height in the inclusive range 0 to 9223372036854775807. |

### `ContractRejectCode`

Existing executor contract-rejection vocabulary.

Type: `"tooMany"` | `"blobTooLarge"` | `"notDeployable"` | `"duplicate"` | `"malformedArtifact"` | `"unsupportedFormat"` | `"unsupportedAbi"` | `"gasScheduleMismatch"` | `"memoryTooLarge"` | `"codeSizeInvalid"` | `"initialMemoryInvalid"` | `"digestMismatch"` | `"invalidProgram"` | `"other"`

### `DecimalI128`

Canonical decimal integer in the inclusive range -170141183460469231731687303715884105728 to 170141183460469231731687303715884105727.

Type: decimal string

Constraints: value -170141183460469231731687303715884105728 to 170141183460469231731687303715884105727, length at most 40, pattern `^(0|-?[1-9][0-9]*)(?![\s\S])`

### `DecimalTimePoint`

Canonical decimal integer in the inclusive range 0 to 18446744073709551615.

Type: decimal string

Constraints: value 0 to 18446744073709551615, length at most 20, pattern `^(0|[1-9][0-9]*)(?![\s\S])`

### `DecimalU128`

Canonical decimal integer in the inclusive range 0 to 340282366920938463463374607431768211455.

Type: decimal string

Constraints: value 0 to 340282366920938463463374607431768211455, length at most 39, pattern `^(0|[1-9][0-9]*)(?![\s\S])`

### `DecimalU64`

Canonical decimal integer in the inclusive range 0 to 18446744073709551615.

Type: decimal string

Constraints: value 0 to 18446744073709551615, length at most 20, pattern `^(0|[1-9][0-9]*)(?![\s\S])`

### `DeployContractInputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `contractHash` | [`Base58_SHA256Hash`](#base58_sha256hash) | yes |  |
| `nonce` | [`Base58_SHA256Hash`](#base58_sha256hash) | yes |  |

### `DeployContractOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `deployedAddress` | [`Base58_ContractAddress`](#base58_contractaddress) | yes |  |

### `DescendingAnchor`

A descending walk starts at retained end or an inclusive height.

| `kind` | Other fields |
| --- | --- |
| `"atEnd"` | none |
| `"atHeight"` | `blockHeight`: decimal string |

### `EffectiveContract`

Explicit deployment takes precedence. Network defaults apply only to root invocations.

| `source` | Other fields |
| --- | --- |
| `"explicitDeployment"` | `contract`: [`ContractDeployment`](#contractdeployment) |
| `"networkDefault"` | `contract`: [`ContractDeployment`](#contractdeployment) |

### `EffectiveContractResult`

Current committed-state selection, not authorization or historical execution evidence. Null means no applicable contract in this context. Transaction-local deployments are excluded.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `address` | [`Base58_ContractAddress`](#base58_contractaddress) | yes |  |
| `context` | [`InvocationContext`](#invocationcontext) | yes |  |
| `selection` | [`EffectiveContract`](#effectivecontract) \| null | yes |  |
| `stateBlockHeight` | decimal string | yes | Canonical decimal block height in the inclusive range 0 to 9223372036854775807. |

### `EmittedEvent`

Parsed event with a typed emitter address and raw topic/data bytes.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `address` | [`Base58_ContractAddress`](#base58_contractaddress) | yes |  |
| `data` | hex string | yes |  |
| `topics` | hex string[] (at most 3) | yes |  |

### `EventFilter`

Address membership and topic predicates for one event filter.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `addresses` | [`Base58_ContractAddress`](#base58_contractaddress)[] (1 to 5 items) | yes |  |
| `topics` | [`TopicFilter`](#topicfilter) | no |  |

The server rejects unknown fields.

### `EventPage`

Event page. Empty nonterminal pages are valid; bounds are not checkpoints.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `events` | [`IdentifiedEvent`](#identifiedevent)[] | yes |  |
| `latestIndexedBlockHeight` | decimal string | yes | Canonical decimal block height in the inclusive range 0 to 9223372036854775807. |
| `nextCursor` | hex string \| null | yes |  |
| `oldestIndexedBlockHeight` | decimal string | yes | Canonical decimal block height in the inclusive range 0 to 9223372036854775807. |

### `ExecutionConfig`

Limits and storage prices read with one tip. Does not guarantee later rules.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `configHash` | [`Base58_SHA256Hash`](#base58_sha256hash) | yes |  |
| `effectiveLimits` | [`ConfigLimits`](#configlimits) | yes |  |
| `observedTip` | [`ChainTip`](#chaintip) | yes |  |
| `storageCosts` | [`StorageCosts`](#storagecosts) | yes |  |

### `ExecutorErrorName`

Executor diagnostics. Each names a protocol `ExecResult` failure.

Type: `"nonDeterministicError"` | `"validationFailure"` | `"malformedTransaction"` | `"systemError"` | `"unrecoverable"` | `"other"`

### `FailureCause`

Advisory failure from a recent proposal attempt.

| `kind` | Other fields |
| --- | --- |
| `"dbConflict"` | `conflict`: [`ConflictDiagnostic`](#conflictdiagnostic) |
| `"contractRejected"` | `code`: [`ContractRejectCode`](#contractrejectcode), `contractIndex`: integer (uint32) |
| `"other"` | none |

### `FundingSubmission`

Retained local funding submission or reconciliation evidence. Inspect its receipt before asserting that the transfer succeeded.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `rawAmount` | decimal string | yes | Positive canonical decimal raw amount, at most 340282366920938463463374607431768211455. |
| `recipient` | [`Base58_ContractAddress`](#base58_contractaddress) | yes |  |
| `signedTransaction` | hex string | yes |  |
| `transactionHash` | [`TxHash`](#txhash) | yes |  |

### `GetAuthClaimOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `authClaim` | [`TraceAuthClaim`](#traceauthclaim) | yes |  |

### `GetBlockHeightOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `result` | decimal string | yes | Canonical decimal block height in the inclusive range 0 to 9223372036854775807. |

### `GetBlockTimepointOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `blockTimepoint` | [`DecimalTimePoint`](#decimaltimepoint) | yes |  |

### `GetCalldataLenOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `authTokenCount` | integer (uint32) | yes |  |
| `len` | integer (uint32) | yes |  |

### `GetCalldataOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `authTokenCount` | integer (uint32) | yes |  |
| `calldata` | hex string | yes |  |

### `GetContractHashInputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `address` | [`Base58_ContractAddress`](#base58_contractaddress) \| null | no |  |

### `GetContractHashOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `contractHash` | [`Base58_SHA256Hash`](#base58_sha256hash) | yes |  |

### `GetDeployAddressInputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `callerAddress` | [`Base58_ContractAddress`](#base58_contractaddress) \| null | no |  |
| `contractHash` | [`Base58_SHA256Hash`](#base58_sha256hash) | yes |  |
| `nonce` | [`Base58_SHA256Hash`](#base58_sha256hash) | yes |  |

### `GetDeployAddressOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `toBeDeployed` | [`Base58_ContractAddress`](#base58_contractaddress) | yes |  |

### `GetMsgSenderOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `sender` | [`Base58_ContractAddress`](#base58_contractaddress) | yes |  |

### `GetNetworkHashOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `networkHash` | [`Base58_SHA256Hash`](#base58_sha256hash) | yes |  |

### `GetReturnedBufferOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `buffer` | hex string | yes |  |
| `returnedAuthTokenCount` | integer (uint32) | yes |  |
| `returnedAuthTokenStart` | integer (uint32) | yes |  |

### `GetSourceTransactionHashOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `sourceTransactionHash` | [`Base58_SHA256Hash`](#base58_sha256hash) | yes |  |

### `GetTransactionStatisticsInputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `statistic` | integer | yes |  |

### `GetTransactionStatisticsOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `result` | [`DecimalU64`](#decimalu64) | yes |  |

### `HistoryStart`

Initial range-history position. Direction determines the valid anchors.

| `order` | Other fields |
| --- | --- |
| `"ascending"` | `anchor`: [`AscendingAnchor`](#ascendinganchor) |
| `"descending"` | `anchor`: [`DescendingAnchor`](#descendinganchor) |

### `IdentifiedEvent`

Event identity within one chain instance.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `blockHeight` | decimal string | yes | Canonical decimal block height in the inclusive range 0 to 9223372036854775807. |
| `event` | [`EmittedEvent`](#emittedevent) | yes |  |
| `sequenceNumber` | integer (uint32) | yes |  |
| `transactionHash` | [`TxHash`](#txhash) | yes |  |

### `Invocation`

One batch invocation; freshness belongs to the whole batch.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `address` | [`Base58_ContractAddress`](#base58_contractaddress) | yes |  |
| `assumedAuth` | [`AssumedAuth`](#assumedauth) | no |  |
| `calldata` | hex string | yes |  |
| `caller` | [`Base58_ContractAddress`](#base58_contractaddress) | no |  |
| `entrypoint` | hex string | yes |  |
| `gasLimit` | decimal string | no | Canonical decimal integer in the inclusive range 0 to 18446744073709551615. |

The server rejects unknown fields.

### `InvocationContext`

Committed-state resolution only; transaction-local deployments are excluded.

Type: `"root"` | `"nested"`

### `InvocationOutput`

Invocation outcome. This does not validate a signed transaction envelope.

| `result` | Other fields |
| --- | --- |
| `"return"` | `returnData`: hex string |
| `"abort"` | `abortData`: hex string |
| `"fault"` | none |

### `InvocationResult`

One invocation's outcome within a shared-snapshot batch.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `events` | [`EmittedEvent`](#emittedevent)[] | yes |  |
| `gasUsed` | [`DecimalU64`](#decimalu64) | yes |  |
| `output` | [`InvocationOutput`](#invocationoutput) | yes |  |
| `trace` | [`SimulationTrace`](#simulationtrace) \| null | no | Call tree of this invocation. Only a local development node returns it; it is absent otherwise. |

### `InvokeInputs`

The `invoke` request. The child frame records the invocation it made.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `address` | [`Base58_ContractAddress`](#base58_contractaddress) | yes |  |
| `calldata` | hex string | yes |  |
| `entrypointId` | [`DecimalU64`](#decimalu64) | yes |  |
| `flags` | integer (uint32) | yes |  |
| `gasLimit` | [`DecimalU64`](#decimalu64) | yes |  |
| `ownedAuthTokenIds` | hex string | yes |  |
| `reserved` | integer (uint32) | yes |  |

### `InvokeOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `childFrame` | integer (uint32) \| null | yes | Index of the frame this call created, or null if none was traced. |

### `IterationOrder`

Direction to walk a paginated event stream.

Type: `"ascending"` | `"descending"`

### `LengthOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `len` | integer (uint32) | yes |  |

### `LogEventInputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `data` | hex string | yes |  |
| `topic0` | hex string \| null | no |  |
| `topic1` | hex string \| null | no |  |
| `topic2` | hex string \| null | no |  |

### `MintAuthTokenInputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `expiryHeight` | decimal string | yes | Canonical decimal block height in the inclusive range 0 to 9223372036854775807. |
| `serializedAuthToken` | hex string | yes |  |

### `MintAuthTokenOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `tokenId` | integer (uint32) | yes |  |

### `NetworkInfo`

Signing identity; this is not a chain-reset instance identifier.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `networkHash` | [`Base58_SHA256Hash`](#base58_sha256hash) | yes |  |

### `NoFields`

A system call input or output without fields.

Type: object

### `NonnegativeIntGetInputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `forceLoad` | boolean | yes |  |
| `key` | hex string | yes |  |

### `NonnegativeIntGetOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `currentAdd` | [`DecimalI128`](#decimali128) | yes |  |
| `currentSet` | [`DecimalI128`](#decimali128) \| null | no |  |

### `NonnegativeIntSetAddInputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `addValue` | [`DecimalI128`](#decimali128) | yes |  |
| `key` | hex string | yes |  |
| `setValue` | [`DecimalI128`](#decimali128) \| null | no |  |

### `OutboundQueueInsertInputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `messageId` | hex string | yes |  |

### `PendingTransactionCount`

This local runtime's pending pool observation, not a network-wide count.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `count` | [`DecimalU64`](#decimalu64) | yes |  |

### `ProducedBlock`

A block the local node produced on request.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `blockHeight` | decimal string | yes | Canonical decimal block height in the inclusive range 0 to 9223372036854775807. |
| `blockTimepoint` | [`DecimalTimePoint`](#decimaltimepoint) | yes | Unix nanoseconds, as contracts read it. |

### `ProducedBlocks`

Blocks produced by one request, in height order.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `blocks` | [`ProducedBlock`](#producedblock)[] | yes | Produced blocks, lowest height first. |

### `PublicKey`

Implemented registered-key projection. Pubkey PQ transactions do not imply registered PQ support; an unknown scheme is unusable by a signer.

| `scheme` | Other fields |
| --- | --- |
| `"ed25519"` | `key`: [`Base58_Ed25519PublicKey`](#base58_ed25519publickey) |
| `"unknown"` | `schemeId`: integer |

### `QueueEntryInputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `key` | hex string | yes |  |
| `queueEntry` | hex string | yes |  |

### `QueueEntryOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `queueEntry` | hex string | yes |  |

### `ReceiptExecution`

Committed execution outcome. Return and abort bytes are required, even empty.

| `result` | Other fields |
| --- | --- |
| `"return"` | `returnData`: hex string |
| `"abort"` | `abortData`: hex string |
| `"fault"` | none |
| `"nonDeterministicError"` | none |
| `"failedGasSponsorship"` | none |
| `"other"` | none |

### `RecentAttemptFailure`

A recently indexed attempt failure, independent of the scheduler observation. It need not describe the same or latest attempt. Absence does not prove success, and its presence does not authorize resubmission or replacement.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `attemptBlockHeight` | decimal string | yes | Canonical decimal block height in the inclusive range 0 to 9223372036854775807. |
| `cause` | [`FailureCause`](#failurecause) | yes |  |

### `RegisteredAuthResult`

Registered signers at a snapshot. Null does not imply account absence and does not recover the key or scheme of a pubkey-derived account.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `address` | [`Base58_ContractAddress`](#base58_contractaddress) | yes |  |
| `configuration` | [`AuthConfiguration`](#authconfiguration) \| null | yes |  |
| `stateBlockHeight` | decimal string | yes | Canonical decimal block height in the inclusive range 0 to 9223372036854775807. |

### `RetrocausalQueueConsumeInputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `key` | hex string | yes |  |
| `peek` | boolean | yes |  |

### `ReturnInputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `buffer` | hex string | yes |  |
| `revertFrame` | boolean | yes |  |

### `Ristretto255MsmInputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `terms` | hex string | yes |  |

### `Ristretto255MsmOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `point` | hex string | yes |  |

### `SchedulerError`

Scheduler diagnostic, tagged by the subsystem that reported it. `code` is the subsystem's unmodified numeric diagnostic. `name`, when present, names it. An absent `name` means this server has no name for the code. As in other vocabularies, a name added by a newer server is unsupported here.

| `source` | Other fields |
| --- | --- |
| `"auth"` | `code`: integer |
| `"scheduler"` | `code`: integer, `name?`: [`SchedulerErrorName`](#schedulererrorname) |
| `"executor"` | `code`: integer, `name?`: [`ExecutorErrorName`](#executorerrorname) |
| `"other"` | `code`: integer |

### `SchedulerErrorName`

Mempool scheduler diagnostics. Each names a protocol `SchedulerErrorCode`.

Type: `"capacity"` | `"nativeTokenAgeUnavailable"` | `"expired"` | `"insufficientNativeTokens"` | `"other"`

### `SendTransactionResult`

Authoritative admission acknowledgement, not commitment or execution.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `admission` | [`Admission`](#admission) | yes |  |
| `transactionHash` | [`TxHash`](#txhash) | yes |  |

### `ServerLimits`

Configured per-endpoint request budgets, not a complete ingress-limit list.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `maxCursorBytes` | [`DecimalU64`](#decimalu64) | yes |  |
| `maxEventsPerPage` | integer (uint32) | yes |  |
| `maxSimulationCalldataBytes` | [`DecimalU64`](#decimalu64) | yes |  |
| `maxSimulationGas` | [`DecimalU64`](#decimalu64) | yes |  |
| `maxTransactionsPerPage` | integer (uint32) | yes |  |
| `simulationBatch` | [`SimulationBatchLimits`](#simulationbatchlimits) | no |  |

### `Sha256CopyInputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `dstIndex` | integer (uint32) | yes |  |
| `srcIndex` | integer (uint32) | yes |  |

### `Sha256IndexInputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `index` | integer (uint32) | yes |  |

### `Sha256Inputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `input` | hex string | yes |  |

### `Sha256Outputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `hash` | [`Base58_SHA256Hash`](#base58_sha256hash) | yes |  |

### `Sha256UpdateInputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `buffer` | hex string | yes |  |
| `index` | integer (uint32) | yes |  |
| `reset` | boolean | yes |  |

### `SimulationBatchLimits`

Aggregate budgets for a shared-snapshot simulation batch.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `maxBackendResponseBytes` | integer (uint32) | yes |  |
| `maxCalldataBytes` | integer (uint32) | yes |  |
| `maxGas` | [`DecimalU64`](#decimalu64) | yes |  |
| `maxInvocations` | integer (uint32) | yes |  |
| `timeoutMs` | [`DecimalU64`](#decimalu64) | yes |  |

### `SimulationResult`

Simulation at committed state H, executed with context H+1.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `events` | [`EmittedEvent`](#emittedevent)[] | yes |  |
| `gasUsed` | [`DecimalU64`](#decimalu64) | yes | Metered work, not a fee estimate. |
| `output` | [`InvocationOutput`](#invocationoutput) | yes |  |
| `stateBlockHeight` | decimal string | yes | Canonical decimal block height in the inclusive range 0 to 9223372036854775807. |
| `trace` | [`SimulationTrace`](#simulationtrace) \| null | no | Call tree of the execution. Only a local development node returns it; it is absent otherwise. |

### `SimulationResults`

Input-ordered results from independent invocations at the same snapshot.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `results` | [`InvocationResult`](#invocationresult)[] | yes |  |
| `stateBlockHeight` | decimal string | yes | Canonical decimal block height in the inclusive range 0 to 9223372036854775807. |

### `SimulationTrace`

Call tree of one simulated invocation, from a local development node.

`frames` lists every invocation frame in call order. Frame 0 is the simulated invocation; every other frame names its caller in `parent`, and the caller's `invoke` system call names it in `outputs.childFrame`.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `frames` | [`TraceFrame`](#traceframe)[] | yes |  |

### `StorageCosts`

Storage collateral in native-token base units. Each decimal amount retains the width of its protocol field; these prices are unrelated to gas burning.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `authPerKeyCost` | [`DecimalU64`](#decimalu64) | yes |  |
| `balanceCost` | [`DecimalU64`](#decimalu64) | yes |  |
| `baseContractDeploymentCost` | [`DecimalU64`](#decimalu64) | yes |  |
| `baseDataItemCost` | [`DecimalU64`](#decimalu64) | yes |  |
| `bytestringCostPerByte` | decimal string | yes | Canonical unsigned-32 decimal amount. |
| `contractDeploymentCostPerByte` | [`DecimalU64`](#decimalu64) | yes |  |
| `rcqCostPerEntry` | [`DecimalU64`](#decimalu64) | yes |  |
| `replayCacheCostPerEntry` | [`DecimalU64`](#decimalu64) | yes |  |

### `StorageFlagsInputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `flags` | integer (uint32) | yes |  |
| `key` | hex string | yes |  |

### `StorageFlagsOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `flags` | integer (uint32) | yes |  |

### `StorageItem`

Known storage projections. Unsupported variants never imply item absence.

| `kind` | Other fields |
| --- | --- |
| `"nonnegativeInt"` | `value`: decimal string |
| `"bytestring"` | `bytes`: hex string |
| `"authData"` | none |
| `"retrocausalQueue"` | none |
| `"replayCacheEntry"` | none |
| `"deployedContract"` | `contractType`: integer, `hash`: [`Base58_SHA256Hash`](#base58_sha256hash), `size`: integer (uint32) |
| `"unknown"` | `typeId`: integer |

### `StorageKeyInputs`

A contract-data storage key.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `key` | hex string | yes |  |

### `StorageResult`

Storage at a committed snapshot. The item member is required, even if null.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `item` | [`StorageItem`](#storageitem) \| null | yes |  |
| `stateBlockHeight` | decimal string | yes | Canonical decimal block height in the inclusive range 0 to 9223372036854775807. |

### `StorageWrite`

One storage write held by a frame.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `address` | [`Base58_ContractAddress`](#base58_contractaddress) | yes |  |
| `delta` | [`TraceStorageDelta`](#tracestoragedelta) | yes |  |
| `flags` | integer (uint32) | yes | Storage delta flag bits. |
| `key` | [`TraceStorageKey`](#tracestoragekey) | yes |  |

### `SyscallCall`

A system call's inputs and the outputs the executor recorded. `outputs` is null when it recorded none: a call that did not complete, and often one without outputs, such as `logEvent`. Read completion from the status codes. `other` is a system call this release cannot describe; only its number is kept.

| `syscall` | Other fields |
| --- | --- |
| `"sha256"` | `inputs`: [`Sha256Inputs`](#sha256inputs), `outputs?`: [`Sha256Outputs`](#sha256outputs) \| null |
| `"getMsgSender"` | `inputs`: [`NoFields`](#nofields), `outputs?`: [`GetMsgSenderOutputs`](#getmsgsenderoutputs) \| null |
| `"getCalldataLen"` | `inputs`: [`NoFields`](#nofields), `outputs?`: [`GetCalldataLenOutputs`](#getcalldatalenoutputs) \| null |
| `"getCalldata"` | `inputs`: [`NoFields`](#nofields), `outputs?`: [`GetCalldataOutputs`](#getcalldataoutputs) \| null |
| `"consoleLog"` | `inputs`: [`ConsoleLogInputs`](#consoleloginputs), `outputs?`: [`NoFields`](#nofields) \| null |
| `"invoke"` | `inputs`: [`InvokeInputs`](#invokeinputs), `outputs?`: [`InvokeOutputs`](#invokeoutputs) \| null |
| `"return"` | `inputs`: [`ReturnInputs`](#returninputs), `outputs?`: [`NoFields`](#nofields) \| null |
| `"getReturnedBuffer"` | `inputs`: [`NoFields`](#nofields), `outputs?`: [`GetReturnedBufferOutputs`](#getreturnedbufferoutputs) \| null |
| `"exit"` | `inputs`: [`NoFields`](#nofields), `outputs?`: [`NoFields`](#nofields) \| null |
| `"getDeployAddress"` | `inputs`: [`GetDeployAddressInputs`](#getdeployaddressinputs), `outputs?`: [`GetDeployAddressOutputs`](#getdeployaddressoutputs) \| null |
| `"deployContract"` | `inputs`: [`DeployContractInputs`](#deploycontractinputs), `outputs?`: [`DeployContractOutputs`](#deploycontractoutputs) \| null |
| `"getSourceTransactionHash"` | `inputs`: [`NoFields`](#nofields), `outputs?`: [`GetSourceTransactionHashOutputs`](#getsourcetransactionhashoutputs) \| null |
| `"verifySignature"` | `inputs`: [`VerifySignatureInputs`](#verifysignatureinputs), `outputs?`: [`NoFields`](#nofields) \| null |
| `"bytestringGetLen"` | `inputs`: [`StorageKeyInputs`](#storagekeyinputs), `outputs?`: [`BytestringGetLenOutputs`](#bytestringgetlenoutputs) \| null |
| `"bytestringGet"` | `inputs`: [`StorageKeyInputs`](#storagekeyinputs), `outputs?`: [`BytestringOutputs`](#bytestringoutputs) \| null |
| `"bytestringSet"` | `inputs`: [`BytestringSetInputs`](#bytestringsetinputs), `outputs?`: [`NoFields`](#nofields) \| null |
| `"nonnegativeIntGet"` | `inputs`: [`NonnegativeIntGetInputs`](#nonnegativeintgetinputs), `outputs?`: [`NonnegativeIntGetOutputs`](#nonnegativeintgetoutputs) \| null |
| `"nonnegativeIntSetAdd"` | `inputs`: [`NonnegativeIntSetAddInputs`](#nonnegativeintsetaddinputs), `outputs?`: [`NoFields`](#nofields) \| null |
| `"deleteObject"` | `inputs`: [`StorageKeyInputs`](#storagekeyinputs), `outputs?`: [`NoFields`](#nofields) \| null |
| `"getCurrentAddress"` | `inputs`: [`NoFields`](#nofields), `outputs?`: [`AddressOutputs`](#addressoutputs) \| null |
| `"retrocausalQueueInsert"` | `inputs`: [`QueueEntryInputs`](#queueentryinputs), `outputs?`: [`NoFields`](#nofields) \| null |
| `"retrocausalQueueConsume"` | `inputs`: [`RetrocausalQueueConsumeInputs`](#retrocausalqueueconsumeinputs), `outputs?`: [`QueueEntryOutputs`](#queueentryoutputs) \| null |
| `"getTransactionStatistics"` | `inputs`: [`GetTransactionStatisticsInputs`](#gettransactionstatisticsinputs), `outputs?`: [`GetTransactionStatisticsOutputs`](#gettransactionstatisticsoutputs) \| null |
| `"changePublicKeyRegistration"` | `inputs`: [`ChangePublicKeyRegistrationInputs`](#changepublickeyregistrationinputs), `outputs?`: [`NoFields`](#nofields) \| null |
| `"logEvent"` | `inputs`: [`LogEventInputs`](#logeventinputs), `outputs?`: [`NoFields`](#nofields) \| null |
| `"getAuthClaim"` | `inputs`: [`NoFields`](#nofields), `outputs?`: [`GetAuthClaimOutputs`](#getauthclaimoutputs) \| null |
| `"sha256Update"` | `inputs`: [`Sha256UpdateInputs`](#sha256updateinputs), `outputs?`: [`NoFields`](#nofields) \| null |
| `"sha256Finalize"` | `inputs`: [`Sha256IndexInputs`](#sha256indexinputs), `outputs?`: [`Sha256Outputs`](#sha256outputs) \| null |
| `"writeAddressRequiredWeight"` | `inputs`: [`WriteAddressRequiredWeightInputs`](#writeaddressrequiredweightinputs), `outputs?`: [`NoFields`](#nofields) \| null |
| `"getBlockHeight"` | `inputs`: [`NoFields`](#nofields), `outputs?`: [`GetBlockHeightOutputs`](#getblockheightoutputs) \| null |
| `"retrocausalQueuePeekLen"` | `inputs`: [`StorageKeyInputs`](#storagekeyinputs), `outputs?`: [`LengthOutputs`](#lengthoutputs) \| null |
| `"mintAuthToken"` | `inputs`: [`MintAuthTokenInputs`](#mintauthtokeninputs), `outputs?`: [`MintAuthTokenOutputs`](#mintauthtokenoutputs) \| null |
| `"consumeAuthToken"` | `inputs`: [`ConsumeAuthTokenInputs`](#consumeauthtokeninputs), `outputs?`: [`ConsumeAuthTokenOutputs`](#consumeauthtokenoutputs) \| null |
| `"sha256Copy"` | `inputs`: [`Sha256CopyInputs`](#sha256copyinputs), `outputs?`: [`NoFields`](#nofields) \| null |
| `"getNetworkHash"` | `inputs`: [`NoFields`](#nofields), `outputs?`: [`GetNetworkHashOutputs`](#getnetworkhashoutputs) \| null |
| `"getBlockTimepoint"` | `inputs`: [`NoFields`](#nofields), `outputs?`: [`GetBlockTimepointOutputs`](#getblocktimepointoutputs) \| null |
| `"setStorageFlags"` | `inputs`: [`StorageFlagsInputs`](#storageflagsinputs), `outputs?`: [`NoFields`](#nofields) \| null |
| `"getStorageFlags"` | `inputs`: [`StorageKeyInputs`](#storagekeyinputs), `outputs?`: [`StorageFlagsOutputs`](#storageflagsoutputs) \| null |
| `"clearStorageFlags"` | `inputs`: [`StorageKeyInputs`](#storagekeyinputs), `outputs?`: [`NoFields`](#nofields) \| null |
| `"ristretto255Msm"` | `inputs`: [`Ristretto255MsmInputs`](#ristretto255msminputs), `outputs?`: [`Ristretto255MsmOutputs`](#ristretto255msmoutputs) \| null |
| `"u256Sqrt"` | `inputs`: [`U256SqrtInputs`](#u256sqrtinputs), `outputs?`: [`U256SqrtOutputs`](#u256sqrtoutputs) \| null |
| `"u256MulDivRem"` | `inputs`: [`U256MulDivRemInputs`](#u256muldivreminputs), `outputs?`: [`U256MulDivRemOutputs`](#u256muldivremoutputs) \| null |
| `"u128MulDivRem"` | `inputs`: [`U128MulDivRemInputs`](#u128muldivreminputs), `outputs?`: [`U128MulDivRemOutputs`](#u128muldivremoutputs) \| null |
| `"getContractHash"` | `inputs`: [`GetContractHashInputs`](#getcontracthashinputs), `outputs?`: [`GetContractHashOutputs`](#getcontracthashoutputs) \| null |
| `"outboundQueueInsert"` | `inputs`: [`OutboundQueueInsertInputs`](#outboundqueueinsertinputs), `outputs?`: [`NoFields`](#nofields) \| null |
| `"other"` | `number`: integer (uint32) |

### `SyscallTrace`

One system call with its gas and outcome.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `call` | [`SyscallCall`](#syscallcall) | yes |  |
| `gasRemainingAtEnd` | [`DecimalU64`](#decimalu64) | yes |  |
| `gasRemainingAtStart` | [`DecimalU64`](#decimalu64) | yes |  |
| `hostErrorCode` | integer | yes | Host function error code. 0 means control returned to the contract; any other value ended the frame. |
| `returnCode` | integer \| null | yes | Code returned to the contract when `hostErrorCode` is 0, else null. |

### `TopicFilter`

All topic positions must match; any listed value can match within a position. Omission and empty lists are equivalent wildcards.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `topic0` | hex string[] (at most 5) | no |  |
| `topic1` | hex string[] (at most 5) | no |  |
| `topic2` | hex string[] (at most 5) | no |  |

The server rejects unknown fields.

### `TraceAuthClaim`

The authorization claim a contract read. `other` carries a claim kind this release cannot describe as XDR `AuthClaim` bytes.

| `kind` | Other fields |
| --- | --- |
| `"sourceAddress"` | `allowedKeys`: integer (uint32), `requiredWeight`: integer (uint32) |
| `"pubkeySignature"` | `accountNonce`: [`DecimalU64`](#decimalu64), `pubkeyHash`: [`Base58_PublicKeyHash`](#base58_publickeyhash) |
| `"other"` | `xdr`: hex string |

### `TraceFrame`

One contract invocation and everything it did.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `address` | [`Base58_ContractAddress`](#base58_contractaddress) | yes |  |
| `calldata` | hex string | yes |  |
| `commitConflicts` | [`ConflictDiagnostic`](#conflictdiagnostic)[] | yes | Two-phase-commit conflicts reported for this frame; usually empty. |
| `depth` | integer (uint32) | yes | Number of calling frames above this one; 0 for the simulated invocation. |
| `entrypoint` | hex string | yes | 8-byte entrypoint identifier. |
| `gasLimit` | [`DecimalU64`](#decimalu64) | yes |  |
| `parent` | integer (uint32) \| null | yes | Index of the calling frame, or null for the simulated invocation. |
| `status` | [`InvocationOutput`](#invocationoutput) | yes | How the frame ended. |
| `storageWrites` | [`StorageWrite`](#storagewrite)[] | yes | Storage writes the frame held when it ended. A frame that faults or aborts still reports them, but they are not applied to its caller. |
| `syscalls` | [`SyscallTrace`](#syscalltrace)[] | yes | System calls in the order the frame made them. |

### `TraceStorageDelta`

The change a storage write makes. `retrocausalQueue` and `authDataChange` carry XDR `RetrocausalQueueDelta` and `AuthDataChangeArgs` bytes; `other` carries a delta kind this release cannot describe as XDR `StorageDelta` bytes.

| `kind` | Other fields |
| --- | --- |
| `"bytestringSet"` | `value`: hex string |
| `"nonnegativeIntSetAdd"` | `addValue`: [`DecimalI128`](#decimali128), `setValue`: [`DecimalI128`](#decimali128) |
| `"nonnegativeIntAdd"` | `addValue`: [`DecimalI128`](#decimali128) |
| `"delete"` | none |
| `"retrocausalQueue"` | `xdr`: hex string |
| `"authDataChange"` | `xdr`: hex string |
| `"deployContract"` | `contractHash`: [`Base58_SHA256Hash`](#base58_sha256hash), `contractSize`: integer (uint32), `contractType`: integer |
| `"consumeUniquifier"` | `expiryHeight`: decimal string, `nonce`: [`DecimalU64`](#decimalu64) |
| `"other"` | `xdr`: hex string |

### `TraceStorageKey`

The storage slot a write targets. `other` carries a key kind this release cannot describe as XDR `StorageKey` bytes.

| `kind` | Other fields |
| --- | --- |
| `"contractData"` | `key`: hex string |
| `"freeNativeTokenBalance"` | none |
| `"authData"` | none |
| `"metadata"` | none |
| `"replayCache"` | none |
| `"outboundQueue"` | none |
| `"other"` | `xdr`: hex string |

### `TransactionInputResult`

Retained committed input. Unavailable does not prove nonexecution or nonexistence. The hash covers exactly transactionXdr, not signatures or proposal data. Availability says nothing about execution success. Bodies above 4 MiB are not served.

| `status` | Other fields |
| --- | --- |
| `"available"` | `blockHeight`: decimal string, `transactionHash`: [`TxHash`](#txhash), `transactionXdr`: hex string |
| `"unavailable"` | none |

### `TransactionReceipt`

A committed receipt. Existence does not imply successful execution.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `blockHeight` | decimal string | yes | Canonical decimal block height in the inclusive range 0 to 9223372036854775807. |
| `events` | [`EmittedEvent`](#emittedevent)[] | yes |  |
| `execution` | [`ReceiptExecution`](#receiptexecution) | yes |  |
| `gasUsed` | [`DecimalU64`](#decimalu64) | yes | Metered work, not a fee or token burn. |
| `transactionHash` | [`TxHash`](#txhash) | yes |  |

### `TransactionRef`

Committed transaction reference; contains neither its body nor execution.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `blockHeight` | decimal string | yes | Canonical decimal block height in the inclusive range 0 to 9223372036854775807. |
| `transactionHash` | [`TxHash`](#txhash) | yes |  |

### `TransactionRefPage`

References for root-address history or one exact block. Request context determines ordering, membership and the meaning of the serving bounds.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `latestIndexedBlockHeight` | decimal string | yes | Canonical decimal block height in the inclusive range 0 to 9223372036854775807. |
| `nextCursor` | hex string \| null | yes |  |
| `oldestIndexedBlockHeight` | decimal string | yes | Canonical decimal block height in the inclusive range 0 to 9223372036854775807. |
| `transactions` | [`TransactionRef`](#transactionref)[] | yes |  |

### `TransactionResult`

Both halves of one indexed transaction read. `receipt` means exactly what `getTransactionReceipt` returns, and `input` exactly what `getTransactionInput` returns, including the 4 MiB body limit. A result is returned only when both halves pass their own method's checks; otherwise the whole call fails.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `input` | [`TransactionInputResult`](#transactioninputresult) | yes |  |
| `receipt` | [`TransactionReceipt`](#transactionreceipt) \| null | yes |  |

### `TransactionStatus`

Retained transaction observations. No negative status proves nonexecution.

| `status` | Other fields |
| --- | --- |
| `"pending"` | `recentFailure?`: [`RecentAttemptFailure`](#recentattemptfailure) |
| `"committed"` | `blockHeight`: decimal string |
| `"retry"` | `error`: [`SchedulerError`](#schedulererror), `recentFailure?`: [`RecentAttemptFailure`](#recentattemptfailure) |
| `"dropped"` | `error`: [`SchedulerError`](#schedulererror), `recentFailure?`: [`RecentAttemptFailure`](#recentattemptfailure) |
| `"recentFailure"` | `attemptBlockHeight`: decimal string, `cause`: [`FailureCause`](#failurecause) |
| `"unknown"` | none |
| `"other"` | none |

### `TxHash`

Canonical transaction hash: `sha256(xdr_serialize(signed_tx.tx))`. Covers the inner Transaction body (not signatures), matching the scheduler's lookup key and the indexer's primary key.

Serializes as an unprefixed, case-sensitive base58 string encoding 32 bytes.

Type: [`Base58_SHA256Hash`](#base58_sha256hash)

### `U128MulDivRemInputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `a` | [`DecimalU128`](#decimalu128) | yes |  |
| `b` | [`DecimalU128`](#decimalu128) | yes |  |
| `divisor` | [`DecimalU128`](#decimalu128) | yes |  |

### `U128MulDivRemOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `quotientHi` | [`DecimalU128`](#decimalu128) | yes |  |
| `quotientLo` | [`DecimalU128`](#decimalu128) | yes |  |
| `remainder` | [`DecimalU128`](#decimalu128) | yes |  |

### `U256MulDivRemInputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `a` | hex string | yes |  |
| `b` | hex string | yes |  |
| `divisor` | hex string | yes |  |

### `U256MulDivRemOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `quotientHi` | hex string | yes |  |
| `quotientLo` | hex string | yes |  |
| `remainder` | hex string | yes |  |

### `U256SqrtInputs`

A 256-bit unsigned integer as 32 little-endian bytes.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `value` | hex string | yes |  |

### `U256SqrtOutputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `root` | [`DecimalU128`](#decimalu128) | yes |  |

### `VerifySignatureInputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `message` | hex string | yes |  |
| `publicKey` | hex string | yes |  |
| `scheme` | integer | yes |  |
| `signature` | hex string | yes |  |

### `VersionInfo`

Native wire compatibility and configured capability metadata. Diagnostic release fields are not codec selectors and are omitted when unavailable.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `bundleManifestDigest` | string | no |  |
| `commitHash` | string | no |  |
| `implementation` | string | yes |  |
| `platformVersion` | string | no |  |
| `releaseVersion` | string | no |  |
| `supportedMethods` | string[] | yes |  |
| `wireFormat` | string | yes |  |

### `WriteAddressRequiredWeightInputs`

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `requiredWeight` | integer (uint32) | yes |  |

## Error data types

These types occur only in error `data`.

### `AttemptAdmission`

Evidence for this submission attempt, never proof about an earlier attempt.

Type: `"notAttempted"` | `"rejected"` | `"unknown"`

### `BackendDataInvalidReason`

Evidence-backed refinements; omission conveys no finer classification.

Type: `"invalidEncoding"` | `"invalidCardinality"` | `"unsupportedValue"` | `"inconsistentResult"`

### `ExecutorBoundDetail`

Existing executor-bound diagnostic fields, with native numeric constraints.

| `reason` | Other fields |
| --- | --- |
| `"tooManyContracts"` | `attached`: integer (uint32), `max`: integer (uint32) |
| `"contractTooLarge"` | `index`: integer (uint32), `maxBytes`: integer (uint32), `sizeBytes`: integer (uint32) |
| `"duplicateContract"` | `firstIndex`: integer (uint32), `index`: integer (uint32) |
| `"rv32MemoryTooLarge"` | `index`: integer (uint32), `maxBytes`: integer (uint32), `memoryBytes`: integer (uint32) |
| `"rv32CodeTooLarge"` | `codeBytes`: integer (uint32), `index`: integer (uint32), `maxBytes`: integer (uint32) |
| `"gasLimitTooHigh"` | `gasLimit`: [`DecimalU64`](#decimalu64), `maxGas`: [`DecimalU64`](#decimalu64) |

### `FundingAttemptStoppedData`

Retained funding evidence. A stop does not establish nonexecution.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `receipt` | [`TransactionReceipt`](#transactionreceipt) | no |  |
| `serviceCode` | [`ServiceCode`](#servicecode) | no |  |
| `signedTransaction` | hex string | no |  |
| `transactionHash` | [`TxHash`](#txhash) | no |  |

### `FundingCause`

Recognized stop retained inside unresolved local funding evidence.

| `kind` | Other fields |
| --- | --- |
| `"fundingAttemptStopped"` | fields of [`FundingAttemptStoppedData`](#fundingattemptstoppeddata) |

### `HistoryUnavailableReason`

Evidence-backed refinements; omission conveys no finer classification.

Type: `"outsideRetention"`

### `InvalidCursorReason`

Evidence-backed refinements; omission conveys no finer classification.

Type: `"malformed"` | `"unsupportedVersion"` | `"queryMismatch"`

### `InvalidParamsReason`

Evidence-backed refinements; omission conveys no finer classification.

Type: `"missingField"` | `"unknownField"` | `"invalidType"` | `"invalidFormat"` | `"outOfRange"` | `"conflictingFields"` | `"invalidValue"`

### `ReceiptObservation`

Independently validated commitment identity; no partial receipt payload.

| Field | Type | Required | Description |
| --- | --- | --- | --- |
| `blockHeight` | decimal string | yes | Canonical decimal block height in the inclusive range 0 to 9223372036854775807. |
| `transactionHash` | [`TxHash`](#txhash) | yes |  |

### `ServiceCode`

Bounded service diagnostic, not a message or a recovery decision. The native contract limits producer codes to 128 Unicode scalar values.

Type: string

Constraints: length 1 to 128

### `TransactionInvalidReason`

Evidence-backed refinements; omission conveys no finer classification.

Type: `"invalidEncoding"` | `"malformedTransaction"` | `"invalidAuthEnvelope"` | `"transactionTooLarge"` | `"executorBoundViolation"`

### `TransactionRejectedReason`

Evidence-backed refinements; omission conveys no finer classification.

Type: `"expired"` | `"authenticationRejected"`
