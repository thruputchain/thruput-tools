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
};
use thruput_xdr::event::TxEmittedEvent;
use xdr_common::VecM;

/// Width of one event topic.
pub const TOPIC_SIZE: usize = 32;

/// Most topics an event may declare.
pub const MAX_TOPICS: u32 = 3;

/// Split a `TxEmittedEvent` into its topics and data.
///
/// hogd guarantees the layout, so nothing is rejected. A payload shorter than
/// the topics it declares logs a warning and yields only the whole topics it
/// holds.
pub fn parse_emitted_event(raw: TxEmittedEvent) -> EmittedEvent {
    let mut bytes = raw.serialized_event.0;
    let num_topics = (raw.num_topics as usize).min(bytes.len() / TOPIC_SIZE);
    if num_topics < raw.num_topics as usize {
        tracing::warn!(
            declared_topics = raw.num_topics,
            event_len = bytes.len(),
            "event payload is shorter than its declared topics"
        );
    }
    let topics_len = num_topics * TOPIC_SIZE;
    let (chunks, _) = bytes[..topics_len].as_chunks::<TOPIC_SIZE>();
    let topics = chunks.iter().copied().map(Topic).collect();

    // Reuse the owned XDR buffer. Removing the topics shifts only the data
    // bytes; no second payload allocation is needed.
    bytes.drain(..topics_len);

    EmittedEvent {
        contract_address: Base58(raw.contract_address),
        topics,
        data: HexBytes(bytes),
    }
}

/// Split every event in a hogd payload, in wire order.
pub fn parse_emitted_events<const MAX: u32>(raw: VecM<TxEmittedEvent, MAX>) -> Vec<EmittedEvent> {
    raw.0.into_iter().map(parse_emitted_event).collect()
}
