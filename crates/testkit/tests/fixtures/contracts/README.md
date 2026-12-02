# Testkit contract fixtures

Contracts that live tests deploy: testkit's own, and thruput-sdk-ts's, which
builds them unmodified at a thruput-tools commit. They are test fixtures, not
examples.

| Fixture | Used by |
| --- | --- |
| `caller-counter` | `tests/contract_smoke.rs`: a per-caller counter for read-after-write checks |
| `block-clock` | `tests/contract_block_time.rs`: reports the block timepoint, to check that a contract view sees moved block time |
| `permit-wallet` | `tests/auth_token_batch.rs` and thruput-sdk-ts `tests/integration/authorization.test.mjs`: mints a permit grant from an owner's off-chain signature, and consumes a nested grant, to check auth-token composition in one wallet batch |

This is a separate Cargo workspace, with its own toolchain and SDK pin, so it
can build for the RV32 target. `.cargo/config.toml` and `.cargo/contract.toml`
are unchanged copies of the CLI's scaffold templates in `crates/cli/templates/`,
and `rust-toolchain.toml` uses the scaffold's toolchain channel. When the
templates change, copy them again rather than editing these. `scripts/smoke-testkit-local.sh` builds the
artifacts and runs the tests:

```sh
cd crates/testkit/tests/fixtures/contracts
thruput build -p caller-counter --target-dir "$TARGET_DIR" -- --locked
thruput build -p block-clock --target-dir "$TARGET_DIR" -- --locked
thruput build -p permit-wallet --target-dir "$TARGET_DIR" -- --locked
```

Keep `thruput-sdk` in `Cargo.toml` on the release that the thruput-tools
workspace pins. CI's dependency cooldown check covers only the root
`Cargo.lock`, so when you update this workspace's `Cargo.lock`, pin each crate
to the version in the root lockfile (`cargo update -p <crate> --precise
<version>`).
