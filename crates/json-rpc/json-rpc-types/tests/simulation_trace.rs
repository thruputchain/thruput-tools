use serde_json::json;
use thruput_json_rpc_types::responses::{
    DecodedResponse, MAX_TRACE_DEPTH, SimulationResult, SimulationTrace, SyscallCall,
    TraceProjectionError,
};
use thruput_trace::{
    DbConflictCode, DbConflictDiagnostic, DbConflictResult, HostFunctionStatusXdr,
    InvocationFrameTrace, SyscallGetCalldataLenInputs, SyscallGetCalldataLenOutputs,
    SyscallGetCalldataLenTrace, SyscallInvokeInputs, SyscallInvokeOutputs, SyscallInvokeTrace,
    SyscallNonnegativeIntSetAddInputs, SyscallNonnegativeIntSetAddTrace, SyscallTrace,
    SyscallTraceBody,
};
use thruput_xdr::{
    SyscallNo,
    invoke_args::CopyableInvokeInputs,
    storage_item::{FlaggedStorageDelta, NonnegativeInt128SetAddArgs, StorageDelta},
    syscall_error::SyscallErrorCode,
    transaction::{Invocation, InvocationFrameOutput},
    types::{AddressAndKey, ContractAddress, StorageKey, StorageKeyContractData, int128_xdr},
};
use xdr_common::{BytesM, VecM};

fn invocation(address: u8) -> Invocation {
    Invocation {
        invoked_address: ContractAddress::from([address; 32]),
        entrypoint: thruput_xdr::contract::ContractEntrypointID::from([address; 8]),
        gas_limit: 1_000,
        calldata: BytesM(vec![address]),
    }
}

fn syscall(start: u64, body: SyscallTraceBody) -> SyscallTrace {
    SyscallTrace {
        gas_remaining_at_start: start,
        gas_remaining_at_end: start - 10,
        body,
        status: HostFunctionStatusXdr::NoneOrRecoverable {
            syscall_return_code: SyscallErrorCode(0),
        },
    }
}

fn leaf(address: u8, status: InvocationFrameOutput) -> InvocationFrameTrace {
    InvocationFrameTrace {
        invocation: invocation(address),
        system_calls: VecM(vec![syscall(
            900,
            SyscallTraceBody::kGetCalldataLen {
                get_calldata_len: SyscallGetCalldataLenTrace {
                    inputs: SyscallGetCalldataLenInputs(),
                    outputs: Some(SyscallGetCalldataLenOutputs {
                        len: 1,
                        auth_token_count: 0,
                    }),
                },
            },
        )]),
        storage_writes: VecM(vec![FlaggedStorageDelta {
            addrkey: AddressAndKey {
                address: ContractAddress::from([address; 32]),
                key: StorageKey::ContractData {
                    contract_data_key: StorageKeyContractData::from(ContractAddress::from(
                        [0xaa; 32],
                    )),
                },
            },
            delta: StorageDelta::kDeltaTypeNonnegativeIntSetAdd {
                nnint: NonnegativeInt128SetAddArgs {
                    set_value: int128_xdr::from(-5_i128),
                    add_value: int128_xdr::from(i128::from(u64::MAX) + 1),
                },
            },
            flags: 2,
        }]),
        status,
        commit_conflict: DbConflictResult::kDbDiagnosticNone,
    }
}

fn invoke(child: Option<InvocationFrameTrace>) -> SyscallTrace {
    syscall(
        800,
        SyscallTraceBody::kInvoke {
            invoke: SyscallInvokeTrace {
                inputs: SyscallInvokeInputs {
                    address: ContractAddress::from([2; 32]),
                    calldata: BytesM(vec![2]),
                    owned_auth_token_ids_list: BytesM(vec![]),
                    inputs: CopyableInvokeInputs {
                        entrypoint_id: 7,
                        gas_limit: 500,
                        flags: 0,
                        reserved: 0,
                    },
                },
                outputs: Some(SyscallInvokeOutputs { child_trace: child }),
            },
        },
    )
}

