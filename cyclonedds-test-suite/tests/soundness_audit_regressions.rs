//! Regression tests for soundness, memory-safety, and functional defects
//! uncovered during the Principal SWE workspace audit (run under ASan + LSan).

use cyclonedds::*;
use cyclonedds_test_suite::unique_topic;
use std::time::Duration;

#[repr(C)]
#[derive(Debug, Clone, Default, PartialEq, DdsTypeDerive)]
struct HeapLoanMsg {
    id: i32,
    text: String,
    values: Vec<i32>,
}

#[repr(C)]
#[derive(Debug, Clone, Default, PartialEq, DdsTypeDerive)]
struct InnerOpt {
    code: i32,
}

#[repr(C)]
#[derive(Debug, Clone, Default, PartialEq, DdsTypeDerive)]
struct OptionalFieldsMsg {
    id: i32,
    flag: bool,
    opt_text: Option<String>,
    opt_seq: Option<DdsSequence<i32>>,
    opt_inner: Option<InnerOpt>,
}

#[repr(C)]
#[derive(Debug, Clone, Default, PartialEq, DdsTypeDerive)]
struct KeyedStringMsg {
    #[key]
    key: String,
    value: i32,
}

#[repr(C)]
#[derive(Debug, Clone, Default, PartialEq, DdsTypeDerive)]
struct RpcMsg {
    correlation_id: u64,
    value: i32,
}

impl RequestReply for RpcMsg {
    fn correlation_id(&self) -> u64 {
        self.correlation_id
    }
    fn set_correlation_id(&mut self, id: u64) {
        self.correlation_id = id;
    }
}

#[test]
fn unwritten_heap_write_loan_drop_does_not_double_free() {
    let p = DomainParticipant::new(0).unwrap();
    let topic_name = unique_topic("reg_writeloan_drop");
    let topic = p.create_topic::<HeapLoanMsg>(&topic_name).unwrap();
    let pub_ = p.create_publisher().unwrap();
    let writer = DataWriter::new(&pub_, &topic).unwrap();

    let mut loan = writer.request_loan().unwrap();
    // SAFETY: populating valid CycloneDDS-owned `DdsString`/`DdsSequence` fields
    // inside the zero-initialized native loan buffer.
    unsafe {
        let native = loan.get_mut();
        native.id = 42;
        native.text = DdsString::new("must-not-double-free").unwrap();
        native.values = DdsSequence::from_slice(&[1, 2, 3, 4]).unwrap();
    }
    // Abandoning the loan must free the fields exactly once and return the loan.
    drop(loan);
}

