# Changelog

## Unreleased

### Protocol 0.90.0 and Rust SDK

The gateway, faucet and CLI use protocol 0.90.0. Run the gateway with a
matching hogd build (`hogp/7d8c77d580d5196`).

The CLI defaults to hog-devnode 0.1.38-rc.8. A saved selection of an earlier
version causes a protocol mismatch at startup. Run
`thruput toolchain use 0.1.38-rc.8` to replace it. Update or remove any binary
override, which takes precedence over that selection.

New contract projects pin Rust SDK 0.68.0-rc.9. Use the same SDK version in
existing projects that share XDR types with the new client or testkit.

## 0.50.0-rc.5

### Protocol 0.88.0 and Rust SDK

The gateway, faucet and CLI use protocol 0.88.0. Run the gateway with a
matching hogd build (`hogp/86a6bc16101785e`). 0.88.0 changes only messages
between validators, so the JSON-RPC wire format stays the same.

The CLI defaults to hog-devnode 0.1.38-rc.7. A saved selection of an earlier
version causes a protocol mismatch at startup. Run
`thruput toolchain use 0.1.38-rc.7` to replace it. Update or remove any binary
override, which takes precedence over that selection.

New contract projects pin Rust SDK 0.68.0-rc.7. Use the same SDK version in
existing projects that share XDR types with the new client or testkit.

### Token history

`thruput token transfers` reads ERC20 and Token transfers, mints and burns
in the same page. Participant filters and cursors apply to both standards.
Omit `--cursor` on the first run after upgrading because the node rejects
cursors from the ERC20-only query.

## 0.50.0-rc.4

### Protocol 0.87.0 and Rust SDK

The gateway, faucet and CLI use protocol 0.87.0. Run the gateway with a
matching hogd build (`hogp/eeacb62bddfba45`).

The CLI defaults to hog-devnode 0.1.38-rc.6. A saved selection of an earlier
version causes a protocol mismatch at startup. Run
`thruput toolchain use 0.1.38-rc.6` to replace it. Update or remove any binary
override, which takes precedence over that selection.

New contract projects pin Rust SDK 0.68.0-rc.6. Use the same SDK version in
existing projects that share XDR types with the new client or testkit.

### Event filters take at most 5 values per topic position

Wire format 14.12.0 lowers the limit from 16 to 5, because hogd's indexer now
rejects longer lists. Split a query that needs more.

### Overflow checks in new contracts

New contract projects build their release profile with
`overflow-checks = true`. An overflowing integer operator, `abs` or negation,
including on `U256` and `I256`, now traps on-chain, as it panics in a native
test, instead of wrapping. With an SDK that includes
thruputchain/thruput-sdk-rs#701 and `thruput-xdrs` 0.21.4, the checks add
about 0.5% to code size. To opt an existing project in, set
`overflow-checks = true` under `[profile.release]` in its
`.cargo/config.toml`. `as` casts still truncate; use `T::try_from(x)` for a
conversion that might not fit.

### Cast lints in new contracts

New contract projects warn, through `[lints.clippy]` in `Cargo.toml`, on `as`
casts that can truncate, wrap or lose a sign (`cast_possible_truncation`,
`cast_possible_wrap`, `cast_sign_loss`). Convert with `T::try_from(x)` and
handle the error, or mark a cast that provably fits with `#[expect]`. The
counter template's `get` now throws `CounterError::TooLarge` when the count
does not fit a `u64`, instead of truncating it. To opt an existing project in,
copy the `[lints.clippy]` table from a new project.

### Simulation call trees on the local node

On a local development node, `simulateInvocation` results and each
`simulateInvocations` result include `trace`: every invocation frame in call
order, with its system calls and their inputs and outputs, gas, storage
writes, status and the frames it called. Production nodes never return a
trace. A response's traces share a 4 MiB JSON budget, in input order; once a
trace does not fit, it and any later ones are omitted, and only the node log
says so.

### Block transaction count

`getBlockByHeight` results include `transactionCount`, a decimal string: the
number of transactions committed at that height, as the indexer reports it.
It is not part of the consensus value, so `blockHash` verification is
unchanged.

Both additions are wire format 14.11.0.

### TypeScript bindings

`thruput codegen ts` exposes the standard Token, Nft and InterfaceDiscovery
interfaces without the `Thruput` prefix when the short names are available.
Method descriptors and entrypoint IDs still use the full wire names.

## 0.50.0-rc.3

### Protocol 0.85.0 and Rust SDK

The gateway, faucet and CLI use protocol 0.85.0. Run the gateway with a
matching hogd build (`hogp/be906baf61f221c`).

The CLI defaults to hog-devnode 0.1.38-rc.5. A saved rc.4 selection causes a
protocol mismatch at startup. Run `thruput toolchain use 0.1.38-rc.5` to
replace an older selection. Update or remove any binary override, which
takes precedence over that selection.

New contract projects pin Rust SDK 0.68.0-rc.5. Use the same SDK version
in existing projects that share XDR types with the new client or testkit.

If you import view types through `thruput_client::xdr::view` or
`thruput_testkit::xdr::view`, add `thruput-trace = "=0.85.0"` and import
them from `thruput_trace::view`. When constructing a `TransactionViewResult`
without a trace, set `trace: None`. Existing JSON-RPC response shapes
are unchanged.

### Combined transaction read

Wire format 14.10.0 adds `getTransaction`. It returns
`{ "receipt": TransactionReceipt | null, "input": TransactionInputResult }`
for one `transactionHash` in a single indexer lookup. Each field matches
the result of `getTransactionReceipt` or `getTransactionInput`, respectively.
If either result fails validation, the whole call fails.

## 0.50.0-rc.2

New `counter-app` projects pin `@thruputchain/client` 0.33.0 and
`@thruputchain/protocol` and `@thruputchain/contract-spec` 0.23.0.
These versions support the contract specs and block headers used by the
0.50.0 release candidates.

The Cargo lockfile replaces yanked versions of `serde` and `pin-project-lite`.

## 0.50.0-rc.1

### Never-funded senders

`sendTransaction` now rejects a never-funded sender immediately with
`transactionRejected` (`-32001`) and the scheduler diagnostic
`insufficientNativeTokens` (4). Fund the sender with native tokens to pay
for gas before submitting again.

### Contract specs and Rust SDK

New contract projects pin Rust SDK 0.68.0-rc.3. The CLI uses protocol crates
0.80.0 and hog-devnode 0.1.38-rc.4, which records each block's outbound
messages. If you pinned an earlier runtime, run
`thruput toolchain use 0.1.38-rc.4` before starting the node. Earlier versions
use an incompatible protocol.

