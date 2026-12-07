//! The procedures the gateway and node supervisor call on hogd, and their shape digests.
//!
//! `edge-calls.json` lists every procedure these clients call on the
//! four hogd gateway programs. The release publishes the same file, so
//! packaging compares exactly the digests the gateway checks at intro.

use std::sync::LazyLock;

use serde::Deserialize;
use thruput_xdr::program_digests;
use thruput_xdr::shape_intro::{ProcedureShape, ProcedureShapeList};

pub const SCHED_GATEWAY_PROGRAM: u32 = 0x7ee7_aaaa;
pub const INDEXER_BLOCK_EXPLORER_PROGRAM: u32 = 0x4321_aaaa;
pub const DB_GATEWAY_PROGRAM: u32 = 0x4442_4757;
pub const VIEW_GATEWAY_PROGRAM: u32 = 0x5647_5759;
/// All four gateway programs serve version 1.
pub const GATEWAY_PROGRAM_VERSION: u32 = 1;

const FORMAT: &str = "thruput-edge-calls-v1";
const EDGE_CALLS_JSON: &str = include_str!("../edge-calls.json");

/// One procedure these clients call on hogd.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeCall {
    pub program: u32,
    pub version: u32,
    pub procedure: u32,
    pub name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EdgeCallsFile {
    format: String,
    calls: Vec<EdgeCall>,
}

static EDGE_CALLS: LazyLock<Vec<EdgeCall>> = LazyLock::new(|| {
    let file: EdgeCallsFile = serde_json::from_str(EDGE_CALLS_JSON)
        .expect("bug: edge-calls.json is compiled in and must parse");
    assert_eq!(
        file.format, FORMAT,
        "bug: edge-calls.json has an unexpected format"
    );
    file.calls
});

/// Every procedure these clients call on the four hogd gateway programs.
pub fn edge_calls() -> &'static [EdgeCall] {
    &EDGE_CALLS
}

/// The `(procedure, digest)` pairs this build sends in `program`'s shape
/// intro: every listed call on that program, with this build's digests.
pub fn shapes_for(program: u32) -> ProcedureShapeList {
    edge_calls()
        .iter()
        .filter(|call| call.program == program)
        .map(|call| ProcedureShape {
            procedure: call.procedure,
            digest: program_digests::procedure(call.program, call.version, call.procedure)
                .unwrap_or_else(|| {
                    panic!("bug: edge call {} has no digest in thruput-xdr", call.name)
                })
                .digest,
        })
        .collect::<Vec<_>>()
        .try_into()
        .expect("bug: a program's edge calls fit the shape list bound")
}

/// Fakes for the hogd gateway programs.
#[cfg(feature = "test-support")]
pub mod test_support {
    use rpc_driver::{ProgVers, ProgramError, RpcError, RpcHandler};
    use thruput_xdr::program_digests;
    use thruput_xdr::shape_intro::ShapeIntroResult;

    /// The shape intro of a fake that models a hogd without it. Register the
    /// fake through [`without_shape_intro`], so the gateway gets the
    /// `PROC_UNAVAIL` such a hogd answers and this is never reached.
    pub fn predates_shape_intro() -> Result<ShapeIntroResult, ProgramError> {
        Err(ProgramError::msg(
            "bug: this fake predates the shape intro; register it through without_shape_intro",
        ))
    }

    /// Serve `dispatcher` as a hogd that predates the shape intro: its
    /// `*_intro_shapes` procedure answers `PROC_UNAVAIL`.
    pub fn without_shape_intro(dispatcher: impl RpcHandler + 'static) -> Box<dyn RpcHandler> {
        Box::new(WithoutShapeIntro(Box::new(dispatcher)))
    }

    /// Register a fake with the shape procedure enabled or absent on the wire.
    pub fn shape_dispatcher(
        dispatcher: impl RpcHandler + 'static,
        available: bool,
    ) -> Box<dyn RpcHandler> {
        if available {
            Box::new(dispatcher)
        } else {
            without_shape_intro(dispatcher)
        }
    }

    struct WithoutShapeIntro(Box<dyn RpcHandler>);

    #[async_trait::async_trait]
    impl RpcHandler for WithoutShapeIntro {
        fn prog_vers(&self) -> ProgVers {
            self.0.prog_vers()
        }

