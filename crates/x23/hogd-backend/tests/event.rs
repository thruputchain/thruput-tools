use thruput_xdr::event::TxEmittedEvent;
use xdr_common::VecM;

use xdr_common::BytesM;

use thruput_hogd_backend::event::*;

#[test]
fn event_payload_reuses_the_wire_buffer_for_every_topic_count() {
    for num_topics in 0..=MAX_TOPICS {
        let mut bytes = Vec::new();
        for topic in 0..num_topics {
            bytes.extend_from_slice(&[u8::try_from(topic).unwrap(); TOPIC_SIZE]);
        }
        let data: Vec<u8> = (0..=255).collect();
        bytes.extend_from_slice(&data);
        let allocation = bytes.as_ptr();
        let event = parse_emitted_event(TxEmittedEvent {
            contract_address: [7; 32].into(),
            num_topics,
            serialized_event: BytesM(bytes),
        });
        assert_eq!(event.contract_address.0, [7; 32].into());
        assert_eq!(event.data.0, data);
        assert_eq!(event.data.0.as_ptr(), allocation);
        assert_eq!(event.topics.len(), num_topics as usize);
        for (i, topic) in event.topics.iter().enumerate() {
            assert_eq!(topic.0, [u8::try_from(i).unwrap(); TOPIC_SIZE]);
        }
    }
}

#[test]
fn empty_data_is_preserved() {
    for num_topics in 0..=MAX_TOPICS {
        let event = parse_emitted_event(TxEmittedEvent {
            contract_address: [0; 32].into(),
            num_topics,
            serialized_event: BytesM(vec![0; num_topics as usize * TOPIC_SIZE]),
        });
        assert!(event.data.0.is_empty());
        assert_eq!(event.topics.len(), num_topics as usize);
    }
}

#[test]
fn a_payload_shorter_than_its_declared_topics_does_not_panic() {
    for (num_topics, len, topics, data) in [(3, 95, 2, 31), (1, 0, 0, 0), (4, 128, 4, 0)] {
        let event = parse_emitted_event(TxEmittedEvent {
            contract_address: [0; 32].into(),
            num_topics,
            serialized_event: BytesM(vec![0; len]),
        });
        assert_eq!(event.topics.len(), topics);
        assert_eq!(event.data.0.len(), data);
    }
}

#[test]
fn a_payload_is_split_in_wire_order() {
    let first = TxEmittedEvent {
        contract_address: [1; 32].into(),
        num_topics: 1,
        serialized_event: BytesM(vec![9; TOPIC_SIZE + 4]),
    };
    let second = TxEmittedEvent {
        contract_address: [2; 32].into(),
        num_topics: 0,
        serialized_event: BytesM(vec![5]),
    };

    let events = parse_emitted_events(VecM::<_>(vec![first, second]));

    assert_eq!(events.len(), 2);
    assert_eq!(events[0].contract_address.0, [1; 32].into());
    assert_eq!(events[0].data.0, vec![9; 4]);
    assert_eq!(events[1].contract_address.0, [2; 32].into());
    assert_eq!(events[1].data.0, vec![5]);
}
