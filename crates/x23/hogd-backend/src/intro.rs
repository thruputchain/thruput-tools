//! Classify a hogd x23 service's protocol handshake.
//!
//! Every hogd service answers its intro with its own outcome enum, and all
//! of them carry the same three answers: accepted, protocol mismatch, or a
//! discriminant this build does not know. Callers phrase the failure
//! themselves — the gateway points an operator at `--hogd-protocol`, the
//! supervisor at the hogd-dev binary it launched — so this module classifies
//! the outcome and names it, and stops there.

use thruput_db_gateway::DbGatewayIntroOutcome;
use thruput_indexer::IndexerBlockExplorerIntroOutcome;
use thruput_node_rpc::SchedGatewayIntroOutcome;
use thruput_view::ViewGatewayIntroOutcome;
use thruput_xdr::program_digests;
use thruput_xdr::shape_intro::{ShapeDigest, ShapeIntroResult};

/// One service's answer to the protocol intro handshake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntroOutcome {
    service: &'static str,
    name: &'static str,
    code: i32,
    accepted: bool,
    mismatched_protocol: bool,
}

impl IntroOutcome {
    /// The x23 service that answered, as it is named in its protocol
    /// definition (for example `SchedGateway`).
    pub const fn service(self) -> &'static str {
        self.service
    }

    /// The outcome's name, or a stable placeholder when this build does not
    /// know the discriminant.
    pub const fn name(self) -> &'static str {
        self.name
    }

    /// The raw wire discriminant.
    pub const fn code(self) -> i32 {
        self.code
    }

    /// Whether the service accepted the protocol this build speaks.
    pub const fn accepted(self) -> bool {
        self.accepted
    }

    /// Whether the service rejected the handshake specifically because it
    /// speaks a different protocol — the one failure an operator can fix by
    /// matching versions rather than by debugging the service.
    pub const fn mismatched_protocol(self) -> bool {
        self.mismatched_protocol
    }
}

/// The three answers a service's intro enum can give, named for this
/// service. Each caller passes its own generated discriminants so no
/// assumption about how hogd numbers them lives here.
struct IntroSpelling {
    service: &'static str,
    success: (i32, &'static str),
    mismatch: (i32, &'static str),
    unknown: &'static str,
}

fn classify(code: i32, spelling: &IntroSpelling) -> IntroOutcome {
    let (name, accepted, mismatched_protocol) = if code == spelling.success.0 {
        (spelling.success.1, true, false)
    } else if code == spelling.mismatch.0 {
        (spelling.mismatch.1, false, true)
    } else {
        (spelling.unknown, false, false)
    };
    IntroOutcome {
        service: spelling.service,
        name,
        code,
        accepted,
        mismatched_protocol,
    }
}

/// Classify a `SchedGateway` intro answer.
pub fn sched_gateway(outcome: SchedGatewayIntroOutcome) -> IntroOutcome {
    classify(
        outcome.0,
        &IntroSpelling {
            service: "SchedGateway",
            success: (
                SchedGatewayIntroOutcome::SchedGatewayIntroSuccess.0,
                "SchedGatewayIntroSuccess",
            ),
            mismatch: (
                SchedGatewayIntroOutcome::SchedGatewayIntroMismatchedProtocol.0,
                "SchedGatewayIntroMismatchedProtocol",
            ),
            unknown: "UnknownSchedGatewayIntroOutcome",
        },
    )
}

/// Classify an `IndexerBlockExplorer` intro answer.
pub fn indexer_block_explorer(outcome: IndexerBlockExplorerIntroOutcome) -> IntroOutcome {
    classify(
        outcome.0,
        &IntroSpelling {
            service: "IndexerBlockExplorer",
            success: (
                IndexerBlockExplorerIntroOutcome::IntroSuccess.0,
                "IntroSuccess",
            ),
            mismatch: (
                IndexerBlockExplorerIntroOutcome::IntroMismatchedProtocol.0,
                "IntroMismatchedProtocol",
            ),
            unknown: "UnknownIndexerBlockExplorerIntroOutcome",
        },
    )
}

/// Classify a `DbGateway` intro answer.
pub fn db_gateway(outcome: DbGatewayIntroOutcome) -> IntroOutcome {
    classify(
        outcome.0,
        &IntroSpelling {
            service: "DbGateway",
            success: (
                DbGatewayIntroOutcome::DbGatewayIntroSuccess.0,
                "DbGatewayIntroSuccess",
            ),
            mismatch: (
                DbGatewayIntroOutcome::DbGatewayIntroMismatchedProtocol.0,
                "DbGatewayIntroMismatchedProtocol",
            ),
            unknown: "UnknownDbGatewayIntroOutcome",
        },
    )
}

/// Classify a `ViewGateway` intro answer.
pub fn view_gateway(outcome: ViewGatewayIntroOutcome) -> IntroOutcome {
    classify(
        outcome.0,
        &IntroSpelling {
            service: "ViewGateway",
            success: (
                ViewGatewayIntroOutcome::ViewGatewayIntroSuccess.0,
                "ViewGatewayIntroSuccess",
            ),
            mismatch: (
                ViewGatewayIntroOutcome::ViewGatewayIntroMismatchedProtocol.0,
                "ViewGatewayIntroMismatchedProtocol",
            ),
            unknown: "UnknownViewGatewayIntroOutcome",
        },
    )
}

/// One procedure whose XDR shape differs between this build and the service
/// that answered a shape intro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShapeMismatchReport {
    procedure: u32,
    name: Option<&'static str>,
    client_digest: [u8; 32],
    server_digest: Option<[u8; 32]>,
}

impl ShapeMismatchReport {
    /// The procedure number within the program.
    pub const fn procedure(&self) -> u32 {
        self.procedure
    }

