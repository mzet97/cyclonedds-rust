use cyclonedds::*;
use cyclonedds_test_suite::unique_topic;
use std::time::Duration;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
struct LoanTestMsg {
    id: i32,
    value: i64,
}

impl LoanTestMsg {
    #[allow(dead_code)]
    fn new(id: i32, value: i64) -> Self {
        Self { id, value }
    }
}

unsafe impl DdsType for LoanTestMsg {
    type Native = Self;

    fn type_name() -> &'static str {
        "LoanTestMsg"
    }
    fn ops() -> Vec<u32> {
        let mut ops = Vec::new();
        ops.extend(adr(TYPE_4BY | OP_FLAG_SGN, 0));
        ops.extend(adr(TYPE_8BY | OP_FLAG_SGN, 8));
        ops
    }
}

/// Test zero-copy write loan lifecycle: request, populate, write, receive.
#[test]
fn zero_copy_loan_write_and_read() {
    let participant = DomainParticipant::new(0).unwrap();
    let topic = participant
        .create_topic::<LoanTestMsg>("loan_test")
        .unwrap();
    let publisher = participant.create_publisher().unwrap();
    let subscriber = participant.create_subscriber().unwrap();
    let writer = publisher.create_writer(&topic).unwrap();
    let reader = subscriber.create_reader(&topic).unwrap();

    // Wait for matching
    let start = std::time::Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if !writer.matched_subscriptions().unwrap().is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    // Request loan, populate, and write
    let mut loan = writer.request_loan().unwrap();
    {
        let sample = unsafe { loan.get_mut() };
        sample.id = 42;
        sample.value = 12345;
    }
    WriteLoan::write(loan).unwrap();

    // Read back
    let start = std::time::Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if let Some(sample) = reader.take().unwrap().into_iter().next() {
            assert_eq!(sample.id, 42);
            assert_eq!(sample.value, 12345);
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    panic!("did not receive loaned sample");
}

/// Test that dropping a loan without writing returns it safely.
#[test]
fn zero_copy_loan_drop_without_write() {
    let participant = DomainParticipant::new(0).unwrap();
    let topic = participant
        .create_topic::<LoanTestMsg>("loan_test_drop")
        .unwrap();
    let publisher = participant.create_publisher().unwrap();
    let writer = publisher.create_writer(&topic).unwrap();

    // Request and drop without writing — should not panic or leak
    {
        let mut loan = writer.request_loan().unwrap();
        let sample = unsafe { loan.get_mut() };
        sample.id = 99;
        sample.value = 999;
        // loan dropped here
    }

    // Should be able to request another loan after drop
    let mut loan2 = writer.request_loan().unwrap();
    let sample2 = unsafe { loan2.get_mut() };
    assert_eq!(sample2.id, 0); // zero-initialized
    assert_eq!(sample2.value, 0);
}

#[test]
fn write_loan_keeps_writer_alive_after_original_handle_is_dropped() {
    // Given: a loan requested from a writer with a live matching reader.
    let participant = DomainParticipant::new(171).unwrap();
    let topic = participant
        .create_topic::<LoanTestMsg>("loan_writer_lifetime")
        .unwrap();
    let publisher = participant.create_publisher().unwrap();
    let subscriber = participant.create_subscriber().unwrap();
    let writer = publisher.create_writer(&topic).unwrap();
    let reader = subscriber.create_reader(&topic).unwrap();
    let mut loan = writer.request_loan().unwrap();

    // When: the original writer handle is dropped before the loan is written.
    drop(writer);
    unsafe {
        loan.get_mut().id = 77;
        loan.get_mut().value = 770;
    }
    WriteLoan::write(loan).unwrap();

    // Then: the loan retained the writer entity and the sample is observable.
    let start = std::time::Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        if let Some(sample) = reader.take().unwrap().into_iter().next() {
            assert_eq!(sample.id, 77);
            assert_eq!(sample.value, 770);
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("did not receive sample written after dropping the original writer handle");
}

#[repr(C)]
#[derive(Debug, Clone, PartialEq, DdsTypeDerive)]
struct LoanStringMsg {
    id: i32,
    note: String,
}

#[repr(C)]
#[derive(Debug, Clone, PartialEq, DdsTypeDerive)]
struct LoanSeqMsg {
    id: i32,
    data: Vec<u8>,
}

/// Regression: dropping a populated loan without writing must free the
/// heap fields exactly once. `WriteLoan::drop` runs the native destructor
/// and `dds_return_loan` frees the sample contents again via the sertype
/// destructor, which aborted with a double free for string fields.
#[test]
fn loan_drop_populated_string_does_not_double_free() {
    let participant = DomainParticipant::new(0).unwrap();
    let topic = participant
        .create_topic::<LoanStringMsg>(&unique_topic("loan_drop_string"))
        .unwrap();
    let publisher = participant.create_publisher().unwrap();
    let writer = publisher.create_writer(&topic).unwrap();

    {
        let mut loan = writer.request_loan().unwrap();
        unsafe {
            let sample = loan.get_mut();
            sample.id = 1;
            sample.note = DdsString::new("dropped").unwrap();
        }
        // Loan dropped here without being written.
    }

    // The writer loan pool must still be usable afterwards.
    let mut loan = writer.request_loan().unwrap();
    unsafe {
        let sample = loan.get_mut();
        assert_eq!(sample.id, 0);
        assert!(sample.note.is_null());
        sample.id = 2;
        sample.note = DdsString::new("written").unwrap();
    }
    WriteLoan::write(loan).unwrap();
}

#[repr(C)]
#[derive(Debug, Clone, PartialEq, DdsTypeDerive)]
struct LoanOuterMsg {
    inner: LoanStringMsg,
    tail: i32,
}

/// Same regression with the string nested inside an inline composite
/// member: zeroing only the top-level fields would leave the nested
/// dangling pointer for the sertype destructor to free a second time.
#[test]
fn loan_drop_populated_nested_string_does_not_double_free() {
    let participant = DomainParticipant::new(0).unwrap();
    let topic = participant
        .create_topic::<LoanOuterMsg>(&unique_topic("loan_drop_nested"))
        .unwrap();
    let publisher = participant.create_publisher().unwrap();
    let writer = publisher.create_writer(&topic).unwrap();

    {
        let mut loan = writer.request_loan().unwrap();
        unsafe {
            let sample = loan.get_mut();
            sample.inner.id = 1;
            sample.inner.note = DdsString::new("nested").unwrap();
            sample.tail = 9;
        }
    }

    let loan = writer.request_loan().unwrap();
    drop(loan);
}

#[repr(C)]
#[derive(Debug, Clone, PartialEq, DdsTypeDerive)]
struct LoanOptStringMsg {
    id: i32,
    note: Option<String>,
}

/// Same regression for an optional string, whose native field is an
/// inline `DdsString` since the `Option<String>` derive fix: dropping a
/// populated loan must free it exactly once, and a re-loaned sample must
/// read back as zeroed (`None`).
#[test]
fn loan_drop_populated_optional_string_does_not_double_free() {
    let participant = DomainParticipant::new(0).unwrap();
    let topic = participant
        .create_topic::<LoanOptStringMsg>(&unique_topic("loan_drop_opt_string"))
        .unwrap();
    let publisher = participant.create_publisher().unwrap();
    let writer = publisher.create_writer(&topic).unwrap();

    {
        let mut loan = writer.request_loan().unwrap();
        unsafe {
            let sample = loan.get_mut();
            sample.id = 1;
            sample.note = DdsString::new("dropped").unwrap();
        }
    }

    let mut loan = writer.request_loan().unwrap();
    unsafe {
        let sample = loan.get_mut();
        assert_eq!(sample.id, 0);
        assert!(sample.note.is_null());
        sample.id = 2;
    }
    WriteLoan::write(loan).unwrap();
}

#[repr(C)]
#[derive(Debug, Clone, PartialEq, DdsTypeDerive)]
struct LoanOptDdsStringMsg {
    id: i32,
    note: Option<DdsString>,
}

/// Issue #89: the same abandoned-loan regression for `Option<DdsString>`,
/// whose native field is an inline `DdsString` too: dropping a populated
/// loan must free it exactly once, and a re-loaned sample must read back as
/// zeroed (`None`).
#[test]
fn loan_drop_populated_optional_dds_string_does_not_double_free() {
    let participant = DomainParticipant::new(0).unwrap();
    let topic = participant
        .create_topic::<LoanOptDdsStringMsg>(&unique_topic("loan_drop_opt_dds_string"))
        .unwrap();
    let publisher = participant.create_publisher().unwrap();
    let writer = publisher.create_writer(&topic).unwrap();

    {
        let mut loan = writer.request_loan().unwrap();
        unsafe {
            // SAFETY: `request_loan` returns this writer's own native sample, and
            // the derive gives `Option<DdsString>` an inline `DdsString` field, so
            // assigning it here is writing into memory the loan owns.
            let sample = loan.get_mut();
            sample.id = 1;
            sample.note = DdsString::new("dropped").unwrap();
        }
    }

    let mut loan = writer.request_loan().unwrap();
    unsafe {
        // SAFETY: same loan as above; the re-loaned sample is the writer's, and the
        // reads only inspect fields the pool zeroed when it handed it back.
        let sample = loan.get_mut();
        assert_eq!(sample.id, 0);
        assert!(sample.note.is_null());
        sample.id = 2;
    }
    WriteLoan::write(loan).unwrap();
}

#[repr(C)]
#[derive(Debug, Clone, PartialEq, DdsTypeDerive)]
struct LoanOptIntMsg {
    id: i32,
    val: Option<i32>,
}

/// Optional non-string members are `*mut c_void` in the native layout and
/// `drop_in_place` never frees the pointed-to value: only the sertype
/// destructor reached through `dds_return_loan` does (it walks the
/// `OP_FLAG_OPT|OP_FLAG_EXT` member and frees a non-null pointer). A fix
/// for the inline-field double free that also clears or drops the sample
/// before returning the loan erases that pointer and leaks the value on
/// every abandoned loan. This test pins the ownership contract; a leak
/// here is what ASan/LSan runs over the loan tests exist to catch.
#[test]
fn loan_drop_populated_optional_int_releases_pointed_value() {
    let participant = DomainParticipant::new(0).unwrap();
    let topic = participant
        .create_topic::<LoanOptIntMsg>(&unique_topic("loan_drop_opt_int"))
        .unwrap();
    let publisher = participant.create_publisher().unwrap();
    let writer = publisher.create_writer(&topic).unwrap();

    {
        let mut loan = writer.request_loan().unwrap();
        unsafe {
            // Allocated with the DDS allocator, as the C destructor will
            // release it with the matching free.
            let pointed = cyclonedds_sys::dds_alloc(std::mem::size_of::<i32>());
            assert!(!pointed.is_null());
            (pointed as *mut i32).write(42);
            let sample = loan.get_mut();
            sample.id = 1;
            sample.val = pointed;
        }
        // Loan dropped here without being written.
    }

    // The writer loan pool must still be usable afterwards.
    let mut loan = writer.request_loan().unwrap();
    unsafe {
        let sample = loan.get_mut();
        assert_eq!(sample.id, 0);
        assert!(sample.val.is_null());
        sample.id = 2;
    }
    WriteLoan::write(loan).unwrap();
}

/// Same regression for a sequence field: its buffer is owned both by
/// `DdsSequence::drop` and by the sertype sample destructor.
#[test]
fn loan_drop_populated_sequence_does_not_double_free() {
    let participant = DomainParticipant::new(0).unwrap();
    let topic = participant
        .create_topic::<LoanSeqMsg>(&unique_topic("loan_drop_seq"))
        .unwrap();
    let publisher = participant.create_publisher().unwrap();
    let writer = publisher.create_writer(&topic).unwrap();

    {
        let mut loan = writer.request_loan().unwrap();
        unsafe {
            let sample = loan.get_mut();
            sample.id = 1;
            sample.data = DdsSequence::from_slice(&[1u8, 2, 3]).unwrap();
        }
    }

    let mut loan = writer.request_loan().unwrap();
    unsafe {
        let sample = loan.get_mut();
        assert_eq!(sample.id, 0);
        assert_eq!(sample.data.len(), 0);
    }
    WriteLoan::write(loan).unwrap();
}
