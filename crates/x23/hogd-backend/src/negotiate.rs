//! ONC-RPC program version negotiation per `protocol/docs/rpc-conventions.md` §4.
//!
//! Callers supply the versions they speak (highest tried first) and a probe
//! closure returning [`ProbeOutcome`]. On `PROG_MISMATCH { low, high }`, this
//! selects the highest untried version inside `low..=high` and stops with
//! [`NegotiateError::NoSharedVersion`] when none remains.

use std::fmt;
use std::future::Future;

/// One version-probe attempt against an ONC-RPC endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeOutcome<T, E> {
    /// The server accepted the call on this program version.
    Accepted(T),
    /// The server answered `PROG_MISMATCH { low, high }`.
    VersionMismatch {
        /// Lowest program version the server offers.
        low: u32,
        /// Highest program version the server offers.
        high: u32,
    },
    /// Any other RPC or transport error.
    Error(E),
}

/// Failure when negotiating a program version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NegotiateError<E> {
    /// No version in `known` fell inside the server's advertised `low..=high`.
    NoSharedVersion {
        /// Service label for diagnostics (for example `SchedGateway`).
        service: &'static str,
        /// Versions this client tried.
        tried: Vec<u32>,
        /// Lowest version the server reported on the last `PROG_MISMATCH`.
        server_low: u32,
        /// Highest version the server reported on the last `PROG_MISMATCH`.
        server_high: u32,
    },
    /// The caller passed an empty `known` version slice.
    NoKnownVersions {
        /// Service label for diagnostics.
        service: &'static str,
    },
    /// Underlying RPC or transport error on an attempted version.
    Probe(E),
}

impl<E: fmt::Display> fmt::Display for NegotiateError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoSharedVersion {
                service,
                tried,
                server_low,
                server_high,
            } => write!(
                f,
                "{service} shares no RPC program version with hogd (gateway tried {tried:?}, hogd serves {server_low}..={server_high})"
            ),
            Self::NoKnownVersions { service } => {
                write!(f, "{service} has no known RPC program versions configured")
            }
            Self::Probe(err) => err.fmt(f),
        }
    }
}

/// `Probe` is transparent: it displays as the probe error, so it forwards that
/// error's source instead of naming the error itself a second time.
impl<E: std::error::Error + 'static> std::error::Error for NegotiateError<E> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Probe(err) => err.source(),
            Self::NoSharedVersion { .. } | Self::NoKnownVersions { .. } => None,
        }
    }
}

/// Return the highest untried version in `known` within `low..=high`.
#[must_use]
pub fn next_version(known: &[u32], tried: &[u32], low: u32, high: u32) -> Option<u32> {
    known
        .iter()
        .copied()
        .filter(|v| (low..=high).contains(v) && !tried.contains(v))
        .max()
}

/// Negotiate the highest shared ONC-RPC program version per `rpc-conventions.md` §4.
///
/// Returns `(selected_version, value)` on success.
///
/// # Errors
///
/// Returns [`NegotiateError::NoKnownVersions`] when `known` is empty,
/// [`NegotiateError::NoSharedVersion`] when the server's `PROG_MISMATCH` range
/// leaves no untried version in `known`, or [`NegotiateError::Probe`] on any
/// other error from `probe`.
pub async fn negotiate_version<T, E, F, Fut>(
    service: &'static str,
    known: &[u32],
    mut probe: F,
) -> Result<(u32, T), NegotiateError<E>>
where
    F: FnMut(u32) -> Fut,
    Fut: Future<Output = ProbeOutcome<T, E>>,
{
    let Some(mut current) = known.iter().copied().max() else {
        return Err(NegotiateError::NoKnownVersions { service });
    };
    let mut tried = Vec::with_capacity(known.len());
    loop {
        tried.push(current);
        match probe(current).await {
            ProbeOutcome::Accepted(val) => return Ok((current, val)),
            ProbeOutcome::VersionMismatch { low, high } => {
                if let Some(next) = next_version(known, &tried, low, high) {
                    tracing::info!(
                        service,
                        rejected_version = current,
                        server_low = low,
                        server_high = high,
                        next_version = next,
                        "stepping down ONC-RPC program version after PROG_MISMATCH"
                    );
                    current = next;
                } else {
                    return Err(NegotiateError::NoSharedVersion {
                        service,
                        tried,
                        server_low: low,
                        server_high: high,
                    });
                }
            }
            ProbeOutcome::Error(err) => return Err(NegotiateError::Probe(err)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn selects_highest_when_accepted() {
        let res = negotiate_version("SchedGateway", &[1, 2], |v| async move {
            ProbeOutcome::<u32, &str>::Accepted(v * 10)
        })
        .await;
        assert_eq!(res, Ok((2, 20)));
    }

    #[tokio::test]
    async fn steps_down_on_prog_mismatch() {
        let res = negotiate_version("SchedGateway", &[1, 2], |v| async move {
            if v == 2 {
                ProbeOutcome::VersionMismatch { low: 1, high: 1 }
            } else {
                ProbeOutcome::<u32, &str>::Accepted(v)
            }
        })
        .await;
        assert_eq!(res, Ok((1, 1)));
    }

    #[tokio::test]
    async fn rejects_disjoint_versions_without_looping() {
        let res = negotiate_version("SchedGateway", &[3, 4], |_v| async move {
            ProbeOutcome::<u32, &str>::VersionMismatch { low: 1, high: 2 }
        })
        .await;
        assert_eq!(
            res,
            Err(NegotiateError::NoSharedVersion {
                service: "SchedGateway",
                tried: vec![4],
                server_low: 1,
                server_high: 2,
            })
        );
    }

    #[tokio::test]
    async fn never_retries_a_version_a_buggy_server_re_advertises() {
        let res = negotiate_version("SchedGateway", &[1, 2], |_v| async move {
            ProbeOutcome::<u32, &str>::VersionMismatch { low: 1, high: 2 }
        })
        .await;
        assert_eq!(
            res,
            Err(NegotiateError::NoSharedVersion {
                service: "SchedGateway",
                tried: vec![2, 1],
                server_low: 1,
                server_high: 2,
            })
        );
    }
}
