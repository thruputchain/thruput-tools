//! CLI compatibility adapters for the shared contract codec.

use crate::CliError;
#[cfg(test)]
use serde_json::Value;
#[cfg(test)]
use thruput_contract_spec::ContractType;
use thruput_contract_spec::{ContractSpecString, ContractTypeDef};
use thruput_xdr::types::ContractAddress;

pub(crate) use thruput_client::codec::{
    AbortDecodeError, AddressFormatter, CallMetadata, ContractMetadata, DecodedAbort,
    MethodMetadata, SpecMethodMetadata, TypeDefIndex, decode_return_with_addresses,
    format_contract_address,
};

pub(crate) fn encode_args(
    args: &[String],
    metadata: Option<&CallMetadata>,
) -> Result<Vec<u8>, CliError> {
    if metadata.is_none() && args.len() > 1 {
        return Err(CliError::CallEncode {
            path: "arguments".into(),
            message:
                "multiple call arguments require local contract metadata — run `thruput call` from \
         inside the project that defines the contract, or pass a single hex-encoded calldata \
         argument"
                    .into(),
        });
    }
    thruput_client::codec::encode_args(args, metadata).map_err(Into::into)
}

pub(crate) fn parse_contract_address(hex_str: &str) -> Result<ContractAddress, CliError> {
    thruput_client::codec::parse_contract_address(hex_str).map_err(Into::into)
}

pub(crate) fn spec_string_text(value: &ContractSpecString) -> Result<&str, CliError> {
    thruput_client::codec::spec_string_text(value).map_err(Into::into)
}

pub(crate) fn build_type_def_index(
    type_defs: &[ContractTypeDef],
) -> Result<TypeDefIndex<'_>, CliError> {
    thruput_client::codec::build_type_def_index(type_defs).map_err(Into::into)
}

#[cfg(test)]
pub(crate) fn decode_spec_value(
    ty: &ContractType,
    bytes: &[u8],
    type_defs: &TypeDefIndex<'_>,
) -> Result<Value, CliError> {
    thruput_client::codec::decode_spec_value(ty, bytes, type_defs).map_err(Into::into)
}

/// Decode declared exceptions first, then the CLI's standard SDK exception registry.
pub(crate) fn decode_abort(
    bytes: &[u8],
    metadata: Option<&CallMetadata>,
    addresses: AddressFormatter,
) -> Result<DecodedAbort, AbortDecodeError> {
    match thruput_client::codec::decode_abort_with_addresses(bytes, metadata, addresses) {
        Err(AbortDecodeError::Unknown { selector, payload }) => {
            if let Some(ambient) = thruput_spec_tool::describe::lookup_by_selector(selector) {
                let described = thruput_spec_tool::describe::build_describe(ambient);
                return thruput_client::codec::decode_abort_payload_with_addresses(
                    &described.exception.ty,
                    &described.type_defs,
                    selector,
                    &payload,
                    addresses,
                )
                .map(|mut decoded| {
                    // Both come off the entry's own id now; describe used to
                    // repeat them beside it because a joined name could not be
                    // taken apart. The segments are already 'static.
                    decoded.exception_crate = Some(ambient.root.crate_name);
                    decoded.exception_version = Some(ambient.root.major);
                    decoded
                });
            }
            Err(AbortDecodeError::Unknown { selector, payload })
        }
        result => result,
    }
}

