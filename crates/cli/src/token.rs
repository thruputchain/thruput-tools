use std::path::Path;

use thruput_json_rpc_types::events::{
    BlockAnchor, ContractAddressList, EventFilter, EventFilterList, EventQuery, EventTopicFilter,
    IterationOrder, PaginationCursor, TopicList,
};
use thruput_json_rpc_types::hex::Topic;
use thruput_json_rpc_types::{ContractAddress, events::IdentifiedEvent};
use xdr_common::VecM;

use crate::account_resolution::resolve_address_target;
use crate::config::{ProfileOverrides, resolve_profile_with_overrides};
use crate::events::fetch_event_page;
use crate::events_json::RawEventReport;
use crate::pagination::{parse_cursor, parse_limit};
use crate::result::CommandResult;
use crate::terminal::terminal_safe;
use crate::token_json::{
    DecodedTokenTransferReport, TOKEN_TRANSFERS_JSON_SCHEMA_VERSION, TokenParticipantFilter,
    TokenTransferDecodeStatus, TokenTransferKind, TokenTransferRecordReport, TokenTransfersReport,
};
use crate::tx_utils::format_tx_hash;
use crate::{CliError, Print};

/// List one newest-first page of ERC20 and Token movements.
#[expect(clippy::too_many_arguments)]
pub fn transfers(
    token_input: &str,
    from_input: Option<&str>,
    to_input: Option<&str>,
    account_input: Option<&str>,
    limit_input: Option<&str>,
    cursor_input: Option<&str>,
    project_start: &Path,
    profile_name: Option<&str>,
    overrides: &ProfileOverrides,
    cmd: &'static str,
    print: &Print,
) -> Result<(), CliError> {
    if account_input.is_some() && (from_input.is_some() || to_input.is_some()) {
        return Err(CliError::InvalidTokenTransferOptions {
            message: "`--account` cannot be combined with `--from` or `--to`".into(),
        });
    }
    let limit = parse_token_transfer_limit(limit_input)?;
    let cursor = parse_token_transfer_cursor(cursor_input)?;
    let continuation_requested = cursor_input.is_some();
    let profile = resolve_profile_with_overrides(project_start, profile_name, overrides)?;
    let rpc_url = profile.rpc_endpoint()?.to_owned();
    let token_address = ContractAddress::from(resolve_address_target(&profile, token_input)?);
    let from = from_input
        .map(|input| resolve_address_target(&profile, input).map(ContractAddress::from))
        .transpose()?;
    let to = to_input
        .map(|input| resolve_address_target(&profile, input).map(ContractAddress::from))
        .transpose()?;
    let account = account_input
        .map(|input| resolve_address_target(&profile, input).map(ContractAddress::from))
        .transpose()?;
    let participant_filter =
        participant_report(from_input, from, to_input, to, account_input, account);
    let filters = transfer_filters(token_address, from, to, account);
    let query = EventQuery {
        filters: EventFilterList(VecM(filters)),
        order: IterationOrder::Descending,
        anchor: BlockAnchor::AtEnd,
        cursor,
        limit,
    };

    let rt =
        tokio::runtime::Runtime::new().map_err(|error| CliError::RuntimeInit(error.to_string()))?;
    let task = crate::print::progress::Task::start(print, "Reading token transfers", true);
    let page = rt.block_on(fetch_event_page(&rpc_url, query))?;
    let _ = task.finish();
    let report = TokenTransfersReport {
        schema_version: TOKEN_TRANSFERS_JSON_SCHEMA_VERSION,
        profile: profile.name,
        rpc_url,
        token_input: token_input.to_owned(),
        token_address,
        participant_filter,
        records: page
            .events
            .into_iter()
            .map(decode_transfer_record)
            .collect(),
        cursor: page.cursor,
        latest_block: page.latest_block,
        oldest_block: page.oldest_block,
    };

    if !print.is_json() {
        print.group(
            crate::print::Outcome::Information,
            "Token transfers",
            |print| print_transfers(&report, continuation_requested, print),
        );
    }
    print.json(&CommandResult::new(cmd, report))
}

fn parse_token_transfer_limit(input: Option<&str>) -> Result<u32, CliError> {
    parse_limit(input).map_err(|error| CliError::InvalidTokenTransferLimit {
        display_input: terminal_safe(&error.input),
        input: error.input,
        message: error.message,
    })
}

fn parse_token_transfer_cursor(input: Option<&str>) -> Result<PaginationCursor, CliError> {
    parse_cursor(input).map_err(|error| CliError::InvalidTokenTransferCursor {
        display_input: terminal_safe(&error.input),
        input: error.input,
        message: error.message,
    })
}

