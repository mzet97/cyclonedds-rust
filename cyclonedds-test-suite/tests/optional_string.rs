// Regression for `optional-string-derive`: `#[derive(DdsType)]` must round-trip an
// `Option<String>` field. `idlc` emits OPT without EXT for optional unbounded strings
// (the member is an inline `char*`; null means absent).

use cyclonedds::*;
use cyclonedds_test_suite::{short_delay, unique_topic, wait_for};
use std::time::Duration;

#[repr(C)]
#[derive(Debug, Clone, PartialEq, DdsTypeDerive)]
struct OptionalStringMessage {
    #[key]
    id: i32,
    note: Option<String>,
}

#[test]
fn optional_string_round_trips() {
    let participant = DomainParticipant::new(0).unwrap();
    let publisher = participant.create_publisher().unwrap();
    let subscriber = participant.create_subscriber().unwrap();
    let topic = participant
        .create_topic::<OptionalStringMessage>(&unique_topic("optional_string"))
        .unwrap();
    let writer = publisher.create_writer(&topic).unwrap();
    let reader = subscriber.create_reader(&topic).unwrap();

    short_delay();

    writer
        .write(&OptionalStringMessage {
            id: 1,
            note: Some("hi".to_string()),
        })
        .unwrap();
    assert!(wait_for(Duration::from_secs(2), || !reader
        .read()
        .unwrap()
        .is_empty()));
    let taken = reader.take().unwrap();
    assert!(!taken.is_empty());
    assert_eq!(taken[0].id, 1);
    assert_eq!(taken[0].note.as_deref(), Some("hi"));

    writer
        .write(&OptionalStringMessage { id: 2, note: None })
        .unwrap();
    assert!(wait_for(Duration::from_secs(2), || reader
        .read()
        .unwrap()
        .iter()
        .any(|s| s.id == 2)));
    let taken = reader.take().unwrap();
    let sample = taken.iter().find(|s| s.id == 2).expect("id=2 sample");
    assert_eq!(sample.note, None);
}

#[repr(C)]
#[derive(Debug, Clone, PartialEq, DdsTypeDerive)]
struct MidOptionalStringMessage {
    #[key]
    id: i32,
    note: Option<String>,
    tail: i64,
}

/// The optional string is not the last member here, and `Some("")` must
/// stay distinct from `None` (allocated empty string vs null pointer).
#[test]
fn optional_string_mid_field_and_empty_round_trip() {
    let participant = DomainParticipant::new(0).unwrap();
    let publisher = participant.create_publisher().unwrap();
    let subscriber = participant.create_subscriber().unwrap();
    let topic = participant
        .create_topic::<MidOptionalStringMessage>(&unique_topic("optional_string_mid"))
        .unwrap();
    let writer = publisher.create_writer(&topic).unwrap();
    let reader = subscriber.create_reader(&topic).unwrap();

    short_delay();

    for sample in [
        MidOptionalStringMessage {
            id: 1,
            note: Some(String::new()),
            tail: 10,
        },
        MidOptionalStringMessage {
            id: 2,
            note: None,
            tail: 20,
        },
        MidOptionalStringMessage {
            id: 3,
            note: Some("mid".to_string()),
            tail: 30,
        },
    ] {
        writer.write(&sample).unwrap();
    }

    assert!(wait_for(Duration::from_secs(2), || reader
        .read()
        .unwrap()
        .len()
        >= 3));
    let taken = reader.take().unwrap();
    assert_eq!(taken.len(), 3);
    for expected in [(1, Some(""), 10), (2, None, 20), (3, Some("mid"), 30)] {
        let sample = taken
            .iter()
            .find(|s| s.id == expected.0)
            .unwrap_or_else(|| panic!("id={} sample", expected.0));
        assert_eq!(sample.note.as_deref(), expected.1);
        assert_eq!(sample.tail, expected.2);
    }
}

#[repr(C)]
#[derive(Debug, Clone, PartialEq, DdsTypeDerive)]
struct OptionalDdsStringMessage {
    #[key]
    id: i32,
    note: Option<DdsString>,
}

/// Regression for issue #89: `Option<DdsString>` must take the same inline
/// `char*` path as `Option<String>` (`OP_ADR | OP_FLAG_OPT | TYPE_STR`, no
/// `EXT`; null pointer means absent). Written `Some(..)` must read back
/// intact and `None` must read back as `None`.
#[test]
fn optional_dds_string_round_trips() {
    let participant = DomainParticipant::new(0).unwrap();
    let publisher = participant.create_publisher().unwrap();
    let subscriber = participant.create_subscriber().unwrap();
    let topic = participant
        .create_topic::<OptionalDdsStringMessage>(&unique_topic("optional_dds_string"))
        .unwrap();
    let writer = publisher.create_writer(&topic).unwrap();
    let reader = subscriber.create_reader(&topic).unwrap();

    short_delay();

    writer
        .write(&OptionalDdsStringMessage {
            id: 1,
            note: Some(DdsString::new("hi").unwrap()),
        })
        .unwrap();
    assert!(wait_for(Duration::from_secs(2), || !reader
        .read()
        .unwrap()
        .is_empty()));
    let taken = reader.take().unwrap();
    assert!(!taken.is_empty());
    assert_eq!(taken[0].id, 1);
    let note = taken[0].note.as_ref().expect("note present");
    assert!(!note.is_null());
    assert_eq!(note.to_string_lossy(), "hi");

    writer
        .write(&OptionalDdsStringMessage { id: 2, note: None })
        .unwrap();
    assert!(wait_for(Duration::from_secs(2), || reader
        .read()
        .unwrap()
        .iter()
        .any(|s| s.id == 2)));
    let taken = reader.take().unwrap();
    let sample = taken.iter().find(|s| s.id == 2).expect("id=2 sample");
    assert_eq!(sample.note, None);
}
