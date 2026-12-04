// Regression for `DdsBitmask` flag accessors: they must read and write the struct's
// bool fields, not a non-existent `__bits` field.

use cyclonedds::*;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, DdsBitmaskDerive)]
#[bit_bound(8)]
struct Flags {
    ready: bool,
    busy: bool,
    error: bool,
}

#[test]
fn bitmask_flag_accessors_read_and_write_fields() {
    let mut flags = Flags::from_bits(0);
    assert!(!flags.ready());
    assert!(!flags.busy());
    assert!(!flags.error());

    flags.set_ready(true);
    flags.set_busy(true);
    assert!(flags.ready());
    assert!(flags.busy());
    assert_eq!(flags.to_bits(), 0b011);

    flags.set_ready(false);
    flags.set_error(true);
    assert!(!flags.ready());
    assert!(flags.busy());
    assert!(flags.error());
    assert_eq!(flags.to_bits(), 0b110);
}