fn participant_report(
    from_input: Option<&str>,
    from: Option<ContractAddress>,
    to_input: Option<&str>,
    to: Option<ContractAddress>,
    account_input: Option<&str>,
    account: Option<ContractAddress>,
) -> Option<TokenParticipantFilter> {
    match (from_input, from, to_input, to, account_input, account) {
        (_, _, _, _, Some(input), Some(address)) => Some(TokenParticipantFilter::Account {
            input: input.to_owned(),
            address,
        }),
        (Some(from_input), Some(from), Some(to_input), Some(to), _, _) => {
            Some(TokenParticipantFilter::FromTo {
                from_input: from_input.to_owned(),
                from,
                to_input: to_input.to_owned(),
                to,
            })
        }
        (Some(input), Some(address), _, _, _, _) => Some(TokenParticipantFilter::From {
            input: input.to_owned(),
            address,
        }),
        (_, _, Some(input), Some(address), _, _) => Some(TokenParticipantFilter::To {
            input: input.to_owned(),
            address,
        }),
        _ => None,
    }
}

impl TokenTransferKind {
    fn signatures(self) -> [[u8; 32]; 2] {
        use thruput_erc20_if as erc20;
        use thruput_token_if as token;
        match self {
            Self::Transfer => [
                *erc20::TransferEvent::SIGNATURE,
                *token::TransferEvent::SIGNATURE,
            ],
            Self::Mint => [*erc20::MintEvent::SIGNATURE, *token::MintEvent::SIGNATURE],
            Self::Burn => [*erc20::BurnEvent::SIGNATURE, *token::BurnEvent::SIGNATURE],
        }
    }
}

fn transfer_filters(
    token: ContractAddress,
    from: Option<ContractAddress>,
    to: Option<ContractAddress>,
    account: Option<ContractAddress>,
) -> Vec<EventFilter> {
    use TokenTransferKind::{Burn, Mint, Transfer};
    if let Some(account) = account {
        return vec![
            transfer_filter(token, Transfer, Some(account), None),
            transfer_filter(token, Transfer, None, Some(account)),
            transfer_filter(token, Mint, Some(account), None),
            transfer_filter(token, Burn, Some(account), None),
        ];
    }
    let mut filters = vec![transfer_filter(token, Transfer, from, to)];
    // A mint has no sender and a burn has no recipient. Neither matches an
    // explicit constraint on its absent participant, including the zero address.
    if from.is_none() {
        filters.push(transfer_filter(token, Mint, to, None));
    }
    if to.is_none() {
        filters.push(transfer_filter(token, Burn, from, None));
    }
    filters
}

fn transfer_filter(
    token: ContractAddress,
    kind: TokenTransferKind,
    first: Option<ContractAddress>,
    second: Option<ContractAddress>,
) -> EventFilter {
    EventFilter {
        contract_addresses: ContractAddressList(VecM(vec![token])),
        topics: EventTopicFilter {
            topic0: TopicList(VecM(kind.signatures().map(Topic).to_vec())),
            topic1: TopicList(VecM(first.map(address_topic).into_iter().collect())),
            topic2: TopicList(VecM(second.map(address_topic).into_iter().collect())),
        },
    }
}

fn address_topic(address: ContractAddress) -> Topic {
    let bytes: [u8; 32] = address
        .0
        .as_ref()
        .try_into()
        .expect("bug: contract address must contain 32 bytes");
    Topic(bytes)
}

fn decode_transfer_record(event: IdentifiedEvent) -> TokenTransferRecordReport {
    let raw: RawEventReport = event.into();
    match decode_transfer(&raw) {
        Ok(transfer) => TokenTransferRecordReport {
            raw,
            decode_status: TokenTransferDecodeStatus::Decoded,
            transfer: Some(transfer),
            decode_error: None,
        },
        Err(error) => TokenTransferRecordReport {
            raw,
            decode_status: TokenTransferDecodeStatus::Malformed,
            transfer: None,
            decode_error: Some(terminal_safe(&error.to_string())),
        },
    }
}

/// Why a raw event could not be read as a canonical token transfer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
enum TokenTransferDecodeError {
    /// Topic 0 does not name a transfer, mint, or burn.
    #[error("topic 0 is not a canonical token event signature")]
    UnknownSignature,
    /// The event carries a different topic count than its kind defines.
    #[error("expected {expected} topics, got {actual}")]
    TopicCount { expected: usize, actual: usize },
    /// The data section is not an XDR amount.
    #[error("failed to decode transfer amount: {0}")]
    Amount(String),
    /// The data section holds more than the amount.
    #[error("{remaining} unread byte(s) remain after decoding transfer amount")]
    TrailingData { remaining: usize },
    /// The amount decoded but a transfer cannot move a negative quantity.
    #[error("transfer amount must be nonnegative")]
    NegativeAmount,
}