        async fn dispatch(&self, procedure: u32, data: &[u8]) -> Result<Vec<u8>, RpcError> {
            let prog_vers = self.0.prog_vers();
            if program_digests::procedure(prog_vers.prog(), prog_vers.vers(), procedure)
                .is_some_and(|digest| digest.name.ends_with("_intro_shapes"))
            {
                return Err(RpcError::InvalidProcedure);
            }
            self.0.dispatch(procedure, data).await
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    use super::*;

    const PROGRAMS: [u32; 4] = [
        SCHED_GATEWAY_PROGRAM,
        INDEXER_BLOCK_EXPLORER_PROGRAM,
        DB_GATEWAY_PROGRAM,
        VIEW_GATEWAY_PROGRAM,
    ];

    #[test]
    fn every_call_has_a_digest() {
        assert!(!edge_calls().is_empty());
        let mut seen = BTreeSet::new();
        for call in edge_calls() {
            assert!(
                PROGRAMS.contains(&call.program),
                "{} is not on a gateway program",
                call.name
            );
            assert_eq!(call.version, GATEWAY_PROGRAM_VERSION, "{}", call.name);
            assert!(
                seen.insert((call.program, call.procedure)),
                "{} is listed twice",
                call.name
            );
            let digest = program_digests::procedure(call.program, call.version, call.procedure)
                .unwrap_or_else(|| panic!("{} has no digest", call.name));
            assert_eq!(digest.name, call.name, "procedure number and name disagree");
        }
    }

    #[test]
    fn every_program_lists_both_intros() {
        for program in PROGRAMS {
            let names: Vec<_> = edge_calls()
                .iter()
                .filter(|call| call.program == program)
                .map(|call| call.name.as_str())
                .collect();
            assert!(
                names.iter().any(|name| name.ends_with("_intro")),
                "{program:#x} lacks its hash intro"
            );
            assert!(
                names.iter().any(|name| name.ends_with("_intro_shapes")),
                "{program:#x} lacks its shape intro"
            );
            assert_eq!(shapes_for(program).len(), names.len());
        }
    }

    #[test]
    fn covers_called_procedures() {
        let names: BTreeSet<&str> = program_digests::PROCEDURES
            .iter()
            .filter(|digest| PROGRAMS.contains(&digest.program))
            .map(|digest| digest.name)
            .collect();
        let listed: BTreeSet<&str> = edge_calls().iter().map(|call| call.name.as_str()).collect();
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut files = Vec::new();
        collect_sources(&manifest.join("src"), &mut files);
        for dir in [
            "../../json-rpc/json-rpc-gateway/src",
            "../../json-rpc/json-rpc-server/src",
            "../../node-supervisor/src",
        ] {
            collect_sources(&manifest.join(dir), &mut files);
        }
        assert!(!files.is_empty());

        let mut missing = BTreeSet::new();
        for file in files {
            let source = std::fs::read_to_string(&file).expect("bug: source should read");
            let source = strip_test_modules(&source);
            for name in &names {
                if source.contains(&format!(".{name}(")) && !listed.contains(name) {
                    missing.insert(format!("{name} ({})", file.display()));
                }
            }
        }
        assert!(
            missing.is_empty(),
            "called but missing from edge-calls.json: {missing:?}"
        );
    }

    fn collect_sources(dir: &Path, files: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("bug: source dir should read") {
            let path = entry.expect("bug: dir entry should read").path();
            if path.is_dir() {
                if path.file_name().is_some_and(|name| name != "tests") {
                    collect_sources(&path, files);
                }
            } else if path.extension().is_some_and(|ext| ext == "rs")
                && path.file_name().is_some_and(|name| name != "tests.rs")
            {
                files.push(path);
            }
        }
    }

    /// Drop every inline `#[cfg(test)] mod … { … }` block, by brace depth.
    fn strip_test_modules(source: &str) -> String {
        let mut out = String::new();
        let mut lines = source.lines().peekable();
        while let Some(line) = lines.next() {
            let is_test_mod = line.trim() == "#[cfg(test)]"
                && lines
                    .peek()
                    .is_some_and(|next| next.contains("mod ") && next.trim_end().ends_with('{'));
            if !is_test_mod {
                out.push_str(line);
                out.push('\n');
                continue;
            }
            let mut depth = 0usize;
            for line in lines.by_ref() {
                depth += line.matches('{').count();
                depth = depth.saturating_sub(line.matches('}').count());
                if depth == 0 {
                    break;
                }
            }
        }
        out
    }
}