    /// The procedure's name, when this build's protocol knows it.
    pub const fn name(&self) -> Option<&'static str> {
        self.name
    }

    /// The digest this build sent.
    pub const fn client_digest(&self) -> [u8; 32] {
        self.client_digest
    }

    /// The service's digest, or `None` when the service does not serve the
    /// procedure at all.
    pub const fn server_digest(&self) -> Option<[u8; 32]> {
        self.server_digest
    }
}

impl std::fmt::Display for ShapeMismatchReport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.name {
            Some(name) => write!(f, "{name} (procedure {})", self.procedure)?,
            None => write!(f, "procedure {}", self.procedure)?,
        }
        write!(f, ": gateway digest {}, ", Hex(&self.client_digest))?;
        match &self.server_digest {
            Some(digest) => write!(f, "hogd digest {}", Hex(digest)),
            None => f.write_str("hogd does not serve it"),
        }
    }
}

struct Hex<'a>(&'a [u8; 32]);

impl std::fmt::Display for Hex<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for byte in self.0 {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

/// A service's answer to a shape intro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShapeCheck {
    /// Every procedure the client listed has the same shape on the service.
    Accepted,
    /// The listed procedures whose shapes differ. Always a rejection, even
    /// if the service names no procedure.
    Mismatched(Vec<ShapeMismatchReport>),
    /// A discriminant this build does not know; treat it as a rejection.
    Unknown(i32),
}

impl ShapeCheck {
    /// Explain a rejected shape intro, including every reported procedure.
    pub fn rejection_reason(&self, service: &str) -> Option<String> {
        match self {
            Self::Accepted => None,
            Self::Mismatched(reports) if reports.is_empty() => Some(format!(
                "{service} shape intro mismatch without a named procedure"
            )),
            Self::Mismatched(reports) => Some(format!(
                "{service} shape intro mismatch: {}",
                reports
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("; ")
            )),
            Self::Unknown(code) => Some(format!(
                "{service} shape intro answered unknown outcome {code}"
            )),
        }
    }
}

/// Classify a `*_intro_shapes` answer from the service serving `program` at
/// `version`, naming each mismatched procedure from this build's protocol.
pub fn shape_intro(program: u32, version: u32, result: ShapeIntroResult) -> ShapeCheck {
    match result {
        ShapeIntroResult::SHAPE_INTRO_ACCEPTED => ShapeCheck::Accepted,
        ShapeIntroResult::SHAPE_INTRO_MISMATCHED { mismatches } => ShapeCheck::Mismatched(
            mismatches
                .iter()
                .map(|mismatch| ShapeMismatchReport {
                    procedure: mismatch.procedure,
                    name: program_digests::procedure(program, version, mismatch.procedure)
                        .map(|digest| digest.name),
                    client_digest: mismatch.client_digest.into_inner(),
                    server_digest: mismatch.server_digest.map(ShapeDigest::into_inner),
                })
                .collect(),
        ),
        other => ShapeCheck::Unknown(other.outcome().0),
    }
}

#[cfg(test)]
mod shape_tests {
    use thruput_xdr::shape_intro::ShapeMismatch;

    use super::*;

    const SCHED_GATEWAY: u32 = 0x7ee7_aaaa;

    #[test]
    fn accepted_is_accepted() {
        assert_eq!(
            shape_intro(SCHED_GATEWAY, 1, ShapeIntroResult::SHAPE_INTRO_ACCEPTED),
            ShapeCheck::Accepted
        );
    }

    #[test]
    fn mismatch_names_procedure_and_both_digests() {
        let result = ShapeIntroResult::SHAPE_INTRO_MISMATCHED {
            mismatches: vec![
                ShapeMismatch {
                    procedure: 2,
                    client_digest: [0xab; 32].into(),
                    server_digest: Some([0xcd; 32].into()),
                },
                ShapeMismatch {
                    procedure: 99,
                    client_digest: [0x01; 32].into(),
                    server_digest: None,
                },
            ]
            .try_into()
            .expect("bug: two mismatches fit the list bound"),
        };
        let ShapeCheck::Mismatched(reports) = shape_intro(SCHED_GATEWAY, 1, result) else {
            panic!("bug: a mismatched answer should classify as mismatched");
        };
        assert_eq!(
            reports[0].to_string(),
            format!(
                "schedgateway_get_tip (procedure 2): gateway digest {}, hogd digest {}",
                "ab".repeat(32),
                "cd".repeat(32)
            )
        );
        assert_eq!(
            reports[1].to_string(),
            format!(
                "procedure 99: gateway digest {}, hogd does not serve it",
                "01".repeat(32)
            )
        );
    }
}