fn decode_transfer(
    raw: &RawEventReport,
) -> Result<DecodedTokenTransferReport, TokenTransferDecodeError> {
    use TokenTransferKind::{Burn, Mint, Transfer};
    let signature = raw
        .topics
        .first()
        .ok_or(TokenTransferDecodeError::UnknownSignature)?;
    let kind = [Transfer, Mint, Burn]
        .into_iter()
        .find(|kind| kind.signatures().contains(&signature.0))
        .ok_or(TokenTransferDecodeError::UnknownSignature)?;
    let expected_topics = match kind {
        Transfer => 3,
        Mint | Burn => 2,
    };
    if raw.topics.len() != expected_topics {
        return Err(TokenTransferDecodeError::TopicCount {
            expected: expected_topics,
            actual: raw.topics.len(),
        });
    }
    let participant = |index: usize| {
        ContractAddress::from(thruput_xdr::types::ContractAddress::from(
            raw.topics[index].0,
        ))
    };
    let (from, to) = match kind {
        TokenTransferKind::Transfer => (Some(participant(1)), Some(participant(2))),
        TokenTransferKind::Mint => (None, Some(participant(1))),
        TokenTransferKind::Burn => (Some(participant(1)), None),
    };
    let mut reader = xdrs::cxs::buf_reader::BufReader::new(&raw.data.0);
    let amount: i128 = xdrs::read_xdr(&mut reader)
        .map_err(|error| TokenTransferDecodeError::Amount(error.to_string()))?;
    if reader.remaining() != 0 {
        return Err(TokenTransferDecodeError::TrailingData {
            remaining: reader.remaining(),
        });
    }
    if amount < 0 {
        return Err(TokenTransferDecodeError::NegativeAmount);
    }
    Ok(DecodedTokenTransferReport {
        kind,
        from,
        to,
        raw_amount: amount.to_string(),
    })
}

fn print_transfers(report: &TokenTransfersReport, continuation_requested: bool, print: &Print) {
    if print.is_quiet() {
        return;
    }
    let token = print.address(&report.token_address.0);
    if print.address_text(&report.token_input) != token {
        print.detail("token", terminal_safe(&report.token_input));
    }
    print.detail("token address", token);
    if let Some(filter) = &report.participant_filter {
        print.detail(
            "participant filter",
            format_participant_filter(filter, print),
        );
    }
    print.detail("latest indexed block", report.latest_block.as_blocks());
    print.detail("oldest retained block", report.oldest_block.as_blocks());

    if report.records.is_empty() {
        let message = if !report.cursor.0.is_empty() {
            "no displayable events in this page; continue with cursor"
        } else if continuation_requested {
            "no events returned; no continuation cursor"
        } else {
            "no events found; stream exhausted"
        };
        print.detail("transfers", message);
    } else {
        for record in &report.records {
            print.status("");
            if let Some(transfer) = &record.transfer {
                print.status(transfer_kind_label(transfer.kind));
                print.detail("height", record.raw.block_height.as_blocks());
                print.detail("sequence", record.raw.sequence_number);
                print.detail("txn", format_tx_hash(&record.raw.tx_hash));
                if let Some(from) = transfer.from {
                    print.detail("from", print.address(&from.0));
                }
                if let Some(to) = transfer.to {
                    print.detail("to", print.address(&to.0));
                }
                print.detail("raw amount", &transfer.raw_amount);
            } else {
                print.warn(format_args!(
                    "malformed transfer event at height {} sequence {}",
                    record.raw.block_height.as_blocks(),
                    record.raw.sequence_number
                ));
                print.status("malformed transfer");
                print.detail("height", record.raw.block_height.as_blocks());
                print.detail("sequence", record.raw.sequence_number);
                print.detail("txn", format_tx_hash(&record.raw.tx_hash));
                for (index, topic) in record.raw.topics.iter().enumerate() {
                    print.detail(
                        &format!("topic {index}"),
                        format_args!("0x{}", hex::encode(topic.0)),
                    );
                }
                print.detail(
                    "data",
                    format_args!("0x{}", hex::encode(&record.raw.data.0)),
                );
                print.detail(
                    "decode",
                    record
                        .decode_error
                        .as_deref()
                        .unwrap_or("malformed transfer event"),
                );
            }
        }
    }
    if !report.cursor.0.is_empty() {
        print.status("");
        print.detail(
            "next cursor",
            format_args!("0x{}", hex::encode(&report.cursor.0)),
        );
    }
}

