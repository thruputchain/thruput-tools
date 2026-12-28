// Generated from generic_types.spec.xdr - SignedOp interface v0.2.0
// Generated from generic_types.spec.xdr - Wrapper interface v0.1.0
// DO NOT EDIT. Re-run codegen to update.

import * as __gh_protocol from "@thruputchain/protocol";
import * as __gh_protocol_utils from "@thruputchain/protocol/utils";
import * as __gh_contract_spec from "@thruputchain/contract-spec";
import * as __gh_client_contract from "@thruputchain/client/contract";
import * as __gh_signed_op from "@thruputchain/client/signed-op";

const __gh_s = __gh_contract_spec.contractSpecString;

const __gh_entrypoints = {
  SignedOp: {
    v0_2: {
      executeSignedOp: __gh_protocol.contractEntrypointID(__gh_protocol_utils.fromHex("d60af12120609d18")),
    },
  },
  Wrapper: {
    v0_1: {
      wrap: __gh_protocol.contractEntrypointID(__gh_protocol_utils.fromHex("6c01905b300e9059")),
    },
  },
} as const;

export namespace demo {

  export namespace v1 {

    export interface Operation<T> { "block_expiry_height": bigint; "nonce": bigint; "body": T; }

    export interface Request { "amount": bigint; }

    export interface Grant { "amount": bigint; }

    export interface Revoke { "id": bigint; }

    export interface Wrap<U> { "e": __gh_codegen.demo$v1$Either<U>; "o": U | null; }

    export type Either<T> =
      { case: "L"; value: readonly [T] }
      | { case: "R"; value: readonly [T[]] };
  }
}

export namespace SignedOp {

  export namespace v0_2 {

    export interface ExecuteSignedOpArgs {
      op: __gh_codegen.demo$v1$Operation<__gh_codegen.demo$v1$Request>;
      signature: __gh_client_contract.FixedBytes<64>;
    }
    export type ExecuteSignedOpResult = __gh_client_contract.SignedToken<__gh_client_contract.AnyOf<{ "Grant": __gh_codegen.demo$v1$Grant; "Revoke": __gh_codegen.demo$v1$Revoke; }>>;

    export type DeclaredException = never;
    export type Exception = __gh_client_contract.ContractException<DeclaredException>;
  }
}

export namespace Wrapper {

  export namespace v0_1 {

    export interface WrapArgs {
      value: __gh_codegen.demo$v1$Wrap<bigint>;
    }
    export type WrapResult = __gh_codegen.demo$v1$Either<__gh_codegen.demo$v1$Request>;

    export type DeclaredException = never;
    export type Exception = __gh_client_contract.ContractException<DeclaredException>;
  }
}