/// Root calls a child that aborts, then a grandchild under a second child.
fn nested() -> InvocationFrameTrace {
    let mut grandparent = leaf(1, InvocationFrameOutput::Fault);
    let mut second = leaf(
        3,
        InvocationFrameOutput::Return {
            return_buffer: BytesM(vec![9]),
        },
    );
    second.system_calls.0.push(invoke(Some(leaf(
        4,
        InvocationFrameOutput::Return {
            return_buffer: BytesM(vec![]),
        },
    ))));
    grandparent.system_calls.0.extend([
        invoke(Some(leaf(
            2,
            InvocationFrameOutput::Abort {
                abort_buffer: BytesM(vec![0xde, 0xad]),
            },
        ))),
        invoke(Some(second)),
        syscall(
            100,
            SyscallTraceBody::kNonnegativeIntSetAdd {
                nonnegative_int_set_add: SyscallNonnegativeIntSetAddTrace {
                    inputs: SyscallNonnegativeIntSetAddInputs {
                        key: StorageKeyContractData::from(ContractAddress::from([0xbb; 32])),
                        set_value: None,
                        add_value: int128_xdr::from(3_i128),
                    },
                    outputs: None,
                },
            },
        ),
        SyscallTrace {
            status: HostFunctionStatusXdr::Default {
                error: thruput_trace::ffi_enums::HostFnErrorCode::OutOfGas,
            },
            ..syscall(
                50,
                SyscallTraceBody::Default {
                    syscall_number: SyscallNo(60_000),
                },
            )
        },
    ]);
    grandparent.commit_conflict = DbConflictResult::kDbDiagnosticFirst {
        first: DbConflictDiagnostic {
            addrkey: AddressAndKey {
                address: ContractAddress::from([1; 32]),
                key: StorageKey::FreeNativeTokenBalance,
            },
            code: DbConflictCode::Overflow,
        },
    };
    grandparent
}

fn child_frame(call: &SyscallCall) -> Option<u32> {
    match call {
        SyscallCall::Invoke {
            outputs: Some(outputs),
            ..
        } => outputs.child_frame,
        _ => None,
    }
}

#[test]
fn nested_trace_lists_frames_in_call_order_with_links() {
    let trace = SimulationTrace::try_from(&nested()).expect("trace should project");

    let frames: Vec<_> = trace
        .frames
        .iter()
        .map(|frame| (frame.address.0.as_ref()[0], frame.parent, frame.depth))
        .collect();
    assert_eq!(
        frames,
        [
            (1, None, 0),
            (2, Some(0), 1),
            (3, Some(0), 1),
            (4, Some(2), 2)
        ]
    );
    let root_children: Vec<_> = trace.frames[0]
        .syscalls
        .iter()
        .filter_map(|syscall| child_frame(&syscall.call))
        .collect();
    assert_eq!(root_children, [1, 2]);
    assert_eq!(child_frame(&trace.frames[2].syscalls[1].call), Some(3));
}

#[test]
fn trace_json_uses_api_encodings() {
    let value = serde_json::to_value(SimulationTrace::try_from(&nested()).unwrap()).unwrap();
    let root = &value["frames"][0];

    assert_eq!(root["parent"], json!(null));
    assert_eq!(
        root["address"],
        thruput_encoding::encode(&[1; 32]).as_str(),
        "addresses are base58"
    );
    assert_eq!(root["entrypoint"], "0x0101010101010101");
    assert_eq!(root["gasLimit"], "1000");
    assert_eq!(root["status"], json!({"result": "fault"}));
    assert_eq!(
        root["commitConflicts"][0]["code"], "overflow",
        "first conflict is reported"
    );
    assert_eq!(
        root["syscalls"][0],
        json!({
            "gasRemainingAtStart": "900",
            "gasRemainingAtEnd": "890",
            "hostErrorCode": 0,
            "returnCode": 0,
            "call": {
                "syscall": "getCalldataLen",
                "inputs": {},
                "outputs": {"len": 1, "authTokenCount": 0},
            },
        })
    );
    let invoke = &root["syscalls"][1]["call"];
    assert_eq!(invoke["syscall"], "invoke");
    assert_eq!(invoke["inputs"]["entrypointId"], "7");
    assert_eq!(invoke["inputs"]["gasLimit"], "500");
    assert_eq!(invoke["outputs"], json!({"childFrame": 1}));
    assert_eq!(
        root["syscalls"][3]["call"],
        json!({
            "syscall": "nonnegativeIntSetAdd",
            "inputs": {
                "key": format!("0x{}", "bb".repeat(32)),
                "setValue": null,
                "addValue": "3",
            },
            "outputs": null,
        }),
        "no recorded outputs serialize as null"
    );
    assert_eq!(
        root["syscalls"][4],
        json!({
            "gasRemainingAtStart": "50",
            "gasRemainingAtEnd": "40",
            "hostErrorCode": 1,
            "returnCode": null,
            "call": {"syscall": "other", "number": 60000},
        })
    );
    assert_eq!(
        root["storageWrites"][0],
        json!({
            "address": thruput_encoding::encode(&[1; 32]),
            "key": {"kind": "contractData", "key": format!("0x{}", "aa".repeat(32))},
            "flags": 2,
            "delta": {
                "kind": "nonnegativeIntSetAdd",
                "setValue": "-5",
                "addValue": "18446744073709551616",
            },
        })
    );
    assert_eq!(
        value["frames"][1]["status"],
        json!({"result": "abort", "abortData": "0xdead"})
    );
}