fn format_participant_filter(filter: &TokenParticipantFilter, print: &Print) -> String {
    let participant = |input: &str, address: &ContractAddress| {
        let formatted = print.address(&address.0);
        if print.address_text(input) == formatted {
            formatted
        } else {
            format!("{} ({formatted})", terminal_safe(input))
        }
    };
    match filter {
        TokenParticipantFilter::From { input, address } => {
            format!("from {}", participant(input, address))
        }
        TokenParticipantFilter::To { input, address } => {
            format!("to {}", participant(input, address))
        }
        TokenParticipantFilter::FromTo {
            from_input,
            from,
            to_input,
            to,
        } => format!(
            "from {} to {}",
            participant(from_input, from),
            participant(to_input, to),
        ),
        TokenParticipantFilter::Account { input, address } => {
            format!("account {}", participant(input, address))
        }
    }
}

fn transfer_kind_label(kind: TokenTransferKind) -> &'static str {
    match kind {
        TokenTransferKind::Mint => "mint",
        TokenTransferKind::Burn => "burn",
        TokenTransferKind::Transfer => "transfer",
    }
}

#[cfg(test)]
mod tests {
    use thruput_erc20_if::{BurnEvent, CONTRACT_ADDR_ZERO, MintEvent, TransferEvent};
    use thruput_json_rpc_types::events::{EmittedEvent, IdentifiedEvent};
    use thruput_json_rpc_types::hex::{HexBytes, Topic};
    use thruput_json_rpc_types::{BlockHeight, ContractAddress};

    use super::{address_topic, decode_transfer_record, transfer_filters};
    use crate::token_json::{TokenTransferDecodeStatus, TokenTransferKind};

    fn event(from: [u8; 32], to: [u8; 32], amount: i128) -> IdentifiedEvent {
        let from_address = thruput_sdk::ContractAddress::from(from);
        let to_address = thruput_sdk::ContractAddress::from(to);
        let transfer = TransferEvent::new(&from_address, &to_address, amount);
        IdentifiedEvent {
            tx_hash: thruput_json_rpc_types::transaction::TxHash(
                thruput_xdr::types::SHA256Hash::from([0x44; 32]).into(),
            ),
            block_height: BlockHeight::from_blocks(8),
            sequence_number: 0,
            event: EmittedEvent {
                contract_address: ContractAddress::from(thruput_xdr::types::ContractAddress::from(
                    [0x55; 32],
                )),
                topics: vec![Topic(*TransferEvent::SIGNATURE), Topic(from), Topic(to)],
                data: HexBytes(xdrs::cxs::encode(&transfer).unwrap()),
            },
        }
    }

    #[test]
    fn zero_address_participation_does_not_imply_supply_change() {
        let zero_address = (*CONTRACT_ADDR_ZERO).into_inner();
        for (from, to, expected) in [
            ([1; 32], [2; 32], TokenTransferKind::Transfer),
            (zero_address, [2; 32], TokenTransferKind::Transfer),
            ([1; 32], zero_address, TokenTransferKind::Transfer),
            (zero_address, zero_address, TokenTransferKind::Transfer),
        ] {
            let record = decode_transfer_record(event(from, to, 0));
            assert_eq!(record.decode_status, TokenTransferDecodeStatus::Decoded);
            assert_eq!(record.transfer.unwrap().kind, expected);
        }
    }

    fn supply_event(mint: bool, participant: [u8; 32], amount: i128) -> IdentifiedEvent {
        let address = thruput_sdk::ContractAddress::from(participant);
        let mut record = event(participant, participant, amount);
        let (signature, data) = if mint {
            (
                *MintEvent::SIGNATURE,
                xdrs::cxs::encode(&MintEvent::new(&address, amount)).unwrap(),
            )
        } else {
            (
                *BurnEvent::SIGNATURE,
                xdrs::cxs::encode(&BurnEvent::new(&address, amount)).unwrap(),
            )
        };
        record.event.topics = vec![Topic(signature), Topic(participant)];
        record.event.data = HexBytes(data);
        record
    }

