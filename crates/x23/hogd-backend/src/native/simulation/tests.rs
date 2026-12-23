use super::*;
use thruput_trace::view::TransactionViewResult;
use thruput_view::{ViewGatewayBatchPayload, ViewGatewayHeightUnavailable, ViewGatewayPayload};
use xdr_common::BytesM;
fn request() -> input::SimulateInvocationRequest {
    input::SimulateInvocationRequest {
        address: thruput_json_rpc_types::base58::Base58(thruput_xdr::types::ContractAddress::from(
            [3; 32],
        )),
        entrypoint: HexBytes(vec![2; 8]),
        calldata: HexBytes(vec![1, 2]),
        caller: Some(thruput_json_rpc_types::base58::Base58(
            thruput_xdr::types::ContractAddress::from([4; 32]),
        )),
        assumed_auth: Some(input::AssumedAuth::SourceAddress {
            allowed_keys: 5,
            required_weight: 2,
        }),
        gas_limit: Some(123),
        min_state_block_height: Some(BlockHeight::from_blocks(42)),
    }
}
fn query() -> ViewGatewayBatchQuery {
    crate::view::view_batch_query(
        legacy::ViewBatchRequest {
            calls: vec![legacy::ViewCall {
                contract: thruput_json_rpc_types::base58::Base58(
                    thruput_xdr::types::ContractAddress::from([3; 32]),
                ),
                entrypoint: HexBytes(vec![2; 8]),
                calldata: HexBytes(vec![1]),
                caller: None,
                auth_claim: None,
                gas_limit: None,
            }],
            min_height: Some(BlockHeight::from_blocks(42)),
        },
        1000,
        std::time::Duration::from_secs(1),
        thruput_json_rpc_server::ViewBatchConfig::default(),
        thruput_xdr::types::TimePoint::from_unix_nanos(7),
    )
    .unwrap()
}
fn output_value() -> InvocationFrameOutput {
    InvocationFrameOutput::Return {
        return_buffer: BytesM(vec![9]),
    }
}
fn event() -> TxEmittedEvent {
    TxEmittedEvent {
        contract_address: thruput_xdr::types::ContractAddress::from([7; 32]),
        num_topics: 1,
        serialized_event: BytesM(vec![8; 33]),
    }
}
fn single(height: i64) -> ViewGatewayResult {
    ViewGatewayResult::ViewGatewayOk {
        payload: ViewGatewayPayload {
            trace: None,
            height: BlockHeight::from_blocks(height),
            gas_consumed: 50,
            output: output_value(),
            events: VecM(vec![event(), event()]),
        },
    }
}
fn batch(height: i64, count: usize) -> ViewGatewayBatchResult {
    ViewGatewayBatchResult::ViewGatewayBatchOk {
        payload: ViewGatewayBatchPayload {
            height: BlockHeight::from_blocks(height),
            results: VecM(vec![
                TransactionViewResult {
                    trace: None,
                    gas_consumed: 50,
                    output: output_value(),
                    events: VecM(vec![event()]),
                    outbound_messages: VecM(vec![]),
                };
                count
            ]),
        },
    }
}
fn invalid_reason<T: std::fmt::Debug>(result: Result<T, RpcServerError>, expected: Reason) {
    assert!(
        matches!(result.expect_err("invalid backend data must fail"), RpcServerError::BackendDataInvalid { reason, .. } if reason == expected)
    );
}
#[test]
fn native_query_preserves_address_caller_auth_and_budget() {
    let legacy = simulation_request(request()).unwrap();
    assert_eq!(legacy.min_height, Some(BlockHeight::from_blocks(42)));
    assert_eq!(legacy.gas_limit, Some(123));
    let query = crate::view::view_query(
        legacy,
        123,
        thruput_xdr::types::TimePoint::from_unix_nanos(7),
    )
    .unwrap();
    assert_eq!(query.invocation.invoked_address.as_ref(), &[3; 32]);
    assert_eq!(query.parent_address.unwrap().as_ref(), &[4; 32]);
    assert_eq!(query.invocation.entrypoint.as_ref(), &[2; 8]);
    assert_eq!(query.invocation.calldata.0, vec![1, 2]);
    assert_ne!(query.auth_claim, crate::view::public_view_auth_claim());
}
#[test]
fn assumed_auth_maps_to_the_matching_view_claim() {
    let pubkey_hash =
        thruput_json_rpc_types::base58::Base58(thruput_xdr::types::PublicKeyHash::from([6; 32]));
    for (auth, claim) in [
        (
            input::AssumedAuth::PubkeySignature {
                pubkey_hash,
                account_nonce: 9,
            },
            legacy::ViewAuthClaim::PubkeySignature {
                pubkey_hash,
                nonce: 9,
            },
        ),
        (
            input::AssumedAuth::SourceAddress {
                allowed_keys: 5,
                required_weight: 2,
            },
            legacy::ViewAuthClaim::SourceAddress {
                allowed_keys: 5,
                required_weight: 2,
            },
        ),
    ] {
        let request = input::SimulateInvocationRequest {
            assumed_auth: Some(auth),
            ..request()
        };
        assert_eq!(simulation_request(request).unwrap().auth_claim, Some(claim));
    }
}
#[test]
fn events_are_returned_in_order() {
    let result = simulation(single(42), Some(BlockHeight::from_blocks(42))).unwrap();
    assert_eq!(result.events.len(), 2);
    assert_eq!(result.gas_used, 50);
    assert_eq!(result.events[0].address.0.as_ref(), &[7; 32]);
}
#[test]
fn snapshot_and_cardinality_are_validated_before_returning_results() {
    invalid_reason(simulation(single(-2), None), Reason::InconsistentResult);
    for count in [0, 2] {
        invalid_reason(
            simulations(&query(), batch(42, count)),
            Reason::InvalidCardinality,
        );
    }
    invalid_reason(
        simulations(&query(), batch(41, 1)),
        Reason::InconsistentResult,
    );
    assert!(matches!(
        simulation(single(41), Some(BlockHeight::from_blocks(42))),
        Err(RpcServerError::ViewHeightUnavailable(_))
    ));
    for (requested, observed) in [(41, 40), (42, 42), (42, -2)] {
        invalid_reason(
            simulations(
                &query(),
                ViewGatewayBatchResult::ViewGatewayBatchHeightUnavailable {
                    height_unavailable: ViewGatewayHeightUnavailable {
                        requested: BlockHeight::from_blocks(requested),
                        observed: BlockHeight::from_blocks(observed),
                    },
                },
            ),
            Reason::InconsistentResult,
        );
    }
    assert!(matches!(
        simulations(
            &query(),
            ViewGatewayBatchResult::ViewGatewayBatchHeightUnavailable {
                height_unavailable: ViewGatewayHeightUnavailable {
                    requested: BlockHeight::from_blocks(42),
                    observed: BlockHeight::from_blocks(41)
                }
            }
        ),
        Err(RpcServerError::ViewHeightUnavailable(_))
    ));
}
#[test]
fn unknown_outcomes_are_invalid_data_and_execution_failures_are_results() {
    invalid_reason(
        simulation(
            ViewGatewayResult::Default {
                outcome: xdrs::XDRDiscriminant::from_discriminant(999),
            },
            None,
        ),
        Reason::UnsupportedValue,
    );
    invalid_reason(
        simulations(
            &query(),
            ViewGatewayBatchResult::Default {
                outcome: xdrs::XDRDiscriminant::from_discriminant(999),
            },
        ),
        Reason::UnsupportedValue,
    );
    for output in [
        InvocationFrameOutput::Fault,
        InvocationFrameOutput::Abort {
            abort_buffer: BytesM(vec![4]),
        },
    ] {
        let response = simulation(
            ViewGatewayResult::ViewGatewayOk {
                payload: ViewGatewayPayload {
                    trace: None,
                    height: BlockHeight::from_blocks(42),
                    gas_consumed: 50,
                    output,
                    events: VecM(vec![]),
                },
            },
            None,
        )
        .unwrap();
        assert_eq!(response.gas_used, 50);
        assert!(!matches!(
            response.output,
            out::InvocationOutput::Return { .. }
        ));
    }
}