#[test]
fn builtin_endpoint_type_info_drop_does_not_double_free() {
    let p = DomainParticipant::new(0).unwrap();
    let topic_name = unique_topic("reg_builtin_typeinfo");
    let mut dt = DynamicTypeBuilder::structure("RegBuiltinTypeInfo")
        .add_field("x", DynamicTypeSpec::primitive(DynamicPrimitiveKind::Int32))
        .build(&p)
        .unwrap();
    let ti_reg = dt.register().unwrap();
    let disc =
        discover_type_from_type_info(&p, &ti_reg, "RegBuiltinTypeInfo", 1_000_000_000).unwrap();
    let topic = disc.create_topic(&p, &topic_name).unwrap();
    let pub_ = p.create_publisher().unwrap();
    let _writer = unsafe {
        cyclonedds_sys::dds_create_writer(
            pub_.entity(),
            topic.entity(),
            std::ptr::null(),
            std::ptr::null(),
        )
    };

    let br = p.create_builtin_publication_reader().unwrap();
    let mut found = None;
    for _ in 0..20 {
        if let Ok(samples) = br.read() {
            if let Some(s) = samples.into_iter().find(|s| s.topic_name() == topic_name) {
                found = Some(s);
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let sample = found.expect("expected builtin publication sample");
    let ti1 = sample.type_info().unwrap();
    let ti2 = sample.type_info().unwrap();
    assert!(ti1.is_present());
    drop(ti1);
    drop(sample);
    assert!(ti2.is_present());
    drop(ti2);
}

#[test]
fn sertype_handle_outlives_dropped_topic_and_participant() {
    let topic_name = unique_topic("reg_sertype_lifetime");
    let st = {
        let p = DomainParticipant::new(0).unwrap();
        let t = p.create_topic::<RpcMsg>(&topic_name).unwrap();
        t.get_sertype().unwrap()
    };
    let h = st.hash();
    assert_ne!(h, 0);
    assert!(st.equals(&st));
}

#[test]
fn get_type_object_rejects_null_pointer() {
    let p = DomainParticipant::new(0).unwrap();
    // SAFETY: testing explicit null-pointer rejection.
    let res = unsafe { p.get_type_object(std::ptr::null(), 1_000_000) };
    assert!(matches!(res, Err(DdsError::BadParameter(_))));
}

#[test]
fn option_string_and_option_sequence_roundtrip_without_corruption() {
    let some_msg = OptionalFieldsMsg {
        id: 7,
        flag: true,
        opt_text: Some("hello_optional_string".to_string()),
        opt_seq: Some(DdsSequence::from_slice(&[10, 20, 30]).unwrap()),
        opt_inner: Some(InnerOpt { code: 99 }),
    };

    for enc in [CdrEncoding::Xcdr1, CdrEncoding::Xcdr2] {
        let bytes = CdrSerializer::serialize(&some_msg, enc).unwrap();
        let decoded = CdrDeserializer::<OptionalFieldsMsg>::deserialize(&bytes, enc).unwrap();
        assert_eq!(decoded, some_msg, "roundtrip mismatch for {enc:?}");
    }

    let none_msg = OptionalFieldsMsg {
        id: 8,
        flag: false,
        opt_text: None,
        opt_seq: None,
        opt_inner: None,
    };

    for enc in [CdrEncoding::Xcdr1, CdrEncoding::Xcdr2] {
        let bytes = CdrSerializer::serialize(&none_msg, enc).unwrap();
        let decoded = CdrDeserializer::<OptionalFieldsMsg>::deserialize(&bytes, enc).unwrap();
        assert_eq!(decoded, none_msg, "none roundtrip mismatch for {enc:?}");
    }
}

#[test]
fn requester_and_replier_retain_participant_and_roundtrip() {
    let p = DomainParticipant::new(0).unwrap();
    let svc = unique_topic("RegRpcSvc");
    let qos = Qos::builder().reliable().keep_last(10).build().unwrap();
    let requester = Requester::<RpcMsg, RpcMsg>::new(&p, &svc, Some(&qos), Some(&qos)).unwrap();
    let replier = Replier::<RpcMsg, RpcMsg>::new(&p, &svc, Some(&qos), Some(&qos)).unwrap();

    std::thread::sleep(Duration::from_millis(150));

    let handle = std::thread::spawn(move || {
        let req = replier
            .receive_request(Duration::from_secs(2))
            .unwrap()
            .expect("expected request");
        replier
            .send_reply(RpcMsg {
                correlation_id: req.correlation_id(),
                value: req.value * 2,
            })
            .unwrap();
    });

    let reply = requester
        .request(
            RpcMsg {
                correlation_id: 0,
                value: 21,
            },
            Duration::from_secs(2),
        )
        .unwrap();
    handle.join().unwrap();
    assert_eq!(reply.value, 42);
}

#[test]
fn builtin_reader_outlives_participant_binding() {
    let reader = {
        let p = DomainParticipant::new(0).unwrap();
        p.create_builtin_participant_reader().unwrap()
    };
    let samples = reader.read().unwrap();
    let _ = samples.len();
}

#[test]
fn instance_get_key_with_string_key_does_not_leak() {
    let p = DomainParticipant::new(0).unwrap();
    let topic_name = unique_topic("reg_string_key_leak");
    let topic = p.create_topic::<KeyedStringMsg>(&topic_name).unwrap();
    let pub_ = p.create_publisher().unwrap();
    let sub_ = p.create_subscriber().unwrap();
    let qos = Qos::builder().reliable().keep_last(10).build().unwrap();
    let writer = DataWriter::with_qos(&pub_, &topic, Some(&qos)).unwrap();
    let reader = DataReader::with_qos(&sub_, &topic, Some(&qos)).unwrap();

    std::thread::sleep(Duration::from_millis(150));
    writer
        .write(&KeyedStringMsg {
            key: "sensor-key-alpha".to_string(),
            value: 123,
        })
        .unwrap();
    std::thread::sleep(Duration::from_millis(150));

    let loan = reader.read_loan().unwrap();
    let sample = loan.iter().next().expect("expected sample").unwrap();
    let ih = sample.instance_handle();
    drop(loan);

    let key = reader.instance_get_key(ih).unwrap();
    assert_eq!(key.key, "sensor-key-alpha");
}