Rebuild contracts and regenerate bindings. The CLI reads raw spec v7,
final ELF spec v4 and embedded schema 3. Regenerate standalone `.spec.xdr`
files too, as they have no version header.

`thruput inspect` shows string limits in UTF-8 bytes. The CLI checks these
limits on input and output. Generated TypeScript bindings keep the `string`
type and include `max_len` in the spec. In `.spec.json` v2, zero permits
only an empty string and `4294967295` means unbounded. Byte sequences use
U8 vectors or arrays and keep their packed encoding.

### Block hash verification

`getBlockByHeight` includes `outboundHash` so clients can reconstruct the consensus
value and verify `blockHash`. Wire format 14.9.0.

### CLI address format

Use `--address-format strkey` to show account and contract addresses as `Z`
StrKeys, including in confirmation prompts. Set the default for all profiles
with `thruput config set address-format strkey`. JSON output and saved
addresses still use base58.

- **Breaking:** with `--json`, `config set`, `config unset` and `config use`
  report `data.schemaVersion` 2. `profile` is absent when the field is the
  global `address-format`. Other output is unchanged.
- An invalid `address_format` in the global config gives a warning, and
  addresses show as base58.

### Post-quantum TLS key exchange

HTTPS connections from the tools offer the hybrid post-quantum key exchange
`X25519MLKEM768` first, falling back to classical groups for servers without it.

- `thruput`, `thruput-faucet` and `thruput-testkit` install aws-lc-rs as the
  process TLS provider before building an HTTPS client. Before, building a
  JSON-RPC client over HTTPS installed *ring*, which has no post-quantum key
  exchange: the faucet's and testkit's RPC connections, and any HTTPS client
  built later in the same process, offered only classical groups.
- An application that embeds `thruput-json-rpc-client` calls
  `thruput_json_rpc_client::install_crypto_provider()` before building its
  first HTTPS transport to get the same behavior. Call it once: it panics if a
  TLS provider is already installed, as one is after an HTTPS transport has
  been built.
- The OTLP trace exporter in `hog-gateway` and `thruput-faucet` uses aws-lc-rs
  instead of *ring* for `https` collector endpoints.
- Tools build with `rustls` 0.23.48, whose aws-lc-rs provider prefers
  post-quantum key exchange whatever crate features are enabled.

### The default sender is the nonce-zero account

**Breaking:** with no default wallet selected, `transfer`, `call` and `deploy`
send from the key's nonce-zero native account. Saved wallets no longer change
the sender.

- Before, a key that owned exactly one saved wallet sent from that wallet, and
  a key that owned several failed with `saved_wallet_ambiguous`. That error
  code is removed.
- `wallet create` no longer sets `default_wallet`. To send from a saved wallet,
  run `thruput wallet use <NAME>` or pass the command's wallet option. This
  includes a profile that relied on one saved wallet, such as an untyped legacy
  binding.
- A key name as an address target, as in `thruput airdrop alice`, means the
  key's nonce-zero account unless a saved wallet or contract alias has that
  name.
- `thruput config unset default-wallet --profile <NAME>` clears the selection,
  and `config set` accepts `default-wallet` too. Inside a project, add
  `--project` or `--global`. A project profile inherits the global value, so
  clear both layers if both set it.

### Vanity addresses

`thruput vanity` searches offline for a native wallet or contract address that
matches a Base58 `--prefix`, `--suffix`, or both.

- `thruput vanity wallet --key <KEY>` keeps an existing Ed25519 key and
  searches its account nonces. `thruput vanity contract --deployer <ADDRESS>
  --artifact <PATH>` searches deployment nonces for one deployer and artifact.
  No keys are generated.
- `--ignore-case` matches letters in either case, `--threads` sets the worker
  count, and `--max-attempts` caps the search.
- `--json` writes a match file that holds only public data.
  `thruput wallet create --name <NAME> --vanity <MATCH_JSON>` saves the matched
  account, and `thruput deploy --vanity <MATCH_JSON>` deploys at the matched
  address. Both verify the match first.
- Patterns and search output are Base58.

### Gateway scheduler reconnect

**Breaking for operators:** `hog-gateway` drops the `scheduler_reconnect_grace_ms`
config key and the `--scheduler-reconnect-grace-ms` flag. The gateway rejects
unknown keys and flags, so remove both before upgrading.

After it connects to a scheduler, at startup or on reconnect, the gateway now
probes the tip on the next health check instead of waiting 30 seconds. It still
publishes the connection only after the probe validates it.

### Other changes

- Receipts, simulations and `getEvents` no longer validate the layout of hogd
  events, so one malformed event no longer fails the whole response with
  `InvalidEncoding`. hogd cannot produce such an event.
- `thruput node --help` shows `--hog-devnode-binary <PATH_TO_DEVNODE_BINARY>`
  instead of an environment variable name.

## 0.49.1

### TypeScript bindings for generic types

`thruput codegen ts` generates bindings for a spec that uses generic types,
`Encoded` or `AnyOf`, which 0.49.0 rejects.

- TypeScript bindings declare generic types as TypeScript generics, such as
  `Operation<T>`, and write `Encoded<T>` as `T` (`Uint8Array` when `T` is
  `Opaque`). As for any bytes, the `Uint8Array` is the contents, `cxs(T)`: the
  codec writes the length prefix, as serializing a `BytesM` does. A token of
  one of several payload types is
  `SignedToken<AnyOf<{ Grant: Grant; Revoke: Revoke }>>`; narrow a returned
  one with `returnedToken(call).as("Grant")`.
- A binding for a contract whose `SignedOp.execute_signed_op` takes
  `op: Operation<T>` exports `signedOperation`, which signs a `T` request with
  no type name or definitions passed by hand.
- `thruput build` no longer warns about a spec that uses them.

### Other changes

- Tools build with fewer dependencies: file locks use the standard library
  instead of `fs2`, the node supervisor calls `libc` instead of `nix`, and
  unused dependencies are dropped. Behavior is unchanged.

## 0.49.0

### hog-devnode 0.1.38-rc.2, protocol 0.73.0 and SDK 0.67.0

The managed runtime is now hog-devnode 0.1.38-rc.2. Tools move to protocol
crates 0.73.0 and SDK 0.67.0 to match it.

- `thruput node` installs 0.1.38-rc.2 on first start unless it runs offline.
  A runtime pinned to 0.1.38-rc.1 or earlier no longer starts, because it uses
  an earlier protocol. Select 0.1.38-rc.2 with `thruput toolchain use`.
- New projects pin SDK 0.67.0. It writes the spec format below, renames
  `CodeHash` to `ContractHash`, and adds the `GetContractHash` syscall, which
  returns the code hash of the contract at an address.
