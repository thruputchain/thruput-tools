# Issuer token events

`issuer-events.json` contains RV32 runtime events from
[SDK token fixtures](https://github.com/thruputchain/thruput-sdk-rs/tree/f3eac5dd0d5c0c36fdd07604ff0102db7ab259a4).
Regenerate from `fixtures/` in that checkout:

```sh
thruput build -p token_issuer -- --locked -Zbuild-std=core,alloc
ISSUER_TOKEN_RV32_ARTIFACT="$PWD/../target/thruput/token_issuer.rv32a" \
ISSUER_TOKEN_CLI_EVENTS_OUT=/tmp/issuer-events.json \
  cargo test -p token_issuer --locked export_cli_event_fixture -- --ignored
```

Clawback emits a standard burn plus context; only the burn contributes to
movement history. HTTP transaction hashes and block heights are synthetic.
