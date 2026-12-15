//! Pins the `--json` error contract: every variant's code, its hint, and the
//! keys its structured details carry.
//!
//! All three are derived from what the variant declares, so the snapshot is
//! what turns an edit to any of them — including a variant rename, which
//! renames its derived code — into a failing test instead of a silently
//! changed contract. Run with `UPDATE_SNAPSHOTS=1` to record an intended
//! change.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use thruput_cli::error::CliError;

const SNAPSHOT_PATH: &str = "tests/snapshots/error-metadata.txt";

// Variants that intentionally report the code of a broader one, because the
// distinction is an implementation detail callers should not branch on.
const SHARED_CODES: &[(&str, &str)] = &[
    ("missing_rpc_url", "LocalNodeUnavailable"),
    ("cargo_failed", "CargoFailedWithOutput"),
    ("node_supervisor_error", "NodeExitedBeforeReady"),
    (
        "protocol_intro_rejected",
        "NodeSupervisorShapeIntroRejected",
    ),
    ("invalid_event_limit", "InvalidTokenTransferLimit"),
    ("invalid_event_cursor", "InvalidTokenTransferCursor"),
    ("invalid_event_options", "InvalidTokenTransferOptions"),
];

#[test]
fn unavailable_scaffold_client_has_a_version_specific_hint() {
    let error = CliError::CargoFailedWithOutput {
        code: 101,
        stdout: String::new(),
        stderr: "error: failed to select a version for the requirement `thruput-json-rpc-client = \"^0.24.0\"`".into(),
    };
    let hint = error.hint().unwrap();
    assert!(hint.contains("unavailable in the configured registry"));
    assert!(hint.contains("matching local RPC client source"));

    let unrelated = CliError::CargoFailedWithOutput {
        code: 101,
        stdout: String::new(),
        stderr: "error: failed to select a version for the requirement `another-crate = \"^1\"`"
            .into(),
    };
    assert!(!unrelated.hint().unwrap().contains("unpublished CLI"));
}

#[test]
fn linker_script_failures_have_name_specific_hints() {
    let link_failure = |script: &str| CliError::CargoFailedWithOutput {
        code: 101,
        stdout: String::new(),
        stderr: format!("ld.lld: error: cannot find linker script {script}"),
    };

    // A project still passing the pre-0.56 script name is told to rename it.
    let legacy = link_failure("groundhog-rv32.ld").hint().unwrap();
    assert!(legacy.contains("change `-Tgroundhog-rv32.ld` to `-Tthruput-rv32.ld`"));
    assert!(!legacy.contains("linker search path"));

    // The current name gets the search-path diagnosis instead.
    let current = link_failure("thruput-rv32.ld").hint().unwrap();
    assert!(current.contains("linker search path"));
    assert!(!current.contains("groundhog-rv32.ld"));
}

#[test]
fn node_exit_before_readiness_points_ldd_at_the_failed_binary() {
    let exited = |program: &str, exit_code| CliError::NodeExitedBeforeReady {
        message: "child process exited before readiness".into(),
        program: program.into(),
        exit_code,
    };

    for exit_code in [126, 127] {
        let hint = exited("/opt/hog-devnode", Some(exit_code)).hint().unwrap();
        assert!(hint.contains("run `ldd /opt/hog-devnode`"), "{hint}");
    }
    let quoted = exited("/opt/my node/hog-devnode", Some(127))
        .hint()
        .unwrap();
    assert!(
        quoted.contains("run `ldd '/opt/my node/hog-devnode'`"),
        "{quoted}"
    );
    for exit_code in [Some(1), None] {
        let hint = exited("/opt/hog-devnode", exit_code).hint().unwrap();
        assert_eq!(
            hint,
            CliError::NodeSupervisor(String::new()).hint().unwrap()
        );
    }
}

#[test]
fn metadata_matches_snapshot() {
    let actual = render_metadata();
    let path = snapshot_path();

    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
        fs::write(&path, &actual).expect("snapshot should be writable");
        return;
    }

    let expected = fs::read_to_string(&path).expect("snapshot file should exist");
    assert_eq!(actual, expected);
}

#[test]
fn every_code_is_lower_snake_case() {
    for (variant, code, ..) in CliError::METADATA {
        assert!(
            !code.is_empty()
                && code.chars().all(|character| {
                    character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_'
                }),
            "`{variant}` has a non-snake_case code `{code}`"
        );
    }
}

#[test]
fn codes_are_unique_apart_from_the_documented_aliases() {
    let mut owner: HashMap<&str, &str> = HashMap::new();
    for (variant, code, ..) in CliError::METADATA {
        if let Some(first) = owner.insert(code, variant) {
            assert!(
                SHARED_CODES.contains(&(code, variant)),
                "`{variant}` reuses `{first}`'s code `{code}`; give it its own code or \
                 record the alias in SHARED_CODES"
            );
            owner.insert(code, first);
        }
    }
    for (code, variant) in SHARED_CODES {
        assert!(
            CliError::METADATA
                .iter()
                .any(|(name, reported, ..)| name == variant && reported == code),
            "SHARED_CODES lists `{variant}` = `{code}`, which no variant reports"
        );
    }
}

#[test]
fn details_keys_follow_the_camel_case_wire_convention() {
    for (variant, _, _, _, details_keys) in CliError::METADATA {
        if details_keys.is_empty() || *details_keys == "computed" {
            continue;
        }
        for key in details_keys.split(", ") {
            assert!(
                !key.is_empty() && !key.contains('_'),
                "`{variant}` carries a details key `{key}` that is not camelCase"
            );
        }
    }
}

// The catalog reports `computed` for a payload an expression builds, because
// its keys depend on the error's field values. These are those payloads.
#[test]
fn computed_details_payloads_carry_their_keys() {
    let evidence = json!({"transactionHash": "retained", "rpcError": {"code": -32603, "data": {"future": true}}});
    assert_eq!(
        details_of(&CliError::NativeRpcFailure {
            message: "failed".into(),
            evidence: evidence.clone()
        }),
        evidence,
    );
    assert_eq!(
        details_of(&CliError::Rv32LowerFailed(
            thruput_rv32_lower::LowerError::Invalid("bad .text".to_owned())
        )),
        json!({ "message": "bad .text" }),
    );
    assert_eq!(
        details_of(&CliError::ConfirmationRequired {
            action: "remove key `alice`",
        }),
        json!({ "action": "remove key `alice`", "requiredFlag": "--yes" }),
    );
}

fn details_of(error: &CliError) -> Value {
    error
        .details_json()
        .expect("this variant declares structured details")
}

fn render_metadata() -> String {
    let mut out = String::new();
    for (variant, code, hint_kind, hint_text, details_keys) in CliError::METADATA {
        writeln!(out, "{variant}").expect("bug: writing to a String cannot fail");
        writeln!(out, "  code: {code}").expect("bug: writing to a String cannot fail");
        match *hint_kind {
            "" => {}
            "computed" => {
                writeln!(out, "  hint: computed").expect("bug: writing to a String cannot fail");
            }
            kind => writeln!(out, "  hint {kind}: {hint_text}")
                .expect("bug: writing to a String cannot fail"),
        }
        if !details_keys.is_empty() {
            writeln!(out, "  details: {details_keys}")
                .expect("bug: writing to a String cannot fail");
        }
        out.push('\n');
    }
    out
}

fn snapshot_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(SNAPSHOT_PATH)
}
