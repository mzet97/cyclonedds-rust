use cyclonedds::*;
use cyclonedds_test_suite::{short_delay, unique_topic, wait_for, KeyedMessage};
use std::time::Duration;

/// Verifies that immutable high-cardinality keyed topics with `Deadline = Infinite`
/// (the default) deliver samples, drain tombstones via `take_loan()`, and cleanly
/// release disposed/unregistered instances without triggering CycloneDDS's
/// `dds_rhc_default.c:546` deadline-expiry phantom-writer retention.
#[test]
fn deadline_infinite_keyed_lifecycle_drains_cleanly() {
    let participant = DomainParticipant::new(0).unwrap();
    let publisher = participant.create_publisher().unwrap();
    let subscriber = participant.create_subscriber().unwrap();

    let qos = QosBuilder::new().reliable().keep_last(1).build().unwrap();

    let topic = participant
        .create_topic_with_qos::<KeyedMessage>(&unique_topic("rhc_no_deadline"), &qos)
        .unwrap();
    let writer = publisher.create_writer_with_qos(&topic, &qos).unwrap();
    let reader = subscriber.create_reader_with_qos(&topic, &qos).unwrap();

    short_delay();

    for key in 1..=32 {
        let msg = KeyedMessage {
            key,
            value: key * 10,
        };
        writer.write(&msg).unwrap();
    }

    let mut received = 0usize;
    assert!(wait_for(Duration::from_secs(3), || {
        received += reader.take().unwrap().len();
        received >= 32
    }));

    for key in 1..=32 {
        let msg = KeyedMessage { key, value: 0 };
        writer.dispose(&msg).unwrap();
        writer.unregister_instance(&msg).unwrap();
    }

    // Drain NOT_ALIVE_DISPOSED / NOT_ALIVE_NO_WRITERS tombstones cleanly.
    let mut tombstones = 0usize;
    assert!(wait_for(Duration::from_secs(3), || {
        let loan = reader.take_loan().unwrap();
        tombstones += loan.len().saturating_sub(loan.iter().count());
        tombstones >= 32
    }));
}

/// Pins the DDS RxO (Request-vs-Offered) contract for Deadline QoS:
/// - Offered `finite` vs Requested `infinite`: compatible (delivers samples).
/// - Offered `infinite` vs Requested `finite`: incompatible (does not deliver).
///
/// Therefore, when relaxing a topic's Deadline to `infinite`, readers must be
/// upgraded before writers during rolling deployments.
#[test]
fn deadline_rxo_rolling_upgrade_contract() {
    let participant = DomainParticipant::new(0).unwrap();
    let publisher = participant.create_publisher().unwrap();
    let subscriber = participant.create_subscriber().unwrap();

    let finite_qos = QosBuilder::new()
        .reliable()
        .keep_last(1)
        .deadline(10_000_000_000) // 10 s
        .build()
        .unwrap();
    let infinite_qos = QosBuilder::new().reliable().keep_last(1).build().unwrap();

    // Case 1: Offered 10s (old writer) -> Requested Infinite (upgraded reader): COMPATIBLE
    let t_compat = participant
        .create_topic::<KeyedMessage>(&unique_topic("rxo_compat"))
        .unwrap();
    let w_finite = publisher
        .create_writer_with_qos(&t_compat, &finite_qos)
        .unwrap();
    let r_inf = subscriber
        .create_reader_with_qos(&t_compat, &infinite_qos)
        .unwrap();
    short_delay();
    w_finite.write(&KeyedMessage { key: 1, value: 42 }).unwrap();
    assert!(wait_for(Duration::from_secs(3), || {
        r_inf
            .take()
            .unwrap()
            .iter()
            .any(|s| s.key == 1 && s.value == 42)
    }));

    // Case 2: Offered Infinite (upgraded writer) -> Requested 10s (old reader): INCOMPATIBLE
    let t_incompat = participant
        .create_topic::<KeyedMessage>(&unique_topic("rxo_incompat"))
        .unwrap();
    let w_inf = publisher
        .create_writer_with_qos(&t_incompat, &infinite_qos)
        .unwrap();
    let r_finite = subscriber
        .create_reader_with_qos(&t_incompat, &finite_qos)
        .unwrap();
    short_delay();
    w_inf.write(&KeyedMessage { key: 2, value: 99 }).unwrap();
    std::thread::sleep(Duration::from_millis(250));
    assert!(
        r_finite.take().unwrap().is_empty(),
        "Offered Infinite Deadline must not match a reader requesting finite Deadline (RxO)"
    );
}