    #[test]
    fn canonical_supply_events_have_only_their_actual_participant() {
        for mint in [true, false] {
            for participant in [[2; 32], (*CONTRACT_ADDR_ZERO).into_inner()] {
                let record = decode_transfer_record(supply_event(mint, participant, 125));
                assert_eq!(record.decode_status, TokenTransferDecodeStatus::Decoded);
                let transfer = record.transfer.unwrap();
                let address =
                    ContractAddress::from(thruput_xdr::types::ContractAddress::from(participant));
                assert_eq!(
                    transfer.kind,
                    if mint {
                        TokenTransferKind::Mint
                    } else {
                        TokenTransferKind::Burn
                    }
                );
                assert_eq!(transfer.from, if mint { None } else { Some(address) });
                assert_eq!(transfer.to, if mint { Some(address) } else { None });
                assert_eq!(transfer.raw_amount, "125");
            }
        }
    }

    #[test]
    fn malformed_supply_events_preserve_raw_evidence() {
        for mint in [true, false] {
            let valid = supply_event(mint, [2; 32], 125);
            let mut missing_participant = valid.clone();
            missing_participant.event.topics.pop();
            let mut extra_participant = valid.clone();
            extra_participant.event.topics.push(Topic([3; 32]));
            let mut trailing = valid.clone();
            trailing.event.data.0.push(0);
            let mut truncated = valid;
            truncated.event.data.0.clear();
            for event in [
                missing_participant,
                extra_participant,
                trailing,
                truncated,
                supply_event(mint, [2; 32], -1),
            ] {
                let raw_data = event.event.data.clone();
                let record = decode_transfer_record(event);
                assert_eq!(record.decode_status, TokenTransferDecodeStatus::Malformed);
                assert!(record.transfer.is_none());
                assert!(record.decode_error.is_some());
                assert_eq!(record.raw.data, raw_data);
            }
        }
    }

    #[test]
    fn self_transfer_remains_a_transfer() {
        let record = decode_transfer_record(event([1; 32], [1; 32], 0));

        assert_eq!(record.transfer.unwrap().kind, TokenTransferKind::Transfer);
    }

    #[test]
    fn negative_amount_is_malformed() {
        let record = decode_transfer_record(event([1; 32], [2; 32], -1));
        assert_eq!(record.decode_status, TokenTransferDecodeStatus::Malformed);
        assert!(record.decode_error.unwrap().contains("nonnegative"));
    }

    #[test]
    fn rejects_noncanonical_topic_shapes_and_amount_encoding() {
        let mut too_few_topics = event([1; 32], [2; 32], 1);
        too_few_topics.event.topics.pop();
        assert!(
            decode_transfer_record(too_few_topics)
                .decode_error
                .unwrap()
                .contains("expected 3 topics")
        );

        let mut wrong_signature = event([1; 32], [2; 32], 1);
        wrong_signature.event.topics[0] = Topic([0xff; 32]);
        assert!(
            decode_transfer_record(wrong_signature)
                .decode_error
                .unwrap()
                .contains("signature")
        );

        let mut trailing_data = event([1; 32], [2; 32], 1);
        trailing_data.event.data.0.push(0);
        assert!(
            decode_transfer_record(trailing_data)
                .decode_error
                .unwrap()
                .contains("unread byte")
        );

        let mut truncated_data = event([1; 32], [2; 32], 1);
        truncated_data.event.data.0.clear();
        assert!(
            decode_transfer_record(truncated_data)
                .decode_error
                .unwrap()
                .contains("decode transfer amount")
        );
    }

    #[test]
    fn builds_from_to_and_account_filters() {
        let token = ContractAddress::from(thruput_xdr::types::ContractAddress::from([1; 32]));
        let from = ContractAddress::from(thruput_xdr::types::ContractAddress::from([2; 32]));
        let to = ContractAddress::from(thruput_xdr::types::ContractAddress::from([3; 32]));
        let signature = Topic(*TransferEvent::SIGNATURE);

        let from_to = transfer_filters(token, Some(from), Some(to), None);
        assert_eq!(from_to.len(), 1);
        assert_eq!(from_to[0].contract_addresses.0.0, vec![token]);
        assert_eq!(
            from_to[0].topics.topic0.0.0,
            vec![
                signature,
                Topic(*thruput_token_if::TransferEvent::SIGNATURE)
            ]
        );
        assert_eq!(from_to[0].topics.topic1.0.0, vec![address_topic(from)]);
        assert_eq!(from_to[0].topics.topic2.0.0, vec![address_topic(to)]);

        let account = transfer_filters(token, None, None, Some(from));
        assert_eq!(account.len(), 4);
        assert_eq!(account[0].topics.topic1.0.0, vec![address_topic(from)]);
        assert!(account[0].topics.topic2.0.0.is_empty());
        assert!(account[1].topics.topic1.0.0.is_empty());
        assert_eq!(account[1].topics.topic2.0.0, vec![address_topic(from)]);
    }
}
