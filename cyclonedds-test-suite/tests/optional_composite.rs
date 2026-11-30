// Regression for optional composite members: `#[derive(DdsType)]` must be able to
// write `Option<Struct>` through the inner type's `DdsType` implementation and read
// it back through `clone_out`, including the absent (`None`) case.

use cyclonedds::*;
use cyclonedds_test_suite::{short_delay, unique_topic, wait_for};
use std::time::Duration;

#[repr(C)]
#[derive(Debug, Clone, PartialEq, DdsTypeDerive)]
struct Inner {
    value: i32,
    label: String,
}

#[repr(C)]
#[derive(Debug, Clone, PartialEq, DdsTypeDerive)]
struct OptionalCompositeMessage {
    #[key]
    id: i32,
    inner: Option<Inner>,
}

#[test]
fn optional_composite_round_trips() {
    let participant = DomainParticipant::new(0).unwrap();
    let publisher = participant.create_publisher().unwrap();
    let subscriber = participant.create_subscriber().unwrap();
    let topic = participant
        .create_topic::<OptionalCompositeMessage>(&unique_topic("optional_composite"))
        .unwrap();
    let writer = publisher.create_writer(&topic).unwrap();
    let reader = subscriber.create_reader(&topic).unwrap();

    short_delay();

    let present = OptionalCompositeMessage {
        id: 1,
        inner: Some(Inner {
            value: 7,
            label: "nested".to_string(),
        }),
    };
    writer.write(&present).unwrap();
    assert!(wait_for(Duration::from_secs(2), || !reader
        .read()
        .unwrap()
        .is_empty()));
    let taken = reader.take().unwrap();
    assert!(!taken.is_empty());
    assert_eq!(taken[0], present);

    writer
        .write(&OptionalCompositeMessage { id: 2, inner: None })
        .unwrap();
    assert!(wait_for(Duration::from_secs(2), || reader
        .read()
        .unwrap()
        .iter()
        .any(|s| s.id == 2)));
    let taken = reader.take().unwrap();
    let sample = taken.iter().find(|s| s.id == 2).expect("id=2 sample");
    assert_eq!(sample.inner, None);
}