#[test]
fn single_service_failures_are_backend_unavailable_and_refusals_are_params() {
    for result in [
        ViewGatewayResult::ViewGatewayAbandoned,
        ViewGatewayResult::ViewGatewayInternalError,
    ] {
        assert!(matches!(
            simulation(result, None),
            Err(RpcServerError::BackendUnavailable(_))
        ));
    }
    assert!(matches!(
        simulation(
            ViewGatewayResult::ViewGatewayInvalidInput {
                error_code: thruput_xdr::syscall_error::SyscallErrorCode(7),
            },
            None
        ),
        Err(RpcServerError::InvalidParam(_))
    ));
}

#[test]
fn known_batch_failures_preserve_their_causes() {
    use thruput_view::ViewGatewayBatchOutcome as O;
    for outcome in [
        O::ViewGatewayBatchAbandoned,
        O::ViewGatewayBatchInternalError,
    ] {
        assert!(matches!(
            simulations(
                &query(),
                ViewGatewayBatchResult::Default {
                    outcome: xdrs::XDRDiscriminant::from_discriminant(outcome.0)
                }
            ),
            Err(RpcServerError::BackendUnavailable(_))
        ));
    }
    assert!(matches!(
        simulations(
            &query(),
            ViewGatewayBatchResult::Default {
                outcome: xdrs::XDRDiscriminant::from_discriminant(
                    O::ViewGatewayBatchDeadlineExceeded.0
                )
            }
        ),
        Err(RpcServerError::BackendTimeout)
    ));
    for outcome in [
        O::ViewGatewayBatchInvalidRequest,
        O::ViewGatewayBatchResponseTooLarge,
    ] {
        assert!(matches!(
            simulations(
                &query(),
                ViewGatewayBatchResult::Default {
                    outcome: xdrs::XDRDiscriminant::from_discriminant(outcome.0)
                }
            ),
            Err(RpcServerError::InvalidParam(_))
        ));
    }
}