- The counter app pins `@thruputchain/client` 0.31.0, with
  `@thruputchain/protocol` and `contract-spec` 0.22.0. Its generated bindings
  use the new spec format, which earlier clients cannot type.
- The protocol raises the default maximum bytestring length from 1024 to
  4096 bytes.

### Generic contract types in the spec

The CLI reads the contract spec format that records generic types, so a
`SignedOp` contract's spec names its request and grant types. Build with an SDK
release that writes this format.

- `thruput build` reads raw spec format 6 and writes the finalized spec section
  `thruputspecv3`. The artifact's embedded spec schema is now 2. `thruput
  inspect` reports a contract deployed with schema 1 as `unsupportedSchema`
  until it is redeployed; its calls still work.
- A spec that breaks the format's rules for generic types and the `Encoded`,
  `Opaque` and `AnyOf` kinds is rejected when it is read.
- `thruput call` encodes and decodes generic types. An `Encoded<T>` value is
  written as the value of `T`, and as hex bytes when `T` is `Opaque`.
- `thruput inspect` shows generic types with their arguments, such as
  `Operation<WalletRequest>` and `SignedToken<AnyOf<(Grant, Permit)>>`.
- TypeScript bindings do not support generic types, `Encoded` or `AnyOf` yet.
  `thruput build` warns, and `thruput codegen ts` fails, for a spec that uses
  them.

### Scheduler errors have names

A `retry` or `dropped` transaction status now names its scheduler error, so an
app can tell why the network did not include a transaction without the
protocol's numeric enums. Wire format 14.8.0.

```json
{ "source": "scheduler", "code": 4, "name": "insufficientNativeTokens" }
```

- `name` is set for the scheduler codes `capacity`,
  `nativeTokenAgeUnavailable`, `expired` and `insufficientNativeTokens`, and
  for the executor codes `nonDeterministicError`, `validationFailure`,
  `malformedTransaction`, `systemError` and `unrecoverable`. Other codes have
  no `name`. `code` is unchanged.
- Error data that carries a scheduler `error` gets the same field.
- A name is a vocabulary value: a Rust reader treats a name from a newer server
  as unsupported, as it does other new vocabulary values.
- In Rust, `responses::SchedulerError` is now an enum tagged by `source`, with
  `SchedulerErrorName` and `ExecutorErrorName`. `SchedulerErrorSource` is
  removed. The JSON shape gets only the added field.
- An unknown `source` is now kept whole as an unsupported value, as other
  tagged values are, and is no longer checked for `code`.

### Other changes

- Projects from `thruput new --template counter` test transactions that share
  a block: increments all land, and decrements must fit the value the block
  started with, so the runtime leaves out one that would not.
- `thruput-signing` builds with `curve25519-dalek` 5.1.0, which fixes
  RUSTSEC-2026-0620 (wrong scalar multiplication results in the AVX-512
  backend).
- Tools build with `serde_json` 1.0.157, which fixes RUSTSEC-2026-0649 and
  RUSTSEC-2026-0650 (`RawValue` validation and stack depth).

## 0.48.1

- Refresh the offline site and Markdown export bundled with `thruput docs`
  for Futurenet 0.1.38.
- Generate RV32 projects with a compiler setting that routes 128-bit division
  and remainder through the SDK's runtime helpers.

## 0.48.0

### hog-devnode 0.1.37, protocol 0.69.0 and SDK 0.64.0

The managed runtime is now hog-devnode 0.1.37. Tools move to protocol crates
0.69.0 and SDK 0.64.0 to match it.

- `thruput node` installs 0.1.37 on first start unless it runs offline. A
  runtime pinned to 0.1.36 or earlier no longer starts, because it uses an
  earlier protocol. Select 0.1.37 with `thruput toolchain use`.
- New projects pin SDK 0.64.0. It adds `mul_div_i128` and typed addresses,
  code hashes and time, and makes `U256` and 128-bit division calls to the
  runtime.
- The default wallet's `execute` now takes the auth tokens to mint before
  the calls, and each call lists the tokens it forwards.
  `build_default_wallet_call_transaction` writes that form, minting and
  forwarding none. hog-devnode 0.1.36 and earlier cannot decode it.
- The local block driver computes the `ProposalTxsHash` and batch hashes as
  hog-devnode 0.1.37 does, from a `ProposalTxsCommit` and a `BatchCommit`.
- `thruput-u256` is built with `software-arithmetic`, so the CLI formats
  and divides `U256` values without a runtime.
- The counter app from `thruput new --template counter-app` pins
  `@thruputchain/client` 0.29.0, the first client whose wallet transactions
  hog-devnode 0.1.37 accepts, and reads an unknown transaction outcome from
  the client's `ThruputError`.

## 0.47.0

### Contract views run at the chain's time

A contract view (`simulateInvocation`, `simulateInvocations`) now runs at the
time the next block would get, so `get_block_timepoint()` agrees in views and
transactions. Before, hog-devnode 0.1.35 ran a view at the later of the wall
clock and the tip's time, so a chain dated in the past showed today's date in
views.

- On a local node, a pinned, increased, stepped or frozen block clock applies
  to views too. A chain pinned to 2000 and frozen shows exactly that time,
  also after a restart with `--data-dir`.
- On a local node, a block can land between choosing the time and running
  the view. The view then reruns once at the next block's time.
- On the hosted gateway, a view runs at the gateway's wall clock. If hogd
  refuses that time because a newer block landed, the gateway retries once
  when it can read the newer tip. During a DbGateway reconnect it cannot, and
  returns the refusal.
- Needs hog-devnode 0.1.36 and protocol crates 0.67.0: the view query now
  states its block time (`TransactionViewQuery.block_timepoint`). Upgrade the
  hosted gateway and hogd together.
- `thruput-json-rpc-server`: `TipReading` gains `block_timepoint` and
  `with_block_timepoint`.
- `thruput-hogd-backend`: `view_query` and `view_batch_query` take the block
  timepoint; `view_timepoint_refused` and `wall_clock_timepoint` are new.

### hog-devnode 0.1.36, protocol 0.67.0 and SDK 0.62.0

The managed runtime is now hog-devnode 0.1.36, the first release from hogd
`main` since 0.1.34. Tools move to protocol crates 0.67.0 and SDK 0.62.0 to
match it, and the local block driver combines `ProposalTxsHash` parts in
order, as hogd now does.

- `thruput node` installs 0.1.36 on first start unless it runs offline. A
  runtime pinned to 0.1.35 or earlier no longer starts, because it uses the
  earlier protocol. Select 0.1.36 with `thruput toolchain use`.
- New projects pin SDK 0.62.0, which adds `env.set_block_time_step` for
  contract unit tests.
- The Linux binaries link their dependencies statically. The macOS bundle is
  signed with a Developer ID and notarized.

### Browser apps can call a local node

`thruput node` now answers CORS preflight requests and allows every origin by
default, like Anvil and the hosted gateway. A browser app uses the same RPC URL
pattern locally and on Futurenet, without a development proxy.

- Only `thruput node` enables HTTP CORS by default. Nodes that `thruput test
  --integration` and the Rust testkit start, and other embedders of
  `thruput-node-supervisor`, send no CORS headers.
- `--allow-origin ORIGIN` (repeatable) allows only the listed origins; `--no-cors`
  sends no CORS headers. Both control HTTP CORS only.
- No node checks the `Origin` of WebSocket connections, including integration
  nodes and embedders that send no CORS headers.
- The node logs a warning when its listener binds beyond loopback and allows
  every origin, because any web page can then call it.
- `thruput-node-supervisor` adds `NodeSupervisorConfig::rpc_cors` (`RpcCors`).
  It defaults to `RpcCors::Disabled`, so embedders opt in to browser access.
  `validate_cors_origin` and `normalize_cors_origin` check an origin and spell it
  the way browsers send it, returning `CorsOriginError` when it is invalid.

### A fixed block time step on a local node

A local node can give blocks without a pinned time their parent's time plus a
fixed step, instead of the wall clock. A step of 0 freezes the block clock:
every block until the next pinned time or time increase carries the same time,
as `anvil_setBlockTimestampInterval(0)` does. A simulation can pin one block per
tick and have every transaction in the tick carry exactly the tick's time.

- New local-only JSON-RPC method `dev_setBlockTimeStep`:
  `{"stepNanoseconds": "0"}` sets a step; `{}` follows the wall clock again.
  The result reports the step and the next block's time. The hosted gateway
  does not serve it. The wire format is 14.7.0.
- `thruput node --block-time-step-ms <MS>` starts the node with a step.
- Pins (`dev_setNextBlockTimepoint`, `dev_produceBlock` with a
  `blockTimepoint`), `dev_increaseTime`, and `dev_produceBlocks` with an
  `intervalNanoseconds` work as before; the step applies to every other block.
- While the chain tip is one of a fresh chain's initial blocks, the next block
  still takes the wall clock. Clearing the step continues from the tip's time.
- Rust: `BlockProducer::set_block_time_step`, `BlockDriverConfig::time_step`
  and `with_time_step`, and testkit `Network::set_block_time_step`.

### testkit reads see the blocks the test produced

A contract read through testkit (`Network::view_call`, and a typed proxy's
`simulate()` or read-only call) now runs on a state at least as new as the
highest block the test has seen, from a receipt or a produced block. Before,
a read right after `produce_block` or a receipt often ran on the previous
block, so it saw the old block time and the old state.

- testkit sends that height as `minStateBlockHeight`. Servers from wire
  format 14.6.1 wait up to 2 s for it; against an older server, testkit
  retries `stateHeightUnavailable` for up to 2 s itself.
- `Network::get_storage_at` uses the same floor. `getStorage` takes no
  floor parameter, so testkit reads again while the answer's
  `stateBlockHeight` is below it, for up to 2 s, then fails with
  `TestkitError::Rpc`.

## 0.46.1

### Contract views on a local node see moved block time

The managed runtime is now hog-devnode 0.1.35. It runs contract views at the
later of the wall clock and the chain tip's time, so after `dev_increaseTime`
or a pinned block time, a view sees the moved time once a block exists at it.
hog-devnode 0.1.34 ran views at the wall clock.

- `thruput node` installs 0.1.35 on first start unless it runs offline;
  `thruput toolchain install` installs it ahead of time. A version pinned with
  `thruput toolchain use` stays selected.
- hog-devnode 0.1.35 is a patch release of 0.1.34 with only this change.
- The macOS bundle is signed with a Developer ID and notarized again.
- `scripts/smoke-testkit-local.sh` always runs the contract view block time
  check; `THRUPUT_SMOKE_VIEW_TIME` is gone.

## 0.46.0

### RV32 artifact format v7 declares a syscall API version instead of a gas schedule

The CLI now writes RV32 artifact format v7. A v7 header carries the syscall API
version the guest was built against, in place of the gas table version and gas
schedule digest of v5 and v6. A chain admits the artifact when it implements the
same major version and at least that minor; gas prices are the chain's and are
no longer stamped into the artifact. The v7 header is 120 bytes: the 8-byte
digest is gone and every later field sits 8 bytes earlier than in v5 and v6.

- `thruput build` and `rv32-lower` read the version from the guest ELF's
  `thruputsyscallapiv0` section, which `thruput-sdk` 0.61.1 and later emit.
  An ELF without it is refused: rebuild the contract with SDK 0.61.1 or later.
- A v7 artifact needs a runtime that reads v7 (hogd 0.1.34 and later, so
  hog-devnode 0.1.34) and a chain whose configuration
  admits it (`max_rv32_artifact_version` of at least 7).
- The SDK moves to 0.61.3, and newly generated projects pin it. Its native
  test executor (hogd test FFI 0.44.2) is the first that accepts v7, so
  `thruput test` in a project on an older SDK fails with a contract
  verification error: move the project to SDK 0.61.3.
- v5 and v6 artifacts are still readable (`contract spec` and similar), but
  are not what this CLI produces or verifies.
- The lowering metadata and `rv32-lower --json` report `syscall_api_version`.
  The artifact format fingerprint is now `0x95cbfa8b3b2f37da`.

#### Breaking Rust API changes

- `thruput-rv32-artifact`: `FORMAT_VERSION` is 7 and `READABLE_FORMAT_VERSIONS`
  is 5 through 7. `build_artifact_with_spec` and
  `build_artifact_with_extensions` take a leading `SyscallApiVersion`;
  `build_artifact` stamps `SyscallApiVersion::BASELINE`. `HEADER_BYTES` is 120
  and the offsets from `MEMORY_BYTES_OFFSET` on are 8 lower; `V5_V6_HEADER_BYTES`
  is the 128-byte header of v5 and v6. `LEGACY_FORMAT_VERSION_V5` is renamed
  `FORMAT_VERSION_V5`, with `FORMAT_VERSION_V6` beside it. `GAS_TABLE_VERSION`,
  `GAS_SCHEDULE_DIGEST`, `GAS_VERSION_OFFSET`, `GAS_DIGEST_OFFSET`,
  `SYSCALL_ABI_VERSION` and `SYSCALL_ABI_OFFSET` are removed; see
  `SYSCALL_API_MAJOR`, `SYSCALL_API_MAJOR_OFFSET` and
  `SYSCALL_API_MINOR_OFFSET`. `declared_syscall_api` reads the version back.
- `thruput-rv32-lower`: `Lowered` gains `syscall_api`.

### Views at a just-committed height wait instead of failing

`simulateInvocation` and `simulateInvocations` with `minStateBlockHeight` now
wait for a snapshot at that height. Before, a view right after a receipt could
fail with `-32012` (`StateHeightUnavailable`), because hogd's view gateway can
serve the previous snapshot for up to about 100 ms after a commit. Reading new
state at a receipt's block height now works without a retry in the client, on
a local node in every block driver mode and on the hosted gateway.

- Only a committed height is waited for: the floor must be at or below the
  chain tip. The wait lasts up to 2 s, or to the view deadline
  (`view_timeout_ms`) if that is sooner. A healthy node catches up in about
  100 ms. Only then is `-32012` returned, with the observed height.
- A floor above the committed tip still fails at once with `-32012`, as a
  read of a future block does on Anvil. It is retryable once the chain
  reaches the floor.
- Requests without `minStateBlockHeight` do not wait.
- Retries that apps added for `StateHeightUnavailable` after a commit can be
  removed. The wire format is 14.6.1, a documentation change.

### `getChainConfig` reports every enforced config parameter

`stated` and `execution.effectiveLimits` now carry every parameter a node
enforces. Five were read from the chain and then dropped: `maxAuthTokens`,
`maxCalldataLen`, `maxReturnBufferLen`, `minRv32ArtifactVersion`, and
`maxRv32ArtifactVersion`. The last two are the RV32 artifact format range a
chain admits, which no RPC method reported before.

- The fields are optional and omitted when a chain does not state them, like
  the existing ones. Wire format is 14.5.0.
- The retired SHA-256 buffer byte limit stays unreported: nodes no longer
  enforce it.

### Control block production and block time on a local node

`thruput node` can now cover days of chain time in seconds, for contracts that
depend on time, such as vesting, expiry, auctions, and interest.

- New local-only JSON-RPC methods, modeled on Anvil: `dev_produceBlock`,
  `dev_produceBlocks`, `dev_setNextBlockTimepoint`, `dev_increaseTime`, and
  `dev_setBlockDriver`. They work in every block driver mode, and a block can
  be empty. After a time change, later blocks continue from the new time.
  The hosted gateway does not serve them. The wire format is 14.6.0.
- A contract view sees a time change once a block exists at the new time. This
  needs a hog-devnode newer than 0.1.34; 0.1.34 runs views at the wall clock.
- `thruput node --block-driver manual` produces blocks only on request.
  Switching to instant mode mines transactions that are already pending, as
  Anvil does when automine is turned back on.
- Interval mode produces a block on every tick, empty or not; hog-devnode
  always accepted empty blocks. In instant mode, a submit that arrives while
  a block is being produced can add one more block, which can be empty. Tests
  that check exact heights should use manual mode.
- The Rust testkit `Network` adds `produce_block_at`, `produce_blocks`,
  `set_next_block_timepoint`, `increase_time`, and `set_block_driver`. All
  block controls now call these methods, so they also work on an attached
  `thruput node`. `ProducedBlock` is now a testkit type with `height` and
  `timepoint`. `BlockProductionError`, `ManualBlockProductionUnavailable`, and
  `TestkitError::BlockProduction` are removed; node errors arrive as RPC
  errors. Arguments the harness refuses before calling the node, such as a
  block driver interval that is not whole milliseconds, return the new
  `TestkitError::InvalidArgument`.
- `thruput-node-supervisor` renames `ManualBlockProducer` to `BlockProducer`
  and `manual_block_producer()` to `block_producer()`, which works in every
  mode.

### `thruput node` shows why hog-devnode failed to start

When hog-devnode exits before it is ready, the error now ends with its last
stderr lines that are not log records, such as a dynamic loader error naming a
missing shared library. Before, it reported only the exit status.

- On exit status 126 or 127, the hint suggests running `ldd` on the binary that
  failed, to find missing shared libraries.
- `thruput-node-supervisor`: `NodeSupervisorError::ExitedBeforeReady` gains
  `stderr`.

## 0.45.2

### Protocol 5176319

Tools move to protocol crates 0.66.2 and SDK 0.61.2, which carry protocol
`5176319`, the commit hogd v0.1.34 builds against. The gateway, firehose,
and local runtime handshakes compare protocol tokens with hogd, so tools
must build against the same protocol commit. The protocol changes since
`dc6f9ee` touch only `syscalls.yaml`; no XDR type changed.

- New projects pin SDK 0.61.2. Artifacts stay RV32 format v6.
- Use managed hog-devnode 0.1.34, matching the new protocol identity. Its
  macOS bundle is not Developer ID signed or notarized; installs through
  `thruput` are not quarantined, so `thruput node` is unaffected.

## 0.45.1

### Profiles pin their network hash; the faucet descriptor is gone

The CLI no longer requests `GET /v1/network` from a faucet host. Hosted
profiles used to discover their signing identity from that descriptor, so
`deploy`, `call`, `transfer`, and `airdrop` failed once
`https://faucet.thruput.network` stopped serving it.

