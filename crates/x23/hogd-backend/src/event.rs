//! Split hogd's flat event payload into the public topics-and-data shape.
//!
//! hogd stores events as `TxEmittedEvent { contract_address, num_topics,
//! serialized_event }` where `serialized_event` is
//! `topic0 (32B) || topic1 (32B) || ... || data (remaining bytes)`.
//! `num_topics` (0–3) is the split point; the total payload is at most
//! 1024 bytes.

use thruput_json_rpc_types::{
    base58::Base58,
    events::EmittedEvent,
    hex::{HexBytes, Topic},
    transaction::TxHash,
};
use thruput_xdr::event::TxEmittedEvent;
use xdr_common::VecM;

/// Width of one event topic.
pub const TOPIC_SIZE: usize = 32;

/// Most topics an event may declare.
pub const MAX_TOPICS: u32 = 3;

/// Parse a `TxEmittedEvent` into an `EmittedEvent` with split topics and data.
///
/// Returns `None` if the event is malformed — `num_topics` above
/// [`MAX_TOPICS`], or a `serialized_event` too short for the topics it
/// declares — and logs a warning naming the reason. `tx_hash` identifies a
/// committed transaction when available; simulations pass `None`.
pub fn parse_emitted_event(raw: TxEmittedEvent, tx_hash: Option<TxHash>) -> Option<EmittedEvent> {
    let num_topics = raw.num_topics;
    if num_topics > MAX_TOPICS {
        tracing::warn!(?tx_hash, num_topics, "event has too many topics");
        return None;
    }

    let mut bytes = raw.serialized_event.0;
    let topics_len = num_topics as usize * TOPIC_SIZE;
    if bytes.len() < topics_len {
        tracing::warn!(
            ?tx_hash,
            num_topics,
            event_len = bytes.len(),
            "serialized_event too short for declared topics"
        );
        return None;
    }

    let mut topics = Vec::with_capacity(num_topics as usize);
    for i in 0..num_topics as usize {
        let start = i * TOPIC_SIZE;
        let mut topic = [0u8; TOPIC_SIZE];
        topic.copy_from_slice(&bytes[start..start + TOPIC_SIZE]);
        topics.push(Topic(topic));
    }

    // Reuse the owned XDR buffer. Removing at most three topics shifts only
    // the data bytes; no second payload allocation is needed.
    bytes.drain(..topics_len);

    Some(EmittedEvent {
        contract_address: Base58(raw.contract_address),
        topics,
        data: HexBytes(bytes),
    })
}

/// Parse every event in a hogd payload, in wire order.
///
/// Returns `None` if any event is malformed, so a payload is either decoded
/// whole or rejected. The const bound is the payload's own cap — receipts and
/// view results declare different ones — so callers pass their wire vector as
/// it comes. `tx_hash` identifies committed transactions; simulations pass
/// `None`.
pub fn parse_emitted_events<const MAX: u32>(
    raw: VecM<TxEmittedEvent, MAX>,
    tx_hash: Option<TxHash>,
) -> Option<Vec<EmittedEvent>> {
    raw.0
        .into_iter()
        .map(|event| parse_emitted_event(event, tx_hash))
        .collect()
}