#[test]
fn pregenesis_snapshots_are_unavailable_not_corrupt() {
    assert!(matches!(
        simulation(single(-1), None),
        Err(RpcServerError::BackendUnavailable(_))
    ));
    assert!(matches!(
        simulations(&query(), batch(-1, 1)),
        Err(RpcServerError::BackendUnavailable(_))
    ));
    assert!(matches!(
        simulations(
            &query(),
            ViewGatewayBatchResult::ViewGatewayBatchHeightUnavailable {
                height_unavailable: ViewGatewayHeightUnavailable {
                    requested: BlockHeight::from_blocks(42),
                    observed: BlockHeight::from_blocks(-1)
                }
            }
        ),
        Err(RpcServerError::BackendUnavailable(_))
    ));
}
fn frame(calldata: Vec<u8>) -> thruput_trace::InvocationFrameTrace {
    thruput_trace::InvocationFrameTrace {
        invocation: thruput_xdr::transaction::Invocation {
            invoked_address: thruput_xdr::types::ContractAddress::from([3; 32]),
            entrypoint: thruput_xdr::contract::ContractEntrypointID::from([2; 8]),
            gas_limit: 100,
            calldata: BytesM(calldata),
        },
        system_calls: VecM(vec![]),
        storage_writes: VecM(vec![]),
        status: output_value(),
        commit_conflict: thruput_trace::DbConflictResult::kDbDiagnosticNone,
    }
}
fn traced(trace: thruput_trace::InvocationFrameTrace) -> ViewGatewayResult {
    let ViewGatewayResult::ViewGatewayOk { mut payload } = single(42) else {
        unreachable!("single is a success");
    };
    payload.trace = Some(trace);
    ViewGatewayResult::ViewGatewayOk { payload }
}
#[test]
fn a_trace_is_returned_only_when_the_backend_sends_one() {
    let untraced = simulation(single(42), None).unwrap();
    assert!(untraced.trace.is_none());
    let json = serde_json::to_value(&untraced).unwrap();
    assert!(json.get("trace").is_none(), "absent, not null: {json}");

    let result = simulation(traced(frame(vec![1, 2])), None).unwrap();
    let trace = result.trace.expect("the backend trace is kept");
    assert_eq!(trace.frames.len(), 1);
    assert_eq!(trace.frames[0].calldata.0, [1, 2]);
    assert_eq!(result.gas_used, 50, "the rest of the result is unchanged");
}
#[test]
fn a_trace_over_the_json_budget_is_dropped_and_the_result_kept() {
    let half = usize::try_from(super::MAX_TRACE_JSON_BYTES / 2).unwrap();
    let result = simulation(traced(frame(vec![0; half])), None).unwrap();
    assert!(result.trace.is_none());
    assert_eq!(result.events.len(), 2);

    let fits = simulation(traced(frame(vec![0; half - 1024])), None).unwrap();
    assert!(fits.trace.is_some());
}
fn query_for(count: usize) -> ViewGatewayBatchQuery {
    let mut query = query();
    query.calls.0 = vec![query.calls.0[0].clone(); count];
    query
}
fn traced_batch(
    traces: Vec<Option<thruput_trace::InvocationFrameTrace>>,
) -> ViewGatewayBatchResult {
    let ViewGatewayBatchResult::ViewGatewayBatchOk { mut payload } = batch(42, traces.len()) else {
        unreachable!("batch is a success");
    };
    for (result, trace) in payload.results.0.iter_mut().zip(traces) {
        result.trace = trace;
    }
    ViewGatewayBatchResult::ViewGatewayBatchOk { payload }
}
#[test]
fn each_batch_result_keeps_the_trace_its_call_sent() {
    let result = simulations(
        &query_for(3),
        traced_batch(vec![Some(frame(vec![1])), None, Some(frame(vec![3]))]),
    )
    .unwrap();
    let calldata: Vec<_> = result
        .results
        .iter()
        .map(|item| {
            item.trace
                .as_ref()
                .map(|trace| trace.frames[0].calldata.0.clone())
        })
        .collect();
    assert_eq!(calldata, [Some(vec![1]), None, Some(vec![3])]);
    let json = serde_json::to_value(&result).unwrap();
    assert!(
        json["results"][1].get("trace").is_none(),
        "absent, not null"
    );
}
#[test]
fn a_batch_shares_one_trace_budget_in_input_order() {
    // Each trace's hex calldata takes a little over a third of the budget.
    let third = usize::try_from(super::MAX_TRACE_JSON_BYTES / 6).unwrap() + 1024;
    let result = simulations(
        &query_for(4),
        traced_batch(vec![
            Some(frame(vec![0; third])),
            Some(frame(vec![0; third])),
            Some(frame(vec![0; third])),
            Some(frame(vec![7])),
        ]),
    )
    .unwrap();
    let kept: Vec<_> = result
        .results
        .iter()
        .map(|item| item.trace.is_some())
        .collect();
    assert_eq!(
        kept,
        [true, true, false, false],
        "the third trace does not fit what is left, and the budget closes"
    );
}
#[test]
fn a_trace_nested_past_the_cap_is_dropped_and_the_result_kept() {
    let mut deep = frame(vec![1]);
    for _ in 0..=thruput_json_rpc_types::responses::MAX_TRACE_DEPTH {
        let mut parent = frame(vec![1]);
        parent.system_calls.0.push(thruput_trace::SyscallTrace {
            gas_remaining_at_start: 10,
            gas_remaining_at_end: 5,
            body: thruput_trace::SyscallTraceBody::kInvoke {
                invoke: thruput_trace::SyscallInvokeTrace {
                    inputs: thruput_trace::SyscallInvokeInputs {
                        address: thruput_xdr::types::ContractAddress::from([3; 32]),
                        calldata: BytesM(vec![]),
                        owned_auth_token_ids_list: BytesM(vec![]),
                        inputs: thruput_xdr::invoke_args::CopyableInvokeInputs {
                            entrypoint_id: 1,
                            gas_limit: 5,
                            flags: 0,
                            reserved: 0,
                        },
                    },
                    outputs: Some(thruput_trace::SyscallInvokeOutputs {
                        child_trace: Some(deep),
                    }),
                },
            },
            status: thruput_trace::HostFunctionStatusXdr::NoneOrRecoverable {
                syscall_return_code: thruput_xdr::syscall_error::SyscallErrorCode(0),
            },
        });
        deep = parent;
    }
    let result = simulation(traced(deep), None).unwrap();
    assert!(result.trace.is_none());
    assert_eq!(result.gas_used, 50);
}
