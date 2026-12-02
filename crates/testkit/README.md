# thruput-testkit

Test a Thruput application the way it is used: as several users acting at
once. A scenario runs a group of agents as ordinary async Rust, each with its
own deterministic account, against a local node the harness launches or a network
already running. Agents deploy contracts and call them through typed proxies
generated from the contracts' own interfaces, coordinate over a mailbox, and
assert on what they observe, so a test can check behavior that only appears
when users interact.

See the crate's rustdoc (`cargo doc -p thruput-testkit --open`, or
[`src/lib.rs`](src/lib.rs)) for usage and examples, and the
[architecture guide](../../docs/architecture.md#choosing-a-test-tool) for how
testkit relates to the other test tools.

The live tests in `tests/contract_smoke.rs` cover atomic initialization,
registration and hash-only deployment, calls, manual blocks, and recovery
across scenario runs. `tests/block_time_live.rs` covers block production and
block time, and `tests/contract_block_time.rs` checks that a contract view reads
the moved time. `tests/auth_token_batch.rs` sends wallet batches that mint
auth tokens and forward a token one call returns to the next. Run them with
`scripts/smoke-testkit-local.sh`; the contract view check needs hog-devnode
0.1.36 or later, and the wallet batch check 0.1.37 or later. The contracts
these tests deploy are in
[`tests/fixtures/contracts`](tests/fixtures/contracts/README.md).
