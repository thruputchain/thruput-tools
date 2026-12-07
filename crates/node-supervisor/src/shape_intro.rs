use thruput_hogd_backend::{IntroOutcome, edge_calls::GATEWAY_PROGRAM_VERSION, intro};
use thruput_xdr::shape_intro::ShapeIntroResult;

use crate::NodeSupervisorError;

/// Only a missing procedure permits the legacy hash handshake.
pub(crate) async fn negotiate(
    service: &'static str,
    program: u32,
    shapes: Result<ShapeIntroResult, rpc_driver::RpcError>,
    protocol: &str,
    expected_protocol: Option<&str>,
    hash_intro: impl Future<Output = Result<IntroOutcome, NodeSupervisorError>>,
) -> Result<(), NodeSupervisorError> {
    match shapes {
        Ok(answer) => {
            if let Some(reason) = intro::shape_intro(program, GATEWAY_PROGRAM_VERSION, answer)
                .rejection_reason(service)
            {
                return Err(NodeSupervisorError::ShapeIntroRejected { reason });
            }
        }
        Err(rpc_driver::RpcError::InvalidProcedure) => {
            let outcome = hash_intro.await?;
            if !outcome.accepted() {
                return Err(NodeSupervisorError::intro_rejected(
                    outcome,
                    protocol,
                    expected_protocol,
                ));
            }
        }
        Err(source) => return Err(NodeSupervisorError::ShapeIntroFailed { service, source }),
    }
    Ok(())
}
