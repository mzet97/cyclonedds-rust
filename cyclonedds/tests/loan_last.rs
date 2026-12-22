//! `Loan::last()` converts the sample it returns and no other.
//!
//! The latest state of an instance -- a task, rewritten on every chunk -- is
//! the last sample of a loan. Getting it with `to_vec().into_iter().rev().next()`
//! converts every sample of the loan first and throws away all but one. The
//! type below counts its conversions on the calling thread, so the tests can
//! tell one conversion from three.

use cyclonedds::*;
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const DOMAIN: u32 = 0;
static TOPIC_SEQ: AtomicUsize = AtomicUsize::new(0);

/// Samples whatever their state: a disposed instance included.
const ANY_SAMPLE: u32 = cyclonedds_rust_sys::DDS_ANY_SAMPLE_STATE
    | cyclonedds_rust_sys::DDS_ANY_VIEW_STATE
    | cyclonedds_rust_sys::DDS_ANY_INSTANCE_STATE;

thread_local! {
    static CONVERSIONS: Cell<usize> = const { Cell::new(0) };
}

/// How many times `Seq::clone_out` ran on this thread so far.
fn conversions() -> usize {
    CONVERSIONS.with(Cell::get)
}

/// A key and a counter, like a task and the sequence number of its chunk.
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
        "loan_last::Seq"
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

    // SAFETY: the count is kept per thread. The read below is the contract the
    // caller upholds for this call: `ptr` addresses a valid `Seq` that
    // CycloneDDS produced for the descriptor above, and the value copied out
    // owns nothing.
    unsafe fn clone_out(ptr: *const Self) -> DdsResult<Self> {
        if ptr.is_null() {
            return Err(DdsError::BadParameter("null pointer for Seq".to_string()));
        }
        if (ptr as usize) % std::mem::align_of::<Self>() != 0 {
            return Err(DdsError::BadParameter(
                "unaligned pointer for Seq".to_string(),
            ));
        }
        CONVERSIONS.with(|count| count.set(count.get() + 1));
        // SAFETY: `ptr` is non-null, properly aligned, and points to a valid `Seq`.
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
    let seq = TOPIC_SEQ.fetch_add(1, Ordering::Relaxed);
    let name = format!(
        "loan_last_{}_{}_{seq}",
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
fn last_is_the_newest_sample_and_converts_it_alone() {
    let d = matched(4);
    for seq in 1..=3 {
        d.writer.write(&Seq { key: 1, seq }).unwrap();
    }
    wait_for("the three samples to reach the reader", || {
        d.reader.peek().unwrap().len() == 3
    });

    // The instance, without reading anything: `peek` leaves the samples unread.
    let handle = d
        .reader
        .peek()
        .unwrap()
        .iter_native()
        .next()
        .expect("a sample")
        .instance_handle();

    let before = conversions();
    let loan = d.reader.read_instance(handle).unwrap();
    assert_eq!(loan.len(), 3);
    let last = loan
        .last()
        .expect("the loan holds samples with data")
        .unwrap();
    assert_eq!(last.data, Seq { key: 1, seq: 3 });
    assert_eq!(
        conversions() - before,
        1,
        "only the sample returned goes through clone_out"
    );

    // It is the one `iter` ends with.
    assert_eq!(
        loan.iter().last().unwrap().unwrap().data,
        Seq { key: 1, seq: 3 }
    );
}

#[test]
fn last_of_an_empty_loan_is_none() {
    let d = matched(4);

    let loan = d.reader.read_loan().unwrap();
    assert!(loan.is_empty());
    assert!(loan.last().is_none());
    assert_eq!(conversions(), 0);
}

#[test]
fn last_skips_what_carries_no_data() {
    let d = matched(4);
    d.writer.write(&Seq { key: 1, seq: 10 }).unwrap();
    // Key 2 was never written: its dispose reaches the reader on its own, and
    // is the one kind of sample a loan can hold without data.
    d.writer.dispose(&Seq { key: 2, seq: 0 }).unwrap();
    wait_for("the sample and the dispose to reach the reader", || {
        d.reader.peek_mask(ANY_SAMPLE).unwrap().len() == 2
    });

    let before = conversions();
    let loan = d.reader.read_mask(ANY_SAMPLE).unwrap();
    assert_eq!(loan.len(), 2, "the sample and the dispose of key 2");
    let last = loan.last().expect("one of the two carries data").unwrap();
    assert_eq!(last.data, Seq { key: 1, seq: 10 });
    assert_eq!(
        conversions() - before,
        1,
        "the dispose, which carries no data, is not converted"
    );
    assert_eq!(loan.iter().count(), 1, "the other sample carries no data");
}