- Every profile now needs a `network_hash`, unless it has a local runtime
  manifest. The RPC endpoint is checked against the pin and is never the source
  of the identity. `thruput init` adds the built-in Futurenet pin to an existing
  `futurenet` or `devnet` profile that still uses the built-in RPC URL; run it
  once after upgrading. Other hosted profiles need
  `thruput config set network-hash <hash> --profile <name>`. Without a pin,
  signing commands fail with `missing_network_hash`.
- Hosted airdrops go only to the RPC gateway's `faucet_requestAirdrop`. The CLI
  no longer shows the faucet's amount, cooldown, and quota before the request,
  and no longer compares the amount sent with an advertised one.
- The `faucet_url` profile field is removed. A config that still sets it
  loads, and the key stays in the file untouched, but `config new --faucet-url`
  and `config set`/`unset faucet-url` are rejected; delete a leftover key by
  hand. Hosted profiles no longer require it, and `thruput init` no longer
  writes it. A profile with no `network` and no runtime manifest now sends
  `airdrop` to its RPC endpoint instead of reporting that it is RPC-only.
- Reports no longer carry `faucetUrl`: `config get --json` is schema 3,
  `build --json` is schema 4, and `test --json` is schema 9 (the `profile`
  object in both loses the field). `config get` shows the network hash where
  it showed the faucet URL.
