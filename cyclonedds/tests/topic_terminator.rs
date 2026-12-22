//! A hand-written `DdsType` whose instructions do not end in `OP_RTS` gets a
//! terminated descriptor.
//!
//! `Topic::create` used to look at the last word only. `OP_RTS` is 0, and so is
//! the offset of a member at offset 0, so `[ADR|4BY, 0]` -- a single `i32`
//! member -- passed for a terminated array and CycloneDDS read past its end:
//! on a heap with garbage after the array that was a hang in
//! `dds_stream_get_ops_info1` or an `abort()`.

use cyclonedds::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const DOMAIN: u32 = 0;
static TOPIC_SEQ: AtomicUsize = AtomicUsize::new(0);

#[repr(C)]
#[derive(Debug, Clone, PartialEq)]
struct Single {
    value: i32,
}

unsafe impl DdsType for Single {
    type Native = Self;

    fn type_name() -> &'static str {
        "SingleMember"
    }

    fn ops() -> Vec<u32> {
        adr(TYPE_4BY | OP_FLAG_SGN, 0)
    }
}

/// Same shape, keyed: the key entry follows the terminator, so the terminator
/// has to be where the key entry expects it.
#[repr(C)]
#[derive(Debug, Clone, PartialEq)]
struct SingleKeyed {
    value: i32,
}

unsafe impl DdsType for SingleKeyed {
    type Native = Self;

    fn type_name() -> &'static str {
        "SingleMemberKeyed"
    }

    fn ops() -> Vec<u32> {
        adr_key(TYPE_4BY | OP_FLAG_SGN, 0)
    }

    fn key_count() -> usize {
        1
    }

    fn keys() -> Vec<KeyDescriptor> {
        vec![KeyDescriptor {
            name: "value".into(),
            ops_path: vec![0],
        }]
    }
}

fn round_trip<T>(topic: &str, samples: Vec<T>)
where
    T: DdsType + Clone + PartialEq + std::fmt::Debug,
{
    let participant = DomainParticipant::new(DOMAIN).unwrap();
    let publisher = Publisher::new(&participant).unwrap();
    let subscriber = Subscriber::new(&participant).unwrap();
    let seq = TOPIC_SEQ.fetch_add(1, Ordering::Relaxed);
    let unique_topic = format!(
        "{topic}_{}_{}_{seq}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let topic = participant.create_topic::<T>(&unique_topic).unwrap();
    let writer = DataWriter::<T>::new(&publisher, &topic).unwrap();
    let reader = DataReader::<T>::new(&subscriber, &topic).unwrap();

    // Volatile: written before the match, a sample goes nowhere.
    let deadline = Instant::now() + Duration::from_secs(10);
    while reader
        .matched_publications()
        .map(|matched| matched.is_empty())
        .unwrap_or(true)
    {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for writer and reader to match"
        );
        std::thread::sleep(Duration::from_millis(10));
    }

    let mut received = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(10);
    for sample in &samples {
        writer.write(sample).unwrap();
        // One at a time: the default history keeps one sample per instance,
        // and an unkeyed topic has a single instance per writer.
        loop {
            match reader.take_next() {
                Ok(Some(sample)) => {
                    received.push(sample.data);
                    break;
                }
                Ok(None) => {}
                Err(err) => panic!("take_next failed: {err}"),
            }
            assert!(
                Instant::now() < deadline,
                "timed out with {} of {} samples",
                received.len(),
                samples.len()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    assert_eq!(received, samples);
}

#[test]
fn single_member_without_terminator_round_trips() {
    round_trip::<Single>(
        "single_member_no_rts",
        vec![Single { value: 42 }, Single { value: -7 }],
    );
}

#[test]
fn keyed_single_member_without_terminator_round_trips() {
    round_trip::<SingleKeyed>(
        "single_member_keyed_no_rts",
        vec![SingleKeyed { value: 42 }, SingleKeyed { value: 43 }],
    );
}

/// The walk that decides has to leave a generated array alone. An unkeyed type
/// whose last member is an unbounded sequence is the shape a wrong sequence
/// size turned into a double terminator: CycloneDDS counts fewer words than the
/// descriptor announces and aborts inside `dds_create_topic`.
#[repr(C)]
#[derive(Debug, Clone, PartialEq, DdsTypeDerive)]
struct DerivedTrailingSequence {
    id: i32,
    values: Vec<i32>,
}

#[test]
fn generated_type_with_a_trailing_sequence_round_trips() {
    round_trip::<DerivedTrailingSequence>(
        "derived_trailing_sequence",
        vec![
            DerivedTrailingSequence {
                id: 1,
                values: vec![10, 20],
            },
            DerivedTrailingSequence {
                id: 2,
                values: Vec::new(),
            },
        ],
    );
}