#[test]
fn simulation_result_round_trips_with_and_without_trace() {
    let base = json!({
        "stateBlockHeight": "42",
        "output": {"result": "return", "returnData": "0x09"},
        "events": [],
        "gasUsed": "50",
    });
    let decoded: SimulationResult = serde_json::from_value(base.clone()).unwrap();
    assert!(decoded.trace.is_none());
    assert_eq!(
        serde_json::to_value(&decoded).unwrap(),
        base,
        "no trace means no trace field"
    );

    let mut traced = base;
    traced["trace"] = serde_json::to_value(SimulationTrace::try_from(&nested()).unwrap()).unwrap();
    let decoded: DecodedResponse<SimulationResult> =
        serde_json::from_value(traced.clone()).unwrap();
    let DecodedResponse::Known(decoded) = decoded else {
        panic!("a trace from this release is fully supported");
    };
    assert_eq!(
        decoded.trace.as_ref().map(|trace| trace.frames.len()),
        Some(4)
    );
    assert_eq!(serde_json::to_value(&decoded).unwrap(), traced);
}

/// A chain of frames, each invoking the next, `depth` invocations deep.
fn chain(depth: u32) -> InvocationFrameTrace {
    let mut frame = leaf(1, InvocationFrameOutput::Fault);
    for _ in 0..depth {
        let mut parent = leaf(1, InvocationFrameOutput::Fault);
        parent.system_calls.0.push(invoke(Some(frame)));
        frame = parent;
    }
    frame
}

#[test]
fn frames_nest_at_most_the_depth_cap() {
    let deepest = SimulationTrace::try_from(&chain(MAX_TRACE_DEPTH)).expect("at the cap");
    assert_eq!(
        deepest.frames.last().map(|frame| frame.depth),
        Some(MAX_TRACE_DEPTH)
    );
    assert_eq!(
        SimulationTrace::try_from(&chain(MAX_TRACE_DEPTH + 1)).unwrap_err(),
        TraceProjectionError::TooDeep,
        "one level past the cap is refused, not recursed into"
    );
}

#[test]
fn readers_enforce_object_shapes_and_fixed_widths() {
    let valid = serde_json::to_value(SimulationTrace::try_from(&nested()).unwrap()).unwrap();
    let read = |value: &serde_json::Value| serde_json::from_value::<SimulationTrace>(value.clone());
    assert!(read(&valid).is_ok());

    let mut array_inputs = valid.clone();
    array_inputs["frames"][0]["syscalls"][0]["call"]["inputs"] = json!([]);
    assert!(read(&array_inputs).is_err(), "inputs must be an object");

    let mut short = valid.clone();
    short["frames"][0]["entrypoint"] = json!("0x01");
    assert!(read(&short).is_err(), "entrypoint must hold eight bytes");

    let mut short_key = valid.clone();
    short_key["frames"][0]["storageWrites"][0]["key"]["key"] = json!("0xbb");
    assert!(read(&short_key).is_err(), "storage keys must hold 32 bytes");

    let mut wide = valid;
    wide["frames"][0]["syscalls"][0]["hostErrorCode"] = json!(2_147_483_648_u64);
    assert!(read(&wide).is_err(), "host error codes are 32-bit");
}