- `airdrop --json` is schema 7: remote reports drop `faucetUrl` and `policy`
  and add `amountTokens`; the remote dry run no longer plans `GET /v1/network`.
- The error codes `faucet_service_error`, `network_descriptor_invalid`, and
  `network_descriptor_mismatch` are removed. An RPC endpoint that serves a
  different network than the pin reports the existing network-mismatch error.
- An airdrop attempt left in flight by an older CLI is not resumed: retained
  attempts are now keyed by profile, recipient, and network hash.

## 0.45.0

- Align protocol crates at 0.66.0, the SDK at 0.61.0, and standard interfaces
  at 0.1.74. Newly generated projects pin SDK 0.61.0.
- Use managed hog-devnode 0.1.33, matching the new protocol identity.

### Breaking Rust API changes

- Rust consumers that exchange protocol or SDK types with the client, testkit,
  or backend crates must update those dependencies together. Types from the
  previous versions are not interchangeable.
- RPC union `Default` payloads now carry typed outcomes and errors. For example,
  use `error: RPCError::kRPCNotFound` instead of its integer `.0` field when
  constructing a result. The numeric codes keep their meaning and encoding.
- These Rust dependency changes do not change the public JSON-RPC wire format.

## 0.44.0 — v6 contract artifacts

- Produce RV32 v6 artifacts with canonical onchain specs in an XDR extension
  list. Readers also accept v5 artifacts, which have no embedded spec.