export const spec: __gh_client_contract.ContractSpec = {
  interfaces: [
    {
      name: __gh_s("SignedOp"),
      vers: __gh_s("0.2.0"),
      throws: [
      ],
      methods: [
        {
          name: __gh_s("execute_signed_op"),
          args: [
            { name: __gh_s("op"), ty: { v: __gh_contract_spec.ContractTypeKind.Named, named: { name: { crate_name: __gh_s("demo"), major: __gh_s("1"), module_path: __gh_s("demo"), declared: __gh_s("Operation") }, args: [{ v: __gh_contract_spec.ContractTypeKind.Named, named: { name: { crate_name: __gh_s("demo"), major: __gh_s("1"), module_path: __gh_s("demo"), declared: __gh_s("Request") }, args: [] } }] } } },
            { name: __gh_s("signature"), ty: { v: __gh_contract_spec.ContractTypeKind.Array, array: { element: { v: __gh_contract_spec.ContractTypeKind.U8 }, len: 64n } } },
          ],
          return_type: { v: __gh_contract_spec.ContractTypeKind.SignedToken, signed_token_payload: { v: __gh_contract_spec.ContractTypeKind.AnyOf, any_of: [{ v: __gh_contract_spec.ContractTypeKind.Named, named: { name: { crate_name: __gh_s("demo"), major: __gh_s("1"), module_path: __gh_s("demo"), declared: __gh_s("Grant") }, args: [] } }, { v: __gh_contract_spec.ContractTypeKind.Named, named: { name: { crate_name: __gh_s("demo"), major: __gh_s("1"), module_path: __gh_s("demo"), declared: __gh_s("Revoke") }, args: [] } }] } },
          effect: null,
        },
      ],
    },
    {
      name: __gh_s("Wrapper"),
      vers: __gh_s("0.1.0"),
      throws: [
      ],
      methods: [
        {
          name: __gh_s("wrap"),
          args: [
            { name: __gh_s("value"), ty: { v: __gh_contract_spec.ContractTypeKind.Named, named: { name: { crate_name: __gh_s("demo"), major: __gh_s("1"), module_path: __gh_s("demo"), declared: __gh_s("Wrap") }, args: [{ v: __gh_contract_spec.ContractTypeKind.U8 }] } } },
          ],
          return_type: { v: __gh_contract_spec.ContractTypeKind.Named, named: { name: { crate_name: __gh_s("demo"), major: __gh_s("1"), module_path: __gh_s("demo"), declared: __gh_s("Either") }, args: [{ v: __gh_contract_spec.ContractTypeKind.Named, named: { name: { crate_name: __gh_s("demo"), major: __gh_s("1"), module_path: __gh_s("demo"), declared: __gh_s("Request") }, args: [] } }] } },
          effect: null,
        },
      ],
    },
  ],
  type_defs: [
    {
      v: __gh_contract_spec.ContractTypeDefKind.TypeDefStruct,
      struct_def: {
        name: { crate_name: __gh_s("demo"), major: __gh_s("1"), module_path: __gh_s("demo"), declared: __gh_s("Operation") },
        type_params: [__gh_s("T")],
        fields: [
          { name: __gh_s("block_expiry_height"), ty: { v: __gh_contract_spec.ContractTypeKind.I64 } },
          { name: __gh_s("nonce"), ty: { v: __gh_contract_spec.ContractTypeKind.U64 } },
          { name: __gh_s("body"), ty: { v: __gh_contract_spec.ContractTypeKind.Encoded, encoded_inner: { v: __gh_contract_spec.ContractTypeKind.TypeParam, type_param: __gh_s("T") } } },
        ],
      },
    },
    {
      v: __gh_contract_spec.ContractTypeDefKind.TypeDefStruct,
      struct_def: {
        name: { crate_name: __gh_s("demo"), major: __gh_s("1"), module_path: __gh_s("demo"), declared: __gh_s("Request") },
        type_params: [],
        fields: [
          { name: __gh_s("amount"), ty: { v: __gh_contract_spec.ContractTypeKind.U64 } },
        ],
      },
    },
    {
      v: __gh_contract_spec.ContractTypeDefKind.TypeDefStruct,
      struct_def: {
        name: { crate_name: __gh_s("demo"), major: __gh_s("1"), module_path: __gh_s("demo"), declared: __gh_s("Grant") },
        type_params: [],
        fields: [
          { name: __gh_s("amount"), ty: { v: __gh_contract_spec.ContractTypeKind.U64 } },
        ],
      },
    },
    {
      v: __gh_contract_spec.ContractTypeDefKind.TypeDefStruct,
      struct_def: {
        name: { crate_name: __gh_s("demo"), major: __gh_s("1"), module_path: __gh_s("demo"), declared: __gh_s("Revoke") },
        type_params: [],
        fields: [
          { name: __gh_s("id"), ty: { v: __gh_contract_spec.ContractTypeKind.U64 } },
        ],
      },
    },
    {
      v: __gh_contract_spec.ContractTypeDefKind.TypeDefStruct,
      struct_def: {
        name: { crate_name: __gh_s("demo"), major: __gh_s("1"), module_path: __gh_s("demo"), declared: __gh_s("Wrap") },
        type_params: [__gh_s("U")],
        fields: [
          { name: __gh_s("e"), ty: { v: __gh_contract_spec.ContractTypeKind.Named, named: { name: { crate_name: __gh_s("demo"), major: __gh_s("1"), module_path: __gh_s("demo"), declared: __gh_s("Either") }, args: [{ v: __gh_contract_spec.ContractTypeKind.TypeParam, type_param: __gh_s("U") }] } } },
          { name: __gh_s("o"), ty: { v: __gh_contract_spec.ContractTypeKind.Option, option_inner: { v: __gh_contract_spec.ContractTypeKind.TypeParam, type_param: __gh_s("U") } } },
        ],
      },
    },
    {
      v: __gh_contract_spec.ContractTypeDefKind.TypeDefUnion,
      union_def: {
        name: { crate_name: __gh_s("demo"), major: __gh_s("1"), module_path: __gh_s("demo"), declared: __gh_s("Either") },
        type_params: [__gh_s("T")],
        cases: [
          {
            name: __gh_s("L"),
            discriminant: 0n,
            case_type: { v: __gh_contract_spec.ContractUnionCaseKind.UnionCaseTuple, tuple: [{ v: __gh_contract_spec.ContractTypeKind.TypeParam, type_param: __gh_s("T") }] },
          },
          {
            name: __gh_s("R"),
            discriminant: 1n,
            case_type: { v: __gh_contract_spec.ContractUnionCaseKind.UnionCaseTuple, tuple: [{ v: __gh_contract_spec.ContractTypeKind.Vector, vector: { element: { v: __gh_contract_spec.ContractTypeKind.TypeParam, type_param: __gh_s("T") }, max_len: 4294967295n } }] },
          },
        ],
      },
    },
  ],
  events: [
  ],
};