pub(crate) fn is_token_too_large(abort: Option<&Result<DecodedAbort, AbortDecodeError>>) -> bool {
    thruput_client::codec::is_erc20_too_large(abort)
        || matches!(abort, Some(Ok(error)) if error.exception_crate == Some("thruput-token-if")
            && error.exception.as_deref() == Some("TokenError") && error.value == "TooLarge")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode_abort(
        bytes: &[u8],
        metadata: Option<&CallMetadata>,
    ) -> Result<DecodedAbort, AbortDecodeError> {
        super::decode_abort(bytes, metadata, format_contract_address)
    }
    #[test]
    fn declared_exception_wins_over_ambient_selector_collision() {
        let selector = <thruput_erc20_if::ERC20Error as thruput_sdk::exn::Exn>::SELECTOR;
        let metadata = CallMetadata::Spec(SpecMethodMetadata {
            interface_name: "Counter".into(),
            version: "0.1.0".into(),
            method: thruput_contract_spec::ContractSpecMethod {
                name: "increment".try_into().unwrap(),
                args: vec![].try_into().unwrap(),
                return_type: ContractType::Void,
                effect: None,
            },
            type_defs: vec![],
            throws: vec![thruput_contract_spec::ContractExceptionType {
                selector,
                ty: ContractType::U64,
            }],
        });
        let bytes = xdrs::cxs::encode(&(selector, 7u64)).unwrap();
        let decoded = decode_abort(&bytes, Some(&metadata)).unwrap();
        assert_eq!(decoded.value, serde_json::json!("7"));
        assert_eq!(decoded.exception_crate, None);
        // An invalid declared payload must not fall back to the ambient registry.
        let malformed = xdrs::cxs::encode(&selector).unwrap();
        assert!(matches!(
            decode_abort(&malformed, Some(&metadata)),
            Err(AbortDecodeError::BadDecode { .. })
        ));
    }

    #[test]
    fn decode_abort_decodes_library_exception_without_metadata() {
        let library = thruput_spec_tool::describe::lookup("LibraryExn")
            .expect("bug: LibraryExn should be registered");
        let described = thruput_spec_tool::describe::build_describe(library);
        let mut bytes = xdrs::cxs::encode(&described.exception.selector).unwrap();
        // LibraryExn is a void union case; use its registered discriminant.
        let thruput_contract_spec::ContractTypeDef::TypeDefUnion { union_def } =
            &described.type_defs[0]
        else {
            panic!("expected LibraryExn union")
        };
        let case = union_def
            .cases
            .iter()
            .find(|case| spec_string_text(&case.name).unwrap() == "NonNegativeIntUnderflow")
            .unwrap();
        bytes.extend(xdrs::cxs::encode(&case.discriminant).unwrap());

        let decoded = decode_abort(&bytes, None).expect("bug: library exception should decode");

        assert_eq!(decoded.exception.as_deref(), Some("LibraryExn"));
        assert_eq!(
            decoded.value,
            serde_json::json!({"case": "NonNegativeIntUnderflow"})
        );
        assert_eq!(decoded.exception_crate, Some("thruput-sdk"));
        assert_eq!(decoded.exception_version, Some("1"));
    }

    #[test]
    fn decode_abort_decodes_erc20_error_without_metadata() {
        let bytes = xdrs::cxs::encode(&(
            <thruput_erc20_if::ERC20Error as thruput_sdk::exn::Exn>::SELECTOR,
            thruput_erc20_if::ERC20Error::TooLarge,
        ))
        .expect("bug: ERC20 exception should encode");

        let decoded = decode_abort(&bytes, None).expect("bug: ERC20 exception should decode");

        assert_eq!(decoded.exception.as_deref(), Some("ERC20Error"));
        assert_eq!(decoded.value, serde_json::json!("TooLarge"));
        assert_eq!(decoded.exception_crate, Some("thruput-erc20-if"));
        assert_eq!(decoded.exception_version, Some("0.1"));
    }

    #[test]
    fn decode_abort_decodes_permit_errors_without_metadata() {
        use thruput_erc20_permit_if::ERC20PermitError;
        use thruput_sdk::exn::Exn;
        use thruput_token_permit_if::TokenPermitError;
        for (bytes, name, origin) in [
            (
                xdrs::cxs::encode(&(ERC20PermitError::SELECTOR, ERC20PermitError::NotSpender)),
                "ERC20PermitError",
                "thruput-erc20-permit-if",
            ),
            (
                xdrs::cxs::encode(&(TokenPermitError::SELECTOR, TokenPermitError::NotSpender)),
                "TokenPermitError",
                "thruput-token-permit-if",
            ),
        ] {
            let decoded = decode_abort(&bytes.unwrap(), None);
            assert!(!is_token_too_large(Some(&decoded)));
            let decoded = decoded.unwrap();
            assert_eq!(decoded.exception.as_deref(), Some(name));
            assert_eq!(decoded.value, serde_json::json!("NotSpender"));
            assert_eq!(decoded.exception_crate, Some(origin));
            assert_eq!(decoded.exception_version, Some("0.1"));
        }
    }

    #[test]
    fn token_overdraft_retains_its_exception_identity() {
        use thruput_sdk::exn::Exn;
        use thruput_token_if::TokenError;
        let bytes = xdrs::cxs::encode(&(TokenError::SELECTOR, TokenError::TooLarge)).unwrap();
        let decoded = decode_abort(&bytes, None);
        assert!(is_token_too_large(Some(&decoded)));
        assert_eq!(decoded.unwrap().exception.as_deref(), Some("TokenError"));
    }

    #[test]
    fn describe_registry_covers_wallet_ambient_exceptions() {
        // The registry's label/selector consistency is asserted upstream in
        // thruput-spec-tool; this only pins that the exceptions the CLI's
        // wallet flows depend on stay registered.
        for name in [
            "LibraryExn",
            "ERC20Error",
            "SignedOpError",
            "ERC20PermitError",
            "TokenError",
            "TokenPermitError",
        ] {
            assert!(
                thruput_spec_tool::describe::lookup(name).is_some(),
                "{name} missing from the describe registry"
            );
        }
    }
}
