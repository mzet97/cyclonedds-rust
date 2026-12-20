//! `read` hands back what was already read; `read_next` does not.
//!
//! CycloneDDS reads every sample state when a read comes without a mask. The
//! Rust `read`, `read_loan`, `read_instance` and the peeks pass none, so a
//! second call returns the same samples again; `read_next`, `take_next` and
//! the `*_mask` forms with `DDS_NOT_READ_SAMPLE_STATE` skip what was read.
//! That is CycloneDDS's reading of an empty mask, not the DDS default, and a
//! "give me the current state of this instance" call depends on it. The test
//! pins it, so that a change shows up here before it shows up there.

use cyclonedds::*;
use cyclonedds_rust_sys::DDS_NOT_READ_SAMPLE_STATE;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Not one of the domains the other tests of this crate use.
const DOMAIN: u32 = 182;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
struct Seq {
    key: i32,
    seq: i32,
}

// SAFETY: `Native` is `Self`, a `repr(C)` struct of two `i32` whose all-zero
// bit pattern is valid; the two ops describe them, the first as the key, and
// the default `write_to_native` hands CycloneDDS exactly this representation.
unsafe impl DdsType for Seq {
    type Native = Self;

    fn type_name() -> &'static str {
        "read_states::Seq"
    }

    fn ops() -> Vec<u32> {
        let mut ops = Vec::new();
        ops.extend(adr_key(TYPE_4BY | OP_FLAG_SGN, 0));
        ops.extend(adr(TYPE_4BY | OP_FLAG_SGN, 4));
        ops
    }

    fn key_count() -> usize {
        1
    }

    fn keys() -> Vec<KeyDescriptor> {
        vec![KeyDescriptor {
            name: "key".into(),
            ops_path: vec![0],
        }]
    }

    // SAFETY: the contract the caller upholds for this call: `ptr` addresses
    // a valid `Seq` that CycloneDDS produced for the descriptor above, and
    // the value copied out owns nothing.
    unsafe fn clone_out(ptr: *const Self) -> DdsResult<Self> {
        // SAFETY: reading a `Copy` value behind a valid, aligned pointer.
        Ok(unsafe { std::ptr::read(ptr) })
    }
}

/// Both ends of one topic. The fields are listed in the order they have to go:
/// the reader and the writer before what they were created from.
struct Ends {
    reader: DataReader<Seq>,
    writer: DataWriter<Seq>,
    _subscriber: Subscriber,
    _publisher: Publisher,
    _topic: Topic<Seq>,
    _participant: DomainParticipant,
}

/// Waits for `cond` to become true; panics if it does not within 10 s.
fn wait_for(what: &str, mut cond: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !cond() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A reader and a writer on one topic, matched, with a history of `depth`.
fn matched(depth: i32) -> Ends {
    let participant = DomainParticipant::new(DOMAIN).unwrap();
    let publisher = Publisher::new(&participant).unwrap();
    let subscriber = Subscriber::new(&participant).unwrap();
    let name = format!(
        "read_states_{}_{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let topic = participant.create_topic::<Seq>(&name).unwrap();
    let qos = QosBuilder::new()
        .reliable()
        .keep_last(depth)
        .build()
        .unwrap();
    let writer = DataWriter::with_qos(&publisher, &topic, Some(&qos)).unwrap();
    let reader = DataReader::with_qos(&subscriber, &topic, Some(&qos)).unwrap();
    wait_for("writer and reader to match", || {
        reader
            .matched_publications()
            .map(|matched| !matched.is_empty())
            .unwrap_or(false)
    });
    Ends {
        reader,
        writer,
        _subscriber: subscriber,
        _publisher: publisher,
        _topic: topic,
        _participant: participant,
    }
}

#[test]
fn read_returns_what_was_read_and_read_next_does_not() {
    let d = matched(4);
    for seq in 1..=2 {
        d.writer.write(&Seq { key: 1, seq }).unwrap();
    }
    wait_for("the two samples to reach the reader", || {
        d.reader.peek().unwrap().len() == 2
    });

    // The whole history, oldest first.
    let first = vec![Seq { key: 1, seq: 1 }, Seq { key: 1, seq: 2 }];
    assert_eq!(d.reader.read().unwrap(), first);

    // Both were read a moment ago. `read` does not care.
    assert_eq!(d.reader.read().unwrap(), first);
    assert_eq!(d.reader.read_loan().unwrap().len(), 2);

    // `read_next` does.
    assert!(d.reader.read_next().unwrap().is_none());

    // A new sample is unread, and both find it.
    d.writer.write(&Seq { key: 1, seq: 3 }).unwrap();
    wait_for("the sample to reach the reader", || {
        d.reader.peek().unwrap().len() == 3
    });
    let next = d.reader.read_next().unwrap().expect("the unread sample");
    assert_eq!(next.data, Seq { key: 1, seq: 3 });
    assert!(d.reader.read_next().unwrap().is_none());

    // The mask says what `read_next` does.
    assert!(d
        .reader
        .read_mask(DDS_NOT_READ_SAMPLE_STATE)
        .unwrap()
        .is_empty());
    assert_eq!(d.reader.read().unwrap().len(), 3);
}

#[test]
fn read_instance_returns_the_state_of_the_instance_again() {
    let d = matched(8);
    for seq in 1..=3 {
        d.writer.write(&Seq { key: 1, seq }).unwrap();
    }
    wait_for("the three samples to reach the reader", || {
        d.reader.peek().unwrap().len() == 3
    });
    let handle = d
        .reader
        .peek()
        .unwrap()
        .iter_native()
        .next()
        .expect("a sample")
        .instance_handle();

    // Reading the current state of the instance can be repeated: each call
    // sees the whole history of the instance, and the last sample is the
    // current state.
    for _ in 0..3 {
        let loan = d.reader.read_instance(handle).unwrap();
        assert_eq!(loan.len(), 3);
        assert_eq!(
            loan.last().expect("samples with data").unwrap().data,
            Seq { key: 1, seq: 3 }
        );
    }
    assert_eq!(d.reader.take_instance(handle).unwrap().len(), 3);
    assert!(d.reader.read_instance(handle).unwrap().is_empty());
}