const __gh_codecs = __gh_client_contract.createContractCodecContext(spec.type_defs);

export const SignedOp = {
  v0_2: {
    executeSignedOp: __gh_client_contract.defineContractMethod<
      SignedOp.v0_2.ExecuteSignedOpArgs,
      SignedOp.v0_2.ExecuteSignedOpResult,
      SignedOp.v0_2.DeclaredException
    >({
      interfaceName: "SignedOp",
      interfaceVersion: "0.2.0",
      abiName: "execute_signed_op",
      publicName: "executeSignedOp",
      entrypoint: __gh_entrypoints.SignedOp.v0_2.executeSignedOp,
      effect: spec.interfaces[0]!.methods[0]!.effect,
      args: [
        {
          abiName: "op",
          publicName: "op",
          type: spec.interfaces[0]!.methods[0]!.args[0]!.ty,
        },
        {
          abiName: "signature",
          publicName: "signature",
          type: spec.interfaces[0]!.methods[0]!.args[1]!.ty,
        },
      ],
      returnType: spec.interfaces[0]!.methods[0]!.return_type,
      throws: [
      ],
      codecs: __gh_codecs,
    }),
  },
} as const;

export const Wrapper = {
  v0_1: {
    wrap: __gh_client_contract.defineContractMethod<
      Wrapper.v0_1.WrapArgs,
      Wrapper.v0_1.WrapResult,
      Wrapper.v0_1.DeclaredException
    >({
      interfaceName: "Wrapper",
      interfaceVersion: "0.1.0",
      abiName: "wrap",
      publicName: "wrap",
      entrypoint: __gh_entrypoints.Wrapper.v0_1.wrap,
      effect: spec.interfaces[1]!.methods[0]!.effect,
      args: [
        {
          abiName: "value",
          publicName: "value",
          type: spec.interfaces[1]!.methods[0]!.args[0]!.ty,
        },
      ],
      returnType: spec.interfaces[1]!.methods[0]!.return_type,
      throws: [
      ],
      codecs: __gh_codecs,
    }),
  },
} as const;

/** Sign the operations this contract's `SignedOp.execute_signed_op` verifies. */
export const signedOperation = __gh_signed_op.defineSignedOperation<__gh_codegen.demo$v1$Request>({ spec });

// The types the namespaces above refer to, under names no declaration can capture.
export namespace __gh_codegen {
  export type demo$v1$Operation<T> = demo.v1.Operation<T>;
  export type demo$v1$Request = demo.v1.Request;
  export type demo$v1$Grant = demo.v1.Grant;
  export type demo$v1$Revoke = demo.v1.Revoke;
  export type demo$v1$Wrap<U> = demo.v1.Wrap<U>;
  export type demo$v1$Either<T> = demo.v1.Either<T>;
}