- The matching runtime accepts both v5 and v6 during the rollout. Existing v5
  contracts remain executable; upgrade all validators before deploying v6.
- Read deployed specs with `thruput inspect` and generate TypeScript bindings
  with `thruput codegen ts --address <address> --output bindings.ts`.
- Use protocol crates 0.65.0, SDK 0.60.1, and interfaces 0.1.73.
- Release the dual-format runtime and matching executor/SDK first, then align
  tools pins and require normal green CI and publication checks. See
  [release instructions](docs/releases.md#gh-554-format-transition).

## 0.43.0

- Generated counter applications and the faucet frontend install their npm
  dependencies from the public registry without a GitHub token.
- Update frontend and browser-harness dependencies to address reported npm
  advisories, and include the faucet's font license notices in production builds.
- Run fork PR checks on GitHub-hosted runners; same-repository PRs and
  maintainer workflows continue to use Namespace. Resume releases from reviewed
  `main` workflow definitions with an explicit existing release tag.
- Add a generated Markdown JSON-RPC reference beside the OpenRPC specification.

### Breaking Rust API changes

- Update `jsonrpsee` from 0.25 to 0.26, including the types re-exported by
  `thruput-client` and `thruput-json-rpc-client`. Applications passing these
  transport types across crate boundaries must use the same dependency version.
  This does not change the JSON-RPC wire format.

## 0.42.0

- Publish every tool crate to crates.io instead of the thruput registry.
  Install the CLI with `cargo install thruput --locked`; no registry
  configuration or token is needed.
- The CLI package is now `thruput`, replacing both `thruput-cli` and the
  separate `thruput` crate that only wrapped it. Its library is still
  `thruput_cli`. Use `cargo install thruput` and `-p thruput` where you used
  `thruput-cli`. On crates.io, `thruput-cli` is a stub that only points to
  `thruput`.
- Update the Rust SDK to `0.58.0` and standard interfaces to `0.1.71`, now
  taken from crates.io. Newly generated projects pin SDK `0.58.0` and resolve
  every dependency from crates.io. Existing projects still name the thruput
  registry; to move one, delete the `[registries]` and `[source]` tables from
  its `.cargo/config.toml` and the `registry = "thruput"` keys from its
  `Cargo.toml`.
- Following SDK `0.58.0`, spec JSON sidecars carry
  `"format": "thruput_contract_spec_v1"` (was `gh_contract_spec_v1`), and an
  RV32 ELF whose raw spec section still has the pre-0.56 `groundhogspecraw`
  name reads as having no contract spec rather than an older spec format.
  `rv32-lower` still strips that section.
- `thruput status` no longer checks for a global thruput registry entry. Its
  JSON report drops `environment.registryConfigured` and
  `environment.cargoConfigPath`, and the `no_registry` finding is gone.
- `hog-firehose-store` no longer recomputes `txs_hash`/`events_hash` Merkle
  roots; it verifies the consensus hash, transaction body hashes and duplicate
  transactions only. `0.41.0` rejected every platform `0.1.31` block with
  `events_hash mismatch` after hogd#4603/#4615 changed the leaf commitment.

### Breaking Rust API changes

Removed public items that nothing constructs or reads. None of them changes
the JSON-RPC wire format.

- `thruput-signing`: `AuthClaimIndex` and `DEFAULT_DEV_ACCOUNT_STORAGE_TOKENS`.
- `thruput-json-rpc-types`: the `balance` module (`BalanceResponse`), the
  `DbHash` alias, and `hex::{Hex0x, TryFromSlice, FixedHexLength}`. Use
  `HexBytes` or `Base58` for byte fields.
- `thruput-json-rpc-server`: `RpcServerError::{TxNotFound, BlockNotFound}`.
  Read backends report a missing transaction or block through their result
  types instead.
- `thruput-node-supervisor`: `NodeSupervisorError::{IndexerIntroRejected,
  DbGatewayIntroRejected, ViewGatewayIntroRejected}`, which intro failures
  never produced (they report `ProtocolIntroRejected`), and
  `HogdDevEndpoints::dev_control`, which was always `None`.
- `thruput-cli`: the never-raised error codes `credentials_empty`,
  `json_unsupported`, `not_implemented`, `manifest_entrypoint_invalid` and
  `wallet_address_derivation_failed`.

## 0.41.0

- Move to protocol `a67b703` through protocol-rs `0.63.0`, now taken from
  crates.io instead of the thruput registry. Tools now interoperates only with
  hogd and chuckd built from the same protocol (platform `0.1.31`). The node
  RPC bindings are now the `thruput-node-rpc` crate, which replaces
  `thruput-scheduler`.
- Default to hog-devnode `0.1.31`, the first managed devnode on protocol
  `a67b703`. Earlier versions remain selectable. Its macOS archive is not
  Developer ID-signed or notarized.
- Update the Rust SDK to `0.57.2` and standard interfaces to `0.1.70`.
  Newly generated projects pin SDK `0.57.2`.
- Bundle the documentation snapshot from `thruput-docs` commit `245ae77`,
  which adds a guide to porting Soroban contracts.
- Use the SDK's generated contract proxies as testkit clients.

## 0.40.2

- Update the Rust SDK to `0.57.1` and standard interfaces to `0.1.69`.
  Newly generated projects pin SDK `0.57.1`.

## 0.40.1

- Bundle the documentation snapshot from `thruput-docs` commit `53198a7`.
- Use Thruput `Z` StrKeys for addresses. Stellar `C` StrKeys are now rejected.
  Update commands and saved address text that use the old prefix. Base58
  identifiers in RPC responses and CLI JSON reports are unchanged.
- Read hogd hosted manifests using `thruput-bootstrap-account-v1` and
  `hosted_dev_account`. The default dev-account signing helper now uses
  `thruput-dev-accounts`, changing its derived signers. Explicit manifest
  seeds remain authoritative.
- Improve generated contract guidance and shared native/guest tests.
- Update zstd dependencies and include license text in published tool crates.
- Add regression coverage for transaction diagnostics, funding, history, and
  local runtime behavior. Report an unrecorded backend rejection as
  inconsistent data instead of a definite transaction rejection.

## 0.40.0

### Testkit typed clients

Tools now uses SDK 0.57.1 and standard interfaces 0.1.69, and newly scaffolded
projects pin SDK 0.57.1. Both releases are compatible with 0.57.0 and 0.1.68.

With the SDK's `remote` feature, `#[contract]` on interface `Foo` generates a
`FooRemote<I>` that passes selectors and encoded arguments to the "invoker". A
testkit `Caller` now serves as its invoker, so a scenario can use the proxy as a
typed client. Methods declared `pure` or `readOnly` return the new
`ContractView`, which simulates the call with the caller as `msg.sender`. Other
methods return `ContractCall`. Use the new `ContractCall::simulate` to read
through a method even if it is not declared read-only.

### Contract builds

`thruput build` reads SDK 0.56's contract metadata: raw spec format 5 in the
`thruputspecrawv5` section, the `thruput_rv32_interfaces` interface table, and
`[package.metadata.thruput] raw_spec_format`. Contracts built against an older
SDK are refused with a format-skew error naming their format; rebuild them
against SDK 0.56. The SDK's linker script is now `thruput-rv32.ld`: existing
projects must change `-Tgroundhog-rv32.ld` to `-Tthruput-rv32.ld` in
`.cargo/config.toml` (the build warns, and a failed link says so). SDK 0.56 also
moves interface IDs, the ERC20 error selectors and the ERC20 event signatures
to `thruput` preimages.

### Local runtime

The default local runtime is hog-devnode 0.1.31-rc.16, the first on protocol
6705996 (protocol 0.61) and built against SDK 0.56's renamed hash domains: its
native token emits `0.1::thruput-erc20-if::*` event topics and the new ERC20
error selectors, so event filters on the old `groundhog-erc20-if` topics no
longer match. 0.1.31-rc.14 remains selectable but reports an older protocol, so
`thruput node` refuses to run it with this release.

### Breaking Rust API changes

Tools now uses protocol 0.61.0 and SDK 0.57.0. Rust consumers that exchange
protocol types with the public client or JSON-RPC crates must update their
protocol dependencies to 0.61.0 and SDK dependencies to 0.57.0; types from
the previous versions are not interchangeable. Newly scaffolded projects pin SDK 0.57.0.
The XDR codec and RPC driver now come from crates.io: depend on
`xdrs = { package = "thruput-xdrs", version = "0.17.1" }` (and
`thruput-xdr-common`, `thruput-rpc-driver` likewise) instead of the `thruput`
registry's `xdrs` 0.12, `xdr-common` 0.12 and `rpc_driver` 0.15. The APIs are
unchanged, but the crates are distinct, so their types do not mix.
These change the Rust dependency boundary, not the public JSON-RPC wire format.

The published `thruput-hogd-backend` crate now requires transaction context in
its event-parsing and transaction-lookup helpers so warnings include the hash
even when handler spans are disabled. Update Rust callers as follows:

| Previous call | Updated call |
| --- | --- |
| `event::parse_emitted_event(raw)` | `event::parse_emitted_event(raw, tx_hash)` |
| `event::parse_emitted_events(raw)` | `event::parse_emitted_events(raw, tx_hash)` |
| `indexer::tx_lookup(service, result)` | `indexer::tx_lookup(service, tx_hash, result)` |

The event helpers take `Option<TxHash>`: pass `Some(tx_hash)` for a known
transaction, or `None` for simulations without a transaction hash.
`tx_lookup` takes the requested `TxHash` as its second argument. The hash type
is `thruput_json_rpc_types::transaction::TxHash`.

The published `thruput-signing` crate drops helpers with no remaining caller:
`wallet_create_proof_message`, `wallet_create_proof_message_v2` and
`WalletCreateProofV2` (hosted faucet wallet creation is retired),
`create_wallet_calldata`, `dev_wallet_contract` with the
`SigningError::UnsupportedDevWalletArtifact` variant it returned, and
`build_signed_dev_wallet_native_token_transfer` with
`BuildSignedDevWalletNativeTokenTransfer` and
`SignedDevWalletNativeTokenTransfer`. To send native tokens through a dev
wallet, build the transfer with `native_token_transfer_calldata` and
`build_dev_wallet_do_action_transaction`, then sign it with `sign_transaction`.

`thruput-json-rpc-server` no longer implements
`From<RpcServerError> for ErrorObjectOwned`, which produced the pre-wire-14
error codes. The native modules map their errors; for funding errors use
`native::funding::rpc_error`.
`thruput-json-rpc-types` drops the unused `version::VersionInfo`; the
`getVersionInfo` result is `responses::VersionInfo`.
It also drops the pre-wire-14 storage and view result types; use the native
results instead:

| Removed | Replacement |
| --- | --- |
| `state::StorageItemRead` | `responses::StorageResult` (`getStorage`) |
| `state::StorageItemInfo` | `responses::StorageItem` |
| `view::ViewResponse` | `responses::SimulationResult` (`simulateInvocation`) |
| `view::RootInvocationOutput` | `responses::InvocationOutput` |

The native results are not drop-in: `blockHeight` and `height` become
`stateBlockHeight`; simulation events are `responses::EmittedEvent`, whose
`address` replaces `contractAddress`; `NonnegativeInt.value` is an `i128` (still
a decimal string on the wire); unit variants such as `Fault` become empty struct
variants (`Fault {}`); the native enums add an `Unsupported` variant; and there
is no `From` conversion from the hogd wire storage item.

`thruput-json-rpc-client` drops its `receipt` module: the report-model
`ReceiptSource` adapter, `poll_receipt`, `ReceiptPollConfig::within`/`attempts`
and the `DEFAULT_RECEIPT_POLL_*` constants. Wait for receipts with
`native::receipt::poll_receipt` (re-exported at the crate root), which keeps
commitment evidence and is configured by a timeout and interval.

The published `thruput-json-rpc-api` crate no longer defines the legacy
`AirdropApi` and `LocalFundingApi` jsonrpsee traits or their generated
`*Client`, `*Server` and `*OpenRpc` items. No binary registered them after the
wire 14 native API. Call `faucet_requestAirdrop` and `dev_fundAccount` through
`thruput_json_rpc_client::NativeClient`, and implement servers with
`thruput_json_rpc_server::native::funding::NativeFundingPlane`.

The published JSON-RPC crates no longer carry the legacy pre-wire-14 RPC
surface, which no binary served:

- `thruput-json-rpc-api` drops the `GroundhogApi` trait and its generated
  `GroundhogApiClient`, `GroundhogApiServer` and `GroundhogApiOpenRpc` items.
  Use `thruput_json_rpc_client::NativeClient` and `native::NativeApi`.
- `thruput-json-rpc-server` drops `ViewPlane`, `SubmitPlane`, `ReadPlane`,
  `BuildInfo`, `tx::validate_raw_transaction` and
  `GroundhogRpcServer::unified`. Build servers with
  `native::service::NativeService`, implement simulation with
  `native::read::NativeSimulationPlane` and the other `native::read` and
  `native::transaction` planes, and validate decoded transactions with
  `tx::validate_raw_transaction_bytes`.
- `thruput-hogd-backend` drops the legacy decoders those traits used:
  `view::{view_outcome, view_batch_response, root_output, ViewOutcome}`,
  `db_gateway::{single_item, single_item_read, storage_item_read,
  address_auth_data_read}`, `indexer::{event_page, query_error,
  transaction_ref_page, public_event_page, DecodedEventPage, DroppedEvent}`
  and `receipt::{transaction_receipt, DecodedReceipt, exec_status,
  root_output_buffers}`. The `native` module decodes the same backend results,
  for example `native::simulation`, `native::simulations` and
  `native::history::event_page`.

The remaining legacy-only items are gone too:

- `thruput-json-rpc-server`:
  - `GroundhogRpcServer<S, C, R, V>` is now
    `native::transaction::NativeTransactionService<S, C, R>`, and the public
    `server` module is gone. It serves only the transaction lifecycle:
    `new(submit, chain, read, config)` replaces the seven-argument
    constructor, `with_bundle_identity` is gone, and the methods are
    `send_transaction`, `get_transaction_status` and
    `get_transaction_receipt`. Most callers should build
    `native::service::NativeService` and call its `with_bundle_identity`
    instead.
  - `ChainPlane::get_block_by_number` is gone. Delete it from `ChainPlane`
    implementations and serve blocks with `native::read::NativeBlockPlane`.
  - The root `validate_block_transaction_page` re-export is gone. Validate
    native block pages with `native::read::validate_block_transaction_page`.
  - `ViewBatchConfig::server_limits` is gone. `getServerLimits` reports the
    batch policy as `responses::SimulationBatchLimits`.
- `thruput-hogd-backend` drops `indexer::block_lookup`. Use
  `native::block_lookup`.
- `thruput-json-rpc-types`:
  - Drops the `address_auth`, `server_limits` and `dev` modules,
    `view::{ViewBatchResponse, ViewCallResult}` and
    `transaction::BlockTransactionQuery`. The native `responses` module has
    the wire shapes, for example `responses::ServerLimits`.
  - Drops the `From` conversions between its `transaction` and `events`
    types and `thruput_indexer`, except `events::IterationOrder`.
  - `airdrop::FundAccountResponse` no longer implements `Serialize`,
    `Deserialize` or `JsonSchema`. The `dev_fundAccount` result type is
    `responses::FundingSubmission`.
- `thruput-open-rpc-macros`: `#[open_rpc]` takes no arguments and documents
  only object parameters. Remove `params = "object"`. The positional mode
  and the `namespace` and `tag` options are gone. Every method needs one
  request DTO, and the trait must not also carry jsonrpsee `#[rpc]`.
- `thruput-open-rpc` drops `param_descriptor` and `Tag`. `MethodDoc` has no
  `tags` field, and `MethodDoc::named_params` is now required. Build its
  `params` and `named_params` with `named_params`.

### Native token naming

The native token is no longer called HOG. Commands, help text and output say
"native tokens", and every HOG-named field, flag, alias and Rust item is
renamed:

- `thruput node --initial-account-hog` is now `--initial-account-tokens`.
- `thruput init` writes the native token contract alias as `NATIVE_TOKEN`
  instead of `HOG`. Existing `HOG` aliases still resolve but are no longer
  maintained; rename them in `config.toml`.
- `--json` reports rename `amountHog` to `amountTokens` (airdrop, schema 6),
  `balanceHog` to `balanceTokens` (balance schema 4, airdrop observations),
  and `fundingHog` and `minimumFundingHog` to `fundingTokens` and
  `minimumFundingTokens` (deploy, schema 9).
- The `invalid_hog_amount` error code is now `invalid_native_token_amount`.
- Network descriptors (schema 7) carry `nativeToken` instead of `nativeHog`,
  and the faucet config section `[network.native_hog]` is now
  `[network.native_token]`. Upgrade the faucet, gateway and CLI together.
- `thruput-signing` renames `NATIVE_HOG_*` to `NATIVE_TOKEN_*`, the `hog`
  module to `native_token`, `parse_hog_amount` and `ParseHogAmountError` to
  `parse_native_token_amount` and `ParseNativeTokenAmountError`,
  `native_hog_transfer_calldata` to `native_token_transfer_calldata`,
  `*DevWalletHogTransfer` to `*DevWalletNativeTokenTransfer`, and
  `build_signed_dev_wallet_hog_transfer` to
  `build_signed_dev_wallet_native_token_transfer`.
- `thruput-json-rpc-types` renames `NativeHogDescriptor` to
  `NativeTokenDescriptor` and `NetworkDescriptor::native_hog` to
  `native_token`.

The JSON-RPC wire format changes only in documentation (wire 14.1.1).

### Faucet web

The faucet web app works with the current Devnet again. It now requests
airdrops with `@thruputchain/client` through the RPC gateway's
`faucet_requestAirdrop`, instead of its own client for the faucet's HTTP API,
and its address field takes a C StrKey or base58 address. Installing it needs
a token with `read:packages` in pnpm's user-level config (see its README),
including on Railway. `VITE_GROUNDHOG_FAUCET_API_BASE` and the
`/api` proxy are gone; `VITE_THRUPUT_RPC_URL` selects a gateway other than
public Devnet. CI now checks its formatting and build.

### Gateway metrics

`hog-gateway` no longer exports
`groundhog_gateway_malformed_events_dropped_total`. Only the removed legacy
event and receipt decoding recorded it; native decoding rejects a result with
malformed events instead. Remove dashboards or alerts that read it.
