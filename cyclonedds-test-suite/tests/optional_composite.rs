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

#[repr(C)]
#[derive(Debug, Clone, PartialEq, DdsTypeDerive)]
struct OptionalBoxedCompositeMessage {
    #[key]
    id: i32,
    inner: Option<Box<Inner>>,
}

/// `Option<Box<Struct>>` unwraps the `Box` for the wire layout and
/// re-boxes the cloned value. (The self-recursive form,
/// `Option<Box<Self>>`, is rejected at compile time by the derive: the
/// generated `ops()` expands the inner type inline and would recurse
/// forever.)
#[test]
fn optional_boxed_composite_round_trips() {
    let participant = DomainParticipant::new(0).unwrap();
    let publisher = participant.create_publisher().unwrap();
    let subscriber = participant.create_subscriber().unwrap();
    let topic = participant
        .create_topic::<OptionalBoxedCompositeMessage>(&unique_topic("optional_boxed_composite"))
        .unwrap();
    let writer = publisher.create_writer(&topic).unwrap();
    let reader = subscriber.create_reader(&topic).unwrap();

    short_delay();

    let present = OptionalBoxedCompositeMessage {
        id: 1,
        inner: Some(Box::new(Inner {
            value: 7,
            label: "boxed".to_string(),
        })),
    };
    writer.write(&present).unwrap();
    writer
        .write(&OptionalBoxedCompositeMessage { id: 2, inner: None })
        .unwrap();

    assert!(wait_for(Duration::from_secs(2), || reader
        .read()
        .unwrap()
        .len()
        >= 2));
    let taken = reader.take().unwrap();
    assert_eq!(taken.len(), 2);
    assert!(taken.contains(&present));
    let absent = taken.iter().find(|s| s.id == 2).expect("id=2 sample");
    assert_eq!(absent.inner, None);
}

/// An inner type whose `clone_out` always fails, as an undecodable
/// sample from the wire would.
#[derive(Debug, Clone, PartialEq)]
struct Fragile(i32);

unsafe impl DdsType for Fragile {
    type Native = i32;

    fn type_name() -> &'static str {
        "Fragile"
    }

    fn ops() -> Vec<u32> {
        vec![OP_ADR | TYPE_4BY | OP_FLAG_SGN, 0, OP_RTS]
    }

    unsafe fn clone_out(_ptr: *const Self) -> DdsResult<Self> {
        Err(DdsError::BadParameter(
            "fragile sample cannot be decoded".to_string(),
        ))
    }
}

#[repr(C)]
#[derive(Debug, Clone, PartialEq, DdsTypeDerive)]
struct OptionalFragileMessage {
    id: i32,
    inner: Option<Fragile>,
}

/// The derive must propagate an inner `clone_out` error instead of
/// discarding it: an undecodable optional composite is a skipped `Err`
/// at the reader, never a fabricated value or a panic.
#[test]
fn optional_composite_clone_out_error_propagates() {
    type N = <OptionalFragileMessage as DdsType>::Native;

    let mut inner_native: i32 = 42;
    let mut native = N {
        id: 1,
        inner: &mut inner_native as *mut i32 as *mut std::ffi::c_void,
    };
    let result = unsafe {
        <OptionalFragileMessage as DdsType>::clone_out(
            &mut native as *mut N as *const OptionalFragileMessage,
        )
    };
    let err = result.expect_err("inner clone_out error must propagate");
    assert!(
        err.to_string().contains("cannot be decoded"),
        "unexpected error: {err}"
    );

    // The absent case still decodes as `None` without touching clone_out.
    let mut native = N {
        id: 2,
        inner: std::ptr::null_mut(),
    };
    let decoded = unsafe {
        <OptionalFragileMessage as DdsType>::clone_out(
            &mut native as *mut N as *const OptionalFragileMessage,
        )
    }
    .unwrap();
    assert_eq!(decoded, OptionalFragileMessage { id: 2, inner: None });
}
